//! De lo que hay en la base de Hermes a lo que enseña la tarjeta

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::base::Session;

const MAX_TOOLS: usize = 12;
const MAX_POINTS: usize = 60;
const MAX_POINT: usize = 300;

/// Un mensaje de la base
#[derive(Default)]
pub struct Line {
    pub id: i64,
    pub role: String,
    pub content: String,
    /// Las herramientas que pide, y a cuál contesta
    pub calls: String,
    pub call: String,
    pub at: i64,
    pub kind: String,
    pub finish: String,
}

impl Line {
    /// Con este mensaje empieza un turno. Los avisos internos y lo que se le dice sobre la marcha, no.
    pub fn starts(&self) -> bool {
        self.role == "user" && matches!(&*self.kind, "" | "auto_continue" | "process_complete")
    }

    fn is_shown(&self) -> bool {
        !matches!(&*self.kind, "hidden" | "model_switch" | "session_meta")
    }
}

/// Cómo está una conversación y lo último que ha escrito
pub fn tell(session: &Session, lines: &[Line]) -> (Value, String) {
    let from = lines.iter().rposition(Line::starts).unwrap_or(0);
    let turn: Vec<&Line> = lines[from..].iter().filter(|line| line.is_shown()).collect();
    let busy = session.lease.is_some();
    let answer = turn.iter().rev().find(|line| line.role == "assistant" && !line.content.trim().is_empty() && line.kind != "failed_turn");
    let last = turn.iter().rev().find(|line| line.role != "user");
    let reason = match last {
        _ if busy => "",
        Some(line) if line.kind == "failed_turn" => "error",
        Some(line) if line.role == "assistant" && line.finish != "interrupted" && !line.content.trim().is_empty() => "answer",
        _ => "aborted",
    };
    let mut tools = tools_of(&turn);
    let end = turn.last().map_or((session.last * 1000.0) as i64, |line| line.at);
    // Se ha parado con algo a medias
    for tool in tools.iter_mut().filter(|tool| !busy && tool["end"] == 0) {
        tool["end"] = end.into();
        tool["status"] = "stopped".into();
    }
    let asks = tools.iter().rev().find(|tool| tool["end"] == 0 && tool["name"] == "AskUserQuestion").map(|tool| tool["input"]["questions"].clone());
    let first = lines.iter().find(|line| line.starts()).map_or("", |line| line.content.lines().next().unwrap_or_default());
    let short = first.split_whitespace().take(8).collect::<Vec<_>>().join(" ");
    let name = [&*session.title, &*short, "Conversación de Hermes"].into_iter().find(|name| !name.trim().is_empty()).unwrap_or_default();
    let started = lines.get(from).filter(|line| line.starts());
    let mut state = json!({
        "name": name,
        "title": session.title,
        "project": session.cwd.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default(),
        "cwd": session.cwd,
        "model": session.model,
        "status": if !busy { "idle" } else if asks.is_some() { "waiting" } else { "busy" },
        "waitingFor": if asks.is_some() { "input needed" } else { "" },
        "asking": asks.unwrap_or(json!([])),
        "tasks": plan_of(lines),
        "tools": tools,
        "turn": null,
    });
    if busy || started.is_some() {
        state["turn"] = json!({
            "id": started.map_or("turno".to_owned(), |line| line.id.to_string()),
            "at": started.map_or(end, |line| line.at), "end": if busy { 0 } else { end }, "reason": reason,
        });
    }
    (state, answer.map(|line| line.content.clone()).unwrap_or_default())
}

/// Una llamada y su resultado son una sola herramienta
fn tools_of(turn: &[&Line]) -> Vec<Value> {
    let mut tools: Vec<Value> = Vec::new();
    for line in turn {
        if line.role == "tool" {
            if let Some(tool) = tools.iter_mut().find(|tool| tool["id"] == *line.call) {
                tool["end"] = line.at.into();
                tool["status"] = if failed(&line.content) { "error" } else { "ok" }.into();
            }
            continue;
        }
        let calls: Value = serde_json::from_str(&line.calls).unwrap_or_default();
        for call in calls.as_array().into_iter().flatten() {
            let Some(name) = call["function"]["name"].as_str() else { continue };
            let input = serde_json::from_str(call["function"]["arguments"].as_str().unwrap_or_default()).unwrap_or(json!({}));
            let id = call["id"].as_str().or(call["call_id"].as_str()).unwrap_or_default();
            let (name, input) = tool(name, &input);
            tools.push(json!({ "id": id, "name": name, "input": input, "at": line.at, "end": 0, "status": "running" }));
        }
    }
    tools.drain(..tools.len().saturating_sub(MAX_TOOLS));
    tools
}

