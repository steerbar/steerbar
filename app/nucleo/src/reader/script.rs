//! De una respuesta escrita a lo que se dice en voz alta. Lo escrito lleva código, rutas, tablas y marcas que,
//! dichos tal cual, no se entienden.

use intone::strip_markdown;

/// Lo que acaba una frase
const ENDS: [char; 11] = ['.', '!', '?', '…', ':', '。', '！', '？', '؟', '।', '۔'];
/// Con más letras seguidas que estas no es una palabra: es una huella, una clave o algo codificado
const LONGEST: usize = 40;
/// Una hora larga hablando. De ahí en adelante no lo va a oír nadie.
const LIMIT: usize = 60_000;

/// Un párrafo por línea, y cada uno acaba en punto: así se nota dónde termina un título o el punto de una lista.
/// Los bloques de código no se leen.
pub fn speakable(text: &str) -> String {
    let mut out = String::new();
    let mut open = String::new();
    let mut fence: Option<(char, usize)> = None;
    let short: String = text.chars().take(LIMIT).collect();
    for line in short.lines() {
        let line = line.trim_start_matches(|c: char| c == '>' || c.is_whitespace()).trim_end();
        if let Some((mark, count)) = fence {
            if run(line, mark) >= count && line.trim_start_matches(mark).is_empty() {
                fence = None;
            }
            continue;
        }
        fence = ['`', '~'].into_iter().map(|mark| (mark, run(line, mark))).find(|(mark, count)| *count >= 3 && !line[*count..].contains(*mark));
        if fence.is_some() || line.chars().all(|c| "-=*_|:+ \t".contains(c)) {
            // Una línea en blanco, una raya o la de debajo de los títulos de una tabla
            close(&mut open, &mut out);
        } else if let Some(row) = line.strip_prefix('|') {
            close(&mut open, &mut out);
            let cells: Vec<&str> = row.split('|').map(str::trim).filter(|cell| !cell.is_empty()).collect();
            open = cells.join(" | ");
            close(&mut open, &mut out);
        } else if let Some(item) = marked(line) {
            close(&mut open, &mut out);
            open = item;
            // Un título no sigue en la línea de abajo. El punto de una lista, sí.
            if line.starts_with('#') {
                close(&mut open, &mut out);
            }
        } else {
            open.push(' ');
            open.push_str(line);
        }
    }
    close(&mut open, &mut out);
    out
}

/// Cuántas veces seguidas sale al principio
fn run(line: &str, mark: char) -> usize {
    line.chars().take_while(|c| *c == mark).count()
}

/// Un título o un punto de una lista, sin su marca. De los numerados se dice el número.
fn marked(line: &str) -> Option<String> {
    if (1..=6).contains(&run(line, '#')) {
        return line.trim_start_matches('#').strip_prefix(' ').map(|title| title.trim_end_matches(['#', ' ']).to_owned());
    }
    if let Some(item) = line.strip_prefix(['-', '*', '+', '•']).and_then(|rest| rest.strip_prefix(' ')) {
        let item = item.trim_start();
        return Some(["[ ] ", "[x] ", "[X] "].iter().find_map(|box_| item.strip_prefix(box_)).unwrap_or(item).to_owned());
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let item = line[digits..].strip_prefix(['.', ')']).and_then(|rest| rest.strip_prefix(' '))?;
    (1..=3).contains(&digits).then(|| format!("{}: {}", &line[..digits], item.trim_start()))
}

/// Acaba el párrafo que se estaba juntando
fn close(open: &mut String, out: &mut String) {
    let said = prose(&std::mem::take(open));
    if said.chars().any(char::is_alphanumeric) {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&said);
        if !said.ends_with(ENDS) {
            out.push('.');
        }
    }
}

fn prose(text: &str) -> String {
    let mut out = String::new();
    for word in strip_markdown(&plain(text)).split_whitespace() {
        let said = spoken(word);
        let said = said.trim();
        // Una coma va pegada a lo de antes, y no se dice dos veces
        let said = if out.is_empty() || out.ends_with([',', ';', ':', '.', '!', '?', '…']) { said.trim_start_matches([',', ' ']) } else { said };
        if said.is_empty() {
            continue;
        }
        if !out.is_empty() && !said.starts_with([',', '.', ';', ':', '!', '?', '…']) {
            out.push(' ');
        }
        out.push_str(said);
        while let Some(at) = out.find(",.").or_else(|| out.find(",,")).or_else(|| out.find(",;")).or_else(|| out.find(",:")) {
            out.remove(at);
        }
    }
    out.trim_end_matches([',', ';', ' ']).to_owned()
}

