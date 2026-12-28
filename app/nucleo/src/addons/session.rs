//! Lo que un plugin puede contar de una conversación. Se acepta solo lo que la tarjeta entiende, con
//! su tipo y su tamaño: un dato raro de un plugin no puede dejarla en blanco para todos.
//!
//! Y lo que no cuente, se deduce. Con decir «trabajando», lo que dice y «he acabado» ya hay turno,
//! tiempo, respuesta final y aviso.

use serde_json::{Map, Value, json};

use crate::hub::MAX_ASK;

enum Kind {
    Text(usize),
    Number,
    /// Una de estas palabras; si no, la primera
    One(&'static [&'static str]),
    Flag,
    /// Lo que se le pasa a una herramienta: cualquier cosa, recortada
    Input,
    Object(&'static [(&'static str, Kind)]),
    /// Lo mismo, pero puede no haberlo
    Maybe(&'static [(&'static str, Kind)]),
    List(usize, &'static Kind),
}
use Kind::{Flag, Input, List, Maybe, Number, Object, One, Text};

const TASK: Kind = Object(&[("id", Text(80)), ("subject", Text(300)), ("active", Text(300)), ("status", One(&["pending", "in_progress", "completed"]))]);
const TOOL: Kind = Object(&[("id", Text(120)), ("name", Text(120)), ("input", Input), ("agent", Text(120)), ("turn", Text(200)), ("at", Number), ("end", Number), ("status", One(&["", "running", "ok", "error", "denied", "stopped"]))]);
const AGENT: Kind = Object(&[
    ("id", Text(120)), ("type", Text(80)), ("name", Text(200)), ("parent", Text(120)), ("at", Number), ("end", Number),
    ("status", One(&["running", "completed", "failed", "stopped"])), ("tool", Maybe(&[("name", Text(120)), ("input", Input)])),
]);
const IMAGE: Kind = Object(&[("id", Text(200)), ("tool", Text(120)), ("at", Number)]);
/// Lo que ha preguntado en su propia ventana, para leerlo aquí
const ASKED: Kind = Object(&[("question", Text(600)), ("options", List(12, &Object(&[("label", Text(200))])))]);
const LIMIT: Kind = Object(&[("kind", One(&["five_hour", "seven_day"])), ("percentUsed", Number), ("resetsAt", Text(60))]);

const SPENT: Kind = Object(&[("think", Number), ("write", Number), ("tool", Number), ("you", Number), ("wait", Number)]);

/// Lo que forma una conversación, y lo que vale cada cosa si nadie la dice
const SESSION: &[(&str, Kind)] = &[
    ("name", Text(200)),
    ("title", Text(400)),
    ("project", Text(120)),
    ("cwd", Text(600)),
    ("model", Text(80)),
    ("status", One(&["idle", "busy", "waiting"])),
    ("waitingFor", One(&["", "input needed", "permission prompt", "dialog open"])),
    ("asking", List(4, &ASKED)),
    ("turn", Maybe(&[("id", Text(200)), ("at", Number), ("end", Number), ("reason", One(&["", "answer", "aborted", "error", "refusal"]))])),
    ("tasks", List(100, &TASK)),
    ("tools", List(60, &TOOL)),
    ("agents", List(40, &AGENT)),
    ("images", List(12, &IMAGE)),
    ("context", Maybe(&[("percent", Number), ("tokens", Number), ("window", Number)])),
    ("limits", List(2, &LIMIT)),
    ("limitsAt", Number),
    ("final", Maybe(&[("text", Text(100_000)), ("at", Number)])),
    ("pace", Object(&[("tokens", Number), ("phase", One(&["", "think", "write", "tool", "you", "wait"])), ("at", Number), ("spent", SPENT), ("steps", List(0, &Number))])),
    ("pens", List(0, &Number)),
    ("stale", Flag),
];

/// Lo más largo que se guarda de un mensaje, en letras
const MAX_SAID: usize = 200_000;

pub fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

fn fit(kind: &Kind, value: &Value) -> Value {
    match kind {
        Text(max) => match value {
            Value::String(text) => cut(text, *max).into(),
            Value::Number(n) => n.to_string().into(),
            _ => "".into(),
        },
        Number => value.as_f64().filter(|n| n.is_finite()).map_or_else(|| 0.into(), |n| if n.fract() == 0.0 && n.abs() < 9e15 { Value::from(n as i64) } else { Value::from(n) }),
        One(words) => value.as_str().and_then(|text| words.iter().find(|word| **word == text)).unwrap_or(&words[0]).to_string().into(),
        Flag => (*value == true).into(),
        Input => trim(value, 3),
        Object(parts) => Value::Object(parts.iter().map(|(name, kind)| ((*name).to_owned(), fit(kind, &value[name]))).collect()),
        Maybe(parts) if value.is_object() => fit(&Object(parts), value),
        Maybe(_) => Value::Null,
        List(max, kind) => {
            let all = value.as_array().map_or(&[][..], Vec::as_slice);
            all[all.len().saturating_sub(*max)..].iter().map(|one| fit(kind, one)).collect::<Vec<_>>().into()
        }
    }
}

