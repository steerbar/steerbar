//! La base de cada perfil se abre solo para leer. Quien recibe los mensajes y decide si siguen
//! pendientes las preguntas y los permisos es el servicio local de Hermes.

mod base;
mod bridge;
mod live;
mod story;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use base::{Base, Conversation};
use bridge::Bridge;
use steerbar_kit::{News, Steerbar};

/// Lo que se sabe de un perfil desde la última vez que cambió su base
#[derive(Default)]
struct Profile {
    stamp: Vec<u8>,
    /// Hasta cuándo vale lo leído: un turno se acaba también porque pasa su hora, sin escribir nada
    until: f64,
    open: Vec<Conversation>,
    bridge: Bridge,
    stale: bool,
}

fn main() {
    let (mut steerbar, news) = Steerbar::open();
    let Some(home) = home() else {
        eprintln!("Error: no sé dónde guarda Hermes sus conversaciones");
        std::process::exit(1);
    };
    let mut profiles: HashMap<String, Profile> = HashMap::new();
    let mut bases = BTreeMap::new();
    let mut scan = Instant::now();
    loop {
        if Instant::now() >= scan {
            bases = bases_in(&home);
            scan = Instant::now() + Duration::from_secs(5);
            profiles.retain(|name, profile| {
                if bases.contains_key(name) { return true }
                profile.bridge.stop(&mut steerbar, name);
                false
            });
        }
        let mut open = HashSet::new();
        let mut busy = false;
        for (name, path) in &bases {
            let profile = profiles.entry(name.clone()).or_default();
            profile.bridge.poll(&mut steerbar, name);
            profile.follow(path);
            let mut working = HashSet::new();
            for chat in &profile.open {
                let id = format!("{name}:{}", chat.id);
                let mut state = chat.state.clone();
                state["stale"] = profile.stale.into();
                if chat.local && state["status"] != "idle" {
                    working.insert(chat.id.clone());
                }
                if state["project"] == "" && name != "default" {
                    let label = if steerbar.language() == "en" { "Profile" } else { "Perfil" };
                    state["project"] = format!("{label} {name}").into();
                }
                let said = profile.bridge.live.get(&chat.id).map_or(chat.said.as_str(), |live| live.show(&mut state, &chat.said));
                if let Some(waiting) = profile.bridge.waiting(&chat.id) {
                    state["status"] = "waiting".into();
                    state["waitingFor"] = waiting.into();
                }
                steerbar.session(&id, state, said);
                open.insert(id);
            }
            profile.bridge.live.retain(|sid, _| open.contains(&format!("{name}:{sid}")));
            profile.bridge.show(&mut steerbar, name, &open);
            busy |= !working.is_empty();
            profile.bridge.follow(&home, path.parent().unwrap(), working);
            busy |= profile.bridge.active();
        }
        steerbar.only(&open);
        let Ok(next) = news.recv_timeout(Duration::from_millis(if busy { 125 } else { 1000 })) else { continue };
        match next {
            News::Message { session, id, text } => {
                let accepted = session.split_once(':').is_some_and(|(name, sid)| {
                    let Some(profile) = profiles.get_mut(name) else { return false };
                    if profile.stale || !profile.open.iter().any(|s| s.local && s.id == sid) { return false }
                    profile.bridge.send(&home, bases[name].parent().unwrap(), sid, &id, &text)
                });
                if !accepted { bridge::refused(&mut steerbar, &session, &id, false) }
            }
            News::New { id, text } => {
                let profile = profiles.entry("default".into()).or_default();
                if !profile.bridge.send(&home, &home, "", &id, &text) {
                    bridge::refused(&mut steerbar, "", &id, false);
                }
            }
            News::Answer { session, request, answer } => {
                if let Some((name, sid)) = session.split_once(':') && let Some(profile) = profiles.get(name) {
                    profile.bridge.answer(sid, &request, answer);
                }
            }
            News::Heard(_) => {}
        }
    }
}

impl Profile {
    /// Vuelve a leer la base solo si ha cambiado. Si está ocupada, vale lo de antes.
    fn follow(&mut self, path: &Path) {
        let (now, stamp) = (now(), base::stamp(path));
        if !self.stale && stamp == self.stamp && now < self.until {
            return;
        }
        if let Ok(base) = Base::open(path)
            && let Ok((open, until)) = base.open_sessions(now)
        {
            self.stamp = stamp;
            self.until = until.min(now + 60.0);
            self.open = open;
            self.stale = false;
        } else {
            self.stale = true;
        }
    }
}

fn now() -> f64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

fn home() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("HERMES_HOME").filter(|path| !path.is_empty()) {
        return Some(path.into());
    }
    let home = std::env::home_dir()?;
    let windows = home.join("AppData/Local/hermes");
    Some(if windows.join("state.db").is_file() { windows } else { home.join(".hermes") })
}

/// La base de cada perfil, por su nombre
fn bases_in(home: &Path) -> BTreeMap<String, PathBuf> {
    let named = fs::read_dir(home.join("profiles")).into_iter().flatten().flatten().map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path()));
    let mut bases: BTreeMap<_, _> = named.filter(|(name, _)| !name.contains(':'))
        .map(|(name, folder)| (name, folder.join("state.db"))).filter(|(_, path)| path.is_file()).collect();
    // También se puede empezar el primer chat del perfil principal.
    bases.insert("default".into(), home.join("state.db"));
    bases
}