/// De los enlaces deja la etiqueta. Quita las notas al pie, las marcas de HTML y las comillas del código.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['[', '<', '`']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if rest.starts_with('`') {
            let count = run(rest, '`');
            let (mark, inside) = rest.split_at(count);
            match inside.find(mark) {
                // Lo de dentro no lleva marcas aunque lo parezca
                Some(end) => {
                    out.push_str(&inside[..end].replace('*', " "));
                    rest = inside[end..].trim_start_matches('`');
                }
                None => rest = inside,
            }
            continue;
        }
        if let Some(inside) = rest.strip_prefix('<') {
            let name: String = inside.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            let known = ["a", "b", "br", "code", "details", "div", "em", "hr", "i", "img", "kbd", "li", "ol", "p", "pre", "s", "span", "strong", "sub", "summary", "sup", "table", "td", "th", "tr", "u", "ul"];
            let end = if inside.starts_with("!--") { inside.find("-->").map(|end| end + 3) } else { inside.find('>').map(|end| end + 1) };
            if let Some(end) = end.filter(|_| inside.starts_with("!--") || known.contains(&name.to_ascii_lowercase().as_str())) {
                out.push(' ');
                rest = &inside[end..];
                continue;
            }
        } else if let Some(end) = closing(rest, '[', ']') {
            let (label, after) = (&rest[1..end], &rest[end + 1..]);
            if let Some(target) = after.starts_with('(').then(|| closing(after, '(', ')')).flatten() {
                if out.ends_with('!') {
                    out.pop();
                }
                out.push_str(&plain(label));
                rest = &after[target + 1..];
                continue;
            }
            if label.starts_with('^') {
                rest = after;
                continue;
            }
        }
        out.push_str(&rest[..1]);
        rest = &rest[1..];
    }
    out + rest
}

/// Dónde se cierra lo que se abre al principio
fn closing(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0;
    text.char_indices().find_map(|(at, c)| {
        depth += i32::from(c == open) - i32::from(c == close);
        (depth == 0).then_some(at)
    })
}

/// Lo que se dice de una palabra: de una dirección, el sitio; de una ruta, el archivo
fn spoken(word: &str) -> String {
    if ["->", "=>", "<-", "→", "⇒", "←", "↔", "—", "–", "-", "·", "•", "|", "/", "\\", "<", ">"].contains(&word) {
        return ",".into();
    }
    // Lo que lleva pegado: de los paréntesis queda la pausa, y las comillas no se oyen
    let edge = |c: char| "()[]{}<>\"'“”‘’«»*_`".contains(c);
    let core = word.trim_start_matches(|c| edge(c) || "¿¡".contains(c)).trim_end_matches(|c| edge(c) || ".,;:!?…".contains(c));
    let Some(at) = word.find(core).filter(|_| !core.is_empty()) else { return word.chars().filter(|c| !edge(*c)).collect() };
    let (head, tail) = (&word[..at], &word[at + core.len()..]);
    let mut out = String::new();
    if head.contains(['(', '[', '—']) {
        out.push_str(", ");
    }
    out.extend(head.chars().filter(|c| "¿¡".contains(*c)));
    let core = core.trim_start_matches(['—', '–', '~', '≈', '#']).trim_end_matches(['—', '–']);
    out.push_str(&named(core));
    if tail.contains([')', ']']) || word.ends_with(['—', '–']) {
        out.push(',');
    }
    out.extend(tail.chars().filter(|c| !edge(*c)));
    out
}