/// Lo que se le pasa a una herramienta sale recortado, como en los demás agentes
fn trim(value: &Value, depth: u8) -> Value {
    match value {
        Value::String(text) => cut(text, 2000).into(),
        Value::Array(_) | Value::Object(_) if depth == 0 => "…".into(),
        Value::Array(all) => all.iter().take(20).map(|one| trim(one, depth - 1)).collect::<Vec<_>>().into(),
        Value::Object(all) => Value::Object(all.iter().take(20).map(|(name, one)| (cut(name, 60), trim(one, depth - 1))).collect()),
        other => other.clone(),
    }
}

/// Una conversación de un plugin mientras su programa está en marcha
#[derive(Default)]
pub struct Told {
    data: Map<String, Value>,
    /// Lo que cuenta él de su propio turno; lo que no, se deduce
    own: [bool; 3],
    /// Lo que ha dicho en el turno, y desde dónde enseñarlo
    pub said: String,
    pub from: usize,
    turns: u64,
    turn_is_new: bool,
}

const TURN: usize = 0;
const PACE: usize = 1;
const FINAL: usize = 2;

impl Told {
    /// Junta lo nuevo con lo que ya había y devuelve la conversación entera
    pub fn hear(&mut self, app: &str, set: &Map<String, Value>, said: Option<&str>, now: i64) -> Map<String, Value> {
        if self.data.is_empty() {
            self.data = SESSION.iter().map(|(name, kind)| ((*name).to_owned(), fit(kind, &Value::Null))).collect();
            self.data.insert("app".into(), app.into());
        }
        let (was_busy, before) = (self.busy(), self.turn().to_owned());
        let old = self.data["tools"].take();
        self.data["tools"] = old.clone();
        self.own[TURN] |= set.contains_key("turn");
        self.own[FINAL] |= set.contains_key("final");
        self.own[PACE] |= set.get("pace").is_some_and(|pace| pace["phase"].is_string());
        for (name, kind) in SESSION {
            match (*name, set.get(*name)) {
                // Las capturas se mandan aparte: así no puede nombrar las de otro
                (_, None) | ("images", _) => {}
                // Puede decir solo los tokens, y el resto se deduce
                ("pace", Some(pace)) if !self.own[PACE] => self.data["pace"]["tokens"] = fit(&Number, &pace["tokens"]),
                (name, Some(value)) => _ = self.data.insert(name.to_owned(), fit(kind, value)),
            }
        }
        let busy = self.busy();
        if !self.own[TURN] {
            if busy && !was_busy {
                self.turns += 1;
                self.data.insert("turn".into(), json!({ "id": format!("{now}-{}", self.turns), "at": now, "end": 0, "reason": "" }));
            } else if was_busy && !busy {
                self.data["turn"]["end"] = now.into();
                self.data["turn"]["reason"] = "answer".into();
            }
        }
        self.turn_is_new = self.turn() != before;
        if self.turn_is_new {
            self.said.clear();
            self.from = 0;
        }
        if self.data["turn"]["end"] != 0 && self.data["turn"]["reason"] == "" {
            self.data["turn"]["reason"] = "answer".into();
        }
        let wrote = said.is_some_and(|said| self.say(said));
        self.fill_tools(&old, now);
        if !self.own[PACE] {
            let phase = match () {
                () if self.data["status"] == "waiting" => "you",
                () if !busy => "",
                () if self.data["tools"].as_array().is_some_and(|tools| tools.iter().any(|t| t["end"] == 0)) => "tool",
                () if wrote => "write",
                () if self.data["pace"]["phase"] == "write" && said.is_none() => "write",
                () => "think",
            };
            let pace = &mut self.data["pace"];
            if self.turn_is_new {
                pace["spent"] = fit(&SPENT, &Value::Null);
            } else if pace["phase"] != phase && let Some(before) = pace["phase"].as_str().filter(|phase| !phase.is_empty()).map(str::to_owned) {
                pace["spent"][&before] = (pace["spent"][&before].as_i64().unwrap_or(0) + now - pace["at"].as_i64().unwrap_or(now)).into();
            }
            if self.turn_is_new || pace["phase"] != phase {
                pace["phase"] = phase.into();
                pace["at"] = now.into();
            }
        }
        let turn = &self.data["turn"];
        if !self.own[FINAL] && turn["end"] != 0 && !turn.is_null() && matches!(turn["reason"].as_str(), Some("answer" | "error")) {
            let answer = self.said[self.from..].trim();
            self.data["final"] = if answer.is_empty() { Value::Null } else { json!({ "text": cut(answer, 100_000), "at": turn["end"] }) };
        }
        self.data.clone()
    }

