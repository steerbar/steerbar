//! HyperGlass Live: el cristal de RustyFiles, detrás de la tarjeta de Steerbar.
//!
//! Steerbar dice dónde está cada pieza, y justo detrás se pone una ventana con `rf-glass`, que refracta lo
//! que haya en la pantalla. La tarjeta sigue siendo de Steerbar, con sus clics y su foco. La imagen se queda
//! en la tarjeta gráfica: el motor solo lee una miniatura, para saber si algo ha cambiado y cuánto brilla. Ni
//! se guarda ni se envía nada.

use std::io::{self, BufRead, Write};
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use rf_glass::{CaptureMode, GlassOptions, GlassState};
use serde::Deserialize;
use serde_json::{Value, json};
use windows_sys::Win32::Foundation::{HANDLE, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{GetCurrentThreadId, INFINITE};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

/// Sin noticias de Steerbar durante este rato, se retira
const LEASE: Duration = Duration::from_secs(3);
/// Cada cuánto se mira que todo siga en su sitio. Si la tarjeta se mueve, avisa Windows.
const LOOK: Duration = Duration::from_millis(200);
/// Lo mismo, mientras una pieza espera su primer fotograma
const SOON: Duration = Duration::from_millis(8);
/// Y mientras el cristal se aclara o se oscurece: el motor no pinta más deprisa detrás de otra ventana
const STEP: Duration = Duration::from_millis(50);
/// Lo que se le da a una pieza nueva sin decir que falta el fondo
const GRACE: Duration = Duration::from_millis(500);
/// Lo que puede faltar la tarjeta sin que haya que empezar de nuevo: al recortar con ella, se esconde un instante
const BLINK: Duration = Duration::from_millis(300);
/// Si el motor falla, cuánto se espera para volver a probar
const AGAIN: Duration = Duration::from_secs(10);
/// Y si es que no puede apartar la tarjeta de su imagen, que casi siempre es por el Windows que hay
const LATER: Duration = Duration::from_secs(60);
const MOST: usize = 12;
const CLASS: *const u16 = w!("Steerbar.HyperGlass");
/// Lo que el motor les pone a sus ventanas (`crossproc.rs`). Las de otro programa que lo lleven y estén por delante
/// de un cristal las deja fuera de su imagen, y solo de la suya: en las demás capturas siguen saliendo.
const MARK: *const u16 = w!("rustyfiles.glass.v1");

#[derive(Clone, Debug, Deserialize)]
struct Piece {
    #[serde(default)]
    part: String,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    #[serde(default)]
    radius: i32,
    #[serde(default = "whole")]
    opacity: f32,
}

fn whole() -> f32 {
    1.0
}

impl Piece {
    fn valid(&self) -> bool {
        let near = |v: i32| (-16384..=16384).contains(&v);
        near(self.x) && near(self.y) && (1..=16384).contains(&self.width) && (1..=16384).contains(&self.height) && (0..=512).contains(&self.radius) && (0.0..=1.0).contains(&self.opacity)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Frame {
    hwnd: isize,
    pid: u32,
    skin: String,
    /// La tarjeta sale en las capturas de pantalla
    captured: bool,
    pieces: Vec<Piece>,
}

impl Frame {
    fn valid(&self) -> bool {
        self.hwnd != 0 && self.pid != 0 && matches!(&*self.skin, "humo" | "hielo") && (1..=MOST).contains(&self.pieces.len()) && self.pieces.iter().all(Piece::valid)
    }

    /// Dónde está la tarjeta en la pantalla y cuánto mide su ventana, si de verdad es la de Steerbar y se ve
    fn host(&self) -> Option<(POINT, RECT)> {
        if !self.valid() {
            return None;
        }
        let (host, mut pid, mut at, mut size) = (self.hwnd as HWND, 0, POINT::default(), RECT::default());
        unsafe {
            GetWindowThreadProcessId(host, &mut pid);
            let fits = pid == self.pid && IsWindowVisible(host) != 0 && IsIconic(host) == 0 && ClientToScreen(host, &mut at) != 0 && GetClientRect(host, &mut size) != 0;
            fits.then_some((at, size))
        }
    }
}

/// Si la ventana sale en las capturas de pantalla
fn captured(window: HWND) -> bool {
    let mut affinity = 0;
    unsafe { GetWindowDisplayAffinity(window, &mut affinity) == 0 || affinity != WDA_EXCLUDEFROMCAPTURE }
}

fn failed() -> String {
    io::Error::last_os_error().to_string()
}

fn look(dark: bool, radius: i32) -> GlassOptions {
    GlassOptions { radius_px: Some(radius as f32), cut_corners: true, ..GlassOptions::window(dark) }
}

/// Cuánto se oscurece el cristal ahumado, de 0 a 1, según lo claro que sea lo de detrás. Medido con la tarjeta puesta
/// sobre páginas blancas, código, fondos de escritorio y un juego: así ningún texto baja de 4,5 de contraste.
fn shade(light: f32) -> f32 {
    let k = ((light - 0.2) / 0.35).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// La marca en la ventana de Steerbar, mientras haya cristal
struct Mark(HWND);

impl Mark {
    fn new(host: HWND, pid: u32) -> Option<Self> {
        (unsafe { SetPropW(host, MARK, pid as usize as HANDLE) } != 0).then_some(Self(host))
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        unsafe { RemovePropW(self.0, MARK) };
    }
}

/// El cristal de una pieza de la tarjeta
struct Pane {
    window: HWND,
    part: String,
    look: Option<GlassOptions>,
    alpha: Option<u8>,
    born: Instant,
}

impl Pane {
    fn new(part: &str) -> Result<Self, String> {
        unsafe {
            // Ni recibe el ratón, ni coge el foco, ni sale en la barra de tareas
            let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST;
            let window = CreateWindowExW(style, CLASS, w!(""), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null_mut()), null_mut());
            if window.is_null() {
                return Err(failed());
            }
            let pane = Self { window, part: part.to_owned(), look: None, alpha: None, born: Instant::now() };
            pane.capture(false)?;
            Ok(pane)
        }
    }

    /// Sale en las capturas cuando sale la tarjeta. El motor lo cambia por su cuenta al empezar.
    fn capture(&self, yes: bool) -> Result<(), String> {
        let affinity = if yes { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE };
        if captured(self.window) == yes || unsafe { SetWindowDisplayAffinity(self.window, affinity) } != 0 { Ok(()) } else { Err(failed()) }
    }

    fn fade(&mut self, opacity: f32) -> Result<(), String> {
        let alpha = (opacity * 255.0).round() as u8;
        if self.alpha != Some(alpha) {
            if unsafe { SetLayeredWindowAttributes(self.window, 0, alpha, LWA_ALPHA) } == 0 {
                return Err(failed());
            }
            self.alpha = Some(alpha);
        }
        Ok(())
    }

    /// Ya colocada. `true` cuando se ha visto su primer fotograma.
    fn dress(&mut self, look: GlassOptions) -> Result<bool, String> {
        let key = self.window as isize;
        match self.look {
            None => { rf_glass::attach_with(key, look); }
            Some(before) if before != look => rf_glass::set_options(key, look),
            _ => {}
        }
        self.look = Some(look);
        match rf_glass::state(key) {
            GlassState::Running => Ok(true),
            GlassState::Starting => Ok(false),
            GlassState::Failed(why) => Err(why),
            GlassState::Off => Err("El motor se ha detenido".into()),
        }
    }

    /// Si está donde le toca, justo detrás de `above`. Se le pregunta a Windows: al pasar a una pantalla con otra
    /// escala, la ventana puede cambiar de medida por su cuenta.
    fn is_at(&self, [x, y, width, height]: [i32; 4], above: HWND) -> bool {
        let mut now = RECT::default();
        unsafe { IsWindowVisible(self.window) != 0 && GetWindowRect(self.window, &mut now) != 0 && [now.left, now.top, now.right - now.left, now.bottom - now.top] == [x, y, width, height] && GetWindow(self.window, GW_HWNDPREV) == above }
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        unsafe { ShowWindow(self.window, SW_HIDE) };
        rf_glass::detach(self.window as isize);
        unsafe { DestroyWindow(self.window) };
    }
}

#[derive(Default)]
struct Glass {
    panes: Vec<Pane>,
    mark: Option<Mark>,
    /// Ya se ha visto entero alguna vez desde que salió
    ready: bool,
    /// Cuánto se ha oscurecido ya, de 0 a 1
    shade: f32,
    /// Cuándo hay que volver a mirar
    next: Duration,
    /// Desde cuándo falta la tarjeta
    away: Option<Instant>,
}

impl Glass {
    /// Lo oscurecido se queda: lo más fácil es que vuelva a salir en el mismo sitio
    fn clear(&mut self) {
        *self = Self { shade: self.shade, ..Self::default() };
    }

    /// Pone el cristal detrás de cada pieza. `true` si la tarjeta puede transparentar.
    fn paint(&mut self, frame: &Frame) -> Result<bool, String> {
        let Some((at, size)) = frame.host() else {
            let since = *self.away.get_or_insert_with(Instant::now);
            if !self.ready || !frame.valid() || since.elapsed() > BLINK {
                self.clear();
                return Ok(false);
            }
            for pane in &self.panes {
                unsafe { ShowWindow(pane.window, SW_HIDE) };
            }
            self.next = LOOK;
            return Ok(true);
        };
        self.away = None;
        // Antes que nada: la primera imagen del motor ya tiene que venir sin la tarjeta
        let host = frame.hwnd as HWND;
        if self.mark.as_ref().is_none_or(|mark| mark.0 != host) {
            self.mark = Mark::new(host, frame.pid);
        }
        // Lo que se sale de la ventana de Steerbar tampoco se ve en la tarjeta
        let seen: Vec<&Piece> = frame.pieces.iter().filter(|p| p.x < size.right && p.y < size.bottom && p.x + p.width > 0 && p.y + p.height > 0).collect();
        self.keep(&seen)?;
        let place = |p: &Piece| [at.x + p.x, at.y + p.y, p.width, p.height];
        self.arrange(host, &seen.iter().map(|p| place(p)).collect::<Vec<_>>())?;
        let (mut fresh, mut late) = (false, false);
        for (pane, piece) in self.panes.iter_mut().zip(&seen) {
            pane.capture(frame.captured)?;
            if !pane.dress(look(frame.skin == "humo", piece.radius))? {
                fresh = true;
                late |= pane.born.elapsed() > GRACE;
            }
        }
        // Una pieza que acaba de salir tarda un par de fotogramas. Decir por eso que falta el fondo haría
        // que la tarjeta parpadeara cada vez que se abre.
        let settled = self.tint(frame.skin == "humo");
        self.ready = !self.panes.is_empty() && !(fresh && (late || !self.ready)) && (settled || self.ready);
        self.next = if fresh { SOON } else if settled { LOOK } else { STEP };
        Ok(self.ready)
    }

    /// Si la tarjeta se vería en su propio cristal: sale en las capturas, y este Windows no deja apartarla solo de
    /// la del motor. Lo sabe él, y no lo dice hasta que empieza.
    fn reflects(&self, frame: &Frame) -> bool {
        !self.panes.is_empty() && (self.mark.is_none() || rf_glass::capture_mode() == CaptureMode::Affinity) && captured(frame.hwnd as HWND)
    }

    /// Oscurece el cristal ahumado lo que haga falta para que se lea el texto. `true` cuando ya está.
    fn tint(&mut self, smoked: bool) -> bool {
        let light = self.panes.iter().filter_map(|pane| rf_glass::backdrop_luma(pane.window as isize)).reduce(f32::max);
        let wanted = if smoked { light.map_or(self.shade, shade) } else { 0.0 };
        let left = wanted - self.shade;
        // Antes de que se vea, de golpe. Después, poco a poco, y sin perseguir cada fotograma de un vídeo.
        let settled = left.abs() < 0.04;
        if !settled {
            self.shade = if self.ready { self.shade + left * 0.3 } else { wanted };
            // A la mitad, el motor queda como viene de fábrica
            rf_glass::set_tint_opacity_override(Some(0.5 + 0.35 * self.shade));
        }
        settled
    }

    /// Una ventana por pieza, y la misma mientras dure: si no, al salir una pestaña saltarían las demás
    fn keep(&mut self, pieces: &[&Piece]) -> Result<(), String> {
        let mut before = std::mem::take(&mut self.panes);
        for piece in pieces {
            let known = before.iter().position(|pane| pane.part == piece.part);
            let mut pane = known.map_or_else(|| Pane::new(&piece.part), |i| Ok(before.remove(i)))?;
            pane.fade(piece.opacity)?;
            self.panes.push(pane);
        }
        Ok(())
    }

    /// Todas a la vez: al arrastrar la tarjeta, ninguna va por delante de las otras
    fn arrange(&self, host: HWND, places: &[[i32; 4]]) -> Result<(), String> {
        let mut above = host;
        let mut moves = Vec::new();
        for (pane, place) in self.panes.iter().zip(places) {
            if !pane.is_at(*place, above) {
                moves.push((pane.window, above, *place));
            }
            above = pane.window;
        }
        if moves.is_empty() {
            return Ok(());
        }
        unsafe {
            let mut all = BeginDeferWindowPos(moves.len() as i32);
            for (window, above, [x, y, width, height]) in moves {
                if all.is_null() {
                    break;
                }
                all = DeferWindowPos(all, window, above, x, y, width, height, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW);
            }
            if all.is_null() || EndDeferWindowPos(all) == 0 { Err(failed()) } else { Ok(()) }
        }
    }
}

/// Windows avisa cuando la ventana de Steerbar se mueve, se esconde o vuelve, y así no hay que estar mirándola
#[derive(Default)]
struct Watch {
    host: isize,
    hook: Option<HWINEVENTHOOK>,
}

/// No hace falta hacer nada: con llegar, ya despierta al bucle
unsafe extern "system" fn moved(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {}

impl Watch {
    fn follow(&mut self, host: isize) {
        if self.host == host {
            return;
        }
        self.host = host;
        if let Some(hook) = self.hook.take() {
            unsafe { UnhookWinEvent(hook) };
        }
        if host == 0 {
            return;
        }
        let mut pid = 0;
        let hook = unsafe {
            let thread = GetWindowThreadProcessId(host as HWND, &mut pid);
            SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_LOCATIONCHANGE, null_mut(), Some(moved), pid, thread, WINEVENT_OUTOFCONTEXT)
        };
        self.hook = (!hook.is_null()).then_some(hook);
    }
}

fn prepare() -> io::Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = WNDCLASSW { hInstance: GetModuleHandleW(null_mut()), lpszClassName: CLASS, lpfnWndProc: Some(DefWindowProcW), ..Default::default() };
        if RegisterClassW(&class) == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }
}

/// Los avisos de Windows que hayan llegado. `false` si toca terminar.
fn pump() -> bool {
    let mut message = MSG::default();
    unsafe {
        while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if message.message == WM_QUIT {
                return false;
            }
            DispatchMessageW(&message);
        }
    }
    true
}

