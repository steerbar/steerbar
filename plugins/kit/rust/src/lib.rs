//! Para hacer un plugin de Steerbar en Rust.
//!
//! Steerbar abre el programa del plugin y hablan por líneas de JSON. Este kit pone las líneas: aquí
//! se cuenta cada conversación entera las veces que haga falta, y a la app solo le va lo que cambia.
//!
//! ```no_run
//! use serde_json::json;
//! use steerbar_kit::{News, Steerbar};
//!
//! let (mut steerbar, news) = Steerbar::open();
//! steerbar.session("1", json!({ "name": "Arregla el inicio", "status": "busy" }), "Voy a mirarlo.");
//! for one in news {
//!     if let News::Message { session, id, text } = one {
//!         steerbar.result(&session, &id, "delivered", "");
//!         steerbar.session(&session, json!({ "status": "idle" }), &format!("Me has dicho: {text}"));
//!     }
//! }
//! ```

use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::{process, thread};

use base64::prelude::*;
use serde_json::{Map, Value, json};

/// Lo que llega de la app
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// La persona ha escrito a una conversación. Se contesta con [`Steerbar::result`].
    Message { session: String, id: String, text: String },
    /// Quiere empezar una conversación nueva con ese mensaje
    New { id: String, text: String },
    /// Ha contestado a un permiso o a una pregunta. `answer` es `null` si no se le ha podido enseñar.
    Answer { session: String, request: String, answer: Value },
    /// Lo que hacen los demás agentes, para los plugins que escuchan. A cualquiera le llega así también
    /// `{ "type": "language", "language": "en" }` si la persona cambia el idioma de la tarjeta. Y al que pinta
    /// detrás de ella, dónde está: `{ "type": "backdrop", "hwnd": …, "skin": "…", "captured": …, "pieces": […] }`.
    /// Al que tiene páginas, lo que se le pide de una: `{ "type": "page", "ask": 1, "do": "open", "page": "…" }`.
    /// Se contesta con [`Steerbar::page`].
    Heard(Value),
}

impl News {
    fn read(line: &str) -> Option<Self> {
        let news: Value = serde_json::from_str(line).ok()?;
        let of = |name: &str| news[name].as_str().unwrap_or_default().to_owned();
        Some(match news["type"].as_str()? {
            "hello" => return None,
            "message" => Self::Message { session: of("session"), id: of("id"), text: of("text") },
            "new" => Self::New { id: of("id"), text: of("text") },
            "answer" => Self::Answer { session: of("session"), request: of("request"), answer: news["answer"].clone() },
            _ => Self::Heard(news),
        })
    }
}

/// Apunta el idioma nuevo, si la noticia es esa
fn follow(language: &Mutex<String>, news: &News) {
    let News::Heard(news) = news else { return };
    if news["type"] == "language" {
        *language.lock().unwrap_or_else(PoisonError::into_inner) = news["language"].as_str().unwrap_or_default().to_owned();
    }
}

#[derive(Default)]
struct Told {
    set: Map<String, Value>,
    said: String,
}

pub struct Steerbar {
    /// Donde el plugin puede guardar lo suyo. Su propia carpeta no se toca: si cambia, Steerbar
    /// lo para hasta que la persona lo dé por bueno.
    pub data: PathBuf,
    language: Arc<Mutex<String>>,
    told: HashMap<String, Told>,
    listed: Value,
    out: Box<dyn Write + Send>,
}

impl Steerbar {
    /// Espera el saludo de la app y se queda escuchándola. Cuando ella se cierra, el programa termina.
    pub fn open() -> (Self, Receiver<News>) {
        let mut hello = String::new();
        if io::stdin().read_line(&mut hello).is_ok_and(|read| read == 0) {
            process::exit(0);
        }
        let hello: Value = serde_json::from_str(&hello).unwrap_or_default();
        let (send, news) = channel();
        let steerbar = Self::to(io::stdout(), &hello);
        let language = steerbar.language.clone();
        thread::spawn(move || {
            for line in io::stdin().lock().lines().map_while(Result::ok) {
                if let Some(news) = News::read(&line) {
                    follow(&language, &news);
                    let _ = send.send(news);
                }
            }
            process::exit(0);
        });
        (steerbar, news)
    }

    fn to(out: impl Write + Send + 'static, hello: &Value) -> Self {
        let of = |name: &str| hello[name].as_str().unwrap_or_default().to_owned();
        Self { data: of("data").into(), language: Arc::new(Mutex::new(of("language"))), told: HashMap::new(), listed: Value::Null, out: Box::new(out) }
    }