    /// Una captura suya, que la tarjeta ya puede pedir
    pub fn picture(&mut self, id: &str, tool: &str, at: i64) -> Map<String, Value> {
        if let Some(images) = self.data.get_mut("images").and_then(Value::as_array_mut) {
            images.push(json!({ "id": id, "tool": cut(tool, 120), "at": at }));
            let extra = images.len().saturating_sub(12);
            images.drain(..extra);
        }
        self.data.clone()
    }

    pub fn turn(&self) -> &str {
        self.data.get("turn").and_then(|t| t["id"].as_str()).unwrap_or_default()
    }

    fn busy(&self) -> bool {
        self.data.get("status").is_some_and(|status| status != "idle")
    }

    /// Lo último que ha escrito. Un mensaje nuevo se añade al turno; el mismo que crece, crece.
    fn say(&mut self, said: &str) -> bool {
        let said = &said[..said.char_indices().nth(MAX_SAID).map_or(said.len(), |(at, _)| at)];
        if self.said[self.from..] == *said || said.trim().is_empty() {
            return false;
        }
        if !said.starts_with(&self.said[self.from..]) && !self.said.is_empty() {
            // De un turno larguísimo basta con lo último
            if self.said.len() > 4 * MAX_SAID {
                self.said.clear();
            } else {
                self.said.push_str("\n\n");
            }
            self.from = self.said.len();
        }
        self.said.truncate(self.from);
        self.said.push_str(said);
        true
    }

    /// Una herramienta sin hora empieza la primera vez que se nombra, y la que ya no sigue acaba ahora
    fn fill_tools(&mut self, old: &Value, now: i64) {
        let turn = Value::from(self.turn());
        for tool in self.data.get_mut("tools").and_then(Value::as_array_mut).into_iter().flatten() {
            let known = old.as_array().into_iter().flatten().find(|t| t["id"] == tool["id"] && t["id"] != "");
            for name in ["turn", "at", "end"] {
                if (tool[name] == 0 || tool[name] == "") && let Some(known) = known {
                    tool[name] = known[name].clone();
                }
            }
            if tool["turn"] == "" {
                tool["turn"] = turn.clone();
            }
            if tool["at"] == 0 {
                tool["at"] = now.into();
            }
            if tool["status"] == "" {
                tool["status"] = if tool["end"] == 0 { "running" } else { "ok" }.into();
            }
            if tool["status"] != "running" && tool["end"] == 0 {
                tool["end"] = now.into();
            }
        }
    }
}

/// Lo gastado de la cuenta con la que trabaja
pub fn limits(value: &Value) -> Value {
    fit(&List(2, &LIMIT), value)
}

