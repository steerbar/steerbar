//! Lo que el servicio sabe antes de que se guarde el turno. La transcripción manda al terminar.

use serde_json::{Value, json};

use crate::story;

#[derive(Default)]
pub struct Live {
    said: String,
    segment: Value,
    running: Vec<Value>,
    agents: Vec<Value>,
    tasks: Option<Value>,
    context: Value,
    tokens: u64,
    pub waiting: Option<String>,
}

impl Live {
    pub fn hear(&mut self, kind: &str, event: &Value) {
        let data = &event["data"];
        let text = event["text"].as_str().unwrap_or_default();
        let now = (crate::now() * 1000.0) as i64;
        match kind {
            "message.start" => {
                self.said.clear();
                self.tokens = 0;
                self.running.clear();
                self.agents.clear();
                self.waiting = None;
            }
            "message.delta" => {
                if self.segment != event["segment"] {
                    self.said.clear();
                    self.segment = event["segment"].clone();
                }
                if self.said.len() < 400_000 {
                    self.said.push_str(text);
                }
            }
            "message.interim" | "message.complete" => {
                if !text.is_empty() {
                    text.clone_into(&mut self.said);
                }
                self.segment = json!(-1);
                if kind == "message.complete" {
                    self.running.clear();
                    self.waiting = None;
                }
            }
            "session.usage" => {
                if let Some(tokens) = data["last_turn_tokens"].as_u64() {
                    self.tokens = tokens;
                }
                let used = data["context_tokens"].as_u64().or_else(|| data["context_used"].as_u64());
                let limit = data["context_length"].as_u64().or_else(|| data["context_max"].as_u64());
                if let (Some(used), Some(limit @ 1..)) = (used, limit) {
                    self.context = json!({"tokens":used, "window":limit, "percent":used.min(limit).saturating_mul(100)/limit});
                }
            }
            "external" => {
                self.waiting = Some(if event["kind"] == "clarify" { "input needed" } else { "permission prompt" }.into());
            }
            "settled" => self.waiting = None,
            "tool.start" | "tool.complete" => {
                self.running.retain(|t| t["id"] != data["tool_id"]);
                if kind == "tool.start" && self.running.len() < 12 {
                    let (name, input) = story::tool(data["name"].as_str().unwrap_or_default(), &data["args"]);
                    self.running.push(json!({"id":data["tool_id"], "name":name, "input":input, "at":now, "end":0, "status":"running"}));
                }
            }
            "subagent.start" | "subagent.tool" | "subagent.progress" | "subagent.complete" => {
                let Some(id) = data["subagent_id"].as_str().filter(|id| !id.is_empty()) else { return };
                let agent = match self.agents.iter().position(|a| a["id"] == id) {
                    Some(i) => &mut self.agents[i],
                    None if self.agents.len() < 40 => {
                        self.agents.push(json!({"id":id, "name":data["goal"], "parent":data["parent_id"], "at":now, "end":0, "status":"running"}));
                        self.agents.last_mut().unwrap()
                    }
                    None => return,
                };
                if kind == "subagent.complete" {
                    agent["end"] = now.into();
                    agent["tool"] = Value::Null;
                    agent["status"] = match data["status"].as_str() {
                        Some("failed" | "error" | "timeout") => "failed",
                        Some("stopped" | "cancelled" | "interrupted") => "stopped",
                        _ => "completed",
                    }.into();
                } else if let Some(tool) = data["tool_name"].as_str() {
                    agent["tool"] = json!({"name": story::tool(tool, &Value::Null).0, "input":{}});
                }
            }
            _ => {}
        }
        if data["todos"].is_array() && (kind == "todo.updated" || (kind == "tool.complete" && data["name"] == "todo")) {
            self.tasks = Some(story::tasks(&data["todos"]));
        }
    }

    pub fn show<'a>(&'a self, state: &mut Value, saved: &'a str) -> &'a str {
        state["context"] = self.context.clone();
        state["pace"] = json!({"tokens":self.tokens});
        let busy = state["status"] != "idle";
        if let Some(tasks) = &self.tasks && (busy || state["tasks"] == json!([])) {
            state["tasks"] = tasks.clone();
        }
        state["agents"] = self.agents.clone().into();
        if !busy {
            return saved;
        }
        if let Some(waiting) = &self.waiting {
            state["status"] = "waiting".into();
            state["waitingFor"] = waiting.clone().into();
        }
        if let Some(tools) = state["tools"].as_array_mut() {
            for tool in &self.running {
                if !tools.iter().any(|known| known["id"] == tool["id"]) {
                    tools.push(tool.clone());
                }
            }
        }
        if self.said.is_empty() { saved } else { &self.said }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_servicio_adelanta_los_pasos_y_la_base_cierra_el_turno() {
        let mut live = Live::default();
        live.hear("session.usage", &json!({"data":{"last_turn_tokens":40,"context_tokens":500,"context_length":2000}}));
        live.hear("message.delta", &json!({"text":"Ho","segment":0}));
        live.hear("message.delta", &json!({"text":"la","segment":0}));
        live.hear("todo.updated", &json!({"data":{"todos":[{"id":2,"content":"Leer","status":"in_progress"}]}}));
        live.hear("tool.start", &json!({"data":{"name":"read_file","tool_id":"t","args":{"path":"a"}}}));
        live.hear("subagent.start", &json!({"data":{"subagent_id":"s","goal":"Buscar"}}));
        let mut state = json!({"status":"busy","tools":[]});
        assert_eq!(live.show(&mut state, ""), "Hola");
        live.show(&mut state, "");
        assert_eq!(state["tools"].as_array().unwrap().len(), 1);
        assert_eq!(state["tools"][0]["name"], "Read");
        assert_eq!(state["tasks"][0]["id"], "2");
        assert_eq!(state["context"]["percent"], 25);
        assert_eq!(state["pace"]["tokens"], 40);
        assert_eq!(state["agents"][0]["name"], "Buscar");
        state["status"] = "idle".into();
        assert_eq!(live.show(&mut state, "Adiós"), "Adiós");
    }
}
