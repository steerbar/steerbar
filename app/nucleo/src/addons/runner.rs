//! Un plugin en marcha. La app abre su programa y hablan por líneas: lo que él escribe en su salida
//! es para la tarjeta, y lo que le llega por su entrada es para él. Sin puertos ni claves: quién es
//! lo dice la propia tubería, así que no puede hacerse pasar por otro.
//!
//! Nada de aquí aprueba permisos. Un plugin puede pedirlos y recoger la respuesta, y ya está.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, channel, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle, Thread};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde::Serialize;
use serde_json::{Map, Value, json};
use time::OffsetDateTime;
use tokio::sync::broadcast::error::RecvError;

use super::manifest::{self, API};
use super::page;
use super::process::{Pipes, Process};
use super::session::{self, Told};
use crate::hub::Hub;
use crate::note;

/// Cada cuánto se da por vivo lo que cuenta. Tiene que ser menos de lo que el hub espera callado.
const BEAT: Duration = Duration::from_secs(2);
const MAX_LINE: u64 = 8 * 1024 * 1024;
const MAX_SESSIONS: usize = 64;
const MAX_LOG: u64 = 256 * 1024;
/// Líneas por segundo. A partir de ahí se le lee más despacio, y es él quien espera.
const MAX_PACE: u32 = 120;
/// Los segundos que se esperan antes de volver a abrirlo, cada vez que se cae
const AGAIN: [u64; 4] = [1, 5, 15, 30];
/// Las pruebas no esperan de verdad
const SECOND: u64 = if cfg!(test) { 20 } else { 1000 };
/// Lo que tiene para terminar él solo cuando se le cierra la entrada
const PATIENCE: Duration = Duration::from_millis(3 * SECOND);
/// Si dura esto, lo de antes ya no cuenta
const STEADY: Duration = Duration::from_secs(60);
/// Lo que vale que un fondo diga que ya se ve. Si no lo repite, la tarjeta deja de transparentar.
const SEEN: Duration = Duration::from_secs(2);
/// Cada cuánto se mira si un fondo contesta, y a cuántas se le da por colgado. Se cuentan las veces y no el
/// tiempo, porque el ordenador puede haber estado suspendido.
const LOOK: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 500 });
const HUNG: u32 = 10;
/// Lo que se espera a que un fondo salga de las capturas. Mientras tanto está parado quien va a hacer una.
const ASIDE: Duration = Duration::from_millis(250);
/// Lo que se espera a que conteste a algo de sus páginas. El disco de alguien puede estar dormido.
const ANSWER: Duration = Duration::from_millis(15 * SECOND);
/// Lo que se dice de quien no contesta
const SILENT: &str = "Su programa ha dejado de contestar";

pub struct Spec {
    pub id: String,
    pub folder: PathBuf,
    /// La huella que tenía cuando la persona lo dio por bueno
    pub print: String,
    /// Donde puede guardar lo suyo: su carpeta no se toca
    pub data: PathBuf,
    pub run: Vec<String>,
    pub agent: bool,
    pub can: Vec<String>,
    pub listens: bool,
    pub backdrop: bool,
    pub pages: bool,
    /// El de la tarjeta, el mismo para todos. Puede cambiar con el programa ya abierto.
    pub language: Arc<Mutex<String>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Health {
    Opening,
    On,
    /// Se ha caído y se va a volver a abrir
    Again(String),
    /// Se ha caído demasiadas veces
    Broken(String),
}

/// Cómo va el que pinta detrás de la tarjeta
#[derive(Default)]
struct Painting {
    /// Cuándo ha dicho por última vez que se ve
    seen: Option<Instant>,
    /// Lo último que dijo es que se ve: algo suyo hay en la pantalla
    there: bool,
    /// Se le ha hablado y todavía no ha contestado
    asked: bool,
    /// Ha contestado algo desde la última vez que se miró
    answered: bool,
    /// Lo último que se le ha dicho, por si hay que repetírselo
    frame: Option<Value>,
    /// Si lo suyo sale en las capturas, según él. Nada, si aún no lo ha dicho.
    captured: Option<bool>,
}

/// Lo que la tarjeta necesita saber de quien pinta detrás
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Painted {
    /// Ya se ve: puede transparentar
    pub ready: bool,
    /// No puede pintar mientras ella salga en las capturas
    pub refused: bool,
}

struct Shared {
    on: AtomicBool,
    painting: Mutex<Painting>,
    /// Quien pinta detrás ha contestado algo
    replied: Condvar,
    /// Por donde se le habla mientras está abierto
    line: Mutex<Option<SyncSender<String>>>,
    process: Mutex<Option<Arc<Process>>>,
    health: Mutex<Health>,
    /// Para enseñar que ha cambiado cómo está
    changed: Box<dyn Fn() + Send + Sync>,
    /// Las conversaciones que ha contado este programa, no el que hubiera antes
    live: Mutex<HashMap<String, Told>>,
    /// La última lista de páginas que ha contado
    pages: Mutex<Option<Value>>,
    /// Lo que se le ha pedido de ellas y aún no ha contestado, y cuántas cosas van
    asks: Mutex<HashMap<u64, SyncSender<Map<String, Value>>>>,
    count: AtomicU64,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    fn is_on(&self) -> bool {
        self.on.load(Ordering::SeqCst)
    }

