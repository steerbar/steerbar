//! Las páginas de un plugin: la lista que se ve en la tarjeta, y lo que el lienzo le va pidiendo de cada una. Qué
//! es una página y dónde se guarda lo decide él. Lo que va y viene es su texto, en Markdown.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::session::cut;
use crate::pictures::is_picture;

/// Las que se enseñan, como mucho
const MAX_PAGES: usize = 1000;
/// Lo que puede medir el texto de una y, ya en letras, cada imagen: tiene que caber en una línea cuando él la
/// devuelva
const MAX_TEXT: usize = 2 * 1024 * 1024;
const MAX_PICTURE: usize = 7 * 1024 * 1024;

/// Lo que el lienzo le pide, y le llega tal cual
#[derive(Deserialize, Serialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Order {
    Open { page: String },
    /// Sin decir cuál, es una nueva. `version` es la que él dio la última vez, para que vea si ha cambiado mientras.
    Save { page: String, text: String, #[serde(default)] version: String },
    /// Ya no se está escribiendo en ella
    Close { page: String },
    Delete { page: String },
    /// Le deja una imagen. Contesta con cómo hay que nombrarla en el texto.
    Attach { page: String, mime: String, data: String },
    /// Pide una de las que nombra el texto
    Picture { page: String, src: String },
}

impl Order {
    pub fn fits(&self) -> bool {
        let short = |text: &str| text.len() <= 1000 && !text.contains(char::is_control);
        match self {
            Self::Open { page } | Self::Close { page } | Self::Delete { page } => !page.is_empty() && short(page),
            Self::Save { page, text, version } => short(page) && text.len() <= MAX_TEXT && short(version),
            Self::Attach { page, mime, data } => short(page) && is_picture(mime) && !data.is_empty() && data.len() <= MAX_PICTURE,
            Self::Picture { page, src } => short(page) && !src.is_empty() && short(src),
        }
    }
}

/// Su lista, con lo que la tarjeta enseña de cada una. `new` es lo que pone en el botón de empezar otra: sin
/// él, no se puede. `folder` es donde las guarda, si son archivos.
pub fn list(id: &str, news: &Map<String, Value>) -> Value {
    let text = |of: Option<&Value>, max: usize| cut(of.and_then(Value::as_str).unwrap_or_default().trim(), max);
    let pages: Vec<Value> = news.get("pages").and_then(Value::as_array).into_iter().flatten().filter_map(|page| {
        let id = page["id"].as_str().filter(|id| !id.is_empty() && id.len() <= 1000 && !id.contains(char::is_control))?;
        Some(json!({ "id": id, "title": text(page.get("title"), 120), "note": text(page.get("note"), 160), "at": page["at"].as_f64().unwrap_or_default() as i64, "version": text(page.get("version"), 200) }))
    }).take(MAX_PAGES).collect();
    let folder = news.get("folder").and_then(Value::as_str).unwrap_or_default();
    json!({ "type": "pages", "plugin": id, "new": text(news.get("new"), 40), "folder": folder, "pages": pages })
}

/// Lo que contesta: cómo ha quedado la página, cómo se llama la imagen, o por qué no ha podido ser
pub fn answer(news: &Map<String, Value>) -> Result<Value, String> {
    if let Some(why) = news.get("error").and_then(Value::as_str) {
        return Err(cut(why, 300));
    }
    let kept = ["page", "src", "mime", "data", "notice"];
    Ok(kept.into_iter().filter_map(|name| Some((name.to_owned(), news.get(name)?.clone()))).collect::<Map<_, _>>().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn de_su_lista_solo_queda_lo_que_se_entiende() {
        let news = json!({ "type": "pages", "new": " Nueva nota ", "folder": "C:\\Notas", "de-mas": 1, "pages": [
            { "id": "a.md", "title": "Compra", "note": "Pan", "at": 5.7, "version": "v1", "otra": true },
            { "id": "" }, { "title": "sin nombre" }, "nada", { "id": "b\nc" }, { "id": "b.md", "title": "x".repeat(500) },
        ] });
        let all = list("notas", news.as_object().unwrap());
        assert_eq!((&all["plugin"], &all["new"], &all["folder"]), (&json!("notas"), &json!("Nueva nota"), &json!("C:\\Notas")));
        assert_eq!(all["pages"][0], json!({ "id": "a.md", "title": "Compra", "note": "Pan", "at": 5, "version": "v1" }));
        assert_eq!((all["pages"].as_array().unwrap().len(), all["pages"][1]["title"].as_str().unwrap().chars().count()), (2, 121));
        assert_eq!(list("notas", &Map::new())["pages"], json!([]));
    }

    #[test]
    fn lo_que_le_llega_es_lo_que_se_le_ha_pedido() {
        let order: Order = serde_json::from_value(json!({ "do": "save", "page": "", "text": "Hola", "plugin": "notas" })).unwrap();
        assert!(order.fits());
        assert_eq!(serde_json::to_value(order).unwrap(), json!({ "do": "save", "page": "", "text": "Hola", "version": "" }));
        for bad in [json!({ "do": "open", "page": "" }), json!({ "do": "picture", "page": "a", "src": "" }), json!({ "do": "save", "page": "a\u{0}", "text": "" }), json!({ "do": "attach", "page": "a", "mime": "text/html", "data": "aG9sYQ==" })] {
            assert!(!serde_json::from_value::<Order>(bad).unwrap().fits());
        }
        assert!(serde_json::from_value::<Order>(json!({ "do": "format", "page": "a" })).is_err());
    }
}
