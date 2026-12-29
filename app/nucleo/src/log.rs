//! `~/.steerbar/registro.txt`: lo justo para averiguar qué ha fallado. Nunca se apuntan mensajes,
//! comandos, nombres de proyecto ni claves.

use std::io::{self, Write};
use std::path::Path;
use std::sync::Mutex;
use std::{fs, process};

use time::OffsetDateTime;
use time::macros::format_description;

use crate::link::dir;

const MAX: u64 = if cfg!(test) { 16 * 1024 } else { 512 * 1024 };

/// Threads write one at a time
static TURN: Mutex<()> = Mutex::new(());

/// Apunta una línea con la hora
pub fn note(text: &str) {
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    let now = now.format(format_description!("[year]-[month]-[day] [hour]:[minute]:[second]")).unwrap_or_default();
    // Whole and in one go: that way it doesn't mix with what another process writes either, such as the
    // dictation one
    let line = format!("{now} {}\n", text.replace("\r\n", " ").replace('\n', " "));
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let _ = fs::create_dir_all(dir());
    let path = dir().join("registro.txt");
    if is_full(&path) {
        let _ = start_another(&path);
    }
    let _ = add(&path, line.as_bytes());
}

fn is_full(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.len() > MAX)
}

fn add(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::OpenOptions::new().append(true).create(true).open(path)?.write_all(bytes)
}

/// The full file is kept and a new one is started. If another process got there first, the file being moved is
/// the one it has just started: that one doesn't replace the full file, and its contents go back into the log.
fn start_another(path: &Path) -> io::Result<()> {
    let taken = dir().join(format!("registro.{}.tmp", process::id()));
    fs::rename(path, &taken)?;
    if is_full(&taken) {
        return fs::rename(taken, dir().join("registro-anterior.txt"));
    }
    add(path, &fs::read(&taken)?)?;
    fs::remove_file(taken)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::process::{Command, Stdio};
    use std::{env, thread};

    use super::*;

    /// Dictation is another process and writes to the same file. Here that process is this same test, launched
    /// again.
    #[test]
    fn every_line_stays_whole_when_several_write_at_once() {
        const WHO: &str = "STEERBAR_PRUEBA_REGISTRO";
        if let Ok(who) = env::var(WHO) {
            return thread::scope(|all| {
                for thread in 0..4 {
                    let who = &who;
                    all.spawn(move || (100..130).for_each(|n| note(&format!("{who}{thread}{n} {}\nfin", "x".repeat(40)))));
                }
            });
        }
        for round in 0..6 {
            let dir = env::temp_dir().join(format!("steerbar-registro-{}-{round}", std::process::id()));
            let open = |who| Command::new(env::current_exe().unwrap()).args(["--exact", "log::tests::every_line_stays_whole_when_several_write_at_once"]).env(WHO, who).env("STEERBAR_DIR", &dir).stdout(Stdio::null()).spawn().unwrap();
            for mut one in ["a", "b", "c"].map(open) {
                assert!(one.wait().unwrap().success());
            }
            // Together they fill it once: nothing is lost when the file is switched either
            let text = ["registro-anterior.txt", "registro.txt"].map(|name| fs::read_to_string(dir.join(name)).unwrap()).concat();
            let whole: HashSet<&str> = text.lines().filter(|line| line.len() == 70 && line.ends_with("x fin")).collect();
            assert_eq!((text.lines().count(), whole.len()), (360, 360), "round {round}");
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
            fs::remove_dir_all(dir).unwrap();
        }
    }
}
