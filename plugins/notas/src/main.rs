//! Notas para Steerbar. Cada una es un archivo de texto en la carpeta de Documentos, que se puede abrir con cualquier
//! otro programa. Quien enseña la lista y deja escribir es Steerbar; esto guarda, busca y no pierde nada.

mod shelf;
mod system;
mod words;

use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use shelf::Shelf;
use steerbar_kit::{News, Steerbar};

/// Cada cuánto se mira si otro programa ha cambiado algo
const LOOK: Duration = Duration::from_secs(2);

fn main() {
    let (mut steerbar, news) = Steerbar::open();
    let mut shelf = Shelf::new(steerbar.data.clone(), system::documents());
    loop {
        shelf.spanish = steerbar.language().starts_with("es");
        let list = shelf.list();
        steerbar.pages(if shelf.spanish { "Nueva nota" } else { "New note" }, &list.folder, list.pages);
        match news.recv_timeout(LOOK) {
            Ok(News::Heard(news)) if news["type"] == "page" => {
                let answer = shelf.answer(&news);
                steerbar.page(&news["ask"], answer);
            }
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
