//! Empujón global. El atajo solo reserva Mayús + botón derecho mientras la barra es visible.
//! La posición se calcula por desplazamiento, incluso al empezar en otra pantalla.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::desktop::Area;

pub type Point = (f64, f64);
const GLIDE_MS: f64 = 480.0;
const MAX_TRAVEL: f64 = 380.0;

pub enum Event {
    Start(Point, Instant),
    End(Point, Instant),
}

pub struct Push {
    pub frame: Area,
    pub anchor_y: f64,
    pub scale: f64,
    start: Point,
    samples: VecDeque<(Point, Instant)>,
    coast: Option<(Point, Point, Instant)>,
    moved: bool,
}

impl Push {
    pub fn new(start: Point, time: Instant, frame: Area, anchor_y: f64, scale: f64) -> Self {
        Self { frame, anchor_y, scale, start, samples: VecDeque::from([(start, time)]), coast: None, moved: false }
    }

    fn sample(&mut self, p: Point, time: Instant) {
        while self.samples.front().is_some_and(|(_, at)| time.saturating_duration_since(*at) > Duration::from_millis(85)) {
            self.samples.pop_front();
        }
        self.moved |= (p.0 - self.start.0).hypot(p.1 - self.start.1) >= 5.0 * self.scale;
        self.samples.push_back((p, time));
    }

    pub fn release(&mut self, end: Point, time: Instant, motion: bool) {
        self.sample(end, time);
        let (p, at) = self.samples[0];
        let ms = (time.saturating_duration_since(at).as_secs_f64() * 1000.0).max(16.0);
        let (vx, vy) = ((end.0 - p.0) / ms, (end.1 - p.1) / ms);
        let speed = vx.hypot(vy);
        // Soltar despacio o detener el puntero antes de soltar permite colocarla al píxel.
        // El inicio de la curva cúbica mantiene la velocidad que llevaba la mano.
        let gain = if motion && speed > 0.18 * self.scale { (MAX_TRAVEL * self.scale / speed).min(GLIDE_MS / 3.0) } else { 0.0 };
        self.coast = Some((end, (vx * gain, vy * gain), time));
    }

    /// Desplazamiento en píxeles físicos, y si ha terminado el gesto.
    pub fn tick(&mut self, cursor: Point, now: Instant) -> (Point, bool) {
        let (p, last) = if let Some((end, extra, at)) = self.coast {
            let t = (now.saturating_duration_since(at).as_secs_f64() * 1000.0 / GLIDE_MS).min(1.0);
            let k = 1.0 - (1.0 - t).powi(3);
            ((end.0 + extra.0 * k, end.1 + extra.1 * k), t == 1.0 || extra == (0.0, 0.0) || !self.moved)
        } else {
            self.sample(cursor, now);
            (cursor, false)
        };
        if !self.moved { return ((0.0, 0.0), last); }
        ((p.0 - self.start.0, p.1 - self.start.1), last)
    }

    pub fn moving(&self) -> bool { self.moved }
    pub fn released(&self) -> bool { self.coast.is_some() }

    // Arrastrar permite cambiar de monitor. La inercia se queda en el de destino.
    pub fn monitor_delta(&self, delta: Point) -> Point {
        self.coast.map_or(delta, |(p, _, _)| (p.0 - self.start.0, p.1 - self.start.1))
    }

    /// Velocidad residual en px lógicos por ms. El rebote usa solo el eje del impacto.
    pub fn velocity(&self, now: Instant) -> Point {
        let Some((_, (x, y), at)) = self.coast else { return (0.0, 0.0) };
        let t = (now.saturating_duration_since(at).as_secs_f64() * 1000.0 / GLIDE_MS).min(1.0);
        let k = 3.0 * (1.0 - t).powi(2) / GLIDE_MS / self.scale;
        (x * k, y * k)
    }
}

