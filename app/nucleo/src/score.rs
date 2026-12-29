//! El marcador de una conversación, como el de una partida: cuánto dura, qué hace el agente y su
//! mejor racha. Sale del archivo donde Claude Code o ChatGPT la escriben, así que también cuenta lo
//! de antes de abrir Steerbar. Solo da números: de aquí no sale nada de lo que se ha dicho.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::value::RawValue;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::chatgpt::{find, story::Action};

#[derive(Clone, Default, Debug, PartialEq, Serialize)]
pub struct Score {
    /// Lo primero y lo último que ha pasado, en milisegundos
    from: i64,
    to: i64,
    /// Mensajes tuyos
    turns: u32,
    /// Tiempo trabajando, sin lo que pasa entre un turno y otro, y el turno más largo
    working: i64,
    longest: i64,
    /// Tokens escritos y, de ellos, los de pensar
    tokens: u64,
    thinking: u64,
    /// Veces que ha usado cada herramienta
    tools: BTreeMap<String, u32>,
    failed: u32,
    /// Acciones seguidas sin que falle ninguna
    streak: u32,
    /// Permisos que has contestado tú
    allowed: u32,
    denied: u32,
    files: usize,
    added: usize,
    removed: usize,
    agents: Team,
    cost: Option<Cost>,
}

/// What Claude Code says has been spent, estimated at API prices. ChatGPT doesn't report it.
#[derive(Clone, Default, Debug, PartialEq, Serialize)]
struct Cost {
    usd: f64,
    /// It has used a model whose price it doesn't know
    unknown: bool,
    /// More may have been spent: the figure doesn't cover the whole conversation
    partial: bool,
}

/// That figure, as the plugin has it right now
#[derive(Deserialize)]
pub struct Meter {
    usd: f64,
    unknown: bool,
    /// Since when it counts, and when the current process picked it up
    since: i64,
    read: i64,
}

/// And as Claude Code writes it in the transcript when the conversation closes. Next time it carries on from
/// there.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bill {
    #[serde(rename = "totalCostUSD")]
    usd: f64,
    #[serde(rename = "hasUnknownModelCost", default)]
    unknown: bool,
    #[serde(rename = "startTime")]
    since: i64,
    #[serde(default)]
    model_usage: HashMap<String, Spent>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Spent {
    #[serde(default)]
    output_tokens: u64,
}

/// Lo que han hecho los subagentes, que escriben cada uno en su propio archivo
#[derive(Clone, Default, Debug, PartialEq, Serialize)]
struct Team {
    count: usize,
    actions: u32,
    tokens: u64,
}

/// Las más largas llevan capturas dentro
pub const MAX_LINE: u64 = if cfg!(test) { 16 * 1024 } else { 64 * 1024 * 1024 };

/// Una transcripción puede ocupar cientos de megas: cada vez se lee solo lo que se ha añadido
#[derive(Default)]
pub struct Scores(HashMap<PathBuf, Tally>);

impl Scores {
    pub fn of(&mut self, transcript: &Path, meter: Option<Meter>) -> Score {
        let own = self.read(transcript);
        let mut score = own.score.clone();
        score.cost = own.cost(meter);
        // Claude guarda a sus subagentes al lado; ChatGPT, como otra conversación cualquiera
        let sessions = transcript.ancestors().nth(4).unwrap_or(transcript);
        let hired = |tally: &Tally| tally.hired.iter().filter_map(|id| find(sessions, id)).collect::<Vec<_>>();
        let mut team = hired(own);
        for entry in fs::read_dir(transcript.with_extension("").join("subagents")).into_iter().flatten().flatten() {
            if entry.path().extension().is_some_and(|e| e == "jsonl") {
                team.push(entry.path());
            }
        }
        // Si nace con una copia de la conversación, también lleva apuntado que lo han lanzado a él
        let mut counted = HashSet::from([transcript.to_owned()]);
        while let Some(path) = team.pop() {
            if !counted.insert(path.clone()) {
                continue;
            }
            let one = self.read(&path);
            score.agents.count += 1;
            score.agents.actions += one.score.tools.values().sum::<u32>();
            score.agents.tokens += one.score.tokens;
            team.extend(hired(one));
        }
        score
    }

    fn read(&mut self, path: &Path) -> &Tally {
        let tally = self.0.entry(path.to_owned()).or_default();
        let _ = tally.follow(path);
        tally
    }
}

