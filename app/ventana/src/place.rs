//! Dónde está la ventana y qué partes de ella son Steerbar. Todo lo demás es transparente y
//! deja pasar el ratón a lo que haya detrás.
//!
//! La ventana ocupa todo el alto de la pantalla y se mueve de lado a lado. De arriba abajo es la
//! página la que mueve la tarjeta: así puede crecer hacia arriba sin que la ventana dé un salto.

use std::{fs, mem};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use steerbar_nucleo::{data_dir, note};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::WebviewWindow;

use crate::WIDTH;
use crate::desktop::{Area, Desktop};
use crate::frames::Clock;
use crate::gesture::{self, Event, Push};

/// Con el ratón a menos distancia que esta, se le sigue más de cerca
const NEAR: f64 = 200.0;
/// Lo que se espera a que la página coloque la tarjeta antes de enseñar la ventana sin ella
const PATIENCE: Duration = Duration::from_secs(10);

/// Donde la has dejado
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct Spot {
    /// La esquina de la ventana, en la pantalla
    x: f64,
    y: f64,
    /// De la tarjeta al borde de arriba o, si crece hacia arriba, al de abajo, en la página
    #[serde(default)]
    edge: f64,
    #[serde(default)]
    up: bool,
}

#[derive(Default)]
struct Inner {
    /// Zonas visibles, `[x, y, ancho, alto]` en píxeles de la página
    shape: Vec<[f64; 4]>,
    /// Mientras se arrastra: a qué distancia de su borde izquierdo está agarrada
    grab: Option<f64>,
    /// El ratón la atraviesa
    through: bool,
    spot: Spot,
}

pub struct Place {
    pub desktop: Desktop,
    /// Al cambiar la ventana, su hilo tiene que contestar: ese hilo no puede esperar a este cerrojo
    inner: Mutex<Inner>,
    /// Claude está usando la pantalla
    aside: AtomicBool,
    /// El usuario quiere que salga en sus capturas de pantalla
    captured: AtomicBool,
    gesture: AtomicBool,
    /// Mirar en internet si hay una versión nueva
    updates: AtomicBool,
    fixed: AtomicBool,
    reduced: AtomicBool,
    width: AtomicU32,
    follower: OnceLock<thread::Thread>,
    /// Le cuenta a la página lo que ella no ve: `mouse`, si tiene el ratón encima, porque cuando
    /// la atraviesa no le llega; y `front`, cuál de las aplicaciones que sigue tienes delante
    tell: Box<dyn Fn(&str, Value) + Send + Sync>,
}

