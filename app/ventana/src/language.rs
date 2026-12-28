//! La bandeja ya se ve antes de que la tarjeta pida sus ajustes.
use serde_json::Value;
use std::{collections::HashMap, fs, sync::LazyLock};

pub type Labels = HashMap<String, String>;
static MENUS: LazyLock<HashMap<String, Labels>> = LazyLock::new(|| {
    serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/tray.json"))).unwrap()
});

// Windows distingue los idiomas de la interfaz del formato regional y del teclado.
#[cfg(windows)]
fn preferred() -> Vec<String> {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut count, mut length) = (0, 0);
    // Windows da primero el tamaño en unidades UTF-16, incluidos los ceros entre idiomas.
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, std::ptr::null_mut(), &mut length) == 0 || length == 0 {
            return vec![];
        }
        let mut buffer = vec![0u16; length as usize];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buffer.as_mut_ptr(), &mut length) == 0 {
            return vec![];
        }
        buffer.split(|c| *c == 0).take_while(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

#[cfg(not(windows))]
fn preferred() -> Vec<String> { vec![] }

fn resolve(tags: &[String]) -> &'static str {
    for tag in tags {
        let mut part = tag.as_str();
        loop {
            if let Some(code) = MENUS.keys().find(|code| code.eq_ignore_ascii_case(part)) { return code; }
            let Some((base, _)) = part.rsplit_once('-') else { break };
            part = base;
        }
    }
    "en"
}

pub fn system() -> &'static str {
    static SYSTEM: LazyLock<&str> = LazyLock::new(|| resolve(&preferred()));
    *SYSTEM
}

/// En cuál está la tarjeta: el que ha elegido la persona o, si es automático, el de Windows
pub fn chosen(prefs: &Value, system: &'static str) -> &'static str {
    prefs["language"].as_str().and_then(|code| MENUS.get_key_value(code)).map_or(system, |(code, _)| code)
}

pub fn labels(prefs: &Value, system: &'static str) -> &'static Labels {
    &MENUS[chosen(prefs, system)]
}

pub fn startup() -> &'static Labels {
    let path = steerbar_nucleo::data_dir().join("preferencias.json");
    let prefs = fs::read(path).ok().and_then(|s| serde_json::from_slice(&s).ok()).unwrap_or_default();
    labels(&prefs, system())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn variantes_y_orden_de_windows() {
        assert_eq!(resolve(&["es-MX".into(), "en-US".into()]), "es");
        assert_eq!(resolve(&["zz-ZZ".into(), "ES-es".into()]), "es");
        assert_eq!(resolve(&["zz".into()]), "en");
        assert_eq!(resolve(&[]), "en");
    }

    #[test]
    fn la_eleccion_manual_manda() {
        assert_eq!(labels(&json!({"language":"en"}), "es")["common.hide"], "Hide");
        assert_eq!(chosen(&json!({"language":"en"}), "es"), "en");
        for prefs in [Value::Null, json!({}), json!({"language":"auto"}), json!({"language":"zz"})] {
            assert_eq!(labels(&prefs, "es")["common.hide"], "Ocultar");
            assert_eq!([chosen(&prefs, "es"), chosen(&prefs, "en")], ["es", "en"]);
        }
    }

    #[test]
    #[cfg(windows)]
    fn windows_da_al_menos_un_idioma() {
        assert!(!preferred().is_empty());
        assert!(MENUS.contains_key(system()));
    }
}
