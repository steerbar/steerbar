//! Los permisos de ChatGPT. Antes de pedirte uno ejecuta lo que diga `.codex/hooks.json`: aquí,
//! este mismo programa, que se lo pregunta a Steerbar y le lleva tu respuesta. Si Steerbar no está
//! abierto o prefieres contestar allí, no dice nada y ChatGPT te lo pide como siempre.
//!
//! ChatGPT no ejecuta un aviso nuevo hasta que lo revisas y lo apruebas en sus ajustes. Eso solo
//! lo puedes hacer tú: Steerbar no toca esa parte.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};
use std::env;

use serde_json::{Value, json};

use super::{LONG, home};
use crate::link::{self, Link};
use crate::token;

/// Con esto, el programa sabe que lo ha llamado ChatGPT para pedir un permiso
const ROLE: &str = "--permiso";
const EVENT: &str = "PermissionRequest";
/// Lo que espera ChatGPT, en segundos. Un poco antes se deja de esperar, y entonces lo pide él.
const PATIENCE: u64 = 3600;
/// Una respuesta tuya cabe de sobra
const MAX_REPLY: u64 = 1024 * 1024;

/* ---------- Cuando lo llama ChatGPT ---------- */

/// Devuelve si era eso, y entonces ya ha terminado
pub fn permission() -> bool {
    let asked = env::args_os().nth(1).is_some_and(|a| a == ROLE);
    if asked && let Some((decision, close)) = decide() {
        println!("{}", plain(&decision));
        let _ = io::stdout().flush();
        close();
    }
    asked
}

/// Solo con letras que sobreviven a cualquier consola: PowerShell 5.1 lee lo que sale con su propio alfabeto
fn plain(answer: &Value) -> String {
    let mut units = [0; 2];
    answer.to_string().chars().map(|c| if c.is_ascii() { c.to_string() } else { c.encode_utf16(&mut units).iter().map(|unit| format!("\\u{unit:04x}")).collect() }).collect()
}

/// Lo que se va a aprobar, entero. Que pide salir de su recinto se dice como lo dice Claude, y así la tarjeta lo avisa.
fn shown(input: &Value) -> Value {
    let Some(mut all) = input.as_object().cloned() else { return json!({ "input": input }) };
    if all.get("sandbox_permissions").is_some_and(|wanted| wanted == "require_escalated") {
        all.shift_remove("sandbox_permissions");
        all.insert("dangerouslyDisableSandbox".into(), true.into());
    }
    all.into()
}

/// The folder where it runs, when it's outside the conversation's. Otherwise nothing is said: older versions of
/// Codex send the conversation's for every command, even for those that run somewhere else.
fn elsewhere<'a>(ask: &'a Value, turn: &Value) -> Option<&'a str> {
    let is_inside = |folder: &Path| turn["cwd"].as_str().is_some_and(|home| folder.starts_with(home)) && !folder.components().any(|part| part == Component::ParentDir);
    ask["cwd"].as_str().filter(|folder| !is_inside(Path::new(folder)))
}

fn decide() -> Option<(Value, impl FnOnce())> {
    let ask: Value = serde_json::from_reader(io::stdin()).ok()?;
    let turn = last_turn(Path::new(ask["transcript_path"].as_str()?));
    if !asks_you(&turn) {
        return None;
    }
    let (link, id, started) = (link::read()?, token().ok()?, Instant::now());
    if !is_steerbar(&link) {
        return None;
    }
    let input = shown(&ask["tool_input"]);
    let request = json!({ "id": id, "app": "chatgpt", "kind": "permission", "tool": ask["tool_name"], "input": input, "folder": elsewhere(&ask, &turn), "agent": ask["agent_id"] });
    let mut body = json!({ "session": ask["session_id"], "id": id, "request": request });
    let answer = loop {
        let mut reply = post(&link, "/plugin/request", &body)?;
        if !reply["answer"].is_null() {
            break reply["answer"].take();
        }
        if reply["closed"] == true || started.elapsed().as_secs() > PATIENCE - 60 {
            return None;
        }
        body = json!({ "session": ask["session_id"], "id": id });
    };
    let close = move |by| _ = post(&link, "/plugin/request/close", &json!({ "id": id, "by": by }));
    let decision = match answer["action"].as_str()? {
        "once" => json!({ "behavior": "allow" }),
        "deny" => json!({ "behavior": "deny", "message": answer["text"].as_str().unwrap_or("El usuario ha dicho que no.") }),
        _ => {
            close("app");
            return None;
        }
    };
    Some((json!({ "hookSpecificOutput": { "hookEventName": EVENT, "decision": decision } }), move || close("steerbar")))
}

