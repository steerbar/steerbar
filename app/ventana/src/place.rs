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

use crate::canvas::reach;
use crate::WIDTH;
use crate::desktop::{Area, Desktop};
use crate::frames::Clock;
use crate::gesture::{self, Event, Push};

/// Con el ratón a menos distancia que esta, se le sigue más de cerca
const NEAR: f64 = 200.0;
/// Lo que se espera a que la página coloque la tarjeta antes de enseñar la ventana sin ella
const PATIENCE: Duration = Duration::from_secs(10);
/// How long the page takes to hide the face before it moves to another screen
const HOP: Duration = Duration::from_millis(32);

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
    /// How far the collapsed face moves away from the card's corner, if you placed the face itself
    #[serde(default)]
    pin: Option<f64>,
    /// How wide the window was, in page pixels
    #[serde(default = "before")]
    wide: f64,
}

/// The 1.0.2 window, which didn't save it
fn before() -> f64 {
    564.0
}

impl Spot {
    /// If the window had a different width, the card, which is centered, stays where it was
    fn fitted(self, scale: f64) -> Self {
        Self { x: self.x - (WIDTH - self.wide) / 2.0 * scale, wide: WIDTH, ..self }
    }
}

#[derive(Default)]
struct Inner {
    /// Zonas visibles, `[x, y, ancho, alto]` en píxeles de la página
    shape: Vec<[f64; 4]>,
    /// How far the collapsed face can move without leaving the width of the card. When open, not at all.
    slack: f64,
    /// Mientras se arrastra: a qué distancia de su borde izquierdo está agarrada
    grab: Option<f64>,
    /// El ratón la atraviesa
    through: bool,
    spot: Spot,
}

pub struct Place {
    pub desktop: Desktop,
    /// La ventana del lienzo, mientras la haya. Cumple lo mismo que la tarjeta.
    beside: Mutex<Option<Arc<Desktop>>>,
    /// Al cambiar la ventana, su hilo tiene que contestar: ese hilo no puede esperar a este cerrojo
    inner: Mutex<Inner>,
    /// Claude está usando la pantalla
    aside: AtomicBool,
    /// El usuario quiere que salga en sus capturas de pantalla
    captured: AtomicBool,
    /// Se está copiando un recorte
    snipping: AtomicBool,
    /// Quien cambia si sale en las capturas, de uno en uno: tiene que quedar lo que diga el último
    covering: Mutex<()>,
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
    /// Le cuenta al plugin que pinte detrás si la tarjeta sale en las capturas, y espera a que él haga lo mismo
    behind: Box<dyn Fn(bool) + Send + Sync>,
}

