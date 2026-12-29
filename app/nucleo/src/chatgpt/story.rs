//! De lo que ChatGPT apunta en el archivo de una conversación a lo que enseña la tarjeta, con las
//! mismas palabras que usa el plugin de Claude. Cada paso se apunta al terminar; de los que están
//! en marcha solo se sabe lo que ha pedido el modelo.

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use bytes::Bytes;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::code;
use crate::score::millis;

const MAX_TOOLS: usize = 40;
const MAX_STEPS: usize = 60;
const MAX_IMAGES: usize = 12;
/// Lo que se enseña de un comando mientras se ejecuta
const MAX_COMMAND: usize = 300;

/// Quién lanzó a un subagente y cómo se llama
struct Origin {
    parent: String,
    name: String,
    role: String,
    review: bool,
}

pub struct Picture {
    pub id: String,
    pub mime: String,
    pub bytes: Bytes,
}

#[derive(Clone, Serialize)]
struct Tool {
    id: String,
    name: String,
    input: Value,
    turn: String,
    at: i64,
    end: i64,
    status: &'static str,
    /// La petición del modelo de la que sale: un programa puede usar varias herramientas
    #[serde(skip)]
    call: String,
}

#[derive(Clone, Default, Serialize)]
struct Turn {
    id: String,
    at: i64,
    end: i64,
    reason: String,
}

#[derive(Clone, Serialize)]
struct Step {
    at: i64,
    ms: i64,
    wait: i64,
    think: i64,
    chars: usize,
    tokens: i64,
}

/// En qué se va el tiempo del turno, igual que en `plugin/hooks/pace.js`
#[derive(Clone, Default, Serialize)]
struct Pace {
    tokens: i64,
    phase: &'static str,
    at: i64,
    spent: Map<String, Value>,
    steps: Vec<Step>,
}

impl Pace {
    fn enter(&mut self, phase: &'static str, at: i64) {
        if !self.phase.is_empty() {
            let spent = self.spent.get(self.phase).and_then(Value::as_i64).unwrap_or(0) + (at - self.at).max(0);
            self.spent.insert(self.phase.into(), spent.into());
        }
        (self.phase, self.at) = (phase, at.max(self.at));
    }
}

#[derive(Default)]
pub struct Story {
    id: String,
    origin: Option<Origin>,
    /// Hora de lo último que ha pasado
    pub last: i64,
    /// Cuáles de los mensajes que le ha dejado Steerbar ha leído desde la última vez que se miró
    pub heard: Vec<String>,
    /// Imágenes que la tarjeta aún no tiene
    pub pictures: Vec<Picture>,
    tools: Vec<Tool>,
    cwd: String,
    title: String,
    model: String,
    turn: Option<Turn>,
    /// Todo lo que ha dicho en el turno y dónde empieza su último mensaje
    text: String,
    from: usize,
    end: Option<(String, i64)>,
    plan: Vec<Value>,
    goal: Option<Value>,
    images: Vec<Value>,
    context: Value,
    /// Cuándo ha resumido la conversación para que quepa. Codex solo lo apunta al acabar.
    folded: i64,
    limits: Vec<Value>,
    limits_at: i64,
    pace: Pace,
    /// La pregunta que espera tu respuesta en ChatGPT: la llamada y lo que pregunta
    asking: Option<(String, Vec<Value>)>,
    /// Las llamadas con las que maneja el ordenador y no han acabado
    driving: Vec<String>,
    /// Hasta cuándo se le deja sitio después de la última
    drove: i64,
    /// Las que deja hechas sin pararse. Se contestan con un mensaje cualquiera.
    questions: Vec<Value>,
    /// Cuándo se hizo la última consulta al modelo y qué ha contestado hasta ahora
    asked: i64,
    first: i64,
    chars: usize,
}

impl Story {
    pub fn started(&self) -> bool {
        self.turn.is_some()
    }

    pub fn busy(&self) -> bool {
        self.turn.as_ref().is_some_and(|t| t.end == 0)
    }

    /// Lo has parado, y no va a seguir hasta que le escribas en ChatGPT
    pub fn stopped(&self) -> bool {
        self.turn.as_ref().is_some_and(|t| t.reason == "aborted")
    }

    /// Cuándo empezó el último turno
    pub fn since(&self) -> i64 {
        self.turn.as_ref().map_or(0, |t| t.at)
    }

    /// La conversación que la lanzó, si es de un subagente
    pub fn parent(&self) -> Option<&String> {
        self.origin.as_ref().map(|o| &o.parent).filter(|id| !id.is_empty())
    }

    pub fn is_helper(&self) -> bool {
        self.origin.is_some()
    }

    pub fn is_review(&self) -> bool {
        self.origin.as_ref().is_some_and(|o| o.review)
    }

    /// El turno, lo que ha dicho en él y dónde empieza el último mensaje, contado como JavaScript
    pub fn spoken(&self) -> (&str, &str, usize) {
        (self.turn.as_ref().map_or("", |t| &t.id), &self.text, self.text[..self.from].encode_utf16().count())
    }

    /// What was already there has just been read. Screenshots are kept: the card can tell from the time that
    /// they aren't new.
    pub fn catch_up(&mut self) {
        self.heard.clear();
    }

