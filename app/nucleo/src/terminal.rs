//! Las sesiones de Claude Code que hay abiertas en terminales, sin la app de escritorio.
//!
//! Claude Code apunta cada una en `sessions/<proceso>.json`, con su nombre y si está trabajando. De ahí
//! salen las que el plugin no cuenta, porque ya estaban abiertas al conectarlo, y el título de todas.
//! De esos archivos solo se lee; el de al lado, que acaba en `.key`, ni se abre.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::hub::Hub;
use crate::note;
use crate::plugin::claude_dir;
use crate::score::millis;

/// Lo que se le deja al plugin para contarla él, que sabe mucho más
const GRACE: Duration = Duration::from_secs(5);
/// Un archivo de estos ocupa menos de 1 KB
const MAX_CARD: u64 = 64 * 1024;
/// De una transcripción, que puede ser enorme, se miran el principio y el final
const END: u64 = 256 * 1024;
const TITLE: usize = 90;
/// Las acciones que se cuentan, y lo que cabe de cada dato suyo
const MAX_TOOLS: usize = 20;
const INPUT: usize = 300;
/// De los datos de una acción, solo lo que sirve para decir qué está haciendo. Lo mismo que en `util.js`.
const SHOWN: [&str; 17] = ["command", "description", "file_path", "notebook_path", "path", "pattern", "glob", "url", "query", "skill", "subagent_type", "subject", "prompt", "name", "app", "apps", "reason"];

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Card {
    pub pid: u32,
    pub session_id: String,
    pub cwd: String,
    /// Cuándo empezó el proceso. Windows reparte otra vez los números de los que ya se han cerrado.
    proc_start: String,
    /// Quién la ha abierto: `cli` en una terminal, `sdk-cli` si es de un programa (`claude -p`)
    entrypoint: String,
    name: String,
    name_source: String,
    status: String,
    waiting_for: String,
    status_updated_at: i64,
    prompted_at: i64,
    started_at: i64,
}

impl Card {
    /// El título que se ve en la pestaña de la terminal. Mientras no lo hay, Claude Code apunta uno
    /// sacado de la carpeta, que no distingue una sesión de otra.
    pub fn title(&self) -> Option<&str> {
        Some(self.name.trim()).filter(|name| !name.is_empty() && self.name_source != "derived")
    }

    /// La ha lanzado un programa y no hay nadie delante
    pub fn is_automatic(&self) -> bool {
        self.entrypoint == "sdk-cli"
    }

    /// Las de la app de escritorio se leen de su ventana. En VS Code no hay nada que ver hasta que le escribes, y
    /// el plugin tampoco la cuenta.
    fn is_terminal(&self) -> bool {
        self.entrypoint == "cli" || self.entrypoint == "claude-vscode" && self.prompted_at > 0
    }

    fn is_busy(&self) -> bool {
        matches!(&*self.status, "busy" | "waiting")
    }
}

/// Las que siguen abiertas ahora mismo, en el orden en que se abrieron
pub fn cards() -> Vec<Card> {
    cards_in(&claude_dir().join("sessions"), system::is_running)
}

fn cards_in(dir: &Path, is_running: impl Fn(u32, &str) -> bool) -> Vec<Card> {
    let files = fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path());
    let mut open: Vec<Card> = files
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .filter_map(|path| read_card(&path))
        .filter(|card| is_id(&card.session_id) && is_running(card.pid, &card.proc_start))
        .collect();
    open.sort_by_key(|card| card.started_at);
    open
}

fn read_card(path: &Path) -> Option<Card> {
    let file = File::open(path).ok()?;
    serde_json::from_reader(file.take(MAX_CARD)).ok()
}