/// Lo que llega de Steerbar. Cada línea despierta al bucle, y también quedarse sin ella.
fn listen() -> Receiver<Frame> {
    let (send, frames) = channel();
    let main = unsafe { GetCurrentThreadId() };
    let wake = move || unsafe { PostThreadMessageW(main, WM_NULL, 0, 0) };
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(news) = serde_json::from_str::<Value>(&line) else { continue };
            if news["type"] == "backdrop" {
                if send.send(serde_json::from_value(news).unwrap_or_default()).is_err() {
                    break;
                }
                wake();
            }
        }
        drop(send);
        wake();
    });
    frames
}

fn main() -> io::Result<()> {
    prepare()?;
    // Con esto Windows le hace su cola de avisos: hasta entonces no se le puede despertar
    pump();
    let frames = listen();
    let (mut glass, mut watch, mut frame) = (Glass::default(), Watch::default(), Frame::default());
    let (mut heard, mut asked, mut told, mut retry, mut refused) = (Instant::now(), false, false, None::<Instant>, None::<Instant>);
    let mut trouble = String::new();
    while pump() {
        loop {
            match frames.try_recv() {
                // Solo cuenta la última: las anteriores ya no son verdad
                Ok(next) => (frame, heard, asked) = (next, Instant::now(), true),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }
        if heard.elapsed() > LEASE {
            frame = Frame::default();
        }
        watch.follow(if frame.valid() { frame.hwnd } else { 0 });
        let waits = |until: Option<Instant>| until.is_some_and(|at| Instant::now() < at);
        let mut ready = if waits(retry) || frame.captured && waits(refused) {
            false
        } else {
            glass.paint(&frame).unwrap_or_else(|why| {
                glass.clear();
                // El mismo fallo cada diez segundos llenaría el registro
                if why != trouble {
                    eprintln!("HyperGlass: {why}");
                    trouble = why;
                }
                retry = Some(Instant::now() + AGAIN);
                false
            })
        };
        if glass.reflects(&frame) {
            glass.clear();
            ready = false;
            refused = Some(Instant::now() + LATER);
        }
        // Una respuesta a cada pregunta, y otra si algo cambia sin que pregunten
        if asked || ready != told {
            // Que él no salga y la tarjeta sí es decir que así no puede
            let captured = frame.captured && !waits(refused);
            writeln!(io::stdout().lock(), "{}", json!({ "type": "backdrop", "ready": ready, "captured": captured }))?;
            (asked, told) = (false, ready);
        }
        // Sin nada puesto no hay nada que mirar: duerme hasta que Steerbar diga algo
        let wait = if glass.panes.is_empty() { INFINITE } else { glass.next.as_millis() as u32 };
        unsafe { MsgWaitForMultipleObjectsEx(0, null_mut(), wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(part: &str, x: i32, width: i32) -> Piece {
        Piece { part: part.into(), x, y: 0, width, height: 220, radius: 23, opacity: 1.0 }
    }

    #[test]
    fn el_cristal_no_toma_el_foco_ni_los_clics_y_en_las_capturas_hace_lo_que_la_tarjeta() {
        let _ = prepare();
        let pane = Pane::new("card").unwrap();
        let flags = WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOOLWINDOW;
        unsafe {
            assert_eq!(GetWindowLongW(pane.window, GWL_EXSTYLE) as u32 & flags, flags);
            assert_eq!(IsWindowVisible(pane.window), 0);
        }
        assert!(!captured(pane.window), "mientras no se diga otra cosa, no sale");
        for yes in [true, false] {
            pane.capture(yes).unwrap();
            assert_eq!(captured(pane.window), yes);
        }
        assert!(!rf_glass::any_active(), "sin colocarlo no se captura nada");
    }

    #[test]
    fn la_tarjeta_lleva_la_marca_que_busca_el_motor_solo_mientras_hay_cristal() {
        let _ = prepare();
        let (card, glass) = (Pane::new("card").unwrap(), Pane::new("card").unwrap());
        let marked = |pane: &Pane| unsafe { !GetPropW(pane.window, MARK).is_null() };
        let mark = Mark::new(card.window, 7).unwrap();
        assert!(marked(&card));
        drop(mark);
        assert!(!marked(&card));
        // Si una versión nueva del motor la cambiara, la tarjeta volvería a verse en su propio cristal
        rf_glass::attach_with(glass.window as isize, look(true, 23));
        assert!(marked(&glass), "la que les pone él a sus ventanas");
    }

    #[test]
    fn sin_ventana_y_sin_apariencia_no_se_abre_la_captura() {
        let read = |news: Value| serde_json::from_value::<Frame>(news).unwrap_or_default();
        let one = json!({ "part": "card", "x": 0, "y": 0, "width": 320, "height": 220, "radius": 23 });
        assert!(read(json!({ "hwnd": 1, "pid": 1, "skin": "humo", "pieces": [one] })).valid());
        assert_eq!(read(json!({ "hwnd": 1, "pid": 1, "skin": "humo", "pieces": [one] })).pieces[0].opacity, 1.0);
        for news in [
            json!({}),
            json!({ "hwnd": 0, "pid": 1, "skin": "humo", "pieces": [one] }),
            json!({ "hwnd": 1, "pid": 1, "skin": "otra", "pieces": [one] }),
            json!({ "hwnd": 1, "pid": 1, "skin": "humo", "pieces": [] }),
            json!({ "hwnd": 1, "pid": 1, "skin": "humo", "pieces": vec![one.clone(); MOST + 1] }),
            json!({ "hwnd": 1, "pid": 1, "skin": "humo", "pieces": [{ "x": 0, "y": 0, "width": i32::MAX, "height": 1 }] }),
            json!({ "hwnd": 1, "pid": 1, "skin": "humo", "pieces": ["roto"] }),
        ] {
            assert!(!read(news.clone()).valid(), "{news}");
        }
        // La ventana es de otro programa: no es la de Steerbar
        let shell = unsafe { GetShellWindow() } as isize;
        assert!(Frame { hwnd: shell, pid: std::process::id(), skin: "humo".into(), pieces: vec![piece("card", 0, 320)], ..Frame::default() }.host().is_none());
    }

    #[test]
    fn cada_pieza_conserva_su_ventana_aunque_salgan_o_se_vayan_otras() {
        let _ = prepare();
        let mut glass = Glass::default();
        let windows = |glass: &Glass| glass.panes.iter().map(|p| (p.part.clone(), p.window)).collect::<Vec<_>>();
        let (card, rail, tab, other) = (piece("card", 0, 320), piece("rail", 330, 46), piece("tab", 10, 90), piece("tab", 110, 34));
        glass.keep(&[&card, &rail, &tab, &other]).unwrap();
        let before = windows(&glass);
        glass.keep(&[&rail]).unwrap();
        assert_eq!(windows(&glass), [before[1].clone()], "la tarjeta se ha recogido");
        let alone = before[1].1;
        glass.keep(&[&card, &rail, &tab]).unwrap();
        let after = windows(&glass);
        assert_eq!((after.len(), after[1].1), (3, alone), "la barra es la misma");
        glass.keep(&[&card, &rail, &tab, &other]).unwrap();
        assert_eq!(windows(&glass)[..3], after[..], "y al salir otra pestaña no se mueve ninguna");
    }

    #[test]
    fn el_ahumado_se_oscurece_sobre_lo_claro() {
        assert_eq!((shade(0.0), shade(0.18)), (0.0, 0.0), "sobre algo oscuro, el cristal limpio");
        assert_eq!((shade(0.6), shade(1.0)), (1.0, 1.0));
        assert!((1..100).all(|n| shade(n as f32 / 100.0) >= shade((n - 1) as f32 / 100.0)));
    }

    #[test]
    fn el_cristal_cambia_con_lo_que_hay_detras_y_respeta_las_esquinas() {
        let render = |dark, color: [u8; 4]| {
            let src = color.repeat(200 * 140);
            rf_glass::render_offscreen_shape((&src, 200, 140), (20, 20, 160, 100), look(dark, 23), 1., &rf_glass::LookParams::DEFAULT, true).unwrap()
        };
        let dark = render(true, [210, 80, 40, 255]);
        assert_eq!(dark[3], 0);
        assert_eq!(dark[4 * (160 * 50 + 80) + 3], 255);
        assert_ne!(dark, render(true, [30, 60, 205, 255]));
        assert_ne!(dark, render(false, [210, 80, 40, 255]));
    }
}