    /// En qué idioma está la tarjeta: `es`, `en`… Es siempre el de ahora: si la persona lo cambia, llega
    /// además una [`News::Heard`]. Lo que ya se haya contado sigue como estaba hasta que se vuelva a contar.
    pub fn language(&self) -> String {
        self.language.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn tell(&mut self, news: &Value) {
        // Si la app ya no está, no queda nadie para quien trabajar
        if writeln!(self.out, "{news}").and_then(|()| self.out.flush()).is_err() {
            process::exit(0);
        }
    }

    /// Cuenta cómo está una conversación. `said` es lo último que ha escrito el agente, entero; vacío
    /// si no ha escrito nada nuevo. Repetir lo mismo no cuesta nada: solo sale lo que ha cambiado.
    pub fn session(&mut self, id: &str, state: Value, said: &str) {
        let Value::Object(mut set) = state else { return };
        let fresh = !self.told.contains_key(id);
        let told = self.told.entry(id.to_owned()).or_default();
        // El núcleo olvida el texto al cambiar de turno. Dos respuestas iguales en turnos
        // distintos también se tienen que oír dos veces.
        if let Some(turn) = set.get("turn")
            && told.set.get("turn").map(|old| &old["id"]) != Some(&turn["id"]) {
            told.said.clear();
        }
        set.retain(|name, value| told.set.get(name) != Some(value));
        let talks = !said.is_empty() && told.said != said;
        if !fresh && set.is_empty() && !talks {
            return;
        }
        let mut news = json!({ "type": "session", "id": id, "set": set });
        if talks {
            news["said"] = said.into();
            said.clone_into(&mut told.said);
        }
        told.set.extend(set);
        self.tell(&news);
    }

    /// Esa conversación se ha cerrado
    pub fn bye(&mut self, id: &str) {
        if self.told.remove(id).is_some() {
            self.tell(&json!({ "type": "bye", "id": id }));
        }
    }

    /// Cierra las que no estén en la lista
    pub fn only(&mut self, open: &HashSet<String>) {
        let gone: Vec<String> = self.told.keys().filter(|id| !open.contains(*id)).cloned().collect();
        gone.iter().for_each(|id| self.bye(id));
    }

    /// Pide un permiso o hace una pregunta. La respuesta llega como [`News::Answer`].
    pub fn ask(&mut self, session: &str, id: &str, request: Value) {
        self.tell(&json!({ "type": "ask", "session": session, "id": id, "request": request }));
    }

    /// Eso ya está resuelto. `here`: si se ha hecho caso a lo contestado en Steerbar.
    pub fn closed(&mut self, id: &str, here: bool) {
        self.tell(&json!({ "type": "closed", "id": id, "by": if here { "steerbar" } else { "app" } }));
    }

    /// Enseña una captura. `mime` es `image/png`, `image/jpeg`…, y `tool`, la herramienta que la ha hecho.
    pub fn image(&mut self, session: &str, id: &str, mime: &str, tool: &str, bytes: &[u8]) {
        self.tell(&json!({ "type": "image", "session": session, "id": id, "mime": mime, "tool": tool, "data": BASE64_STANDARD.encode(bytes) }));
    }

    /// Lo gastado de la cuenta: `[{ "kind": "five_hour", "percentUsed": 40, "resetsAt": "2027-01-01T10:00:00Z" }]`.
    /// `kind` puede ser también `seven_day`.
    pub fn usage(&mut self, limits: Value) {
        self.tell(&json!({ "type": "usage", "limits": limits }));
    }

    /// Si ya se ve lo que se pinta detrás de la tarjeta, y si sale en las capturas: tiene que ser lo que diga
    /// `captured`. Se contesta así a cada línea `backdrop`; si no, a los dos segundos la tarjeta deja de transparentar.
    pub fn backdrop(&mut self, ready: bool, captured: bool) {
        self.tell(&json!({ "type": "backdrop", "ready": ready, "captured": captured }));
    }

    /// Las páginas que tiene, para la lista de la tarjeta y en ese orden: `[{ "id": "compra.md", "title": "Compra",
    /// "note": "Pan, leche", "at": 1767100000000, "version": "…" }]`. `new` es lo que pone en el botón de empezar
    /// otra; vacío, no lo hay. `folder` es donde están, si son archivos. Repetir lo mismo no cuesta nada.
    pub fn pages(&mut self, new: &str, folder: &str, pages: Value) {
        let news = json!({ "type": "pages", "new": new, "folder": folder, "pages": pages });
        if self.listed != news {
            self.tell(&news);
            self.listed = news;
        }
    }

    /// Contesta a una línea `page`; `ask` es el suyo. Hay que contestarlas todas, aunque sea con `json!({})`. Lo que
    /// lleva cada respuesta está en la guía. Si no ha podido ser, el porqué: se lee tal cual.
    pub fn page(&mut self, ask: &Value, answer: Result<Value, String>) {
        let mut news = json!({ "type": "page", "ask": ask });
        match answer {
            Ok(Value::Object(answer)) => news.as_object_mut().expect("es un objeto").extend(answer),
            Ok(_) => {}
            Err(why) => news["error"] = why.into(),
        }
        self.tell(&news);
    }

    /// Cómo ha acabado un mensaje: `delivered` si le ha llegado o `refused`, con el porqué
    pub fn result(&mut self, session: &str, id: &str, status: &str, reason: &str) {
        self.tell(&json!({ "type": "result", "session": session, "id": id, "status": status, "reason": reason }));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Clone, Default)]
    struct Paper(Arc<Mutex<Vec<u8>>>);

