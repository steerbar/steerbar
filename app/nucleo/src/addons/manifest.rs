//! `steerbar.json`, lo que un plugin dice de sí mismo. Se comprueba entero antes de enseñarlo: lo
//! ha escrito otra persona, y de aquí salen un programa que abrir y unos textos que leer.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::skin::{self, Skin};

pub const FILE: &str = "steerbar.json";
/// La versión de lo que se hablan la app y los plugins. Un plugin de una posterior no se abre.
pub const API: u32 = 1;
/// Nombres que ya son de alguien o que significan otra cosa dentro de la app
const TAKEN: &[&str] = &["claude", "chatgpt", "codex", "nueva", "ventana", "steerbar"];
const MAX_ICON: u64 = 128 * 1024;
const MAX_FILES: usize = 4000;
const MAX_MANIFEST: u64 = 128 * 1024;
const MAX_FOLDER: u64 = 512 * 1024 * 1024;
const MAX_NAME: usize = 40;
const MAX_LANGUAGES: usize = 100;

pub(super) fn available(id: &str) -> bool {
    let device = matches!(id, "con" | "prn" | "aux" | "nul") || (id.len() == 4 && (id.starts_with("com") || id.starts_with("lpt")) && id.as_bytes()[3].is_ascii_digit());
    is_id(id) && !TAKEN.contains(&id) && !device
}

/// Lo que un plugin o una apariencia dice de sí en otro idioma. La tarjeta pone lo del suyo y, si
/// falta, lo de siempre.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Said {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
}
/// Por su código: `en`, `pt-BR`
pub type Translations = BTreeMap<String, Said>;

#[derive(Clone, Debug, Deserialize)]
struct Raw {
    api: u32,
    id: String,
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    translations: Translations,
    #[serde(default)]
    homepage: String,
    #[serde(default)]
    run: Vec<String>,
    agent: Option<RawAgent>,
    #[serde(default)]
    listens: bool,
    #[serde(default)]
    backdrop: bool,
    pages: Option<RawPages>,
    #[serde(default)]
    skins: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawPages {
    #[serde(default)]
    icon: String,
    #[serde(default)]
    color: String,
}

#[derive(Clone, Debug, Deserialize)]
struct RawAgent {
    #[serde(default)]
    icon: String,
    #[serde(default)]
    color: String,
    #[serde(default)]
    can: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub translations: Translations,
    pub homepage: String,
    /// El programa y lo que se le pasa. Vacío si el plugin solo trae apariencias.
    pub run: Vec<String>,
    pub agent: Option<Agent>,
    /// Quiere saber lo que hacen los demás agentes
    pub listens: bool,
    /// Pinta detrás de la tarjeta mientras lleva puesta una apariencia suya
    pub backdrop: bool,
    /// Tiene páginas: una lista en la tarjeta, y cada una se abre en el lienzo
    pub pages: Option<Pages>,
    pub skins: Vec<Skin>,
}

/// El botón de sus páginas en la barra
#[derive(Clone, Debug)]
pub struct Pages {
    pub icon: String,
    pub color: String,
}

/// Un agente nuevo en la barra
#[derive(Clone, Debug)]
pub struct Agent {
    pub icon: String,
    pub color: String,
    /// `write`, que se le escriba; `new`, que se empiecen conversaciones; `ask`, que pida permisos
    pub can: Vec<String>,
}

impl Manifest {
    pub fn read(folder: &Path) -> Result<Self, String> {
        if fs::metadata(folder.join(FILE)).is_ok_and(|file| file.len() > MAX_MANIFEST) {
            return Err(format!("Su {FILE} pesa demasiado: como mucho, {} KB", MAX_MANIFEST / 1024));
        }
        let text = fs::read_to_string(folder.join(FILE)).map_err(|_| format!("No encuentro su {FILE}"))?;
        // Windows deja a veces una marca al principio que JSON no admite
        let raw: Raw = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("Su {FILE} tiene un error en la línea {}: {e}", e.line()))?;
        Self::check(raw, folder)
    }