#[derive(Default)]
struct Tally {
    /// Hasta dónde se ha leído
    read: u64,
    score: Score,
    /// Cuándo empezó este turno. En ChatGPT, cero entre uno y otro.
    turn: i64,
    /// Acciones seguidas sin fallar hasta ahora
    run: u32,
    /// Tokens de los mensajes de este turno: cada uno ocupa varias líneas y todas los repiten
    messages: HashMap<String, (u64, u64)>,
    files: HashSet<String>,
    /// Los subagentes que ha lanzado, en ChatGPT
    hired: Vec<String>,
    /// The last figure written, and the tokens there were at that point
    bill: Option<(Bill, u64)>,
    /// Something is missing between one figure and the next
    lost: bool,
    /// The first reply, and the first one after that figure
    replied: i64,
    loose: i64,
}

impl Tally {
    fn follow(&mut self, path: &Path) -> io::Result<()> {
        let mut file = File::open(path)?;
        if file.metadata()?.len() < self.read {
            *self = Self::default();
        }
        file.seek(SeekFrom::Start(self.read))?;
        let (mut file, mut line) = (BufReader::new(file), Vec::new());
        loop {
            let got = Read::take(&mut file, MAX_LINE).read_until(b'\n', &mut line)? as u64;
            let whole = line.ends_with(b"\n");
            // La última puede estar a medio escribir. De una que no cabe no se entiende ningún trozo.
            if got == 0 || !whole && got < MAX_LINE {
                return Ok(());
            }
            self.read += got;
            if whole && let Ok(row) = serde_json::from_slice::<Row>(&line) {
                match &*row.kind {
                    "cost-state" => _ = serde_json::from_slice(&line).map(|bill| self.settle(bill)),
                    _ => self.count(row),
                }
            }
            line.clear();
        }
    }

    /// If the process closes abruptly it doesn't write its share, and the next one carries on from the earlier
    /// figure. It shows because between the two it has written less than what there is here.
    fn settle(&mut self, bill: Bill) {
        let written = |bill: &Bill| bill.model_usage.values().map(|model| model.output_tokens).sum::<u64>();
        if let Some((before, tokens)) = &self.bill {
            let (counted, here) = (written(&bill).saturating_sub(written(before)), self.score.tokens.saturating_sub(*tokens));
            self.lost |= counted < here - here / 100;
        }
        self.loose = 0;
        self.bill = Some((bill, self.score.tokens));
    }

    /// The plugin's figure wins, since it is up to date, unless a higher one was written afterwards
    fn cost(&self, meter: Option<Meter>) -> Option<Cost> {
        let bill = self.bill.as_ref().map(|(bill, _)| bill);
        let (usd, unknown, since, loose) = match (meter, bill) {
            (Some(now), bill) if bill.is_none_or(|bill| now.usd >= bill.usd) => (now.usd, now.unknown, now.since, bill.is_some() && self.loose > 0 && self.loose < now.read),
            (_, bill) => bill.map(|bill| (bill.usd, bill.unknown, bill.since, self.loose > 0))?,
        };
        (usd > 0.0).then_some(Cost { usd, unknown, partial: loose || self.lost || self.replied > 0 && self.replied < since })
    }

