//! El archivo con el que el plugin encuentra a Steerbar: `~/.steerbar/conexion.json`

use std::path::PathBuf;
use std::{env, fs, io, process};

use serde_json::{Value, json};

pub fn home() -> PathBuf {
    env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")).unwrap_or_default().into()
}

pub fn dir() -> PathBuf {
    env::var_os("STEERBAR_DIR").map_or_else(|| home().join(".steerbar"), PathBuf::from)
}

fn path() -> PathBuf {
    dir().join("conexion.json")
}

pub fn write(port: u16, token: &str) -> io::Result<()> {
    fs::create_dir_all(dir())?;
    let draft = dir().join(format!("conexion.{}.tmp", process::id()));
    let body = json!({ "port": port, "token": token, "pid": process::id() }).to_string();
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    io::Write::write_all(&mut options.open(&draft)?, body.as_bytes())?;
    fs::rename(draft, path())
}

/// Cómo llegar a Steerbar, si está abierto
#[derive(serde::Deserialize)]
pub struct Link {
    pub port: u16,
    pub token: String,
}

pub fn read() -> Option<Link> {
    serde_json::from_str(&fs::read_to_string(path()).ok()?).ok()
}

/// Lo borra al salir, salvo que ya sea de otro Steerbar que se haya abierto después
pub fn remove() {
    let ours = fs::read_to_string(path())
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .is_some_and(|v| v["pid"] == process::id());
    if ours {
        let _ = fs::remove_file(path());
    }
}
