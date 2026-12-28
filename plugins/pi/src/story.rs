//! De las líneas de una conversación de Pi a lo que enseña la tarjeta

use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// Tras un fallo, Pi lo vuelve a intentar él solo. Hasta que pase esto no se da por parado.
const RETRY: i64 = 10_000;
/// Pi no dice que se ha cerrado a mitad. Si pasa esto callado, o esto otro con un comando en marcha,
/// es que ya no está.
const QUIET: i64 = 10 * 60_000;
const QUIET_TOOL: i64 = 60 * 60_000;
const MAX_TOOLS: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Now {
    /// Le toca al modelo
    #[default]
    Thinking,
    Done,
    Stopped,
    Failed,
}

#[derive(Default)]
struct Turn {
    id: String,
    at: i64,
    /// Lo último que se ha apuntado
    last: i64,
    now: Now,
    /// Cada vez que falla y sigue es, para quien mira, un turno nuevo
    retries: u32,
    tools: Vec<Value>,
    said: String,
}

#[derive(Default)]
pub struct Story {
    id: String,
    cwd: String,
    name: String,
    first: String,
    model: String,
    tokens: i64,
    turn: Turn,
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

fn time_of(entry: &Value) -> i64 {
    let at = entry["timestamp"].as_str().and_then(|text| OffsetDateTime::parse(text, &Rfc3339).ok());
    at.map_or(0, |at| (at.unix_timestamp_nanos() / 1_000_000) as i64)
}

/// Pi llama a sus herramientas a su manera. La tarjeta ya sabe contar estas.
fn tool(name: &str, input: &Value) -> (String, Value) {
    let path = || input["path"].clone();
    let (name, input) = match name {
        "bash" => ("Bash", json!({ "command": input["command"] })),
        "read" => ("Read", json!({ "file_path": path() })),
        "write" => ("Write", json!({ "file_path": path(), "content": input["content"] })),
        "edit" => ("Edit", match input["edits"].as_array().and_then(|all| all.first()) {
            Some(first) => json!({ "file_path": path(), "old_string": first["oldText"], "new_string": first["newText"] }),
            None => json!({ "file_path": path(), "old_string": input["oldText"], "new_string": input["newText"] }),
        }),
        "grep" => ("Grep", json!({ "pattern": input["pattern"] })),
        "find" => ("Glob", json!({ "pattern": input["pattern"] })),
        "ls" => ("Paso", json!({ "description": format!("Mirar la carpeta {}", path().as_str().unwrap_or(".")) })),
        other => (other, input.clone()),
    };
    (name.to_owned(), input)
}

impl Story {
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Ya se le ha pedido algo
    pub fn is_ready(&self) -> bool {
        !self.id.is_empty() && !self.turn.id.is_empty()
    }

    pub fn take(&mut self, entry: &Value) {
        let of = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        match entry["type"].as_str() {
            Some("session") => {
                self.id = of(&entry["id"]);
                self.cwd = of(&entry["cwd"]);
            }
            Some("session_info") => self.name = of(&entry["name"]),
            Some("model_change") => self.model = of(&entry["modelId"]),
            Some("message") => self.message(entry),
            _ => {}
        }
    }

    fn message(&mut self, entry: &Value) {
        let (message, at) = (&entry["message"], time_of(entry));
        let text = text_of(&message["content"]);
        let turn = &mut self.turn;
        match message["role"].as_str() {
            Some("user") => {
                if self.first.is_empty() {
                    self.first = text.trim().chars().take(400).collect();
                }
                *turn = Turn { id: entry["id"].as_str().unwrap_or_default().to_owned(), at, last: at, ..Turn::default() };
            }
            Some("assistant") => {
                if turn.now == Now::Failed {
                    turn.retries += 1;
                }
                turn.last = at;
                if let Some(model) = message["model"].as_str() {
                    model.clone_into(&mut self.model);
                }
                self.tokens += message["usage"]["output"].as_i64().unwrap_or_default();
                if !text.trim().is_empty() {
                    turn.said = text;
                }
                for call in message["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "toolCall") {
                    let (name, input) = tool(call["name"].as_str().unwrap_or_default(), &call["arguments"]);
                    turn.tools.push(json!({ "id": call["id"], "name": name, "input": input, "at": at, "end": 0, "status": "running" }));
                }
                turn.tools.drain(..turn.tools.len().saturating_sub(MAX_TOOLS));
                turn.now = match message["stopReason"].as_str() {
                    Some("stop" | "length") => Now::Done,
                    Some("aborted") => Now::Stopped,
                    Some("error") => Now::Failed,
                    _ => Now::Thinking,
                };
            }
            Some("toolResult") => {
                turn.last = at;
                if let Some(tool) = turn.tools.iter_mut().find(|tool| tool["id"] == message["toolCallId"]) {
                    tool["end"] = at.into();
                    tool["status"] = if message["isError"] == true { "error" } else { "ok" }.into();
                }
            }
            _ => {}
        }
    }

