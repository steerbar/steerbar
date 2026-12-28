//! Hermes guarda sus conversaciones en una base de datos por perfil. Este plugin las lee y le cuenta
//! a Steerbar qué hacen. Nunca escribe en ellas.

mod base;
mod story;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use base::Base;
use serde_json::Value;
use steerbar_kit::Steerbar;

/// Lo que se sabe de un perfil desde la última vez que cambió su base
#[derive(Default)]
struct Profile {
    stamp: Vec<u8>,
    /// Hasta cuándo vale lo leído: un turno se acaba también porque pasa su hora, sin escribir nada
    until: f64,
    open: Vec<(String, Value, String)>,
}

fn main() {
    let (mut steerbar, _news) = Steerbar::open();
    let Some(home) = home() else {
        eprintln!("Error: no sé dónde guarda Hermes sus conversaciones");
        std::process::exit(1);
    };
    let mut profiles: HashMap<PathBuf, Profile> = HashMap::new();
    let mut bases = BTreeMap::new();
    let mut turn = 0u32;
    loop {
        // Un perfil nuevo no hace falta verlo al momento
        if turn.is_multiple_of(10) {
            bases = bases_in(&home);
            profiles.retain(|path, _| bases.values().any(|known| known == path));
        }
        turn = turn.wrapping_add(1);
        let (mut open, mut busy) = (HashSet::new(), false);
        for (name, path) in &bases {
            let profile = profiles.entry(path.clone()).or_default();
            profile.follow(path);
            for (id, state, said) in &profile.open {
                let id = format!("{name}:{id}");
                busy |= state["status"] != "idle";
                let mut state = state.clone();
                if state["project"] == "" && name != "default" {
                    state["project"] = format!("Perfil {name}").into();
                }
                steerbar.session(&id, state, said);
                open.insert(id);
            }
        }
        steerbar.only(&open);
        thread::sleep(Duration::from_millis(if busy { 250 } else { 1000 }));
    }
}

impl Profile {
    /// Vuelve a leer la base solo si ha cambiado. Si está ocupada, vale lo de antes.
    fn follow(&mut self, path: &Path) {
        let (now, stamp) = (now(), base::stamp(path));
        if stamp == self.stamp && now < self.until {
            return;
        }
        if let Ok(base) = Base::open(path)
            && let Ok((open, until)) = base.open_sessions(now)
        {
            *self = Self { stamp, until: until.min(now + 60.0), open };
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
    std::iter::once(("default".to_owned(), home.to_owned())).chain(named).map(|(name, folder)| (name, folder.join("state.db"))).filter(|(_, path)| path.is_file()).collect()
}
