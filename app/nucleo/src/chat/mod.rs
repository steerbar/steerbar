//! Lo que solo está en una ventana: el chat normal de ChatGPT y el de Claude, los proyectos de Claude, y
//! las sesiones en la nube de Claude y de Codex. No dejan nada en este ordenador, así que se leen de ella como lo
//! haría un lector de pantalla, sin tocar la aplicación ni ponerla delante.

mod claude;
mod page;
mod shape;
#[cfg(any(not(windows), feature = "pretend"))]
#[path = "pretend.rs"]
mod window;
#[cfg(all(windows, not(feature = "pretend")))]
mod window;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{fs, thread};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use time::OffsetDateTime;

use crate::hub::{Hub, TextPart};
use crate::link::dir;
use crate::{note, terminal};
use page::{Node, Page, Spot, View};
use window::Eyes;

/// Lo que se espera a que la aplicación haga caso de algo que se le ha pedido
const PATIENCE: Duration = Duration::from_secs(8);
/// Cada cuánto se mira el uso en una ventana que por lo demás no hace falta leer
const USAGE: Duration = Duration::from_secs(15);
/// Lo que se espera a que una de Codex salga por sus archivos, si corre en este ordenador, antes de
/// darla por una de la nube
const SETTLE: Duration = Duration::from_secs(3);
/// Letras por token, para el contador: la ventana no dice los de verdad
const LETTERS: usize = 4;

fn now() -> i64 {
    i64::try_from(OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000).unwrap_or_default()
}

