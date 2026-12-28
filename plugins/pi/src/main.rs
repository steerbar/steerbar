//! Pi apunta cada conversación en un archivo `.jsonl` al que solo le añade líneas. Este plugin las
//! va leyendo y le cuenta a Steerbar qué hace. Nunca escribe en ellos.

mod story;

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use steerbar_kit::Steerbar;
use story::Story;

/// Las que llevan más tiempo quietas no se enseñan
const RECENT: Duration = Duration::from_secs(12 * 3600);
/// Cada cuánto se buscan conversaciones nuevas. Las que ya se siguen se miran más a menudo.
const SEARCH: Duration = Duration::from_secs(3);

/// Un archivo que se va leyendo por donde se quedó
struct Tail {
    path: PathBuf,
    read: u64,
    /// Lo que quedaba de una línea a medio escribir
    rest: Vec<u8>,
    story: Story,
}

impl Tail {
    fn new(path: PathBuf) -> Self {
        Self { path, read: 0, rest: Vec::new(), story: Story::default() }
    }

    /// Lee lo que se haya añadido. Devuelve `false` si el archivo ya no está.
    fn follow(&mut self) -> bool {
        let Ok(size) = fs::metadata(&self.path).map(|m| m.len()) else { return false };
        if size < self.read {
            // Lo ha escrito de nuevo: se empieza por el principio
            *self = Self::new(std::mem::take(&mut self.path));
        }
        if size == self.read {
            return true;
        }
        let Ok(mut file) = File::open(&self.path) else { return true };
        let from = self.rest.len();
        if file.seek(SeekFrom::Start(self.read)).is_err() || file.read_to_end(&mut self.rest).is_err() {
            self.rest.truncate(from);
            return true;
        }
        self.read += (self.rest.len() - from) as u64;
        let whole = self.rest.iter().rposition(|byte| *byte == b'\n').map_or(0, |at| at + 1);
        for line in self.rest[..whole].split(|byte| *byte == b'\n') {
            if let Ok(entry) = serde_json::from_slice(line) {
                self.story.take(&entry);
            }
        }
        self.rest.drain(..whole);
        true
    }
}

fn main() {
    let (mut steerbar, _news) = Steerbar::open();
    let Some(folder) = folder() else {
        eprintln!("Error: no sé dónde guarda Pi sus conversaciones");
        std::process::exit(1);
    };
    let mut tails: HashMap<PathBuf, Tail> = HashMap::new();
    let mut searched: Option<Instant> = None;
    loop {
        if searched.is_none_or(|at| at.elapsed() >= SEARCH) {
            searched = Some(Instant::now());
            let recent = recent_in(&folder);
            tails.retain(|path, _| recent.contains(path));
            for path in recent {
                tails.entry(path.clone()).or_insert_with(|| Tail::new(path));
            }
        }
        tails.retain(|_, tail| tail.follow());
        let (now, mut open, mut busy) = (now(), HashSet::new(), false);
        for tail in tails.values().filter(|tail| tail.story.is_ready()) {
            let (state, said) = tail.story.tell(now);
            busy |= state["status"] == "busy";
            steerbar.session(tail.story.id(), state, said);
            open.insert(tail.story.id().to_owned());
        }
        steerbar.only(&open);
        thread::sleep(Duration::from_millis(if busy { 250 } else { 1000 }));
    }
}

fn now() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn folder() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|path| !path.is_empty()).map(PathBuf::from);
    if let Some(sessions) = set("PI_CODING_AGENT_SESSION_DIR") {
        return Some(sessions);
    }
    let agent = set("PI_CODING_AGENT_DIR").or_else(|| Some(std::env::home_dir()?.join(".pi/agent")))?;
    Some(agent.join("sessions"))
}

/// Las conversaciones con movimiento reciente. Las viejas ni se abren.
fn recent_in(folder: &Path) -> HashSet<PathBuf> {
    let (mut found, mut folders) = (HashSet::new(), vec![folder.to_owned()]);
    while let Some(one) = folders.pop() {
        for entry in fs::read_dir(one).into_iter().flatten().flatten() {
            let (path, Ok(meta)) = (entry.path(), entry.metadata()) else { continue };
            if meta.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|end| end == "jsonl") && meta.modified().is_ok_and(|at| at.elapsed().map_or(true, |quiet| quiet < RECENT)) {
                found.insert(path);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn place(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("steerbar-pi-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("--proyecto--")).unwrap();
        folder
    }

    fn add(path: &Path, text: &str) {
        fs::OpenOptions::new().create(true).append(true).open(path).unwrap().write_all(text.as_bytes()).unwrap();
    }

    const HEAD: &str = "{\"type\":\"session\",\"id\":\"s1\",\"cwd\":\"/tmp/juego\"}\n";
    const USER: &str = "{\"type\":\"message\",\"id\":\"u1\",\"timestamp\":\"2026-12-26T01:09:25.143Z\",\"message\":{\"role\":\"user\",\"content\":\"Hola\"}}\n";

    #[test]
    fn lee_solo_lo_que_se_anade_aunque_llegue_a_trozos() {
        let folder = place("trozos");
        let path = folder.join("--proyecto--/1_s1.jsonl");
        add(&path, HEAD);
        let mut tail = Tail::new(path.clone());
        assert!(tail.follow() && !tail.story.is_ready(), "sin mensajes no hay nada que enseñar");
        let (half, other) = USER.split_at(40);
        add(&path, half);
        tail.follow();
        assert!(!tail.story.is_ready());
        add(&path, other);
        tail.follow();
        assert!(tail.story.is_ready());
        assert_eq!(tail.read as usize, HEAD.len() + USER.len());
        assert!(tail.rest.is_empty());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn si_lo_escribe_de_nuevo_empieza_otra_vez() {
        let folder = place("nuevo");
        let path = folder.join("--proyecto--/1_s1.jsonl");
        add(&path, &(HEAD.to_owned() + USER));
        let mut tail = Tail::new(path.clone());
        tail.follow();
        fs::write(&path, HEAD.replace("s1", "s2")).unwrap();
        tail.follow();
        assert_eq!(tail.story.id(), "s2");
        fs::remove_file(&path).unwrap();
        assert!(!tail.follow());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn las_viejas_ni_se_abren() {
        let folder = place("viejas");
        let (old, new) = (folder.join("--proyecto--/viejo.jsonl"), folder.join("--proyecto--/nuevo.jsonl"));
        add(&old, HEAD);
        add(&new, HEAD);
        add(&folder.join("notas.txt"), "no es una conversación");
        File::options().write(true).open(&old).unwrap().set_modified(SystemTime::now() - RECENT * 2).unwrap();
        assert_eq!(recent_in(&folder), HashSet::from([new]));
        fs::remove_dir_all(folder).unwrap();
    }
}