fn named(core: &str) -> String {
    if let Some((_, place)) = core.split_once("://") {
        let host = place.split(['/', '?', '#']).next().unwrap_or(place);
        return host.trim_start_matches("www.").to_owned();
    }
    let core = file(core).unwrap_or(core);
    if core.chars().count() > LONGEST {
        return String::new();
    }
    // `--release` y `presentResult` se dicen como si llevaran espacios
    let core = if core.starts_with('-') && core.contains(char::is_alphabetic) { core.trim_start_matches('-') } else { core };
    let mut out = String::new();
    let mut before = ' ';
    for c in core.chars() {
        match c {
            '_' | '`' | '*' | '{' | '}' | '<' | '>' | '(' | ')' | '[' | ']' | '"' | '\\' | '|' => out.push(' '),
            _ => {
                if c.is_uppercase() && before.is_lowercase() {
                    out.push(' ');
                }
                out.push(c);
            }
        }
        before = c;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ").replace("::", " ")
}

/// El nombre del archivo o de la carpeta, si es una ruta, sin la línea. «y/o» y «24/7» no lo son.
fn file(core: &str) -> Option<&str> {
    let parts: Vec<&str> = core.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
    let last = *parts.last()?;
    let last = last.split(['#', ':']).next().filter(|name| !name.is_empty()).unwrap_or(last);
    let has_end = last.rsplit_once('.').is_some_and(|(name, end)| !name.is_empty() && (1..=8).contains(&end.len()) && end.starts_with(|c: char| c.is_ascii_alphabetic()) && end.chars().all(|c| c.is_ascii_alphanumeric()));
    let rooted = core.starts_with(['/', '\\', '~', '.']) || core.as_bytes().get(1..3).is_some_and(|two| two[0] == b':' && two[1] == b'\\');
    let numbers = parts.iter().all(|part| part.chars().all(|c| c.is_ascii_digit() || ".,%".contains(c)));
    let is_path = match parts.len() {
        // `interfaz/` y `web.rs:42`
        1 => core.contains(['/', '\\']) || has_end && core.contains(':'),
        count => has_end || rooted || count > 3 || core.ends_with(['/', '\\']),
    };
    (is_path && !numbers).then_some(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn de_una_respuesta_se_dice_lo_que_se_entiende() {
        let answer = "## Hecho ✅\n\n\
            He movido el **botón** a la derecha, en [`actividad.js`](interfaz/actividad.js:42),\n\
            y ahora se ve *siempre*.\n\n\
            ```js\nconst no = 'se lee'\n```\n\n\
            - [x] Pruebas pasadas\n\
            - Mira https://www.steer.bar/docs/voz?a=1#b.\n\
            1. Abre `app/nucleo/src/reader/mod.rs:12`\n\
            2. Ejecuta `cargo test --release`\n\n\
            ---\n\n\
            | Archivo | Tamaño |\n|---|--:|\n| uno.js | 3 KB |\n\n\
            > Y ya está";
        let said = [
            "Hecho ✅.",
            "He movido el botón a la derecha, en actividad.js, y ahora se ve siempre.",
            "Pruebas pasadas.",
            "Mira steer.bar.",
            "1: Abre mod.rs.",
            "2: Ejecuta cargo test release.",
            "Archivo, Tamaño.",
            "uno.js, 3 KB.",
            "Y ya está.",
        ];
        assert_eq!(speakable(answer).lines().collect::<Vec<_>>(), said);
    }

    #[test]
    fn lo_que_no_es_para_oir_no_se_dice() {
        for nothing in ["", "   ", "```\ncódigo\n```", "~~~py\na = 1", "---\n***", "<!-- nada -->", "|---|---|", "**", "[](a)"] {
            assert_eq!(speakable(nothing), "", "«{nothing}»");
        }
        // Una valla se cierra con otra igual de larga; lo que hay entre medias es código
        assert_eq!(speakable("````md\n```\nno\n```\n````\nsí"), "sí.");
        assert_eq!(speakable("```uno``` y dos"), "uno y dos.");
        assert_eq!(speakable("La huella es 67bc4bab4f51d418e4252bb4cdacfe4f68e52df6de38977519cc12731d7d869c, y vale"), "La huella es, y vale.");
        assert!(speakable(&"Muy largo. ".repeat(20_000)).len() <= LIMIT + 1);
    }

    #[test]
    fn las_marcas_se_quitan_y_las_pausas_quedan() {
        for (written, said) in [
            ("El botón (que estaba **mal**) ya va", "El botón, que estaba mal, ya va."),
            ("(Ya está.)", "Ya está."),
            ("¿Lo subo? ¡Vale!", "¿Lo subo? ¡Vale!"),
            ("«Permitir» — y listo", "Permitir, y listo."),
            ("a → b", "a, b."),
            ("Hay dos:", "Hay dos:"),
            ("Una nota[^1] al pie", "Una nota al pie."),
            ("![La tarjeta](foto.png) nueva", "La tarjeta nueva."),
            ("[Wiki](https://es.wikipedia.org/wiki/Voz_(sonido)) aquí", "Wiki aquí."),
            ("Primera<br>segunda", "Primera segunda."),
            ("Usa `Vec<String>` o `a * b`", "Usa Vec String o a b."),
            ("si a < b, entonces", "si a, b, entonces."),
            ("Son ~160 MB", "Son 160 MB."),
            ("El `--release` y `present_result` o `presentResult()`", "El release y present result o present Result."),
            ("una lista\nque sigue\nabajo", "una lista que sigue abajo."),
            ("- uno\n  que sigue\n- dos", "uno que sigue.\ndos."),
            ("#hashtag y #42", "hashtag y 42."),
        ] {
            assert_eq!(speakable(written), said, "«{written}»");
        }
    }

    #[test]
    fn solo_las_rutas_se_quedan_en_su_archivo() {
        for (written, said) in [
            ("app/nucleo/src/lib.rs", "lib.rs"),
            ("app/nucleo/src/lib.rs:42", "lib.rs"),
            ("web.rs:42", "web.rs"),
            (r"C:\Users\yo\foto.png", "foto.png"),
            ("~/.steerbar/voz", "voz"),
            ("./arrancar.mjs", "arrancar.mjs"),
            ("interfaz/", "interfaz"),
            ("/ui/read", "read"),
            ("y/o", "y/o"),
            ("24/7", "24/7"),
            ("29/12/2026", "29/12/2026"),
            ("TCP/IP", "TCP/IP"),
            ("1.1.0", "1.1.0"),
            ("10:30", "10:30"),
            ("3,5", "3,5"),
        ] {
            assert_eq!(named(written), said, "«{written}»");
        }
    }
}