impl Place {
    pub fn new(window: &WebviewWindow, tell: impl Fn(&str, Value) + Send + Sync + 'static) -> tauri::Result<Self> {
        let captured = load::<Value>(SETTINGS).is_some_and(|s| s["captured"] == true);
        let gesture = load::<bool>(GESTURE).unwrap_or(cfg!(windows));
        let updates = load::<bool>(UPDATES).unwrap_or(true);
        let fixed = load::<bool>(FIXED).unwrap_or(false);
        let place = Self { desktop: Desktop::new(window)?, inner: Mutex::default(), aside: false.into(), captured: captured.into(), gesture: gesture.into(), updates: updates.into(), fixed: fixed.into(), reduced: false.into(), width: 330.into(), follower: OnceLock::new(), tell: Box::new(tell) };
        place.desktop.capture(captured);
        place.restore(window)?;
        Ok(place)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Hasta que la página no coloca la tarjeta no hay nada que enseñar
    pub fn set_shape(&self, shape: Vec<[f64; 4]>) {
        let before = mem::replace(&mut self.lock().shape, shape);
        if before.is_empty() {
            self.desktop.show();
            note("Ventana abierta");
        }
    }

    /// Para escribir en ella. Apartada no lo coge: lo que se teclee puede ser del agente.
    pub fn focus(&self) {
        if !self.aside.load(Ordering::SeqCst) {
            self.desktop.focus();
        }
    }

    pub fn dictate(&self) {
        if !self.aside.load(Ordering::SeqCst) {
            self.desktop.dictate();
        }
    }

    /// Mientras Claude mira la pantalla o mueve el ratón, ni sale en su captura ni se lleva sus clics ni lo que teclee
    pub fn set_aside(&self, aside: bool) {
        self.aside.store(aside, Ordering::SeqCst);
        if aside {
            self.pass(&mut self.lock(), true);
            self.desktop.let_go();
        }
        self.desktop.capture(self.is_captured() && !aside);
    }

    pub fn is_captured(&self) -> bool {
        self.captured.load(Ordering::Relaxed)
    }

    // El servidor local no tiene un puerto fijo. Los alias y favoritos deben sobrevivir
    // a un reinicio sin escribir en los datos privados de Claude ni de ChatGPT.
    pub fn preferences(&self, value: Option<&Value>) -> Result<Value, String> {
        const PREFS: &str = "preferencias.json";
        if let Some(value) = value {
            let bytes = value.to_string();
            if !value.is_object() || bytes.len() > 262144 { return Err("Preferencias no válidas.".into()); }
            let dir = data_dir();
            let tmp = dir.join("preferencias.json.tmp");
            fs::write(&tmp, bytes).and_then(|_| fs::rename(&tmp, dir.join(PREFS)))
                .map_err(|_| "No se han podido guardar las preferencias.".to_string())?;
        }
        Ok(json!({ "value": load::<Value>(PREFS) }))
    }

    pub fn gestures(&self) -> bool { self.gesture.load(Ordering::Relaxed) }

    fn fixed(&self) -> bool { self.fixed.load(Ordering::Relaxed) }

    pub fn fix_position(&self, fixed: bool) -> Result<Value, String> {
        let dir = data_dir();
        let tmp = dir.join("posicion-fija.json.tmp");
        fs::write(&tmp, fixed.to_string()).and_then(|_| fs::rename(&tmp, dir.join(FIXED)))
            .map_err(|_| "No se ha podido guardar la posición fija.".to_string())?;
        self.fixed.store(fixed, Ordering::Relaxed);
        Ok(json!({ "fixed": fixed }))
    }

    pub fn set_gestures(&self, enabled: bool) {
        self.gesture.store(enabled, Ordering::Relaxed);
        save(GESTURE, &enabled);
    }

    pub fn updates(&self) -> bool { self.updates.load(Ordering::Relaxed) }

    pub fn set_updates(&self, enabled: bool) {
        self.updates.store(enabled, Ordering::Relaxed);
        save(UPDATES, &enabled);
    }

    pub fn reduced_motion(&self, reduced: bool) { self.reduced.store(reduced, Ordering::Relaxed); }

    fn can_push(&self) -> bool {
        !self.fixed() && self.gestures() && !self.aside.load(Ordering::Relaxed) && self.desktop.visible()
    }

    pub fn set_captured(&self, captured: bool) {
        self.captured.store(captured, Ordering::Relaxed);
        save(SETTINGS, &json!({ "captured": captured }));
        self.desktop.capture(captured && !self.aside.load(Ordering::SeqCst));
    }

    fn pass(&self, inner: &mut Inner, through: bool) {
        if inner.through != through {
            inner.through = through;
            self.desktop.let_through(through);
            (self.tell)("mouse", (!through).into());
        }
    }

    pub fn grab(&self, x: Option<f64>) {
        if self.fixed() { return; }
        if let (Some(cursor), Some(frame)) = (self.desktop.cursor(), self.desktop.frame()) {
            self.lock().grab = Some(x.filter(|p| (0.0..=WIDTH).contains(p))
                .unwrap_or_else(|| (cursor.0 - frame.left) / self.desktop.scale()));
            if let Some(worker) = self.follower.get() { worker.unpark(); }
        }
    }

    /// La página ha colocado la tarjeta de arriba abajo
    pub fn settle(&self, edge: f64, up: bool) -> Value {
        let mut inner = self.lock();
        inner.spot = Spot { edge, up, ..inner.spot };
        save(SPOT, &inner.spot);
        drop(inner);
        self.whereabouts()
    }

    fn card_width(&self) -> f64 { self.width.load(Ordering::Relaxed) as f64 }

    pub fn resize(&self, width: u64) {
        self.width.store(width.clamp(294, 400) as u32, Ordering::Relaxed);
        if let (Some(frame), Some(screen)) = (self.desktop.frame(), self.desktop.screen(None)) {
            let next = landing(frame.left, frame.right - frame.left, screen, self.desktop.scale(), self.card_width());
            if next != frame {
                self.desktop.put(next);
                let mut inner = self.lock();
                inner.spot = Spot { x: next.left, y: next.top, ..inner.spot };
                save(SPOT, &inner.spot);
            }
        }
    }

    pub fn mirror(&self) -> Value {
        if self.fixed() { return self.whereabouts(); }
        if let (Some(frame), Some(screen)) = (self.desktop.frame(), self.desktop.screen(None)) {
            let width = frame.right - frame.left;
            let next = landing(screen.left + screen.right - frame.right, width, screen, self.desktop.scale(), self.card_width());
            self.desktop.put(next);
            let mut inner = self.lock();
            inner.spot = Spot { x: next.left, y: next.top, ..inner.spot };
            save(SPOT, &inner.spot);
        }
        self.whereabouts()
    }

    /// Lo que la página necesita para colocarla: dónde estaba y dónde acaba la pantalla por los lados
    pub fn whereabouts(&self) -> Value {
        let Spot { edge, up, .. } = self.lock().spot;
        let sides = self.desktop.frame().zip(self.desktop.screen(None)).map(|(frame, screen)| {
            let scale = self.desktop.scale();
            ((screen.left - frame.left) / scale, (screen.right - frame.left) / scale)
        });
        json!({ "edge": edge, "up": up, "fixed": self.fixed(), "left": sides.map(|s| s.0), "right": sides.map(|s| s.1) })
    }

    /// Sigue al ratón para dejar pasar los clics fuera de la tarjeta y para arrastrarla
    pub fn follow(self: Arc<Self>) {
        let desktop = &self.desktop;
        let start = Instant::now();
        while self.lock().shape.is_empty() {
            if start.elapsed() > PATIENCE {
                note("La página no ha colocado la tarjeta");
                desktop.show();
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let owner = Arc::downgrade(&self);
        let _ = self.follower.set(thread::current());
        let mut clock = Clock::new();
        let events = gesture::watch(move || owner.upgrade().is_some_and(|place| place.can_push()));
        let mut push: Option<Push> = None;
        let mut previous: Option<(f64, Area, f64, bool, bool)> = None;
        let (mut foreground, mut fitted) = (0, Instant::now());
        loop {
            let started = Instant::now();
            let (Some(cursor), Some(frame)) = (desktop.cursor(), desktop.frame()) else {
                thread::sleep(Duration::from_millis(200));
                continue;
            };
            let (scale, grab) = (desktop.scale(), self.lock().grab);
            for event in events.try_iter() {
                match event {
                    Event::Start(point, time) if grab.is_none() && !self.fixed() => {
                        if let Some((dy, _, _, _, _)) = previous.take() {
                            // Un segundo clic puede cortar el vuelo sin iniciar otro gesto.
                            (self.tell)("nudge", json!({ "dy": dy, "last": true }));
                        }
                        clock.idle();
                        let spot = self.lock().spot;
                        let anchor = if spot.up { frame.bottom - spot.edge * scale } else { frame.top + spot.edge * scale };
                        push = Some(Push::new(point, time, frame, anchor, scale));
                    }
                    Event::End(point, time) => if let Some(p) = &mut push {
                        p.release(point, time, !self.reduced.load(Ordering::Relaxed));
                    },
                    _ => {}
                }
            }
            if let Some(p) = &mut push {
                let now = Instant::now();
                let ((dx, dy), done) = p.tick(cursor, now);
                let stop = done || grab.is_some() || !self.can_push() || (p.released() && desktop.button_down());
                let mut display = frame;
                if p.moving() && !self.fixed() {
                    let width = frame.right - frame.left;
                    let x = p.frame.left + dx;
                    let (mx, my) = p.monitor_delta((dx, dy));
                    let target = (p.frame.left + mx + width / 2.0, p.anchor_y + my);
                    if let Some(screen) = desktop.screen(Some(target)) {
                        display = screen;
                        let next = landing(x, width, screen, scale, self.card_width());
                        if next != frame { desktop.put(next); }
                        if stop {
                            let mut inner = self.lock();
                            inner.spot = Spot { x: next.left, y: next.top, ..inner.spot };
                            save(SPOT, &inner.spot);
                        }
                        let (vx, vy) = p.velocity(now);
                        // La horizontal ya la ha movido Windows. Durante el viaje solo
                        // hay que pintar de nuevo si cambia la altura o hay un impacto.
                        let offset = (p.frame.top + dy - screen.top) / p.scale;
                        let at_edge = (next.left - x).abs() > 0.5;
                        let sample = (offset.round(), screen, scale, at_edge, p.released());
                        if stop || previous != Some(sample) {
                            let first = previous.is_none();
                            previous = Some(sample);
                            (self.tell)("nudge", json!({
                                "dy": offset, "first": first, "last": stop,
                                "vx": vx, "vy": vy, "left": (screen.left - next.left) / scale,
                                "right": (screen.right - next.left) / scale
                            }));
                        }
                    } else if stop && let Some((dy, _, _, _, _)) = previous {
                        // Si el monitor desaparece justo al soltar, recuperar las barras.
                        (self.tell)("nudge", json!({ "dy": dy, "last": true }));
                    }
                }
                if stop { push = None; previous = None; clock.idle(); }
                else { clock.wait(display, started); }
                continue;
            }
            if let Some(dx) = grab {
                let screen = desktop.screen(Some(cursor)).unwrap_or(frame);
                let next = landing(cursor.0 - dx * scale, frame.right - frame.left, screen, scale, self.card_width());
                let fixed = self.fixed();
                let next = if fixed { frame } else { next };
                if next != frame { desktop.put(next); }
                if desktop.button_down() && !fixed {
                    clock.wait(screen, started);
                } else {
                    clock.idle();
                    let mut inner = self.lock();
                    inner.grab = None;
                    inner.spot = Spot { x: next.left, y: next.top, ..inner.spot };
                    save(SPOT, &inner.spot);
                    drop(inner);
                    (self.tell)("landed", self.whereabouts());
                }
                continue;
            }
            // La pantalla puede cambiar de tamaño, desenchufarse, o la barra de tareas cambiar de lado
            if fitted.elapsed() > Duration::from_secs(1) {
                fitted = Instant::now();
                if let Some(place) = desktop.screen(None).map(|screen| landing(frame.left, frame.right - frame.left, screen, scale, self.card_width())).filter(|place| *place != frame) {
                    desktop.put(place);
                    (self.tell)("landed", self.whereabouts());
                }
            }
            let mut inner = self.lock();
            let far = distance(&inner.shape, (cursor.0 - frame.left) / scale, (cursor.1 - frame.top) / scale);
            // Con el botón pulsado no se cambia: podría estar moviendo una barra o seleccionando texto
            if !self.aside.load(Ordering::SeqCst) && !desktop.button_down() {
                self.pass(&mut inner, far > 0.0);
            }
            drop(inner);
            // Un juego a pantalla completa puede ponerse también siempre encima al pasar a él
            let now = desktop.foreground();
            if now != foreground {
                foreground = now;
                desktop.raise();
                (self.tell)("front", desktop.program(now).map_or("", |name| app_of(&name)).into());
            }
            thread::park_timeout(Duration::from_millis(if far < NEAR { 12 } else { 60 }));
        }
    }

    /// La deja donde estaba o, si esa pantalla ya no existe, en la más cercana. La primera vez,
    /// arriba a la derecha.
    fn restore(&self, window: &WebviewWindow) -> tauri::Result<()> {
        let scale = self.desktop.scale();
        let width = WIDTH * scale;
        let saved = load::<Spot>(SPOT);
        let spot = saved.unwrap_or_else(|| Spot { x: f64::MAX, ..Spot::default() });
        self.lock().spot = spot;
        let screen = match saved {
            Some(Spot { x, y, .. }) => self.desktop.screen(Some((x + width / 2.0, y + 60.0))),
            None => window.primary_monitor()?.and_then(|m| self.desktop.screen(Some((m.position().x.into(), m.position().y.into())))),
        };
        if let Some(screen) = screen {
            let x = if saved.is_some() { spot.x } else { screen.right - width };
            self.desktop.put(landing(x, width, screen, scale, self.card_width()));
        }
        Ok(())
    }
}

/// Todo el alto de la pantalla, desde ese borde izquierdo
fn column(x: f64, width: f64, screen: Area) -> Area {
    Area { left: x.round(), right: x.round() + width, ..screen }
}

/// Solo los márgenes transparentes de la ventana pueden salir del área de trabajo.
fn landing(x: f64, width: f64, screen: Area, scale: f64, card: f64) -> Area {
    let margin = (width - card * scale) / 2.0 - 12.0 * scale;
    let first = screen.left - margin;
    let last = (screen.right - width + margin).max(first);
    column(x.clamp(first, last), width, screen)
}

/// Distancia del ratón a la zona visible más cercana, en píxeles de la página
fn distance(shape: &[[f64; 4]], x: f64, y: f64) -> f64 {
    shape
        .iter()
        .map(|[left, top, width, height]| {
            let dx = (left - x).max(x - (left + width)).max(0.0);
            let dy = (top - y).max(y - (top + height)).max(0.0);
            dx.hypot(dy)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Cuál de las aplicaciones que sigue Steerbar es ese programa
fn app_of(program: &str) -> &'static str {
    match &*program.to_ascii_lowercase() {
        "claude.exe" => "claude",
        "chatgpt.exe" => "chatgpt",
        _ => "",
    }
}

const SETTINGS: &str = "ajustes.json";
const GESTURE: &str = "gesto.json";
const UPDATES: &str = "versiones.json";
const FIXED: &str = "posicion-fija.json";
const SPOT: &str = "ventana.json";

fn load<T: DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_str(&fs::read_to_string(data_dir().join(name)).ok()?).ok()
}

fn save(name: &str, value: &impl Serialize) {
    let _ = fs::write(data_dir().join(name), json!(value).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_raton_dentro_y_fuera_de_la_tarjeta() {
        let shape = [[26.0, 26.0, 200.0, 40.0], [26.0, 66.0, 330.0, 200.0]];
        assert_eq!(distance(&shape, 100.0, 100.0), 0.0);
        assert_eq!(distance(&shape, 300.0, 50.0), 16.0);
        assert_eq!(distance(&shape, 26.0, 270.0), 4.0);
        assert_eq!(distance(&[], 1.0, 1.0), f64::INFINITY);
    }

    #[test]
    fn el_empujon_respeta_ambos_bordes_en_una_pantalla_a_la_izquierda() {
        let screen = Area { left: -1920.0, top: -30.0, right: 0.0, bottom: 1050.0 };
        assert_eq!(landing(-2400.0, 741.0, screen, 1.5, 330.0).left, -2025.0);
        assert_eq!(landing(-50.0, 741.0, screen, 1.5, 330.0).right, 105.0);
        assert_eq!(landing(-950.0, 494.0, screen, 1.0, 330.0).left, -950.0);
        assert_eq!(landing(-50.0, 564.0, screen, 1.0, 400.0).right, 70.0);
        assert_eq!(landing(-2300.0, 564.0, screen, 1.0, 294.0).left, -2043.0);
    }

    #[test]
    fn ocupa_el_alto_de_la_pantalla_y_no_se_pierde_por_los_lados() {
        let screen = Area { left: 1920.0, top: -200.0, right: 4480.0, bottom: 1200.0 };
        let at = |x: f64| landing(x, 494.0, screen, 1.0, 330.0);
        assert_eq!(at(2000.0), Area { left: 2000.0, right: 2494.0, ..screen });
        assert_eq!(at(0.0).left + 82.0, screen.left + 12.0);
        assert_eq!(at(9000.0).right - 82.0, screen.right - 12.0);
    }

    #[test]
    fn entiende_la_posicion_que_guardaba_la_version_anterior() {
        let spot: Spot = serde_json::from_str(r#"{"x":3.0,"y":0.0}"#).unwrap();
        assert_eq!((spot.x, spot.y, spot.edge, spot.up), (3.0, 0.0, 0.0, false));
    }
}
