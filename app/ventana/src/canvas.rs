//! El lienzo: la ventana que se abre al lado de la tarjeta, para ver una captura en grande o escribir una nota.
//! Cumple lo mismo que ella: no coge el foco hasta que se pulsa para escribir, no sale en las capturas si la
//! persona no quiere, y se quita de en medio mientras Claude usa la pantalla.

use std::fs;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use steerbar_nucleo::{data_dir, note};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder};

use crate::desktop::{Area, Desktop};
use crate::frames::Clock;
use crate::place::Place;
use crate::{BROWSER_ARGS, snip, tell};

pub const LABEL: &str = "canvas";

/// Lo transparente que la rodea, en píxeles de la página (lienzo.css). Ahí va su sombra, y de ahí se coge para
/// cambiarle el tamaño, como en las demás ventanas de Windows.
const MARGIN: f64 = 10.0;
/// De la tarjeta a ella, y de ella al borde de la pantalla
const GAP: f64 = 12.0;
/// Menos que esto no sirve para leer
const LEAST: (f64, f64) = (340.0, 240.0);
/// Una nota, la primera vez. Luego, como la persona la deje.
const NOTE: (f64, f64) = (500.0, 640.0);
/// Lo que se la guarda después de cerrarla. Volver a abrirla es entonces inmediato, y pasado ese rato no ocupa memoria.
const REST: Duration = Duration::from_secs(90);
/// Si la página no contesta cuando se la quiere cerrar, se cierra igual
const PATIENCE: Duration = Duration::from_millis(1500);

#[derive(Default)]
struct State {
    /// Cambia al abrirla, enseñarla y cerrarla, para saber si lo que se iba a hacer después todavía toca
    turn: u64,
    /// Lo que enseña: `shots` o `page`
    kind: String,
    shown: bool,
    /// La persona la ha puesto donde quería
    moved: bool,
}

pub struct Canvas {
    app: AppHandle,
    place: Arc<Place>,
    /// Por donde se entrega lo que se recorta
    keep: Box<dyn Fn(Vec<u8>) + Send + Sync>,
    /// El hilo de las ventanas no puede esperar a este cerrojo: quien lo tiene puede estar esperándole a él
    state: Mutex<State>,
}

