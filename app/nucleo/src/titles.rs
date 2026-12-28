//! El nombre que Claude le pone a cada conversación. Al plugin no le llega, así que se busca
//! donde lo guarda cada programa. Solo se lee:
//!
//! - la app de escritorio, en un archivo por conversación dentro de su carpeta de datos;
//! - Claude Code, en la propia transcripción, en líneas `custom-title` y `ai-title`. El que enseña
//!   ahora mismo su terminal lo trae `terminal.rs`.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::{env, ffi::OsStr};

use serde_json::Value;

use crate::link::home;

/// Los nombres están cerca del principio o del final de la transcripción, que puede ser enorme
const END: u64 = 128 * 1024;

#[derive(Default)]
pub struct Titles {
    desktop: HashMap<PathBuf, Card>,
    written: HashMap<PathBuf, (SystemTime, Option<String>)>,
}

/// Lo que dice un archivo de la app de escritorio
struct Card {
    changed: SystemTime,
    session: String,
    title: String,
}

impl Titles {
    /// Vuelve a leer los archivos de la app de escritorio que hayan cambiado
    pub fn refresh(&mut self) {
        for store in stores() {
            self.scan(&store, 3);
        }
    }

    /// Cuántas conversaciones tiene la app de escritorio y en qué carpetas, para el registro
    pub fn known(&self) -> String {
        let count = |store: &PathBuf| self.desktop.keys().filter(|path| path.starts_with(store)).count();
        let place = |store: &PathBuf| store.strip_prefix(home()).unwrap_or(store).display().to_string();
        let found: Vec<_> = stores().iter().filter(|s| s.is_dir()).map(|s| format!("{} en {}", count(s), place(s))).collect();
        if found.is_empty() { "no encuentro su carpeta".into() } else { found.join("; ") }
    }

    fn scan(&mut self, dir: &Path, depth: u8) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let (path, name) = (entry.path(), entry.file_name());
            let ours = name.to_string_lossy().starts_with("local_");
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                // Las carpetas `local_…` son los datos de una conversación, no más archivos de estos
                if depth > 1 && !ours {
                    self.scan(&path, depth - 1);
                }
            } else if ours && path.extension() == Some(OsStr::new("json")) {
                let changed = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                if self.desktop.get(&path).is_none_or(|card| card.changed != changed)
                    && let Some((session, title)) = read_card(&path)
                {
                    self.desktop.insert(path, Card { changed, session, title });
                }
            }
        }
    }

    /// Cómo se llama una conversación, y si el nombre es el de la app de escritorio. `shown` es el que
    /// enseña su terminal.
    pub fn of(&mut self, session: &str, transcript: &str, shown: Option<&str>) -> Option<(String, bool)> {
        let desktop = self.desktop.values().filter(|c| c.session == session && !c.title.is_empty()).max_by_key(|c| c.changed);
        match desktop {
            Some(card) => Some((card.title.clone(), true)),
            None => shown.map(str::to_owned).or_else(|| self.read_transcript(Path::new(transcript))).map(|title| (title, false)),
        }
    }

    fn read_transcript(&mut self, path: &Path) -> Option<String> {
        let changed = fs::metadata(path).ok()?.modified().ok()?;
        match self.written.get(path) {
            Some((when, title)) if *when == changed => title.clone(),
            _ => {
                let title = ends(path).ok().and_then(|text| title_in(&text));
                self.written.insert(path.to_owned(), (changed, title.clone()));
                title
            }
        }
    }
}

fn read_card(path: &Path) -> Option<(String, String)> {
    let card: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    Some((card["cliSessionId"].as_str()?.to_owned(), card["title"].as_str().unwrap_or_default().trim().to_owned()))
}