/// Va a formar parte de una ruta
fn is_id(id: &str) -> bool {
    (8..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Si esa sesión la ha lanzado un programa
pub fn is_automatic(session: &str) -> bool {
    cards().iter().any(|card| card.session_id == session && card.is_automatic())
}

/// Qué proceso lleva cada sesión
#[derive(Default)]
pub struct Owners {
    cards: Vec<Card>,
    read: Option<Instant>,
    told: bool,
}

impl Owners {
    /// Si quien llama desde ese puerto puede hablar por la sesión. De una que Claude Code no tenga apuntada no se
    /// sabe de quién es, y se le deja.
    pub fn allow(&mut self, session: &str, from: u16, to: u16) -> bool {
        // En otros sistemas no se sabe quién llama, y manda la clave
        if cfg!(not(windows)) {
            return true;
        }
        if self.read.is_none_or(|at| at.elapsed() > Duration::from_secs(1)) || !self.cards.iter().any(|card| card.session_id == session) {
            (self.cards, self.read) = (cards(), Some(Instant::now()));
        }
        let fits = is_owner(&self.cards, session, || system::caller(from, to));
        if !fits && !std::mem::replace(&mut self.told, true) {
            note("Otro programa ha intentado hablar por una sesión de Claude Code que no es suya");
        }
        fits
    }
}

fn is_owner(cards: &[Card], session: &str, caller: impl Fn() -> Option<u32>) -> bool {
    let own: Vec<u32> = cards.iter().filter(|card| card.session_id == session).map(|card| card.pid).collect();
    own.is_empty() || caller().is_some_and(|pid| own.contains(&pid))
}

/* ---------- Las que el plugin no cuenta ---------- */

#[derive(Default)]
pub struct Terminals(HashMap<String, Seen>);

struct Seen {
    since: Instant,
    /// Su proceso, y cuándo empezó
    process: (u32, String),
    /// Cuándo empezó el último encargo y cuándo acabó, o cero
    turn: Option<(i64, i64)>,
    transcript: Option<PathBuf>,
    read: Option<SystemTime>,
    words: Words,
    steps: Vec<Step>,
    listed: bool,
}

/// De lo hablado, lo primero que pediste y lo último que contestó
#[derive(Clone, Default, Debug, PartialEq)]
struct Words {
    asked: String,
    said: String,
}

/// Algo que ha hecho o está haciendo. Sin acabar, `end` es cero.
#[derive(Clone, Default, Debug, PartialEq)]
struct Step {
    id: String,
    name: String,
    input: Value,
    at: i64,
    end: i64,
    status: &'static str,
}

impl Terminals {
    /// Una vuelta: enseña las que falten, pone al día las que ya salen y quita las cerradas
    pub fn follow(&mut self, hub: &Hub, cards: &[Card]) {
        self.0.retain(|id, seen| {
            let open = cards.iter().any(|card| card.session_id == *id);
            if !open {
                hub.unlist(id);
                // Si cierras la terminal, el plugin no llega a despedirse
                if hub.is_online(id) && !system::is_running(seen.process.0, &seen.process.1) {
                    hub.bye(id);
                }
            }
            open
        });
        for card in cards {
            if card.is_automatic() {
                hub.mark(&card.session_id, "auto");
            }
            if !card.is_terminal() {
                continue;
            }
            // El plugin no sabe dónde está abierta, y para ponértela delante hace falta
            hub.mark(&card.session_id, "terminal");
            let seen = self.0.entry(card.session_id.clone()).or_default();
            seen.process = (card.pid, card.proc_start.clone());
            seen.see(card);
            if seen.since.elapsed() < GRACE || !hub.can_list(&card.session_id) {
                continue;
            }
            if !seen.listed {
                note("Hay una sesión de Claude Code abierta que el plugin no cuenta");
            }
            seen.read(card);
            let mut state = seen.state(card);
            // Después el nombre lo lleva `follow_titles`, que sabe también el de la conversación
            if std::mem::replace(&mut seen.listed, true) {
                state.remove("name");
            }
            hub.list(&card.session_id, state);
        }
    }
}

impl Default for Seen {
    fn default() -> Self {
        Self { since: Instant::now(), process: Default::default(), turn: None, transcript: None, read: None, words: Words::default(), steps: Vec::new(), listed: false }
    }
}

impl Seen {
    fn see(&mut self, card: &Card) {
        let begun = if card.prompted_at > 0 { card.prompted_at } else { card.status_updated_at };
        self.turn = match self.turn {
            // Recién abierta, nadie le ha pedido nada todavía
            None if !card.is_busy() && card.prompted_at == 0 => None,
            None if !card.is_busy() => Some((begun.min(card.status_updated_at), card.status_updated_at)),
            Some((at, 0)) if card.is_busy() => Some((at, 0)),
            Some((at, 0)) => Some((at, card.status_updated_at.max(at))),
            _ if card.is_busy() => Some((begun, 0)),
            done => done,
        };
    }

    /// Lo primero que pediste no cambia: después basta con el final, también mientras trabaja
    fn read(&mut self, card: &Card) {
        if self.transcript.is_none() {
            self.transcript = transcript_of(&claude_dir().join("projects"), &card.session_id);
        }
        let Some(path) = &self.transcript else { return };
        let changed = fs::metadata(path).and_then(|meta| meta.modified()).ok();
        if changed == self.read {
            return;
        }
        let known = !self.words.asked.is_empty();
        if let Ok(rows) = ends(path, !known) {
            let words = words_in(&rows);
            let asked = if known { std::mem::take(&mut self.words.asked) } else { words.asked };
            self.words = Words { asked, said: words.said };
            self.steps = steps_in(&rows);
            self.read = changed;
        }
    }

    /// Lo que ha hecho en este turno. Lo que se quedó a medias al pararlo no sigue en marcha.
    fn tools(&self) -> Vec<Value> {
        let Some((from, to)) = self.turn else { return Vec::new() };
        let ours: Vec<&Step> = self.steps.iter().filter(|step| step.at >= from).collect();
        let last = ours.len().saturating_sub(MAX_TOOLS);
        ours[last..]
            .iter()
            .map(|step| {
                let (end, status) = if step.end == 0 && to > 0 { (to, "stopped") } else { (step.end, step.status) };
                json!({ "id": step.id, "name": step.name, "input": step.input, "agent": "", "turn": format!("terminal-{from}"), "at": step.at, "end": end, "status": status })
            })
            .collect()
    }

    fn state(&self, card: &Card) -> Map<String, Value> {
        let turn = self.turn.map(|(at, end)| json!({ "id": format!("terminal-{at}"), "at": at, "end": end, "reason": if end > 0 { "answer" } else { "" } }));
        let done = self.turn.filter(|turn| turn.1 > 0 && !self.words.said.is_empty());
        let state = json!({
            "app": "claude",
            "project": Path::new(&card.cwd).file_name().map_or_else(|| card.cwd.clone(), |name| name.to_string_lossy().into_owned()),
            "cwd": card.cwd,
            "title": self.words.asked,
            "name": card.title().unwrap_or_default(),
            "model": "",
            "transcript": self.transcript.as_deref().map(Path::to_string_lossy).unwrap_or_default(),
            // Se sabe qué hace, pero no se le puede escribir ni contestar sus permisos
            "local": true,
            "terminal": true,
            "status": if card.is_busy() { &*card.status } else { "idle" },
            "waitingFor": card.waiting_for,
            "turn": turn,
            "pace": null, "pens": [], "tools": self.tools(), "agents": [], "tasks": [], "images": [], "context": null, "limits": [],
            "final": done.map(|(_, end)| json!({ "text": self.words.said, "at": end })),
        });
        let Value::Object(state) = state else { unreachable!() };
        state
    }
}

/// Dónde se escribe la conversación. El nombre de la carpeta lo compone Claude Code a su manera, así que se busca.
fn transcript_of(projects: &Path, session: &str) -> Option<PathBuf> {
    let name = format!("{session}.jsonl");
    fs::read_dir(projects).ok()?.flatten().map(|dir| dir.path().join(&name)).find(|path| path.is_file())
}

/// Las líneas enteras del principio y del final de un archivo
fn ends(path: &Path, start: bool) -> io::Result<Vec<String>> {
    let mut file = File::open(path)?;
    let mut read = |from: u64| -> io::Result<String> {
        let mut bytes = Vec::new();
        file.seek(SeekFrom::Start(from))?;
        file.by_ref().take(END).read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    };
    let length = fs::metadata(path)?.len();
    if !start || length <= END {
        return Ok(read(length.saturating_sub(END))?.lines().map(str::to_owned).collect());
    }
    let text = read(0)? + "\n" + &read((length - END).max(END))?;
    Ok(text.lines().map(str::to_owned).collect())
}

/// Las acciones que hay en esas líneas, sin las de los subagentes
fn steps_in(rows: &[String]) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    for line in rows.iter().filter(|line| line.contains("\"tool_use\"") || line.contains("\"tool_result\"")) {
        let Ok(row) = serde_json::from_str::<Value>(line) else { continue };
        let Some(at) = row["timestamp"].as_str().and_then(millis) else { continue };
        if row["isSidechain"] == true {
            continue;
        }
        for part in row["message"]["content"].as_array().into_iter().flatten() {
            match (row["type"].as_str(), part["type"].as_str()) {
                (Some("assistant"), Some("tool_use")) => {
                    let text = |field: &str| part[field].as_str().unwrap_or_default().to_owned();
                    steps.push(Step { id: text("id"), name: text("name"), input: short_input(&part["input"]), at, end: 0, status: "running" });
                }
                (Some("user"), Some("tool_result")) => {
                    if let Some(step) = steps.iter_mut().find(|step| part["tool_use_id"] == *step.id) {
                        step.end = at;
                        step.status = match (row["permissionDecision"]["decision"] == "reject", part["is_error"] == true) {
                            (true, _) => "denied",
                            (_, true) => "error",
                            _ => "ok",
                        };
                    }
                }
                _ => {}
            }
        }
    }
    steps
}

fn short_input(input: &Value) -> Value {
    let word = |value: &Value| value.as_str().or_else(|| value["displayName"].as_str()).map(str::to_owned);
    let shown = SHOWN.iter().filter_map(|key| {
        let value = &input[*key];
        let text = match value.as_array() {
            Some(list) => list.iter().filter_map(word).collect::<Vec<_>>().join(", "),
            None => value.as_str()?.to_owned(),
        };
        Some(((*key).to_owned(), clip(&text, INPUT).into()))
    });
    Value::Object(shown.collect())
}

fn words_in(rows: &[String]) -> Words {
    let spoken = |line: &String, who: &str| -> Option<String> {
        let row: Value = serde_json::from_str(line).ok()?;
        if row["type"] != who || row["isSidechain"] == true || row["isMeta"] == true || row["isCompactSummary"] == true {
            return None;
        }
        let content = &row["message"]["content"];
        let text = match content.as_array() {
            Some(parts) => parts.iter().filter(|part| part["type"] == "text").filter_map(|part| part["text"].as_str()).collect::<Vec<_>>().join("\n\n"),
            None => content.as_str()?.to_owned(),
        };
        // Lo que empieza por una etiqueta lo ha puesto Claude Code: un comando `/…` o un aviso
        Some(text.trim().to_owned()).filter(|text| !text.is_empty() && (who != "user" || !text.starts_with('<')))
    };
    let quick = |line: &&String, who: &str| line.contains(&format!("\"{who}\""));
    Words {
        asked: rows.iter().filter(|line| quick(line, "user")).find_map(|line| spoken(line, "user")).map(|text| clip(&text, TITLE)).unwrap_or_default(),
        // Only what comes after your last message: if it ends without writing, what came before isn't its reply
        said: rows
            .iter()
            .rev()
            .take_while(|line| !quick(line, "user") || spoken(line, "user").is_none())
            .filter(|line| quick(line, "assistant"))
            .find_map(|line| spoken(line, "assistant"))
            .unwrap_or_default(),
    }
}

fn clip(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= most { line } else { line.chars().take(most - 1).collect::<String>().trim_end().to_owned() + "…" }
}

/* ---------- Su ventana ---------- */

/// La ventana de la terminal donde está esa sesión, con su pestaña ya elegida. Nada, si no está en una.
pub fn window_of(session: &str) -> Result<Option<isize>, &'static str> {
    let Some(card) = cards().into_iter().find(|card| card.session_id == session && card.is_terminal()) else { return Ok(None) };
    system::window_of(card.pid, card.title().unwrap_or_default()).map(Some).ok_or("No sé en qué ventana está esa terminal. Búscala en la barra de tareas.")
}

