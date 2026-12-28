//! El archivo con el que el plugin encuentra a Steerbar: `~/.steerbar/conexion.json`

use std::path::PathBuf;
use std::{env, fs, io, process};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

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

/// Lo que solo puede contestar quien tiene la clave. El archivo puede ser de un Steerbar que ya no está, y su
/// puerto, de otro programa: antes de mandarle nada, quien se conecta le pide esto. Lleva el puerto para
/// que nadie pueda pasarle la pregunta a otro.
pub fn proof(token: &str, port: u16, nonce: &str) -> String {
    hmac(token.as_bytes(), format!("steerbar:{port}:{nonce}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// HMAC con SHA-256, de la RFC 2104
fn hmac(key: &[u8], text: &[u8]) -> [u8; 32] {
    let mut block = [0; 64];
    if key.len() > block.len() { block[..32].copy_from_slice(&Sha256::digest(key)) } else { block[..key.len()].copy_from_slice(key) }
    let inner = Sha256::new().chain_update(block.map(|b| b ^ 0x36)).chain_update(text).finalize();
    Sha256::new().chain_update(block.map(|b| b ^ 0x5c)).chain_update(inner).finalize().into()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_prueba_es_un_hmac_de_verdad() {
        // Caso 2 de la RFC 4231
        let hex: String = hmac(b"Jefe", b"what do ya want for nothing?").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        assert_ne!(proof("clave", 1, "n"), proof("clave", 2, "n"), "no vale la de otro puerto");
        assert_ne!(proof("clave", 1, "n"), proof("otra", 1, "n"));
    }
}