    impl Write for Paper {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Paper {
        fn take(&self) -> Vec<Value> {
            let bytes = std::mem::take(&mut *self.0.lock().unwrap());
            String::from_utf8(bytes).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
        }
    }

    #[test]
    fn solo_sale_lo_que_cambia() {
        let paper = Paper::default();
        let mut steerbar = Steerbar::to(paper.clone(), &Value::Null);
        steerbar.session("1", json!({ "name": "Una", "status": "busy" }), "Hola");
        steerbar.session("1", json!({ "name": "Una", "status": "busy" }), "Hola");
        steerbar.session("1", json!({ "name": "Una", "status": "idle" }), "");
        assert_eq!(paper.take(), [
            json!({ "type": "session", "id": "1", "set": { "name": "Una", "status": "busy" }, "said": "Hola" }),
            json!({ "type": "session", "id": "1", "set": { "status": "idle" } }),
        ]);
    }

    #[test]
    fn una_respuesta_igual_en_otro_turno_tambien_llega() {
        let paper = Paper::default();
        let mut app = Steerbar::to(paper.clone(), &Value::Null);
        for id in ["a", "a", "b"] {
            app.session("1", json!({"turn":{"id":id}}), "Listo");
        }
        let lines = paper.take();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1]["said"], "Listo");
    }

    #[test]
    fn se_despide_una_vez_de_las_que_ya_no_estan() {
        let paper = Paper::default();
        let mut steerbar = Steerbar::to(paper.clone(), &Value::Null);
        steerbar.session("1", json!({}), "");
        steerbar.session("2", json!({}), "");
        paper.take();
        let open = HashSet::from(["2".to_owned()]);
        steerbar.only(&open);
        steerbar.only(&open);
        assert_eq!(paper.take(), [json!({ "type": "bye", "id": "1" })]);
    }

    #[test]
    fn las_capturas_el_uso_y_el_fondo_van_como_los_espera_la_app() {
        let paper = Paper::default();
        let mut steerbar = Steerbar::to(paper.clone(), &Value::Null);
        steerbar.image("1", "i1", "image/png", "Captura", b"hola");
        steerbar.usage(json!([{ "kind": "five_hour", "percentUsed": 40 }]));
        steerbar.backdrop(true, false);
        assert_eq!(paper.take(), [
            json!({ "type": "image", "session": "1", "id": "i1", "mime": "image/png", "tool": "Captura", "data": "aG9sYQ==" }),
            json!({ "type": "usage", "limits": [{ "kind": "five_hour", "percentUsed": 40 }] }),
            json!({ "type": "backdrop", "ready": true, "captured": false }),
        ]);
    }

    #[test]
    fn las_paginas_van_como_las_espera_la_app_y_la_lista_solo_si_cambia() {
        let paper = Paper::default();
        let mut steerbar = Steerbar::to(paper.clone(), &Value::Null);
        for title in ["Compra", "Compra", "Cena"] {
            steerbar.pages("Nueva", "C:\\Notas", json!([{ "id": "a.md", "title": title }]));
        }
        assert_eq!(paper.take().iter().map(|one| one["pages"][0]["title"].clone()).collect::<Vec<_>>(), ["Compra", "Cena"]);
        let Some(News::Heard(news)) = News::read(r#"{"type":"page","ask":7,"do":"open","page":"a.md"}"#) else { panic!("le llega") };
        steerbar.page(&news["ask"], Ok(json!({ "page": { "id": "a.md", "text": "Pan" } })));
        steerbar.page(&news["ask"], Ok(Value::Null));
        steerbar.page(&news["ask"], Err("No está".into()));
        assert_eq!(paper.take(), [
            json!({ "type": "page", "ask": 7, "page": { "id": "a.md", "text": "Pan" } }),
            json!({ "type": "page", "ask": 7 }),
            json!({ "type": "page", "ask": 7, "error": "No está" }),
        ]);
    }

    #[test]
    fn sabe_en_que_idioma_esta_la_tarjeta_aunque_cambie() {
        let steerbar = Steerbar::to(Paper::default(), &json!({ "type": "hello", "api": 1, "language": "es", "data": "datos" }));
        assert_eq!((steerbar.language(), &steerbar.data), ("es".to_owned(), &PathBuf::from("datos")));
        for (line, now) in [(r#"{"type":"now","sessions":[]}"#, "es"), (r#"{"type":"language","language":"en"}"#, "en")] {
            let news = News::read(line).unwrap();
            follow(&steerbar.language, &news);
            assert_eq!(steerbar.language(), now);
            assert!(matches!(news, News::Heard(_)), "y además le llega");
        }
    }

    #[test]
    fn entiende_lo_que_le_llega() {
        assert_eq!(News::read(r#"{"type":"message","session":"1","id":"m","text":"hola"}"#), Some(News::Message { session: "1".into(), id: "m".into(), text: "hola".into() }));
        assert_eq!(News::read(r#"{"type":"hello","api":1}"#), None);
        assert_eq!(News::read("roto"), None);
        assert!(matches!(News::read(r#"{"type":"now","sessions":[]}"#), Some(News::Heard(_))));
    }
}
