//! Una apariencia son valores, no código: colores, tamaños, letra y fondos. Se comprueban uno a uno
//! antes de que lleguen a la tarjeta. Así una apariencia hecha por otra persona no puede tapar un
//! botón ni esconder el comando de un permiso, y sigue sirviendo cuando la tarjeta cambia por dentro.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::manifest::{Translations, image, inside, lines};

const MAX_FILE: u64 = 128 * 1024;
const MAX_IMAGE: u64 = 2 * 1024 * 1024;

/// Qué clase de valor es y cuánto vale si la apariencia no lo dice
enum Kind {
    /// Un color. Con `@`, el mismo que otro valor
    Color(&'static str),
    /// Un degradado o una imagen de su carpeta
    Paint(&'static str),
    Font(&'static str),
    /// Cuánto, y entre qué dos medidas tiene que estar
    Pixels(f64, f64, f64),
    Number(f64, f64, f64),
}
use Kind::{Color, Font, Number, Paint, Pixels};

const LETTER: &str = "'Segoe UI',system-ui,sans-serif";

/// Todo lo que se puede cambiar. Lo que una apariencia no dice se queda como siempre. La guía de
/// apariencias cuenta qué es cada cosa.
const VALUES: &[(&str, Kind)] = &[
    // Fondos
    ("surface", Color("#090909")),
    ("panel", Color("@surface")),
    ("raised", Color("#1c1c1c")),
    ("button", Color("#2b2b2b")),
    ("edge", Color("#0000")),
    ("rule", Color("#2a2a2a")),
    ("inactive", Color("#1b1b1b")),
    ("select", Color("#383838")),
    ("message", Color("@raised")),
    ("bar", Color("@panel")),
    ("field", Color("@raised")),
    // Letra
    ("primary", Color("#ececec")),
    ("title", Color("@primary")),
    ("secondary", Color("#b4b4b4")),
    ("quiet", Color("#8f8f8f")),
    ("reading", Color("@primary")),
    // Si no se dice, es el color de cada agente
    ("brand", Color("#ffad83")),
    ("brand-text", Color("#1d0d05")),
    // Piezas
    ("allow", Color("#ececec")),
    ("allow-text", Color("#111111")),
    ("tab", Color("@surface")),
    ("tab-text", Color("@brand")),
    ("tab-line", Color("@edge")),
    ("tab-side", Color("@edge")),
    ("count", Color("#0000")),
    ("count-text", Color("@quiet")),
    ("now", Color("#0000")),
    ("now-text", Color("@title")),
    ("send", Color("@select")),
    ("send-text", Color("@primary")),
    ("main", Color("@raised")),
    ("main-text", Color("@primary")),
    ("main-edge", Color("@edge")),
    // Tamaños
    ("corner", Pixels(24.0, 0.0, 28.0)),
    ("tab-corner", Pixels(14.0, 0.0, 18.0)),
    ("rail-corner", Pixels(22.0, 0.0, 23.0)),
    ("control", Pixels(17.0, 0.0, 22.0)),
    ("action", Pixels(9.0, 0.0, 23.0)),
    ("send-corner", Pixels(12.0, 0.0, 17.0)),
    ("send-size", Pixels(34.0, 26.0, 36.0)),
    ("now-corner", Pixels(7.0, 0.0, 14.0)),
    ("code-corner", Pixels(12.0, 0.0, 14.0)),
    ("curve-corner", Pixels(12.0, 0.0, 18.0)),
    ("bar-corner", Pixels(3.0, 0.0, 4.0)),
    ("dot-corner", Pixels(3.0, 0.0, 5.0)),
    ("tab-line-size", Pixels(1.0, 0.0, 3.0)),
    // Letra: familia, cuerpo y grosor
    ("display", Font(LETTER)),
    ("reading-font", Font(LETTER)),
    ("title-size", Pixels(14.0, 13.0, 20.0)),
    ("head-size", Pixels(15.0, 14.0, 21.0)),
    ("phrase-size", Pixels(19.0, 15.0, 21.0)),
    ("task-size", Pixels(15.0, 13.0, 17.0)),
    ("reading-size", Pixels(15.0, 13.0, 18.0)),
    ("title-weight", Number(600.0, 300.0, 800.0)),
    ("title-spacing", Pixels(0.0, -1.0, 1.5)),
    // Dibujo
    ("top", Paint("none")),
    ("top-mask", Paint("none")),
    ("foot", Paint("none")),
    ("foot-mask", Paint("none")),
    ("curve", Paint("none")),
    ("filament", Paint("none")),
    ("used", Paint("none")),
];

/// Lo que se lee, sobre qué se lee (de arriba abajo) y cuánto se tiene que distinguir. Con 4,5 van
/// los permisos, las preguntas y las respuestas.
const LEGIBLE: &[(&str, &[&str], f64)] = &[
    ("title", &["surface"], 4.5),
    ("title", &["panel"], 4.5),
    ("title", &["raised", "surface"], 4.5),
    ("title", &["raised", "panel"], 4.5),
    ("title", &["button", "surface"], 4.5),
    ("title", &["del", "raised", "surface"], 4.5),
    ("title", &["ins", "raised", "surface"], 4.5),
    ("primary", &["surface"], 4.5),
    ("primary", &["panel"], 4.5),
    ("primary", &["raised", "surface"], 4.5),
    ("primary", &["field", "bar"], 4.5),
    ("primary", &["message", "surface"], 4.5),
    ("reading", &["panel"], 4.5),
    ("allow-text", &["allow", "surface"], 4.5),
    ("brand-text", &["brand", "surface"], 4.5),
    ("primary", &["select", "panel"], 3.0),
    ("secondary", &["surface"], 3.0),
    ("secondary", &["panel"], 3.0),
    ("secondary", &["raised", "surface"], 3.0),
    ("secondary", &["bar"], 3.0),
    ("quiet", &["surface"], 3.0),
    ("quiet", &["panel"], 3.0),
    ("quiet", &["inactive"], 3.0),
    ("quiet", &["field", "bar"], 3.0),
    ("brand", &["surface"], 3.0),
    ("brand", &["panel"], 3.0),
    ("tab-text", &["tab"], 3.0),
    ("count-text", &["count", "surface"], 3.0),
    ("now-text", &["now", "surface"], 3.0),
    ("send-text", &["send", "field", "bar"], 3.0),
    ("main-text", &["main", "panel"], 3.0),
];
/// Lo que se quita y lo que se pone en un archivo van sobre estos tonos. La hoja de estilos usa los mismos.
const DEL: Rgba = [229.0, 72.0, 58.0, 0.24];
const INS: Rgba = [47.0, 163.0, 92.0, 0.24];

#[derive(Deserialize)]
struct Raw {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    translations: Translations,
    #[serde(default)]
    values: Map<String, Value>,
    #[serde(default)]
    apps: BTreeMap<String, Map<String, Value>>,
    veil: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Skin {
    pub id: String,
    name: String,
    description: String,
    translations: Translations,
    /// Para todos los agentes, y lo que cambia en cada uno
    values: Map<String, Value>,
    apps: BTreeMap<String, Map<String, Value>>,
    /// Cuánto queda del color de la tarjeta mientras su plugin pinta detrás
    veil: f64,
}

/// La clara viene con Steerbar. Se elige como las de los plugins, y ninguno puede llamarse así.
pub const HOUSE: &str = "steerbar";
pub static LIGHT: LazyLock<Skin> = LazyLock::new(|| {
    let raw = serde_json::from_str(include_str!("clara.json")).expect("clara.json");
    check(raw, Path::new("")).expect("la clara se tiene que leer")
});

pub fn read(folder: &Path, file: &str) -> Result<Skin, String> {
    let path = inside(folder, file)?;
    if fs::metadata(&path).map_err(|_| format!("No encuentro «{file}» en su carpeta"))?.len() > MAX_FILE {
        return Err(format!("«{file}» pesa demasiado"));
    }
    let text = fs::read_to_string(&path).map_err(|_| format!("No puedo leer «{file}»"))?;
    let raw: Raw = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("«{file}» tiene un error en la línea {}: {e}", e.line()))?;
    check(raw, folder).map_err(|why| format!("«{file}»: {why}"))
}

fn check(raw: Raw, folder: &Path) -> Result<Skin, String> {
    if raw.id.is_empty() || raw.id.len() > 32 || !raw.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err("su «id» solo puede llevar minúsculas, números y guiones".into());
    }
    let veil = between("veil", Some(raw.veil.unwrap_or(0.2)), 0.0, 1.0)?;
    let values = translate(&raw.values, folder)?;
    let mut apps = BTreeMap::new();
    for (app, own) in raw.apps.into_iter().take(40) {
        apps.insert(app, translate(&own, folder)?);
    }
    let nobody = Map::new();
    for (app, own) in std::iter::once((None, &nobody)).chain(apps.iter().map(|(app, own)| (Some(app), own))) {
        for (over, under, least) in LEGIBLE {
            let ground: Vec<Rgba> = under.iter().map(|name| color_of(name, own, &values)).collect();
            let got = contrast(color_of(over, own, &values), &ground);
            if got < *least {
                let place = app.map_or(String::new(), |app| format!(" en {app}"));
                let on = match under[0] {
                    "del" => "lo que se quita de un archivo",
                    "ins" => "lo que se pone en un archivo",
                    name => &format!("«{name}»"),
                };
                return Err(format!("no se leería «{over}» sobre {on}{place}: se distinguen {got:.1} y hacen falta {least:.1}"));
            }
        }
    }
    let short = |text: &str, max| text.trim().chars().take(max).collect::<String>();
    Ok(Skin { id: raw.id, name: short(&raw.name, 40), description: short(&raw.description, 200), translations: lines(raw.translations, 200), values, apps, veil })
}

/// De lo que pone el archivo a lo que entiende la hoja de estilos
fn translate(from: &Map<String, Value>, folder: &Path) -> Result<Map<String, Value>, String> {
    let mut all = Map::new();
    for (name, value) in from {
        let Some((_, kind)) = VALUES.iter().find(|(known, _)| known == name) else {
            return Err(format!("no sé qué es «{name}»"));
        };
        let wrong = || format!("«{name}» no vale: {value}");
        let ready = match kind {
            // Escrito siempre igual: lo que aquí se entiende y el navegador no, saldría sin color
            Color(_) => Value::from(css(value.as_str().and_then(parse).ok_or_else(wrong)?)),
            Pixels(_, least, most) | Number(_, least, most) => {
                Value::from(size(kind, between(name, value.as_f64(), *least, *most)?))
            }
            Font(_) => Value::from(value.as_str().filter(|text| is_font(text)).ok_or_else(wrong)?),
            Paint(_) => match value.as_str().ok_or_else(wrong)?.strip_prefix("image:") {
                Some(file) => {
                    image(folder, file, MAX_IMAGE)?;
                    json!({ "image": file })
                }
                None => Value::from(value.as_str().filter(|text| is_paint(text)).ok_or_else(wrong)?),
            },
        };
        all.insert(name.clone(), ready);
    }
    Ok(all)
}

fn between(name: &str, value: Option<f64>, least: f64, most: f64) -> Result<f64, String> {
    value.filter(|n| (least..=most).contains(n)).ok_or_else(|| format!("«{name}» tiene que estar entre {least} y {most}"))
}

impl Skin {
    pub fn images(&self) -> impl Iterator<Item = &str> {
        std::iter::once(&self.values).chain(self.apps.values()).flat_map(Map::values).filter_map(|v| v["image"].as_str())
    }

    /// Para elegirla: su nombre y una muestra de cuatro colores
    pub fn view(&self) -> Value {
        let own = self.apps.get("claude").unwrap_or(&self.values);
        let sample: Vec<String> = ["surface", "raised", "brand", "primary"].iter().map(|name| css(color_of(name, own, &self.values))).collect();
        json!({ "id": self.id, "name": self.name, "description": self.description, "translations": self.translations, "sample": sample })
    }

    /// Entera, para ponérsela
    pub fn full(&self) -> Value {
        let nobody = Map::new();
        let apps: Map<String, Value> = self.apps.iter().map(|(app, own)| (app.clone(), resolved(own, &self.values, self.veil))).collect();
        // Si solo cambia algunos agentes, los demás se quedan como siempre
        let rest = if self.values.is_empty() && !self.apps.is_empty() { Value::Null } else { resolved(&nobody, &self.values, self.veil) };
        json!({ "id": self.id, "rest": rest, "apps": apps })
    }
}

fn size(kind: &Kind, n: f64) -> String {
    format!("{n}{}", if matches!(kind, Pixels(..)) { "px" } else { "" })
}

/// Todos los valores, con lo que dice la apariencia y, si no dice nada, con lo de siempre
fn resolved(own: &Map<String, Value>, base: &Map<String, Value>, veil: f64) -> Value {
    let said = |name: &str| own.get(name).or_else(|| base.get(name)).cloned();
    let mut all: Map<String, Value> = VALUES.iter().map(|(name, kind)| {
        let usual = match kind {
            Color(_) => match source(name, own, base) {
                // El color de cada agente lo sabe la tarjeta
                ("brand", None) => "var(--own)".into(),
                _ => css(color_of(name, own, base)).into(),
            },
            Font(usual) | Paint(usual) => (*usual).into(),
            Pixels(usual, ..) | Number(usual, ..) => size(kind, *usual).into(),
        };
        ((*name).to_owned(), said(name).unwrap_or(usual))
    }).collect();
    let (surface, title) = (color_of("surface", own, base), color_of("title", own, base));
    // El papel son tres trozos que se pisan: la transparencia se le da al conjunto
    all.insert("solid".into(), format!("{:.2}", surface[3]).into());
    // Sobre una tarjeta clara, los colores de aviso se oscurecen para que se sigan leyendo
    all.insert("shade".into(), if light(title) < light(surface) { "45%" } else { "0%" }.into());
    all.insert("veil".into(), format!("{veil:.2}").into());
    Value::Object(all)
}

/// Dónde está dicho un color: su nombre, siguiendo las `@`, y lo que vale si alguien lo ha dicho
fn source<'a>(name: &'a str, own: &Map<String, Value>, base: &Map<String, Value>) -> (&'a str, Option<Rgba>) {
    let mut name = name;
    // Ninguna cadena de `@` es más larga que esto
    for _ in 0..5 {
        if let Some(color) = own.get(name).or_else(|| base.get(name)).and_then(Value::as_str).and_then(parse) {
            return (name, Some(color));
        }
        match VALUES.iter().find(|(known, _)| *known == name) {
            Some((_, Color(other))) if other.starts_with('@') => name = &other[1..],
            _ => break,
        }
    }
    (name, None)
}

fn color_of(name: &str, own: &Map<String, Value>, base: &Map<String, Value>) -> Rgba {
    match name {
        "del" => return DEL,
        "ins" => return INS,
        _ => {}
    }
    let (name, said) = source(name, own, base);
    let usual = || VALUES.iter().find_map(|(known, kind)| match kind {
        Color(usual) if *known == name => parse(usual),
        _ => None,
    });
    said.or_else(usual).unwrap_or([0.0, 0.0, 0.0, 1.0])
}

/* ---------- Letra y fondos ---------- */

fn is_font(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= 200 && text.chars().all(|c| c.is_alphanumeric() || " ,'-".contains(c)) && text.matches('\'').count() % 2 == 0
}

/// Solo degradados. Ni direcciones, ni variables, ni nada que cierre la regla y abra otra.
fn is_paint(text: &str) -> bool {
    const FUNCTIONS: &[&str] = &["linear-gradient", "radial-gradient", "conic-gradient", "repeating-linear-gradient", "repeating-radial-gradient", "repeating-conic-gradient", "rgb", "rgba", "hsl", "hsla"];
    const WORDS: &[&str] = &["none", "transparent", "to", "top", "bottom", "left", "right", "center", "circle", "ellipse", "at", "from", "repeat", "no-repeat", "closest-side", "farthest-side", "closest-corner", "farthest-corner"];
    const UNITS: &[&str] = &["px", "deg", "turn"];
    if text.trim().is_empty() || text.len() > 1500 {
        return false;
    }
    let bytes = text.as_bytes();
    let (mut at, mut open) = (0, 0i32);
    while at < bytes.len() {
        let c = bytes[at];
        let run = |from: usize, fits: fn(u8) -> bool| from + bytes[from..].iter().take_while(|b| fits(**b)).count();
        match c {
            b'#' => {
                let end = run(at + 1, |b| b.is_ascii_hexdigit());
                if !matches!(end - at - 1, 3 | 4 | 6 | 8) {
                    return false;
                }
                at = end;
            }
            b'a'..=b'z' => {
                let end = run(at, |b| b.is_ascii_lowercase() || b == b'-');
                let (word, after_number) = (&text[at..end], at > 0 && bytes[at - 1].is_ascii_digit());
                let known = if bytes.get(end) == Some(&b'(') { FUNCTIONS } else if after_number { UNITS } else { WORDS };
                if !known.contains(&word) {
                    return false;
                }
                at = end;
            }
            b'(' | b')' => {
                open += if c == b'(' { 1 } else { -1 };
                if open < 0 {
                    return false;
                }
                at += 1;
            }
            b'0'..=b'9' | b'.' | b',' | b' ' | b'%' | b'/' | b'-' | b'+' => at += 1,
            _ => return false,
        }
    }
    open == 0
}

/* ---------- Colores ---------- */

type Rgba = [f64; 4];

pub fn is_color(text: &str) -> bool {
    parse(text).is_some()
}

/// `#rgb`, `#rrggbb`, `#rrggbbaa` o `rgb(13 13 15 / .9)`
fn parse(text: &str) -> Option<Rgba> {
    if let Some(hex) = text.strip_prefix('#') {
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let two = |n: usize| u8::from_str_radix(&hex[n * 2..n * 2 + 2], 16).ok().map(f64::from);
        let one = |n: usize| u8::from_str_radix(&hex[n..=n], 16).ok().map(|v| f64::from(v) * 17.0);
        return match hex.len() {
            3 => Some([one(0)?, one(1)?, one(2)?, 1.0]),
            4 => Some([one(0)?, one(1)?, one(2)?, one(3)? / 255.0]),
            6 => Some([two(0)?, two(1)?, two(2)?, 1.0]),
            8 => Some([two(0)?, two(1)?, two(2)?, two(3)? / 255.0]),
            _ => None,
        };
    }
    let inner = text.strip_prefix("rgba(").or_else(|| text.strip_prefix("rgb("))?.strip_suffix(')')?;
    let parts: Vec<f64> = inner.split([' ', ',', '/']).filter(|p| !p.is_empty()).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let fits = matches!(parts.len(), 3 | 4) && parts[..3].iter().all(|v| (0.0..=255.0).contains(v)) && parts.get(3).is_none_or(|a| (0.0..=1.0).contains(a));
    fits.then(|| [parts[0], parts[1], parts[2], parts.get(3).copied().unwrap_or(1.0)])
}

fn css([r, g, b, a]: Rgba) -> String {
    format!("rgb({r:.0} {g:.0} {b:.0} / {a:.2})")
}

/// Cuánta luz da un color, de 0 a 1
fn light([r, g, b, _]: Rgba) -> f64 {
    let part = |v: f64| if v / 255.0 <= 0.04045 { v / 255.0 / 12.92 } else { ((v / 255.0 + 0.055) / 1.055).powf(2.4) };
    0.2126 * part(r) + 0.7152 * part(g) + 0.0722 * part(b)
}

/// Cuánto se distingue una letra de su fondo, de 1 a 21, como lo mide la norma de accesibilidad. El
/// fondo pueden ser varios colores, del de encima al de debajo. Si al final se transparenta, cuenta
/// el peor caso: que detrás de la tarjeta haya blanco o que haya negro.
fn contrast(over: Rgba, ground: &[Rgba]) -> f64 {
    let mix = |top: Rgba, back: Rgba| {
        let part = |n: usize| top[n] * top[3] + back[n] * (1.0 - top[3]);
        [part(0), part(1), part(2), 1.0]
    };
    [[0.0, 0.0, 0.0, 1.0], [255.0, 255.0, 255.0, 1.0]].into_iter().map(|behind| {
        let under = ground.iter().rev().fold(behind, |back, top| mix(*top, back));
        let (a, b) = (light(mix(over, under)), light(under));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }).fold(f64::INFINITY, f64::min)
}

/// Si un color se distingue del negro de la tarjeta de siempre
pub fn is_visible(text: &str) -> bool {
    parse(text).is_some_and(|color| contrast(color, &[[9.0, 9.0, 9.0, 1.0]]) >= 3.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skin(values: Value) -> Result<Skin, String> {
        let raw: Raw = serde_json::from_value(json!({ "id": "prueba", "name": "Prueba", "values": values })).unwrap();
        check(raw, Path::new("no-hay"))
    }

    #[test]
    fn un_color_sale_siempre_escrito_igual() {
        let surface = |color: &str| skin(json!({ "surface": color })).unwrap().values["surface"].clone();
        assert_eq!(surface("rgb(9/9 , 9)"), "rgb(9 9 9 / 1.00)", "así no lo entendería el navegador");
        assert_eq!(surface("#090909"), surface("rgba(9, 9, 9, 1)"));
    }

    fn why(values: Value) -> String {
        skin(values).unwrap_err()
    }

    #[test]
    fn unos_valores_normales_valen() {
        let s = skin(json!({ "surface": "#1c1b19", "primary": "#f6f1e7", "corner": 15, "title-spacing": -0.35, "title-weight": 400, "display": "Georgia,'Times New Roman',serif", "foot": "radial-gradient(circle,#d9c7aa66 .9px,transparent 1.4px) 0 0 / 7px 7px" })).unwrap();
        let all = s.full()["rest"].clone();
        assert_eq!((&all["corner"], &all["title-spacing"], &all["title-weight"]), (&json!("15px"), &json!("-0.35px"), &json!("400")));
        assert_eq!(all["panel"], "rgb(28 27 25 / 1.00)", "lo que no dice sale de lo que sí");
        assert_eq!((&all["control"], &all["used"]), (&json!("17px"), &json!("none")));
        assert_eq!((&all["brand"], &all["tab-text"]), (&json!("var(--own)"), &json!("var(--own)")), "sin decirlo, el color de cada agente");
        assert_eq!((&all["solid"], &all["shade"]), (&json!("1.00"), &json!("0%")));
        assert_eq!(all.as_object().unwrap().len(), VALUES.len() + 3, "va todo, para que la tarjeta no tenga que saber lo de siempre");
        assert_eq!(skin(json!({ "surface": "rgb(13 13 15 / .93)" })).unwrap().full()["rest"]["solid"], "0.93");
    }

    #[test]
    fn dice_cuanto_se_transparenta_si_su_plugin_pinta_detras() {
        let with = |veil: Value| check(serde_json::from_value(json!({ "id": "x", "name": "X", "veil": veil, "apps": { "claude": {} }, "values": { "corner": 9 } })).unwrap(), Path::new("no-hay"));
        let all = with(json!(0.35)).unwrap().full();
        assert_eq!((&all["rest"]["veil"], &all["apps"]["claude"]["veil"]), (&json!("0.35"), &json!("0.35")));
        assert_eq!(skin(json!({})).unwrap().full()["rest"]["veil"], "0.20", "si no lo dice");
        assert!(with(json!(1.5)).unwrap_err().contains("entre 0 y 1"));
    }

    #[test]
    fn la_clara_se_lee_y_oscurece_los_avisos() {
        let all = LIGHT.full();
        assert_eq!((&all["rest"]["shade"], &all["apps"]["claude"]["shade"]), (&json!("45%"), &json!("45%")));
    }

    #[test]
    fn la_hoja_de_estilos_y_esta_lista_hablan_de_lo_mismo() {
        let sheet = include_str!("../../../../interfaz/skins.css");
        for name in VALUES.iter().map(|(name, _)| *name).chain(["solid", "shade", "veil"]) {
            assert!(sheet.contains(&format!("var(--{name})")), "nadie usa «{name}»");
        }
        for ([r, g, b, _], name) in [(DEL, "del"), (INS, "ins")] {
            let tone = format!("--{name}:color-mix(in srgb,#{:02x}{:02x}{:02x} 24%,var(--raised))", r as u8, g as u8, b as u8);
            assert!(sheet.contains(&tone), "falta {tone}");
        }
    }

    #[test]
    fn la_guia_cuenta_todos_los_valores_como_son() {
        let guide = include_str!("../../../../plugins/THEMES.md");
        for (name, kind) in VALUES {
            let row = guide.lines().find(|line| line.starts_with(&format!("| `{name}` |"))).unwrap_or_else(|| panic!("la guía no cuenta «{name}»"));
            let said = match kind {
                Color(_) if *name == "brand" => "| Each agent’s own |".to_string(),
                Color(usual) | Paint(usual) | Font(usual) => format!("| `{usual}` |"),
                Pixels(usual, least, most) | Number(usual, least, most) => format!("| {usual} | {least} and {most} |"),
            };
            assert!(row.contains(&said), "de «{name}» tendría que decir {said}");
        }
    }

    #[test]
    fn las_que_vienen_con_steerbar_valen() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/hyperglass-live");
        let all = super::super::manifest::Manifest::read(&folder).unwrap();
        assert_eq!(all.skins.len(), 2);
        let smoke = all.skins.iter().find(|skin| skin.id == "humo").unwrap();
        assert_eq!(smoke.view()["translations"]["en"]["name"], "HyperGlass · Smoke");
        assert_ne!(smoke.full()["apps"]["claude"]["brand"], smoke.full()["apps"]["chatgpt"]["brand"]);
    }

    #[test]
    fn una_apariencia_solo_para_un_agente_deja_los_demas_como_estan() {
        let raw: Raw = serde_json::from_value(json!({ "id": "x", "name": "X", "apps": { "claude": { "corner": 15 } } })).unwrap();
        let full = check(raw, Path::new("no-hay")).unwrap().full();
        assert_eq!((&full["rest"], &full["apps"]["claude"]["corner"]), (&Value::Null, &json!("15px")));
    }

    #[test]
    fn no_se_cuela_nada_que_no_sea_un_valor() {
        for paint in ["url(https://malo.example/x.png)", "linear-gradient(red,blue)", "linear-gradient(#000,#fff);position:fixed", "var(--algo)", "image-set(#fff)", "linear-gradient(#000,#fff", "#fff)}body{display:none", "element(#a)", "LINEAR-GRADIENT(#000,#fff)", "linear-gradient(#00000,#fff)"] {
            assert!(why(json!({ "top": paint })).contains("no vale"), "{paint}");
        }
        for (name, value) in [("surface", json!("red")), ("surface", json!("#12")), ("surface", json!("rgb(300 0 0)")), ("display", json!("x;color:red")), ("display", json!("url(x)")), ("display", json!("'sin cerrar"))] {
            assert!(why(json!({ name: value })).contains("no vale"), "{value}");
        }
        assert!(why(json!({ "corner": 900 })).contains("entre 0 y 28"));
        assert!(why(json!({ "content": "hola" })).contains("no sé qué es"));
        assert!(why(json!({ "top": "image:../../foto.png" })).contains("carpeta"));
    }

    #[test]
    fn no_se_puede_esconder_lo_que_hay_que_leer() {
        // El comando de un permiso se escribe con «primary» sobre «raised»
        assert!(why(json!({ "raised": "#e8e8e8" })).contains("«title» sobre «raised»"));
        assert!(why(json!({ "raised": "#7a3030", "title": "#ff9d9d" })).contains("se quita de un archivo"), "ni en un cambio");
        assert!(why(json!({ "primary": "#090909" })).contains("no se leería"));
        assert!(why(json!({ "primary": "#ffffff05" })).contains("no se leería"), "tampoco transparente");
        assert!(why(json!({ "surface": "#0909090a" })).contains("no se leería"), "ni quitando el fondo");
        // Una clara vale si la letra también cambia
        assert!(skin(json!({ "surface": "#ffffff", "raised": "#eeeeee", "button": "#dddddd", "inactive": "#e6e6e6", "select": "#dddddd", "primary": "#111111", "secondary": "#444444", "quiet": "#666666", "brand": "#a34a1c", "brand-text": "#ffffff" })).is_ok_and(|s| s.full()["rest"]["shade"] == "45%"));
    }

    #[test]
    fn se_mira_agente_por_agente() {
        let raw: Raw = serde_json::from_value(json!({ "id": "x", "name": "X", "apps": { "claude": { "corner": 15 }, "hermes": { "primary": "#000000" } } })).unwrap();
        assert!(check(raw, Path::new("no-hay")).unwrap_err().contains("en hermes"));
    }

    #[test]
    fn el_contraste_se_mide_como_dice_la_norma() {
        let of = |a, b| (contrast(parse(a).unwrap(), &[parse(b).unwrap()]) * 100.0).round() / 100.0;
        assert_eq!((of("#ffffff", "#000000"), of("#777777", "#ffffff"), of("#fff", "#fff")), (21.0, 4.48, 1.0));
    }
}