    /// Lo que enseña la tarjeta, contando lo que hacen sus subagentes
    pub fn state(&self, helpers: &[&Story]) -> Map<String, Value> {
        let all = || std::iter::once(self).chain(helpers.iter().copied().filter(|s| !s.is_review()));
        let plan = if self.plan.is_empty() { self.goal.iter().cloned().collect() } else { self.plan.clone() };
        let pens: Vec<Value> = all().filter(|s| s.busy() && s.pace.phase == "think").map(|s| json!({ "id": s.id, "chars": 0, "think": 0, "since": s.pace.at })).collect();
        let mut pace = Pace { tokens: all().map(|s| s.pace.tokens).sum(), steps: all().flat_map(|s| s.pace.steps.clone()).collect(), ..self.pace.clone() };
        pace.steps.sort_by_key(|s| s.at);
        keep_last(&mut pace.steps, MAX_STEPS);
        let mut images: Vec<&Value> = all().flat_map(|s| &s.images).collect();
        images.sort_by_key(|i| i["at"].as_i64());
        keep_last(&mut images, MAX_IMAGES);
        let mut agents: Vec<Value> = helpers.iter().filter(|s| s.busy() || s.last >= self.since()).filter_map(|s| s.as_agent(&self.id)).collect();
        agents.sort_by(|x,y| x["id"].as_str().cmp(&y["id"].as_str()));
        let state = json!({
            "app": "chatgpt",
            "project": self.cwd.rsplit(['/', '\\']).next(),
            "cwd": self.cwd,
            "title": self.title,
            "model": self.model,
            "status": if !self.busy() { "idle" } else if self.asking.is_none() { "busy" } else { "waiting" },
            "waitingFor": if self.asking.is_none() { "" } else { "input needed" },
            "asking": self.asking.as_ref().map(|(_, questions)| questions),
            "questions": self.questions,
            "turn": self.turn,
            "pace": pace,
            "pens": pens,
            "tools": self.tools,
            "agents": agents,
            "tasks": plan,
            "images": images,
            "context": self.context,
            "folded": self.folded,
            "limits": self.limits,
            "limitsAt": self.limits_at,
            "final": self.end.as_ref().map(|(text, at)| json!({ "text": text, "at": at })),
        });
        let Value::Object(state) = state else { unreachable!() };
        state
    }

    /// Cómo se ve un subagente desde la conversación principal
    fn as_agent(&self, main: &str) -> Option<Value> {
        let (origin, turn) = (self.origin.as_ref()?, self.turn.as_ref()?);
        let status = match (turn.end, &*turn.reason) {
            (0, _) => "running",
            (_, "answer") => "completed",
            (_, "aborted") => "stopped",
            _ => "failed",
        };
        let tool = self.tools.iter().rev().find(|t| t.end == 0).map(|t| json!({ "name": t.name, "input": t.input }));
        let parent = if origin.parent == main { "" } else { &origin.parent };
        let mut agent = json!({ "id": self.id, "type": origin.role, "name": origin.name, "parent": parent, "at": turn.at, "status": status, "end": turn.end, "tool": tool });
        if origin.review {
            agent["review"] = true.into();
        }
        Some(agent)
    }

    /// Una línea del archivo
    pub fn take(&mut self, row: &Value) {
        let Some(at) = row["timestamp"].as_str().and_then(millis) else { return };
        self.last = self.last.max(at);
        let p = &row["payload"];
        // De una revisión automática solo interesa su ciclo de vida. No es una
        // conversación, una respuesta, ni una solicitud de permiso al usuario.
        if self.is_review() {
            if row["type"] == "event_msg" {
                match text(&p["type"]) {
                    "task_started" => self.turn_started(text(&p["turn_id"]), at),
                    "task_complete" => self.turn_ended(if p["error"].is_null() { "answer" } else { "error" }, "", at),
                    "turn_aborted" => self.turn_ended("aborted", "", at),
                    _ => {}
                }
            }
            return;
        }
        match (text(&row["type"]), text(&p["type"])) {
            ("session_meta", _) => self.meet(p),
            ("turn_context", _) => self.model = text(&p["model"]).to_owned(),
            ("compacted", _) => self.folded = at,
            ("token_usage_record", _) => {
                self.step_done(&p["usage"], at);
                self.pace.tokens = p["thread_token_usage"]["output_tokens"].as_i64().unwrap_or(self.pace.tokens);
            }
            ("event_msg", "task_started") => self.turn_started(text(&p["turn_id"]), at),
            ("event_msg", "task_complete") => {
                let error = text(&p["error"]["message"]);
                let last = if error.is_empty() { text(&p["last_agent_message"]) } else { error };
                self.turn_ended(if error.is_empty() { "answer" } else { "error" }, last, at);
            }
            ("event_msg", "turn_aborted") => {
                let cut = matches!(text(&p["reason"]), "interrupted" | "replaced" | "review_ended");
                self.turn_ended(if cut { "aborted" } else { "error" }, "", at);
            }
            ("event_msg", "token_count") => self.measure(p, at),
            ("event_msg", "thread_goal_updated") => self.aim(&p["goal"]),
            ("event_msg", "item_completed") => self.item(&p["item"], p["started_at_ms"].as_i64().unwrap_or(at), p["completed_at_ms"].as_i64().unwrap_or(at)),
            // Así lo apuntaban las versiones anteriores
            ("event_msg", "user_message") => self.hear(text(&p["message"]), ""),
            ("event_msg", "agent_message") => self.say(text(&p["message"]), at, at),
            ("response_item", "function_call") => {
                let (name, written) = (full_name(p), text(&p["arguments"]));
                if if code::is_typing(&name) { code::calls_sky(written) } else { code::drives(written) } {
                    self.driving.push(text(&p["call_id"]).to_owned());
                }
                self.call(text(&p["call_id"]), &name, serde_json::from_str(written).unwrap_or_default(), at);
            }
            ("response_item", "custom_tool_call") if text(&p["name"]) == "exec" => {
                let call = text(&p["call_id"]);
                if code::drives(text(&p["input"])) {
                    self.driving.push(call.to_owned());
                }
                for (n, one) in code::calls(text(&p["input"])).into_iter().enumerate() {
                    self.begin(&format!("{call}#{n}"), call, &one.name, &one.input, at);
                }
                self.pace.enter("tool", at);
            }
            ("response_item", "custom_tool_call") => self.call(text(&p["call_id"]), &full_name(p), p["input"].clone(), at),
            ("response_item", "function_call_output" | "custom_tool_call_output") => self.returned(text(&p["call_id"]), &p["output"], at),
            _ => {}
        }
    }

