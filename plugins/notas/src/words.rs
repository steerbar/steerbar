//! Lo que se saca del texto de una nota: su título, sus primeras palabras y cómo se llama su archivo.

/// Lo que se cuenta de lo que dice, detrás del título
const NOTE: usize = 160;
/// Lo que puede medir el nombre de un archivo
const NAME: usize = 70;

/// Su título y sus primeras palabras, sin los signos que les dan forma
pub fn gist(text: &str) -> (String, String) {
    let mut lines = body(text).lines().map(plain).filter(|line| !line.is_empty());
    let title = lines.next().unwrap_or_default();
    let mut note = String::new();
    for line in lines {
        if !note.is_empty() {
            note += " · ";
        }
        note += &line;
        if note.len() > NOTE {
            break;
        }
    }
    (title, note)
}

/// No dice nada: ni una palabra ni una imagen
pub fn is_blank(text: &str) -> bool {
    text.lines().all(|line| plain(line).is_empty() && !line.contains("![") && !is_only_signs(line.trim()))
}

/// Sin lo que otros programas guardan delante, entre dos líneas de guiones
fn body(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("---\n") else { return text };
    rest.find("\n---\n").map_or(text, |end| &rest[end + 5..])
}

/// Una raya, el principio de un trozo de código o el subrayado de un título
fn is_only_signs(line: &str) -> bool {
    line.len() > 2 && line.chars().all(|c| "-=*_`~|:+ ".contains(c))
}

/// Una línea, tal como se lee
fn plain(line: &str) -> String {
    let mut rest = line.trim();
    if is_only_signs(rest) || rest.starts_with("```") || rest.starts_with("~~~") {
        return String::new();
    }
    while let Some(inside) = rest.strip_prefix('>') {
        rest = inside.trim_start();
    }
    let after = |sign: &str| rest.strip_prefix(sign).filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace)).map(str::trim_start);
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (hashes, number) = ("#".repeat(rest.bytes().take_while(|b| *b == b'#').count().clamp(1, 6)), &rest[..digits]);
    if let Some(title) = after(&hashes) {
        rest = title;
    } else if let Some(item) = ["-", "*", "+"].into_iter().find_map(after).or_else(|| after(&format!("{number}.")).or_else(|| after(&format!("{number})"))).filter(|_| digits > 0)) {
        rest = ["[ ]", "[x]", "[X]"].into_iter().find_map(|sign| item.strip_prefix(sign)).map_or(item, str::trim_start);
    }
    said(&rest.chars().collect::<Vec<_>>())
}

/// Quita las marcas de la letra, y deja de los enlaces lo que se lee
fn said(all: &[char]) -> String {
    let (mut out, mut at) = (String::new(), 0);
    let word = |at: Option<usize>| at.and_then(|at| all.get(at)).is_some_and(|c| c.is_alphanumeric());
    while at < all.len() {
        let (c, next) = (all[at], all.get(at + 1).copied().unwrap_or_default());
        match c {
            '\\' if next.is_ascii_punctuation() => {
                out.push(next);
                at += 1;
            }
            '!' if next == '[' && link(all, at + 1).is_some() => at = link(all, at + 1).map_or(at, |(_, end)| end),
            '[' => match link(all, at) {
                Some((label, end)) => {
                    out += &said(label);
                    at = end;
                }
                None => out.push(c),
            },
            '`' => {}
            '*' | '~' | '=' if next == c => at += 1,
            // Dentro de una palabra, como en `mi_archivo` o en 2*3, no es una marca
            '*' | '_' if word(at.checked_sub(1)) != word(Some(at + 1)) => {}
            _ => out.push(c),
        }
        at += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Un `[enlace](a dónde)` que empieza en `at`: lo que se lee y dónde acaba
fn link(all: &[char], at: usize) -> Option<(&[char], usize)> {
    let end = |from: usize, open: char, close: char| {
        let mut deep = 0;
        all.iter().enumerate().skip(from).find_map(|(n, c)| {
            deep += i32::from(*c == open) - i32::from(*c == close);
            (deep == 0).then_some(n)
        })
    };
    let label = end(at, '[', ']')?;
    let target = end(all.get(label + 1).filter(|c| **c == '(').map(|_| label + 1)?, '(', ')')?;
    Some((&all[at + 1..label], target))
}

/// Cómo se puede llamar el archivo de una nota con ese título. `none`, si no tiene.
pub fn file_name(title: &str, none: &str) -> String {
    let clean: String = title.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let mut name = String::new();
    for word in clean.split_whitespace() {
        if !name.is_empty() && name.chars().count() + word.chars().count() >= NAME {
            break;
        }
        name = format!("{name} {word}").trim_start().chars().take(NAME).collect();
    }
    // Windows se come los puntos del final, y uno delante lo escondería en otros sistemas
    let name = name.trim_matches(['.', ' ', '~', '$']);
    match name {
        "" => none.to_owned(),
        _ if is_reserved(name) => format!("{name}_"),
        _ => name.to_owned(),
    }
}

/// Los nombres que Windows se guarda para él, lleven lo que lleven detrás de un punto
pub fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered = |kind: &str| stem.strip_prefix(kind).is_some_and(|rest| rest.chars().count() == 1 && rest.chars().all(|c| c.is_ascii_digit() || "¹²³".contains(c)));
    ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str()) || numbered("COM") || numbered("LPT")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_titulo_es_la_primera_linea_que_dice_algo_y_lo_demas_sus_primeras_palabras() {
        let of = |text: &str| gist(text);
        assert_eq!(of("# Compra\n\n- pan\n- [ ] **leche** ~~entera~~\n1. y ==esto==\n> cita"), ("Compra".into(), "pan · leche entera · y esto · cita".into()));
        assert_eq!(of("\n---\n![](a.png)\nSin *título* y con [enlace](https://a.b/(c)) `x`"), ("Sin título y con enlace x".into(), String::new()));
        assert_eq!(of("Título\n=====\n\n```js\nconst a\n```"), ("Título".into(), "const a".into()));
        assert_eq!(of("---\ntags: [a]\n---\nDespués"), ("Después".into(), String::new()));
        assert_eq!(of("mi_archivo_bueno 2*3*4 \\*así\\* [no] #esto -no"), ("mi_archivo_bueno 2*3*4 *así* [no] #esto -no".into(), String::new()));
        assert_eq!(of("").0, "");
        assert!(gist(&format!("a\n{}", "una línea larga\n".repeat(500))).1.len() < 200);
    }

    #[test]
    fn una_nota_sin_nada_se_nota() {
        for text in ["", "# \n", "\n\n- \n- [ ] \n> \n1. \n"] {
            assert!(is_blank(text), "{text:?}");
        }
        for text in ["# a", "![](a.png)", "---", "- 😀"] {
            assert!(!is_blank(text), "{text:?}");
        }
    }

    #[test]
    fn el_archivo_se_llama_como_deja_windows() {
        let name = |title: &str| file_name(title, "Nota");
        assert_eq!(name("Compra: pan / leche?"), "Compra pan leche");
        assert_eq!((name("  ... "), name("Fin."), name(".oculta")), ("Nota".into(), "Fin".into(), "oculta".into()));
        assert_eq!((name("con"), name("COM1.algo"), name("comida")), ("con_".into(), "COM1.algo_".into(), "comida".into()));
        assert_eq!(name("a\tb\u{7}c"), "a b c");
        let long = name(&"palabra ".repeat(40));
        assert!(long.chars().count() <= NAME && long.ends_with("palabra"), "{long}");
        assert_eq!(name(&"ñ".repeat(300)).chars().count(), NAME);
    }
}
