//! Los modelos actuales de ChatGPT no piden las herramientas de una en una: escriben un programa
//! en JavaScript que las llama. Aquí se saca de ese texto qué va a hacer, para contarlo mientras
//! ocurre. No ejecuta nada, y lo que no sea un dato escrito tal cual se queda en blanco.

use std::cell::Cell;

use serde_json::{Map, Number, Value};

#[derive(Debug, PartialEq)]
pub struct Call {
    pub name: String,
    pub input: Value,
}

/// Las herramientas que llama un programa, en el orden en que aparecen
pub fn calls(source: &str) -> Vec<Call> {
    let source = &source[..source.floor_char_boundary(LONGEST)];
    let (names, work) = (Cell::new(NAMES), Cell::new((source.len() * 64).max(1 << 22)));
    let mut reader = Reader { source, at: 0, depth: 0, names: &names, work: &work };
    let mut found = Vec::new();
    while let Some(c) = reader.peek() {
        if reader.skip_quoted() {
            continue;
        }
        if c.is_alphabetic() || c == '_' || c == '$' {
            if reader.word() == "tools" && reader.eat('.') {
                let name = reader.word().to_owned();
                if !name.is_empty() && reader.eat('(') {
                    let input = Reader { ..reader }.value().unwrap_or_default();
                    found.push(Call { name, input });
                }
            }
        } else {
            reader.next();
        }
    }
    found
}

/// Si nombra `sky`, con lo que maneja el ordenador: `await sky.click({ … })`. También se le puede llamar de otras
/// maneras, como `const { click } = sky`, así que basta con que lo nombre. Lo que escribe en la terminal o en un
/// archivo no es suyo: ahí solo cuenta si lo llama, que `rg sky` no mueve el ratón.
pub fn drives(source: &str) -> bool {
    if !names_sky(source) {
        return false;
    }
    let (names, work) = (Cell::new(NAMES), Cell::new((source.len() * 64).max(1 << 22)));
    let mut reader = Reader { source, at: 0, depth: 0, names: &names, work: &work };
    // Hasta dónde llega lo que le pasa a la terminal
    let mut typed = 0;
    while let Some(c) = reader.peek() {
        let from = reader.at;
        if reader.skip_quoted() {
            let words = &source[from..reader.at];
            let hole = || c == '`' && words.split("${").skip(1).any(names_sky);
            if c != '/' && if from < typed { calls_sky(words) || hole() } else { names_sky(words) } {
                return true;
            }
        } else if c.is_alphabetic() || c == '_' || c == '$' {
            match reader.word() {
                "sky" => return true,
                "tools" if reader.eat('.') && is_typing(reader.word()) && reader.eat('(') => {
                    let mut input = Reader { ..reader };
                    if input.value().is_some() {
                        typed = input.at;
                    }
                }
                _ => {}
            }
        } else {
            reader.next();
        }
    }
    // Lo que no ha dado tiempo a leer
    names_sky(&source[reader.at..])
}

/// Las que escriben en la terminal o en un archivo
pub fn is_typing(tool: &str) -> bool {
    matches!(tool, "exec_command" | "shell_command" | "shell" | "local_shell" | "write_stdin" | "apply_patch" | "update_plan" | "view_image")
}

fn names_sky(text: &str) -> bool {
    let name = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    text.match_indices("sky").any(|(n, sky)| !text[..n].ends_with(name) && !text[n + sky.len()..].starts_with(name))
}

/// `sky.click(`
pub fn calls_sky(text: &str) -> bool {
    text.match_indices("sky.").any(|(n, sky)| {
        let name = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let (before, after) = (&text[..n], &text[n + sky.len()..]);
        after.trim_start_matches(name).starts_with('(') && after.starts_with(name) && !before.ends_with(|c| name(c) || c == '.')
    })
}

/// Datos escritos uno dentro de otro que se siguen como mucho
const DEEP: u8 = 24;
/// Nombres que se siguen como mucho en un programa. Unos llevan a otros: con pocas líneas, los
/// datos escritos enteros llenarían la memoria.
const NAMES: u16 = 1000;
/// Lo que se lee de un programa. Los de verdad ocupan unos pocos KB.
const LONGEST: usize = 1 << 20;