    /* ---------- Conversación y turnos ---------- */

    fn meet(&mut self, p: &Value) {
        // Una conversación que sale de otra lleva detrás la presentación de la primera
        if !self.id.is_empty() {
            return;
        }
        self.id = text(&p["id"]).to_owned();
        self.cwd = text(&p["cwd"]).to_owned();
        let source = &p["source"]["subagent"];
        let spawn = &source["thread_spawn"];
        let review = p["thread_source"] == "guardian_review" || source["other"] == "guardian" || source == "guardian";
        // Un chat bifurcado también puede tener padre. Solo la marca explícita
        // de subagente o revisión permite quitarle la pestaña propia.
        if review || !source.is_null() {
            let parent = [spawn, p].into_iter()
                .filter_map(|meta| meta["parent_thread_id"].as_str())
                .find(|id| !id.is_empty() && *id != self.id)
                .unwrap_or_default();
            let path = text(&spawn["agent_path"]).rsplit('/').next().unwrap_or_default().replace('_', " ");
            let name = if review {
                "Guardian".to_owned()
            } else if !path.is_empty() {
                path
            } else {
                [&spawn["agent_nickname"], &p["agent_nickname"], &source["other"]].into_iter()
                    .filter_map(Value::as_str).find(|s| !s.is_empty()).unwrap_or_default().to_owned()
            };
            self.origin = Some(Origin { parent: parent.to_owned(), name, role: text(&spawn["agent_role"]).to_owned(), review });
        }
    }

    fn turn_started(&mut self, id: &str, at: i64) {
        self.turn = Some(Turn { id: id.to_owned(), at, ..Turn::default() });
        self.text.clear();
        self.from = 0;
        self.pace.spent.clear();
        self.pace.phase = "";
        self.wait_for_model(at);
        // Un plan acabado es del encargo anterior
        if self.plan.iter().all(|t| t["status"] == "completed") {
            self.plan.clear();
        }
    }

    fn turn_ended(&mut self, reason: &str, last: &str, at: i64) {
        self.pace.enter("", at);
        self.asking = None;
        self.driving.clear();
        self.drove = 0;
        for tool in self.tools.iter_mut().filter(|t| t.end == 0) {
            (tool.end, tool.status) = (at, "stopped");
        }
        if reason != "aborted" {
            let last = if last.is_empty() { &self.text[self.from..] } else { last };
            self.end = Some((last.to_owned(), at));
        }
        if let Some(turn) = &mut self.turn {
            (turn.end, turn.reason) = (at, reason.to_owned());
        }
    }

    fn hear(&mut self, said: &str, id: &str) {
        if self.title.is_empty() {
            self.title = clip(said, 90);
        }
        self.questions.clear();
        self.heard.push(id.to_owned());
    }

    fn ask(&mut self, id: &str, questions: &[Value]) {
        let questions: Vec<Value> = questions.iter().map(|q| question(&q["title"], &q["options"])).collect();
        self.questions.push(json!({ "id": format!("{}-{id}", self.id), "questions": questions }));
    }

    fn say(&mut self, said: &str, from: i64, to: i64) {
        if said.trim().is_empty() || self.text[self.from..] == *said {
            return;
        }
        if !self.text.is_empty() {
            self.text.push_str("\n\n");
        }
        self.from = self.text.len();
        self.text.push_str(said);
        if self.first == 0 {
            self.first = from;
        }
        self.chars += said.encode_utf16().count();
        if self.busy() && self.pace.phase == "think" {
            self.pace.enter("write", from);
            self.pace.enter("think", to);
        }
    }

    /* ---------- Medidas ---------- */

    fn wait_for_model(&mut self, at: i64) {
        self.pace.enter("think", at);
        (self.asked, self.first, self.chars) = (at, 0, 0);
    }

    fn step_done(&mut self, usage: &Value, at: i64) {
        let count = |name: &str| usage[name].as_i64().unwrap_or(0);
        let think = if count("reasoning_output_tokens") > 0 && self.first > 0 { (self.first - self.asked).max(0) } else { 0 };
        self.pace.steps.push(Step { at, ms: (at - self.asked).max(0), wait: 0, think, chars: self.chars, tokens: count("output_tokens") });
        keep_last(&mut self.pace.steps, MAX_STEPS);
    }

    fn measure(&mut self, p: &Value, at: i64) {
        let info = &p["info"];
        if let (Some(tokens), Some(window)) = (info["last_token_usage"]["total_tokens"].as_i64(), info["model_context_window"].as_i64()) {
            let percent = (tokens as f64 / window.max(1) as f64 * 1000.0).round() / 10.0;
            self.context = json!({ "percent": percent, "tokens": tokens, "window": window });
        }
        let limits = &p["rate_limits"];
        let known: Vec<Value> = [&limits["primary"], &limits["secondary"]].into_iter().filter_map(limit).collect();
        if !known.is_empty() {
            (self.limits, self.limits_at) = (known, at);
        }
    }

    /// El objetivo que persigue durante varios turnos: hace de plan si no hay otro
    fn aim(&mut self, goal: &Value) {
        let status = match text(&goal["status"]) {
            "complete" => "completed",
            "active" => "in_progress",
            _ => "pending",
        };
        self.goal = goal["objective"].as_str().map(|aim| json!({ "id": "1", "subject": aim, "active": "", "status": status }));
    }