    fn count(&mut self, row: Row) {
        let Some(at) = row.timestamp.and_then(|t| millis(&t)) else { return };
        if let Some(step) = row.payload {
            return self.count_chatgpt(&row.kind, &serde_json::from_str(step.get()).unwrap_or_default(), at);
        }
        let Some(message) = row.message else { return };
        if row.is_meta || row.is_compact_summary || !matches!(&*row.kind, "user" | "assistant") {
            return;
        }
        let blocks: Vec<Block> = serde_json::from_str(message.content.get()).unwrap_or_default();
        let score = &mut self.score;
        if score.from == 0 {
            (score.from, score.to, self.turn) = (at, at, at);
        }
        if row.kind == "user" && blocks.iter().all(|b| b.kind != "tool_result") && !row.interrupted_by_cancel {
            // Los avisos de que ha terminado algo en segundo plano también empiezan turnos
            score.turns += u32::from(row.prompt_source.as_deref() != Some("system"));
            self.turn = at;
            self.messages.clear();
        } else {
            score.working += (at - score.to).max(0);
        }
        score.to = score.to.max(at);
        score.longest = score.longest.max(score.to - self.turn);

        if let (Some(id), Some(usage)) = (message.id, message.usage) {
            let now = (usage.output_tokens, usage.output_tokens_details.map_or(0, |d| d.thinking_tokens));
            let before = self.messages.insert(id.into_owned(), now).unwrap_or_default();
            score.tokens = score.tokens + now.0 - before.0;
            score.thinking = score.thinking + now.1 - before.1;
            if now.0 > 0 {
                for first in [&mut self.replied, &mut self.loose] {
                    *first = if *first > 0 { *first } else { at };
                }
            }
        }
        for block in blocks {
            match &*block.kind {
                "tool_use" => *score.tools.entry(block.name.into_owned()).or_default() += 1,
                "tool_result" => {
                    let (rejected, yours) = row.permission_decision.as_ref().map_or((false, false), |d| (d.decision == "reject", d.source != "config"));
                    if yours {
                        *if rejected { &mut score.denied } else { &mut score.allowed } += 1;
                    }
                    if block.is_error == Some(true) {
                        score.failed += u32::from(!rejected);
                        self.run = if rejected { self.run } else { 0 };
                    } else {
                        self.run += 1;
                        score.streak = score.streak.max(self.run);
                    }
                }
                _ => {}
            }
        }
        if let Some(change) = row.tool_use_result.and_then(|r| serde_json::from_str::<Change>(r.get()).ok()) {
            let lines = |sign| change.structured_patch.iter().flat_map(|h| &h.lines).filter(|l| l.starts_with(sign)).count();
            // De un archivo nuevo no hay cambios, sino el texto entero
            score.added += lines('+') + if change.structured_patch.is_empty() { change.content.map_or(0, |c| c.lines().count()) } else { 0 };
            score.removed += lines('-');
            self.files.insert(change.file_path.into_owned());
            score.files = self.files.len();
        }
    }

    fn count_chatgpt(&mut self, kind: &str, step: &Value, at: i64) {
        let what = step["type"].as_str().unwrap_or_default();
        let score = &mut self.score;
        if score.from == 0 {
            (score.from, score.to) = (at, at);
        }
        if what == "task_started" {
            self.turn = at;
        } else if self.turn > 0 {
            score.working += (at - score.to).max(0);
            score.longest = score.longest.max(at - self.turn);
        }
        score.to = score.to.max(at);
        match (kind, what) {
            ("token_usage_record", _) => {
                let count = |name: &str| step["usage"][name].as_u64().unwrap_or(0);
                score.tokens += count("output_tokens");
                score.thinking += count("reasoning_output_tokens");
            }
            ("event_msg", "task_complete" | "turn_aborted") => self.turn = 0,
            ("event_msg", "item_completed") => self.count_item(&step["item"]),
            _ => {}
        }
    }

    fn count_item(&mut self, item: &Value) {
        let score = &mut self.score;
        match (item["type"].as_str(), item["kind"].as_str(), item["agent_thread_id"].as_str()) {
            (Some("UserMessage"), ..) => score.turns += 1,
            (Some("SubAgentActivity"), Some("started"), Some(id)) => {
                *score.tools.entry("Agent".to_owned()).or_default() += 1;
                self.hired.push(id.to_owned());
            }
            _ => {}
        }
        let Some(done) = Action::of(item) else { return };
        *score.tools.entry(done.name).or_default() += 1;
        match done.status {
            "ok" => {
                self.run += 1;
                score.streak = score.streak.max(self.run);
            }
            "denied" => return score.denied += 1,
            _ => {
                self.run = 0;
                return score.failed += 1;
            }
        }
        for (path, change) in item["changes"].as_object().into_iter().flatten() {
            let lines = |field: &str| change[field].as_str().unwrap_or_default().lines();
            let (added, removed) = match change["type"].as_str() {
                Some("add") => (lines("content").count(), 0),
                Some("delete") => (0, lines("content").count()),
                _ => {
                    // Las dos primeras líneas con signo son el nombre del archivo
                    let signed = |sign, header| lines("unified_diff").filter(|l| l.starts_with(sign) && !l.starts_with(header)).count();
                    (signed('+', "+++ "), signed('-', "--- "))
                }
            };
            score.added += added;
            score.removed += removed;
            self.files.insert(path.clone());
        }
        score.files = self.files.len();
    }
}

pub fn millis(text: &str) -> Option<i64> {
    let at = OffsetDateTime::parse(text, &Rfc3339).ok()?;
    i64::try_from(at.unix_timestamp_nanos() / 1_000_000).ok()
}