    /// Le deja una línea. Si no las está leyendo no se le espera: es que no contesta.
    fn say(&self, news: &Value) -> bool {
        lock(&self.line).as_ref().is_some_and(|line| line.try_send(news.to_string()).is_ok())
    }

    fn feels(&self, now: Health) {
        let before = std::mem::replace(&mut *lock(&self.health), now.clone());
        if before != now {
            (self.changed)();
        }
    }
}

pub struct Run {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl Run {
    pub fn start(spec: Spec, hub: Arc<Hub>, changed: impl Fn() + Send + Sync + 'static) -> Self {
        let shared = Arc::new(Shared { on: true.into(), painting: Mutex::default(), replied: Condvar::new(), line: Mutex::default(), process: Mutex::default(), health: Mutex::new(Health::Opening), changed: Box::new(changed), live: Mutex::default(), pages: Mutex::default(), asks: Mutex::default(), count: AtomicU64::default() });
        if spec.agent {
            let to = shared.clone();
            let can = spec.can.clone();
            hub.open_door(&spec.id, Arc::new(move |news| {
                let allowed = match news["type"].as_str() {
                    Some("message") => can.iter().any(|c| c == "write"),
                    Some("new") => can.iter().any(|c| c == "new"),
                    _ => true,
                };
                allowed && to.say(&news)
            }));
        }
        let mine = shared.clone();
        let worker = thread::spawn(move || keep(&spec, &hub, &mine));
        Self { shared, worker: Some(worker) }
    }

    pub fn health(&self) -> Health {
        lock(&self.shared.health).clone()
    }

    /// Le dice dónde está la tarjeta o, sin nada, que quite lo que haya pintado
    pub fn backdrop(&self, frame: Option<Value>) -> Painted {
        // Sin soltarlo: podría contestar antes de que quede apuntado que se le ha hablado
        let mut painting = lock(&self.shared.painting);
        let refused = painting.frame.as_ref().is_some_and(|f| f["captured"] == true) && !painting.there && painting.captured == Some(false);
        painting.asked = true;
        if frame.is_none() {
            painting.seen = None;
        }
        let sent = self.shared.say(painting.frame.insert(frame.unwrap_or_else(|| json!({ "type": "backdrop", "hwnd": 0, "pieces": [] }))));
        Painted { ready: sent && painting.seen.is_some_and(|at| at.elapsed() < SEEN), refused }
    }

    /// Le repite lo último, con la tarjeta dentro o fuera de las capturas. Lo que devuelve espera a que diga
    /// que lo suyo también.
    pub fn captured(&self, yes: bool) -> Option<impl FnOnce() + 'static> {
        let mut painting = lock(&self.shared.painting);
        let frame = painting.frame.as_mut()?;
        frame["captured"] = yes.into();
        if !self.shared.say(frame) {
            return None;
        }
        (painting.asked, painting.captured) = (true, None);
        let shared = self.shared.clone();
        Some(move || drop(shared.replied.wait_timeout_while(lock(&shared.painting), ASIDE, |now| now.captured != Some(yes))))
    }

