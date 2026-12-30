//! Servidor local. Solo escucha en 127.0.0.1 y cada parte tiene su propia clave:
//!
//! - la del plugin se guarda en el disco, porque Claude Code tiene que leerla, y solo sirve
//!   para publicar y para esperar respuestas;
//! - la de la interfaz vive en memoria. Es la única que puede aprobar permisos, así un
//!   programa que lance el propio agente no puede aprobarse nada a sí mismo;
//! - la del lienzo también vive en memoria. Solo sirve para mirar capturas y escribir en las páginas de los
//!   plugins.

use std::collections::BTreeSet;
use std::convert::Infallible;
use std::fs;
use std::net::SocketAddr;
use std::path::{Component, Path as FilePath, Prefix};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use bytes::Bytes;
use futures_util::stream;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tokio::sync::broadcast::error::RecvError;

use crate::addons::{self, Addons};
use crate::canvas::{Canvas, Show};
use crate::hub::{Hub, TextPart};
use crate::link::{self, dir};
use crate::reader::{self, Reader};
use crate::score::Scores;
use crate::voice::{self, Voice};
use crate::{Shell, agents, chatgpt, note, pictures, plugin, terminal};

pub struct App {
    pub hub: Arc<Hub>,
    pub addons: Arc<Addons>,
    pub voice: Arc<Voice>,
    pub reader: Arc<Reader>,
    pub canvas: Canvas,
    pub port: u16,
    pub plugin_token: String,
    pub ui_token: String,
    pub shell: Option<Shell>,
    /// Quién está usando la pantalla ahora mismo: sesión y llamada
    pub screen: Mutex<Users>,
    pub scores: Mutex<Scores>,
    pub owners: Mutex<terminal::Owners>,
}

type Users = BTreeSet<(String, String)>;

impl App {
    /// Cambia quién usa la pantalla y le dice a la ventana si tiene que apartarse. El cerrojo se
    /// suelta al final para que dos cambios a la vez no le lleguen del revés.
    pub fn screen(&self, change: impl FnOnce(&mut Users)) {
        let mut users = self.screen.lock().unwrap_or_else(|e| e.into_inner());
        let before = !users.is_empty();
        change(&mut users);
        if users.is_empty() == before
            && let Some(shell) = &self.shell
        {
            let _ = shell(json!({ "action": "aside", "on": !before }));
        }
    }

    pub fn aside(&self, session: &str, call: &str, on: bool) {
        let one = (session.to_owned(), call.to_owned());
        self.screen(|users| _ = if on { users.insert(one) } else { users.remove(&one) });
    }

    /// Le pide algo a la ventana, si la hay. Al contestar a `preferences` dice en qué idioma está la tarjeta,
    /// y eso lo tienen que saber los plugins y el lienzo.
    pub fn order(&self, order: Value) -> Option<Result<Value, String>> {
        let done = self.shell.as_ref()?(order);
        if let Some(language) = done.as_ref().ok().and_then(|reply| reply["language"].as_str())
            && self.addons.set_language(language)
        {
            self.hub.teller()(json!({ "type": "language", "language": language }));
        }
        Some(done)
    }

    /// Enseña algo en el lienzo, y abre su ventana si no lo está. Sin ventanas, dice en qué dirección verlo.
    fn show(&self, show: Show) -> Result<Value, String> {
        self.canvas.open(show)?;
        self.hub.teller()(self.canvas.news());
        let url = format!("http://127.0.0.1:{}/lienzo.html#{}", self.port, self.canvas.token);
        let done = self.order(json!({ "action": "canvas", "do": "open", "url": url }));
        // Si no se ha podido abrir, no enseña nada: contarlo como abierto dejaría esperando a las versiones nuevas
        if matches!(done, Some(Err(_))) {
            self.shown(None);
        }
        done.unwrap_or_else(|| Ok(json!({ "url": url })))
    }

    fn shown(&self, show: Option<Show>) {
        self.canvas.moved(show);
        self.hub.teller()(self.canvas.news());
    }
}

type Shared = State<Arc<App>>;

const MAX_BODY: usize = 8 * 1024 * 1024;

