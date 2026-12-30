//! The built-in agents, the ones that don't need a plugin: which of them Steerbar follows. Nothing is read from
//! one that is turned off, and whatever Steerbar added to it is removed. The rest are turned on and off with
//! their plugin.

use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;
use std::{fs, io, thread};

use serde_json::{Map, Value, json};

use crate::hub::Hub;
use crate::{chatgpt, note, plugin};

const HOUSE: [&str; 2] = ["claude", "chatgpt"];
const FILE: &str = "agentes.json";
/// What is already there if Steerbar has been used before
const USED: [&str; 2] = ["preferencias.json", "plugins"];

/// The ones the person left on. On a fresh install none is followed until they say so, unless it was already
/// connected. Anyone who used Steerbar before there was a choice had them all, and that stays the same.
pub fn load(hub: &Hub, dir: &Path, has_window: bool) {
    let file = dir.join(FILE);
    let mut read = fs::read(&file);
    // Another program may be holding it, and that rarely lasts
    for _ in 0..10 {
        if read.as_ref().err().is_none_or(|e| e.kind() == io::ErrorKind::NotFound) {
            break;
        }
        thread::sleep(Duration::from_millis(100));
        read = fs::read(&file);
    }
    let saved = match read {
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        // There is a choice, even if it's not known: nobody is followed
        text => Some(text.ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()),
    };
    let used = !has_window || USED.iter().any(|name| dir.join(name).exists());
    for app in HOUSE {
        hub.set_followed(app, starts_on(app, saved.as_ref(), used, is_linked));
    }
    if saved.is_none() && has_window && let Err(e) = save(hub, dir) {
        note(&format!("No se ha podido guardar qué agentes se siguen: {e}"));
    }
}

fn starts_on(app: &str, saved: Option<&Map<String, Value>>, used: bool, is_linked: impl Fn(&str) -> bool) -> bool {
    match saved {
        Some(saved) => saved.get(app).is_some_and(|on| on == true),
        None => used || is_linked(app),
    }
}

/// Whether it already has something of Steerbar's installed
fn is_linked(app: &str) -> bool {
    if app == "claude" { plugin::state() != "missing" } else { !matches!(chatgpt::hook::state(), "none" | "missing") }
}

fn save(hub: &Hub, dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let draft = dir.join(format!("{FILE}.tmp"));
    fs::write(&draft, serde_json::to_vec_pretty(&all(hub))?)?;
    fs::rename(draft, dir.join(FILE))
}

/// Which ones are followed, in the shape the card expects and the one that is saved
pub fn all(hub: &Hub) -> Value {
    HOUSE.iter().map(|app| ((*app).to_owned(), Value::from(hub.follows(app)))).collect::<Map<_, _>>().into()
}

/// What changes when one is turned on or off, for the card
pub fn news(hub: &Hub) -> Value {
    json!({ "type": "agents", "agents": all(hub), "plugin": plugin::state(), "chatgpt": chatgpt::settings() })
}

/// Turns one on or off, when the person clicks it
pub fn switch(hub: &Hub, dir: &Path, app: &str, on: bool) -> io::Result<()> {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let app = HOUSE.into_iter().find(|known| *known == app).ok_or_else(|| io::Error::other("Esa aplicación no se conecta desde aquí"))?;
    if on && app == "claude" {
        plugin::install()?;
    }
    // When turning it off, stop following it first: even if its files can't be removed, nothing is read any
    // more
    hub.set_followed(app, on);
    note(&format!("{app}: {}", if on { "encendido" } else { "apagado" }));
    save(hub, dir)?;
    if on {
        return Ok(());
    }
    if app == "claude" { plugin::remove() } else { chatgpt::hook::remove().and(chatgpt::plan::undo()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_install_follows_nobody_and_existing_users_see_no_change() {
        let linked = |app: &str| app == "claude";
        let nobody = |_: &str| false;
        assert_eq!(HOUSE.map(|app| starts_on(app, None, false, nobody)), [false, false]);
        assert_eq!(HOUSE.map(|app| starts_on(app, None, false, linked)), [true, false], "it was already connected");
        assert_eq!(HOUSE.map(|app| starts_on(app, None, true, nobody)), [true, true]);
        let saved = json!({ "claude": false, "chatgpt": true });
        assert_eq!(HOUSE.map(|app| starts_on(app, saved.as_object(), true, linked)), [false, true], "the choice wins");
        assert_eq!(HOUSE.map(|app| starts_on(app, Some(&Map::new()), true, linked)), [false, false], "if it can't be parsed, nothing is read");
    }

    #[test]
    fn a_choice_that_cannot_be_read_turns_nobody_on() {
        let dir = std::env::temp_dir().join(format!("steerbar-agentes-ilegible-{}", std::process::id()));
        // Reading a folder fails, as it does with a file that another program is holding
        fs::create_dir_all(dir.join(FILE)).unwrap();
        fs::write(dir.join(USED[0]), "{}").unwrap();
        let hub = Hub::default();
        load(&hub, &dir, true);
        fs::remove_dir_all(dir).unwrap();
        assert_eq!(all(&hub), json!({ "claude": false, "chatgpt": false }));
    }

    #[cfg(windows)]
    #[test]
    fn a_choice_that_is_busy_for_a_moment_is_read_afterwards() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("steerbar-agentes-ocupado-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(FILE), r#"{"claude":true,"chatgpt":false}"#).unwrap();
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(dir.join(FILE)).unwrap();
        let free = thread::spawn(move || {
            thread::sleep(Duration::from_millis(250));
            drop(held);
        });
        let hub = Hub::default();
        load(&hub, &dir, true);
        free.join().unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert_eq!(all(&hub), json!({ "claude": true, "chatgpt": false }));
    }

    #[test]
    fn the_choice_is_remembered() {
        let dir = std::env::temp_dir().join(format!("steerbar-agentes-{}", std::process::id()));
        let hub = Hub::default();
        hub.set_followed("chatgpt", false);
        save(&hub, &dir).unwrap();
        let again = Hub::default();
        load(&again, &dir, true);
        assert_eq!(all(&again), json!({ "claude": true, "chatgpt": false }));
        fs::remove_dir_all(dir).unwrap();
    }
}