    /// Su lista de páginas, tal como la ha contado
    pub fn pages(&self) -> Option<Value> {
        lock(&self.shared.pages).clone()
    }

    /// Le pide algo de sus páginas. Lo que devuelve espera a que conteste.
    pub fn page(&self, order: &page::Order) -> impl FnOnce() -> Result<Value, String> + use<> {
        let shared = self.shared.clone();
        let ask = shared.count.fetch_add(1, Ordering::Relaxed) + 1;
        let (send, answer) = sync_channel(1);
        // Antes de decírselo: podría contestar ya
        lock(&shared.asks).insert(ask, send);
        let mut line = json!({ "type": "page", "ask": ask });
        if let Ok(Value::Object(order)) = serde_json::to_value(order) {
            line.as_object_mut().expect("lo es").extend(order);
        }
        let sent = shared.say(&line);
        move || {
            // Si se cae mientras, deja de haber quien conteste y no se espera más
            let news = sent.then(|| answer.recv_timeout(ANSWER).ok()).flatten();
            lock(&shared.asks).remove(&ask);
            page::answer(&news.ok_or(SILENT)?)
        }
    }

    /// La tarjeta ha cambiado de idioma. Sigue abierto y no se le saluda otra vez: perdería lo que estuviera
    /// haciendo. Quien no lo entienda se salta la línea.
    pub fn set_language(&self, language: &str) {
        self.shared.say(&json!({ "type": "language", "language": language }));
    }