/// Una aplicación de la que se leen las ventanas
pub struct App {
    id: &'static str,
    name: &'static str,
    program: &'static str,
    view: fn(&Node) -> View,
    /// El botón de empezar una conversación
    fresh: fn(&Node) -> Option<Spot>,
    /// Lo gastado de cada límite de la cuenta, si la ventana lo dice
    usage: fn(&Node) -> Vec<(&'static str, f64)>,
    /// Mientras contesta no admite otro mensaje, y lo que dice va creciendo
    live: bool,
    /// Cada cuánto se mira, si está trabajando y si no
    pace: [u64; 2],
}

pub const CHATGPT: App = App { id: "chatgpt", name: "ChatGPT", program: "chatgpt.exe", view: page::view, fresh: page::fresh, usage: |_| vec![], live: true, pace: [400, 1000] };
pub const CLAUDE: App = App { id: "claude", name: "Claude", program: "claude.exe", view: claude::view, fresh: claude::fresh, usage: claude::usage, live: false, pace: [1500, 3000] };

/// While the application is turned on in Steerbar. When off, its windows aren't even looked at.
pub fn follow(hub: &Hub, app: &'static App) {
    for old in (0..10).map(|n| format!("claude-{n}.txt")) {
        let _ = fs::remove_file(dir().join(old));
    }
    loop {
        if hub.follows(app.id) && let Err(reason) = watch(hub, app) {
            return note(&format!("Las ventanas de {} no se pueden leer: {reason}", app.name));
        }
        thread::sleep(Duration::from_secs(1));
    }
}

/// Watches its windows and tells the card about the conversations they show, until it is turned off
fn watch(hub: &Hub, app: &'static App) -> Result<(), String> {
    let mut eyes = Eyes::open()?;
    let mut talks: HashMap<isize, Vec<Talk>> = HashMap::new();
    let (mut before, mut proven, mut nudged) = ("", false, Instant::now());
    let mut first: Option<First> = None;
    let mut measured: Option<Instant> = None;
    while hub.follows(app.id) {
        let start = Instant::now();
        let windows = eyes.windows(app.program);
        let mut seen = if windows.is_empty() { "cerrada" } else { "" };
        talks.retain(|window, talks| {
            let open = windows.contains(window);
            if !open {
                talks.iter_mut().for_each(|talk| talk.leave(hub));
            }
            open
        });
        if first.is_none() {
            first = hub.take_first(app.id).map(|(id, text)| First { letter: Letter { id, text, written: None, pressed: false }, asked: None });
        }
        if windows.is_empty() && let Some(First { letter, .. }) = first.take() {
            // Sin la app de escritorio, Claude se abre en una terminal
            let started = if app.id == "claude" && terminal::is_installed() { terminal::start(&letter.text) } else { Err(format!("abre antes la ventana de {}", app.name)) };
            match started {
                Ok(()) => hub.result("nueva", &letter.id, "delivered", ""),
                Err(reason) => hub.result("nueva", &letter.id, "refused", &reason),
            }
        }
        let mut codex = String::new();
        // Quieta y tapada puede ponerse a trabajar sola, así que también se le pregunta de vez en cuando
        let ask = nudged.elapsed() > Duration::from_secs(10);
        let total = windows.len();
        for (n, window) in windows.into_iter().enumerate() {
            let starting = n == 0 && first.is_some();
            let talks = talks.entry(window).or_default();
            // Las sesiones de este ordenador ya se siguen con el plugin
            let title = eyes.title(window);
            let name = subject(&title, app.name);
            let known = !starting && !name.is_empty() && hub.has_another(app.id, name, |id| talks.iter().any(|t| t.id == id));
            // Tapada o minimizada no cuenta lo que cambia si no se le pide algo
            let hidden = !known && eyes.is_hidden(window);
            if hidden && (ask || starting || talks.iter().any(Talk::is_moving)) {
                nudged = Instant::now();
                eyes.nudge(window);
                thread::sleep(Duration::from_millis(120));
            }
            let reading = Instant::now();
            let view = if known && measured.is_some_and(|at| at.elapsed() < USAGE) {
                View::Talks(vec![])
            } else if let Some(tree) = eyes.read(window) {
                measured = Some(Instant::now());
                let limits: Vec<Value> = (app.usage)(&tree).into_iter().map(|(kind, percent)| json!({ "kind": kind, "percentUsed": percent })).collect();
                if !limits.is_empty() {
                    hub.set_usage(app.id, limits.into(), now());
                }
                let view = if known { View::Talks(vec![]) } else { (app.view)(&tree) };
                // Con ese archivo puesto se guarda siempre, para arreglar algo que no se entienda bien
                if view == View::Other || dir().join("mirar.txt").exists() {
                    let what = match &view {
                        _ if known => "una sesión de este ordenador".to_owned(),
                        View::Talks(pages) => format!("conversaciones: {}", pages.len()),
                        View::Codex(_) => "Codex".to_owned(),
                        View::Blank(_) => "sin empezar".to_owned(),
                        View::Other => "no la entiende".to_owned(),
                        View::Dark => "vacía".to_owned(),
                    };
                    shape::keep(&tree, app.id, &format!("ventana {} de {total}, {} ms, {what}", n + 1, reading.elapsed().as_millis()));
                }
                if starting && let Some(outcome) = first.as_mut().and_then(|first| first.go(app, &mut eyes, window, &tree, &view)) {
                    let First { letter, .. } = first.take().expect("es el que ha acabado");
                    match outcome {
                        Ok(()) => hub.result("nueva", &letter.id, "delivered", ""),
                        Err(reason) => {
                            note(&format!("No se ha podido empezar una conversación en {}: {reason}", app.name));
                            hub.result("nueva", &letter.id, "refused", &reason);
                        }
                    }
                }
                view
            } else {
                seen = "no se deja leer";
                continue;
            };
            let pages = match view {
                View::Dark => {
                    seen = "sin enseñar nada todavía";
                    continue;
                }
                View::Talks(pages) => {
                    seen = "con una conversación";
                    pages
                }
                View::Codex(page) => {
                    codex.clone_from(&page.title);
                    seen = "con una conversación de Codex";
                    let begun = page.folded || !page.mine.is_empty() || !page.said.is_empty();
                    if begun { vec![page] } else { vec![] }
                }
                View::Blank(_) => {
                    seen = "con una conversación sin empezar";
                    vec![]
                }
                View::Other => {
                    seen = "con otra cosa";
                    vec![]
                }
            };
            let last = pages.len();
            let mut now_open = Vec::new();
            for (n, page) in pages.into_iter().enumerate() {
                let same = talks.iter().position(|talk| talk.is_same(&page));
                let is_mine = |id: &str| same.is_some_and(|n| talks[n].id == id);
                // Una de Codex recién empezada aún no tiene el mismo título en los dos sitios
                if hub.has_another(app.id, &page.title, is_mine) || (page.codex && page.mine.first().is_some_and(|first| hub.has_begun(app.id, first, is_mine))) {
                    seen = if page.codex { "con una conversación de Codex de este ordenador" } else { "con una conversación que ya se sigue de otra forma" };
                    continue;
                }
                let mut talk = same.map_or_else(|| Talk::new(app, &page), |n| talks.remove(n));
                let had = letters(&talk.page);
                talk.see(page, now());
                if hidden && !proven && talk.busy() && letters(&talk.page) > had.max(1) {
                    proven = true;
                    note(&format!("Ventana de {}: también cuenta lo que dice cuando no se ve", app.name));
                }
                talk.post(hub, &mut eyes, window);
                // El chat de un proyecto, al lado de un hilo, solo sale si se mueve
                talk.shown |= (n + 1 == last || talk.count > 0) && (!talk.page.codex || talk.met.elapsed() > SETTLE);
                if talk.shown {
                    talk.tell(hub);
                }
                now_open.push(talk);
            }
            talks.iter_mut().for_each(|talk| talk.leave(hub));
            *talks = now_open;
        }
        if app.live {
            hub.look_at(codex);
        }
        hub.set_writing(app.id, first.is_some() || talks.values().flatten().any(|talk| !talk.letters.is_empty()));
        if seen != before && !seen.is_empty() {
            note(&format!("Ventana de {}: {seen}", app.name));
            before = seen;
        }
        let moving = talks.values().flatten().any(Talk::is_moving);
        let pause = Duration::from_millis(if first.is_some() || talks.values().flatten().any(|t| !t.letters.is_empty()) { 400 } else { app.pace[usize::from(!moving)] });
        // Leerla la hace trabajar: como mucho, una décima parte del tiempo. Un mensaje tuyo no espera.
        let (since, pause) = (Instant::now(), pause.max(start.elapsed() * 9));
        while since.elapsed() < pause && !hub.has_mail(app.id) && hub.follows(app.id) {
            thread::sleep(Duration::from_millis(100));
        }
    }
    talks.values_mut().flatten().for_each(|talk| talk.leave(hub));
    hub.set_writing(app.id, false);
    if app.live {
        hub.look_at(String::new());
    }
    Ok(())
}

/// Lo que enseña una ventana, según su título: de «Receta de pan — Claude», «Receta de pan». El signo
/// de en medio no es siempre el mismo.
fn subject<'a>(title: &'a str, app: &str) -> &'a str {
    let rest = title.strip_suffix(app).unwrap_or_default().trim_end();
    let name = rest.trim_end_matches(|c: char| c.is_whitespace() || "—–-·|".contains(c));
    if name.len() == rest.len() { "" } else { name }
}