/// How the turn that asks was started, as the conversation's file tells it
fn last_turn(transcript: &Path) -> Value {
    let read = || -> io::Result<Vec<u8>> {
        let mut file = File::open(transcript)?;
        file.seek(SeekFrom::Start(file.metadata()?.len().saturating_sub(LONG)))?;
        let mut text = Vec::new();
        file.read_to_end(&mut text)?;
        Ok(text)
    };
    let text = read().unwrap_or_default();
    let turn = text.split(|b| *b == b'\n').rfind(|line| String::from_utf8_lossy(&line[..line.len().min(120)]).contains("\"type\":\"turn_context\""));
    turn.and_then(|line| serde_json::from_slice::<Value>(line).ok()).map(|mut turn| turn["payload"].take()).unwrap_or_default()
}

/// ChatGPT puede tener quien revise los permisos por ti. Entonces no te los pide, y Steerbar tampoco.
fn asks_you(turn: &Value) -> bool {
    turn["approvals_reviewer"].as_str().is_none_or(|who| who == "user")
}

/// El puerto lo puede tener ahora otro programa. Antes de darle la clave y lo que quieres hacer, tiene que
/// demostrar que ya la sabe.
fn is_steerbar(link: &Link) -> bool {
    let Ok(nonce) = token() else { return false };
    let reply = send(link.port, "", "/hola", &json!({ "nonce": nonce }));
    reply.is_some_and(|reply| reply["proof"] == *link::proof(&link.token, link.port, &nonce))
}

fn post(link: &Link, path: &str, body: &Value) -> Option<Value> {
    send(link.port, &format!("Authorization: Bearer {}\r\n", link.token), path, body)
}

/// Para hablar con uno mismo no hace falta más
fn send(port: u16, key: &str, path: &str, body: &Value) -> Option<Value> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(40))).ok()?;
    let body = body.to_string();
    let head = format!("POST {path} HTTP/1.1\r\nHost: {address}\r\n{key}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    stream.write_all((head + &body).as_bytes()).ok()?;
    let mut reply = String::new();
    stream.take(MAX_REPLY).read_to_string(&mut reply).ok()?;
    serde_json::from_str(reply.split_once("\r\n\r\n")?.1).ok()
}

/* ---------- Conectarlo y quitarlo ---------- */

fn command() -> io::Result<String> {
    Ok(order(&env::current_exe()?.display().to_string(), cfg!(windows)))
}

/// En Windows, ChatGPT le pasa la orden a PowerShell, y ahí una ruta entre comillas es un texto y no
/// un programa: no lo ejecuta ni lo dice. Tal cual la entiende cualquier consola. Si lleva espacios o
/// signos hace falta el `&`, que solo es de PowerShell.
fn order(program: &str, windows: bool) -> String {
    if !windows {
        return format!("\"{program}\" {ROLE}");
    }
    if program.chars().all(|c| c.is_alphanumeric() || r"\/:._-".contains(c)) {
        return format!("{program} {ROLE}");
    }
    // Para PowerShell, las comillas curvas también cierran
    let quoted: String = program.chars().flat_map(|c| std::iter::repeat_n(c, if "'‘’‚‛".contains(c) { 2 } else { 1 })).collect();
    format!("& '{quoted}' {ROLE}")
}

/// Por su programa, se llame como se llame la carpeta donde esté
fn is_ours(hook: &Value) -> bool {
    hook["command"].as_str().is_some_and(|c| c.ends_with(ROLE) && c.to_lowercase().contains("steerbar"))
}