/* ---------- Una línea de la conversación: solo lo que se cuenta ---------- */

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row<'a> {
    #[serde(rename = "type", borrow)]
    kind: Cow<'a, str>,
    #[serde(borrow)]
    timestamp: Option<Cow<'a, str>>,
    #[serde(borrow)]
    message: Option<Message<'a>>,
    /// Lo que lleva en ChatGPT
    #[serde(borrow)]
    payload: Option<&'a RawValue>,
    #[serde(borrow)]
    tool_use_result: Option<&'a RawValue>,
    #[serde(borrow)]
    permission_decision: Option<Decision<'a>>,
    #[serde(borrow)]
    prompt_source: Option<Cow<'a, str>>,
    #[serde(default)]
    is_meta: bool,
    #[serde(default)]
    is_compact_summary: bool,
    #[serde(default)]
    interrupted_by_cancel: bool,
}

#[derive(Deserialize)]
struct Message<'a> {
    #[serde(borrow)]
    id: Option<Cow<'a, str>>,
    /// Un texto suelto o una lista de bloques
    #[serde(borrow)]
    content: &'a RawValue,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    output_tokens: u64,
    output_tokens_details: Option<Details>,
}

#[derive(Deserialize)]
struct Details {
    #[serde(default)]
    thinking_tokens: u64,
}

#[derive(Deserialize)]
struct Block<'a> {
    #[serde(rename = "type", borrow)]
    kind: Cow<'a, str>,
    #[serde(borrow, default)]
    name: Cow<'a, str>,
    is_error: Option<bool>,
}

#[derive(Deserialize)]
struct Decision<'a> {
    #[serde(borrow, default)]
    decision: Cow<'a, str>,
    /// `config` si lo permitían tus ajustes sin preguntarte
    #[serde(borrow, default)]
    source: Cow<'a, str>,
}

/// Lo que devuelven Write y Edit
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Change<'a> {
    #[serde(borrow)]
    file_path: Cow<'a, str>,
    #[serde(borrow)]
    content: Option<Cow<'a, str>>,
    structured_patch: Vec<Hunk>,
}

#[derive(Deserialize)]
struct Hunk {
    lines: Vec<String>,
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use serde_json::{Value, json};

    use super::*;

    /// Una línea a tantos segundos del principio
    fn row(kind: &str, second: u32, message: Value, more: Value) -> String {
        let mut row = json!({ "type": kind, "timestamp": format!("2026-12-23T10:{:02}:{:02}.000Z", second / 60, second % 60), "message": message });
        row.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        row.to_string() + "\n"
    }

    fn says(second: u32, id: &str, tokens: u32, block: Value) -> String {
        row("assistant", second, json!({ "id": id, "content": [block], "usage": { "output_tokens": tokens, "output_tokens_details": { "thinking_tokens": tokens / 10 } } }), json!({}))
    }

    fn uses(second: u32, id: &str, name: &str) -> String {
        says(second, id, 100, json!({ "type": "tool_use", "name": name, "input": {} }))
    }

    fn result(second: u32, failed: bool, more: Value) -> String {
        row("user", second, json!({ "content": [{ "type": "tool_result", "content": "…", "is_error": failed }] }), more)
    }