/// Un mensaje tuyo camino de su cuadro de escribir
struct Letter {
    id: String,
    text: String,
    /// Cuándo se escribió en el cuadro, y cómo estaba entonces la conversación
    written: Option<(Instant, Page)>,
    pressed: bool,
}

/// El primer mensaje de una conversación nueva
struct First {
    letter: Letter,
    /// Cuándo se ha pulsado el botón de empezar una
    asked: Option<Instant>,
}

impl First {
    /// Da un paso, y cuando acaba dice cómo
    fn go(&mut self, app: &App, eyes: &mut Eyes, window: isize, tree: &Node, view: &View) -> Option<Result<(), String>> {
        let (letter, name) = (&mut self.letter, app.name);
        let blank = if let View::Blank(page) = view { Some(page) } else { None };
        let is_it = |text: &str| text.split_whitespace().eq(letter.text.split_whitespace());
        let outcome = match (&letter.written, blank) {
            (None, Some(page)) if !page.draft.is_empty() => Err(format!("tienes algo a medio escribir en {name}")),
            (None, Some(page)) => match eyes.write(window, 0, &letter.text) {
                Ok(()) => {
                    letter.written = Some((Instant::now(), page.clone()));
                    return None;
                }
                Err(reason) => Err(reason),
            },
            (None, None) if matches!(view, View::Codex(_)) => Err("ChatGPT está en modo Codex. Pásalo a ChatGPT para abrir un chat normal".into()),
            (None, None) if self.asked.is_none() => match (app.fresh)(tree).ok_or_else(|| format!("no encuentro el botón de empezar una en {name}")).and_then(|spot| eyes.press(window, &spot)) {
                Ok(()) => {
                    self.asked = Some(Instant::now());
                    return None;
                }
                Err(reason) => Err(reason),
            },
            (None, None) if self.asked.is_some_and(|at| at.elapsed() < PATIENCE) => return None,
            (Some(_), _) if letter.pressed && blank.is_none_or(|page| page.draft.is_empty()) => Ok(()),
            (Some((_, before)), Some(page)) if !letter.pressed && is_it(&page.draft) && app.send(page, before).is_some() => match eyes.press(window, app.send(page, before).expect("lo acaba de encontrar")) {
                Ok(()) => {
                    letter.pressed = true;
                    return None;
                }
                Err(reason) => Err(reason),
            },
            (Some((since, _)), _) if since.elapsed() < PATIENCE => return None,
            _ => Err(format!("{name} no lo ha cogido. Empiézala allí")),
        };
        if outcome.is_err() && letter.written.is_some() && blank.is_some_and(|page| is_it(&page.draft)) {
            let _ = eyes.write(window, 0, "");
        }
        Some(outcome)
    }
}

