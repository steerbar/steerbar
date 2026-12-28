//! El plugin de Claude Code viaja dentro del programa. Se instala, a petición del usuario, en su
//! carpeta de skills, que es donde Claude Code busca los plugins propios.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use std::{env, fs, io};

use crate::link::home;
use crate::note;

macro_rules! files {
    ($($name:literal),*) => { &[$(($name, include_str!(concat!("../../../plugin/", $name)))),*] };
}

const FILES: &[(&str, &str)] = files![".claude-plugin/plugin.json", "hooks/hooks.json", "hooks/pace.js", "hooks/prueba.js", "hooks/register.js", "hooks/util.js"];

/// Se está poniendo al día él solo: no hay nada que pedirle a nadie
static RENEWING: AtomicBool = AtomicBool::new(false);

/// Donde Claude Code guarda lo suyo
pub fn claude_dir() -> PathBuf {
    env::var_os("CLAUDE_CONFIG_DIR").map_or_else(|| home().join(".claude"), PathBuf::from)
}

fn dir() -> PathBuf {
    claude_dir().join("skills").join("steerbar")
}

/// `missing`, `old` (de otra versión de Steerbar, o a medias) u `ok`
pub fn state() -> &'static str {
    let dir = dir();
    let same = FILES.iter().filter(|(name, text)| fs::read_to_string(dir.join(name)).is_ok_and(|t| t == *text)).count();
    match same {
        n if n == FILES.len() => "ok",
        _ if FILES.iter().any(|(name, _)| dir.join(name).exists()) => if RENEWING.load(Ordering::Relaxed) { "ok" } else { "old" },
        _ => "missing",
    }
}

/// Ya se conectó una vez: al cambiar Steerbar de versión, su plugin cambia con él. Claude Code lo
/// recarga en las conversaciones abiertas, así que antes se les da tiempo a contar cómo van.
pub async fn renew() -> io::Result<()> {
    if state() != "old" {
        return Ok(());
    }
    RENEWING.store(true, Ordering::Relaxed);
    tokio::time::sleep(Duration::from_secs(4)).await;
    let done = install();
    RENEWING.store(false, Ordering::Relaxed);
    done.inspect(|()| note("Plugin de Claude actualizado"))
}

pub fn install() -> io::Result<()> {
    for (name, text) in FILES {
        let path = dir().join(name);
        if fs::read_to_string(&path).is_ok_and(|t| t == *text) {
            continue;
        }
        fs::create_dir_all(path.parent().unwrap_or(&path))?;
        fs::write(path, text)?;
    }
    Ok(())
}

/// Quita solo lo que puso; si alguien ha guardado algo más en la carpeta, se queda
pub fn remove() -> io::Result<()> {
    let dir = dir();
    for (name, _) in FILES {
        match fs::remove_file(dir.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    for folder in [dir.join(".claude-plugin"), dir.join("hooks"), dir] {
        let _ = fs::remove_dir(folder);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn se_instala_se_actualiza_y_se_quita_sin_tocar_lo_ajeno() {
        let base = env::temp_dir().join(format!("steerbar-plugin-{}", std::process::id()));
        // Es la única prueba de este módulo que cambia el entorno
        unsafe { env::set_var("CLAUDE_CONFIG_DIR", &base) };
        assert_eq!(state(), "missing");
        install().unwrap();
        assert_eq!(state(), "ok");
        fs::write(dir().join("hooks/util.js"), "// de otra versión").unwrap();
        assert_eq!(state(), "old");
        install().unwrap();
        assert_eq!(state(), "ok");
        fs::write(dir().join("mis-notas.txt"), "mías").unwrap();
        remove().unwrap();
        assert_eq!(state(), "missing");
        assert_eq!(fs::read_dir(dir()).unwrap().count(), 1);
        fs::remove_dir_all(base).unwrap();
    }
}