    #[test]
    fn cuenta_como_una_partida_y_sigue_donde_lo_dejo() {
        let base = std::env::temp_dir().join(format!("steerbar-marcador-{}", std::process::id()));
        let path = base.join("s1.jsonl");
        fs::create_dir_all(base.join("s1/subagents")).unwrap();
        let by = |decision: &str, source: &str| json!({ "permissionDecision": { "decision": decision, "source": source } });
        let mut edit = by("accept", "hook");
        edit["toolUseResult"] = json!({ "filePath": "a.txt", "structuredPatch": [{ "lines": [" uno", "-dos", "+DOS", "+tres"] }] });
        let mut write = by("accept", "config");
        write["toolUseResult"] = json!({ "type": "create", "filePath": "b.txt", "content": "uno\ndos\n", "structuredPatch": [] });
        let first = [
            row("user", 0, json!({ "content": "Hola" }), json!({ "promptSource": "sdk" })),
            says(5, "m1", 300, json!({ "type": "text", "text": "Voy" })),
            // La misma respuesta, en otra línea: sus tokens no se suman otra vez
            says(6, "m1", 300, json!({ "type": "tool_use", "name": "Edit", "input": {} })),
            result(10, false, edit),
            uses(11, "m2", "Write"),
            result(12, false, write),
            uses(13, "m3", "Bash"),
            result(20, true, json!({ "toolUseResult": "Error: Exit code 1" })),
            // Lo que pasa entre un turno y otro no es tiempo trabajando
            row("user", 620, json!({ "content": [{ "type": "text", "text": "Otra" }] }), json!({ "promptSource": "sdk" })),
            uses(621, "m4", "Bash"),
            result(650, true, by("reject", "hook")),
        ];
        let half = uses(660, "m5", "Read");
        let (start, rest) = half.split_at(40);
        fs::write(&path, first.concat() + start).unwrap();
        fs::write(base.join("s1/subagents/agent-1.jsonl"), [row("user", 621, json!({ "content": "Mira" }), json!({})), uses(622, "n1", "Read")].concat()).unwrap();

        let mut scores = Scores::default();
        let score = scores.of(&path, None);
        let second = 1000;
        assert_eq!((score.to - score.from, score.turns, score.working, score.longest), (650 * second, 2, 50 * second, 30 * second));
        assert_eq!((score.tokens, score.thinking), (600, 60));
        assert_eq!(score.tools, BTreeMap::from([("Bash".into(), 2), ("Edit".into(), 1), ("Write".into(), 1)]));
        assert_eq!((score.failed, score.streak, score.allowed, score.denied), (1, 2, 1, 1));
        assert_eq!((score.files, score.added, score.removed), (2, 4, 1));
        assert_eq!(score.agents, Team { count: 1, actions: 1, tokens: 100 });
        assert_eq!(scores.of(&path, None), score);

        File::options().append(true).open(&path).unwrap().write_all((rest.to_owned() + &result(670, false, json!({}))).as_bytes()).unwrap();
        let score = scores.of(&path, None);
        assert_eq!((score.tools["Read"], score.tokens, score.longest), (1, 700, 50 * second));
        assert_eq!(scores.of(&base.join("no-existe.jsonl"), None), Score::default());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn reports_what_was_spent_and_whether_some_may_be_missing() {
        let path = std::env::temp_dir().join(format!("steerbar-coste-{}.jsonl", std::process::id()));
        let start = millis("2026-12-23T10:00:00.000Z").unwrap();
        let second = |n: i64| start + n * 1000;
        let says = |n: u32| says(n, &format!("m{n}"), 100, json!({ "type": "text", "text": "Voy" }));
        // Subagents spend too: it may count more than what is written here
        let bill = |usd: f64, since: i64, tokens: u32| json!({ "type": "cost-state", "sessionId": "s1", "totalCostUSD": usd, "hasUnknownModelCost": false, "startTime": second(since), "modelUsage": { "x": { "outputTokens": tokens, "costUSD": usd } } }).to_string() + "\n";
        let meter = |usd: f64, since: i64, read: i64| Some(Meter { usd, unknown: false, since: second(since), read: second(read) });
        let cost = |rows: &[String], meter: Option<Meter>| {
            fs::write(&path, rows.concat()).unwrap();
            Scores::default().of(&path, meter).cost.map(|cost| (cost.usd, cost.partial))
        };
        let (whole, part) = (|usd| Some((usd, false)), |usd| Some((usd, true)));

        assert_eq!(cost(&[says(5)], None), None, "without data nothing is shown");
        assert_eq!(cost(&[says(5)], meter(0.0, 0, 0)), None);
        assert_eq!(cost(&[says(5)], meter(0.5, 0, 0)), whole(0.5));
        assert_eq!(cost(&[says(5)], meter(0.5, 9, 9)), part(0.5), "the previous process closed without writing anything");
        // Without the plugin, the written one is used
        let first = [says(5), bill(1.0, 0, 130)];
        assert_eq!(cost(&first, None), whole(1.0));
        let more = [&first[..], &[says(20)]].concat();
        assert_eq!(cost(&more, None), part(1.0), "it carried on afterwards");
        // With it, the current one, unless a process in between was lost
        assert_eq!(cost(&more, meter(1.5, 0, 15)), whole(1.5));
        assert_eq!(cost(&more, meter(1.0, 0, 30)), part(1.0));
        assert_eq!(cost(&[&more[..], &[bill(1.6, 0, 230)]].concat(), meter(1.5, 0, 15)), whole(1.6), "on closing, the last one");
        // And if it was lost, that isn't forgotten when it is written again
        assert_eq!(cost(&[&more[..], &[says(40), bill(1.5, 0, 230)]].concat(), None), part(1.5));
        assert_eq!(cost(&[&more[..], &[says(40), bill(1.5, 0, 230)]].concat(), meter(1.7, 0, 50)), part(1.7));

        fs::write(&path, says(5) + &bill(1.0, 0, 130).replace("\"hasUnknownModelCost\":false", "\"hasUnknownModelCost\":true")).unwrap();
        assert_eq!(Scores::default().of(&path, None).cost, Some(Cost { usd: 1.0, unknown: true, partial: false }));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn una_linea_que_no_cabe_se_salta_sin_perder_las_demas() {
        let path = std::env::temp_dir().join(format!("steerbar-larga-{}.jsonl", std::process::id()));
        let say = |second| row("user", second, json!({ "content": "Hola" }), json!({}));
        let long = row("user", 1, json!({ "content": "x".repeat(MAX_LINE as usize * 3) }), json!({}));
        fs::write(&path, [say(0), long, say(2)].concat()).unwrap();
        let mut scores = Scores::default();
        assert_eq!(scores.of(&path, None).turns, 2);
        // La última, a medio escribir, se cuenta cuando esté entera
        let (last, mut file) = (say(3), fs::File::options().append(true).open(&path).unwrap());
        file.write_all(&last.as_bytes()[..20]).unwrap();
        assert_eq!(scores.of(&path, None).turns, 2);
        file.write_all(&last.as_bytes()[20..]).unwrap();
        assert_eq!(scores.of(&path, None).turns, 3);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn cuenta_tambien_las_de_chatgpt_con_sus_subagentes() {
        let sessions = std::env::temp_dir().join(format!("steerbar-marcador-chatgpt-{}", std::process::id()));
        let day = sessions.join("2026/12/23");
        fs::create_dir_all(&day).unwrap();
        let step = |second: u32, kind: &str, payload: Value| json!({ "timestamp": format!("2026-12-23T10:{:02}:{:02}.000Z", second / 60, second % 60), "type": kind, "payload": payload }).to_string() + "\n";
        let event = |second, what: &str| step(second, "event_msg", json!({ "type": what }));
        let item = |second, item: Value| step(second, "event_msg", json!({ "type": "item_completed", "item": item }));
        let command = |second, status: &str| item(second, json!({ "type": "CommandExecution", "command": ["bash", "-lc", "ls"], "status": status }));
        let tokens = |second, n: u32| step(second, "token_usage_record", json!({ "usage": { "output_tokens": n, "reasoning_output_tokens": n / 10 } }));
        let changes = json!({ "a.txt": { "type": "add", "content": "uno\ndos\n" }, "b.txt": { "type": "update", "unified_diff": "--- b.txt\n+++ b.txt\n@@ -1 +1,2 @@\n-uno\n+UNO\n+dos\n" } });
        let main = [
            step(0, "session_meta", json!({ "id": "c1" })),
            event(10, "task_started"),
            item(10, json!({ "type": "UserMessage" })),
            tokens(12, 200),
            command(15, "completed"),
            item(16, json!({ "type": "FileChange", "status": "completed", "changes": changes })),
            command(20, "failed"),
            item(21, json!({ "type": "SubAgentActivity", "kind": "started", "agent_thread_id": "c2" })),
            event(30, "task_complete"),
            // Entre un turno y otro no trabaja
            event(600, "task_started"),
            command(605, "declined"),
            event(607, "turn_aborted"),
        ];
        fs::write(day.join("rollout-2026-12-23T10-00-00-c1.jsonl"), main.concat()).unwrap();
        // El subagente nace con una copia de la conversación
        fs::write(day.join("rollout-2026-12-23T10-00-21-c2.jsonl"), [main[7].clone(), command(23, "completed"), tokens(24, 70)].concat()).unwrap();

        let score = Scores::default().of(&day.join("rollout-2026-12-23T10-00-00-c1.jsonl"), None);
        assert_eq!((score.turns, score.working, score.longest, score.to - score.from), (1, 27_000, 20_000, 607_000));
        assert_eq!((score.tokens, score.thinking, score.failed, score.denied, score.streak), (200, 20, 1, 1, 2));
        assert_eq!(score.tools, BTreeMap::from([("Agent".into(), 1), ("Bash".into(), 3), ("Edit".into(), 1)]));
        assert_eq!((score.files, score.added, score.removed), (2, 4, 1));
        assert_eq!((score.agents, score.cost), (Team { count: 1, actions: 2, tokens: 70 }, None));
        fs::remove_dir_all(sessions).unwrap();
    }
}