fn strange() -> io::Error {
    io::Error::other("el archivo hooks.json de ChatGPT tiene algo que no entiendo, y no lo he tocado")
}

fn read(path: &Path) -> io::Result<Value> {
    match fs::read_to_string(path) {
        Ok(text) if !text.trim().is_empty() => serde_json::from_str(&text).ok().filter(|all: &Value| all.is_object() && (all["hooks"].is_object() || all["hooks"].is_null())).ok_or_else(strange),
        Ok(_) => Ok(json!({})),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e),
    }
}

/// `none` (ChatGPT no está en este ordenador), `missing`, `old` (Steerbar ha cambiado de sitio, o es
/// de cuando la orden iba entre comillas y no llegaba),
/// `review` (falta que lo apruebes en ChatGPT) u `ok`
pub fn state() -> &'static str {
    home().filter(|h| h.join("sessions").is_dir()).map_or("none", |home| state_in(&home))
}

fn state_in(home: &Path) -> &'static str {
    let all = read(&home.join("hooks.json")).unwrap_or_default();
    for (n, group) in all["hooks"][EVENT].as_array().into_iter().flatten().enumerate() {
        for (m, hook) in group["hooks"].as_array().into_iter().flatten().enumerate() {
            if !is_ours(hook) {
                continue;
            }
            if command().is_ok_and(|c| hook["command"] != *c) {
                return "old";
            }
            let config = fs::read_to_string(home.join("config.toml")).unwrap_or_default();
            return if is_approved(&config, n, m) { "ok" } else { "review" };
        }
    }
    "missing"
}

/// ChatGPT apunta en su configuración los avisos que has aprobado y los que has apagado
fn is_approved(config: &str, group: usize, hook: usize) -> bool {
    let name = format!("hooks.json:permission_request:{group}:{hook}");
    let section: Vec<&str> = config.lines().skip_while(|line| !(line.starts_with("[hooks.state.") && line.contains(&name))).skip(1).take_while(|line| !line.starts_with('[')).collect();
    section.iter().any(|line| line.starts_with("trusted_hash")) && !section.iter().any(|line| line.replace(' ', "") == "enabled=false")
}

/// `waiting` es lo que enseña ChatGPT mientras espera tu respuesta, en el idioma de la tarjeta
pub fn install(waiting: Option<&str>) -> io::Result<()> {
    let waiting = waiting.unwrap_or("Esperando tu respuesta en Steerbar");
    let ours = json!({ "type": "command", "command": command()?, "timeout": PATIENCE, "statusMessage": waiting });
    change(&file()?, Some(ours))
}

pub fn remove() -> io::Result<()> {
    change(&file()?, None)
}

fn file() -> io::Result<PathBuf> {
    Ok(home().ok_or_else(|| io::Error::other("no encuentro la carpeta de ChatGPT"))?.join("hooks.json"))
}

