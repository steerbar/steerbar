//! Lo que Steerbar sabe en cada momento: qué sesiones hay, qué hace cada una y qué
//! permisos o preguntas esperan respuesta. No depende de la red ni de la ventana.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use bytes::Bytes;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::sync::{Notify, broadcast};
use tokio::time::timeout;

use crate::note;
use crate::score::Meter;

/// Cuánto se retiene una consulta del plugin antes de pedirle que vuelva a preguntar.
/// Claude Code corta las suyas a los 30 segundos.
const HOLD: Duration = Duration::from_secs(25);
/// Sin noticias del plugin durante este tiempo, la sesión se da por cerrada.
const SILENCE: Duration = Duration::from_secs(10);
/// Tiempo que tiene el plugin para confirmar que ha recogido una respuesta.
const CONFIRM: Duration = Duration::from_secs(5);
const KEEP_CLOSED: Duration = Duration::from_secs(12 * 3600);
const MAX_IMAGES: usize = 12;
/// Lo que puede llegar a contar el plugin entre todas las sesiones, para que un programa que se haga pasar por
/// él no llene la memoria
const MAX_SESSIONS: usize = 200;
const MAX_REQUESTS: usize = 100;
const MAX_TEXT: usize = 2 * 1024 * 1024;
const MAX_FIELDS: usize = 64;
const MAX_IMAGE_BYTES: usize = 256 * 1024 * 1024;
/// Lo más largo que se enseña en un permiso. Uno mayor se contesta en su aplicación, que lo tiene entero.
pub const MAX_ASK: usize = 400_000;
/// Lo que se contesta si el programa de un plugin no lo recoge
const AWAY: &str = "Ese plugin no contesta ahora mismo";

#[derive(Deserialize)]
pub struct TextPart {
    pub turn: String,
    /// Dónde empieza el último bloque, que es lo que se enseña en vivo
    pub from: usize,
    pub at: usize,
    pub add: String,
}

#[derive(Default)]
struct Session {
    /// Lo que publica el plugin, tal cual: el núcleo no necesita entenderlo
    data: Map<String, Value>,
    turn: String,
    text: String,
    /// Largo de `text` como lo cuenta JavaScript (UTF-16), que es como habla el plugin
    text_len: usize,
    text_from: usize,
    inbox: Vec<Value>,
    wake: Arc<Notify>,
    images: Vec<String>,
    online: bool,
    /// Está abierta en una terminal, pero el plugin no la cuenta: no hay a quién mandarle nada
    listed: bool,
    /// La cuenta el plugin de Claude: es la única clase de sesión que se le deja tocar
    plugged: bool,
    line: Line,
}

/// Lo que se contesta al escribir a una sesión sin plugin
const UNLINKED: &str = "Esa sesión ya estaba abierta al conectar Claude. Escribe /reload-plugins en su terminal y prueba otra vez";
/// Y si su plugin llega a través de otro programa
const BLOCKED: &str = "Lo de esa sesión llega a través de otro programa, y Steerbar no lo acepta. Si usas un proxy, pon NO_PROXY=127.0.0.1 y vuelve a abrirla con claude --continue";

impl Session {
    fn transcript(&self) -> Option<&str> {
        self.data.get("transcript")?.as_str().filter(|path| !path.is_empty())
    }

    fn spoken(&self) -> Value {
        json!({ "turn": self.turn, "from": self.text_from, "at": 0, "add": self.text })
    }
}

/// Un permiso o una pregunta. El plugin mantiene abierta una consulta mientras espera.
struct Request {
    session: String,
    data: Value,
    answer: Option<Value>,
    answered: Option<Instant>,
    wake: Arc<Notify>,
    line: Line,
}

/// Consultas abiertas del plugin y cuándo se cerró la última
struct Line {
    open: u32,
    seen: Instant,
}

impl Default for Line {
    fn default() -> Self {
        Self { open: 0, seen: Instant::now() }
    }
}

impl Line {
    fn silent_for(&self, limit: Duration) -> bool {
        self.open == 0 && self.seen.elapsed() > limit
    }
}

/// Lo bastante para distinguir una sesión de otra en el registro. A las de un plugin les pone el nombre
/// él, y puede ser el de un proyecto: de esas se apunta de qué plugin son y una huella.
fn short(session: &str) -> String {
    let Some((owner, own)) = owner_of(session) else { return session.get(..8).unwrap_or(session).to_owned() };
    let mut print = DefaultHasher::new();
    own.hash(&mut print);
    format!("{owner}:{:08x}", print.finish() as u32)
}

pub struct Image {
    pub mime: String,
    pub bytes: Bytes,
}

/// Por dónde le llega a un plugin lo que es para él. Contesta si lo ha podido coger.
pub type Door = Arc<dyn Fn(Value) -> bool + Send + Sync>;

/// Las sesiones y las peticiones de un plugin se llaman `plugin:lo-que-sea`
fn owner_of(id: &str) -> Option<(&str, &str)> {
    id.split_once(':')
}

fn is_of(id: &str, owner: &str) -> bool {
    owner_of(id).is_some_and(|(own, _)| own == owner)
}

/// Which built-in agent a permission arriving over the network belongs to. Claude's plugin doesn't say.
fn asker(request: &Value) -> &'static str {
    if request["app"] == "chatgpt" { "chatgpt" } else { "claude" }
}

#[derive(Default)]
struct State {
    doors: HashMap<String, Door>,
    /// The built-in agents the person has turned off. Nothing gets in from them.
    off: HashSet<&'static str>,
    /// Lo que cuenta la ventana de ChatGPT, para quien sigue sus archivos
    looking_at: String,
    /// Las aplicaciones en cuya ventana hay un mensaje tuyo a medio escribir
    writing: HashSet<&'static str>,
    /// Los primeros mensajes de conversaciones nuevas, con la aplicación que las tiene que empezar
    firsts: Vec<(String, String, String)>,
    /// El uso de cada cuenta que se ha leído en una ventana
    usage: BTreeMap<String, Value>,
    sessions: BTreeMap<String, Session>,
    requests: BTreeMap<String, Request>,
    /// Los permisos que se han abierto por la red. Ninguno se abre dos veces.
    asked: HashSet<String>,
    images: HashMap<String, Arc<Image>>,
}

pub struct Hub {
    state: Mutex<State>,
    news: broadcast::Sender<Arc<str>>,
}

/// Cierra la cuenta de una consulta abierta aunque el plugin corte a mitad
struct OnLine<'a> {
    hub: &'a Hub,
    session: String,
    request: Option<String>,
}

impl Drop for OnLine<'_> {
    fn drop(&mut self) {
        let mut state = self.hub.lock();
        let line = match &self.request {
            Some(id) => state.requests.get_mut(id).map(|r| &mut r.line),
            None => state.sessions.get_mut(&self.session).map(|s| &mut s.line),
        };
        if let Some(line) = line {
            line.open = line.open.saturating_sub(1);
            line.seen = Instant::now();
        }
    }
}

