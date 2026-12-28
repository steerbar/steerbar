//! `~/.steerbar/registro.txt`: lo justo para averiguar qué ha fallado. Nunca se apuntan mensajes,
//! comandos, nombres de proyecto ni claves.

use std::fs;
use std::io::Write;

use time::OffsetDateTime;
use time::macros::format_description;

use crate::link::dir;

const MAX: u64 = 512 * 1024;

/// Apunta una línea con la hora
pub fn note(text: &str) {
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    let now = now.format(format_description!("[year]-[month]-[day] [hour]:[minute]:[second]")).unwrap_or_default();
    let _ = fs::create_dir_all(dir());
    let path = dir().join("registro.txt");
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX) {
        let _ = fs::rename(&path, dir().join("registro-anterior.txt"));
    }
    if let Ok(mut file) = fs::OpenOptions::new().append(true).create(true).open(path) {
        let _ = writeln!(file, "{now} {text}");
    }
}
