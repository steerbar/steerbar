//! Las conversaciones de ChatGPT, contadas a la tarjeta como las de Claude. La aplicación apunta
//! cada paso en un archivo de `.codex/sessions`, y aquí se va leyendo lo que añade. No se toca
//! nada suyo.

mod code;
pub mod hook;
pub mod plan;
mod queue;
pub mod story;

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Map, Value, json};
use time::OffsetDateTime;

use crate::hub::{Hub, TextPart};
use crate::note;
use queue::Queue;
use story::{Picture, Story};

/// Una conversación abierta en la que no pasa nada durante este tiempo deja de enseñarse
const FORGOTTEN: i64 = 12 * 3600 * 1000;
/// De un archivo muy largo basta con el final
const LONG: u64 = 64 << 20;
/// Cada cuánto se vuelve a buscar el archivo de una conversación que aún no lo tiene
const RETRY: Duration = Duration::from_secs(2);
/// ChatGPT mira su cola cada diez segundos. Si en este tiempo libre no ha cogido un mensaje, no va a hacerlo.
const LATE: Duration = Duration::from_secs(25);

/// Los ajustes de ChatGPT que Steerbar puede cambiar, como los espera la tarjeta
pub fn settings() -> Value {
    json!({ "hooks": hook::state(), "plan": plan::is_on() })
}