pub fn router(app: Arc<App>) -> Router {
    let plugin = Router::new()
        .route("/state", post(plugin_state))
        .route("/known", post(plugin_known))
        .route("/inbox", post(plugin_inbox))
        .route("/result", post(plugin_result))
        .route("/image", post(plugin_image))
        .route("/aside", post(plugin_aside))
        .route("/bye", post(plugin_bye))
        .route_layer(middleware::from_fn_with_state(app.clone(), only_followed))
        // These two also work for ChatGPT's permissions
        .route("/request", post(plugin_request))
        .route("/request/close", post(plugin_close))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(app.clone(), only_plugin));
    let ui = Router::new()
        .route("/events", get(ui_events))
        .route("/answer", post(ui_answer))
        .route("/send", post(ui_send))
        .route("/new", post(ui_new))
        .route("/score", post(ui_score))
        .route("/forget", post(ui_forget))
        .route("/shell", post(ui_shell))
        .route("/voice", post(ui_voice))
        .route("/read", post(ui_read))
        .route("/agent", post(ui_agent))
        .route("/plugin", post(ui_plugin))
        .route("/tabs", post(ui_tabs))
        .route("/image/{id}", get(ui_image))
        .route("/addons", post(ui_addons))
        .route("/addon/{id}/{*file}", get(ui_addon_image))
        .route("/canvas", post(ui_canvas))
        .layer(middleware::from_fn_with_state(app.clone(), only_ui));
    let canvas = Router::new()
        .route("/events", get(canvas_events))
        .route("/moved", post(canvas_moved))
        .route("/shell", post(canvas_shell))
        .route("/link", post(canvas_link))
        .route("/cut", post(canvas_cut))
        .route("/page", post(canvas_page))
        .route("/picture", post(canvas_picture))
        .route("/attach", post(canvas_attach))
        .route("/image/{id}", get(ui_image))
        .route("/addon/{id}/{*file}", get(ui_addon_image))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(app.clone(), only_canvas));
    Router::new()
        .nest("/plugin", plugin)
        .nest("/ui", ui)
        .nest("/canvas", canvas)
        .route("/hola", post(hello).layer(DefaultBodyLimit::max(1024)))
        .route("/", get(home))
        .route("/{file}", get(|Path(file): Path<String>| async move { page(&file).await }))
        .layer(middleware::from_fn_with_state(app.clone(), only_local))
        .with_state(app)
}

/* ---------- Quién puede entrar ---------- */

/// Rechaza lo que venga de una página web aunque apunte a este puerto
async fn only_local(State(app): Shared, request: Request, next: Next) -> Response {
    let own = [format!("127.0.0.1:{}", app.port), format!("localhost:{}", app.port)];
    let headers = request.headers();
    let text = |name| headers.get(name).and_then(|v| v.to_str().ok());
    let host_ok = text(header::HOST).is_some_and(|h| own.iter().any(|o| o == h));
    let origin_ok = !headers.contains_key(header::ORIGIN)
        || text(header::ORIGIN).and_then(|o| o.strip_prefix("http://")).is_some_and(|o| own.iter().any(|x| x == o));
    if !host_ok || !origin_ok {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(request).await;
    let out = response.headers_mut();
    out.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    out.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    out.insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
    response
}

async fn only_plugin(State(app): Shared, request: Request, next: Next) -> Response {
    guard(&app.plugin_token, request, next).await
}

/// With Claude turned off, a plugin still loaded in an open conversation reports nothing: it is cut off without
/// being read
async fn only_followed(State(app): Shared, request: Request, next: Next) -> Response {
    if app.hub.follows("claude") { next.run(request).await } else { StatusCode::FORBIDDEN.into_response() }
}

async fn only_ui(State(app): Shared, request: Request, next: Next) -> Response {
    guard(&app.ui_token, request, next).await
}

async fn only_canvas(State(app): Shared, request: Request, next: Next) -> Response {
    guard(&app.canvas.token, request, next).await
}

async fn guard(token: &str, request: Request, next: Next) -> Response {
    if bearer(request.headers()).is_some_and(|t| same(t, token)) {
        next.run(request).await
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")
}

/// Compara sin que el tiempo delate cuántos caracteres coinciden
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |x, (a, b)| x | (a ^ b)) == 0
}

#[derive(Deserialize)]
struct Greeting {
    nonce: String,
}

/// Aún sin clave: quien llega comprueba con esto que habla con Steerbar, y entonces manda la suya
async fn hello(State(app): Shared, Json(g): Json<Greeting>) -> Response {
    if !(16..=128).contains(&g.nonce.len()) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    Json(json!({ "proof": link::proof(&app.plugin_token, app.port, &g.nonce) })).into_response()
}

/* ---------- Plugin ---------- */

type Caller = ConnectInfo<SocketAddr>;

impl App {
    /// La clave del plugin la puede leer cualquier programa tuyo, también uno que abra el agente. Por eso cada
    /// sesión solo la cuenta su propio proceso, que Claude Code deja apuntado.
    fn is_theirs(&self, session: &str, from: SocketAddr) -> bool {
        if reserved(session) {
            return false;
        }
        let fits = self.owners.lock().unwrap_or_else(|e| e.into_inner()).allow(session, from.port(), self.port);
        if !fits {
            self.hub.block(session);
        }
        fits
    }

    /// Además, tiene que ser una de las que cuenta el plugin, y no una de ChatGPT o de una ventana
    fn may_touch(&self, session: &str, from: SocketAddr) -> bool {
        self.hub.is_plugged(session) && self.is_theirs(session, from)
    }
}