    fn check(raw: Raw, folder: &Path) -> Result<Self, String> {
        if raw.api > API {
            return Err("Necesita una versión más nueva de Steerbar".into());
        }
        if !is_id(&raw.id) {
            return Err("Su «id» tiene que llevar entre 2 y 32 letras minúsculas, números o guiones, y empezar por una letra".into());
        }
        if TAKEN.contains(&&*raw.id) {
            return Err(format!("«{}» es un nombre reservado: tiene que usar otro «id»", raw.id));
        }
        if raw.name.trim().is_empty() {
            return Err("Le falta el nombre".into());
        }
        if raw.backdrop && raw.skins.is_empty() {
            return Err("Para pintar detrás de la tarjeta le falta una apariencia, en «skins»".into());
        }
        let runs = raw.agent.is_some() || raw.listens || raw.backdrop || raw.pages.is_some();
        if runs && raw.run.first().is_none_or(|program| program.trim().is_empty()) {
            return Err("Le falta decir qué programa abrir, en «run»".into());
        }
        if raw.agent.is_none() && raw.pages.is_none() && !raw.listens && raw.skins.is_empty() {
            return Err("No trae nada: ni un agente, ni páginas, ni apariencias, ni escucha a los demás".into());
        }
        let pages = raw.pages.map(|p| look(folder, &p.icon, &p.color).map(|()| Pages { icon: p.icon, color: p.color })).transpose()?;
        let agent = raw.agent.map(|a| Agent::check(a, folder)).transpose()?;
        let skins = raw.skins.iter().map(|file| skin::read(folder, file)).collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            id: raw.id,
            name: line(&raw.name, MAX_NAME),
            version: line(&raw.version, 20),
            author: line(&raw.author, 60),
            description: line(&raw.description, 300),
            translations: lines(raw.translations, 300),
            homepage: if raw.homepage.starts_with("https://") { line(&raw.homepage, 200) } else { String::new() },
            run: if runs { raw.run } else { Vec::new() },
            agent,
            listens: raw.listens,
            backdrop: raw.backdrop,
            pages,
            skins,
        })
    }

    /// Los archivos suyos que puede pedir la tarjeta. Ningún otro.
    pub fn shows(&self, name: &str) -> bool {
        let icons = [self.agent.as_ref().map(|a| &a.icon), self.pages.as_ref().map(|p| &p.icon)];
        icons.into_iter().flatten().any(|icon| !icon.is_empty() && icon == name) || self.skins.iter().any(|s| s.images().any(|image| image == name))
    }

    /// Lo que se enseña en el panel de plugins
    pub fn view(&self) -> Value {
        json!({
            "id": self.id, "name": self.name, "version": self.version, "author": self.author, "description": self.description, "translations": self.translations, "homepage": self.homepage,
            "run": self.run.join(" "), "agent": self.agent.as_ref().map(|a| json!({ "icon": a.icon, "color": a.color })), "listens": self.listens,
            "can": self.agent.as_ref().map(|a| &a.can), "skins": self.skins.iter().map(Skin::view).collect::<Vec<_>>(), "backdrop": self.backdrop,
            "pages": self.pages.as_ref().map(|p| json!({ "icon": p.icon, "color": p.color })),
        })
    }
}

impl Agent {
    fn check(raw: RawAgent, folder: &Path) -> Result<Self, String> {
        look(folder, &raw.icon, &raw.color)?;
        if let Some(other) = raw.can.iter().find(|can| !matches!(&***can, "write" | "new" | "ask")) {
            return Err(format!("No sé qué es «{other}» en «can»: puede ser write, new o ask"));
        }
        Ok(Self { icon: raw.icon, color: raw.color, can: raw.can })
    }
}