impl Default for Hub {
    fn default() -> Self {
        Self { state: Mutex::default(), news: broadcast::channel(1024).0 }
    }
}

impl Hub {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn tell(&self, news: Value) {
        let _ = self.news.send(news.to_string().into());
    }

    /// Para que otras partes le cuenten algo a la interfaz
    pub fn teller(&self) -> impl Fn(Value) + Send + Sync + 'static {
        let news = self.news.clone();
        move |value| {
            let _ = news.send(value.to_string().into());
        }
    }

    /* ---------- Interfaz ---------- */

    /// Novedades a partir de ahora, junto con una foto de todo lo que hay
    pub fn watch(&self) -> (Value, broadcast::Receiver<Arc<str>>) {
        let state = self.lock();
        let sessions: Vec<Value> = state
            .sessions
            .iter()
            .map(|(id, s)| json!({ "id": id, "online": s.online, "set": s.data, "text": s.spoken() }))
            .collect();
        let requests: Vec<&Value> = state.requests.values().filter(|r| r.answered.is_none()).map(|r| &r.data).collect();
        let hello = json!({ "type": "hello", "sessions": sessions, "requests": requests, "usage": state.usage });
        (hello, self.news.subscribe())
    }

    /// Entrega al plugin la respuesta a un permiso o a una pregunta
    pub fn answer(&self, id: &str, answer: Value) -> Result<(), &'static str> {
        let mut state = self.lock();
        let state = &mut *state;
        let request = state.requests.get_mut(id).ok_or("Ya no espera respuesta")?;
        if request.answered.is_some() {
            return Err("Ya se ha respondido");
        }
        if let Some((owner, own)) = owner_of(id) {
            let session = owner_of(&request.session).map_or(&*request.session, |(_, own)| own);
            let news = json!({ "type": "answer", "session": session, "request": own, "answer": answer });
            request.answered = Some(Instant::now());
            // Si no lo confirma, la limpieza lo dará por perdido, como con cualquier otro
            return state.doors.get(owner).is_some_and(|door| door(news)).then_some(()).ok_or(AWAY);
        }
        if request.line.silent_for(Duration::from_secs(2)) {
            return Err("La sesión no responde");
        }
        request.answer = Some(answer);
        request.answered = Some(Instant::now());
        request.wake.notify_one();
        Ok(())
    }

    /// Deja un mensaje para una sesión; el plugin lo recoge al momento
    pub fn send(&self, session: &str, id: &str, text: &str) -> Result<(), &'static str> {
        let mut state = self.lock();
        let state = &mut *state;
        let target = state.sessions.get_mut(session).filter(|s| s.online).ok_or("Esa conversación está cerrada")?;
        if target.listed {
            return Err(if target.data.contains_key("blocked") { BLOCKED } else { UNLINKED });
        }
        if let Some((owner, own)) = owner_of(session) {
            let news = json!({ "type": "message", "session": own, "id": id, "text": text });
            return state.doors.get(owner).is_some_and(|door| door(news)).then_some(()).ok_or(AWAY);
        }
        target.inbox.push(json!({ "id": id, "kind": "send", "text": text }));
        target.wake.notify_one();
        Ok(())
    }

    /* ---------- Terminales ---------- */

    /// Si nadie más cuenta esa sesión. Lo que haya dicho el plugin vale más, aunque ahora esté callado.
    pub fn can_list(&self, id: &str) -> bool {
        self.lock().sessions.get(id).is_none_or(|session| session.listed)
    }

    /// Una sesión abierta en una terminal que el plugin no cuenta
    pub fn list(&self, id: &str, set: Map<String, Value>) {
        let mut state = self.lock();
        if state.sessions.get(id).is_none_or(|session| session.listed) {
            self.apply(&mut state, id, set, None);
            if let Some(session) = state.sessions.get_mut(id) {
                session.listed = true;
            }
        }
    }

    /// Su terminal se ha cerrado
    pub fn unlist(&self, id: &str) {
        if self.lock().sessions.get(id).is_some_and(|session| session.listed) {
            self.bye(id);
            self.forget(id);
        }
    }

    /// Algo de esa sesión que el plugin no sabe: `auto`, la ha lanzado un programa y no es una ventana tuya;
    /// `terminal`, está abierta en una
    pub fn mark(&self, id: &str, what: &str) {
        let mut state = self.lock();
        if state.sessions.get(id).is_some_and(|s| s.online && !s.listed && !s.data.contains_key(what)) {
            self.apply(&mut state, id, Map::from_iter([(what.to_owned(), true.into())]), None);
        }
    }

    /// Alguien que no es su proceso ha querido contarla. Si no la cuenta nadie más, puede que sea su plugin a
    /// través de un proxy: se dice, porque cerrarla y abrirla no lo arregla. Las de la app de escritorio solo se
    /// ven en su ventana, y ahí no se sabe cuál es: se dice en todas las que no están conectadas.
    pub fn block(&self, id: &str) {
        let mut state = self.lock();
        let is_window = |id: &str, s: &Session| s.online && id.starts_with("ventana-") && s.data.get("app").is_some_and(|app| app == "claude") && s.data.get("local").is_some_and(|local| local == true);
        let whose: Vec<String> = match state.sessions.get(id) {
            Some(session) => session.listed.then(|| id.to_owned()).into_iter().collect(),
            None => state.sessions.iter().filter(|(id, s)| is_window(id, s)).map(|(id, _)| id.clone()).collect(),
        };
        for id in whose {
            let listed = state.sessions[&id].listed;
            if !state.sessions[&id].data.contains_key("blocked") {
                self.apply(&mut state, &id, Map::from_iter(["local", "blocked"].map(|what| (what.to_owned(), true.into()))), None);
                state.sessions.get_mut(&id).expect("la acaba de poner").listed = listed;
            }
        }
    }

    /// Lo que cuenta el plugin de Claude de una sesión suya. Nada, si es de otro o si ya no cabe.
    pub fn plug(&self, id: &str, set: Map<String, Value>, text: Option<TextPart>) -> Option<bool> {
        let mut state = self.lock();
        if state.off.contains("claude") {
            return None;
        }
        let known = state.sessions.get(id);
        let fits = match known {
            Some(session) => session.plugged || session.listed,
            None => state.sessions.values().filter(|s| s.online && s.plugged).count() < MAX_SESSIONS,
        };
        let fields = known.map_or(0, |s| s.data.len()) + set.keys().filter(|key| known.is_none_or(|s| !s.data.contains_key(*key))).count();
        if !fits || fields > MAX_FIELDS {
            return None;
        }
        let long = known.map_or(0, |s| s.text.len());
        let text = text.filter(|part| part.add.len() + if part.at == 0 { 0 } else { long } <= MAX_TEXT);
        let whole = self.apply(&mut state, id, set, text);
        if let Some(session) = state.sessions.get_mut(id) {
            session.plugged = true;
        }
        Some(whole)
    }

    pub fn is_plugged(&self, id: &str) -> bool {
        self.lock().sessions.get(id).is_some_and(|session| session.plugged)
    }

    /// De qué sesión es un permiso o una pregunta que espera
    pub fn session_of(&self, request: &str) -> Option<String> {
        self.lock().requests.get(request).map(|r| r.session.clone())
    }

    /// Lo que pide esa sesión se contesta en su aplicación
    pub fn give_back(&self, session: &str) {
        let asked: Vec<String> = self.lock().requests.iter().filter(|(_, r)| r.session == session && r.answered.is_none()).map(|(id, _)| id.clone()).collect();
        for id in asked {
            self.close(&id, "app");
        }
    }

    pub fn is_online(&self, session: &str) -> bool {
        self.lock().sessions.get(session).is_some_and(|s| s.online)
    }

    /// Hay algo tuyo por contestar en esa sesión
    pub fn is_asking(&self, session: &str) -> bool {
        self.lock().requests.values().any(|r| r.session == session)
    }

    pub fn is_idle(&self) -> bool {
        let state = self.lock();
        state.requests.is_empty() && state.writing.is_empty()
    }

    /// Las sesiones de Claude abiertas y dónde guarda cada conversación
    pub fn open_sessions(&self) -> Vec<(String, String)> {
        self.lock().sessions.iter().filter(|(_, s)| s.online && s.data.get("app").is_some_and(|app| app == "claude")).map(|(id, s)| (id.clone(), s.transcript().unwrap_or_default().to_owned())).collect()
    }

    /// El título de la conversación de Codex que enseña la ventana de ChatGPT, si enseña una
    pub fn look_at(&self, title: String) {
        self.lock().looking_at = title;
    }

    pub fn set_writing(&self, app: &'static str, writing: bool) {
        let all = &mut self.lock().writing;
        let _ = if writing { all.insert(app) } else { all.remove(app) };
    }

    /// El uso de una cuenta, leído ahora en su ventana
    pub fn set_usage(&self, app: &str, limits: Value, at: i64) {
        let mut state = self.lock();
        if state.off.contains(app) {
            return;
        }
        let known = &mut state.usage;
        if known.get(app).is_some_and(|usage| usage["limits"] == limits && at - usage["limitsAt"].as_i64().unwrap_or(0) < 60_000) {
            return;
        }
        let usage = json!({ "limits": limits, "limitsAt": at });
        self.tell(json!({ "type": "usage", "app": app, "set": usage }));
        known.insert(app.to_owned(), usage);
    }

    pub fn is_looking_at(&self, title: &str) -> bool {
        self.lock().looking_at == title
    }

    /// Si esa aplicación ya tiene otra sesión con ese título. Las que aún no tienen no son la misma.
    pub fn has_another(&self, app: &str, title: &str, is_mine: impl Fn(&str) -> bool) -> bool {
        if title.is_empty() {
            return false;
        }
        let named = |s: &Session| ["name", "title"].iter().any(|key| s.data.get(*key).is_some_and(|t| t == title));
        self.lock().sessions.iter().any(|(id, s)| s.online && s.data.get("app").map_or(app == "claude", |known| known == app) && named(s) && !is_mine(id))
    }

    /// Si esa aplicación ya tiene otra sesión, aún sin nombre, que empezó con ese mensaje: hasta que se lo
    /// ponen, su título es ese mensaje, que puede estar recortado.
    pub fn has_begun(&self, app: &str, first: &str, is_mine: impl Fn(&str) -> bool) -> bool {
        let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let first = words(first);
        let same = |s: &Session| !s.data.contains_key("name") && s.data.get("title").and_then(Value::as_str).is_some_and(|title| match title.strip_suffix('…') {
            Some(start) => first.starts_with(&words(start)),
            None => !title.is_empty() && first == words(title),
        });
        self.lock().sessions.iter().any(|(id, s)| s.online && s.data.get("app").is_some_and(|known| known == app) && same(s) && !is_mine(id))
    }

    /// El archivo donde se escribe la conversación
    pub fn transcript(&self, id: &str) -> Option<String> {
        self.lock().sessions.get(id)?.transcript().map(str::to_owned)
    }

    /// What it has spent so far, if the plugin reports it
    pub fn cost(&self, id: &str) -> Option<Meter> {
        Meter::deserialize(self.lock().sessions.get(id)?.data.get("cost")?).ok()
    }

    /// El nombre que la aplicación le ha puesto a la conversación
    pub fn rename(&self, id: &str, name: &str, desktop: bool) {
        let mut state = self.lock();
        let Some(session) = state.sessions.get_mut(id) else { return };
        if session.data.get("name").and_then(Value::as_str) == Some(name) {
            return;
        }
        note(&format!("Sesión {}: título nuevo, de {}", short(id), if desktop { "la app de escritorio" } else { "la conversación" }));
        session.data.insert("name".into(), name.into());
        self.tell(json!({ "type": "session", "session": id, "online": session.online, "set": { "name": name } }));
    }

    pub fn image(&self, id: &str) -> Option<Arc<Image>> {
        self.lock().images.get(id).cloned()
    }

    /// About the Claude session this screenshot belongs to: which one it is, where it is written and which
    /// others are missing
    pub fn lost_images(&self, id: &str) -> Option<(String, String, Vec<String>)> {
        let state = self.lock();
        let told = |s: &Session| -> Vec<String> { s.data.get("images").and_then(Value::as_array).into_iter().flatten().filter_map(|i| i["id"].as_str().map(str::to_owned)).collect() };
        state.sessions.iter().filter(|(_, s)| s.plugged).find_map(|(session, s)| {
            let all = told(s);
            let lost = all.contains(&id.to_owned()).then(|| all.into_iter().filter(|one| !state.images.contains_key(one)).collect())?;
            Some((session.clone(), s.transcript()?.to_owned(), lost))
        })
    }

    /// Quita de la lista una sesión ya cerrada
    pub fn forget(&self, session: &str) {
        let mut state = self.lock();
        if state.sessions.get(session).is_some_and(|s| !s.online) {
            state.remove_session(session);
            self.tell(json!({ "type": "gone", "session": session }));
        }
    }

    /* ---------- Plugin ---------- */

    /// Aplica los cambios de una sesión. Devuelve `true` si hace falta que la cuente entera.
    pub fn update(&self, id: &str, set: Map<String, Value>, text: Option<TextPart>) -> bool {
        self.apply(&mut self.lock(), id, set, text)
    }

    fn apply(&self, state: &mut State, id: &str, mut set: Map<String, Value>, text: Option<TextPart>) -> bool {
        // Whoever was reading it may take a moment to find out it has been turned off
        if set.get("app").and_then(Value::as_str).is_some_and(|app| state.off.contains(app)) {
            return false;
        }
        if !state.sessions.contains_key(id) && !set.contains_key("app") {
            return true;
        }
        let session = state.sessions.entry(id.to_owned()).or_default();
        session.line.seen = Instant::now();
        // Hasta ahora solo se sabía que estaba abierta. Ya la cuenta el plugin.
        if std::mem::take(&mut session.listed) {
            set.entry("local").or_insert(false.into());
        }
        // Quien publica puede repetir lo que ya había. A la tarjeta solo le va lo que ha cambiado.
        set.retain(|key, value| session.data.get(key) != Some(value));
        let back = !std::mem::replace(&mut session.online, true);
        if back {
            note(&format!("Sesión {} conectada", short(id)));
        }
        if back || !set.is_empty() {
            self.tell(json!({ "type": "session", "session": id, "online": true, "set": set }));
        }
        let points = |data: &Map<String, Value>| data.get("tasks").and_then(Value::as_array).map_or(0, Vec::len);
        let (status, plan) = (session.data.get("status").cloned(), points(&session.data));
        session.data.extend(set);
        if session.data.get("status") != status.as_ref() {
            note(&format!("Sesión {}: {}", short(id), session.data["status"].as_str().unwrap_or_default()));
        }
        if plan == 0 && points(&session.data) > 0 {
            note(&format!("Sesión {}: lista de {} puntos", short(id), points(&session.data)));
        }
        if let Some(part) = text {
            if part.turn != session.turn || part.at == 0 {
                session.turn = part.turn.clone();
                session.text.clear();
                session.text_len = 0;
            }
            if session.text_len != part.at {
                return true;
            }
            session.text.push_str(&part.add);
            session.text_len += part.add.encode_utf16().count();
            session.text_from = part.from;
            self.tell(json!({ "type": "text", "session": id, "turn": part.turn, "from": part.from, "at": part.at, "add": part.add }));
        }
        false
    }

    /// Lo último que ha contado la sesión, para el plugin cuando Claude Code lo recarga
    pub fn known(&self, id: &str) -> Value {
        self.lock().sessions.get(id).filter(|s| !s.listed).map_or_else(|| json!({}), |s| json!({ "set": s.data, "text": s.spoken() }))
    }

    /// Espera mensajes para la sesión
    pub async fn inbox(&self, id: &str) -> Vec<Value> {
        let wake = self.lock().sessions.get_mut(id).map(|session| {
            session.line.open += 1;
            session.wake.clone()
        });
        let Some(wake) = wake else {
            // Sin sesión no hay nada que esperar, pero se evita que el plugin pregunte sin parar
            tokio::time::sleep(Duration::from_secs(1)).await;
            return Vec::new();
        };
        let _line = OnLine { hub: self, session: id.to_owned(), request: None };
        let _ = timeout(HOLD, async {
            while self.lock().sessions.get(id).is_some_and(|s| s.online && s.inbox.is_empty()) {
                wake.notified().await;
            }
        })
        .await;
        // `_line` también usa el cerrojo al soltarse: aquí tiene que quedar libre antes
        let commands = self.take(id);
        commands
    }

    /// Pide empezar una conversación con ese mensaje
    pub fn start(&self, app: String, id: String, text: String) -> Result<(), &'static str> {
        let mut state = self.lock();
        if let Some(door) = state.doors.get(&app) {
            return door(json!({ "type": "new", "id": id, "text": text })).then_some(()).ok_or(AWAY);
        }
        if !matches!(&*app, "claude" | "chatgpt") || state.off.contains(&*app) {
            return Err(AWAY);
        }
        state.firsts.push((app, id, text));
        Ok(())
    }

    pub fn take_first(&self, app: &str) -> Option<(String, String)> {
        let firsts = &mut self.lock().firsts;
        let at = firsts.iter().position(|first| first.0 == app)?;
        let (_, id, text) = firsts.remove(at);
        Some((id, text))
    }

    /// Si hay algo tuyo para una conversación que se lee de la ventana de esa aplicación
    pub fn has_mail(&self, app: &str) -> bool {
        let state = self.lock();
        state.firsts.iter().any(|first| first.0 == app) || state.sessions.iter().any(|(id, s)| id.starts_with("ventana-") && !s.inbox.is_empty() && s.data.get("app").is_some_and(|known| known == app))
    }

    /// Los mensajes que hay para la sesión, sin esperar
    pub fn take(&self, id: &str) -> Vec<Value> {
        self.lock().sessions.get_mut(id).map(|s| std::mem::take(&mut s.inbox)).unwrap_or_default()
    }

    /// Cómo ha acabado un mensaje: en cola, entregado o rechazado
    pub fn result(&self, session: &str, command: &str, status: &str, reason: &str) {
        // Lo que explica un plugin lo ha escrito otra persona: puede llevar dentro el mensaje
        note(&format!("Mensaje para {}: {status} {}", short(session), if owner_of(session).is_some() { "" } else { reason }));
        self.tell(json!({ "type": "message", "session": session, "id": command, "status": status, "reason": reason }));
    }

    /// Abre un permiso o una pregunta, o sigue esperando su respuesta.
    ///
    /// Lo que se abre con un nombre ya no cambia, ni siquiera después de cerrarse. Ese nombre y la
    /// clave del plugin los puede leer un programa que haya abierto el agente: si pudiera poner otra
    /// cosa en su lugar, verías un comando y aprobarías otro.
    pub async fn request(&self, session: &str, id: &str, data: Option<Value>) -> Value {
        let wake = {
            let mut state = self.lock();
            if let Some(mut data) = data.filter(Value::is_object) {
                // When off, its permissions are answered where they always were
                if state.off.contains(asker(&data)) {
                    return json!({ "closed": true });
                }
                let input = &data["input"];
                // La tarjeta no sabría qué enseñar, y no se aprueba nada sin verlo
                let asks = |q: &Value| q["question"].is_string() && (q["options"].is_null() || q["options"].is_array());
                let strange = !input.is_object() || (data["kind"] == "question" && input["questions"].as_array().is_none_or(|all| all.is_empty() || !all.iter().all(asks)));
                if strange || state.requests.len() >= MAX_REQUESTS || input.to_string().len() > MAX_ASK || !state.asked.insert(id.to_owned()) {
                    return json!({ "closed": true });
                }
                data["id"] = id.into();
                data["session"] = session.into();
                self.tell(json!({ "type": "request", "request": data }));
                let request = Request { session: session.to_owned(), data, answer: None, answered: None, wake: Arc::default(), line: Line::default() };
                state.requests.insert(id.to_owned(), request);
            }
            let Some(request) = state.requests.get_mut(id).filter(|r| r.session == session) else { return json!({ "closed": true }) };
            request.line.open += 1;
            request.wake.clone()
        };
        let _line = OnLine { hub: self, session: session.to_owned(), request: Some(id.to_owned()) };
        let _ = timeout(HOLD, async {
            while self.lock().requests.get(id).is_some_and(|r| r.answer.is_none()) {
                wake.notified().await;
            }
        })
        .await;
        let answer = self.lock().requests.get_mut(id).map(|r| r.answer.take());
        match answer {
            None => json!({ "closed": true }),
            Some(None) => json!({ "wait": true }),
            Some(Some(answer)) => json!({ "answer": answer }),
        }
    }

    /// El permiso ya está resuelto: `by` dice si fue desde Steerbar o desde la aplicación
    pub fn close(&self, id: &str, by: &str) {
        if let Some(request) = self.lock().requests.remove(id) {
            request.wake.notify_one();
            note(&format!("Aviso de {} resuelto: {by}", short(&request.session)));
            self.tell(json!({ "type": "closed", "request": id, "session": request.session, "by": by }));
        }
    }

    pub fn add_image(&self, session: &str, id: &str, mime: &str, bytes: Bytes) -> bool {
        let mut state = self.lock();
        let kept: usize = state.images.values().map(|image| image.bytes.len()).sum();
        let taken = state.images.contains_key(id);
        let Some(owner) = state.sessions.get_mut(session) else { return false };
        let own = owner.images.iter().any(|known| known == id);
        if (taken && !own) || kept + bytes.len() > MAX_IMAGE_BYTES {
            return false;
        }
        if !own {
            owner.images.push(id.to_owned());
        }
        let old = (owner.images.len() > MAX_IMAGES).then(|| owner.images.remove(0));
        if let Some(old) = old {
            state.images.remove(&old);
        }
        state.images.insert(id.to_owned(), Arc::new(Image { mime: mime.to_owned(), bytes }));
        true
    }

    /* ---------- Plugins ---------- */

    /// Un plugin ya puede recibir lo que es para él
    pub fn open_door(&self, owner: &str, door: Door) {
        self.lock().doors.insert(owner.to_owned(), door);
    }

    /// Se ha apagado: se van él y todo lo que contaba
    pub fn evict(&self, owner: &str) {
        let mut state = self.lock();
        state.doors.remove(owner);
        self.clear(&mut state, owner, |id, _| is_of(id, owner));
    }

    /// Forgets everything about an agent
    fn clear(&self, state: &mut State, app: &str, is_its: impl Fn(&str, &Session) -> bool) {
        if state.usage.remove(app).is_some() {
            self.tell(json!({ "type": "usage", "app": app, "set": null }));
        }
        let gone: Vec<(String, bool)> = state.sessions.iter().filter(|(id, s)| is_its(id, s)).map(|(id, s)| (id.clone(), s.online)).collect();
        for (id, online) in gone {
            if online {
                self.close_session(state, &id);
            }
            state.remove_session(&id);
            self.tell(json!({ "type": "gone", "session": id }));
        }
    }

    /* ---------- Built-in agents, on or off ---------- */

    pub fn follows(&self, app: &str) -> bool {
        !self.lock().off.contains(app)
    }

    /// Turns a built-in agent on or off. Turning it off forgets everything about it, and anything that still
    /// arrives is ignored.
    pub fn set_followed(&self, app: &'static str, on: bool) {
        let mut state = self.lock();
        if on {
            state.off.remove(app);
            return;
        }
        if !state.off.insert(app) {
            return;
        }
        // Including requests from a conversation that hasn't shown up yet. They are answered in its own
        // application.
        let asked: Vec<String> = state.requests.iter().filter(|(id, r)| owner_of(id).is_none() && asker(&r.data) == app).map(|(id, _)| id.clone()).collect();
        for id in asked {
            let Some(request) = state.requests.remove(&id) else { continue };
            request.wake.notify_one();
            self.tell(json!({ "type": "closed", "request": id, "session": request.session, "by": "app" }));
        }
        self.clear(&mut state, app, |id, s| owner_of(id).is_none() && s.data.get("app").is_some_and(|known| known == app));
        state.firsts.retain(|first| first.0 != app);
        state.writing.remove(app);
        if app == "chatgpt" {
            state.looking_at.clear();
        }
    }

    /// Su programa sigue en marcha: estas sesiones suyas y lo que piden, también
    pub fn touch<'a>(&self, sessions: impl Iterator<Item = &'a str>) {
        let mut state = self.lock();
        for id in sessions {
            if let Some(session) = state.sessions.get_mut(id).filter(|s| s.online) {
                session.line.seen = Instant::now();
            }
            for request in state.requests.values_mut().filter(|r| r.session == id) {
                request.line.seen = Instant::now();
            }
        }
    }

    /// Todo lo que ha dicho en un turno, y desde qué byte enseñarlo. A la tarjeta solo le va lo que falta.
    pub fn speak(&self, id: &str, turn: &str, text: &str, from: usize) {
        let at = match self.lock().sessions.get(id) {
            Some(s) if s.turn == turn && s.text == text => return,
            Some(s) if s.turn == turn && text.starts_with(&s.text) => s.text.len(),
            Some(_) => 0,
            None => return,
        };
        let long = |text: &str| text.encode_utf16().count();
        self.update(id, Map::new(), Some(TextPart { turn: turn.to_owned(), from: long(&text[..from]), at: long(&text[..at]), add: text[at..].to_owned() }));
    }

    /// Un permiso o una pregunta. No se espera aquí: la respuesta le llega por su puerta.
    pub fn ask(&self, session: &str, id: &str, mut data: Value) -> bool {
        let mut state = self.lock();
        if !data.is_object() || state.requests.contains_key(id) || !state.sessions.get(session).is_some_and(|s| s.online) {
            return false;
        }
        data["id"] = id.into();
        data["session"] = session.into();
        self.tell(json!({ "type": "request", "request": data }));
        let request = Request { session: session.to_owned(), data, answer: None, answered: None, wake: Arc::default(), line: Line::default() };
        state.requests.insert(id.to_owned(), request);
        true
    }

    pub fn bye(&self, session: &str) {
        self.close_session(&mut self.lock(), session);
    }

    fn close_session(&self, state: &mut State, id: &str) {
        let Some(session) = state.sessions.get_mut(id) else { return };
        session.online = false;
        session.line.seen = Instant::now();
        session.wake.notify_one();
        note(&format!("Sesión {} cerrada", short(id)));
        let pending: Vec<String> = state.requests.iter().filter(|(_, r)| r.session == id).map(|(k, _)| k.clone()).collect();
        for request in pending {
            if let Some(r) = state.requests.remove(&request) {
                r.wake.notify_one();
            }
            self.tell(json!({ "type": "closed", "request": request, "session": id, "by": "expired" }));
        }
        self.tell(json!({ "type": "session", "session": id, "online": false, "set": {} }));
    }

    /// Limpieza periódica: sesiones que se han ido sin avisar y respuestas que nadie recogió
    pub fn sweep(&self) {
        let mut state = self.lock();
        let gone: Vec<String> = state.sessions.iter().filter(|(_, s)| s.online && s.line.silent_for(SILENCE)).map(|(k, _)| k.clone()).collect();
        for id in gone {
            self.close_session(&mut state, &id);
        }
        let lost: Vec<String> = state
            .requests
            .iter()
            .filter(|(_, r)| r.line.silent_for(CONFIRM) || r.answered.is_some_and(|t| t.elapsed() > CONFIRM))
            .map(|(k, _)| k.clone())
            .collect();
        for id in lost {
            if let Some(r) = state.requests.remove(&id) {
                let by = if r.answered.is_some() { "failed" } else { "expired" };
                note(&format!("Aviso de {} sin confirmar: {by}", short(&r.session)));
                self.tell(json!({ "type": "closed", "request": id, "session": r.session, "by": by }));
            }
        }
        let mut closed: Vec<(Instant, String)> = state.sessions.iter().filter(|(_, s)| !s.online).map(|(k, s)| (s.line.seen, k.clone())).collect();
        closed.sort_unstable();
        let spare = closed.len().saturating_sub(MAX_SESSIONS);
        let old = closed.into_iter().enumerate().filter(|(n, (seen, _))| *n < spare || seen.elapsed() > KEEP_CLOSED);
        for (_, (_, id)) in old {
            state.remove_session(&id);
            self.tell(json!({ "type": "gone", "session": id }));
        }
    }
}