/// La conversación que enseña una ventana
struct Talk {
    app: &'static App,
    id: String,
    /// Sale en la tarjeta
    shown: bool,
    /// Desde cuándo se la ve
    met: Instant,
    page: Page,
    turn: Option<Turn>,
    /// Lo que ha ido haciendo en este turno, si la ventana lo dice
    steps: Vec<Step>,
    /// Turnos vistos, para nombrarlos
    count: usize,
    /// Los tokens de los turnos anteriores, a ojo
    tokens: usize,
    letters: VecDeque<Letter>,
    /// Lo que ya sabe la tarjeta
    told: Map<String, Value>,
    said: (String, String),
}

struct Step {
    text: String,
    at: i64,
    end: i64,
}

struct Turn {
    id: String,
    at: i64,
    end: i64,
    /// Ya no parecía que trabajara la última vez que se miró
    quiet: bool,
    /// Cuándo ha empezado a escribir
    wrote: i64,
}

impl Talk {
    fn new(app: &'static App, page: &Page) -> Self {
        // Lo que ya estaba escrito no es una novedad: el primer turno será el que empiece ahora
        let page = Page { title: page.title.clone(), chat: page.chat, codex: page.codex, mine: page.mine.clone(), ..Page::default() };
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        Self { app, id: format!("ventana-{:x}{}", now(), COUNT.fetch_add(1, Ordering::Relaxed)), shown: false, met: Instant::now(), page, turn: None, steps: Vec::new(), count: 0, tokens: 0, letters: VecDeque::new(), told: Map::new(), said: Default::default() }
    }

    /// Al empezar, ChatGPT tarda un poco en ponerle título
    fn is_same(&self, page: &Page) -> bool {
        self.page.title == page.title || (page.mine.len() <= 2 && !page.mine.is_empty() && self.page.mine.first() == page.mine.first())
    }

    /// Como el chat de ChatGPT: contesta de un tirón, y lo que dice va creciendo
    fn live(&self) -> bool {
        self.app.is_live(&self.page)
    }

    fn busy(&self) -> bool {
        self.turn.as_ref().is_some_and(|t| t.end == 0)
    }

    /// Hay que estar pendiente de ella
    fn is_moving(&self) -> bool {
        self.busy() || !self.letters.is_empty()
    }

    fn see(&mut self, mut page: Page, now: i64) {
        let live = self.app.is_live(&page);
        // Encogida no enseña lo que se ha dicho: vale lo que ya se sabía, menos si es que empieza otro turno
        if page.folded {
            page.mine.clone_from(&self.page.mine);
            if self.busy() || !page.busy {
                page.said.clone_from(&self.page.said);
            }
        }
        let asked = live && !self.page.folded && page.mine != self.page.mine && page.mine.len() >= self.page.mine.len();
        if !self.busy() && (page.busy || asked) {
            self.count += 1;
            self.steps.clear();
            self.turn = Some(Turn { id: format!("{}-{}", self.id, self.count), at: now, end: 0, quiet: false, wrote: 0 });
        }
        if let Some(turn) = self.turn.as_mut().filter(|t| t.end == 0) {
            let words = !page.said.is_empty();
            if words && turn.wrote == 0 {
                turn.wrote = now;
            }
            // Con algo a medio escribir, en Claude no se ve si trabaja: el botón de parar es el de enviar
            let busy = page.busy || (!live && !page.draft.is_empty());
            let sure = live || turn.quiet;
            turn.quiet = !busy;
            // Entre que le escribes y se pone, un momento parece que no hace nada
            if !busy && sure && (words || now - turn.at > 10_000) {
                turn.end = now;
                self.tokens += letters(&page) / LETTERS;
                // Lo último que se le vio no es su respuesta. Saldrá al desplegarla.
                if page.folded {
                    page.said.clear();
                }
            }
        }
        // Una palabra suelta, como «Thinking…», es que está pensando
        let doing = page.doing.contains(char::is_whitespace).then_some(&*page.doing).filter(|_| self.busy());
        if self.steps.last().filter(|step| step.end == 0).map(|step| &*step.text) != doing {
            if let Some(step) = self.steps.last_mut().filter(|step| step.end == 0) {
                step.end = now;
            }
            self.steps.extend(doing.map(|text| Step { text: text.to_owned(), at: now, end: 0 }));
        }
        // Puede quedar más arriba de lo que se ve. En una sesión de Code va debajo de todo: si ha acabado
        // y no está, es que ya no hay
        let kept = self.page.plan.take().filter(|_| self.busy() || !page.local);
        page.plan = page.plan.or(kept);
        self.page = page;
    }