/// El dibujo y el color con los que sale en la barra. Los dos se pueden dejar sin decir.
fn look(folder: &Path, icon: &str, color: &str) -> Result<(), String> {
    if !icon.is_empty() {
        image(folder, icon, MAX_ICON)?;
    }
    if !color.is_empty() && !skin::is_color(color) {
        return Err(format!("«{color}» no es un color. Se escribe como #c098ff"));
    }
    if !color.is_empty() && !skin::is_visible(color) {
        return Err(format!("Su color, {color}, no se vería sobre la tarjeta: tiene que ser más claro"));
    }
    Ok(())
}

fn is_id(id: &str) -> bool {
    (2..=32).contains(&id.len()) && id.starts_with(|c: char| c.is_ascii_lowercase()) && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Lo ha escrito otra persona: en una línea, y con un tope
fn line(text: &str, max: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// Lo mismo, con el nombre y la descripción de cada idioma
pub fn lines(all: Translations, max: usize) -> Translations {
    let fits = |code: &str| (2..=16).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    all.into_iter().filter(|(code, _)| fits(code)).take(MAX_LANGUAGES).map(|(code, said)| (code, Said { name: line(&said.name, MAX_NAME), description: line(&said.description, max) })).collect()
}

/// Un archivo de dentro de su carpeta, dicho con su nombre. Nada de `..` ni rutas de otro sitio.
pub fn inside(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let path = Path::new(name);
    if name.is_empty() || !path.components().all(|part| matches!(part, Component::Normal(_))) {
        return Err(format!("«{name}» tiene que ser un archivo de su propia carpeta"));
    }
    Ok(folder.join(path))
}

/// De qué tipo es una imagen, por su nombre
pub fn mime(name: &str) -> Option<&'static str> {
    Some(match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => return None,
    })
}

pub fn image(folder: &Path, name: &str, max: u64) -> Result<PathBuf, String> {
    let path = inside(folder, name)?;
    if mime(name).is_none() {
        return Err(format!("«{name}» tiene que ser una imagen svg, png, jpg o webp"));
    }
    match fs::metadata(&path) {
        Ok(m) if m.is_file() && m.len() <= max => Ok(path),
        Ok(_) => Err(format!("«{name}» pesa demasiado: como mucho, {} KB", max / 1024)),
        Err(_) => Err(format!("No encuentro «{name}» en su carpeta")),
    }
}

/// Un archivo de su carpeta
struct Part {
    name: String,
    /// Nada, si es un enlace a otro de la misma carpeta
    path: Option<PathBuf>,
    size: u64,
    changed: u128,
}

fn parts_of(folder: &Path) -> Result<Vec<Part>, String> {
    let (mut parts, mut folders, mut size) = (Vec::new(), vec![folder.to_owned()], 0);
    let unread = |_| "No puedo leer su carpeta".to_owned();
    while let Some(one) = folders.pop() {
        for entry in fs::read_dir(&one).map_err(unread)? {
            let entry = entry.map_err(unread)?;
            let (path, meta) = (entry.path(), entry.metadata().map_err(unread)?);
            let mut name = path.strip_prefix(folder).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            let link = meta.is_symlink();
            if link {
                // Lo que hay al otro lado podría cambiar sin que cambie la carpeta
                let (home, to) = (folder.canonicalize().map_err(unread)?, path.canonicalize().map_err(unread)?);
                let inside = to.strip_prefix(&home).map_err(|_| format!("«{name}» es un enlace a algo de fuera de su carpeta"))?;
                name = format!("{name} -> {}", inside.to_string_lossy());
            } else if meta.is_dir() {
                folders.push(path);
                continue;
            }
            size += if link { 0 } else { meta.len() };
            let changed = meta.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
            parts.push(Part { name, path: (!link).then_some(path), size: meta.len(), changed });
            if parts.len() > MAX_FILES {
                return Err(format!("Su carpeta tiene más de {MAX_FILES} archivos"));
            }
            if size > MAX_FOLDER {
                return Err(format!("Su carpeta pesa demasiado: como mucho, {} MB", MAX_FOLDER >> 20));
            }
        }
    }
    parts.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    Ok(parts)
}