/// Empieza una sesión en una terminal nueva. Se abre donde esté la última conversación en la que hayas
/// escrito y, si no hay ninguna, en tu carpeta de usuario.
pub fn start(text: &str) -> Result<(), String> {
    let mut open: Vec<Card> = cards().into_iter().filter(Card::is_terminal).collect();
    open.sort_by_key(|card| std::cmp::Reverse(card.prompted_at));
    let program = open.iter().find_map(|card| system::program_of(card.pid)).or_else(system::installed).ok_or("no encuentro Claude Code en este ordenador")?;
    let folder = open.iter().map(|card| PathBuf::from(&card.cwd)).find(|cwd| cwd.is_dir()).unwrap_or_else(crate::link::home);
    system::open(&program, &folder, text)
}

/// Si se puede empezar una sesión sin la app de escritorio
pub fn is_installed() -> bool {
    system::installed().is_some()
}

#[cfg(windows)]
mod system {
    use std::collections::HashMap;
    use std::env;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, WAIT_TIMEOUT};
    use windows::Win32::NetworkManagement::IpHelper::{GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_CONNECTIONS};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    use windows::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    use windows::Win32::System::Threading::{
        CREATE_NEW_CONSOLE, GetProcessTimes, OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationSelectionItemPattern, TreeScope_Descendants, UIA_ControlTypePropertyId, UIA_SelectionItemPatternId, UIA_TabItemControlTypeId,
    };
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible};
    use windows::core::{BOOL, PWSTR};

    /// La ventana de Windows Terminal
    const TERMINAL: &str = "CASCADIA_HOSTING_WINDOW_CLASS";

    struct Process(HANDLE);

    impl Process {
        fn open(pid: u32) -> Option<Self> {
            unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid) }.ok().map(Self)
        }
    }

    impl Drop for Process {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    /// Sigue abierto y es el mismo. Sin la hora a la que empezó basta con que exista.
    pub fn is_running(pid: u32, started: &str) -> bool {
        let Some(process) = Process::open(pid) else { return false };
        let [mut begun, mut other, mut kernel, mut user] = [FILETIME::default(); 4];
        unsafe {
            if WaitForSingleObject(process.0, 0) != WAIT_TIMEOUT || GetProcessTimes(process.0, &mut begun, &mut other, &mut kernel, &mut user).is_err() {
                return false;
            }
        }
        let begun = (u64::from(begun.dwHighDateTime) << 32) | u64::from(begun.dwLowDateTime);
        started.parse::<u64>().map_or(true, |started| started == begun)
    }

    /// Qué proceso ha abierto, desde ese puerto, la conexión con este otro
    pub fn caller(from: u16, to: u16) -> Option<u32> {
        const IPV4: u32 = 2;
        const ROW: usize = size_of::<MIB_TCPROW_OWNER_PID>();
        let mut size = 64 * 1024;
        // Entre preguntar cuánto ocupa y pedirla puede haber crecido
        for _ in 0..4 {
            let mut table = vec![0u32; (size as usize).div_ceil(4)];
            let failed = unsafe { GetExtendedTcpTable(Some(table.as_mut_ptr().cast()), &mut size, false, IPV4, TCP_TABLE_OWNER_PID_CONNECTIONS, 0) };
            if failed != 0 {
                continue;
            }
            let count = (table[0] as usize).min((table.len() - 1) * 4 / ROW);
            // Son todo números de 32 bits: la tabla ya está alineada
            let rows = unsafe { std::slice::from_raw_parts(table[1..].as_ptr().cast::<MIB_TCPROW_OWNER_PID>(), count) };
            let port = |wire: u32| u16::from_be(wire as u16);
            let here = u32::from_ne_bytes([127, 0, 0, 1]);
            return rows.iter().find(|row| row.dwRemoteAddr == here && port(row.dwLocalPort) == from && port(row.dwRemotePort) == to && row.dwOwningPid != 0).map(|row| row.dwOwningPid);
        }
        None
    }

    pub fn program_of(pid: u32) -> Option<PathBuf> {
        let process = Process::open(pid)?;
        let (mut path, mut length) = ([0u16; 1024], 1024);
        unsafe { QueryFullProcessImageNameW(process.0, PROCESS_NAME_FORMAT(0), PWSTR(path.as_mut_ptr()), &mut length) }.ok()?;
        let path = PathBuf::from(String::from_utf16_lossy(&path[..length as usize]));
        // Instalado con npm, el proceso es el de Node
        path.file_name().is_some_and(|name| name.eq_ignore_ascii_case("claude.exe")).then_some(path)
    }

    /// Donde lo pone su instalador o, si no, lo que abriría una terminal al escribir `claude`
    pub fn installed() -> Option<PathBuf> {
        let own = crate::link::home().join(".local").join("bin").join("claude.exe");
        let named = env::var_os("PATH").into_iter().flat_map(|all| env::split_paths(&all).collect::<Vec<_>>()).filter(|dir| dir.is_absolute()).flat_map(|dir| [dir.join("claude.exe"), dir.join("claude.cmd")]);
        std::iter::once(own).chain(named).find(|path| path.is_file())
    }

    pub fn open(program: &Path, folder: &Path, text: &str) -> Result<(), String> {
        // Sin pasar por ninguna línea de órdenes: lo que escribas llega tal cual, y nunca como una opción
        let mut command = Command::new(program);
        // Lo que Claude Code le deja puesto a lo que abre, por si Steerbar ha salido de una sesión suya
        for (name, _) in env::vars_os().filter(|(name, _)| name.to_str().is_some_and(|name| name == "CLAUDECODE" || name.starts_with("CLAUDE_CODE_"))) {
            command.env_remove(name);
        }
        command.arg("--").arg(text).current_dir(folder).creation_flags(CREATE_NEW_CONSOLE.0);
        command.stdin(Stdio::inherit()).stdout(Stdio::inherit()).stderr(Stdio::inherit());
        // La entrada y la salida tienen que ser las de su consola nueva, y no las que tenga Steerbar
        let kept = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| (which, unsafe { GetStdHandle(which) }.unwrap_or_default()));
        let put = |which, handle| _ = unsafe { SetStdHandle(which, handle) };
        kept.iter().for_each(|(which, _)| put(*which, HANDLE::default()));
        let started = command.spawn();
        kept.iter().for_each(|(which, handle)| put(*which, *handle));
        started.map(|_| ()).map_err(|e| format!("no se ha podido abrir Claude Code: {e}"))
    }

    /// Él y los que lo han abierto, de dentro afuera
    fn family(pid: u32) -> Vec<u32> {
        let mut parents = HashMap::new();
        unsafe {
            let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return vec![pid] };
            let mut one = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(all, &mut one).is_ok();
            while more {
                let name = String::from_utf16_lossy(&one.szExeFile);
                // Del escritorio cuelga todo: sus ventanas son las carpetas
                if !name.trim_end_matches('\0').eq_ignore_ascii_case("explorer.exe") {
                    parents.insert(one.th32ProcessID, one.th32ParentProcessID);
                }
                more = Process32NextW(all, &mut one).is_ok();
            }
            let _ = CloseHandle(all);
        }
        let mut family = vec![pid];
        while let Some(&parent) = family.last().and_then(|last| parents.get(last))
            && parents.contains_key(&parent)
            && !family.contains(&parent)
        {
            family.push(parent);
        }
        family
    }

    struct Window {
        at: HWND,
        process: u32,
        class: String,
        title: String,
    }

    fn windows() -> Vec<Window> {
        unsafe extern "system" fn add(at: HWND, all: LPARAM) -> BOOL {
            let all = unsafe { &mut *(all.0 as *mut Vec<Window>) };
            let (mut title, mut class, mut process) = ([0; 512], [0; 128], 0);
            let read = |text: &[u16], length: i32| String::from_utf16_lossy(&text[..usize::try_from(length).unwrap_or(0)]);
            unsafe {
                if IsWindowVisible(at).as_bool() {
                    let (named, kind) = (GetWindowTextW(at, &mut title), GetClassNameW(at, &mut class));
                    GetWindowThreadProcessId(at, Some(&mut process));
                    if named > 0 {
                        all.push(Window { at, process, class: read(&class, kind), title: read(&title, named) });
                    }
                }
            }
            true.into()
        }
        let mut all = Vec::<Window>::new();
        let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut all as isize)) };
        all
    }

    pub fn window_of(pid: u32, title: &str) -> Option<isize> {
        let family = family(pid);
        // La terminal puede no ser quien ha abierto la consola: Windows se la pasa a la que tengas puesta
        let mut all: Vec<(usize, Window)> = windows()
            .into_iter()
            .filter_map(|window| match family.iter().position(|one| *one == window.process) {
                Some(near) => Some((near, window)),
                None => (window.class == TERMINAL).then_some((usize::MAX, window)),
            })
            .collect();
        all.sort_by_key(|(near, _)| *near);
        let found = |window: &Window| Some(window.at.0 as isize);
        if !title.is_empty() {
            // El título de la ventana es el de su pestaña de delante, con una señal de cómo va
            if let Some((_, window)) = all.iter().find(|(_, window)| window.title.ends_with(title)) {
                return found(window);
            }
            if let Some((_, window)) = all.iter().find(|(_, window)| window.class == TERMINAL && choose_tab(window.at, title)) {
                return found(window);
            }
        }
        // Sin nombre todavía, y sin saber quién la tiene: si solo hay una terminal, es esa
        all.iter().find(|(near, _)| *near != usize::MAX || all.len() == 1).and_then(|(_, window)| found(window))
    }

    fn choose_tab(window: HWND, title: &str) -> bool {
        let choose = || -> windows::core::Result<bool> {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
                let tab = automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_TabItemControlTypeId.0))?;
                let all = automation.ElementFromHandle(window)?.FindAll(TreeScope_Descendants, &tab)?;
                for n in 0..all.Length()? {
                    let one = all.GetElement(n)?;
                    if one.CurrentName()?.to_string().ends_with(title) {
                        one.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?.Select()?;
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        };
        choose().unwrap_or(false)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn un_numero_repetido_no_es_el_mismo_proceso() {
            let own = std::process::id();
            assert!(is_running(own, ""), "sin la hora, basta con que esté");
            assert!(!is_running(own, "1"), "otro que tuvo antes ese número");
            assert!(!is_running(u32::MAX - 3, ""));
            assert!(family(own).len() > 1 && family(own)[0] == own);
        }
    }
}