#[cfg(windows)]
pub use win::watch;

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use std::ptr::null_mut;
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::thread;
    use std::time::Instant;

    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, SetWindowsHookExW,
        UnhookWindowsHookEx, WH_MOUSE_LL, WM_RBUTTONDOWN, WM_RBUTTONUP,
    };
    use super::Event;

    struct Listener {
        send: Sender<Event>,
        owner: thread::Thread,
        enabled: Box<dyn Fn() -> bool>,
        held: bool,
    }

    thread_local! { static STATE: RefCell<Option<Listener>> = const { RefCell::new(None) }; }

    // El callback solo transmite los dos extremos del gesto. El movimiento se calcula en
    // el hilo que ya sigue la posición del puntero. No se toca la ventana en el callback.
    unsafe extern "system" fn right(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
        let event = message as u32;
        if code >= 0 && matches!(event, WM_RBUTTONDOWN | WM_RBUTTONUP) && data != 0 {
            let info = unsafe { &*(data as *const MSLLHOOKSTRUCT) };
            if info.flags & LLMHF_INJECTED == 0 && STATE.with_borrow_mut(|state| {
                let Some(s) = state else { return false };
                let point = (f64::from(info.pt.x), f64::from(info.pt.y));
                let at = Instant::now();
                if event == WM_RBUTTONDOWN {
                    let down = |key: u16| unsafe { GetAsyncKeyState(key.into()) < 0 };
                    if !down(VK_SHIFT) || [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(down) || !(s.enabled)() { return false; }
                    s.held = s.send.send(Event::Start(point, at)).is_ok();
                    if !s.held { return false; }
                } else {
                    if !s.held { return false; }
                    s.held = false;
                    let _ = s.send.send(Event::End(point, at));
                }
                s.owner.unpark();
                true
            }) { return 1; }
        }
        unsafe { CallNextHookEx(null_mut(), code, message, data) }
    }

    pub fn watch(enabled: impl Fn() -> bool + Send + 'static) -> Receiver<Event> {
        let (send, receive) = mpsc::channel();
        let owner = thread::current();
        thread::spawn(move || {
            STATE.set(Some(Listener { send, owner, enabled: Box::new(enabled), held: false }));
            unsafe {
                let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(right), null_mut(), 0);
                if hook.is_null() {
                    steerbar_nucleo::note("Windows no ha podido activar el gesto para mover Steerbar");
                    return;
                }
                steerbar_nucleo::note("Gesto de movimiento disponible");
                let mut message = MSG::default();
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 { DispatchMessageW(&message); }
                UnhookWindowsHookEx(hook);
            }
        });
        receive
    }
}

#[cfg(not(windows))]
pub fn watch(_: impl Fn() -> bool + Send + 'static) -> std::sync::mpsc::Receiver<Event> { std::sync::mpsc::channel().1 }

#[cfg(test)]
mod tests {
    use super::*;
    fn push(now: Instant) -> Push {
        Push::new((-1800.0, 720.0), now, Area { left: 400.0, top: 0.0, right: 894.0, bottom: 1080.0 }, 130.0, 1.0)
    }

    #[test]
    fn mueve_desde_otra_pantalla_y_frena_sin_rebotar() {
        let now = Instant::now();
        let mut p = push(now);
        let at = |ms| now + Duration::from_millis(ms);
        let end = (-1750.0, 695.0);
        assert_eq!(p.tick(end, at(40)), ((50.0, -25.0), false));
        p.release(end, at(50), true);
        let (mid, done) = p.tick((0.0, 0.0), at(210));
        assert!(!done && mid.0 > 156.0 && mid.0 < 210.0);
        assert_eq!(p.monitor_delta(mid), (50.0, -25.0));
        assert_eq!(p.velocity(at(50)), (1.0, -0.5));
        assert!(p.velocity(at(210)).0 < 1.0);
        assert_eq!(p.velocity(at(530)), (0.0, 0.0));
        assert_eq!(p.tick((10.0, 0.0), at(530)), ((210.0, -105.0), true));
    }

    #[test]
    fn suelta_con_precision_y_respeta_movimiento_reducido() {
        let now = Instant::now();
        let end = (-1700.0, 730.0);
        for reduced in [true, false] {
            let mut p = push(now);
            p.tick(end, now + Duration::from_millis(10));
            p.release(end, now + Duration::from_millis(if reduced { 30 } else { 140 }), !reduced);
            assert_eq!(p.tick(end, now + Duration::from_millis(141)), ((100.0, 10.0), true));
        }
    }

    #[test]
    fn ignora_el_temblor_y_limita_la_inercia() {
        let now = Instant::now();
        let mut p = push(now);
        p.release((-1798.0, 721.0), now, true);
        assert_eq!(p.tick((0.0, 0.0), now), ((0.0, 0.0), true));
        let mut p = push(now);
        let end = (-1100.0, 720.0);
        p.release(end, now, true);
        assert_eq!(p.tick(end, now + Duration::from_secs(1)), ((1080.0, 0.0), true));
    }
}
