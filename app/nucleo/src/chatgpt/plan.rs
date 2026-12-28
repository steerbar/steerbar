//! El plan de ChatGPT. Desde hace unas versiones no lo apunta si no se lo activas en su
//! configuración. Steerbar solo toca ese ajuste, y solo cuando se lo pides.

use std::path::{Path, PathBuf};
use std::{fs, io};

use toml_edit::{DocumentMut, Item, Table, value};

use super::home;
use crate::data_dir;

pub fn is_on() -> bool {
    let config = home().and_then(|home| read(&home).ok()?.parse::<DocumentMut>().ok());
    config.is_some_and(|all| all.get("tools").and_then(|t| t.get("update_plan")?.get("enabled")?.as_bool()) == Some(true))
}

/// Lo ha activado Steerbar, y no la persona por su cuenta
fn ours() -> PathBuf {
    data_dir().join("plan-de-chatgpt")
}

/// Al desinstalar se quita solo si lo puso Steerbar
pub fn undo() -> io::Result<()> {
    if ours().exists() { set(false) } else { Ok(()) }
}

pub fn set(on: bool) -> io::Result<()> {
    let home = home().ok_or_else(|| io::Error::other("no encuentro la carpeta de ChatGPT"))?;
    if on && !is_on() {
        fs::write(ours(), "")?;
    } else if !on {
        let _ = fs::remove_file(ours());
    }
    let config = changed(&read(&home)?, on)?;
    // Si se corta a mitad, ChatGPT se queda con la configuración de antes
    let ready = home.join("config.steerbar.toml");
    fs::write(&ready, config)?;
    fs::rename(ready, home.join("config.toml"))
}

fn read(home: &Path) -> io::Result<String> {
    match fs::read_to_string(home.join("config.toml")) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        text => text,
    }
}

/// El resto se queda como estaba, también los comentarios
fn changed(config: &str, on: bool) -> io::Result<String> {
    let strange = || io::Error::other("el archivo config.toml de ChatGPT tiene algo que no entiendo, y no lo he tocado");
    let mut all: DocumentMut = config.parse().map_err(|_| strange())?;
    if on {
        let mut tools = Table::new();
        tools.set_implicit(true);
        let tools = all.entry("tools").or_insert(Item::Table(tools)).as_table_like_mut().ok_or_else(strange)?;
        let plan = tools.entry("update_plan").or_insert(Item::Table(Table::new())).as_table_like_mut().ok_or_else(strange)?;
        match plan.get_mut("enabled").and_then(Item::as_value_mut) {
            Some(old) => {
                let comment = old.decor().clone();
                *old = true.into();
                *old.decor_mut() = comment;
            }
            None => _ = plan.insert("enabled", value(true)),
        }
    } else if let Some(tools) = all.get_mut("tools").and_then(Item::as_table_like_mut) {
        tools.remove("update_plan");
        if tools.is_empty() {
            all.remove("tools");
        }
    }
    Ok(all.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_cambia_el_plan() {
        let mine = "# mi modelo\nmodel = \"gpt-6.2\"   # el bueno\n\n[projects.\"C:\\\\Juegos\"]\ntrust_level = \"trusted\"\n";
        let on = changed(mine, true).unwrap();
        assert_eq!(on, format!("{mine}\n[tools.update_plan]\nenabled = true\n"));
        assert_eq!(changed(&on, true).unwrap(), on, "activarlo otra vez no añade nada");
        assert_eq!(changed(&on, false).unwrap(), mine, "al quitarlo queda como estaba");

        for (before, after) in [
            ("[tools]\nweb_search = true\n", "[tools]\nweb_search = true\n\n[tools.update_plan]\nenabled = true\n"),
            ("tools = { update_plan = { enabled = false } }\n", "tools = { update_plan = { enabled = true } }\n"),
            ("[tools.update_plan]\nenabled = false # no\n", "[tools.update_plan]\nenabled = true # no\n"),
        ] {
            assert_eq!(changed(before, true).unwrap(), after);
        }
        for strange in ["tools = 3\n", "[tools\n"] {
            assert!(changed(strange, true).is_err(), "{strange}");
        }
    }
}