/// Sigue las conversaciones que ChatGPT tiene abiertas. Con `aside` dice cuáles están usando el ordenador.
pub fn follow(hub: &Hub, aside: impl Fn(&str, bool)) {
    let Some(home) = home() else { return };
    let tell = hub.teller();
    let mut known = settings();
    note(&format!("ChatGPT: {}", if home.join("sessions").is_dir() { "sus conversaciones están en este ordenador" } else { "no está instalado o no se ha usado" }));
    let mut following: Option<Chats> = None;
    let mut count = [0; 3];
    let mut checked = Instant::now();
    loop {
        if !hub.follows("chatgpt") {
            if let Some(mut chats) = following.take() {
                chats.leave(hub, &aside);
            }
            thread::sleep(Duration::from_secs(1));
            continue;
        }
        let chats = following.get_or_insert_with(|| Chats::new(home.clone()));
        let busy = chats.look(hub, &aside);
        if count != chats.count() {
            count = chats.count();
            note(&format!("ChatGPT: {} conversaciones abiertas en este ordenador, {} en la tarjeta y {} sin encontrar su archivo", count[0], count[1], count[2]));
        }
        // Cambian también desde ChatGPT, por ejemplo al darles el visto bueno. Son dos archivos que
        // leer: no hace falta en cada vuelta.
        if checked.elapsed() > Duration::from_secs(2) {
            checked = Instant::now();
            let mut now = settings();
            if now != known {
                known = now.clone();
                now["type"] = "chatgpt".into();
                tell(now);
            }
        }
        thread::sleep(Duration::from_millis(if busy { 250 } else { 1000 }));
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME").filter(|p| !p.is_empty()).map(PathBuf::from).or_else(|| Some(std::env::home_dir()?.join(".codex")))
}

fn now() -> i64 {
    i64::try_from(OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000).unwrap_or_default()
}

struct Chats {
    home: PathBuf,
    queue: Queue,
    /// Las que ChatGPT tiene cargadas, y también las de sus subagentes
    open: HashMap<String, Chat>,
    missing: HashMap<String, Instant>,
    /// Los títulos que les pone, y cómo estaba su archivo la última vez que se leyó
    names: HashMap<String, String>,
    names_at: Option<(u64, SystemTime)>,
}

impl Chats {
    fn new(home: PathBuf) -> Self {
        Self { queue: Queue::new(&home), home, open: HashMap::new(), missing: HashMap::new(), names: HashMap::new(), names_at: None }
    }

    /// Lee lo nuevo de todas y se lo cuenta a la tarjeta. Dice si alguna está trabajando.
    fn look(&mut self, hub: &Hub, aside: &impl Fn(&str, bool)) -> bool {
        self.read_names();
        let loaded = self.loaded();
        self.missing.retain(|id, since| loaded.contains(id) && since.elapsed() < RETRY);
        for id in &loaded {
            if self.open.contains_key(id) || self.missing.contains_key(id) {
                continue;
            }
            match find(&self.home.join("sessions"), id).and_then(|path| Chat::open(&path).ok()) {
                Some(chat) => _ = self.open.insert(id.clone(), chat),
                None => _ = self.missing.insert(id.clone(), Instant::now()),
            }
        }
        for (id, chat) in &mut self.open {
            chat.loaded = loaded.contains(id);
            chat.read();
        }

        // Una revisión sin padre conocido tampoco debe aparecer como chat.
        let main: Vec<String> = self.open.iter().filter(|(_, c)| !c.story.is_helper()).map(|(id, _)| id.clone()).collect();
        let mut busy = false;
        for id in &main {
            busy |= self.show(hub, id);
            let mut family = self.family(id);
            family.push(id.clone());
            // Con la mano en el ratón podría pulsar él mismo tu respuesta: mientras tanto, contesta en ChatGPT
            let clicking = family.iter().any(|id| self.open[id].story.is_clicking());
            if clicking {
                family.iter().for_each(|id| hub.give_back(id));
            }
            // Entre un clic y otro, si te está pidiendo algo, primero tienes que poder contestar
            let driving = clicking || !family.iter().any(|id| hub.is_asking(id)) && family.iter().any(|id| self.open[id].story.is_driving(now()));
            let chat = self.open.get_mut(id).expect("está en la lista");
            if chat.driving != driving {
                chat.driving = driving;
                aside(id, driving);
            }
        }
        // Un subagente ya cerrado se sigue enseñando mientras dure el turno que lo lanzó
        let done: Vec<String> = self.open.iter().filter(|(_, c)| !c.loaded).map(|(id, _)| id.clone()).filter(|id| !self.is_needed(id)).collect();
        for id in done {
            self.open.remove(&id);
        }
        busy
    }

    /// It has been turned off: whatever is still in ChatGPT's queue is withdrawn, so it isn't sent later
    fn leave(&mut self, hub: &Hub, aside: &impl Fn(&str, bool)) {
        for (id, chat) in &mut self.open {
            chat.withdraw(hub, &self.queue, id, |_| true, "has apagado ChatGPT en Steerbar");
            if std::mem::take(&mut chat.driving) {
                aside(id, false);
            }
        }
    }

    /// Las que ChatGPT tiene cargadas, las que se enseñan y las que no se encuentran
    fn count(&self) -> [usize; 3] {
        [self.open.values().filter(|c| c.loaded).count() + self.missing.len(), self.open.values().filter(|c| c.online).count(), self.missing.len()]
    }

    fn show(&mut self, hub: &Hub, id: &str) -> bool {
        let family = self.family(id);
        let story = &self.open[id].story;
        let busy = story.busy() || family.iter().any(|id| !self.open[id].story.is_review() && self.open[id].story.busy());
        let recent = busy || story.last > now() - FORGOTTEN || self.names.get(id).is_some_and(|name| hub.is_looking_at(name));
        let shown = self.open[id].loaded && story.started() && recent;
        if !shown {
            let chat = self.open.get_mut(id).expect("está en la lista");
            if std::mem::take(&mut chat.online) {
                chat.withdraw(hub, &self.queue, id, |_| true, "has cerrado la conversación en ChatGPT");
                hub.bye(id);
            }
            return false;
        }
        let state = story.state(&family.iter().map(|id| &self.open[id].story).collect::<Vec<_>>());
        let mut pictures: Vec<Picture> = std::iter::once(id).chain(family.iter().map(String::as_str)).flat_map(|id| self.open.get_mut(id).map(|c| std::mem::take(&mut c.story.pictures)).unwrap_or_default()).collect();
        // Only the ones that are shown, and in order: the core keeps a few and drops the oldest first
        let place = |p: &Picture| state["images"].as_array().and_then(|all| all.iter().position(|i| i["id"] == *p.id));
        pictures.retain(|p| place(p).is_some());
        pictures.sort_by_key(place);
        let chat = self.open.get_mut(id).expect("está en la lista");
        chat.tell(hub, id, state, pictures);
        chat.post(hub, &self.queue, id);
        if let Some(name) = self.names.get(id) {
            hub.rename(id, name, true);
        }
        busy
    }

    /// Los subagentes de una conversación, y los que lanzan ellos
    fn family(&self, id: &str) -> Vec<String> {
        let mut all = vec![id.to_owned()];
        let mut next = 0;
        while let Some(parent) = all.get(next).cloned() {
            let children = self.open.iter().filter(|(id, c)| c.story.parent() == Some(&parent) && !all.contains(id)).map(|(id, _)| id.clone()).collect::<Vec<_>>();
            all.extend(children);
            next += 1;
        }
        all.split_off(1)
    }

    fn is_needed(&self, id: &str) -> bool {
        let story = &self.open[id].story;
        story.parent().and_then(|parent| self.open.get(parent)).is_some_and(|parent| story.last >= parent.story.since())
    }

    /// Las que ChatGPT tiene cargadas ahora: mientras escribe en una, guarda aquí un archivo con su nombre
    fn loaded(&self) -> HashSet<String> {
        let files = fs::read_dir(self.home.join("thread-writer-locks")).into_iter().flatten().flatten();
        files.filter_map(|file| Some(file.file_name().to_str()?.strip_suffix(".lock")?.to_owned())).filter(|id| !id.starts_with('.')).collect()
    }

    /// Los títulos se añaden al final, y vale el último de cada conversación
    fn read_names(&mut self) {
        let path = self.home.join("session_index.jsonl");
        let at = fs::metadata(&path).and_then(|m| Ok((m.len(), m.modified()?))).ok();
        if at == self.names_at {
            return;
        }
        self.names_at = at;
        for line in fs::read(&path).unwrap_or_default().split(|b| *b == b'\n') {
            let Ok(row) = serde_json::from_slice::<Value>(line) else { continue };
            if let (Some(id), Some(name)) = (row["id"].as_str(), row["thread_name"].as_str()) {
                self.names.insert(id.to_owned(), name.to_owned());
            }
        }
    }
}

struct Chat {
    path: String,
    file: BufReader<File>,
    /// Una línea a medio escribir
    rest: Vec<u8>,
    story: Story,
    loaded: bool,
    online: bool,
    driving: bool,
    /// Lo que ya sabe la tarjeta
    told: Map<String, Value>,
    said: (String, usize),
    /// Mensajes tuyos que están en la cola de ChatGPT, y desde cuándo los podría haber leído
    sent: Vec<(String, Instant)>,
}

impl Chat {
    fn open(path: &Path) -> io::Result<Self> {
        let mut file = BufReader::new(File::open(path)?);
        let (mut story, mut first) = (Story::default(), Vec::new());
        file.read_until(b'\n', &mut first)?;
        story.take(&serde_json::from_slice(&first)?);
        let length = file.get_ref().metadata()?.len();
        if length > LONG {
            file.seek(SeekFrom::Start(length - LONG))?;
        }
        let path = path.to_string_lossy().into_owned();
        let mut chat = Self { path, file, rest: Vec::new(), story, loaded: true, online: false, driving: false, told: Map::new(), said: Default::default(), sent: Vec::new() };
        chat.read();
        chat.story.catch_up();
        if !chat.story.busy() {
            // Lo que dijo antes de abrir Steerbar no es una novedad
            let (turn, text, _) = chat.story.spoken();
            chat.said = (turn.to_owned(), text.len());
        }
        Ok(chat)
    }

    fn read(&mut self) {
        while self.file.read_until(b'\n', &mut self.rest).is_ok_and(|n| n > 0) && self.rest.ends_with(b"\n") {
            if let Ok(row) = serde_json::from_slice(&self.rest) {
                self.story.take(&row);
            }
            self.rest.clear();
        }
    }

    /// Le cuenta a la tarjeta lo que ha cambiado
    fn tell(&mut self, hub: &Hub, id: &str, mut state: Map<String, Value>, pictures: Vec<Picture>) {
        state.insert("transcript".into(), self.path.clone().into());
        if !pictures.is_empty() {
            // Antes que la lista que las nombra
            hub.update(id, Map::from_iter([("app".to_owned(), state["app"].clone())]), None);
            for picture in pictures {
                hub.add_image(id, &picture.id, &picture.mime, picture.bytes);
            }
        }
        let news: Map<String, Value> = state.into_iter().filter(|(key, value)| self.told.get(key) != Some(value)).collect();
        let (turn, text, from) = self.story.spoken();
        let at = if self.said.0 == turn { self.said.1 } else { 0 };
        let part = (self.said.0 != turn || at < text.len()).then(|| TextPart { turn: turn.to_owned(), from, at: text[..at].encode_utf16().count(), add: text[at..].to_owned() });
        if hub.update(id, news.clone(), part) {
            // Lo necesita entero
            self.told.clear();
            self.said = Default::default();
            return;
        }
        self.said = (turn.to_owned(), text.len());
        self.told.extend(news);
        self.online = true;
    }
}

impl Chat {
    /// Deja en la cola de ChatGPT lo que le has escrito, y cuenta si lo ha leído
    fn post(&mut self, hub: &Hub, queue: &Queue, id: &str) {
        for message in hub.take(id) {
            let (command, text) = (message["id"].as_str().unwrap_or_default(), message["text"].as_str().unwrap_or_default());
            if self.story.stopped() {
                hub.result(id, command, "refused", "was stopped");
                continue;
            }
            match queue.add(id, command, text, now()) {
                Ok(()) => {
                    self.sent.push((command.to_owned(), Instant::now()));
                    hub.result(id, command, "queued", "");
                }
                Err(reason) => hub.result(id, command, "refused", &reason),
            }
        }
        for heard in std::mem::take(&mut self.story.heard) {
            if let Some(n) = self.sent.iter().position(|(sent, _)| *sent == heard) {
                self.sent.remove(n);
                hub.result(id, &heard, "delivered", "");
            }
        }
        if self.story.busy() {
            // Los lee al terminar
            self.sent.iter_mut().for_each(|(_, since)| *since = Instant::now());
        } else if self.story.stopped() {
            self.withdraw(hub, queue, id, |_| true, "was stopped");
        } else {
            self.withdraw(hub, queue, id, |since| since.elapsed() > LATE, "ChatGPT no lo ha leído. Escríbeselo allí");
        }
    }

    /// Retira mensajes que ya no van a llegar, para que no aparezcan más tarde sin avisar
    fn withdraw(&mut self, hub: &Hub, queue: &Queue, id: &str, which: impl Fn(&Instant) -> bool, reason: &str) {
        for (command, _) in self.sent.extract_if(.., |(_, since)| which(since)) {
            queue.remove(id, &command);
            hub.result(id, &command, "refused", reason);
        }
    }
}

/// El archivo de una conversación. Está en la carpeta del día en que empezó, que también lo dice su nombre.
pub fn find(sessions: &Path, id: &str) -> Option<PathBuf> {
    let end = format!("-{id}.jsonl");
    let within = |folder: PathBuf| fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path());
    let named = |path: &PathBuf| path.to_str().is_some_and(|p| p.ends_with(&end));
    let day = |shift: i64| {
        let started = i64::from_str_radix(&id.get(..13)?.replace('-', ""), 16).ok()? / 1000;
        let day = OffsetDateTime::from_unix_timestamp(started + shift * 86400).ok()?;
        Some(sessions.join(format!("{}/{:02}/{:02}", day.year(), day.month() as u8, day.day())))
    };
    [0, 1, -1].into_iter().filter_map(day).flat_map(within).find(named).or_else(|| within(sessions.to_owned()).flat_map(within).flat_map(within).flat_map(within).find(named))
}