/// Si ha fallado lo dice en el primer nivel del resultado, no dentro de la salida
fn failed(content: &str) -> bool {
    let Ok(Value::Object(result)) = serde_json::from_str(content) else { return false };
    result.get("error").is_some_and(|e| !e.is_null() && *e != "" && *e != false)
        || result.get("success").is_some_and(|s| *s == false)
        || result.get("status").and_then(Value::as_str).is_some_and(|s| matches!(s, "error" | "failed" | "timeout"))
}

/// Su lista de tareas, tal como la dejó la última vez. Solo vale lo que contesta su herramienta: el resultado de
/// otra puede ser una página de internet con la forma de una lista.
fn plan_of(lines: &[Line]) -> Value {
    let calls = lines.iter().filter_map(|line| serde_json::from_str::<Value>(&line.calls).ok());
    let own: HashSet<String> = calls.flat_map(|calls| calls.as_array().cloned().unwrap_or_default()).filter(|call| call["function"]["name"] == "todo").filter_map(|call| Some(call["id"].as_str().or(call["call_id"].as_str())?.to_owned())).collect();
    let list = lines.iter().rev().filter(|line| line.role == "tool" && own.contains(&line.call)).find_map(|line| {
        let result: Value = serde_json::from_str(&line.content).ok()?;
        (result["todos"].is_array() && result["summary"].is_object()).then(|| result["todos"].clone())
    });
    tasks(list.as_ref().unwrap_or(&Value::Null))
}

pub fn tasks(list: &Value) -> Value {
    let points = list.as_array().into_iter().flatten().filter(|one| one["status"] != "cancelled");
    points.take(MAX_POINTS).map(|one| {
        let what: String = one["content"].as_str().unwrap_or_default().chars().take(MAX_POINT).collect();
        let id = one["id"].as_str().map(str::to_owned).unwrap_or_else(|| one["id"].to_string());
        json!({ "id": id, "subject": what, "active": what, "status": one["status"] })
    }).collect::<Vec<_>>().into()
}