    /* ---------- Herramientas ---------- */

    /// Está usando el ordenador. Entre un clic y el siguiente se lo piensa, y ahí tampoco hay que estorbarle.
    pub fn is_driving(&self, now: i64) -> bool {
        self.is_clicking() || now < self.drove
    }

    /// Y además lo está haciendo ahora mismo: la llamada no ha acabado
    pub fn is_clicking(&self) -> bool {
        !self.driving.is_empty()
    }

    fn call(&mut self, id: &str, name: &str, input: Value, at: i64) {
        self.begin(id, id, name, &input, at);
        self.pace.enter("tool", at);
    }

    fn begin(&mut self, id: &str, call: &str, name: &str, input: &Value, at: i64) {
        if name == "update_plan" {
            return self.plan_changed(&input["plan"]);
        }
        if name == "request_user_input" {
            let questions = input["questions"].as_array().into_iter().flatten();
            self.asking = Some((call.to_owned(), questions.map(|q| question(&q["question"], &q["options"])).collect()));
        }
        let Some((name, input)) = known(name, input) else { return };
        self.add(Tool { id: id.to_owned(), name, input, turn: self.turn_id(), at, end: 0, status: "running", call: call.to_owned() });
    }

    fn turn_id(&self) -> String {
        self.turn.as_ref().map(|t| t.id.clone()).unwrap_or_default()
    }

    fn add(&mut self, tool: Tool) {
        self.tools.push(tool);
        keep_last(&mut self.tools, MAX_TOOLS);
    }

    fn plan_changed(&mut self, plan: &Value) {
        // Si el plan se calcula en el programa no se sabe qué dice: se queda el de antes
        let steps: Option<Vec<Value>> = plan.as_array().into_iter().flatten().enumerate().map(|(n, t)| {
            Some(json!({ "id": (n + 1).to_string(), "subject": t["step"].as_str()?, "active": "", "status": t["status"].as_str()? }))
        }).collect();
        if let Some(steps) = steps.filter(|s| !s.is_empty()) {
            self.plan = steps;
        }
    }

    /// Un paso terminado
    fn item(&mut self, item: &Value, from: i64, to: i64) {
        match text(&item["type"]) {
            "UserMessage" => self.hear(&parts(&item["content"]), text(&item["client_id"])),
            "AgentMessage" => match item["questions"].as_array() {
                Some(questions) if !questions.is_empty() => self.ask(text(&item["id"]), questions),
                _ => self.say(&parts(&item["content"]), from, to),
            },
            "Plan" => self.say(text(&item["text"]), from, to),
            _ => {
                if text(&item["type"]) == "ImageGeneration" {
                    self.picture(text(&item["id"]), text(&item["result"]), to);
                }
                if let Some(done) = Action::of(item) {
                    self.end_tool(text(&item["id"]), done, from, to);
                }
            }
        }
    }

    /// Cierra la herramienta que ya se estaba enseñando o, si no se la vio empezar, la apunta entera
    fn end_tool(&mut self, id: &str, done: Action, from: i64, to: i64) {
        let same = |t: &Tool| match &*done.name {
            _ if t.id == id => true,
            "Bash" | "PowerShell" => t.input["command"].as_str().is_some_and(|c| !c.is_empty() && done.command.contains(c.trim_end_matches('…'))),
            "Edit" | "Write" => matches!(&*t.name, "Edit" | "Write"),
            name => t.name == name,
        };
        match self.tools.iter_mut().find(|t| t.end == 0 && same(t)) {
            Some(tool) => (tool.at, tool.end, tool.status) = (from, to, done.status),
            None => {
                let tool = Tool { id: id.to_owned(), name: done.name, input: done.input, turn: self.turn_id(), at: from, end: to, status: done.status, call: String::new() };
                self.add(tool);
            }
        }
    }

    /// Lo que recibe el modelo de lo que pidió
    fn returned(&mut self, call: &str, output: &Value, at: i64) {
        let said = output.as_str().map_or_else(|| parts(output), str::to_owned);
        self.asking.take_if(|(asked, _)| asked == call);
        // El programa o el comando siguen: avisará cuando acaben
        let going = said.starts_with("Script running") || said.contains("Process running with session ID");
        if let Some(n) = self.driving.iter().position(|driving| driving == call) {
            self.drove = at + BETWEEN_CLICKS;
            // Sin nombre, la que se ha quedado en segundo plano: acaba cuando lo diga una espera
            if going { self.driving[n].clear() } else { _ = self.driving.remove(n) }
        } else if !going && self.tools.iter().any(|tool| tool.call == call && tool.name == "mcp__codex__wait") {
            self.driving.retain(|driving| !driving.is_empty());
        }
        let status = match &*said {
            said if said.starts_with("aborted by user") => "stopped",
            said if said.contains("CreateProcess") && said.contains("Rejected(") => "denied",
            said if said.starts_with("Script failed") => "error",
            _ => "ok",
        };
        if !going {
            for tool in self.tools.iter_mut().filter(|t| t.end == 0 && t.call == call) {
                (tool.end, tool.status) = (at, status);
            }
        }
        for (n, part) in output.as_array().into_iter().flatten().enumerate() {
            self.picture(&format!("{call}-{n}"), text(&part["image_url"]), at);
        }
        if self.busy() {
            self.wait_for_model(at);
        }
    }