impl Place {
    pub fn new(window: &WebviewWindow, tell: impl Fn(&str, Value) + Send + Sync + 'static, behind: impl Fn(bool) + Send + Sync + 'static) -> tauri::Result<Self> {
        let captured = load::<Value>(SETTINGS).is_some_and(|s| s["captured"] == true);
        let gesture = load::<bool>(GESTURE).unwrap_or(cfg!(windows));
        let updates = load::<bool>(UPDATES).unwrap_or(true);
        let fixed = load::<bool>(FIXED).unwrap_or(false);
        // With a different width it wouldn't go back to the exact spot next to the edge
        let width = load::<Value>(PREFS).and_then(|p| p["width"].as_f64()).unwrap_or(330.0).clamp(294.0, 400.0) as u32;
        let place = Self { desktop: Desktop::new(window)?, beside: Mutex::default(), inner: Mutex::default(), aside: false.into(), captured: captured.into(), snipping: false.into(), covering: Mutex::default(), gesture: gesture.into(), updates: updates.into(), fixed: fixed.into(), reduced: false.into(), width: width.into(), follower: OnceLock::new(), tell: Box::new(tell), behind: Box::new(behind) };
        place.desktop.capture(captured);
        (place.behind)(captured);
        place.restore(window)?;
        Ok(place)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Hasta que la página no coloca la tarjeta no hay nada que enseñar
    pub fn set_shape(&self, shape: Vec<[f64; 4]>, slack: f64) {
        let mut inner = self.lock();
        inner.slack = slack.clamp(0.0, self.card_width() - FACE);
        let before = mem::replace(&mut inner.shape, shape);
        drop(inner);
        if before.is_empty() {
            self.desktop.show();
            note("Ventana abierta");
        }
    }

    pub fn beside(&self) -> Option<Arc<Desktop>> {
        self.beside.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Ya hay lienzo o, sin nada, se ha ido
    pub fn set_beside(&self, other: Option<Arc<Desktop>>) {
        if let Some(other) = &other {
            other.let_through(self.aside.load(Ordering::SeqCst));
        }
        *self.beside.lock().unwrap_or_else(|e| e.into_inner()) = other;
        self.uncover();
    }

    /// Lo que ocupa la tarjeta con todo lo que se le ve alrededor, su pantalla y su escala. Escondida no ocupa
    /// nada: es la esquina de arriba a la derecha.
    pub fn card(&self) -> Option<(Area, Area, f64)> {
        let (frame, scale) = (self.desktop.frame()?, self.desktop.scale());
        let shape = if self.desktop.visible() { self.lock().shape.clone() } else { Vec::new() };
        let Some(seen) = around(&shape) else {
            let screen = self.desktop.screen(None)?;
            return Some((Area { left: screen.right, bottom: screen.top, ..screen }, screen, scale));
        };
        let card = Area { left: frame.left + seen.left * scale, top: frame.top + seen.top * scale, right: frame.left + seen.right * scale, bottom: frame.top + seen.bottom * scale };
        let screen = self.desktop.screen(Some(((card.left + card.right) / 2.0, (card.top + card.bottom) / 2.0)))?;
        Some((card, screen, scale))
    }

    /// Para escribir en ella. Apartada no lo coge: lo que se teclee puede ser del agente.
    pub fn focus(&self) {
        if !self.aside.load(Ordering::SeqCst) {
            self.desktop.focus(self.beside().as_deref());
        }
    }

    /// Para escribir en el lienzo
    pub fn focus_beside(&self) {
        if !self.aside.load(Ordering::SeqCst) && let Some(beside) = self.beside() {
            beside.focus(Some(&self.desktop));
        }
    }

    pub fn dictate(&self) {
        if !self.aside.load(Ordering::SeqCst) {
            self.desktop.dictate(self.beside().as_deref());
        }
    }

    /// Mientras Claude mira la pantalla o mueve el ratón, ni sale en su captura ni se lleva sus clics ni lo que teclee
    pub fn set_aside(&self, aside: bool) {
        self.aside.store(aside, Ordering::SeqCst);
        if aside {
            self.pass(&mut self.lock(), true);
            self.desktop.let_go();
        }
        if let Some(beside) = self.beside() {
            beside.let_through(aside);
            if aside {
                beside.let_go();
            }
        }
        self.uncover();
    }

    /// Detrás de qué ventana puede pintar un plugin. Escondida, de ninguna; mientras se copia un recorte no cuenta,
    /// porque vuelve enseguida.
    pub fn backdrop_target(&self) -> isize {
        if self.desktop.visible() || self.snipping.load(Ordering::SeqCst) { self.desktop.handle() } else { 0 }
    }

    /// Hace algo con la tarjeta y el lienzo escondidos. Lo que un plugin pinte detrás es de otro programa, y sigue
    /// en la pantalla: ese deja de salir en las capturas.
    pub fn unseen<T>(&self, act: impl FnOnce() -> T) -> T {
        let (card, beside) = (self.desktop.visible(), self.beside().filter(|beside| beside.visible()));
        let snipping = |yes| {
            self.snipping.store(yes, Ordering::SeqCst);
            self.uncover();
        };
        if card {
            snipping(true);
            self.desktop.hide();
        }
        if let Some(beside) = &beside {
            beside.hide();
        }
        let done = act();
        if let Some(beside) = &beside {
            beside.show();
        }
        if card {
            self.desktop.show();
            snipping(false);
        }
        done
    }

    /// Sale en las capturas si el usuario quiere, menos en las que hace un agente y en los recortes de la tarjeta.
    /// Al volver ya está hecho, también con lo que pinte detrás un plugin.
    fn uncover(&self) {
        let _turn = self.covering.lock().unwrap_or_else(|e| e.into_inner());
        let yes = self.is_captured() && !self.aside.load(Ordering::SeqCst) && !self.snipping.load(Ordering::SeqCst);
        let before = self.desktop.is_captured();
        self.desktop.capture(yes);
        if let Some(beside) = self.beside() {
            beside.capture(yes);
        }
        if yes != before {
            (self.behind)(yes);
        }
    }

    pub fn is_captured(&self) -> bool {
        self.captured.load(Ordering::Relaxed)
    }

    // The local server doesn't have a fixed port. The names you give and the size have to survive a restart
    // without writing to Claude's or ChatGPT's private data.
    pub fn preferences(&self, value: Option<&Value>) -> Result<Value, String> {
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
        self.uncover();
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
        if let (Some(cursor), Some(frame), Some(screen)) = (self.desktop.cursor(), self.desktop.frame(), self.desktop.screen(None)) {
            let scale = self.desktop.scale();
            let mut inner = self.lock();
            inner.grab = Some(x.filter(|p| (0.0..=WIDTH).contains(p))
                .unwrap_or_else(|| (cursor.0 - frame.left) / scale) - self.pin(&inner, frame, screen, scale));
            drop(inner);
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

    /// How far the collapsed face is moved away right now
    fn pin(&self, inner: &Inner, frame: Area, screen: Area, scale: f64) -> f64 {
        inner.spot.pin.unwrap_or_else(|| beside(frame, screen, scale, self.card_width())).min(inner.slack)
    }

    pub fn resize(&self, width: u64) {
        let width = width.clamp(294, 400) as u32;
        if self.width.swap(width, Ordering::Relaxed) != width { self.lock().spot.pin = None; }
        if let (Some(frame), Some(screen)) = (self.desktop.frame(), self.desktop.screen(None)) {
            let next = landing(frame.left, frame.right - frame.left, screen, self.desktop.scale(), self.card_width());
            if next != frame {
                self.desktop.put(next);
                let mut inner = self.lock();
                inner.spot = Spot { x: next.left, y: next.top, pin: None, ..inner.spot };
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
            inner.spot = Spot { x: next.left, y: next.top, pin: None, ..inner.spot };
            save(SPOT, &inner.spot);
        }
        self.whereabouts()
    }

    /// Lo que la página necesita para colocarla: dónde estaba y dónde acaba la pantalla por los lados
    pub fn whereabouts(&self) -> Value {
        let Spot { edge, up, pin, .. } = self.lock().spot;
        let sides = self.desktop.frame().zip(self.desktop.screen(None)).map(|(frame, screen)| {
            let scale = self.desktop.scale();
            ((screen.left - frame.left) / scale, (screen.right - frame.left) / scale, beside(frame, screen, scale, self.card_width()))
        });
        json!({ "edge": edge, "up": up, "fixed": self.fixed(), "left": sides.map(|s| s.0), "right": sides.map(|s| s.1), "pin": pin.or(sides.map(|s| s.2)) })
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
        let mut previous: Option<(f64, Area, f64, f64, bool, bool)> = None;
        let (mut foreground, mut fitted, mut leaned) = (0, Instant::now(), f64::NAN);
        loop {
            let started = Instant::now();
            let (Some(cursor), Some(frame)) = (desktop.cursor(), desktop.frame()) else {
                thread::sleep(Duration::from_millis(200));
                continue;
            };
            let scale = desktop.scale();
            let (grab, slack) = { let inner = self.lock(); (inner.grab, inner.slack) };
            for event in events.try_iter() {
                match event {
                    Event::Start(point, time) if grab.is_none() && !self.fixed() => {
                        if let Some((dy, ..)) = previous.take() {
                            // Un segundo clic puede cortar el vuelo sin iniciar otro gesto.
                            (self.tell)("nudge", json!({ "dy": dy, "last": true }));
                        }
                        clock.idle();
                        let inner = self.lock();
                        let spot = inner.spot;
                        let pin = desktop.screen(None).map_or(0.0, |screen| self.pin(&inner, frame, screen, scale));
                        drop(inner);
                        let anchor = if spot.up { frame.bottom - spot.edge * scale } else { frame.top + spot.edge * scale };
                        push = Some(Push::new(point, time, Area { left: frame.left + pin * scale, ..frame }, anchor, scale));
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
                    let x = p.frame.left + dx;
                    let (mx, my) = p.monitor_delta((dx, dy));
                    // The center of what is visible: the card or, when collapsed, the face
                    let target = (p.frame.left + mx + (WIDTH - slack) / 2.0 * scale, p.anchor_y + my);
                    if let Some(screen) = desktop.screen(Some(target)) {
                        display = screen;
                        let (next, pin) = self.carry(x, frame, screen, scale, stop);
                        let (vx, vy) = p.velocity(now);
                        // La horizontal ya la ha movido Windows. Durante el viaje solo
                        // hay que pintar de nuevo si cambia la altura o hay un impacto.
                        let offset = (p.frame.top + dy - screen.top) / p.scale;
                        let at_edge = (next.left + pin * scale - x).abs() > scale;
                        let sample = (offset.round(), screen, scale, pin, at_edge, p.released());
                        if stop || previous != Some(sample) {
                            let first = previous.is_none();
                            previous = Some(sample);
                            (self.tell)("nudge", json!({
                                "dy": offset, "first": first, "last": stop,
                                "vx": vx, "vy": vy, "left": (screen.left - next.left) / scale,
                                "right": (screen.right - next.left) / scale,
                                "pin": if slack > 0.0 { pin } else { beside(next, screen, scale, self.card_width()) }
                            }));
                        }
                    } else if stop && let Some((dy, ..)) = previous {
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
                let held = desktop.button_down() && !self.fixed();
                if !self.fixed() {
                    let (_, pin) = self.carry(cursor.0 - dx * scale, frame, screen, scale, !held);
                    if slack > 0.0 && leaned != pin { (self.tell)("slide", json!({ "pin": pin })); }
                    leaned = pin;
                }
                if held {
                    clock.wait(screen, started);
                } else {
                    clock.idle();
                    leaned = f64::NAN;
                    self.lock().grab = None;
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
                if let Some(beside) = self.beside().filter(|beside| beside.visible() && !beside.button_down())
                    && let (Some(frame), Some(screen)) = (beside.frame(), beside.screen(None))
                {
                    let back = reach(frame, screen, beside.scale());
                    if back != frame { beside.put(back); }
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
                if let Some(beside) = self.beside() { beside.raise(); }
                desktop.raise();
                (self.tell)("front", desktop.program(now).map_or("", |name| app_of(&name)).into());
            }
            thread::park_timeout(Duration::from_millis(if far < NEAR { 12 } else { 60 }));
        }
    }

    /// Takes what is being dragged to `x`, which is where the window would go without moving the face. Returns
    /// where the window ended up and how far the face is moved away.
    fn carry(&self, x: f64, frame: Area, screen: Area, scale: f64, done: bool) -> (Area, f64) {
        let card = self.card_width();
        let mut inner = self.lock();
        let (slack, before) = (inner.slack, self.pin(&inner, frame, screen, scale));
        let (next, pin) = lean(x, frame, before, slack, screen, scale, card);
        // Against the edge, it stays there even if its width changes, as when “Ready to Create” appears
        let kept = (slack > 0.0).then_some(if pin >= slack { card - FACE } else { pin });
        inner.spot = Spot { x: next.left, y: next.top, pin: kept, ..inner.spot };
        if done { save(SPOT, &inner.spot); }
        drop(inner);
        // When moving to another screen the window goes one way and the face the other: it stays hidden until
        // both are in place
        let hop = (pin - before) * (next.left - frame.left) < 0.0 && (pin - before).abs() > 2.0;
        if hop {
            (self.tell)("slide", json!({ "pin": pin, "hop": true }));
            thread::sleep(HOP);
        }
        if next != frame { self.desktop.put(next); }
        if hop { (self.tell)("slide", json!({ "pin": pin })); }
        (next, pin)
    }

    /// La deja donde estaba o, si esa pantalla ya no existe, en la más cercana. La primera vez,
    /// arriba a la derecha.
    fn restore(&self, window: &WebviewWindow) -> tauri::Result<()> {
        let scale = self.desktop.scale();
        let width = WIDTH * scale;
        let saved = load::<Spot>(SPOT).map(|s| s.fitted(scale));
        let spot = saved.unwrap_or_else(|| Spot { x: f64::MAX, wide: WIDTH, ..Spot::default() });
        self.lock().spot = spot;
        let screen = match saved {
            Some(Spot { x, y, .. }) => self.desktop.screen(Some((x + width / 2.0, y + 60.0))),
            None => window.primary_monitor()?.and_then(|m| self.desktop.screen(Some((m.position().x.into(), m.position().y.into())))),
        };
        if let Some(screen) = screen {
            // The first time, room is left for the bar between the card and the edge
            let x = if saved.is_some() { spot.x } else { screen.right - width / 2.0 - 282.0 * scale };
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

/// The collapsed face, in page pixels (app.css)
const FACE: f64 = 56.0;

/// The window stays where the whole card fits, so the last stretch to the right edge is done by the face inside
/// it. Only one thing moves at a time: the page finds out a moment after the window does, and moving both at
/// once would look like a jump.
fn lean(x: f64, now: Area, pin: f64, slack: f64, screen: Area, scale: f64, card: f64) -> (Area, f64) {
    let put = |x| landing(x, now.right - now.left, screen, scale, card);
    let kept = if now.left >= put(f64::MIN).left && now.left < put(f64::MAX).left { pin * scale } else { 0.0 };
    let next = put(x - kept);
    (next, ((x - next.left) / scale).round().clamp(0.0, slack))
}

/// If what you moved is the card, the face gets closer to the right edge depending on how close the card is
fn beside(frame: Area, screen: Area, scale: f64, card: f64) -> f64 {
    let gap = (screen.right - frame.left) / scale - (WIDTH + card) / 2.0;
    (card - FACE - (gap - 12.0)).clamp(0.0, card - FACE)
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

/// Lo que ocupan todas esas zonas juntas, en píxeles de la página
fn around(shape: &[[f64; 4]]) -> Option<Area> {
    shape.iter().filter(|[_, _, width, height]| *width > 0.0 && *height > 0.0).map(|[left, top, width, height]| Area { left: *left, top: *top, right: left + width, bottom: top + height })
        .reduce(|a, b| Area { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) })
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
const PREFS: &str = "preferencias.json";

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
        assert_eq!(around(&shape), Some(Area { left: 26.0, top: 26.0, right: 356.0, bottom: 266.0 }));
        assert_eq!(around(&[[5.0, 5.0, 0.0, 9.0]]), None);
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
        assert_eq!((spot.x, spot.y, spot.edge, spot.up, spot.pin), (3.0, 0.0, 0.0, false, None));
    }

    #[test]
    fn the_card_stays_put_when_the_window_width_changes() {
        for scale in [1.0, 1.5] {
            let old: Spot = serde_json::from_str(r#"{"x":900.0,"y":0.0,"edge":12.0}"#).unwrap();
            let new = old.fitted(scale);
            assert_eq!(new.x + WIDTH / 2.0 * scale, 900.0 + 282.0 * scale);
            let again: Spot = serde_json::from_str(&serde_json::to_string(&new).unwrap()).unwrap();
            assert_eq!((again.fitted(scale).x, again.edge), (new.x, 12.0), "it is only corrected once");
        }
    }

    /// The face, step by step, from one side to the other: `[window, face inside it]`
    fn walk(from: (f64, f64), to: impl Iterator<Item = f64>, scale: f64, card: f64) -> Vec<(f64, f64)> {
        let screen = Area { left: 0.0, top: 0.0, right: 1920.0, bottom: 1080.0 };
        let width = WIDTH * scale;
        let (mut left, mut pin) = from;
        to.map(|x| {
            let now = Area { left, right: left + width, ..screen };
            let (next, moved) = lean(x, now, pin, card - FACE, screen, scale, card);
            (left, pin) = (next.left, moved);
            (left, pin)
        }).collect()
    }

    #[test]
    fn the_face_reaches_the_right_edge_without_jumping() {
        for (scale, card) in [(1.0, 330.0), (1.25, 294.0), (1.5, 400.0)] {
            let inset = (WIDTH - card) / 2.0 * scale;
            let last = 1920.0 - (12.0 + FACE) * scale - inset;
            for from in [(500.0, 0.0), (900.0, 40.0)] {
                let start = from.0 + from.1 * scale;
                let steps = ((last - start) as i32 + 60) / 3;
                let right = (0..=steps).map(|n| start + f64::from(n * 3));
                let there = walk(from, right.clone(), scale, card);
                let back = walk(*there.last().unwrap(), right.clone().rev(), scale, card);
                for (x, (left, pin)) in right.clone().zip(&there).chain(right.rev().zip(&back)) {
                    // Where the hand is, up to the edge margin
                    assert!((left + pin * scale - x.min(last)).abs() <= scale, "{x}: {left} + {pin}");
                }
                assert_eq!(there.last().unwrap().1, card - FACE);
                for pair in there.windows(2).chain(back.windows(2)) {
                    let (a, b) = (pair[0], pair[1]);
                    // A single step may be shared between the two; one is never swapped for the other
                    assert!((a.0 - b.0).abs() <= 4.0 && (a.1 - b.1).abs() <= 4.0, "{a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn changing_screen_does_not_carry_over_how_far_the_face_was() {
        let right = Area { left: 1920.0, top: -512.0, right: 3000.0, bottom: 1408.0 };
        let now = Area { left: 1461.0, right: 2025.0, ..right };
        let (next, pin) = lean(2400.0, now, 274.0, 274.0, right, 1.0, 330.0);
        assert_eq!((next.left, pin), (2400.0, 0.0));
    }

    #[test]
    fn the_face_gets_closer_like_the_card() {
        let screen = Area { left: 0.0, top: 0.0, right: 1920.0, bottom: 1080.0 };
        let at = |gap: f64| beside(landing(1920.0 - (WIDTH + 330.0) / 2.0 - gap, WIDTH, screen, 1.0, 330.0), screen, 1.0, 330.0);
        assert_eq!([at(12.0), at(112.0), at(286.0), at(900.0)], [274.0, 174.0, 0.0, 0.0]);
    }
}