    /// Lo escribe en su cuadro y pulsa el botón, y cuenta si ha llegado
    fn post(&mut self, hub: &Hub, eyes: &mut Eyes, window: isize) {
        for message in hub.take(&self.id) {
            let text = |key: &str| message[key].as_str().unwrap_or_default().to_owned();
            hub.result(&self.id, &text("id"), "queued", "");
            self.letters.push_back(Letter { id: text("id"), text: text("text"), written: None, pressed: false });
        }
        // Mientras contestan no admiten otro mensaje. Codex, sí, pero cambiaría lo que está haciendo.
        let (wait, page, name) = (self.busy() && (self.live() || self.page.codex), &self.page, self.app.name);
        let Some(letter) = self.letters.front_mut() else { return };
        let is_it = |text: &str| text.split_whitespace().eq(letter.text.split_whitespace());
        let outcome = match &letter.written {
            None if wait => return,
            None if !page.draft.is_empty() => Err(format!("Tienes algo a medio escribir en {name}. Mándalo o bórralo, y vuelve a intentarlo")),
            None => match eyes.write(window, page.composer, &letter.text) {
                Ok(()) => return letter.written = Some((Instant::now(), page.clone())),
                Err(reason) => Err(reason),
            },
            // Se ha vaciado el cuadro y hay algo nuevo. No hace falta que sea igual: puede salir recortado.
            Some((_, before)) if letter.pressed && page.draft.is_empty() && (page.mine != before.mine || (page.busy && !before.busy)) => Ok(()),
            // Con el cuadro vacío, el mismo botón sirve para hablar: hay que esperar a que sea el de enviar
            Some((_, before)) if !letter.pressed && is_it(&page.draft) && self.app.send(page, before).is_some() => match eyes.press(window, self.app.send(page, before).expect("lo acaba de encontrar")) {
                Ok(()) => return letter.pressed = true,
                Err(reason) => Err(reason),
            },
            Some((since, _)) if since.elapsed() < PATIENCE => return,
            Some(_) => Err(format!("{name} no lo ha cogido. Escríbeselo allí")),
        };
        // Que no se quede ahí a medias
        if outcome.is_err() && letter.written.is_some() && is_it(&page.draft) {
            let _ = eyes.write(window, page.composer, "");
        }
        let letter = self.letters.pop_front().expect("es la que se estaba mirando");
        match outcome {
            Ok(()) => hub.result(&self.id, &letter.id, "delivered", ""),
            Err(reason) => {
                note(&format!("Un mensaje no ha llegado a la ventana de {name}: {reason}"));
                hub.result(&self.id, &letter.id, "refused", &reason);
            }
        }
    }