#[cfg(not(windows))]
mod system {
    use std::path::{Path, PathBuf};

    pub fn is_running(pid: u32, _started: &str) -> bool {
        !cfg!(target_os = "linux") || Path::new("/proc").join(pid.to_string()).exists()
    }

    pub fn caller(_from: u16, _to: u16) -> Option<u32> {
        None
    }

    pub fn program_of(_pid: u32) -> Option<PathBuf> {
        None
    }

    pub fn installed() -> Option<PathBuf> {
        None
    }

    pub fn open(_program: &Path, _folder: &Path, _text: &str) -> Result<(), String> {
        Err("solo en Windows".into())
    }

    pub fn window_of(_pid: u32, _title: &str) -> Option<isize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str, more: Value) -> Card {
        let mut all = json!({ "pid": 7, "sessionId": id, "cwd": "C:\\Proyectos\\niño", "entrypoint": "cli", "status": "idle", "statusUpdatedAt": 5000 });
        all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        serde_json::from_value(all).unwrap()
    }

    fn shown(hub: &Hub) -> Vec<Value> {
        hub.watch().0["sessions"].as_array().unwrap().clone()
    }

    /// Como si llevara abierta un rato
    fn wait(terminals: &mut Terminals) {
        for seen in terminals.0.values_mut() {
            seen.since = Instant::now().checked_sub(GRACE).unwrap();
        }
    }

    const A: &str = "aaaaaaaa-0000";
    const B: &str = "bbbbbbbb-0000";

    #[cfg(windows)]
    #[test]
    fn se_sabe_quien_llama() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = server.local_addr().unwrap().port();
        let client = std::net::TcpStream::connect(("127.0.0.1", to)).unwrap();
        // Windows no la muestra como conexión establecida hasta que se acepta el extremo del servidor.
        let (_server_side, _) = server.accept().unwrap();
        let from = client.local_addr().unwrap().port();
        assert_eq!(system::caller(from, to), Some(std::process::id()));
        assert_eq!(system::caller(from, to ^ 1), None);
    }

    #[test]
    fn por_una_sesion_solo_habla_su_proceso() {
        let cards = [card("aaaaaaaa-1", json!({ "pid": 7 })), card("aaaaaaaa-1", json!({ "pid": 8 }))];
        assert!(is_owner(&cards, "aaaaaaaa-1", || Some(7)) && is_owner(&cards, "aaaaaaaa-1", || Some(8)), "abierta en dos terminales");
        assert!(!is_owner(&cards, "aaaaaaaa-1", || Some(9)), "un programa que ha leído la clave");
        assert!(!is_owner(&cards, "aaaaaaaa-1", || None), "o que ya ha colgado");
        assert!(is_owner(&cards, "bbbbbbbb-2", || None), "de esa no se sabe nada");
    }

    #[test]
    fn solo_cuentan_las_que_siguen_abiertas() {
        let dir = std::env::temp_dir().join(format!("steerbar-terminales-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: String| fs::write(dir.join(name), text).unwrap();
        write("7.json", json!({ "pid": 7, "sessionId": A, "procStart": "11", "name": "Arregla el perfil", "nameSource": "auto", "entrypoint": "cli", "loQueVenga": [1] }).to_string());
        write("8.json", json!({ "pid": 8, "sessionId": B }).to_string());
        write("70.json", json!({ "pid": 7, "sessionId": B, "procStart": "11", "startedAt": 5 }).to_string());
        write("6.json", json!({ "pid": 7, "sessionId": "dddddddd-4", "procStart": "11", "startedAt": 9 }).to_string());
        write("9.json", json!({ "pid": 7, "sessionId": "../../otra", "procStart": "11" }).to_string());
        write("10.json", "{ a medias".into());
        write("7.secreto.key", json!({ "pid": 7, "sessionId": "cccccccc-0000", "procStart": "11" }).to_string());
        let cards = cards_in(&dir, |pid, started| (pid, started) == (7, "11"));
        assert_eq!(cards.iter().map(|c| (&*c.session_id, c.title())).collect::<Vec<_>>(), [(A, Some("Arregla el perfil")), (B, None), ("dddddddd-4", None)], "en el orden en que se abrieron");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dos_terminales_en_la_misma_carpeta_son_dos_pestanas() {
        let hub = Hub::default();
        let mut terminals = Terminals::default();
        let open = [card(A, json!({ "name": "Auditoría", "nameSource": "auto", "status": "busy", "promptedAt": 4000 })), card(B, json!({ "name": "nino-3f", "nameSource": "derived" }))];
        terminals.follow(&hub, &open);
        assert!(shown(&hub).is_empty(), "primero se le deja al plugin");
        wait(&mut terminals);
        terminals.follow(&hub, &open);
        let all = shown(&hub);
        let told = |n: usize| (all[n]["set"]["name"].as_str().unwrap(), all[n]["set"]["project"].as_str().unwrap(), all[n]["set"]["status"].as_str().unwrap(), all[n]["online"] == true);
        assert_eq!((told(0), told(1)), (("Auditoría", "niño", "busy", true), ("", "niño", "idle", true)));
        assert_eq!((&all[0]["set"]["turn"]["at"], &all[1]["set"]["turn"]), (&json!(4000), &Value::Null), "la recién abierta no ha acabado nada");

        // El nombre que se le encuentra después no se lo quita la vuelta siguiente
        hub.rename(B, "Lo del niño", false);
        terminals.follow(&hub, &open);
        assert_eq!(shown(&hub)[1]["set"]["name"], "Lo del niño");

        // Se cierra una terminal
        terminals.follow(&hub, &open[..1]);
        assert_eq!(shown(&hub).len(), 1);
    }

    #[test]
    fn en_vs_code_no_sale_hasta_que_le_escribes() {
        let hub = Hub::default();
        let mut terminals = Terminals::default();
        for (prompted, shows) in [(0, 0), (4000, 1)] {
            let open = [card(A, json!({ "entrypoint": "claude-vscode", "status": "idle", "promptedAt": prompted }))];
            terminals.follow(&hub, &open);
            wait(&mut terminals);
            terminals.follow(&hub, &open);
            assert_eq!(shown(&hub).len(), shows);
        }
    }

    #[test]
    fn si_la_cuenta_el_plugin_no_se_toca() {
        let hub = Hub::default();
        let mut terminals = Terminals::default();
        let linked = json!({ "app": "claude", "project": "niño", "status": "busy", "turn": { "id": "t1" }, "tools": [] });
        hub.update(A, linked.as_object().unwrap().clone(), None);
        let open = [card(A, json!({ "status": "idle" })), card(B, json!({ "status": "busy", "promptedAt": 9 }))];
        terminals.follow(&hub, &open);
        wait(&mut terminals);
        terminals.follow(&hub, &open);
        assert_eq!((&shown(&hub)[0]["set"]["project"], &shown(&hub)[0]["set"]["turn"]), (&linked["project"], &linked["turn"]));
        assert!(hub.send(A, "m1", "hola").is_ok());

        // A la que no tiene plugin no se le puede escribir, y no se calla
        assert!(hub.send(B, "m2", "hola").is_err());
        assert_eq!(hub.known(B), json!({}), "lo que se sabe de ella no le sirve al plugin para seguir");
        // Llega el plugin: desde ahí manda él
        hub.update(B, linked.as_object().unwrap().clone(), None);
        terminals.follow(&hub, &open);
        assert_eq!((&shown(&hub)[1]["set"]["local"], &shown(&hub)[1]["set"]["turn"]["id"]), (&json!(false), &json!("t1")));
        assert!(hub.send(B, "m3", "hola").is_ok());
        assert_eq!(shown(&hub)[0]["set"]["terminal"], true);
        terminals.follow(&hub, &[]);
        assert!(shown(&hub).iter().all(|one| one["online"] == false), "se han cerrado sus terminales");
    }

    #[test]
    fn un_encargo_empieza_y_acaba() {
        let mut seen = Seen::default();
        let mut see = |status: &str, prompted: i64, updated: i64| {
            seen.see(&card(A, json!({ "status": status, "promptedAt": prompted, "statusUpdatedAt": updated })));
            seen.turn
        };
        assert_eq!(see("idle", 0, 100), None);
        assert_eq!(see("busy", 1000, 1010), Some((1000, 0)));
        assert_eq!(see("waiting", 1000, 2000), Some((1000, 0)), "esperar un permiso no es acabar");
        assert_eq!(see("idle", 1000, 3000), Some((1000, 3000)));
        assert_eq!(see("idle", 1000, 3000), Some((1000, 3000)));
        assert_eq!(see("busy", 5000, 5001), Some((5000, 0)));
    }

    #[test]
    fn de_la_transcripcion_salen_tu_peticion_y_su_respuesta() {
        let row = |value: Value| value.to_string();
        let rows = [
            row(json!({ "type": "user", "isMeta": true, "message": { "role": "user", "content": "Caveat: …" } })),
            row(json!({ "type": "user", "message": { "role": "user", "content": "<command-name>/clear</command-name>" } })),
            row(json!({ "type": "user", "message": { "role": "user", "content": "Arregla\nel año" } })),
            row(json!({ "type": "assistant", "message": { "role": "assistant", "content": [{ "type": "text", "text": "Hecho: `ñ`" }] } })),
            row(json!({ "type": "assistant", "message": { "role": "assistant", "content": [{ "type": "tool_use", "name": "Bash" }] } })),
            row(json!({ "type": "assistant", "isSidechain": true, "message": { "role": "assistant", "content": [{ "type": "text", "text": "de un subagente" }] } })),
            "{ a medias \"assistant\"".to_owned(),
        ];
        assert_eq!(words_in(&rows), Words { asked: "Arregla el año".into(), said: "Hecho: `ñ`".into() });
        assert_eq!(clip(&"ñ".repeat(200), 90).chars().count(), 90);
        // If you ask for something else and it ends without writing, the previous reply isn't the current one
        let after = [&rows[..], &[row(json!({ "type": "user", "message": { "role": "user", "content": "Otra cosa" } }))]].concat();
        assert_eq!(words_in(&after), Words { asked: "Arregla el año".into(), said: String::new() });
    }

    fn step(second: u32, who: &str, part: Value, more: Value) -> String {
        let mut row = json!({ "type": who, "timestamp": format!("1970-01-01T00:00:{second:02}.000Z"), "message": { "role": who, "content": [part] } });
        row.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        row.to_string()
    }
    fn uses(second: u32, id: &str, input: Value) -> String {
        step(second, "assistant", json!({ "type": "tool_use", "id": id, "name": "Bash", "input": input }), json!({}))
    }
    fn gives(second: u32, id: &str, failed: bool, more: Value) -> String {
        step(second, "user", json!({ "type": "tool_result", "tool_use_id": id, "content": "…", "is_error": failed }), more)
    }

    #[test]
    fn de_la_transcripcion_sale_lo_que_va_haciendo() {
        let rows = [
            uses(1, "t0", json!({ "command": "de otro turno" })),
            gives(2, "t0", false, json!({})),
            uses(10, "t1", json!({ "command": "cargo   test\n--locked", "secreto": "no hace falta", "timeout": 9 })),
            gives(12, "t1", true, json!({})),
            uses(13, "t2", json!({ "apps": [{ "displayName": "Paint" }, "Notas", 3] })),
            gives(14, "t2", true, json!({ "permissionDecision": { "decision": "reject" } })),
            step(15, "assistant", json!({ "type": "tool_use", "id": "t3", "name": "Read", "input": {} }), json!({ "isSidechain": true })),
            uses(16, "t4", json!({ "command": "ñ".repeat(900) })),
            gives(17, "de una línea que ya no se ve", false, json!({})),
            "{ a medias \"tool_use\"".to_owned(),
        ];
        let told = |seen: &Seen| seen.tools().iter().map(|t| (t["id"].as_str().unwrap().to_owned(), t["end"].as_i64().unwrap(), t["status"].as_str().unwrap().to_owned())).collect::<Vec<_>>();
        let is = |id: &str, end: i64, status: &str| (id.to_owned(), end, status.to_owned());
        let mut seen = Seen { steps: steps_in(&rows), ..Seen::default() };
        assert!(told(&seen).is_empty(), "sin turno no hay nada que contar");
        seen.turn = Some((9000, 0));
        assert_eq!(told(&seen), [is("t1", 12000, "error"), is("t2", 14000, "denied"), is("t4", 0, "running")]);
        let tools = seen.tools();
        assert_eq!((&tools[0]["input"], &tools[1]["input"], &tools[0]["turn"]), (&json!({ "command": "cargo test --locked" }), &json!({ "apps": "Paint, Notas" }), &json!("terminal-9000")));
        assert_eq!(tools[2]["input"]["command"].as_str().unwrap().chars().count(), INPUT);
        seen.turn = Some((9000, 18000));
        assert_eq!(told(&seen)[2], is("t4", 18000, "stopped"), "la has parado a medias");
    }

    #[test]
    fn de_una_transcripcion_enorme_se_leen_los_extremos() {
        let path = std::env::temp_dir().join(format!("steerbar-terminal-larga-{}.jsonl", std::process::id()));
        let says = |who: &str, text: &str| step(1, who, json!({ "type": "text", "text": text }), json!({}));
        let filler = says("assistant", &"ñ".repeat(9000));
        let mut rows = vec![says("user", "Lo primero")];
        rows.extend(std::iter::repeat_n(filler, 60));
        rows.extend([says("user", "Lo segundo"), uses(3, "t1", json!({ "command": "ls" })), says("assistant", "Hecho")]);
        fs::write(&path, rows.join("\n")).unwrap();
        assert!(fs::metadata(&path).unwrap().len() > 3 * END);
        let mut seen = Seen { transcript: Some(path.clone()), turn: Some((2000, 0)), ..Seen::default() };
        let busy = card(A, json!({ "status": "busy", "promptedAt": 2000 }));
        seen.read(&busy);
        assert_eq!((&*seen.words.asked, &*seen.words.said, seen.tools().len()), ("Lo primero", "Hecho", 1));
        // Sigue trabajando: solo se vuelve a leer el final, y el título se queda
        rows.extend([uses(4, "t2", json!({ "command": "pwd" })), says("assistant", "Y esto")]);
        fs::write(&path, rows.join("\n")).unwrap();
        seen.read = None;
        seen.read(&busy);
        assert_eq!((&*seen.words.asked, &*seen.words.said, seen.tools().len()), ("Lo primero", "Y esto", 2));
        fs::remove_file(path).unwrap();
    }
}