/// Pone o quita solo lo de Steerbar. Los demás se quedan en su sitio, porque ChatGPT recuerda cuáles
/// has aprobado por su posición.
fn change(path: &Path, ours: Option<Value>) -> io::Result<()> {
    let mut all = read(path)?;
    let groups = &mut all["hooks"][EVENT];
    if groups.is_null() {
        *groups = json!([]);
    }
    let groups = groups.as_array_mut().ok_or_else(strange)?;
    let found = groups.iter_mut().flat_map(|g| g["hooks"].as_array_mut()).find_map(|hooks| hooks.iter().position(is_ours).map(|n| (hooks, n)));
    match (found, ours) {
        (Some((hooks, n)), Some(ours)) => hooks[n] = ours,
        (Some((hooks, n)), None) => _ = hooks.remove(n),
        (None, Some(ours)) => groups.push(json!({ "hooks": [ours] })),
        (None, None) => return Ok(()),
    }
    while groups.last().is_some_and(|g| g["hooks"].as_array().is_some_and(Vec::is_empty)) {
        groups.pop();
    }
    if groups.is_empty() {
        all["hooks"].as_object_mut().map(|hooks| hooks.shift_remove(EVENT));
    }
    if all.as_object().is_some_and(|all| all.len() == 1) && all["hooks"].as_object().is_some_and(serde_json::Map::is_empty) {
        return fs::remove_file(path);
    }
    fs::write(path, serde_json::to_string_pretty(&all)? + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("steerbar-permiso-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ours() -> Option<Value> {
        Some(json!({ "type": "command", "command": command().unwrap(), "timeout": 5 }))
    }

    #[test]
    fn se_pone_y_se_quita_sin_tocar_los_avisos_de_otros() {
        let home = folder("poner");
        let path = home.join("hooks.json");
        change(&path, ours()).unwrap();
        change(&path, ours()).unwrap();
        assert_eq!(read(&path).unwrap()["hooks"][EVENT].as_array().unwrap().len(), 1, "una sola vez");
        change(&path, None).unwrap();
        assert!(!path.exists(), "si solo estaba lo suyo, no deja nada");
        change(&path, None).unwrap();

        let others = json!({ "description": "míos", "hooks": { "Stop": [{ "hooks": [] }], EVENT: [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "otro --permiso" }] }] } });
        fs::write(&path, others.to_string()).unwrap();
        change(&path, ours()).unwrap();
        assert_eq!(read(&path).unwrap()["hooks"][EVENT][0], others["hooks"][EVENT][0], "conserva su sitio");
        assert_eq!(read(&path).unwrap()["hooks"][EVENT][1]["hooks"][0]["command"], command().unwrap());
        change(&path, None).unwrap();
        assert_eq!(read(&path).unwrap(), others);

        for strange in ["{ sin cerrar", "[]", r#"{"hooks":[]}"#, r#"{"hooks":{"PermissionRequest":"nada"}}"#] {
            fs::write(&path, strange).unwrap();
            assert!(change(&path, ours()).is_err(), "{strange}");
            assert_eq!(fs::read_to_string(&path).unwrap(), strange, "lo que no entiende no lo toca");
        }
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn sabe_si_ya_lo_has_aprobado() {
        let home = folder("aprobar");
        let (hooks, config) = (home.join("hooks.json"), home.join("config.toml"));
        assert_eq!(state_in(&home), "missing");
        fs::write(&hooks, json!({ "hooks": { EVENT: [{ "hooks": [{ "command": "otro" }] }] } }).to_string()).unwrap();
        change(&hooks, ours()).unwrap();
        assert_eq!(state_in(&home), "review");
        let approve = |group: u8, more: &str| fs::write(&config, format!("model = \"x\"\n\n[hooks.state.\"C:\\\\Users\\\\yo\\\\.codex\\\\hooks.json:permission_request:{group}:0\"]\ntrusted_hash = \"sha256:1\"\n{more}\n[otra]\nenabled = false\n")).unwrap();
        approve(0, "");
        assert_eq!(state_in(&home), "review", "ese es el de otro");
        approve(1, "");
        assert_eq!(state_in(&home), "ok");
        approve(1, "enabled = false");
        assert_eq!(state_in(&home), "review", "aprobado, pero apagado");
        change(&hooks, Some(json!({ "command": "\"C:\\\\Descargas\\\\Steerbar.exe\" --permiso" }))).unwrap();
        assert_eq!(state_in(&home), "old", "Steerbar ha cambiado de sitio");
        change(&hooks, Some(json!({ "command": "\"C:\\Steerbar\\Steerbar.exe\" --permiso" }))).unwrap();
        assert_eq!(state_in(&home), "old", "o de nombre");
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn de_lo_que_hay_que_aprobar_no_se_calla_nada() {
        let asked = json!({ "command": "git push", "sandbox_permissions": "require_escalated", "workdir": "C:\\otra", "prefix_rule": ["git"] });
        assert_eq!(shown(&asked), json!({ "command": "git push", "workdir": "C:\\otra", "prefix_rule": ["git"], "dangerouslyDisableSandbox": true }));
        let other = json!({ "command": "ls", "sandbox_permissions": "use_default" });
        assert_eq!(shown(&other), other);
        assert_eq!(shown(&json!("*** Begin Patch")), json!({ "input": "*** Begin Patch" }));
    }

    #[test]
    fn a_command_that_runs_in_another_folder_says_which() {
        let turn = json!({ "cwd": "C:/project" });
        for (folder, is_said) in [("C:/other", true), ("C:/project", false), ("C:/project/app", false), ("C:/project-2", true), ("C:/project/../other", true), ("C:/", true)] {
            assert_eq!(elsewhere(&json!({ "cwd": folder }), &turn).is_some(), is_said, "{folder}");
        }
        assert_eq!(elsewhere(&json!({ "cwd": "C:/other" }), &Value::Null), Some("C:/other"), "when in doubt, it's said");
        assert_eq!(elsewhere(&json!({}), &turn), None);
    }

    #[test]
    fn la_respuesta_llega_igual_por_cualquier_consola() {
        let answer = json!({ "message": "No, así no 👋\n\"ya\"" });
        let sent = plain(&answer);
        assert!(sent.is_ascii());
        assert_eq!(serde_json::from_str::<Value>(&sent).unwrap(), answer);
    }

    #[test]
    fn solo_le_cuenta_el_permiso_a_quien_sabe_la_clave() {
        use std::io::{BufRead, BufReader};
        for real in [true, false] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let link = Link { port: listener.local_addr().unwrap().port(), token: "clave".into() };
            let port = link.port;
            let server = std::thread::spawn(move || {
                let mut stream = BufReader::new(listener.accept().unwrap().0);
                let (mut head, mut line) = (String::new(), String::new());
                while stream.read_line(&mut line).unwrap() > 2 {
                    head += &std::mem::take(&mut line);
                }
                let length = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).unwrap().parse().unwrap();
                let mut body = vec![0; length];
                stream.read_exact(&mut body).unwrap();
                let asked: Value = serde_json::from_slice(&body).unwrap();
                let proof = link::proof(if real { "clave" } else { "otra" }, port, asked["nonce"].as_str().unwrap());
                stream.get_mut().write_all(format!("HTTP/1.1 200 OK\r\n\r\n{}", json!({ "proof": proof })).as_bytes()).unwrap();
                head + &asked.to_string()
            });
            assert_eq!(is_steerbar(&link), real);
            assert!(!server.join().unwrap().contains("clave"), "la clave no viaja hasta saber quién hay");
        }
    }

    #[test]
    fn en_windows_la_orden_no_va_entre_comillas() {
        assert_eq!(order(r"C:\Users\Pérez\Steerbar-0.10\Steerbar.exe", true), r"C:\Users\Pérez\Steerbar-0.10\Steerbar.exe --permiso");
        assert_eq!(order(r"C:\Program Files (x86)\Steerbar.exe", true), r"& 'C:\Program Files (x86)\Steerbar.exe' --permiso");
        assert_eq!(order(r"C:\O'Brien’s $a\Steerbar.exe", true), r"& 'C:\O''Brien’’s $a\Steerbar.exe' --permiso");
        assert_eq!(order("/opt/mi hud/steerbar", false), "\"/opt/mi hud/steerbar\" --permiso");
        for program in [r"C:\Steerbar.exe", r"C:\Mis cosas\Steerbar.exe"] {
            assert!(is_ours(&json!({ "command": order(program, true) })), "reconoce el suyo: {program}");
        }
    }

    #[test]
    fn calla_si_chatgpt_ya_tiene_quien_los_revise() {
        let home = folder("revisa");
        let path = home.join("rollout.jsonl");
        let turn = |who: Value| json!({ "timestamp": "2026-12-23T10:00:00Z", "type": "turn_context", "payload": { "approvals_reviewer": who } }).to_string() + "\n";
        for (turns, yours) in [(vec![], true), (vec![Value::Null], true), (vec![json!("auto_review"), json!("user")], true), (vec![json!("user"), json!("auto_review")], false)] {
            fs::write(&path, turns.into_iter().map(turn).collect::<String>() + "{\"type\":\"event_msg\"}\n").unwrap();
            assert_eq!(asks_you(&last_turn(&path)), yours);
        }
        fs::remove_dir_all(home).unwrap();
    }
}
