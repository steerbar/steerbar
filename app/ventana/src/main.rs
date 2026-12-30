//! Steerbar: una ventana transparente, siempre encima, que no coge el foco ni sale en las
//! capturas. Dentro enseña la interfaz que sirve el núcleo.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod desktop;
mod frames;
mod providers;
mod snip;
mod gesture;
mod key;
mod language;
mod place;
mod update;

use std::error::Error;
use std::sync::{Arc, Mutex};
use std::{panic, process, thread};

use steerbar_nucleo::{Server, Shell, goodbye, note, side_job};
use serde_json::{Value, json};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{include_image, App, AppHandle, Manager, RunEvent, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use canvas::Canvas;
use desktop::Desktop;
use key::Key;
use place::Place;

/// A card 294 to 400 px wide with, on each side, room for the bar and for the hint that appears next to it.
const WIDTH: f64 = 980.0;

/// WebView2 frena las páginas que cree tapadas, y Steerbar tiene que seguir vivo sobre un juego.
/// Las tres primeras son las que ya pone Tauri: al dar argumentos propios hay que repetirlas.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion \
     --disable-background-timer-throttling --disable-backgrounding-occluded-windows --disable-renderer-backgrounding";

fn main() {
    panic::set_hook(Box::new(|info| note(&format!("Fallo: {info}"))));
    if side_job() {
        return;
    }
    update::wait_for_previous();
    update::tidy();
    update::tell_windows();
    let app = tauri::Builder::default()
        // Abrirlo dos veces enseña el que ya estaba; si es otro programa, le deja el sitio
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            desktop(app, Desktop::show);
            if let Some(other) = update::another(&args) {
                let app = app.clone();
                // Quien lo ha abierto espera a que esto acabe, y puede que haya que preguntar
                thread::spawn(move || if update::give_way(&other) { app.exit(0) });
            }
        }))
        .setup(|app| start(app).map_err(|e| fail(&*e)))
        // Alt+F4 mientras escribes la esconde; para salir está el icono de la barra de tareas
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                match window.app_handle().try_state::<Canvas>() {
                    Some(canvas) if window.label() == canvas::LABEL => canvas.ask_to_close(),
                    _ => desktop(window.app_handle(), Desktop::hide),
                }
            }
        })
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| fail(&e));
    app.run(|_, event| {
        if let RunEvent::Exit = event {
            goodbye();
        }
    });
}

/// Sin consola, un fallo al arrancar no se vería en ninguna parte
fn fail(error: &dyn Error) -> ! {
    note(&format!("No ha podido arrancar: {error}"));
    goodbye();
    let labels = language::startup();
    desktop::alert(&format!("{}\n\n{error}\n\n{}", labels["tray.failure"], labels["tray.log"]));
    process::exit(1)
}

fn desktop(app: &AppHandle, act: impl FnOnce(&Desktop)) {
    if let Some(place) = app.try_state::<Arc<Place>>() {
        act(&place.desktop);
    }
}

fn start(app: &mut App) -> Result<(), Box<dyn Error>> {
    let server = tauri::async_runtime::block_on(Server::open(0, Some(orders(app.handle().clone()))))?;
    let home: Url = server.url.parse()?;
    let (idle, captured, cuts) = (server.idle(), server.captured(), server.cuts());
    let origin = home.origin();
    let window = WebviewWindowBuilder::new(app, "hud", WebviewUrl::External(home))
        .title("Steerbar")
        .inner_size(WIDTH, 900.0) // el alto lo pone `Place`, según la pantalla
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .content_protected(true)
        .visible(false)
        .additional_browser_args(BROWSER_ARGS)
        // The page keeps its key to survive a reload. Without this WebView2 also writes it to disk, and any
        // program that reads it there can approve permissions.
        .incognito(true)
        .on_navigation(move |url| url.origin() == origin)
        .build()?;
    // A partir de aquí la ventana solo se cambia a través de `Desktop`
    let page = window.clone();
    let place = Arc::new(Place::new(&window, move |event, detail| tell(&page, event, &detail), captured)?);
    app.manage(place.clone());
    app.manage(Canvas::new(app.handle().clone(), place.clone(), cuts));
    app.manage(TalkKey::default());
    tray(app)?;
    // La página se queda esperando hasta ahora: en cuanto cargue le pedirá cosas a la ventana
    tauri::async_runtime::spawn(server.run());
    let (handle, here) = (app.handle().clone(), place.clone());
    thread::spawn(move || update::follow(|| idle() && !here.desktop.is_focused(), || handle.exit(0)));
    let here = place.clone();
    thread::spawn(move || update::watch(|| here.updates()));
    thread::spawn(move || place.follow());
    Ok(())
}

/// Le cuenta algo a la página
fn tell(page: &WebviewWindow, event: &str, detail: &Value) {
    let _ = page.eval(format!("document.dispatchEvent(new CustomEvent('{event}', {{ detail: {detail} }}))"));
}

/// La tecla para hablar
type TalkKey = Mutex<Option<Key>>;

/// La pide o la devuelve. Contesta cómo se llama.
fn talk_key(app: &AppHandle, on: bool) -> Result<String, String> {
    let state = app.state::<TalkKey>();
    let mut held = state.lock().unwrap_or_else(|e| e.into_inner());
    if !on {
        *held = None;
        return Ok(String::new());
    }
    if held.is_none() {
        let page = app.get_webview_window("hud").ok_or("La ventana aún no está")?;
        *held = Some(Key::watch(move |down| tell(&page, "talk", &json!(down)))?);
    }
    Ok(Key::name())
}

