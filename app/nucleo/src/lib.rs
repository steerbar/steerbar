//! Núcleo de Steerbar. Recibe lo que publica el plugin de Claude Code, lo sirve a la interfaz
//! y devuelve las respuestas. Todo ocurre en este ordenador, en 127.0.0.1.

mod addons;
mod agents;
mod canvas;
mod chat;
mod chatgpt;
mod hub;
mod link;
mod log;
mod pictures;
mod plugin;
mod reader;
mod score;
mod terminal;
mod titles;
mod voice;
mod web;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{io, thread};

use serde_json::{Value, json};
use tokio::net::TcpListener;

pub use log::note;
pub use voice::curl;

/// El mismo programa hace también otros papeles, si se lo piden al abrirlo: el dictado, la lectura en voz alta,
/// los avisos de permiso de ChatGPT y desconectarse de todo al desinstalarlo. Devuelve si era eso, y entonces ya
/// ha terminado.
pub fn side_job() -> bool {
    voice::dictate() || reader::read_aloud() || chatgpt::hook::permission() || leave()
}

/// Lo llama el desinstalador: Claude y ChatGPT se quedan como estaban antes de conocer a Steerbar
fn leave() -> bool {
    if std::env::args().nth(1).as_deref() != Some("--quitar") {
        return false;
    }
    for (what, done) in [("Claude", plugin::remove()), ("los permisos de ChatGPT", chatgpt::hook::remove()), ("el plan de ChatGPT", chatgpt::plan::undo())] {
        if let Err(e) = done {
            note(&format!("Al quitar Steerbar, no se ha podido desconectar {what}: {e}"));
        }
    }
    true
}

/// Órdenes para la ventana. Sin ventana (en un navegador) no hay ninguna.
pub type Shell = Box<dyn Fn(Value) -> Result<Value, String> + Send + Sync>;

pub struct Server {
    /// Dirección de la interfaz, con su clave detrás de `#` para que no viaje en ninguna petición
    pub url: String,
    app: Arc<web::App>,
    listener: TcpListener,
}

impl Server {
    /// Reserva un puerto. El plugin no lo sabrá hasta que se llame a [`Server::run`].
    pub async fn open(port: u16, shell: Option<Shell>) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port)).await?;
        let port = listener.local_addr()?.port();
        let hub = Arc::new(hub::Hub::default());
        agents::load(&hub, &link::dir(), shell.is_some());
        let addons = addons::Addons::new(hub.clone(), link::dir());
        let (voice, reader) = (voice::Voice::new(hub.teller()), reader::Reader::new(hub.teller()));
        let app = Arc::new(web::App { hub, addons, voice, reader, canvas: canvas::Canvas::new(token()?), port, plugin_token: token()?, ui_token: token()?, shell, screen: Mutex::default(), scores: Mutex::default(), owners: Mutex::default() });
        let url = format!("http://127.0.0.1:{port}/#{}", app.ui_token);
        Ok(Self { url, app, listener })
    }

    /// Dice si Steerbar se puede cerrar un momento sin dejar a nadie esperando una respuesta
    pub fn idle(&self) -> impl Fn() -> bool + Send + 'static {
        let app = self.app.clone();
        move || app.hub.is_idle() && app.voice.is_idle() && app.reader.is_idle() && !app.canvas.is_open()
    }

    /// Por donde la ventana entrega lo que se ha recortado de la pantalla para el lienzo, como un `.bmp`
    pub fn cuts(&self) -> impl Fn(Vec<u8>) + Send + Sync + 'static {
        let app = self.app.clone();
        move |picture| app.canvas.keep_cut(picture)
    }

    /// Para contar si la tarjeta sale en las capturas de pantalla. Al volver ya va igual lo que pinte detrás un plugin.
    pub fn captured(&self) -> impl Fn(bool) + Send + Sync + 'static {
        let app = self.app.clone();
        move |yes| app.addons.captured(yes)
    }

    /// Atiende hasta que el programa se cierra
    pub async fn run(self) -> io::Result<()> {
        note(&format!("Steerbar {} en marcha, puerto {}, plugin de Claude: {}", env!("CARGO_PKG_VERSION"), self.app.port, plugin::state()));
        link::write(self.app.port, &self.app.plugin_token)?;
        if self.app.hub.follows("claude") {
            tokio::spawn(async {
                if let Err(e) = plugin::renew().await {
                    note(&format!("No se ha podido actualizar el plugin de Claude: {e}"));
                }
            });
        }
        let app = self.app.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(1));
            loop {
                tick.tick().await;
                app.hub.sweep();
                app.screen(|users| users.retain(|(session, _)| app.hub.is_online(session)));
            }
        });
        // Antes de abrir ningún plugin: en el saludo ya se les dice en qué idioma está la tarjeta
        self.app.order(json!({ "action": "preferences" }));
        let app = self.app.clone();
        thread::spawn(move || app.addons.start());
        let app = self.app.clone();
        thread::spawn(move || follow_titles(&app.hub));
        let app = self.app.clone();
        thread::spawn(move || chatgpt::follow(&app.hub, |session, on| app.aside(session, "", on)));
        let app = self.app.clone();
        thread::spawn(move || chat::follow(&app.hub, &chat::CHATGPT));
        let app = self.app.clone();
        thread::spawn(move || chat::follow(&app.hub, &chat::CLAUDE));
        axum::serve(self.listener, web::router(self.app).into_make_service_with_connect_info::<SocketAddr>()).await
    }
}

/// Busca las conversaciones abiertas en terminales, y el nombre de todas con los cambios que tengan
fn follow_titles(hub: &hub::Hub) {
    let mut titles = titles::Titles::default();
    let mut terminals = terminal::Terminals::default();
    if hub.follows("claude") {
        titles.refresh();
        note(&format!("Conversaciones de la app de Claude: {}", titles.known()));
    }
    loop {
        thread::sleep(Duration::from_secs(1));
        if !hub.follows("claude") {
            (titles, terminals) = Default::default();
            continue;
        }
        let open = hub.open_sessions();
        if !open.is_empty() {
            titles.refresh();
        }
        // El que lleva la pestaña de la terminal es el de ahora mismo. El de la app de escritorio manda.
        let cards = terminal::cards();
        terminals.follow(hub, &cards);
        for (session, transcript) in open {
            let shown = cards.iter().find(|card| card.session_id == session).and_then(terminal::Card::title);
            if let Some((title, desktop)) = titles.of(&session, &transcript, shown) {
                hub.rename(&session, &title, desktop);
            }
        }
    }
}

/// Deja de anunciarse al plugin. Hay que llamarla al salir.
pub fn goodbye() {
    link::remove();
    note("Cerrado");
}

/// Carpeta donde Steerbar guarda lo suyo
pub fn data_dir() -> std::path::PathBuf {
    link::dir()
}

fn token() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