/// Un archivo de este ordenador. Abrir uno de otro le daría a ese otro tu nombre y tu contraseña cifrada.
fn is_transcript(path: &str) -> bool {
    let path = FilePath::new(path);
    let local = path.components().next().is_some_and(|first| match first {
        Component::Prefix(prefix) => matches!(prefix.kind(), Prefix::Disk(_)),
        first => first == Component::RootDir,
    });
    local && path.is_absolute() && path.extension().is_some_and(|e| e == "jsonl") && !path.components().any(|part| part == Component::ParentDir)
}

#[derive(Deserialize)]
struct Update {
    session: String,
    #[serde(default)]
    set: Map<String, Value>,
    text: Option<TextPart>,
}

/// Names with `:` belong to Steerbar's plugins, which don't come in through here. Without a name it isn't any:
/// the previous plugin used that for the conversation between a `/clear` or a `/resume` and the first message.
fn reserved(id: &str) -> bool {
    id.trim().is_empty() || id.contains(':')
}

async fn plugin_state(State(app): Shared, ConnectInfo(from): Caller, Json(mut u): Json<Update>) -> Response {
    if reserved(&u.session) || u.set.get("app").is_some_and(|app| app != "claude") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if !app.is_theirs(&u.session, from) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if u.set.get("transcript").is_some_and(|path| !path.as_str().is_some_and(is_transcript)) {
        u.set.insert("transcript".into(), "".into());
    }
    // Desde el principio, para que su pestaña no salga y se quite
    if !app.hub.is_online(&u.session) && terminal::is_automatic(&u.session) {
        u.set.insert("auto".into(), true.into());
    }
    match app.hub.plug(&u.session, u.set, u.text) {
        Some(full) => Json(json!({ "full": full })).into_response(),
        None => StatusCode::FORBIDDEN.into_response(),
    }
}

#[derive(Deserialize)]
struct Of {
    session: String,
}

async fn plugin_known(State(app): Shared, ConnectInfo(from): Caller, Json(of): Json<Of>) -> Json<Value> {
    Json(if app.may_touch(&of.session, from) { app.hub.known(&of.session) } else { json!({}) })
}

async fn plugin_inbox(State(app): Shared, ConnectInfo(from): Caller, Json(of): Json<Of>) -> Response {
    if !app.is_theirs(&of.session, from) || (app.hub.is_online(&of.session) && !app.hub.is_plugged(&of.session)) {
        return StatusCode::FORBIDDEN.into_response();
    }
    Json(json!({ "commands": app.hub.inbox(&of.session).await })).into_response()
}

#[derive(Deserialize)]
struct CommandResult {
    session: String,
    command: String,
    status: String,
    #[serde(default)]
    reason: String,
}

async fn plugin_result(State(app): Shared, ConnectInfo(from): Caller, Json(r): Json<CommandResult>) -> Json<Value> {
    if app.may_touch(&r.session, from) {
        app.hub.result(&r.session, &r.command, &r.status, &r.reason);
    }
    Json(json!({}))
}

#[derive(Deserialize)]
struct Ask {
    session: String,
    id: Option<String>,
    request: Option<Value>,
}

async fn plugin_request(State(app): Shared, ConnectInfo(from): Caller, Json(ask): Json<Ask>) -> Response {
    if !app.is_theirs(&ask.session, from) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let id = ask.id.or_else(|| ask.request.as_ref()?.get("id")?.as_str().map(str::to_owned));
    match id {
        Some(id) if !reserved(&id) && !reserved(&ask.session) => Json(app.hub.request(&ask.session, &id, ask.request).await).into_response(),
        _ => StatusCode::BAD_REQUEST.into_response(),
    }
}

#[derive(Deserialize)]
struct Close {
    id: String,
    by: String,
}

async fn plugin_close(State(app): Shared, ConnectInfo(from): Caller, Json(c): Json<Close>) -> Json<Value> {
    if !reserved(&c.id) && app.hub.session_of(&c.id).is_some_and(|session| app.is_theirs(&session, from)) {
        app.hub.close(&c.id, &c.by);
    }
    Json(json!({}))
}

#[derive(Deserialize)]
struct ImageOf {
    session: String,
    id: String,
}