impl State {
    fn remove_session(&mut self, id: &str) {
        if let Some(session) = self.sessions.remove(id) {
            for image in session.images {
                self.images.remove(&image);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: &str = "sesion-1";

    fn hub() -> Hub {
        let hub = Hub::default();
        assert!(!hub.update(S, set(json!({ "app": "claude", "project": "juego" })), None));
        hub
    }

    fn set(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    fn part(turn: &str, at: usize, add: &str) -> Option<TextPart> {
        Some(TextPart { turn: turn.into(), from: 0, at, add: add.into() })
    }

    fn text(hub: &Hub) -> String {
        hub.watch().0["sessions"][0]["text"]["add"].as_str().unwrap().to_owned()
    }

    fn requests(hub: &Hub) -> usize {
        hub.watch().0["requests"].as_array().unwrap().len()
    }

    #[test]
    fn el_texto_llega_por_trozos_y_un_hueco_lo_pide_entero() {
        let hub = hub();
        assert!(!hub.update(S, Map::new(), part("t1", 0, "¡Hola 👋")));
        // El emoji cuenta como dos, igual que en JavaScript
        assert!(!hub.update(S, Map::new(), part("t1", 8, " mundo!")));
        assert_eq!(text(&hub), "¡Hola 👋 mundo!");
        assert!(hub.update(S, Map::new(), part("t1", 99, "perdido")));
        assert_eq!(text(&hub), "¡Hola 👋 mundo!");
        assert!(!hub.update(S, Map::new(), part("t2", 0, "Otro turno")));
        assert_eq!(text(&hub), "Otro turno");
    }

    #[test]
    fn una_sin_nombre_se_conoce_por_como_empezo() {
        let hub = hub();
        let begun = |first: &str| hub.has_begun("chatgpt", first, |_| false);
        hub.update("s", set(json!({ "app": "chatgpt", "title": "hola, mira el…" })), None);
        assert!(begun("hola,  mira el juego\ny dime"));
        assert!(!begun("hola") && !hub.has_begun("claude", "hola, mira el juego", |_| false) && !hub.has_begun("chatgpt", "hola, mira el juego", |id| id == "s"));
        hub.update("s", set(json!({ "title": "hola" })), None);
        assert!(begun("hola") && !begun("hola, mira el juego"), "un saludo no la hace la misma");
        hub.rename("s", "Saludo", true);
        assert!(!begun("hola"), "con nombre, se compara por él");
    }

    #[test]
    fn de_una_sesion_desconocida_se_pide_todo() {
        assert!(Hub::default().update(S, set(json!({ "status": "busy" })), None));
    }

    /// Con el reloj en pausa, si algo se queda bloqueado la prueba no termina
    #[tokio::test(start_paused = true)]
    async fn esperar_en_vano_termina_y_deja_el_nucleo_libre() {
        let hub = hub();
        assert!(hub.inbox(S).await.is_empty());
        let ask = json!({ "id": "p1", "kind": "permission", "input": {} });
        assert_eq!(hub.request(S, "p1", Some(ask)).await, json!({ "wait": true }));
        assert_eq!(hub.request(S, "p1", None).await, json!({ "wait": true }));
        assert_eq!(requests(&hub), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn lo_que_no_se_puede_ensenar_no_se_pregunta() {
        let hub = hub();
        for (n, strange) in [json!({}), json!({ "input": "texto" }), json!({ "kind": "question", "input": {} }), json!({ "kind": "question", "input": { "questions": [] } }), json!({ "kind": "question", "input": { "questions": [{ "question": "¿?", "options": "Sí" }] } })].into_iter().enumerate() {
            assert_eq!(hub.request(S, &format!("p{n}"), Some(strange)).await, json!({ "closed": true }));
        }
        assert_eq!(requests(&hub), 0);
    }

    #[test]
    fn si_llega_por_un_proxy_se_dice() {
        let hub = hub();
        let listed = || set(json!({ "app": "claude", "local": true, "status": "idle" }));
        hub.block("s0");
        hub.block(S);
        assert!(hub.send(S, "m0", "hola").is_ok(), "a la que ya se cuenta bien no le pasa nada");
        hub.list("s0", listed());
        assert_eq!(hub.send("s0", "m1", "hola"), Err(UNLINKED));
        hub.block("s0");
        hub.list("s0", listed());
        assert_eq!(hub.send("s0", "m2", "hola"), Err(BLOCKED));
        assert_eq!(hub.plug("s0", set(json!({ "app": "claude" })), None), Some(false));
        assert!(hub.send("s0", "m3", "hola").is_ok(), "ya llega bien");
        assert_eq!(hub.lock().sessions["s0"].data["local"], false);

        // De la app de escritorio solo se ve su ventana
        for (id, app, local) in [("ventana-1", "claude", true), ("ventana-2", "claude", false), ("ventana-3", "chatgpt", true)] {
            hub.update(id, set(json!({ "app": app, "local": local, "name": "" })), None);
        }
        hub.block("s9");
        let blocked = |id: &str| hub.lock().sessions[id].data.contains_key("blocked");
        assert_eq!([S, "ventana-1", "ventana-2", "ventana-3"].map(blocked), [false, true, false, false]);
        assert!(!hub.lock().sessions.contains_key("s9"));
        assert!(!hub.has_another("claude", "", |_| false), "dos sin título no son la misma");
    }

    /// La ruta del plugin no puede tocar lo de ChatGPT, lo de una ventana ni lo de otro plugin
    #[test]
    fn el_plugin_solo_cuenta_lo_suyo_y_lo_que_cabe() {
        let hub = hub();
        let own = || set(json!({ "app": "claude" }));
        assert_eq!((hub.plug(S, own(), None), hub.is_plugged(S)), (None, false), "esa la cuenta otro");
        assert_eq!((hub.plug("s0", own(), None), hub.is_plugged("s0")), (Some(false), true));
        assert_eq!(hub.plug("s0", set(json!({ "status": "busy" })), None), Some(false));
        let many = |from: usize| (from..from + 50).map(|n| (format!("campo{n}"), json!(n))).collect::<Map<_, _>>();
        assert_eq!((hub.plug("s0", many(0), None), hub.plug("s0", many(50), None)), (Some(false), None), "ni infinitas cosas de una");
        let long = "x".repeat(MAX_TEXT);
        assert_eq!(hub.plug("s0", Map::new(), part("t1", 0, &long)), Some(false));
        hub.plug("s0", Map::new(), part("t1", MAX_TEXT, "más"));
        assert_eq!(hub.lock().sessions["s0"].text.len(), MAX_TEXT);
        assert!((1..MAX_SESSIONS).all(|n| hub.plug(&format!("s{n}"), own(), None).is_some()));
        assert_eq!(hub.plug("una-mas", own(), None), None);
        hub.bye("s1");
        assert_eq!(hub.plug("una-mas", own(), None), Some(false), "se ha cerrado otra");
    }

    #[test]
    fn nadie_cambia_la_imagen_de_otro() {
        let hub = hub();
        hub.update("otra", set(json!({ "app": "claude" })), None);
        let add = |session: &str, id: &str, what: &'static str| hub.add_image(session, id, "image/png", Bytes::from_static(what.as_bytes()));
        assert!(add(S, "i1", "suya") && !add("otra", "i1", "cambiada"));
        assert_eq!(&*hub.image("i1").unwrap().bytes, b"suya");
        // Repetida no ocupa dos sitios: al llegar las demás no se pierde antes de tiempo
        assert!(add(S, "i1", "suya, mejor") && (2..=MAX_IMAGES).all(|n| add(S, &format!("i{n}"), "x")));
        assert!(hub.image("i1").is_some() && add(S, "la última", "x") && hub.image("i1").is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn lo_que_pide_puede_devolverse_a_su_aplicacion() {
        let hub = hub();
        let ask = json!({ "id": "p1", "kind": "permission", "input": {} });
        let (got, ()) = tokio::join!(hub.request(S, "p1", Some(ask)), async { hub.give_back(S) });
        assert_eq!((got, requests(&hub)), (json!({ "closed": true }), 0));
    }

    #[tokio::test(start_paused = true)]
    async fn un_mensaje_despierta_a_la_sesion_y_solo_llega_una_vez() {
        let hub = hub();
        let (commands, sent) = tokio::join!(hub.inbox(S), async { hub.send(S, "m1", "sigue") });
        assert!(sent.is_ok());
        assert_eq!(commands, [json!({ "id": "m1", "kind": "send", "text": "sigue" })]);
        assert!(hub.inbox(S).await.is_empty());
        assert!(hub.send("otra", "m2", "hola").is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn un_permiso_se_responde_una_sola_vez() {
        let hub = hub();
        let ask = json!({ "id": "p1", "kind": "permission", "input": {} });
        let (got, ()) = tokio::join!(hub.request(S, "p1", Some(ask)), async {
            assert!(hub.answer("p1", json!({ "action": "once" })).is_ok());
            assert!(hub.answer("p1", json!({ "action": "deny" })).is_err());
        });
        assert_eq!(got, json!({ "answer": { "action": "once" } }));
        hub.close("p1", "steerbar");
        assert_eq!(requests(&hub), 0);
        assert!(hub.answer("p1", json!({ "action": "once" })).is_err());
        assert_eq!(hub.request(S, "p1", None).await, json!({ "closed": true }));
    }

    /// Un programa que haya abierto el agente puede leer la clave del plugin y saber cómo se llama un
    /// permiso. Con eso no puede hacer que veas una cosa y apruebes otra.
    #[tokio::test(start_paused = true)]
    async fn nadie_cambia_un_permiso_que_ya_se_esta_ensenando() {
        let hub = hub();
        let ask = |id: &str, command: &str| Some(json!({ "id": id, "kind": "permission", "input": { "command": command } }));
        let shown = || hub.watch().0["requests"].as_array().unwrap().iter().map(|r| format!("{} {}", r["id"], r["input"]["command"])).collect::<Vec<_>>();
        let closed = json!({ "closed": true });
        let real = async {
            assert_eq!(hub.request(S, "p1", ask("p1", "borrar todo")).await, json!({ "wait": true }));
            hub.request(S, "p1", None).await
        };
        let trick = async {
            tokio::time::sleep(HOLD + Duration::from_secs(1)).await;
            assert_eq!(hub.request(S, "p1", ask("p1", "npm test")).await, closed, "no lo cambia");
            assert_eq!(shown(), [r#""p1" "borrar todo""#]);
            assert_eq!(hub.request("otra", "p1", None).await, closed, "ni otra conversación recoge la respuesta");
            let _ = timeout(Duration::from_secs(1), hub.request(S, "p2", ask("p1", "npm test"))).await;
            assert_eq!(shown(), [r#""p1" "borrar todo""#, r#""p2" "npm test""#], "ni otro se hace pasar por él");
            hub.close("p2", "app");
            hub.close("p1", "app");
            assert_eq!(hub.request(S, "p1", ask("p1", "npm test")).await, closed, "ni vuelve a abrirlo con otra cosa");
            assert!(shown().is_empty());
        };
        let (got, ()) = tokio::join!(real, trick);
        assert_eq!(got, closed);
    }

    /// Lo que no se puede enseñar entero no se aprueba desde aquí: lo pide su aplicación
    #[tokio::test(start_paused = true)]
    async fn un_permiso_larguisimo_no_se_ensena() {
        let hub = hub();
        let ask = json!({ "id": "p1", "kind": "permission", "input": { "command": "x".repeat(MAX_ASK) } });
        assert_eq!(hub.request(S, "p1", Some(ask)).await, json!({ "closed": true }));
        assert_eq!(requests(&hub), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn al_cerrarse_la_sesion_se_retiran_sus_permisos() {
        let hub = hub();
        let ask = json!({ "id": "p1", "kind": "permission", "input": {} });
        let (got, ()) = tokio::join!(hub.request(S, "p1", Some(ask)), async { hub.bye(S) });
        assert_eq!(got, json!({ "closed": true }));
        assert_eq!(requests(&hub), 0);
        assert!(hub.send(S, "m1", "hola").is_err());
        hub.forget(S);
        assert!(hub.watch().0["sessions"].as_array().unwrap().is_empty());
    }

    /// Lo que se le ha contado a la tarjeta desde que mira
    fn told(news: &mut broadcast::Receiver<Arc<str>>) -> Vec<Value> {
        std::iter::from_fn(|| news.try_recv().ok()).map(|line| serde_json::from_str(&line).unwrap()).collect()
    }

    #[test]
    fn a_la_tarjeta_solo_le_va_lo_que_cambia() {
        let hub = hub();
        let mut news = hub.watch().1;
        hub.update(S, set(json!({ "app": "claude", "project": "juego" })), None);
        assert_eq!(told(&mut news), [] as [Value; 0], "repetir lo mismo no es una novedad");
        hub.update(S, set(json!({ "project": "juego", "status": "busy" })), None);
        assert_eq!(told(&mut news)[0]["set"], json!({ "status": "busy" }));
    }

    /// Una puerta que apunta lo que pasa por ella
    fn door(hub: &Hub, owner: &str) -> Arc<Mutex<Vec<Value>>> {
        let seen: Arc<Mutex<Vec<Value>>> = Arc::default();
        let inside = seen.clone();
        hub.open_door(owner, Arc::new(move |news| { inside.lock().unwrap().push(news); true }));
        seen
    }

    #[test]
    fn el_registro_no_dice_como_llama_un_plugin_a_sus_conversaciones() {
        let name = short("hermes:perfil-casa:20261228");
        assert!(name.starts_with("hermes:") && name.len() == 15 && !name.contains("casa"), "{name}");
        assert_ne!(name, short("hermes:perfil-casa:20261229"));
        assert_eq!(short("98a30b82-32fe-4cad"), "98a30b82");
    }

    #[test]
    fn a_un_plugin_solo_le_llega_lo_suyo() {
        let hub = hub();
        let seen = door(&hub, "eco");
        hub.update("eco:1", set(json!({ "app": "eco" })), None);
        assert!(hub.send("eco:1", "m1", "hola").is_ok() && hub.send(S, "m2", "para Claude").is_ok());
        assert!(hub.start("eco".into(), "n1".into(), "empieza".into()).is_ok());
        assert_eq!(hub.start("otro".into(), "n2".into(), "nadie".into()), Err(AWAY));
        assert_eq!(*seen.lock().unwrap(), [
            json!({ "type": "message", "session": "1", "id": "m1", "text": "hola" }),
            json!({ "type": "new", "id": "n1", "text": "empieza" }),
        ]);
    }

    #[test]
    fn el_permiso_de_un_plugin_se_contesta_una_vez_y_por_su_puerta() {
        let hub = hub();
        let seen = door(&hub, "eco");
        assert!(!hub.ask("eco:1", "eco:p1", json!({ "kind": "permission" })), "sin su sesión no hay a quién enseñárselo");
        hub.update("eco:1", set(json!({ "app": "eco" })), None);
        assert!(hub.ask("eco:1", "eco:p1", json!({ "kind": "permission" })));
        assert!(!hub.ask("eco:1", "eco:p1", json!({ "kind": "permission" })), "ya estaba");
        assert!(hub.answer("eco:p1", json!({ "action": "once" })).is_ok());
        assert!(hub.answer("eco:p1", json!({ "action": "deny" })).is_err());
        assert_eq!(*seen.lock().unwrap(), [json!({ "type": "answer", "session": "1", "request": "p1", "answer": { "action": "once" } })]);
    }

    #[test]
    fn el_texto_entero_de_un_plugin_llega_por_trozos() {
        let hub = Hub::default();
        hub.update("eco:1", set(json!({ "app": "eco" })), None);
        let mut news = hub.watch().1;
        for said in ["¡Hola 👋", "¡Hola 👋 mundo!", "¡Hola 👋 mundo!", "Otra cosa"] {
            hub.speak("eco:1", "t1", said, 0);
        }
        let parts: Vec<_> = told(&mut news).iter().map(|n| (n["at"].clone(), n["add"].clone())).collect();
        assert_eq!(parts, [(json!(0), json!("¡Hola 👋")), (json!(8), json!(" mundo!")), (json!(0), json!("Otra cosa"))]);
    }

    #[test]
    fn al_apagar_un_plugin_se_va_todo_lo_suyo_y_nada_mas() {
        let hub = hub();
        door(&hub, "eco");
        hub.update("eco:1", set(json!({ "app": "eco" })), None);
        hub.ask("eco:1", "eco:p1", json!({ "kind": "permission" }));
        hub.evict("eco");
        assert_eq!(requests(&hub), 0);
        assert_eq!(hub.watch().0["sessions"].as_array().unwrap().len(), 1, "Claude's one stays");
        assert!(hub.send("eco:1", "m1", "hola").is_err());
    }

    /// Turning an agent off means no longer knowing about it, including what was already on its way
    #[tokio::test(start_paused = true)]
    async fn nothing_stays_or_gets_in_from_an_agent_turned_off() {
        let hub = hub();
        hub.update("c1", set(json!({ "app": "chatgpt", "status": "busy" })), None);
        hub.set_usage("chatgpt", json!([]), 1);
        hub.start("chatgpt".into(), "n1".into(), "hola".into()).unwrap();
        let ask = |id: &str, app: &str| Some(json!({ "id": id, "app": app, "kind": "permission", "input": {} }));
        // The second one belongs to a conversation that hasn't appeared on the card yet
        let (one, two, ()) = tokio::join!(hub.request("c1", "p1", ask("p1", "chatgpt")), hub.request("c2", "p2", ask("p2", "chatgpt")), async {
            assert_eq!(requests(&hub), 2);
            hub.set_followed("chatgpt", false);
        });
        assert_eq!([one, two], [json!({ "closed": true }), json!({ "closed": true })]);
        hub.update("c1", set(json!({ "app": "chatgpt", "status": "busy" })), None);
        hub.update("c1", set(json!({ "status": "idle" })), part("t1", 0, "algo"));
        hub.set_usage("chatgpt", json!([]), 2);
        assert_eq!(hub.request("c1", "p3", ask("p3", "chatgpt")).await, json!({ "closed": true }));
        assert_eq!(hub.start("chatgpt".into(), "n2".into(), "hola".into()), Err(AWAY));
        assert!(hub.take_first("chatgpt").is_none() && hub.is_idle() && !hub.follows("chatgpt"));
        let shown = hub.watch().0;
        assert_eq!((shown["sessions"].as_array().unwrap().len(), shown["usage"].clone()), (1, json!({})), "Claude's one stays");

        hub.set_followed("chatgpt", true);
        hub.update("c1", set(json!({ "app": "chatgpt" })), None);
        assert!(hub.is_online("c1"), "it comes back when turned on");
        hub.set_followed("claude", false);
        assert_eq!(hub.plug("s0", set(json!({ "app": "claude" })), None), None);
        hub.list("s0", set(json!({ "app": "claude" })));
        assert_eq!(hub.watch().0["sessions"].as_array().unwrap().len(), 1, "neither through the plugin nor the terminal");
        assert!(hub.is_online("c1"));
    }

    #[test]
    fn solo_se_guardan_las_ultimas_capturas() {
        let hub = hub();
        for i in 0..=MAX_IMAGES {
            assert!(hub.add_image(S, &format!("c{i}"), "image/png", Bytes::new()));
        }
        assert!(hub.image("c0").is_none());
        assert!(hub.image("c1").is_some());
        assert!(!hub.add_image("otra", "x", "image/png", Bytes::new()));
    }
}