impl Canvas {
    pub fn new(app: AppHandle, place: Arc<Place>, keep: impl Fn(Vec<u8>) + Send + Sync + 'static) -> Self {
        Self { app, place, keep: Box::new(keep), state: Mutex::default() }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn desktop(&self) -> Result<Arc<Desktop>, String> {
        self.place.beside().ok_or_else(|| "El lienzo no está abierto".into())
    }

    pub fn order(&self, order: &Value) -> Result<Value, String> {
        let number = |name: &str| order[name].as_f64().filter(|n| n.is_finite()).unwrap_or_default();
        match order["do"].as_str().unwrap_or_default() {
            "open" => self.open(order["url"].as_str().unwrap_or_default())?,
            "show" => self.show(order["kind"].as_str().unwrap_or_default(), (number("width"), number("height")), number("bar"))?,
            "hold" => self.hold(order["edges"].as_str().unwrap_or_default().to_owned(), (number("x"), number("y")))?,
            "focus" => self.place.focus_beside(),
            "blur" => self.desktop()?.unfocus(),
            "cut" => return self.cut(),
            "close" => self.close(),
            other => return Err(format!("El lienzo no sabe hacer «{other}»")),
        }
        Ok(json!({}))
    }

    /// Prepara la ventana, sin enseñarla: la página dirá cuándo tiene algo que enseñar, y de qué tamaño
    fn open(&self, url: &str) -> Result<(), String> {
        let mut state = self.lock();
        state.turn += 1;
        if self.place.beside().is_some() {
            return Ok(());
        }
        let home: Url = url.parse().map_err(|_| "La dirección del lienzo no vale")?;
        let origin = home.origin();
        let window = WebviewWindowBuilder::new(&self.app, LABEL, WebviewUrl::External(home))
            .title("Steerbar")
            .inner_size(NOTE.0 + 2.0 * MARGIN, NOTE.1 + 2.0 * MARGIN)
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
            // Los archivos que se le sueltan son para la página
            .disable_drag_drop_handler()
            // Recargarla o imprimirla no es cosa de esta ventana
            .browser_accelerator_keys(false)
            .additional_browser_args(BROWSER_ARGS)
            // El lienzo conserva su propia clave de sesión mientras está abierto.
            .incognito(true)
            .on_navigation(move |url| url.origin() == origin)
            .build()
            .map_err(|e| {
                note(&format!("No se ha podido abrir el lienzo: {e}"));
                "No se ha podido abrir la ventana".to_owned()
            })?;
        self.place.set_beside(Some(Arc::new(Desktop::new(&window).map_err(|e| e.to_string())?)));
        Ok(())
    }

    /// La enseña al lado de la tarjeta. `size` es lo que mide la captura, en píxeles de verdad, y `bar` lo que
    /// ocupa la página alrededor de ella.
    fn show(&self, kind: &str, size: (f64, f64), bar: f64) -> Result<(), String> {
        // Con el cerrojo primero: la página puede pedirlo antes de que `open` haya terminado
        let mut state = self.lock();
        let desktop = self.desktop()?;
        // Quien pide enseñarla no la quiere cerrar todavía: le queda algo por guardar
        state.turn += 1;
        let same = state.shown && state.kind == kind;
        // Donde la persona la ha puesto, y del tamaño que le ha dado, se queda
        if !(same && state.moved) && let Some((card, screen, scale)) = self.place.card() {
            let wanted = |room: (f64, f64)| {
                if kind == "shots" { return fit(size, bar * scale, room, scale); }
                let (width, height) = saved().unwrap_or(NOTE);
                (width * scale, height * scale)
            };
            let next = match desktop.frame().filter(|_| state.shown && state.moved) {
                Some(frame) => hang(frame, desktop.screen(None).unwrap_or(screen), scale, wanted),
                None => beside(card, screen, scale, wanted),
            };
            desktop.put(next);
            // Al llegar a una pantalla con otra escala, Windows le cambia el tamaño por su cuenta
            if desktop.frame().is_some_and(|frame| frame != next) {
                desktop.put(next);
            }
        }
        kind.clone_into(&mut state.kind);
        if !state.shown {
            state.shown = true;
            desktop.show();
        }
        Ok(())
    }

    /// Mientras se tenga pulsada la mueve o, cogida de un borde, le cambia el tamaño. `at` es de dónde se ha
    /// cogido, en píxeles de la página.
    fn hold(&self, edges: String, at: (f64, f64)) -> Result<(), String> {
        let desktop = self.desktop()?;
        let start = desktop.frame().ok_or("El lienzo no está abierto")?;
        let app = self.app.clone();
        thread::spawn(move || {
            let (scale, mut clock, mut now) = (desktop.scale(), Clock::new(), start);
            let grip = (start.left + at.0 * scale, start.top + at.1 * scale);
            loop {
                let started = Instant::now();
                let held = desktop.button_down();
                let Some(cursor) = desktop.cursor() else { break };
                let next = if edges.is_empty() {
                    // Al pasar a una pantalla con otra escala mide lo mismo a la vista, y sigue cogida de donde estaba
                    let here = desktop.scale();
                    let (left, top) = (cursor.0 - at.0 * here, cursor.1 - at.1 * here);
                    Area { left, top, right: left + (start.right - start.left) / scale * here, bottom: top + (start.bottom - start.top) / scale * here }
                } else {
                    stretch(start, &edges, (cursor.0 - grip.0, cursor.1 - grip.1), scale)
                };
                if next != now {
                    now = next;
                    desktop.put(next);
                }
                if !held { break }
                clock.wait(desktop.screen(Some(cursor)).unwrap_or(next), started);
            }
            // Un clic en la barra, sin moverla, no cuenta
            let close = |a: f64, b: f64| (a - b).abs() < 3.0;
            if close(now.left, start.left) && close(now.top, start.top) && close(now.right, start.right) && close(now.bottom, start.bottom) {
                return;
            }
            let canvas = app.state::<Self>();
            let mut state = canvas.lock();
            state.moved = true;
            if !edges.is_empty() && state.kind == "page" {
                save(((now.right - now.left) / scale - 2.0 * MARGIN, (now.bottom - now.top) / scale - 2.0 * MARGIN));
            }
        });
        Ok(())
    }

    /// Deja elegir un trozo de la pantalla. Se esconde antes: lo que se quiere recortar puede estar justo debajo.
    fn cut(&self) -> Result<Value, String> {
        let desktop = self.desktop()?;
        desktop.hide();
        let taken = snip::take(&self.place);
        if self.lock().shown {
            desktop.show();
        }
        let cut = taken?;
        let cancelled = cut.is_none();
        if let Some(picture) = cut {
            (self.keep)(picture);
        }
        Ok(json!({ "cancelled": cancelled }))
    }

    fn close(&self) {
        let turn = {
            let mut state = self.lock();
            (state.shown, state.moved) = (false, false);
            state.turn += 1;
            state.turn
        };
        if let Some(desktop) = self.place.beside() {
            desktop.hide();
        }
        let app = self.app.clone();
        thread::spawn(move || {
            thread::sleep(REST);
            app.state::<Self>().forget(turn);
        });
    }

    fn forget(&self, turn: u64) {
        let state = self.lock();
        if state.turn != turn {
            return;
        }
        self.place.set_beside(None);
        if let Some(window) = self.app.get_webview_window(LABEL) {
            let _ = window.destroy();
        }
    }

    /// Alt+F4: que la página guarde primero lo que tenga, y ella misma se cierra. Se llama desde el hilo de las
    /// ventanas, así que no espera a nadie.
    pub fn ask_to_close(&self) {
        let app = self.app.clone();
        thread::spawn(move || {
            let canvas = app.state::<Self>();
            let turn = canvas.lock().turn;
            if let Some(page) = app.get_webview_window(LABEL) {
                tell(&page, "close", &json!(true));
            }
            thread::sleep(PATIENCE);
            if canvas.lock().turn == turn {
                canvas.close();
            }
        });
    }
}

/// Dónde se la puede poner: a la izquierda de la tarjeta o, si no cabe y al otro lado hay más sitio, a la derecha.
/// `wanted` dice cuánto quiere medir sabiendo el sitio que hay, todo en píxeles de la pantalla.
fn beside(card: Area, screen: Area, scale: f64, wanted: impl Fn((f64, f64)) -> (f64, f64)) -> Area {
    let gap = GAP * scale;
    let inside = Area { left: screen.left + gap, top: screen.top + gap, right: screen.right - gap, bottom: screen.bottom - gap };
    let tall = inside.bottom - inside.top;
    let rooms = [card.left - gap - inside.left, inside.right - card.right - gap];
    // Lo que mediría si hubiera toda la pantalla dice si a la izquierda está bien o es poco
    let whole = wanted((inside.right - inside.left, tall)).0;
    let left = rooms[0] >= whole || rooms[0] >= rooms[1];
    let room = (if left { rooms[0] } else { rooms[1] }).max(LEAST.0 * scale).min(inside.right - inside.left);
    let (width, height) = wanted((room, tall));
    let (width, height) = (width.min(room), height.min(tall));
    let x = if left { card.left - gap - width } else { card.right + gap };
    framed(x, card.top, width, height, inside, scale)
}

/// Otra cosa en una que la persona ya ha movido: cuelga de la misma esquina
fn hang(now: Area, screen: Area, scale: f64, wanted: impl Fn((f64, f64)) -> (f64, f64)) -> Area {
    let (gap, margin) = (GAP * scale, MARGIN * scale);
    let inside = Area { left: screen.left + gap, top: screen.top + gap, right: screen.right - gap, bottom: screen.bottom - gap };
    let room = (inside.right - inside.left, inside.bottom - inside.top);
    let (width, height) = wanted(room);
    framed(now.right - margin - width.min(room.0), now.top + margin, width.min(room.0), height.min(room.1), inside, scale)
}

/// La ventana entera, con su margen, para que lo que se ve quede ahí y dentro de la pantalla
fn framed(x: f64, y: f64, width: f64, height: f64, inside: Area, scale: f64) -> Area {
    let left = x.min(inside.right - width).max(inside.left).round();
    let top = y.min(inside.bottom - height).max(inside.top).round();
    let margin = (MARGIN * scale).round();
    Area { left: left - margin, top: top - margin, right: left + width.round() + margin, bottom: top + height.round() + margin }
}

/// Lo más grande que cabe una captura sin deformarla ni pasar de su tamaño
fn fit((width, height): (f64, f64), bar: f64, room: (f64, f64), scale: f64) -> (f64, f64) {
    let (width, height) = (width.max(1.0), height.max(1.0));
    let k = (room.0 / width).min((room.1 - bar) / height).min(1.0);
    ((width * k).max(LEAST.0 * scale), (height * k + bar).max(LEAST.1 * scale))
}

/// Cogida de esos bordes y movido el ratón eso. `edges` lleva `n`, `s`, `e` y `w`, como los cursores.
fn stretch(start: Area, edges: &str, (dx, dy): (f64, f64), scale: f64) -> Area {
    let (width, height) = ((LEAST.0 + 2.0 * MARGIN) * scale, (LEAST.1 + 2.0 * MARGIN) * scale);
    let mut next = start;
    if edges.contains('w') { next.left = (start.left + dx).min(start.right - width); }
    if edges.contains('e') { next.right = (start.right + dx).max(start.left + width); }
    if edges.contains('n') { next.top = (start.top + dy).min(start.bottom - height); }
    if edges.contains('s') { next.bottom = (start.bottom + dy).max(start.top + height); }
    next
}

/// Que siempre quede a mano la barra de arriba, aunque se la haya llevado casi fuera o esa pantalla ya no esté
pub fn reach(now: Area, screen: Area, scale: f64) -> Area {
    let (width, height, grip) = (now.right - now.left, now.bottom - now.top, 90.0 * scale);
    let left = now.left.clamp(screen.left + grip - width, screen.right - grip);
    let top = now.top.clamp(screen.top - MARGIN * scale, screen.bottom - grip);
    Area { left, top, right: left + width, bottom: top + height }
}

const SIZE: &str = "lienzo.json";

/// Lo que mide una nota, si la persona le ha cambiado el tamaño alguna vez
fn saved() -> Option<(f64, f64)> {
    let size: Value = serde_json::from_slice(&fs::read(data_dir().join(SIZE)).ok()?).ok()?;
    let of = |name: &str| size[name].as_f64().filter(|n| n.is_finite());
    Some((of("width")?.max(LEAST.0), of("height")?.max(LEAST.1)))
}

fn save((width, height): (f64, f64)) {
    let _ = fs::write(data_dir().join(SIZE), json!({ "width": width.round(), "height": height.round() }).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = Area { left: 0.0, top: 0.0, right: 1920.0, bottom: 1040.0 };

    fn card(left: f64, top: f64) -> Area {
        Area { left, top, right: left + 390.0, bottom: top + 420.0 }
    }

    /// Lo que se ve de ella
    fn seen(a: Area, scale: f64) -> Area {
        let m = MARGIN * scale;
        Area { left: a.left + m, top: a.top + m, right: a.right - m, bottom: a.bottom - m }
    }

    #[test]
    fn una_nota_sale_a_la_izquierda_a_la_altura_de_la_tarjeta() {
        let at = |card| seen(beside(card, SCREEN, 1.0, |_| NOTE), 1.0);
        assert_eq!(at(card(1500.0, 200.0)), Area { left: 988.0, top: 200.0, right: 1488.0, bottom: 840.0 });
        // Si está abajo del todo, sube lo justo para caber
        assert_eq!(at(card(1500.0, 600.0)).bottom, 1028.0);
        // Con la tarjeta pegada a la izquierda, al otro lado
        assert_eq!(at(card(20.0, 200.0)).left, 422.0);
    }

    #[test]
    fn una_captura_se_ve_lo_mas_grande_que_cabe_sin_deformarla() {
        let big = |card, size: (f64, f64)| seen(beside(card, SCREEN, 1.0, |room| fit(size, 40.0, room, 1.0)), 1.0);
        let a = big(card(1500.0, 100.0), (2560.0, 1440.0));
        assert_eq!((a.left, a.right), (12.0, 1488.0));
        assert!(((a.right - a.left) / (a.bottom - a.top - 40.0) - 16.0 / 9.0).abs() < 0.01, "{a:?}");
        // Una pequeña no se estira
        let b = big(card(1500.0, 100.0), (600.0, 400.0));
        assert_eq!((b.right - b.left, b.bottom - b.top), (600.0, 440.0));
        // Y una alta la limita el alto de la pantalla
        let c = big(card(1500.0, 100.0), (1080.0, 2400.0));
        assert_eq!((c.top, c.bottom), (12.0, 1028.0));
        // Con más sitio a la derecha y sin caber a la izquierda, va a la derecha
        assert!(big(card(500.0, 100.0), (2560.0, 1440.0)).left > 890.0);
    }

    #[test]
    fn no_se_sale_de_una_pantalla_pequena_ni_de_una_que_no_es_la_primera() {
        let small = Area { left: -1080.0, top: -300.0, right: 0.0, bottom: 1580.0 };
        for scale in [1.0, 1.5, 2.0] {
            for x in [-1080.0, -700.0, -400.0] {
                let a = seen(beside(card(x, 1300.0), small, scale, |_| (NOTE.0 * scale, NOTE.1 * scale)), scale);
                assert!(a.left >= small.left && a.right <= small.right && a.top >= small.top && a.bottom <= small.bottom, "{scale} {x}: {a:?}");
                assert!(a.right - a.left >= (LEAST.0 * scale).min(1000.0), "{scale} {x}: {a:?}");
            }
        }
    }

    #[test]
    fn otra_cosa_cuelga_de_la_misma_esquina_si_la_has_movido() {
        let now = Area { left: 300.0, top: 90.0, right: 820.0, bottom: 750.0 };
        let next = hang(now, SCREEN, 1.0, |room| fit((800.0, 500.0), 40.0, room, 1.0));
        // No cabe del todo hacia la izquierda: se queda a doce píxeles del borde
        assert_eq!(next, Area { left: 2.0, top: 90.0, right: 822.0, bottom: 650.0 });
    }

    #[test]
    fn al_estirarla_no_se_da_la_vuelta() {
        let start = Area { left: 100.0, top: 100.0, right: 700.0, bottom: 800.0 };
        assert_eq!(stretch(start, "se", (50.0, -20.0), 1.0), Area { right: 750.0, bottom: 780.0, ..start });
        assert_eq!(stretch(start, "w", (-40.0, 999.0), 1.0), Area { left: 60.0, ..start });
        assert_eq!(stretch(start, "nw", (5000.0, 5000.0), 1.0), Area { left: 340.0, top: 540.0, ..start });
    }

    #[test]
    fn la_barra_de_arriba_siempre_queda_a_mano() {
        let a = |left: f64, top: f64| Area { left, top, right: left + 500.0, bottom: top + 600.0 };
        assert_eq!(reach(a(300.0, 200.0), SCREEN, 1.0), a(300.0, 200.0));
        assert_eq!(reach(a(5000.0, -900.0), SCREEN, 1.0), a(1830.0, -10.0));
        assert_eq!(reach(a(-3000.0, 4000.0), SCREEN, 1.0), a(-410.0, 950.0));
    }
}