    fn state(&self) -> Map<String, Value> {
        let (busy, letters) = (self.busy(), letters(&self.page));
        let turn = self.turn.as_ref();
        let wrote = turn.map_or(0, |t| t.wrote);
        let live = self.live();
        let phase = if !busy || (!live && self.steps.last().is_some_and(|step| step.end == 0)) { "" } else if !live { "think" } else if wrote == 0 { "think" } else { "write" };
        let mut spent = Map::new();
        if let Some(t) = turn {
            let end = |x: i64| if x == 0 { t.end } else { x };
            if t.wrote > 0 || t.end > 0 {
                spent.insert("think".into(), (end(t.wrote) - t.at).into());
            }
            if t.wrote > 0 && t.end > 0 {
                spent.insert("write".into(), (t.end - t.wrote).into());
            }
        }
        let since = turn.map_or(0, |t| if t.end > 0 { t.end } else { t.at.max(t.wrote) });
        let pen = json!({ "id": self.id, "chars": letters, "think": 0, "since": if wrote == 0 { since } else { 0 } });
        let tasks: Vec<Value> = self.page.plan.iter().flat_map(|(tasks, _)| tasks).enumerate().map(|(n, t)| json!({ "id": (n + 1).to_string(), "subject": t.text, "active": "", "status": t.status })).collect();
        let turn_id = turn.map_or("", |t| &t.id);
        let from = self.steps.len().saturating_sub(8);
        let steps: Vec<Value> = self.steps.iter().enumerate().skip(from).map(|(n, step)| json!({ "id": format!("{turn_id}-{n}"), "name": "Paso", "input": { "description": step.text }, "turn": turn_id, "at": step.at, "end": step.end, "status": if step.end > 0 { "ok" } else { "running" } })).collect();
        let state = json!({
            "app": self.app.id,
            "project": self.page.project,
            "name": self.page.title,
            "title": self.page.title,
            "model": self.page.model,
            "local": self.page.local,
            "cloud": self.page.codex,
            "status": if busy { "busy" } else { "idle" },
            "waitingFor": "",
            "turn": turn.map(|t| json!({ "id": t.id, "at": t.at, "end": t.end, "reason": if t.end > 0 { "answer" } else { "" } })),
            "pace": { "tokens": if live { self.tokens } else { 0 }, "phase": phase, "at": since, "spent": spent, "steps": [] },
            "pens": if busy && live { vec![pen] } else { vec![] },
            "tools": steps,
            "agents": [],
            "tasks": tasks,
            "more": self.page.plan.as_ref().map_or(0, |(_, more)| *more),
            "images": [],
            "limits": [],
            "final": turn.filter(|t| t.end > 0 && !self.page.said.is_empty()).map(|t| json!({ "text": self.page.said.join("\n\n"), "at": t.end })),
        });
        let Value::Object(state) = state else { unreachable!() };
        state
    }

    /// Le cuenta a la tarjeta lo que ha cambiado
    fn tell(&mut self, hub: &Hub) {
        let news: Map<String, Value> = self.state().into_iter().filter(|(key, value)| self.told.get(key) != Some(value)).collect();
        let text = self.page.said.join("\n\n");
        let part = self.turn.as_ref().filter(|t| self.said.0 != t.id || self.said.1 != text).map(|t| {
            // Casi siempre solo crece por el final; si no, se manda entero
            let at = if self.said.0 == t.id && text.starts_with(&self.said.1) { self.said.1.len() } else { 0 };
            let from = text.len() - self.page.said.last().map_or(0, String::len);
            TextPart { turn: t.id.clone(), from: text[..from].encode_utf16().count(), at: text[..at].encode_utf16().count(), add: text[at..].to_owned() }
        });
        let turn = part.as_ref().map(|p| p.turn.clone());
        // Aunque no haya nada nuevo: si no, la tarjeta la daría por cerrada
        if hub.update(&self.id, news.clone(), part) {
            // Lo necesita entero
            self.told.clear();
            self.said = Default::default();
            return;
        }
        self.told.extend(news);
        if let Some(turn) = turn {
            self.said = (turn, text);
        }
    }

    fn leave(&mut self, hub: &Hub) {
        for letter in self.letters.drain(..) {
            hub.result(&self.id, &letter.id, "refused", &format!("ya no está abierta esa conversación en {}", self.app.name));
        }
        // No se puede volver a ella desde aquí
        hub.bye(&self.id);
        hub.forget(&self.id);
    }
}

impl App {
    fn is_live(&self, page: &Page) -> bool {
        (self.live || page.chat) && !page.codex
    }

    /// El botón de enviar: el que ha aparecido al escribir
    fn send<'a>(&self, page: &'a Page, before: &Page) -> Option<&'a Spot> {
        let is_send = |b: &Spot| SEND.iter().any(|word| b.name.to_lowercase().contains(word));
        // El de Codex puede llamarse así también con el cuadro vacío
        let new = page.buttons.iter().find(|b| (page.codex && is_send(b)) || !before.buttons.iter().any(|old| old.name == b.name))?;
        // En Claude hay más botones alrededor
        (self.live || is_send(new)).then_some(new)
    }
}