/// El principio y el final de un archivo
fn ends(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut bytes = Vec::new();
    file.by_ref().take(END).read_to_end(&mut bytes)?;
    bytes.push(b'\n');
    file.seek(SeekFrom::Start(file.metadata()?.len().saturating_sub(END).max(END)))?;
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// El que haya escrito el usuario, si lo hay; si no, el último que puso Claude
fn title_in(transcript: &str) -> Option<String> {
    let rows: Vec<Value> = transcript.lines().filter(|l| l.contains("-title\"")).filter_map(|l| serde_json::from_str(l).ok()).collect();
    let last = |kind: &str, field: &str| rows.iter().rev().find(|r| r["type"] == kind).and_then(|r| r[field].as_str()).filter(|t| !t.is_empty());
    last("custom-title", "customTitle").or_else(|| last("ai-title", "aiTitle")).map(str::to_owned)
}

/// Carpetas de la app de escritorio. Si se instaló desde la Microsoft Store, Windows guarda la
/// suya aparte.
fn stores() -> Vec<PathBuf> {
    let var = |name| env::var_os(name).map(PathBuf::from);
    let inside = |dir: PathBuf| fs::read_dir(dir).into_iter().flatten().flatten();
    let mut data = Vec::new();
    if let Some(roaming) = var("APPDATA") {
        data.push(roaming.join("Claude"));
    }
    if let Some(local) = var("LOCALAPPDATA") {
        let packages = inside(local.join("Packages")).filter(|p| p.file_name().to_string_lossy().starts_with("Claude_"));
        data.extend(packages.map(|p| p.path().join("LocalCache").join("Roaming").join("Claude")));
        data.extend(inside(local.join("Claude-Data")).map(|p| p.path()));
    }
    if cfg!(not(windows)) {
        data.extend([home().join("Library/Application Support/Claude"), home().join(".config/Claude")]);
    }
    data.iter().flat_map(|d| [d.join("claude-code-sessions"), d.join("local-agent-mode-sessions")]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_nombre_de_la_app_manda_y_sigue_los_cambios() {
        let base = env::temp_dir().join(format!("steerbar-titulos-{}", std::process::id()));
        let store = base.join("cuenta").join("org");
        fs::create_dir_all(store.join("local_datos")).unwrap();
        let card = |title: &str| format!(r#"{{"sessionId":"local_1","cliSessionId":"s1","title":"{title}","titleSource":"auto"}}"#);
        fs::write(store.join("local_1.json"), card("")).unwrap();
        fs::write(store.join("local_datos").join("local_2.json"), card("de otra cosa")).unwrap();
        let transcript = base.join("s1.jsonl");
        let row = |kind: &str, field: &str, title: &str| format!(r#"{{"type":"{kind}","{field}":"{title}","sessionId":"s1"}}"#);
        let talk = format!("{{\"type\":\"user\",\"text\":\"{}\"}}\n", "bla ".repeat(200_000));
        fs::write(&transcript, [row("ai-title", "aiTitle", "Uno"), talk.clone(), row("ai-title", "aiTitle", "Dos"), String::new()].join("\n")).unwrap();
        let mut titles = Titles::default();
        titles.scan(&base, 3);
        assert_eq!(titles.desktop.len(), 1);
        assert_eq!(titles.of("s1", transcript.to_str().unwrap(), None), Some(("Dos".into(), false)));
        assert_eq!(titles.of("s1", transcript.to_str().unwrap(), Some("Tres")), Some(("Tres".into(), false)));
        assert_eq!(titles.of("otra", "/no/existe.jsonl", None), None);

        fs::write(store.join("local_1.json"), card("TallerRopa: gafas y rueda")).unwrap();
        File::options().write(true).open(store.join("local_1.json")).unwrap().set_modified(SystemTime::now() + std::time::Duration::from_secs(5)).unwrap();
        titles.scan(&base, 3);
        assert_eq!(titles.of("s1", transcript.to_str().unwrap(), Some("Tres")), Some(("TallerRopa: gafas y rueda".into(), true)));
        assert_eq!(title_in(&[row("custom-title", "customTitle", "Mío"), row("ai-title", "aiTitle", "Suyo")].join("\n")), Some("Mío".into()));
        assert_eq!(title_in(r#"{"type":"user","text":"un \"ai-title\" que no lo es"}"#), None);
        fs::remove_dir_all(base).unwrap();
    }
}