struct Reader<'a> {
    source: &'a str,
    at: usize,
    depth: u8,
    /// Los que quedan por seguir
    names: &'a Cell<u16>,
    /// Las letras que quedan por mirar. Lo que no se entiende se vuelve a leer desde fuera, y uno hecho a
    /// propósito podría no acabar nunca.
    work: &'a Cell<usize>,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.source[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next().filter(|_| self.work.get() > 0)
    }

    fn spend(&self, letters: usize) {
        self.work.set(self.work.get().saturating_sub(letters));
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        self.spend(1);
        Some(c)
    }

    fn eat(&mut self, wanted: char) -> bool {
        self.space();
        let found = self.peek() == Some(wanted);
        if found {
            self.next();
        }
        found
    }

    /// Espacios y comentarios
    fn space(&mut self) {
        loop {
            let rest = self.rest();
            let blank = rest.len() - rest.trim_start().len();
            let rest = &rest[blank..];
            let comment = if rest.starts_with("//") {
                rest.find('\n').unwrap_or(rest.len())
            } else if rest.starts_with("/*") {
                rest.find("*/").map_or(rest.len(), |end| end + 2)
            } else {
                0
            };
            self.at += blank + comment;
            self.spend(blank + comment);
            if blank + comment == 0 {
                return;
            }
        }
    }

    fn word(&mut self) -> &'a str {
        self.space();
        let rest = self.rest();
        let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_' && c != '$').unwrap_or(rest.len());
        self.at += end;
        self.spend(end);
        &rest[..end]
    }

    /// Pasa de largo un texto entre comillas o un comentario
    fn skip_quoted(&mut self) -> bool {
        let from = self.at;
        match self.peek() {
            Some('"' | '\'' | '`') => _ = self.text(),
            Some('/') => self.space(),
            _ => {}
        }
        self.at > from
    }

    fn value(&mut self) -> Option<Value> {
        self.space();
        self.depth += 1;
        let value = match self.peek()? {
            _ if self.depth > DEEP => None,
            '{' => self.object(),
            '[' => self.list(),
            '"' | '\'' | '`' => self.text().map(Value::String),
            c if c == '-' || c.is_ascii_digit() => self.number(),
            _ => match self.word() {
                "true" => Some(Value::Bool(true)),
                "false" => Some(Value::Bool(false)),
                name => self.named(name),
            },
        };
        self.depth -= 1;
        // `"a" + b` o `lista.map(…)` no son un dato escrito tal cual
        self.space();
        value.filter(|_| self.peek().is_none_or(|c| matches!(c, ',' | ';' | ')' | ']' | '}') || c.is_alphabetic()))
    }

    /// El valor que se le dio a un nombre más arriba: `const plan = […]`
    fn named(&self, name: &str) -> Option<Value> {
        if name.is_empty() {
            return None;
        }
        self.names.set(self.names.get().checked_sub(1)?);
        self.peek_work(self.source.len() / 4)?;
        self.source.match_indices(name).find_map(|(at, _)| {
            let before = self.source[..at].trim_end();
            let declared = ["const", "let", "var"].iter().any(|word| before.ends_with(word)) && before.len() < at;
            let mut reader = Reader { at: at + name.len(), ..*self };
            (declared && reader.eat('=')).then(|| reader.value())?
        })
    }

    /// Buscar en todo el programa también cuesta
    fn peek_work(&self, letters: usize) -> Option<()> {
        self.spend(letters);
        (self.work.get() > 0).then_some(())
    }

    fn object(&mut self) -> Option<Value> {
        self.next();
        let mut fields = Map::new();
        while !self.eat('}') {
            let name = match self.peek()? {
                '"' | '\'' => self.text()?,
                _ => self.word().to_owned(),
            };
            if name.is_empty() {
                // `...otro`, que añade lo de otro objeto
                self.skip_expression();
                if self.eat(',') || self.peek()? == '}' {
                    continue;
                }
                return None;
            }
            let value = if self.eat(':') { self.field() } else { self.named(&name) };
            fields.insert(name, value.unwrap_or_default());
            self.eat(',');
        }
        Some(Value::Object(fields))
    }

    fn list(&mut self) -> Option<Value> {
        self.next();
        let mut items = Vec::new();
        while !self.eat(']') {
            let from = self.at;
            items.push(self.field().unwrap_or_default());
            // Se ha acabado, o hay un cierre que no es el suyo: ahí no avanzaría nunca
            if !self.eat(',') && self.at == from {
                return None;
            }
        }
        Some(Value::Array(items))
    }

    /// Un dato dentro de otro. Si no se entiende, sigue detrás de él.
    fn field(&mut self) -> Option<Value> {
        let from = self.at;
        let value = self.value();
        if value.is_none() {
            self.at = from;
            self.skip_expression();
        }
        value
    }

    fn skip_expression(&mut self) {
        let mut open = 0;
        while let Some(c) = self.peek() {
            match c {
                '(' | '[' | '{' => open += 1,
                ')' | ']' | '}' if open == 0 => return,
                ')' | ']' | '}' => open -= 1,
                ',' if open == 0 => return,
                _ => {}
            }
            if !self.skip_quoted() {
                self.next();
            }
        }
    }

    fn number(&mut self) -> Option<Value> {
        let rest = self.rest();
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '.' | '_')).unwrap_or(rest.len());
        self.at += end;
        let text = rest[..end].replace('_', "");
        let whole = text.parse::<i64>().ok().map(Number::from);
        whole.or_else(|| Number::from_f64(text.parse().ok()?)).map(Value::Number)
    }

    /// Un texto entre comillas. En los de comillas invertidas, lo que se calcula queda como «…».
    fn text(&mut self) -> Option<String> {
        let quote = self.next()?;
        let mut out = String::new();
        loop {
            match self.next()? {
                c if c == quote => return Some(out),
                '\\' => out.extend(self.escaped()?),
                '$' if quote == '`' && self.peek() == Some('{') => {
                    self.next();
                    self.skip_block();
                    out.push('…');
                }
                c => out.push(c),
            }
        }
    }

    /// Hasta la llave que cierra, con todo lo que lleve dentro
    fn skip_block(&mut self) {
        self.depth += 1;
        if self.depth > DEEP {
            // Textos dentro de textos sin fin: se deja de leer el programa
            self.at = self.source.len();
        }
        let mut open = 1;
        while open > 0 {
            if self.skip_quoted() {
                continue;
            }
            match self.next() {
                Some('{') => open += 1,
                Some('}') => open -= 1,
                Some(_) => {}
                None => break,
            }
        }
        self.depth -= 1;
    }

    /// Lo que va detrás de una barra invertida. Nada, si solo parte la línea.
    fn escaped(&mut self) -> Option<Option<char>> {
        let code = |text: &str| u32::from_str_radix(text, 16).ok().and_then(char::from_u32);
        Some(match self.next()? {
            'n' => Some('\n'),
            't' => Some('\t'),
            'r' => Some('\r'),
            '0' => Some('\0'),
            '\n' => None,
            'x' => code(self.take(2)?),
            'u' if self.peek() == Some('{') => {
                let digits = self.rest().find('}')?;
                code(&self.take(digits + 1)?[1..digits])
            }
            'u' => self.pair(),
            c => Some(c),
        })
    }

    fn take(&mut self, bytes: usize) -> Option<&'a str> {
        let text = self.source.get(self.at..self.at + bytes)?;
        self.at += bytes;
        Some(text)
    }

    /// `\uXXXX`, que para los emojis va de dos en dos
    fn pair(&mut self) -> Option<char> {
        let mut units = Vec::new();
        loop {
            units.push(u16::from_str_radix(self.take(4)?, 16).ok()?);
            if units.len() == 2 || !(0xD800..0xDC00).contains(&units[0]) || !self.rest().starts_with("\\u") {
                return char::decode_utf16(units).next()?.ok();
            }
            self.take(2)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn one(source: &str) -> Value {
        let mut all = calls(source);
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0).input
    }

    #[test]
    fn saca_lo_que_va_a_hacer_un_programa() {
        let source = r#"// primero, tools.nada("de esto")
const [a, b] = await Promise.allSettled([
  tools.update_plan({ explanation: "Dos pasos", plan: [{ step: 'Mirar «los» archivos', status: "completed" }, { step: `Crear la nota`, status: "in_progress", }] }),
  tools.exec_command({ cmd: "echo \"tools.no_es({})\" && ls -la", workdir: ".", yield_time_ms: 10_000 }),
]);
text(b.value.output);"#;
        let found = calls(source);
        assert_eq!(found.iter().map(|c| &*c.name).collect::<Vec<_>>(), ["update_plan", "exec_command"]);
        assert_eq!(found[0].input["plan"], json!([{ "step": "Mirar «los» archivos", "status": "completed" }, { "step": "Crear la nota", "status": "in_progress" }]));
        assert_eq!(found[1].input, json!({ "cmd": "echo \"tools.no_es({})\" && ls -la", "workdir": ".", "yield_time_ms": 10000 }));
    }

    #[test]
    fn sigue_los_nombres_y_deja_en_blanco_lo_que_se_calcula() {
        assert_eq!(one("const plan = [{step:'Uno',status:'pending'}];\nawait tools.update_plan({plan})"), json!({ "plan": [{ "step": "Uno", "status": "pending" }] }));
        assert_eq!(one("const cmd = 'ls';\nawait tools.exec_command({ cmd: cmd, tty: false })"), json!({ "cmd": "ls", "tty": false }));
        assert_eq!(one("await tools.exec_command({cmd:`cat ${files.map(f => `\"${f}\"`).join(' ')} | wc -l`})"), json!({ "cmd": "cat … | wc -l" }));
        assert_eq!(one("await tools.exec_command({ cmd: base + ' -la', workdir: '/x' })"), json!({ "cmd": null, "workdir": "/x" }));
        assert_eq!(one("await tools.exec_command({ ...options, cmd: 'ls' })"), json!({ "cmd": "ls" }));
        assert_eq!(one("await tools.apply_patch('*** Begin Patch\\n*** Add File: a\\u00f1o.txt\\n+\\ud83d\\udc4b\\x21\\n*** End Patch')"), json!("*** Begin Patch\n*** Add File: año.txt\n+👋!\n*** End Patch"));
        assert_eq!(one("await tools.mcp__github__get_me()"), Value::Null);
    }

    #[test]
    fn sabe_si_maneja_el_ordenador() {
        for source in [
            "await sky.click({})", "const { click } = sky; click()", "sky['click']()", "globalThis.sky?.click()", "(0, sky.click)()",
            "await tools.mcp__node_repl__js({ code: 'const { click } = sky; click()' })",
            "const code = `const { click } = sky`; tools.exec_command({ cmd: 'ls' }); tools.mcp__node_repl__js({ code })",
            "tools['mcp__node_repl__js']({ code: 'sky[\"click\"]()' }); tools.exec_command({ cmd: 'ls' })",
            "tools.exec_command({ cmd: 'ls' }); sky['click']()",
            "tools.exec_command({ cmd: `echo ${await sky['click']()}` })",
            "tools.exec_command({ cmd: 'x', then: sky })",
            "tools.exec_command({ cmd: \"node -e 'sky.click()'\" })",
        ] {
            assert!(drives(source), "{source}");
        }
        for source in [
            "", "whisky.beber()", "skype()", "$sky", "mi_sky.b()",
            "await tools.exec_command({ cmd: 'rg sky src/world' })",
            "await tools.exec_command({ cmd: \"git add assets/sky.png\", workdir: '.' })",
            "await tools.exec_command({ cmd: `rg sky ${dir}` })",
            "await tools.apply_patch('*** Begin Patch\\n*** Update File: sky.rs\\n+let sky = 1;\\n*** End Patch')",
            "// el cielo, sky\nawait tools.exec_command({ cmd: 'ls' })",
        ] {
            assert!(!drives(source), "{source}");
        }
        // Lo que no se llega a leer cuenta entero
        assert!(drives(&("tools.exec_command({ cmd: ".to_owned() + &"[".repeat(1 << 16) + " 'sky'")));
    }

    #[test]
    fn un_parentesis_suelto_en_una_lista_no_lo_deja_dando_vueltas() {
        // La expresión regular lleva uno, y descoloca las cuentas
        let source = r#"tools.exec_command({ cmd: ["bash", name.replace(/[)]/g, "")], tty: true }); tools.view_image({ path: "a.png" })"#;
        assert_eq!(calls(source).iter().map(|c| &*c.name).collect::<Vec<_>>(), ["exec_command", "view_image"]);
    }

    #[test]
    fn unos_nombres_que_apuntan_a_otros_muchas_veces_no_tardan() {
        // Escritos enteros serían dieciséis millones de datos
        let names: String = (0..30).map(|n| format!("const v{n} = [v{0}, v{0}];\n", n + 1)).collect();
        let start = std::time::Instant::now();
        assert_eq!(calls(&(names + "tools.exec_command({ cmd: v0 })")).len(), 1);
        assert!(start.elapsed().as_secs() < 5);
    }

    #[test]
    fn uno_enorme_hecho_a_proposito_no_tarda() {
        let start = std::time::Instant::now();
        let names: String = (0..2000).map(|n| format!("const n{n} = [n{}, x{n} + 1];\n", n + 1)).collect();
        for bad in ["[".repeat(3 << 20), "{a:".repeat(1 << 20), "tools.f(".repeat(400_000), format!("{names}{}", "tools.f({ a: n0, b: (((( });".repeat(20_000)), "`${".repeat(1 << 20)] {
            calls(&bad);
        }
        assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
    }

    #[test]
    fn unos_textos_dentro_de_otros_sin_fin_no_lo_tumban() {
        calls(&"`${".repeat(200_000));
        calls(&format!("tools.exec_command({{ cmd: {}", "[".repeat(200_000)));
    }

    #[test]
    fn un_programa_roto_no_lo_para() {
        for source in ["tools.exec_command({ cmd: \"sin cerrar", "tools.", "tools.x(", "`${", "tools.x({a:[1,2,{b:", "tools.x('\\u12", "const a = a; tools.x(a)", "\\", "tools.x(\"\\", "tools.x({ ...) })", "tools.x({a:1 ) }"] {
            calls(source);
        }
        let deep = format!("tools.x({})", "[".repeat(5000));
        assert_eq!(calls(&deep).len(), 1);
    }
}