/// Cómo puede llamarse, en el idioma de cada uno
const SEND: &[&str] = &["send", "enviar", "envoyer", "senden", "invia", "envia", "送信", "发送", "發送", "보내기", "отправить", "verzenden", "wyślij"];

fn letters(page: &Page) -> usize {
    page.said.iter().map(|text| text.chars().count()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(title: &str, mine: &[&str], said: &[&str], busy: bool) -> Page {
        let all = |texts: &[&str]| texts.iter().map(|t| (*t).to_owned()).collect();
        Page { title: title.into(), busy, mine: all(mine), said: all(said), ..Page::default() }
    }

    #[test]
    fn de_lo_que_se_ve_a_los_turnos() {
        // La que ya estaba acabada no se anuncia como si acabara ahora
        let old = page("Un faro", &["hola"], &["¡Hola!"], false);
        let mut talk = Talk::new(&CHATGPT, &old);
        talk.see(old, 1000);
        assert_eq!((talk.state()["status"].clone(), talk.state()["turn"].clone()), (json!("idle"), Value::Null));

        // Le escribes, y tarda un momento en ponerse
        talk.see(page("Un faro", &["hola", "un cuento"], &[], false), 2000);
        assert_eq!((talk.state()["status"].clone(), talk.state()["pace"]["phase"].clone()), (json!("busy"), json!("think")));
        talk.see(page("Un faro", &["hola", "un cuento"], &["Había"], true), 3000);
        assert_eq!(talk.state()["pace"]["phase"], "write");
        talk.see(page("Un faro", &["hola", "un cuento"], &["Había una vez"], false), 5000);
        let state = talk.state();
        assert_eq!((&state["status"], &state["final"]), (&json!("idle"), &json!({ "text": "Había una vez", "at": 5000 })));
        assert_eq!((&state["turn"]["at"], &state["turn"]["end"], &state["turn"]["reason"]), (&json!(2000), &json!(5000), &json!("answer")));
        assert_eq!((&state["pace"]["spent"], &state["pace"]["tokens"]), (&json!({ "think": 1000, "write": 2000 }), &json!(3)));

        // Pedirle que lo repita también es un turno
        talk.see(page("Un faro", &["hola", "un cuento"], &["Érase"], true), 6000);
        assert_eq!((talk.count, talk.busy()), (2, true));
    }

    #[test]
    fn el_plan_de_una_sesion_de_code_acaba_con_ella() {
        let plan = Some((vec![page::Task { text: "Probar".into(), status: "in_progress" }], 0));
        let see = |talk: &mut Talk, busy, plan, local, at| {
            talk.see(Page { plan, local, doing: "Pasar las pruebas".into(), ..page("Salto", &["sube"], &["Voy"], busy) }, at);
            talk.state()["tasks"].as_array().unwrap().len()
        };
        for (local, left) in [(true, 0), (false, 1)] {
            let mut talk = Talk::new(&CLAUDE, &page("Salto", &["sube"], &[], false));
            assert_eq!(see(&mut talk, true, plan.clone(), local, 1000), 1);
            assert_eq!(see(&mut talk, true, None, local, 2000), 1, "si subes a leer algo, deja de verse, pero sigue");
            see(&mut talk, false, None, local, 3000);
            assert_eq!((see(&mut talk, false, None, local, 4000), talk.busy()), (left, false), "local: {local}");
        }
    }

    #[test]
    fn el_chat_normal_de_claude() {
        let chat = |mine: &[&str], said: &[&str], busy| Page { chat: true, ..page("Pan", mine, said, busy) };
        let old = chat(&["hola"], &["¡Hola!"], false);
        let mut talk = Talk::new(&CLAUDE, &old);
        talk.see(old, 1000);
        assert_eq!(talk.state()["turn"], Value::Null);
        // Una respuesta tan corta que no se la ha visto trabajando también cuenta
        talk.see(chat(&["hola", "gracias"], &[], false), 2000);
        talk.see(chat(&["hola", "gracias"], &["De nada."], false), 4000);
        assert_eq!(talk.state()["final"], json!({ "text": "De nada.", "at": 4000 }));
    }

    #[test]
    fn una_de_codex_en_la_nube() {
        let codex = |said: &[&str], doing: &str, busy| Page { codex: true, doing: doing.into(), ..page("El salto", &["arréglalo"], said, busy) };
        let mut talk = Talk::new(&CHATGPT, &codex(&[], "", true));
        talk.see(codex(&["Voy."], "Leyendo el código", true), 1000);
        let state = talk.state();
        assert_eq!((&state["status"], &state["tools"][0]["input"]["description"], &state["pace"]["phase"]), (&json!("busy"), &json!("Leyendo el código"), &json!("")));
        // Entre un paso y otro dice algo, y sigue siendo el mismo turno
        talk.see(codex(&["Voy.", "Ya lo veo."], "", true), 2000);
        assert_eq!((&talk.state()["pace"]["phase"], &talk.state()["tools"][0]["end"]), (&json!("think"), &json!(2000)));
        // Un momento sin el botón de parar no es que haya acabado
        talk.see(codex(&["Voy.", "Ya lo veo."], "", false), 3000);
        assert!(talk.busy());
        talk.see(codex(&["Voy.", "Ya lo veo."], "Probando el salto", true), 4000);
        talk.see(codex(&["Arreglado."], "", false), 5000);
        talk.see(codex(&["Arreglado."], "", false), 6000);
        assert_eq!((talk.count, &talk.state()["final"]), (1, &json!({ "text": "Arreglado.", "at": 6000 })));
        // Subir a leer algo antiguo no es escribirle
        talk.see(Page { mine: vec!["hola".into(), "arréglalo".into()], ..codex(&["Arreglado."], "", false) }, 7000);
        assert!(!talk.busy());
    }

    #[test]
    fn encogida_sigue_siendo_la_misma() {
        let whole = |said: &[&str], busy| Page { codex: true, ..page("El salto", &["arréglalo"], said, busy) };
        let folded = |busy| Page { codex: true, folded: true, ..page("El salto", &[], &[], busy) };
        let mut talk = Talk::new(&CHATGPT, &whole(&[], true));
        talk.see(whole(&["Voy."], true), 1000);
        assert!(talk.is_same(&folded(true)));
        talk.see(folded(true), 2000);
        assert_eq!((talk.busy(), &talk.page.said[..], talk.page.mine.len()), (true, &["Voy.".to_owned()][..], 1));
        // Acaba sin que se vea qué ha dicho, y se sabe al desplegarla
        talk.see(folded(false), 3000);
        talk.see(folded(false), 4000);
        assert_eq!((talk.busy(), &talk.state()["final"]), (false, &Value::Null));
        talk.see(whole(&["Arreglado."], false), 5000);
        assert_eq!((talk.count, &talk.state()["final"]), (1, &json!({ "text": "Arreglado.", "at": 4000 })));
        // Si se pone otra vez, lo de antes ya no es lo que dice
        talk.see(folded(false), 6000);
        assert_eq!(talk.state()["final"]["text"], "Arreglado.");
        talk.see(folded(true), 7000);
        assert_eq!((talk.count, talk.busy(), talk.page.said.len()), (2, true, 0));

        // Un chat normal que se despliega no es que le hayas escrito
        let mut talk = Talk::new(&CHATGPT, &Page { folded: true, ..page("Pan", &[], &[], false) });
        talk.see(Page { folded: true, ..page("Pan", &[], &[], false) }, 1000);
        talk.see(page("Pan", &["hola"], &["¡Hola!"], false), 2000);
        assert_eq!(talk.count, 0);
    }

    #[test]
    fn que_conversacion_dice_el_titulo_de_la_ventana() {
        let of = |title| subject(title, "Claude");
        assert_eq!((of("Receta de pan — Claude"), of("steerbar · Claude"), of("a - b - Claude")), ("Receta de pan", "steerbar", "a - b"));
        assert_eq!((of("Claude"), of("Hablar con Claude"), of("Hablar con Claude — Claude"), of("")), ("", "", "Hablar con Claude", ""));
    }

    #[test]
    fn cuando_es_otra_conversacion() {
        let talk = Talk::new(&CHATGPT, &page("Nuevo chat", &["un cuento"], &[], true));
        assert!(talk.is_same(&page("El faro", &["un cuento"], &["Había"], true)), "le acaba de poner título");
        assert!(!talk.is_same(&page("Recetas", &["pan"], &["Harina"], false)));
        let long = Talk::new(&CHATGPT, &page("El faro", &["un cuento", "otro", "y otro"], &[], false));
        assert!(long.is_same(&page("El faro", &["otro", "y otro", "más"], &[], false)), "las antiguas pueden no estar cargadas");
    }
}