    /// Una imagen escrita como `data:image/png;base64,…`, o solo la parte del final
    fn picture(&mut self, id: &str, data: &str, at: i64) {
        if data.len() > MAX_PICTURE {
            return;
        }
        let (head, body) = data.split_once(";base64,").unwrap_or(("data:image/png", data));
        let (Some(mime), Ok(bytes)) = (head.strip_prefix("data:"), BASE64_STANDARD.decode(body)) else { return };
        if bytes.is_empty() || !mime.starts_with("image/") {
            return;
        }
        let id = format!("{}-{id}", self.id);
        self.images.push(json!({ "id": id, "tool": VIEW, "at": at }));
        self.pictures.push(Picture { id, mime: mime.to_owned(), bytes: bytes.into() });
        keep_last(&mut self.pictures, MAX_IMAGES);
        keep_last(&mut self.images, MAX_IMAGES);
    }
}

/* ---------- Traducciones ---------- */

/// Lo que puede pensarse el siguiente clic
const BETWEEN_CLICKS: i64 = 60_000;

/// Escrita en base64 ocupa un tercio más: son capturas de hasta 8 MB
const MAX_PICTURE: usize = 11 * 1024 * 1024;

/// Una pregunta como las espera la tarjeta. Las opciones pueden venir solas o con su explicación.
fn question(title: &Value, options: &Value) -> Value {
    let options = options.as_array().into_iter().flatten().map(|o| json!({ "label": o["label"].as_str().or(o.as_str()) }));
    json!({ "question": title, "options": options.collect::<Vec<_>>() })
}

/// Las que no tienen nombre propio en la tarjeta van con el apellido de quien las pone
const VIEW: &str = "mcp__codex__view_image";
const DRAW: &str = "mcp__codex__generate_image";

/// Algo que ya ha hecho, con el nombre que lleva en la tarjeta
pub struct Action {
    pub name: String,
    input: Value,
    pub status: &'static str,
    /// El comando entero, en una línea
    command: String,
}