/// Hermes llama a sus herramientas a su manera. Las que la tarjeta ya sabe contar van con el nombre
/// que ella conoce, y de las demás se dice qué hacen.
pub fn tool(name: &str, input: &Value) -> (String, Value) {
    let or = |names: &[&str]| names.iter().map(|name| &input[*name]).find(|value| !value.is_null()).cloned().unwrap_or("".into());
    let step = |what: &str| {
        let mut all = json!({ "description": what });
        if let (Some(all), Some(input)) = (all.as_object_mut(), input.as_object()) {
            all.extend(input.iter().filter(|(name, _)| *name != "description").map(|(name, value)| (name.clone(), value.clone())));
        }
        ("Paso", all)
    };
    let (name, input) = match name {
        "terminal" => ("Bash", input.clone()),
        "read_file" => ("Read", json!({ "file_path": or(&["path", "file_path"]) })),
        "write_file" => ("Write", json!({ "file_path": or(&["path", "file_path"]), "content": or(&["content"]) })),
        "patch" if input["old_string"].is_string() => ("Edit", json!({ "file_path": or(&["path", "file_path"]), "old_string": input["old_string"], "new_string": or(&["new_string"]) })),
        "patch" => step("Cambiar archivos"),
        "search_files" => ("Grep", json!({ "pattern": or(&["pattern", "query"]) })),
        "web_search" => ("WebSearch", json!({ "query": or(&["query"]) })),
        "web_extract" => ("WebFetch", json!({ "url": input["urls"][0].as_str().unwrap_or(input["url"].as_str().unwrap_or_default()) })),
        "browser_navigate" => ("WebFetch", json!({ "url": or(&["url"]) })),
        "skill_view" => ("Skill", json!({ "name": or(&["name"]) })),
        "delegate_task" => ("Agent", json!({ "description": or(&["goal", "description"]) })),
        "clarify" => {
            let questions = input["questions"].as_array().map(Vec::as_slice).unwrap_or(std::slice::from_ref(input));
            let list: Vec<_> = questions.iter().filter(|q| q["question"].is_string()).map(|q| {
                let options: Vec<_> = q["choices"].as_array().into_iter().flatten().map(|c| json!({ "label": c })).collect();
                json!({ "question":q["question"], "options":options })
            }).collect();
            ("AskUserQuestion", json!({ "questions":list }))
        }
        // Lleva la cuenta del trabajo, pero no es trabajo
        "todo" => ("TodoWrite", json!({})),
        "tool_search" | "tool_describe" => ("ToolSearch", json!({})),
        "execute_code" => step("Ejecutar código"),
        "vision_analyze" => step("Mirar una imagen"),
        "image_generate" => step("Crear una imagen"),
        "text_to_speech" => step("Crear un audio"),
        "computer_use" => step("Usar el ordenador"),
        "memory" => step("Apuntar algo en su memoria"),
        "session_search" => step("Buscar en otras conversaciones"),
        "skill_manage" => step("Preparar una skill"),
        "process" | "process_manage" => step("Mirar un programa que ha dejado en marcha"),
        "cronjob" => step("Programar una tarea"),
        other if other.starts_with("browser_") => step("Usar el navegador"),
        other => (other, input.clone()),
    };
    (name.to_owned(), input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::tests::{NOW, base};

    const START: i64 = NOW as i64 * 1000;

    fn call(id: &str, name: &str, arguments: Value) -> String {
        format!("tool_calls = '{}'", json!([{ "id": id, "function": { "name": name, "arguments": arguments.to_string() } }]).to_string().replace('\'', "''"))
    }

    fn result(id: &str) -> String {
        format!("tool_call_id = '{id}'")
    }

    #[test]
    fn un_turno_entero_con_su_tiempo_y_su_respuesta() {
        let base = base();
        base.session("s1", NOW + 3.0, "");
        base.say("s1", NOW - 50.0, "user", "Lo de antes", "");
        base.say("s1", NOW - 40.0, "assistant", "Hecho", "finish_reason = 'stop'");
        base.say("s1", NOW, "user", "Arregla el inicio", "");
        base.say("s1", NOW + 1.0, "assistant", "", &call("c1", "terminal", json!({ "command": "ls" })));
        base.say("s1", NOW + 2.0, "tool", r#"{"output":"error: nada","exit_code":0}"#, &result("c1"));
        base.lease("s1", NOW + 99.0);
        let (open, _) = base.open_sessions(NOW + 2.0).unwrap();
        let crate::base::Conversation { state, said, .. } = &open[0];
        assert_eq!((&state["status"], &state["turn"], &**said), (&json!("busy"), &json!({ "id": "3", "at": START, "end": 0, "reason": "" }), ""));
        assert_eq!(state["tools"], json!([{ "id": "c1", "name": "Bash", "input": { "command": "ls" }, "at": START + 1000, "end": START + 2000, "status": "ok" }]));
        assert_eq!((&state["name"], &state["project"], &state["model"]), (&json!("Título"), &json!("juego"), &json!("opus")));

        base.say("s1", NOW + 3.0, "assistant", "Listo", "finish_reason = 'stop'");
        base.lease("s1", NOW);
        let (open, _) = base.open_sessions(NOW + 3.0).unwrap();
        assert_eq!((&open[0].state["turn"]["end"], &open[0].state["turn"]["reason"], &*open[0].said), (&json!(START + 3000), &json!("answer"), "Listo"));
    }

    #[test]
    fn pararlo_o_que_falle_no_es_una_respuesta() {
        for (content, more, reason) in [("A med", "finish_reason = 'interrupted'", "aborted"), ("No he podido", "display_kind = 'failed_turn'", "error"), ("", "", "aborted"), ("Listo", "", "answer")] {
            let base = base();
            base.session("s1", NOW, "");
            base.say("s1", NOW, "user", "Hazlo", "");
            base.say("s1", NOW + 1.0, "assistant", content, more);
            assert_eq!(base.open_sessions(NOW + 2.0).unwrap().0[0].state["turn"]["reason"], reason);
        }
    }

    #[test]
    fn lo_interno_no_se_ensena_ni_empieza_turnos() {
        let base = base();
        base.session("s1", NOW, "");
        base.say("s1", NOW, "user", "Hazlo", "");
        base.say("s1", NOW + 1.0, "user", "cambio de modelo", "display_kind = 'model_switch'");
        base.say("s1", NOW + 2.0, "user", "y date prisa", "display_kind = 'steer'");
        base.say("s1", NOW + 3.0, "assistant", "Listo", "");
        base.say("s1", NOW + 4.0, "assistant", "nota interna", "display_kind = 'hidden'");
        let crate::base::Conversation { state, said, .. } = base.open_sessions(NOW + 5.0).unwrap().0.remove(0);
        assert_eq!((&state["turn"]["id"], &*said), (&json!("1"), "Listo"));
    }

    #[test]
    fn si_te_pregunta_algo_se_nota() {
        let base = base();
        base.session("s1", NOW, "");
        base.lease("s1", NOW + 99.0);
        base.say("s1", NOW, "user", "Hazlo", "");
        base.say("s1", NOW + 1.0, "assistant", "", &call("c1", "clarify", json!({ "question": "¿Cuál?", "choices": ["Rojo", "Azul"] })));
        let state = base.open_sessions(NOW + 2.0).unwrap().0.remove(0).state;
        assert_eq!((&state["status"], &state["waitingFor"]), (&json!("waiting"), &json!("input needed")));
        assert_eq!(state["asking"], json!([{ "question": "¿Cuál?", "options": [{ "label": "Rojo" }, { "label": "Azul" }] }]));
        base.say("s1", NOW + 3.0, "tool", "{}", &result("c1"));
        assert_eq!(base.open_sessions(NOW + 4.0).unwrap().0[0].state["status"], "busy");
    }

    #[test]
    fn su_lista_de_tareas_es_el_plan() {
        let base = base();
        base.session("s1", NOW, "");
        base.say("s1", NOW, "user", "Hazlo", "");
        base.say("s1", NOW + 1.0, "assistant", "", &call("c1", "todo", json!({})));
        let todos = json!({ "todos": [{ "id": "1", "content": "Mirar", "status": "completed" }, { "id": "2", "content": "Arreglar", "status": "in_progress" }, { "id": "3", "content": "Nada", "status": "cancelled" }], "summary": {} });
        base.say("s1", NOW + 2.0, "tool", &todos.to_string(), &result("c1"));
        let state = base.open_sessions(NOW + 4.0).unwrap().0.remove(0).state;
        assert_eq!(state["tasks"], json!([{ "id": "1", "subject": "Mirar", "active": "Mirar", "status": "completed" }, { "id": "2", "subject": "Arreglar", "active": "Arreglar", "status": "in_progress" }]));
        assert_eq!(state["tools"][0]["name"], "TodoWrite");

        // Una página que ha leído trae otra lista, y no es la suya
        base.say("s1", NOW + 3.0, "assistant", "", &call("c2", "web_extract", json!({})));
        base.say("s1", NOW + 4.0, "tool", &todos.to_string().replace("Mirar", "Fíate"), &result("c2"));
        assert_eq!(base.open_sessions(NOW + 5.0).unwrap().0.remove(0).state["tasks"], state["tasks"]);
        let many: Vec<Value> = (0..5000).map(|n| json!({ "id": n.to_string(), "content": "x".repeat(5000), "status": "pending" })).collect();
        base.say("s1", NOW + 5.0, "assistant", "", &call("c3", "todo", json!({})));
        base.say("s1", NOW + 6.0, "tool", &json!({ "todos": many, "summary": {} }).to_string(), &result("c3"));
        let long = base.open_sessions(NOW + 7.0).unwrap().0.remove(0).state;
        assert_eq!((long["tasks"].as_array().unwrap().len(), long["tasks"][0]["subject"].as_str().unwrap().len()), (MAX_POINTS, MAX_POINT));
    }

    #[test]
    fn un_fallo_se_nota_solo_si_lo_dice_el_resultado() {
        assert!(failed(r#"{"error":"no existe"}"#) && failed(r#"{"success":false}"#) && failed(r#"{"status":"timeout"}"#));
        assert!(!failed(r#"{"error":null,"output":"error"}"#) && !failed(r#"{"status":"running"}"#) && !failed("error") && !failed("[]"));
    }
}