async fn plugin_image(State(app): Shared, ConnectInfo(from): Caller, Query(of): Query<ImageOf>, headers: HeaderMap, bytes: Bytes) -> Response {
    if reserved(&of.id) || !app.may_touch(&of.session, from) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mime = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    if !pictures::is_picture(mime) {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    Json(json!({ "stored": app.hub.add_image(&of.session, &of.id, mime, bytes) })).into_response()
}

#[derive(Deserialize)]
struct Aside {
    session: String,
    id: String,
    on: bool,
}

/// Claude va a mirar la pantalla o a mover el ratón, o ya ha terminado. Al contestar, la ventana
/// ya se ha apartado.
async fn plugin_aside(State(app): Shared, ConnectInfo(from): Caller, Json(a): Json<Aside>) -> Json<Value> {
    if app.may_touch(&a.session, from) {
        app.aside(&a.session, &a.id, a.on);
    }
    Json(json!({}))
}

async fn plugin_bye(State(app): Shared, ConnectInfo(from): Caller, Json(of): Json<Of>) -> Json<Value> {
    if app.may_touch(&of.session, from) {
        app.hub.bye(&of.session);
    }
    Json(json!({}))
}

/* ---------- Interfaz ---------- */

async fn ui_events(State(app): Shared) -> Response {
    note("La interfaz se ha conectado");
    follow(app, with_shell, |_| true)
}

/// Una línea JSON por novedad de las que le tocan. La primera trae la foto completa.
fn follow(app: Arc<App>, hello: fn(&App, Value) -> String, wanted: fn(&str) -> bool) -> Response {
    let (all, news) = app.hub.watch();
    let first = hello(&app, all);
    let lines = stream::unfold((Some(first), news, app), move |(first, mut news, app)| async move {
        let line = match first {
            Some(first) => first,
            None => loop {
                match tokio::time::timeout(std::time::Duration::from_secs(15), news.recv()).await {
                    Ok(Ok(line)) if wanted(&line) => break line.to_string(),
                    Ok(Ok(_)) => {}
                    // Si la interfaz se ha quedado atrás se le manda otra foto completa
                    Ok(Err(RecvError::Lagged(_))) => {
                        let (all, fresh) = app.hub.watch();
                        news = fresh;
                        break hello(&app, all);
                    }
                    Ok(Err(RecvError::Closed)) => return None,
                    Err(_) => break r#"{"type":"ping"}"#.to_owned(),
                }
            },
        };
        Some((Ok::<_, Infallible>(Bytes::from(line + "\n")), (None, news, app)))
    });
    ([(header::CONTENT_TYPE, "application/x-ndjson")], Body::from_stream(lines)).into_response()
}

fn with_shell(app: &App, mut hello: Value) -> String {
    hello["shell"] = app.shell.is_some().into();
    hello["agents"] = agents::all(&app.hub);
    hello["plugin"] = plugin::state().into();
    hello["chatgpt"] = chatgpt::settings();
    hello["version"] = env!("CARGO_PKG_VERSION").into();
    hello["addons"] = app.addons.state();
    hello["pages"] = app.addons.pages();
    hello["canvas"] = app.canvas.news();
    hello["voice"] = app.voice.state();
    hello["reader"] = app.reader.state();
    hello["tabs"] = tabs();
    hello["terminal"] = terminal::is_installed().into();
    hello.to_string()
}

#[derive(Deserialize)]
struct Answer {
    request: String,
    answer: Value,
}

async fn ui_answer(State(app): Shared, Json(a): Json<Answer>) -> Response {
    outcome(app.hub.answer(&a.request, a.answer).map(|()| json!({})))
}

#[derive(Deserialize)]
struct Message {
    session: String,
    /// Lo pone la interfaz, para reconocer después cómo ha acabado
    id: String,
    text: String,
}

async fn ui_send(State(app): Shared, Json(m): Json<Message>) -> Response {
    outcome(app.hub.send(&m.session, &m.id, &m.text).map(|()| json!({})))
}

fn outcome(result: Result<Value, impl ToString>) -> Response {
    match result {
        Ok(body) => Json(body).into_response(),
        Err(reason) => (StatusCode::CONFLICT, Json(json!({ "reason": reason.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct Start {
    app: String,
    id: String,
    text: String,
}

async fn ui_new(State(app): Shared, Json(s): Json<Start>) -> Response {
    outcome(app.hub.start(s.app, s.id, s.text).map(|()| json!({})))
}

async fn ui_score(State(app): Shared, Json(of): Json<Of>) -> Response {
    let Some(transcript) = app.hub.transcript(&of.session) else { return StatusCode::NOT_FOUND.into_response() };
    let meter = app.hub.cost(&of.session);
    let count = move || app.scores.lock().unwrap_or_else(|e| e.into_inner()).of(FilePath::new(&transcript), meter);
    match tokio::task::spawn_blocking(count).await {
        Ok(score) => Json(score).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn ui_forget(State(app): Shared, Json(of): Json<Of>) -> Json<Value> {
    app.hub.forget(&of.session);
    Json(json!({}))
}

/// Lo que solo puede hacer la ventana: moverse, coger el foco, esconderse…
async fn ui_shell(State(app): Shared, Json(mut order): Json<Value>) -> Response {
    // El identificador de ventana lo da la aplicación nativa, nunca la página ni un plugin.
    if order["action"] == "backdrop" {
        let Ok(frame) = serde_json::from_value::<addons::Backdrop>(order) else { return StatusCode::BAD_REQUEST.into_response() };
        let hwnd = app.order(json!({ "action": "backdrop" })).and_then(Result::ok)
            .and_then(|v| v.as_i64()).unwrap_or_default() as isize;
        return Json(app.addons.backdrop(&frame, hwnd)).into_response();
    }
    // Estas dos las prepara el núcleo: una lleva una clave en su dirección (`/ui/canvas`), y la otra solo puede ser una
    // web (`/canvas/link`)
    if order["action"] == "canvas" || order["action"] == "link" {
        return StatusCode::BAD_REQUEST.into_response();
    }
    // La interfaz dice qué sesión; en qué ventana está lo averigua el núcleo
    if order["action"] == "agent" && order["provider"] == "claude" {
        let session = order["session"].as_str().unwrap_or_default().to_owned();
        match tokio::task::spawn_blocking(move || terminal::window_of(&session)).await {
            Ok(Err(reason)) => return outcome(Err::<Value, _>(reason)),
            found => order["window"] = found.ok().and_then(Result::ok).flatten().into(),
        }
    }
    app.order(order).map_or_else(|| StatusCode::NOT_FOUND.into_response(), outcome)
}

async fn ui_voice(State(app): Shared, Json(wish): Json<voice::Wish>) -> Response {
    let done = move || {
        // Si siguiera leyendo, el micrófono la oiría a ella
        if matches!(wish, voice::Wish::Start { .. }) {
            app.reader.stop();
        }
        app.voice.wish(wish)
    };
    match tokio::task::spawn_blocking(done).await {
        Ok(done) => outcome(done.map(|()| json!({}))),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn ui_read(State(app): Shared, Json(wish): Json<reader::Wish>) -> Response {
    match tokio::task::spawn_blocking(move || app.reader.wish(wish)).await {
        Ok(done) => outcome(done.map(|()| json!({}))),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
struct Agent {
    id: String,
    on: bool,
}

/// Turns a built-in agent on or off
async fn ui_agent(State(app): Shared, Json(a): Json<Agent>) -> Response {
    let done = agents::switch(&app.hub, &dir(), &a.id, a.on);
    // Even if something failed, it may have changed
    let news = agents::news(&app.hub);
    app.hub.teller()(news.clone());
    outcome(done.map(|()| news))
}

#[derive(Deserialize)]
struct Plugin {
    app: String,
    install: bool,
    waiting: Option<String>,
}

/// Adds or removes something of Steerbar's in an application, when the user clicks it
async fn ui_plugin(Json(p): Json<Plugin>) -> Response {
    let (name, done) = match (&*p.app, p.install) {
        ("chatgpt", true) => ("Avisos de permiso de ChatGPT", chatgpt::hook::install(p.waiting.as_deref())),
        ("chatgpt", false) => ("Avisos de permiso de ChatGPT", chatgpt::hook::remove()),
        ("chatgpt-plan", on) => ("Plan de ChatGPT", chatgpt::plan::set(on)),
        ("claude", true) => ("Plugin de Claude", plugin::install()),
        _ => return outcome(Err("Esa aplicación no se conecta desde aquí")),
    };
    note(&format!("{name}, {}: {}", if p.install { "poner" } else { "quitar" }, done.as_ref().map_or_else(ToString::to_string, |()| "hecho".to_owned())));
    outcome(done.map(|()| json!({ "plugin": plugin::state(), "chatgpt": chatgpt::settings() })))
}

/// Encender, apagar o elegir algo de los plugins. Cerrar uno puede tardar unos segundos.
async fn ui_addons(State(app): Shared, Json(wish): Json<addons::Wish>) -> Response {
    match tokio::task::spawn_blocking(move || app.addons.wish(&wish)).await {
        Ok(done) => outcome(done),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn ui_addon_image(State(app): Shared, Path((id, file)): Path<(String, String)>) -> Response {
    match app.addons.image(&id, &file) {
        Some((mime, bytes)) => ([(header::CONTENT_TYPE, mime)], bytes).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Las pestañas que ha puesto el usuario, para que sigan ahí la próxima vez
fn tabs() -> Value {
    fs::read(dir().join("pestanas.json")).ok().and_then(|file| serde_json::from_slice(&file).ok()).filter(Value::is_array).unwrap_or_else(|| json!([]))
}

#[derive(Deserialize)]
struct Tabs {
    tabs: Vec<Tab>,
}

#[derive(Deserialize, Serialize)]
struct Tab {
    app: String,
    key: String,
    name: String,
}

async fn ui_tabs(Json(t): Json<Tabs>) -> Response {
    let file = serde_json::to_vec(&t.tabs).expect("solo lleva textos");
    outcome(fs::write(dir().join("pestanas.json"), file).map(|()| json!({})))
}

async fn ui_image(State(app): Shared, Path(id): Path<String>) -> Response {
    let mut found = app.hub.image(&id);
    if found.is_none() {
        // It can take a while: a long conversation is hundreds of megabytes
        let again = move || { pictures::recover(&app.hub, &id); app.hub.image(&id) };
        found = tokio::task::spawn_blocking(again).await.ok().flatten();
    }
    match found {
        Some(image) => ([(header::CONTENT_TYPE, image.mime.clone())], image.bytes.clone()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn ui_canvas(State(app): Shared, Json(show): Json<Show>) -> Response {
    later(move || app.show(show)).await
}

/// Algo que puede tardar: abrir una ventana, o que conteste un plugin
async fn later(work: impl FnOnce() -> Result<Value, String> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(work).await {
        Ok(done) => outcome(done),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/* ---------- El lienzo ---------- */

/// De todo lo que pasa, solo le llega lo suyo: ni conversaciones ni permisos
async fn canvas_events(State(app): Shared) -> Response {
    follow(app, for_canvas, is_for_canvas)
}

fn for_canvas(app: &App, _: Value) -> String {
    json!({ "type": "hello", "canvas": app.canvas.news(), "addons": app.addons.state(), "pages": app.addons.pages(), "language": app.addons.language(), "shell": app.shell.is_some() }).to_string()
}

fn is_for_canvas(line: &str) -> bool {
    // El tipo va siempre lo primero
    let kind = line.strip_prefix(r#"{"type":""#).and_then(|rest| rest.split('"').next());
    kind.is_some_and(|kind| ["canvas", "addons", "pages", "language"].contains(&kind))
}

#[derive(Deserialize)]
struct Moved {
    show: Show,
}

/// Ha pasado él solo a otra página, o la nueva ya tiene nombre
async fn canvas_moved(State(app): Shared, Json(to): Json<Moved>) -> Json<Value> {
    app.shown(Some(to.show));
    Json(json!({}))
}

/// Lo que el lienzo le puede pedir a su ventana, y a ninguna otra: enseñarse, moverse, coger el foco y cerrarse
async fn canvas_shell(State(app): Shared, Json(mut order): Json<Value>) -> Response {
    let what = order["do"].as_str().unwrap_or_default().to_owned();
    if !["show", "hold", "focus", "blur", "close"].contains(&&*what) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if what == "close" {
        app.shown(None);
    }
    order["action"] = "canvas".into();
    match tokio::task::spawn_blocking(move || app.order(order)).await {
        Ok(done) => done.map_or_else(|| StatusCode::NOT_FOUND.into_response(), outcome),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
struct Link {
    url: String,
}

/// Se abre en el navegador de la persona. Solo webs: Windows abriría igual un programa o un archivo.
async fn canvas_link(State(app): Shared, Json(link): Json<Link>) -> Response {
    if !is_web(&link.url) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    app.order(json!({ "action": "link", "url": link.url })).map_or_else(|| StatusCode::NOT_FOUND.into_response(), outcome)
}

fn is_web(url: &str) -> bool {
    let rest = ["https://", "http://"].iter().find_map(|start| url.get(..start.len()).filter(|own| own.eq_ignore_ascii_case(start)).map(|own| &url[own.len()..]));
    rest.is_some_and(|rest| rest.starts_with(|c: char| c.is_alphanumeric() || c == '[')) && url.len() <= 4096 && !url.contains(|c: char| c.is_whitespace() || c.is_control() || c == '"')
}

/// Deja elegir un trozo de la pantalla y se lo da tal cual. Contesta cuando la persona ha terminado.
async fn canvas_cut(State(app): Shared) -> Response {
    let cut = move || Some((app.order(json!({ "action": "canvas", "do": "cut" }))?, app.canvas.take_cut()));
    match tokio::task::spawn_blocking(cut).await {
        Ok(Some((Ok(_), Some(picture)))) => ([(header::CONTENT_TYPE, "image/bmp")], picture).into_response(),
        // Ha preferido no recortar nada
        Ok(Some((Ok(_), None))) => StatusCode::NO_CONTENT.into_response(),
        Ok(Some((Err(why), _))) => outcome(Err(why)),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
struct PageOf {
    plugin: String,
    #[serde(flatten)]
    order: addons::PageOrder,
}

async fn canvas_page(State(app): Shared, Json(of): Json<PageOf>) -> Response {
    if !of.order.fits() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    later(move || app.addons.page(&of.plugin, &of.order)).await
}

#[derive(Deserialize)]
struct PictureOf {
    plugin: String,
    page: String,
    src: String,
}

/// Una imagen de las que nombra una página. La guarda el plugin, y es él quien la da.
async fn canvas_picture(State(app): Shared, Json(of): Json<PictureOf>) -> Response {
    let order = addons::PageOrder::Picture { page: of.page, src: of.src };
    if !order.fits() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match tokio::task::spawn_blocking(move || app.addons.page(&of.plugin, &order)).await {
        Ok(Ok(found)) => {
            let mime = found["mime"].as_str().unwrap_or_default().to_owned();
            let bytes = BASE64_STANDARD.decode(found["data"].as_str().unwrap_or_default()).unwrap_or_default();
            if bytes.is_empty() || !pictures::is_picture(&mime) { StatusCode::NOT_FOUND.into_response() } else { ([(header::CONTENT_TYPE, mime)], bytes).into_response() }
        }
        Ok(Err(why)) => outcome(Err(why)),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
struct AttachTo {
    plugin: String,
    page: String,
}

async fn canvas_attach(State(app): Shared, Query(to): Query<AttachTo>, headers: HeaderMap, bytes: Bytes) -> Response {
    let mime = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
    let order = addons::PageOrder::Attach { page: to.page, mime, data: BASE64_STANDARD.encode(&bytes) };
    if !order.fits() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    later(move || app.addons.page(&to.plugin, &order)).await
}

/* ---------- Página ---------- */

const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src blob:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

macro_rules! files {
    ($($name:literal => $mime:literal),*) => {
        /// Los archivos de `interfaz/` viajan dentro del programa
        fn file(name: &str) -> Option<(&'static str, Bytes)> {
            match name {
                $($name => {
                    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../interfaz/", $name);
                    // Al desarrollar se leen del disco: basta con recargar para ver un cambio
                    let body = if cfg!(debug_assertions) { std::fs::read(path).ok()?.into() }
                        else { Bytes::from_static(include_bytes!(concat!("../../../interfaz/", $name))) };
                    Some(($mime, body))
                })*
                _ => None,
            }
        }
    };
}

files! {
    "index.html" => "text/html; charset=utf-8",
    "lienzo.html" => "text/html; charset=utf-8",
    "lienzo.css" => "text/css; charset=utf-8",
    "tarjeta.css" => "text/css; charset=utf-8",
    "app.css" => "text/css; charset=utf-8",
    "apariencias.css" => "text/css; charset=utf-8",
    "skins.css" => "text/css; charset=utf-8",
    "catalogos.js" => "text/javascript; charset=utf-8",
    "idiomas.js" => "text/javascript; charset=utf-8",
    "text.js" => "text/javascript; charset=utf-8",
    "names.js" => "text/javascript; charset=utf-8",
    "pace.js" => "text/javascript; charset=utf-8",
    "movimiento.js" => "text/javascript; charset=utf-8",
    "gestos.js" => "text/javascript; charset=utf-8",
    "cara.js" => "text/javascript; charset=utf-8",
    "efectos.js" => "text/javascript; charset=utf-8",
    "preferencias.js" => "text/javascript; charset=utf-8",
    "empezar.js" => "text/javascript; charset=utf-8",
    "agentes.js" => "text/javascript; charset=utf-8",
    "apariencia.js" => "text/javascript; charset=utf-8",
    "fondo.js" => "text/javascript; charset=utf-8",
    "estado.js" => "text/javascript; charset=utf-8",
    "conexion.js" => "text/javascript; charset=utf-8",
    "avisos.js" => "text/javascript; charset=utf-8",
    "mensajes.js" => "text/javascript; charset=utf-8",
    "titler.js" => "text/javascript; charset=utf-8",
    "titulos.js" => "text/javascript; charset=utf-8",
    "pestanas.js" => "text/javascript; charset=utf-8",
    "actividad.js" => "text/javascript; charset=utf-8",
    "dibujo.js" => "text/javascript; charset=utf-8",
    "paneles.js" => "text/javascript; charset=utf-8",
    "ajustes.js" => "text/javascript; charset=utf-8",
    "ventana.js" => "text/javascript; charset=utf-8",
    "hud.js" => "text/javascript; charset=utf-8",
    "sitio.js" => "text/javascript; charset=utf-8",
    "pistas.js" => "text/javascript; charset=utf-8",
    "partida.js" => "text/javascript; charset=utf-8",
    "voz.js" => "text/javascript; charset=utf-8",
    "lectura.js" => "text/javascript; charset=utf-8",
    "plugins.js" => "text/javascript; charset=utf-8",
    "paginas.js" => "text/javascript; charset=utf-8",
    "lienzo.js" => "text/javascript; charset=utf-8",
    "visor.js" => "text/javascript; charset=utf-8",
    "marcas.js" => "text/javascript; charset=utf-8",
    "pegar.js" => "text/javascript; charset=utf-8",
    "editor.js" => "text/javascript; charset=utf-8"
}

/// Los datos de mentira solo sirven para abrir `index.html` suelto
const DEMO: [&str; 2] = ["<script src=\"demo-datos.js\"></script>", "<script src=\"demo.js\"></script>"];

fn without_demo(body: &str) -> String {
    DEMO.iter().fold(body.to_owned(), |body, script| body.replace(script, ""))
}

async fn home() -> Response {
    let Some((_, body)) = file("index.html") else { return StatusCode::NOT_FOUND.into_response() };
    let body = without_demo(&String::from_utf8_lossy(&body));
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CONTENT_SECURITY_POLICY, POLICY)], body).into_response()
}

async fn page(name: &str) -> Response {
    match file(name) {
        Some((mime, body)) => ([(header::CONTENT_TYPE, mime), (header::CONTENT_SECURITY_POLICY, POLICY)], body).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// En el programa no va lo que no esté en la lista: la tarjeta saldría a medias
    #[test]
    fn van_todos_los_archivos_que_piden_las_paginas() {
        for (page, some) in [(include_str!("../../../interfaz/index.html"), 20), (include_str!("../../../interfaz/lienzo.html"), 5)] {
            let page = without_demo(page);
            let asked: Vec<&str> = page.split(['"', '\'']).filter(|part| [".js", ".css"].iter().any(|end| part.ends_with(end))).collect();
            assert!(asked.len() > some);
            for name in asked {
                assert!(file(name).is_some(), "falta {name}");
            }
        }
    }

    #[test]
    fn al_lienzo_no_le_llegan_ni_conversaciones_ni_permisos() {
        assert!(is_for_canvas(&json!({ "type": "canvas", "turn": 1 }).to_string()) && is_for_canvas(&json!({ "type": "pages" }).to_string()));
        for other in [json!({ "type": "request", "request": {} }), json!({ "type": "session" }), json!({ "type": "text", "add": "\"type\":\"canvas\"" }), json!({ "text": "canvas" })] {
            assert!(!is_for_canvas(&other.to_string()), "{other}");
        }
    }

    #[test]
    fn si_la_ventana_no_se_abre_no_queda_nada_enseñado() {
        let page = || serde_json::from_value(json!({ "kind": "page", "plugin": "notas", "page": "" })).unwrap();
        let bad = app(Some(Box::new(|_| Err("No se ha podido abrir la ventana".into()))));
        assert!(bad.show(page()).is_err() && !bad.canvas.is_open());
        let good = app(Some(Box::new(|_| Ok(json!({})))));
        assert!(good.show(page()).is_ok() && good.canvas.is_open());
    }

    #[test]
    fn un_enlace_solo_abre_webs() {
        for good in ["https://steer.bar", "HTTP://localhost:3000/a?b=c#d", "https://es.wikipedia.org/wiki/Café"] {
            assert!(is_web(good), "{good}");
        }
        for bad in ["", "steer.bar", "file:///C:/a.exe", r"C:\Windows\notepad.exe", "https://", "https:///a", "https://a b", "https://a\" --otra", "javascript:alert(1)", "ms-settings:", "é"] {
            assert!(!is_web(bad), "{bad}");
        }
    }

    #[test]
    fn de_una_transcripcion_solo_vale_un_archivo_de_aqui() {
        let good = if cfg!(windows) { r"C:\Users\yo\.claude\projects\a\1.jsonl" } else { "/home/yo/.claude/projects/a/1.jsonl" };
        assert!(is_transcript(good));
        for bad in ["", "1.jsonl", r"\\otro\c$\1.jsonl", "//otro/c$/1.jsonl", r"\\.\pipe\1.jsonl", r"\\?\UNC\otro\c\1.jsonl", r"C:\a\..\1.jsonl", "/a/../1.jsonl", r"C:\Users\yo\secretos.txt", "/etc/passwd"] {
            assert!(!is_transcript(bad), "{bad}");
        }
    }

    fn app(shell: Option<Shell>) -> App {
        let hub: Arc<Hub> = Arc::default();
        let addons = Addons::new(hub.clone(), "no-hay".into());
        App { hub, addons, voice: Voice::new(|_| {}), reader: Reader::new(|_| {}), canvas: Canvas::new(String::new()), port: 0, plugin_token: String::new(), ui_token: String::new(), shell, screen: Mutex::default(), scores: Mutex::default(), owners: Mutex::default() }
    }

    /// Every route of the plugin goes through `is_theirs`
    #[test]
    fn the_plugin_reports_nothing_without_naming_its_session() {
        let (app, from) = (app(None), SocketAddr::from(([127, 0, 0, 1], 1)));
        for nobody in ["", " ", "eco:1"] {
            assert!(!app.is_theirs(nobody, from) && !app.may_touch(nobody, from), "«{nobody}»");
        }
        assert!(!reserved("98a30b82-32fe-4cad"));
    }

    #[test]
    fn demo_se_quita_con_ambos_finales_de_linea() {
        for ending in ["\n", "\r\n"] {
            let html = format!("<main></main>{}{ending}{}{ending}</body>", DEMO[0], DEMO[1]);
            assert_eq!(without_demo(&html), format!("<main></main>{ending}{ending}</body>"));
        }
    }

    #[test]
    fn se_aparta_una_vez_aunque_varias_sesiones_usen_la_pantalla() {
        let orders = Arc::new(Mutex::new(Vec::new()));
        let seen = orders.clone();
        let shell: Shell = Box::new(move |order| {
            seen.lock().unwrap().push(order["on"].as_bool().unwrap());
            Ok(json!({}))
        });
        let app = app(Some(shell));
        let user = |session: &str, id: &str| (session.to_owned(), id.to_owned());
        app.screen(|users| _ = users.insert(user("a", "1")));
        app.screen(|users| _ = users.insert(user("b", "1")));
        app.screen(|users| _ = users.remove(&user("a", "1")));
        assert_eq!(*orders.lock().unwrap(), [true]);
        // Si la sesión se cierra a mitad, no se queda apartada
        app.screen(|users| users.retain(|(session, _)| app.hub.is_online(session)));
        app.screen(|users| users.retain(|_| true));
        assert_eq!(*orders.lock().unwrap(), [true, false]);
    }
}
