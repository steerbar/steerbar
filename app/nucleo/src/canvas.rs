//! El lienzo: la ventana que se abre al lado de la tarjeta para ver una captura en grande o escribir en una
//! página de un plugin. Aquí se recuerda qué enseña.
//!
//! Tiene su propia clave. Con ella se miran las capturas y se escribe en las páginas, y nada más: lo que hay en
//! una nota puede venir de cualquier parte, y desde esa ventana no se puede aprobar ningún permiso.

use std::sync::{Mutex, MutexGuard};

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Las capturas que se pueden pasar de una a otra, como mucho
const MAX_SHOTS: usize = 500;

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Show {
    /// Las de una conversación, y por cuál se empieza. `app` es su agente, por si la apariencia lo distingue.
    Shots { images: Vec<Shot>, at: usize, #[serde(default)] app: String },
    /// Una página de un plugin. Sin decir cuál, una nueva.
    Page { plugin: String, page: String },
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Shot {
    id: String,
    /// Cuándo se hizo
    #[serde(default)]
    at: f64,
}

#[derive(Default)]
struct Shown {
    /// Cambia cada vez que la tarjeta pide algo, aunque pida lo mismo. Así el lienzo no se confunde con lo que
    /// cuenta él mismo.
    turn: u64,
    show: Option<Show>,
}

pub struct Canvas {
    pub token: String,
    shown: Mutex<Shown>,
    /// Lo último que se ha recortado de la pantalla, hasta que se lo lleva
    cut: Mutex<Option<Bytes>>,
}

impl Canvas {
    pub fn new(token: String) -> Self {
        Self { token, shown: Mutex::default(), cut: Mutex::default() }
    }

    fn lock(&self) -> MutexGuard<'_, Shown> {
        self.shown.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// La tarjeta quiere enseñar eso
    pub fn open(&self, show: Show) -> Result<(), &'static str> {
        if matches!(&show, Show::Shots { images, at, .. } if *at >= images.len() || images.len() > MAX_SHOTS) {
            return Err("Esa captura ya no está");
        }
        let mut shown = self.lock();
        shown.turn += 1;
        shown.show = Some(show);
        Ok(())
    }

    /// El lienzo ha pasado él solo a otra cosa, o se ha cerrado
    pub fn moved(&self, show: Option<Show>) {
        self.lock().show = show;
    }

    pub fn is_open(&self) -> bool {
        self.lock().show.is_some()
    }

    /// Lo que enseña ahora, para la tarjeta y para él
    pub fn news(&self) -> Value {
        let shown = self.lock();
        json!({ "type": "canvas", "turn": shown.turn, "show": shown.show })
    }

    pub fn keep_cut(&self, picture: Vec<u8>) {
        *self.cut.lock().unwrap_or_else(|e| e.into_inner()) = Some(picture.into());
    }

    pub fn take_cut(&self) -> Option<Bytes> {
        self.cut.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(what: Value) -> Show {
        serde_json::from_value(what).unwrap()
    }

    #[test]
    fn se_nota_que_la_tarjeta_pide_otra_vez_lo_mismo_y_no_lo_que_cuenta_el() {
        let canvas = Canvas::new(String::new());
        let page = json!({ "kind": "page", "plugin": "notas", "page": "" });
        assert_eq!(canvas.news(), json!({ "type": "canvas", "turn": 0, "show": null }));
        canvas.open(show(page.clone())).unwrap();
        assert_eq!(canvas.news(), json!({ "type": "canvas", "turn": 1, "show": page }));
        canvas.moved(Some(show(json!({ "kind": "page", "plugin": "notas", "page": "a.md" }))));
        assert_eq!((&canvas.news()["turn"], &canvas.news()["show"]["page"]), (&json!(1), &json!("a.md")));
        canvas.open(show(page)).unwrap();
        assert!(canvas.is_open() && canvas.news()["turn"] == 2);
        canvas.moved(None);
        assert!(!canvas.is_open());
    }

    #[test]
    fn no_se_empieza_por_una_captura_que_no_esta() {
        let canvas = Canvas::new(String::new());
        assert!(canvas.open(show(json!({ "kind": "shots", "images": [], "at": 0 }))).is_err());
        assert!(canvas.open(show(json!({ "kind": "shots", "images": [{ "id": "a" }], "at": 1 }))).is_err());
        assert!(canvas.open(show(json!({ "kind": "shots", "images": [{ "id": "a" }], "at": 0 }))).is_ok());
    }

    #[test]
    fn lo_recortado_se_entrega_una_vez() {
        let canvas = Canvas::new(String::new());
        canvas.keep_cut(vec![1, 2]);
        assert_eq!((canvas.take_cut().as_deref(), canvas.take_cut()), (Some(&[1, 2][..]), None));
    }
}