impl Action {
    /// Nada, si ese paso no es una herramienta
    pub fn of(item: &Value) -> Option<Self> {
        let mut command = String::new();
        let (name, input) = match text(&item["type"]) {
            "CommandExecution" => {
                let words: Vec<&str> = item["command"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let shell = words.first().map(|shell| shell.to_lowercase()).unwrap_or_default();
                command = flat(words.last().copied().unwrap_or_default());
                let name = if shell.contains("powershell") || shell.contains("pwsh") { "PowerShell" } else { "Bash" };
                (name.to_owned(), json!({ "command": clip(&command, MAX_COMMAND) }))
            }
            "FileChange" => {
                let changes = item["changes"].as_object().into_iter().flatten();
                let (name, input) = edit(changes.map(|(path, change)| (path.clone(), change["type"] == "add")).collect());
                (name.to_owned(), input)
            }
            "McpToolCall" => (format!("mcp__{}__{}", text(&item["server"]), text(&item["tool"])), shown(&item["arguments"])),
            "WebSearch" => ("WebSearch".to_owned(), json!({ "query": item["query"] })),
            "ImageView" => (VIEW.to_owned(), json!({ "path": item["path"] })),
            "ImageGeneration" => (DRAW.to_owned(), json!({})),
            _ => return None,
        };
        let status = match text(&item["status"]) {
            "declined" => "denied",
            "failed" => "error",
            _ if !item["error"].is_null() => "error",
            _ => "ok",
        };
        Some(Self { name, input, status, command })
    }
}

/// Cómo se llama en la tarjeta lo que ha pedido el modelo, y qué parte se enseña. Nada, si no es
/// trabajo que contar.
fn known(name: &str, input: &Value) -> Option<(String, Value)> {
    let shell = |command: &str| {
        let name = if cfg!(windows) { "PowerShell" } else { "Bash" };
        (name.to_owned(), json!({ "command": clip(command, MAX_COMMAND) }))
    };
    Some(match name {
        "exec_command" => shell(text(&input["cmd"])),
        "shell_command" => shell(text(&input["command"])),
        "shell" | "local_shell" => shell(input["command"].as_array().and_then(|words| words.last()).map_or("", text)),
        "apply_patch" => {
            let patch = input.as_str().unwrap_or_else(|| text(&input["input"]));
            let named = |line: &str, start: &str| line.strip_prefix(start).map(|path| path.trim().to_owned());
            let files = patch.lines().filter_map(|line| {
                named(line, "*** Add File: ").map(|p| (p, true)).or_else(|| named(line, "*** Update File: ").or_else(|| named(line, "*** Delete File: ")).map(|p| (p, false)))
            });
            let (name, input) = edit(files.collect());
            (name.to_owned(), input)
        }
        "view_image" => (VIEW.to_owned(), json!({ "path": input["path"] })),
        "image_gen" | "generate_image" => (DRAW.to_owned(), json!({})),
        "web_search" | "web__search" => ("WebSearch".to_owned(), json!({ "query": input["query"] })),
        "wait" | "sleep" | "write_stdin" => ("mcp__codex__wait".to_owned(), json!({})),
        "wait_agent" => ("mcp__codex__wait_agent".to_owned(), json!({})),
        // Los subagentes, las preguntas y los avisos se enseñan de otra manera
        "spawn_agent" | "send_message" | "followup_task" | "interrupt_agent" | "list_agents" | "close_agent" | "resume_agent" | "send_input" | "list_agent_models" => return None,
        "request_user_input" | "request_user_input_async" | "send_message_to_user_async" | "send_user_message_async" => return None,
        "create_goal" | "get_goal" | "update_goal" => return None,
        name if name.starts_with("mcp__") => (name.to_owned(), shown(input)),
        name => (format!("mcp__codex__{name}"), shown(input)),
    })
}

fn full_name(p: &Value) -> String {
    match text(&p["namespace"]) {
        server if server.starts_with("mcp__") => format!("{server}__{}", text(&p["name"])),
        _ => text(&p["name"]).to_owned(),
    }
}

/// Un parche puede tocar varios archivos: va el primero y cuántos más. La tarjeta lo dice en su idioma.
fn edit(files: Vec<(String, bool)>) -> (&'static str, Value) {
    let new = !files.is_empty() && files.iter().all(|(_, new)| *new);
    let mut input = json!({ "file_path": files.first().map_or("", |(path, _)| path) });
    if files.len() > 1 {
        input["more"] = (files.len() - 1).into();
    }
    (if new { "Write" } else { "Edit" }, input)
}

/// De lo que recibe una herramienta solo viaja lo que sirve para decir qué está haciendo
fn shown(input: &Value) -> Value {
    let fields = ["url", "query", "path", "name", "app", "reason"].into_iter().filter_map(|key| Some((key.to_owned(), clip(input[key].as_str()?, MAX_COMMAND).into())));
    Value::Object(fields.collect())
}

fn limit(window: &Value) -> Option<Value> {
    let kind = match window["window_minutes"].as_i64()? {
        ..=1440 => "five_hour",
        _ => "seven_day",
    };
    Some(json!({ "kind": kind, "percentUsed": window["used_percent"].as_f64()?, "resetsAt": window["resets_at"].as_i64().map(|s| s * 1000) }))
}

/// Los textos de un mensaje, que puede llevar también imágenes
fn parts(content: &Value) -> String {
    let texts: Vec<&str> = content.as_array().into_iter().flatten().filter_map(|part| part["text"].as_str()).collect();
    texts.join("\n")
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// En una sola línea
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clip(text: &str, max: usize) -> String {
    let line = flat(text);
    match line.char_indices().nth(max - 1) {
        Some((end, _)) if line[end..].chars().nth(1).is_some() => line[..end].to_owned() + "…",
        _ => line,
    }
}

fn keep_last<T>(list: &mut Vec<T>, max: usize) {
    list.drain(..list.len().saturating_sub(max));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Una línea a tantos segundos del principio
    fn row(second: i64, kind: &str, payload: Value) -> Value {
        json!({ "timestamp": format!("2026-12-23T10:{:02}:{:02}.000Z", second / 60, second % 60), "type": kind, "payload": payload })
    }

    fn event(second: i64, kind: &str, mut more: Value) -> Value {
        more["type"] = kind.into();
        row(second, "event_msg", more)
    }

    fn done(second: i64, item: Value) -> Value {
        event(second, "item_completed", json!({ "item": item, "started_at_ms": START + (second - 1) * 1000, "completed_at_ms": START + second * 1000 }))
    }

    fn said(second: i64, text: &str) -> Value {
        done(second, json!({ "type": "AgentMessage", "content": [{ "type": "Text", "text": text }] }))
    }

    fn program(second: i64, call: &str, source: &str) -> Value {
        row(second, "response_item", json!({ "type": "custom_tool_call", "name": "exec", "call_id": call, "input": source }))
    }

    fn output(second: i64, call: &str, output: Value) -> Value {
        row(second, "response_item", json!({ "type": "custom_tool_call_output", "call_id": call, "output": output }))
    }

    /// 2026-12-23T10:00:00Z
    const START: i64 = 1_798_020_000_000;

    fn story(rows: &[Value]) -> Story {
        let mut story = Story::default();
        story.take(&row(0, "session_meta", json!({ "id": "c1", "cwd": "C:\\Juegos\\nave" })));
        story.take(&event(0, "task_started", json!({ "turn_id": "t1" })));
        rows.iter().for_each(|row| story.take(row));
        story
    }

    fn tools(story: &Story) -> Vec<(String, String, &'static str)> {
        story.tools.iter().map(|t| (t.name.clone(), text(&t.input["command"]).to_owned() + text(&t.input["file_path"]), t.status)).collect()
    }

    #[test]
    fn cuenta_un_comando_desde_que_lo_pide_hasta_que_acaba() {
        let shell = if cfg!(windows) { "PowerShell" } else { "Bash" };
        let command = "cargo build\n  --release";
        let mut one = story(&[
            done(1, json!({ "type": "UserMessage", "client_id": "m1", "content": [{ "type": "text", "text": "Compila\nesto" }] })),
            said(2, "Voy."),
            program(3, "k1", &format!("tools.update_plan({{ plan: [{{ step: 'Compilar', status: 'in_progress' }}] }}); await tools.exec_command({{ cmd: {} }})", json!(command))),
        ]);
        assert!(one.busy());
        assert_eq!(tools(&one), [(shell.into(), "cargo build --release".into(), "running")]);
        assert_eq!((one.title.as_str(), one.heard.as_slice(), one.spoken()), ("Compila esto", ["m1".to_owned()].as_slice(), ("t1", "Voy.", 0)));
        assert_eq!(one.plan, [json!({ "id": "1", "subject": "Compilar", "active": "", "status": "in_progress" })]);

        // Lo que tarda mucho sigue en marcha aunque el programa ya haya contestado
        one.take(&output(5, "k1", json!("Script running with cell ID 3")));
        assert_eq!(tools(&one)[0].2, "running");
        one.take(&done(9, json!({ "type": "CommandExecution", "id": "exec-1", "command": ["pwsh.exe", "-Command", command], "status": "failed", "exit_code": 1 })));
        assert_eq!(tools(&one), [(shell.into(), "cargo build --release".into(), "error")], "es el mismo, aunque lo escriba en varias líneas");
        assert_eq!((one.tools[0].at, one.tools[0].end), (START + 8000, START + 9000));

        one.take(&said(10, "No compila."));
        one.take(&event(11, "task_complete", json!({ "last_agent_message": "No compila." })));
        let state = one.state(&[]);
        assert_eq!((&state["status"], &state["final"]["text"], &state["project"]), (&json!("idle"), &json!("No compila."), &json!("nave")));
        assert_eq!(one.spoken(), ("t1", "Voy.\n\nNo compila.", 6));
        assert!(!one.stopped());
    }

    #[test]
    fn al_pararlo_no_deja_nada_a_medias() {
        let one = story(&[
            program(1, "k1", "await tools.apply_patch('*** Begin Patch\\n*** Update File: a.rs\\n*** Add File: b.rs\\n*** End Patch')"),
            event(2, "turn_aborted", json!({ "reason": "interrupted" })),
        ]);
        assert_eq!(tools(&one), [("Edit".into(), "a.rs".into(), "stopped")]);
        assert_eq!(one.tools[0].input["more"], 1);
        assert!(one.stopped() && !one.busy());
        assert_eq!(one.state(&[])["final"], Value::Null);
    }

    #[test]
    fn dice_cuando_ha_resumido_la_conversacion() {
        let mut one = story(&[]);
        assert_eq!(one.state(&[])["folded"], 0);
        one.take(&row(5, "compacted", json!({ "message": "", "replacement_history": [] })));
        assert_eq!(one.state(&[])["folded"], one.last);
    }

    #[test]
    fn deja_las_preguntas_hasta_que_le_escribes() {
        let ask = json!({ "type": "AgentMessage", "id": "p1", "delivery": "async", "questions": [{ "title": "¿Idioma?", "options": ["Español", "Inglés"] }] });
        let mut one = story(&[done(1, ask)]);
        assert_eq!(one.state(&[])["questions"], json!([{ "id": "c1-p1", "questions": [{ "question": "¿Idioma?", "options": [{ "label": "Español" }, { "label": "Inglés" }] }] }]));
        one.take(&done(2, json!({ "type": "UserMessage", "content": [{ "type": "text", "text": "Español" }] })));
        assert_eq!(one.state(&[])["questions"], json!([]));

        // La que lo deja parado solo se puede contestar allí
        let ask = json!({ "questions": [{ "id": "q", "header": "Color", "question": "¿Qué color?", "options": [{ "label": "Rojo", "description": "Como el logo" }] }] });
        one.take(&row(3, "response_item", json!({ "type": "function_call", "name": "request_user_input", "call_id": "k2", "arguments": ask.to_string() })));
        let state = one.state(&[]);
        assert_eq!((&state["status"], &state["waitingFor"]), (&json!("waiting"), &json!("input needed")));
        assert_eq!(state["asking"], json!([{ "question": "¿Qué color?", "options": [{ "label": "Rojo" }] }]));
        one.take(&row(4, "response_item", json!({ "type": "function_call_output", "call_id": "k2", "output": "{}" })));
        assert_eq!((&one.state(&[])["status"], &one.state(&[])["asking"]), (&json!("busy"), &Value::Null));
    }

    #[test]
    fn distingue_lo_que_deniegas_de_lo_que_falla() {
        let fails = |why: &str| {
            let mut one = story(&[program(1, "k1", "await tools.exec_command({ cmd: 'del todo' })")]);
            one.take(&output(2, "k1", json!([{ "text": "Script failed\nOutput:\n" }, { "text": why }])));
            one.tools[0].status
        };
        assert_eq!(fails(r#"exec_command failed: CreateProcess { message: "Rejected(\"mejor no\")" }"#), "denied");
        assert_eq!(fails("ReferenceError: foo is not defined"), "error");
    }

    #[test]
    fn deja_sitio_mientras_usa_el_ordenador() {
        let mut one = story(&[program(1, "k1", "await tools.mcp__node_repl__js({ code: 'await sky.click({ x: 1, y: 2 })' })")]);
        assert!(one.is_driving(START + 3_600_000), "mientras no acabe");
        one.take(&program(2, "k2", "const { click } = sky; click()"));
        one.take(&output(3, "k2", json!("ok")));
        assert!(one.is_clicking(), "ha acabado la segunda, pero la primera no");
        one.take(&output(10, "k1", json!("ok")));
        assert!(!one.is_clicking() && one.is_driving(START + 40_000) && !one.is_driving(START + 71_000), "y un rato después");
        one.take(&event(20, "task_complete", json!({})));
        assert!(!one.is_driving(START + 21_000));
        one.take(&program(30, "k3", "await tools.exec_command({ cmd: 'rg sky src' })"));
        assert!(!one.is_clicking() && !one.is_driving(START + 31_000), "buscar una palabra no mueve el ratón");
    }

    #[test]
    fn guardian_solo_cuenta_como_revision_y_no_publica_su_contenido() {
        let main = story(&[said(1, "Respuesta de la persona que trabaja")]);
        let mut helper = Story::default();
        helper.take(&row(2, "session_meta", json!({
            "id": "review", "source": {"subagent": {"other": "guardian"}},
            "thread_source": "guardian_review", "parent_thread_id": "c1"
        })));
        helper.take(&event(2, "task_started", json!({"turn_id":"r"})));
        helper.take(&event(2, "agent_message", json!({"message":"datos internos"})));
        helper.take(&row(3, "token_usage_record", json!({"thread_token_usage":{"output_tokens":5000}})));
        assert_eq!(helper.parent().map(String::as_str), Some("c1"));
        let active = main.state(&[&helper]);
        assert_eq!(active["agents"][0]["review"], true);
        assert_eq!(active["agents"][0]["status"], "running");
        assert_eq!(active["pace"], main.state(&[])["pace"]);
        assert_eq!(active["pens"], main.state(&[])["pens"]);
        helper.take(&event(4, "task_complete", json!({"last_agent_message":r#"{"risk_level":"low","outcome":"allow"}"#})));
        assert_eq!(helper.spoken().1, "");
        let after = main.state(&[&helper]);
        assert_eq!(after["agents"][0]["status"], "completed");
        assert_eq!(after["final"], Value::Null);
        assert!(!serde_json::to_string(&after).unwrap().contains("risk_level"));
    }

    #[test]
    fn reconoce_revisiones_sin_padre_y_respeta_las_bifurcaciones_del_usuario() {
        for meta in [
            json!({"id":"review", "thread_source":"guardian_review"}),
            json!({"id":"review", "source":{"subagent":{"other":"guardian"}}}),
        ] {
            let mut s = Story::default();
            s.take(&row(0,"session_meta",meta));
            assert!(s.is_helper() && s.is_review());
            assert!(s.parent().is_none());
        }
        let mut fork = Story::default();
        fork.take(&row(0,"session_meta",json!({"id":"fork","parent_thread_id":"c1","source":"vscode"})));
        fork.take(&event(1,"task_started",json!({"turn_id":"t"})));
        fork.take(&event(2,"task_complete",json!({"last_agent_message":"Guardian review y risk_level"})));
        assert!(!fork.is_helper());
        assert_eq!(fork.state(&[])["final"]["text"],"Guardian review y risk_level");
    }

    #[test]
    fn un_hijo_con_padre_en_la_raiz_conserva_su_nombre() {
        let mut s = Story::default();
        s.take(&row(0, "session_meta", json!({"id":"h", "parent_thread_id":"c1", "source":{"subagent":{"thread_spawn":{"agent_path":"/root/pruebas"}}}})));
        s.take(&event(1,"task_started",json!({"turn_id":"t"})));
        assert_eq!(s.parent().map(String::as_str),Some("c1"));
        assert_eq!(s.as_agent("c1").unwrap()["name"],"pruebas");
        assert!(!s.is_review());
    }

    #[test]
    fn an_unnamed_child_reports_an_empty_name() {
        // The card provides the word, in each person's language
        let mut s = Story::default();
        s.take(&row(0, "session_meta", json!({"id":"h", "source":{"subagent":{"thread_spawn":{"parent_thread_id":"c1"}}}})));
        s.take(&event(1, "task_started", json!({"turn_id":"t"})));
        assert_eq!(s.as_agent("c1").unwrap()["name"], "");
    }

    #[test]
    fn suma_a_sus_subagentes_y_guarda_las_capturas() {
        let mut helper = Story::default();
        helper.take(&row(1, "session_meta", json!({ "id": "c2", "source": { "subagent": { "thread_spawn": { "parent_thread_id": "c1", "agent_path": "/root/mirar_readme", "agent_role": "explorer" } } } })));
        helper.take(&event(1, "task_started", json!({ "turn_id": "t2" })));
        helper.take(&program(2, "k1", "await tools.exec_command({ cmd: 'ls' })"));
        helper.take(&row(3, "token_usage_record", json!({ "usage": { "output_tokens": 50 }, "thread_token_usage": { "output_tokens": 50 } })));
        assert_eq!(helper.parent().map(String::as_str), Some("c1"));

        let picture = json!([{ "type": "input_image", "image_url": "data:image/png;base64,aG9sYQ==" }]);
        let mut one = story(&[
            row(1, "token_usage_record", json!({ "usage": { "output_tokens": 100 }, "thread_token_usage": { "output_tokens": 100 } })),
            program(2, "k1", "image(await tools.view_image({ path: 'C:/foto.png' }))"),
            output(3, "k1", picture),
            event(4, "token_count", json!({ "info": { "last_token_usage": { "total_tokens": 95_000 }, "model_context_window": 475_000 }, "rate_limits": { "primary": { "used_percent": 12.5, "window_minutes": 300, "resets_at": 1_798_027_200 } } })),
        ]);
        let state = one.state(&[&helper]);
        assert_eq!(state["agents"], json!([{ "id": "c2", "type": "explorer", "name": "mirar readme", "parent": "", "at": START + 1000, "status": "running", "end": 0, "tool": { "name": if cfg!(windows) { "PowerShell" } else { "Bash" }, "input": { "command": "ls" } } }]));
        assert_eq!((&state["pace"]["tokens"], &state["context"]["percent"]), (&json!(150), &json!(20.0)));
        assert_eq!(state["limits"], json!([{ "kind": "five_hour", "percentUsed": 12.5, "resetsAt": 1_798_027_200_000_i64 }]));
        assert_eq!(state["images"], json!([{ "id": "c1-k1-0", "tool": VIEW, "at": START + 3000 }]));
        assert_eq!((one.pictures.len(), &one.pictures[0].bytes[..], &*one.pictures[0].mime), (1, &b"hola"[..], "image/png"));

        // When Steerbar opens and the turn is already over, they are still there
        one.take(&event(5, "task_complete", json!({})));
        one.catch_up();
        assert_eq!((one.pictures.len(), one.images.len()), (1, 1));
    }

    #[test]
    fn una_linea_rara_no_lo_para() {
        let mut one = story(&[]);
        for payload in [json!(null), json!([]), json!({ "type": "item_completed" }), json!({ "type": "custom_tool_call", "name": "exec" }), json!({ "type": "function_call_output", "output": 3 }), json!({ "type": "token_count", "info": null })] {
            for kind in ["event_msg", "response_item", "session_meta", "turn_context", "token_usage_record", "cosa_nueva"] {
                one.take(&row(1, kind, payload.clone()));
            }
        }
        one.take(&json!("nada"));
        assert!(one.busy());
    }
}