struct Choices {
    show: MenuItem<tauri::Wry>,
    hide: MenuItem<tauri::Wry>,
    settings: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

/// Lo que la interfaz le puede pedir a la ventana
fn orders(app: AppHandle) -> Shell {
    Box::new(move |order| {
        let place = app.try_state::<Arc<Place>>().ok_or("La ventana aún no está")?;
        match order["action"].as_str().unwrap_or_default() {
            "backdrop" => return Ok(json!(place.backdrop_target())),
            "shape" => place.set_shape(serde_json::from_value(order["rects"].clone()).map_err(|e| e.to_string())?, order["slack"].as_f64().unwrap_or_default()),
            "drag" => place.grab(order["grab"].as_f64()),
            "fix-position" => return place.fix_position(order["fixed"].as_bool().ok_or("Falta el estado de la chincheta.")?),
            "mirror" => return Ok(place.mirror()),
            "snip" => {
                let page = app.get_webview_window("hud").ok_or("La ventana aún no está")?;
                snip::start(place.inner().clone(), move |detail| tell(&page, "cropped", &detail))?;
            }
            "canvas" => return app.try_state::<Canvas>().ok_or("La ventana aún no está")?.order(&order),
            "link" => if !place.desktop.browse(order["url"].as_str().unwrap_or_default()) { return Err("No se ha podido abrir el enlace".into()); },
            "agent" => return providers::open(&place.desktop, order["provider"].as_str().unwrap_or_default(), order["window"].as_i64().map(|window| window as isize)).map(|_| json!({})),
            "providers" => return Ok(providers::available(&place.desktop)),
            "preferences" => {
                let mut reply = place.preferences(order.get("value"))?;
                let system = language::system();
                reply["systemLanguage"] = system.into();
                // Para el núcleo, que se lo dice a los plugins
                reply["language"] = language::chosen(&reply["value"], system).into();
                if order.get("value").is_some() {
                    let labels = language::labels(&reply["value"], system);
                    if let Some(items) = app.try_state::<Choices>() {
                        items.translate(labels).map_err(|e| e.to_string())?;
                    }
                }
                return Ok(reply);
            }
            "options" => {
                if let Some(yes) = order["captured"].as_bool() { place.set_captured(yes); }
                if let Some(yes) = order["gesture"].as_bool() { place.set_gestures(yes); }
                if let Some(yes) = order["updates"].as_bool() { place.set_updates(yes); }
                return Ok(json!({ "captured": place.is_captured(), "gesture": place.gestures(), "updates": place.updates(), "version": env!("CARGO_PKG_VERSION") }));
            }
            "settle" => return Ok(place.settle(order["edge"].as_f64().unwrap_or_default(), order["up"] == true)),
            "where" => {
                if let Some(reduced) = order["reduced"].as_bool() { place.reduced_motion(reduced); }
                if let Some(width) = order["width"].as_u64() { place.resize(width); }
                return Ok(place.whereabouts());
            }
            "focus" => place.focus(),
            "blur" => place.desktop.unfocus(),
            "dictate" => place.dictate(),
            "key" => return talk_key(&app, order["on"] == true).map(|name| json!({ "key": name })),
            "aside" => place.set_aside(order["on"] == true),
            "hide" => place.desktop.hide(),
            "show" => place.desktop.show(),
            other => return Err(format!("No sé hacer «{other}»")),
        }
        Ok::<Value, String>(json!({}))
    })
}

/// El de junto al reloj, dibujado al tamaño que toca según la escala de la pantalla. El del programa es el
/// grande, y al encogerlo Windows lo emborrona.
fn small_icon(app: &App) -> Image<'static> {
    let scale = app.primary_monitor().ok().flatten().map_or(1.0, |screen| screen.scale_factor());
    match (16.0 * scale).round() as u32 {
        0..=16 => include_image!("icons/tray-16.png"),
        17..=20 => include_image!("icons/tray-20.png"),
        21..=24 => include_image!("icons/tray-24.png"),
        _ => include_image!("icons/tray-32.png"),
    }
}

impl Choices {
    fn translate(&self, labels: &language::Labels) -> tauri::Result<()> {
        self.show.set_text(&labels["tray.show"])?;
        self.hide.set_text(&labels["common.hide"])?;
        self.settings.set_text(&labels["tray.settings"])?;
        self.quit.set_text(&labels["tray.quit"])
    }
}

fn tray(app: &App) -> tauri::Result<()> {
    let labels = language::startup();
    let show = MenuItem::with_id(app, "show", &labels["tray.show"], true, None::<&str>)?;
    let hide = MenuItem::with_id(app, "hide", &labels["common.hide"], true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", &labels["tray.settings"], true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", &labels["tray.quit"], true, None::<&str>)?;
    let line = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &hide, &line, &settings, &line, &quit])?;
    app.manage(Choices { show, hide, settings, quit });
    TrayIconBuilder::new()
        .icon(small_icon(app))
        .tooltip("Steerbar")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => desktop(app, Desktop::show),
            "hide" => desktop(app, Desktop::hide),
            "settings" => {
                desktop(app, Desktop::show);
                if let Some(page) = app.get_webview_window("hud") {
                    tell(&page, "settings", &json!(true));
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, .. } = event {
                desktop(tray.app_handle(), Desktop::show);
            }
        })
        .build(app)?;
    Ok(())
}