    /// Lo cierra y espera a que se haya ido, con todo lo que contaba
    pub fn stop(mut self) {
        self.shared.on.store(false, Ordering::SeqCst);
        // Cerrarle la entrada es decirle que termine
        lock(&self.shared.line).take();
        if let Some(worker) = self.worker.take() {
            Thread::unpark(worker.thread());
            let start = Instant::now();
            while !worker.is_finished() && start.elapsed() < PATIENCE * 2 {
                thread::sleep(Duration::from_millis(20));
            }
            // Ni lee ni contesta: puede estar colgado con la tubería llena
            if !worker.is_finished() && let Some(process) = lock(&self.shared.process).clone() {
                process.kill();
            }
            let _ = worker.join();
        }
    }
}

/// Lo mantiene abierto. Si se cae vuelve a probar, cada vez más tarde, y al final lo deja.
fn keep(spec: &Spec, hub: &Arc<Hub>, shared: &Arc<Shared>) {
    let mut falls = 0;
    while shared.is_on() {
        // Puede haber pasado un rato desde la última vez
        if manifest::print_of(&spec.folder).as_ref() != Ok(&spec.print) {
            note(&format!("Plugin {}: su carpeta ha cambiado y no se abre", spec.id));
            shared.feels(Health::Broken("Su carpeta ha cambiado desde que lo diste por bueno".into()));
            break;
        }
        let start = Instant::now();
        let ended = live(spec, hub, shared);
        if !shared.is_on() {
            break;
        }
        let why = match ended {
            Ok(why) => why,
            // Si ni siquiera se puede abrir, volver a probar no cambia nada
            Err(why) => {
                note(&format!("Plugin {}: no se ha podido abrir", spec.id));
                shared.feels(Health::Broken(why));
                break;
            }
        };
        falls = if start.elapsed() > STEADY { 1 } else { falls + 1 };
        note(&format!("Plugin {}: se ha cerrado solo, y van {falls}", spec.id));
        let Some(wait) = AGAIN.get(falls - 1) else {
            shared.feels(Health::Broken(why));
            break;
        };
        shared.feels(Health::Again(why));
        let until = Instant::now() + Duration::from_millis(wait * SECOND);
        while shared.is_on() && let Some(left) = until.checked_duration_since(Instant::now()) {
            thread::park_timeout(left);
        }
    }
    hub.evict(&spec.id);
}

/// Una vida entera del programa. Devuelve por qué ha terminado o, si no se ha podido abrir, por qué no.
fn live(spec: &Spec, hub: &Arc<Hub>, shared: &Arc<Shared>) -> Result<String, String> {
    fs::create_dir_all(&spec.data).map_err(|e| format!("No puedo preparar su carpeta de datos: {e}"))?;
    let (process, Pipes { input, output, errors }) = Process::open(&spec.folder, &spec.data, &spec.run)?;
    let process = Arc::new(process);
    *lock(&shared.process) = Some(process.clone());
    lock(&shared.live).clear();

    let (send, receive) = sync_channel(256);
    {
        // Sin soltar la línea: si el idioma cambia justo ahora, o va ya en el saludo o le llega detrás
        let mut line = lock(&shared.line);
        let hello = json!({ "type": "hello", "api": API, "version": env!("CARGO_PKG_VERSION"), "language": *lock(&spec.language), "data": spec.data });
        let _ = send.send(hello.to_string());
        *line = Some(send);
    }
    if spec.listens {
        let (hub, shared) = (hub.clone(), shared.clone());
        let mine = format!("{}:", spec.id);
        thread::spawn(move || overhear(&hub, &shared, &mine));
    }
    // Lo han apagado justo mientras se abría
    if !shared.is_on() {
        lock(&shared.line).take();
    }
    let writer = {
        let (hub, shared, process, id) = (hub.clone(), shared.clone(), process.clone(), spec.id.clone());
        thread::spawn(move || {
            talk(input, &receive, || {
                shared.feels(Health::On);
                let all: Vec<String> = lock(&shared.live).keys().map(|own| format!("{id}:{own}")).collect();
                hub.touch(all.iter().map(String::as_str));
            });
            process.finish(PATIENCE);
        })
    };
    let last = {
        let log = spec.data.join("registro.txt");
        thread::spawn(move || complain(errors, &log))
    };
    *lock(&shared.painting) = Painting::default();
    let (over, ends) = channel::<()>();
    let guard = spec.backdrop.then(|| {
        let (shared, process) = (shared.clone(), process.clone());
        thread::spawn(move || watch(&shared, &process, &ends))
    });
    let ended = listen(spec, hub, shared, output);
    drop(over);
    let hung = guard.is_some_and(|guard| guard.join().unwrap_or_default());
    *lock(&shared.painting) = Painting::default();
    lock(&shared.line).take();
    lock(&shared.asks).clear();
    let _ = writer.join();
    let last = last.join().unwrap_or_default();
    Ok(match ended {
        _ if hung => SILENT.into(),
        Err(why) => why,
        Ok(()) if !last.is_empty() => last,
        Ok(()) => "Su programa se ha cerrado sin decir por qué".into(),
    })
}

/// Un fondo colgado deja en la pantalla lo que haya pintado, y nadie más se lo puede quitar: se cierra, y se
/// abre otra vez como si se hubiera caído. `true` si ha hecho falta.
fn watch(shared: &Shared, process: &Process, ends: &Receiver<()>) -> bool {
    let mut silent = 0;
    while ends.recv_timeout(LOOK) == Err(RecvTimeoutError::Timeout) {
        // Con la tarjeta delante casi siempre hay una pregunta recién hecha: lo que cuenta es que no llegue nada
        let quiet = {
            let mut painting = lock(&shared.painting);
            let answered = std::mem::take(&mut painting.answered);
            painting.there && painting.asked && !answered
        };
        silent = if quiet { silent + 1 } else { 0 };
        if silent >= HUNG {
            process.kill();
            return true;
        }
    }
    false
}

/// Le va escribiendo lo que es para él, y de paso da por vivo lo que cuenta
fn talk(mut input: impl Write, lines: &Receiver<String>, beat: impl Fn()) {
    let mut last = Instant::now();
    loop {
        match lines.recv_timeout(BEAT) {
            Ok(line) => {
                if input.write_all((line + "\n").as_bytes()).and_then(|()| input.flush()).is_err() {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if last.elapsed() >= BEAT {
            last = Instant::now();
            beat();
        }
    }
}

/// Le cuenta lo que hacen los demás agentes: primero cómo está todo, y luego cada novedad. Lo suyo no:
/// si contestara a lo que él mismo cuenta, no acabaría nunca.
fn overhear(hub: &Hub, shared: &Shared, mine: &str) {
    // Se pide cada vez: si se lo quedara, el programa no se enteraría de que se le cierra la entrada
    let send = |line: String| {
        let to = lock(&shared.line).clone();
        to.is_some_and(|to| to.send(line).is_ok())
    };
    let now = |hub: &Hub| {
        let (mut all, news) = hub.watch();
        all["type"] = "now".into();
        for (list, name) in [("sessions", "id"), ("requests", "session")] {
            if let Some(list) = all[list].as_array_mut() {
                list.retain(|one| !one[name].as_str().is_some_and(|id| id.starts_with(mine)));
            }
        }
        (all.to_string(), news)
    };
    let (all, mut news) = now(hub);
    if !send(all) {
        return;
    }
    loop {
        let line = match news.blocking_recv() {
            Ok(line) => {
                let heard = serde_json::from_str::<Value>(&line).is_ok_and(|news| {
                    let of = |name: &str| news[name].as_str().unwrap_or_default();
                    let session = if of("type") == "request" { news["request"]["session"].as_str().unwrap_or_default() } else { of("session") };
                    matches!(of("type"), "session" | "text" | "gone" | "request" | "closed") && !session.starts_with(mine)
                });
                if !heard {
                    continue;
                }
                line.to_string()
            }
            // Se ha quedado atrás: se le cuenta todo otra vez
            Err(RecvError::Lagged(_)) => {
                let (all, fresh) = now(hub);
                news = fresh;
                all
            }
            Err(RecvError::Closed) => return,
        };
        if !send(line) {
            return;
        }
    }
}

/// Guarda aparte lo que diga de sus fallos, y se queda con la línea que mejor lo explica
fn complain(errors: impl Read, log: &Path) -> String {
    let (mut last, mut best) = (String::new(), String::new());
    let mut file: Option<File> = None;
    for line in BufReader::new(errors).split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line).trim_end().to_owned();
        if line.trim().is_empty() {
            continue;
        }
        if fs::metadata(log).is_ok_and(|m| m.len() > MAX_LOG) {
            file = None;
            let _ = fs::remove_file(log);
        }
        if file.is_none() {
            file = OpenOptions::new().append(true).create(true).open(log).ok();
        }
        if let Some(file) = &mut file {
            let _ = writeln!(file, "{line}");
        }
        let short = session::cut(line.trim(), 240);
        if ["Error", "error:", "panicked"].iter().any(|word| short.contains(word)) {
            best.clone_from(&short);
        }
        last = short;
    }
    if best.is_empty() { last } else { best }
}

fn now() -> i64 {
    i64::try_from(OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000).unwrap_or_default()
}

/// Lee lo que cuenta hasta que se cierra
fn listen(spec: &Spec, hub: &Hub, shared: &Shared, output: impl Read) -> Result<(), String> {
    let mut output = BufReader::new(output);
    let mut line = Vec::new();
    let (mut since, mut count) = (Instant::now(), 0);
    loop {
        line.clear();
        match output.by_ref().take(MAX_LINE).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return Ok(()),
            Ok(_) if !line.ends_with(b"\n") && line.len() as u64 >= MAX_LINE => return Err(format!("Ha mandado una línea de más de {} MB", MAX_LINE >> 20)),
            Ok(_) => {}
        }
        if !shared.is_on() {
            return Ok(());
        }
        if let Ok(Value::Object(news)) = serde_json::from_slice(line.trim_ascii()) {
            shared.feels(Health::On);
            hear(spec, hub, shared, &news);
        }
        count += 1;
        if since.elapsed() >= Duration::from_secs(1) {
            (since, count) = (Instant::now(), 0);
        } else if count >= MAX_PACE {
            thread::sleep(Duration::from_secs(1).saturating_sub(since.elapsed()));
        }
    }
}

fn hear(spec: &Spec, hub: &Hub, shared: &Shared, news: &Map<String, Value>) {
    let nothing = Value::Null;
    let of = |name: &str| news.get(name).unwrap_or(&nothing);
    let text = |name: &str| of(name).as_str().unwrap_or_default();
    // Un nombre raro o larguísimo no llega a ninguna parte
    let named = |name: &str| Some(text(name)).filter(|id| (1..=200).contains(&id.len()) && !id.contains(char::is_control));
    let whole = |own: &str| format!("{}:{own}", spec.id);
    if spec.backdrop && text("type") == "backdrop" {
        let there = of("ready") == true;
        let mut painting = lock(&shared.painting);
        let frame = painting.frame.take();
        *painting = Painting { seen: there.then(Instant::now), there, asked: false, answered: true, frame, captured: of("captured").as_bool() };
        shared.replied.notify_all();
    }
    if spec.pages && text("type") == "pages" {
        let list = page::list(&spec.id, news);
        // Repetir lo mismo no molesta a nadie
        if lock(&shared.pages).replace(list.clone()).as_ref() != Some(&list) {
            hub.teller()(list);
        }
    }
    if spec.pages && text("type") == "page" {
        let waiting = of("ask").as_u64().and_then(|ask| lock(&shared.asks).remove(&ask));
        if let Some(waiting) = waiting {
            let _ = waiting.try_send(news.clone());
        }
    }
    if !spec.agent {
        return;
    }
    match text("type") {
        "session" => {
            let Some(own) = named("id") else { return };
            let mut live = lock(&shared.live);
            if !live.contains_key(own) && live.len() >= MAX_SESSIONS {
                return;
            }
            let told = live.entry(own.to_owned()).or_default();
            let empty = Map::new();
            let all = told.hear(&spec.id, of("set").as_object().unwrap_or(&empty), of("said").as_str(), now());
            let id = whole(own);
            hub.update(&id, all, None);
            hub.speak(&id, told.turn(), &told.said, told.from);
        }
        "bye" => {
            let Some(own) = named("id") else { return };
            lock(&shared.live).remove(own);
            hub.bye(&whole(own));
        }
        "ask" => {
            let (Some(own), Some(id)) = (named("session"), named("id")) else { return };
            let allowed = spec.can.iter().any(|c| c == "ask");
            let ready = session::request(of("request")).filter(|_| allowed).map(|mut request| {
                request["app"] = spec.id.clone().into();
                request
            });
            if !ready.is_some_and(|request| hub.ask(&whole(own), &whole(id), request)) {
                // Que no se quede esperando una respuesta que nadie va a poder dar
                shared.say(&json!({ "type": "answer", "session": own, "request": id, "answer": null }));
            }
        }
        "closed" => {
            let Some(id) = named("id") else { return };
            hub.close(&whole(id), if text("by") == "steerbar" { "steerbar" } else { "app" });
        }
        "result" => {
            let Some(id) = named("id") else { return };
            let status = text("status");
            if matches!(status, "queued" | "delivered" | "refused") {
                let session = named("session").map_or("nueva".to_owned(), whole);
                hub.result(&session, id, status, &session::cut(text("reason"), 300));
            }
        }
        "image" => {
            let (Some(own), Some(id)) = (named("session"), named("id")) else { return };
            let mime = text("mime");
            let Ok(bytes) = BASE64_STANDARD.decode(text("data")) else { return };
            if !matches!(mime, "image/png" | "image/jpeg" | "image/gif" | "image/webp") || bytes.is_empty() {
                return;
            }
            let mut live = lock(&shared.live);
            let Some(told) = live.get_mut(own) else { return };
            if hub.add_image(&whole(own), &whole(id), mime, bytes.into()) {
                let all = told.picture(&whole(id), text("tool"), now());
                hub.update(&whole(own), all, None);
            }
        }
        "usage" => {
            let limits = session::limits(of("limits"));
            hub.set_usage(&spec.id, limits, now());
        }
        _ => {}
    }
}