    /// Cómo está ahora y lo último que ha escrito
    pub fn tell(&self, now: i64) -> (Value, &str) {
        let turn = &self.turn;
        let working = turn.tools.iter().any(|tool| tool["end"] == 0);
        let quiet = now - turn.last;
        let reason = match turn.now {
            Now::Done => "answer",
            Now::Stopped => "aborted",
            Now::Failed if quiet > RETRY => "error",
            Now::Failed => "",
            Now::Thinking if quiet > if working { QUIET_TOOL } else { QUIET } => "aborted",
            Now::Thinking => "",
        };
        let mut tools = turn.tools.clone();
        if !reason.is_empty() {
            // Lo que quedaba a medias se ha parado con él
            for tool in tools.iter_mut().filter(|tool| tool["end"] == 0) {
                tool["end"] = turn.last.into();
                tool["status"] = "stopped".into();
            }
        }
        let first = self.first.lines().next().unwrap_or_default();
        let short = first.split_whitespace().take(8).collect::<Vec<_>>().join(" ");
        let name = [&*self.name, &*short, "Conversación de Pi"].into_iter().find(|name| !name.is_empty()).unwrap_or_default();
        let id = if turn.retries == 0 { turn.id.clone() } else { format!("{}+{}", turn.id, turn.retries) };
        let state = json!({
            "name": name,
            "title": self.first,
            "project": self.cwd.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default(),
            "cwd": self.cwd,
            "model": self.model,
            "status": if reason.is_empty() { "busy" } else { "idle" },
            "turn": { "id": id, "at": turn.at, "end": if reason.is_empty() { 0 } else { turn.last }, "reason": reason },
            "tools": tools,
            "pace": { "tokens": self.tokens },
        });
        (state, &turn.said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: i64 = 1_798_247_365_000;

    /// Una conversación, con cada línea un segundo después de la anterior
    fn story(messages: &[Value]) -> Story {
        let mut story = Story::default();
        story.take(&json!({ "type": "session", "id": "s1", "cwd": "C:\\Users\\yo\\juego" }));
        for (n, message) in messages.iter().enumerate() {
            let at = OffsetDateTime::from_unix_timestamp(START / 1000 + n as i64).unwrap().format(&Rfc3339).unwrap();
            story.take(&json!({ "type": "message", "id": format!("m{n}"), "timestamp": at, "message": message }));
        }
        story
    }

    fn user(text: &str) -> Value {
        json!({ "role": "user", "content": text })
    }

    fn says(text: &str, stop: &str) -> Value {
        json!({ "role": "assistant", "content": [{ "type": "text", "text": text }], "model": "glimmer", "stopReason": stop, "usage": { "output": 10 } })
    }

    fn calls(id: &str, name: &str, arguments: Value) -> Value {
        json!({ "role": "assistant", "content": [{ "type": "toolCall", "id": id, "name": name, "arguments": arguments }], "stopReason": "toolUse", "usage": { "output": 5 } })
    }

    fn result(id: &str, bad: bool) -> Value {
        json!({ "role": "toolResult", "toolCallId": id, "isError": bad, "content": [] })
    }

    #[test]
    fn un_turno_entero_con_su_tiempo_y_su_respuesta() {
        let s = story(&[user("Arregla el inicio\nque va lento"), calls("c1", "bash", json!({ "command": "ls", "timeout": 5 })), result("c1", false), says("Listo", "stop")]);
        let (state, said) = s.tell(START + 9000);
        assert_eq!(said, "Listo");
        assert_eq!(state["turn"], json!({ "id": "m0", "at": START, "end": START + 3000, "reason": "answer" }));
        assert_eq!((&state["name"], &state["project"], &state["model"], &state["status"]), (&json!("Arregla el inicio"), &json!("juego"), &json!("glimmer"), &json!("idle")));
        assert_eq!(state["tools"], json!([{ "id": "c1", "name": "Bash", "input": { "command": "ls" }, "at": START + 1000, "end": START + 2000, "status": "ok" }]));
        assert_eq!(state["pace"]["tokens"], 15);
    }

    #[test]
    fn cada_mensaje_tuyo_es_otro_turno() {
        let s = story(&[user("uno"), says("Hecho", "stop"), user("dos")]);
        let (state, said) = s.tell(START + 3000);
        assert_eq!((&state["turn"]["id"], &state["turn"]["at"], &state["status"], said), (&json!("m2"), &json!(START + 2000), &json!("busy"), ""));
        assert_eq!(state["name"], "uno", "el nombre es lo primero que le pediste");
    }

    #[test]
    fn un_fallo_no_es_una_respuesta() {
        let s = story(&[user("uno"), says("", "error")]);
        assert_eq!(s.tell(START + 2000).0["status"], "busy", "Pi lo vuelve a intentar solo");
        assert_eq!(s.tell(START + 60_000).0["turn"]["reason"], "error");
        let s = story(&[user("uno"), says("", "error"), says("Ahora sí", "stop")]);
        let state = s.tell(START + 60_000).0;
        assert_eq!((&state["turn"]["id"], &state["turn"]["reason"]), (&json!("m0+1"), &json!("answer")), "si se dio por parado, vuelve a avisar");
        assert_eq!(story(&[user("uno"), says("a med", "aborted")]).tell(START + 2000).0["turn"]["reason"], "aborted");
    }

    #[test]
    fn si_se_cierra_a_mitad_no_se_queda_trabajando_para_siempre() {
        let s = story(&[user("uno"), calls("c1", "read", json!({ "path": "a.txt" }))]);
        assert_eq!(s.tell(START + QUIET * 2).0["status"], "busy", "un comando puede tardar");
        let state = s.tell(START + QUIET_TOOL * 2).0;
        assert_eq!((&state["status"], &state["turn"]["reason"], &state["tools"][0]["status"]), (&json!("idle"), &json!("aborted"), &json!("stopped")));
        assert_eq!(story(&[user("uno")]).tell(START + QUIET * 2).0["status"], "idle");
    }

    #[test]
    fn las_herramientas_se_llaman_como_las_conoce_la_tarjeta() {
        let edit = tool("edit", &json!({ "path": "a.rs", "edits": [{ "oldText": "uno", "newText": "dos" }] }));
        assert_eq!(edit, ("Edit".into(), json!({ "file_path": "a.rs", "old_string": "uno", "new_string": "dos" })));
        assert_eq!(tool("find", &json!({ "pattern": "*.rs" })).0, "Glob");
        assert_eq!(tool("ls", &json!({ "path": "src" })), ("Paso".into(), json!({ "description": "Mirar la carpeta src" })));
        assert_eq!(tool("mi_herramienta", &json!({ "x": 1 })), ("mi_herramienta".into(), json!({ "x": 1 })));
    }

    #[test]
    fn lo_que_no_es_un_mensaje_no_estorba() {
        let mut s = story(&[user("uno"), says("Hecho", "stop")]);
        for entry in [json!({ "type": "compaction", "summary": "Resumen" }), json!({ "type": "usage" }), json!(3), json!({ "type": "message", "message": { "role": "system", "content": "x" } })] {
            s.take(&entry);
        }
        s.take(&json!({ "type": "session_info", "name": "Mi sesión" }));
        let (state, said) = s.tell(START + 5000);
        assert_eq!((&state["name"], said, &state["status"]), (&json!("Mi sesión"), "Hecho", &json!("idle")));
    }
}