/// Un permiso o una pregunta de un plugin, con la forma que espera la tarjeta
pub fn request(value: &Value) -> Option<Value> {
    const REQUEST: Kind = Object(&[("tool", Text(120)), ("kind", One(&["permission", "question", "plan"])), ("agent", Text(120)), ("at", Number)]);
    const QUESTION: Kind = Object(&[("question", Text(600)), ("header", Text(60)), ("multiSelect", Flag), ("options", List(12, &Object(&[("label", Text(200)), ("description", Text(600))])))]);
    let mut all = fit(&REQUEST, value);
    all["rules"] = json!([]);
    all["input"] = if all["kind"] == "question" {
        let questions = fit(&List(8, &QUESTION), &value["input"]["questions"]);
        if questions.as_array().is_none_or(Vec::is_empty) {
            return None;
        }
        json!({ "questions": questions })
    } else {
        // Lo que hay que dar por bueno se enseña entero. Si no cabe, no se pregunta.
        if value["input"].to_string().len() > MAX_ASK || !value["input"].is_object() {
            return None;
        }
        value["input"].clone()
    };
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn con_lo_minimo_ya_hay_turno_tiempo_y_respuesta() {
        let mut told = Told::default();
        let s = told.hear("eco", &set(json!({ "name": "Arregla el inicio" })), None, 1000);
        assert_eq!((&s["app"], &s["status"], &s["turn"], &s["tools"]), (&json!("eco"), &json!("idle"), &Value::Null, &json!([])));
        let s = told.hear("eco", &set(json!({ "status": "busy" })), None, 2000);
        assert_eq!((&s["turn"]["at"], &s["turn"]["end"], &s["pace"]["phase"]), (&json!(2000), &json!(0), &json!("think")));
        let s = told.hear("eco", &set(json!({ "tools": [{ "id": "a", "name": "Bash", "input": { "command": "ls" } }] })), Some("Miro"), 3000);
        assert_eq!((&s["pace"]["phase"], &s["tools"][0]["at"], &s["tools"][0]["status"]), (&json!("tool"), &json!(3000), &json!("running")));
        assert_eq!(s["tools"][0]["turn"], s["turn"]["id"]);
        let s = told.hear("eco", &set(json!({ "tools": [{ "id": "a", "name": "Bash", "status": "ok" }] })), Some("Ya está"), 4000);
        assert_eq!((&s["tools"][0]["at"], &s["tools"][0]["end"]), (&json!(3000), &json!(4000)), "recuerda cuándo empezó");
        let s = told.hear("eco", &set(json!({ "status": "idle" })), None, 5000);
        assert_eq!((&s["turn"]["end"], &s["turn"]["reason"], &s["pace"]["phase"]), (&json!(5000), &json!("answer"), &json!("")));
        assert_eq!(s["final"], json!({ "text": "Ya está", "at": 5000 }), "solo lo último que ha dicho");
        assert_eq!(told.said, "Miro\n\nYa está");

        assert_eq!((&s["pace"]["spent"]["think"], &s["pace"]["spent"]["tool"], &s["pace"]["spent"]["write"]), (&json!(1000), &json!(1000), &json!(1000)), "en qué se ha ido el tiempo");

        let first = s["turn"]["id"].clone();
        let s = told.hear("eco", &set(json!({ "status": "busy" })), None, 6000);
        assert_ne!(s["turn"]["id"], first, "otro encargo es otro turno, y así vuelve a avisar");
        assert_eq!((&*told.said, &s["pace"]["spent"]["think"]), ("", &json!(0)));
        let s = told.hear("eco", &set(json!({ "pace": { "tokens": 120 } })), None, 7000);
        assert_eq!((&s["pace"]["tokens"], &s["pace"]["phase"]), (&json!(120), &json!("think")), "puede decir solo los tokens");
    }

    #[test]
    fn lo_que_cuenta_el_plugin_manda_sobre_lo_deducido() {
        let mut told = Told::default();
        let turn = json!({ "id": "t9", "at": 10, "end": 20, "reason": "aborted" });
        let s = told.hear("eco", &set(json!({ "status": "idle", "turn": turn, "final": null })), Some("a medias"), 99);
        assert_eq!((&s["turn"], &s["final"]), (&turn, &Value::Null));
    }

    #[test]
    fn el_mismo_mensaje_crece_y_otro_se_anade() {
        let mut told = Told::default();
        for said in ["Ho", "Hola", "Hola", "Sigo", ""] {
            told.hear("eco", &set(json!({ "status": "busy" })), Some(said), 1);
        }
        assert_eq!((&*told.said, &told.said[told.from..]), ("Hola\n\nSigo", "Sigo"));
    }

    #[test]
    fn un_dato_raro_no_rompe_nada() {
        let mut told = Told::default();
        let odd = json!({
            "status": "volando", "tools": "ninguna", "tasks": [3, null, { "subject": 7, "status": "x" }], "turn": "ayer", "limits": [{ "percentUsed": "mucho" }],
            "name": ["a"], "app": "claude", "transcript": "C:\\Users\\yo\\secreto.jsonl", "project": "p".repeat(5000), "__proto__": { "x": 1 },
        });
        let s = told.hear("eco", &set(odd), None, 1);
        assert_eq!((&s["status"], &s["tools"], &s["turn"], &s["name"]), (&json!("idle"), &json!([]), &Value::Null, &json!("")));
        assert_eq!(s["app"], "eco", "no se hace pasar por otro");
        assert!(!s.contains_key("transcript") && !s.contains_key("__proto__"), "ni señala archivos");
        assert_eq!(s["tasks"][2], json!({ "id": "", "subject": "7", "active": "", "status": "pending" }));
        assert_eq!(s["project"].as_str().unwrap().chars().count(), 121);
        assert_eq!(s["limits"][0]["percentUsed"], 0);
    }

    #[test]
    fn un_permiso_se_ensena_entero_o_no_se_pide() {
        let ask = |input: Value| request(&json!({ "kind": "permission", "tool": "Bash", "input": input, "rules": ["todo"] }));
        let long = "x".repeat(5000);
        assert_eq!(ask(json!({ "command": long })).unwrap()["input"]["command"], long);
        assert_eq!(ask(json!({ "command": "ls" })).unwrap()["rules"], json!([]), "no puede proponer reglas para siempre");
        assert!(ask(json!({ "command": "x".repeat(500_000) })).is_none());
        assert!(ask(json!("ls")).is_none());
        assert!(request(&json!({ "kind": "question", "input": {} })).is_none());
        let q = request(&json!({ "kind": "question", "input": { "questions": [{ "question": "¿Cuál?", "options": [{ "label": "Uno" }] }] } })).unwrap();
        assert_eq!(q["input"]["questions"][0]["options"][0], json!({ "label": "Uno", "description": "" }));
    }
}