fn hex(hash: Sha256, bytes: usize) -> String {
    hash.finalize().iter().take(bytes).map(|b| format!("{b:02x}")).collect()
}

/// La huella de una carpeta: qué archivos tiene y qué hay dentro de cada uno. Si es otra que cuando la
/// persona encendió el plugin, ya no es lo que dio por bueno.
pub fn print_of(folder: &Path) -> Result<String, String> {
    let mut hash = Sha256::new();
    for part in parts_of(folder)? {
        let mut own = Sha256::new();
        if let Some(path) = &part.path {
            File::open(path).and_then(|mut file| io::copy(&mut file, &mut own)).map_err(|_| format!("No puedo leer «{}»", part.name))?;
        }
        hash.update(part.name);
        hash.update([0]);
        hash.update(own.finalize());
    }
    Ok(format!("2-{}", hex(hash, 16)))
}

/// Cuánto miden y cuándo cambiaron, sin leerlos. Sirve para no leerlos otra vez cada pocos segundos con la lista a
/// la vista; para abrir algo, no: quien cambie un archivo puede dejarle la fecha que tenía. Hasta la 1.0.1, la
/// huella era esta.
pub fn quick_print_of(folder: &Path) -> Result<String, String> {
    let mut hash = Sha256::new();
    parts_of(folder)?.iter().for_each(|part| hash.update(format!("{}\0{}\0{}\n", part.name, part.size, part.changed)));
    Ok(hex(hash, 12))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn folder(name: &str, manifest: Value) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("steerbar-plugin-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(FILE), manifest.to_string()).unwrap();
        dir
    }

    fn basic() -> Value {
        json!({ "api": 1, "id": "eco", "name": "Eco", "run": ["node", "eco.mjs"], "agent": { "color": "#c098ff", "can": ["write"] } })
    }

    fn with(key: &str, value: Value) -> Value {
        let mut all = basic();
        all[key] = value;
        all
    }

    #[test]
    fn uno_bien_hecho_se_entiende() {
        let dir = folder("bien", basic());
        let m = Manifest::read(&dir).unwrap();
        assert_eq!((&*m.id, &*m.name, m.run.len(), m.agent.unwrap().can), ("eco", "Eco", 2, vec!["write".to_owned()]));
        // Así lo guarda a veces el Bloc de notas
        fs::write(dir.join(FILE), format!("\u{feff}{}", basic())).unwrap();
        assert!(Manifest::read(&dir).is_ok());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn puede_decir_lo_suyo_en_otros_idiomas() {
        let dir = folder("idiomas", with("translations", json!({ "en": { "name": "Echo\n  ", "description": "x".repeat(900) }, "pt-BR": { "description": "Eco" }, "<b>": { "name": "no" } })));
        let shown = Manifest::read(&dir).unwrap().view();
        assert_eq!((&shown["name"], &shown["translations"]["en"]["name"]), (&json!("Eco"), &json!("Echo")));
        assert_eq!(shown["translations"]["en"]["description"].as_str().unwrap().len(), 300, "se recorta como la de siempre");
        assert_eq!(shown["translations"]["pt-BR"], json!({ "name": "", "description": "Eco" }), "se puede traducir solo una parte");
        assert_eq!(shown["translations"].as_object().unwrap().len(), 2, "lo que no es un idioma no pasa");
        fs::write(dir.join(FILE), basic().to_string()).unwrap();
        assert_eq!(Manifest::read(&dir).unwrap().view()["translations"], json!({}), "ni hace falta ponerlo");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lo_que_esta_mal_se_dice_sin_abrir_nada() {
        for (change, why) in [
            (with("api", json!(API + 1)), "más nueva"),
            (with("id", json!("claude")), "reservado"),
            (with("id", json!("Mi Plugin")), "minúsculas"),
            (with("id", json!("../fuera")), "minúsculas"),
            (with("name", json!("  ")), "nombre"),
            (with("run", json!([])), "programa"),
            (with("agent", Value::Null), "No trae nada"),
            (with("backdrop", json!(true)), "le falta una apariencia"),
            (with("pages", json!({ "icon": "no-esta.svg" })), "No encuentro"),
            (with("pages", json!({ "color": "#101040" })), "más claro"),
            (with("agent", json!({ "color": "red; background: url(x)" })), "color"),
            (with("agent", json!({ "color": "#101040" })), "más claro"),
            (with("agent", json!({ "icon": "../../secreto.svg" })), "su propia carpeta"),
            (with("agent", json!({ "icon": "C:\\Windows\\x.png" })), "carpeta"),
            (with("agent", json!({ "icon": "programa.exe" })), "imagen"),
            (with("agent", json!({ "icon": "no-esta.svg" })), "No encuentro"),
            (with("agent", json!({ "can": ["mandar"] })), "mandar"),
            (with("name", json!(3)), "error en la línea"),
            (with("translations", json!({ "en": "Echo" })), "error en la línea"),
        ] {
            let dir = folder("mal", change);
            let error = Manifest::read(&dir).unwrap_err();
            assert!(error.contains(why), "esperaba «{why}» y dice «{error}»");
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn la_huella_cambia_si_cambia_cualquier_archivo() {
        let dir = folder("huella", basic());
        fs::create_dir_all(dir.join("dentro")).unwrap();
        fs::write(dir.join("dentro/eco.mjs"), "uno").unwrap();
        let first = print_of(&dir).unwrap();
        assert_eq!(print_of(&dir).unwrap(), first);
        fs::write(dir.join("dentro/eco.mjs"), "otro").unwrap();
        let second = print_of(&dir).unwrap();
        assert_ne!(second, first);
        fs::write(dir.join("nuevo.dll"), "").unwrap();
        assert_ne!(print_of(&dir).unwrap(), second);
        // Otro texto igual de largo, y con la fecha de antes
        let (path, third) = (dir.join("dentro/eco.mjs"), print_of(&dir).unwrap());
        let (quick, date) = (quick_print_of(&dir).unwrap(), fs::metadata(&path).unwrap().modified().unwrap());
        fs::write(&path, "malo").unwrap();
        File::options().write(true).open(&path).unwrap().set_modified(date).unwrap();
        assert_eq!(quick_print_of(&dir).unwrap(), quick);
        assert_ne!(print_of(&dir).unwrap(), third);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn la_tarjeta_solo_puede_pedir_las_imagenes_que_declara() {
        let mut all = basic();
        all["agent"]["icon"] = "icono.svg".into();
        let dir = folder("imagenes", all);
        assert!(Manifest::read(&dir).is_err());
        fs::write(dir.join("icono.svg"), "<svg/>").unwrap();
        let m = Manifest::read(&dir).unwrap();
        assert!(m.shows("icono.svg") && !m.shows(FILE) && !m.shows("../icono.svg") && !m.shows(""));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn puede_traer_solo_paginas_y_entonces_abre_un_programa() {
        let mut all = basic();
        all["agent"] = Value::Null;
        all["pages"] = json!({ "icon": "hoja.svg", "color": "#ffd166" });
        let dir = folder("paginas", all.clone());
        fs::write(dir.join("hoja.svg"), "<svg/>").unwrap();
        let m = Manifest::read(&dir).unwrap();
        assert!(m.agent.is_none() && m.run.len() == 2 && m.shows("hoja.svg"));
        assert_eq!(m.view()["pages"], json!({ "icon": "hoja.svg", "color": "#ffd166" }));
        // Sin nada dentro vale igual, como dicen las guías
        all["pages"] = json!({});
        fs::write(dir.join(FILE), all.to_string()).unwrap();
        assert_eq!(Manifest::read(&dir).unwrap().view()["pages"], json!({ "icon": "", "color": "" }));
        all["run"] = json!([]);
        fs::write(dir.join(FILE), all.to_string()).unwrap();
        assert!(Manifest::read(&dir).unwrap_err().contains("programa"));
        fs::remove_dir_all(dir).unwrap();
    }
}
