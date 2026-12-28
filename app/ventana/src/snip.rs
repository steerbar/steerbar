//! Recorte puntual. La capa de selección no lee la pantalla. Solo al soltar
//! se copia el rectángulo elegido. La interfaz solo recibe una miniatura.
use crate::place::Place;
use serde_json::Value;
use std::sync::Arc;

#[cfg(windows)]
pub use win::start;
#[cfg(not(windows))]
pub fn start(_: Arc<Place>, _: impl FnOnce(Value) + Send + 'static) -> Result<(), String> {
    Err("El recorte está disponible en Windows.".into())
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Region {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Region {
    fn between(a: (i32, i32), b: (i32, i32)) -> Self {
        Self {
            x: a.0.min(b.0),
            y: a.1.min(b.1),
            w: a.0.abs_diff(b.0) as i32,
            h: a.1.abs_diff(b.1) as i32,
        }
    }

    fn preview(self) -> Option<(i32, i32)> {
        if self.w < 2 || self.h < 2 || i64::from(self.w) * i64::from(self.h) > 64_000_000 {
            return None;
        }
        let k = (256.0 / self.w as f64).min(160.0 / self.h as f64).min(1.0);
        Some((((self.w as f64 * k).round() as i32).max(1), ((self.h as f64 * k).round() as i32).max(1)))
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::{
        ptr::null_mut,
        thread,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::HWND,
        Graphics::{Dwm::DwmFlush, Gdi::*},
        System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        UI::{
            Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, VK_ESCAPE},
            WindowsAndMessaging::*,
        },
    };

    static ACTIVE: AtomicBool = AtomicBool::new(false);

    pub fn start(place: Arc<Place>, done: impl FnOnce(Value) + Send + 'static) -> Result<(), String> {
        if ACTIVE.swap(true, Ordering::SeqCst) {
            return Err("Ya hay un recorte en curso.".into());
        }
        let requested = Instant::now();
        thread::spawn(move || {
            let result = select(&place, requested);
            ACTIVE.store(false, Ordering::SeqCst);
            done(result.unwrap_or_else(|reason| json!({"error":reason})));
        });
        Ok(())
    }

    struct Curtain(HWND);
    impl Drop for Curtain {
        fn drop(&mut self) {
            unsafe {
                if GetCapture() == self.0 {
                    ReleaseCapture();
                }
                KillTimer(self.0, 1);
                DestroyWindow(self.0);
            }
        }
    }

    // El sistema toma la propiedad de la región cuando SetWindowRgn tiene éxito.
    fn highlight(hwnd: HWND, screen: Region, crop: Region) {
        unsafe {
            let outside = CreateRectRgn(0, 0, screen.w, screen.h);
            let x = crop.x - screen.x;
            let y = crop.y - screen.y;
            let inside = CreateRectRgn(x, y, x + crop.w, y + crop.h);
            if !inside.is_null() {
                CombineRgn(outside, outside, inside, RGN_DIFF);
                DeleteObject(inside);
            }
            if SetWindowRgn(hwnd, outside, 1) == 0 {
                DeleteObject(outside);
            }
        }
    }

    fn new_curtain(screen: Region) -> Result<Curtain, &'static str> {
        // Sin SS_NOTIFY, el control STATIC responde HTTRANSPARENT y Windows
        // entrega el primer clic a la aplicación situada detrás del selector.
        const SS_BLACKRECT: u32 = 0x0004;
        const SS_NOTIFY: u32 = 0x0100;
        unsafe {
            let class = [83u16, 84, 65, 84, 73, 67, 0]; // STATIC
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                null_mut(),
                WS_POPUP | SS_BLACKRECT | SS_NOTIFY,
                screen.x,
                screen.y,
                screen.w,
                screen.h,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if hwnd.is_null() {
                return Err("No se pudo abrir el selector de recorte.");
            }
            let curtain = Curtain(hwnd);
            if SetLayeredWindowAttributes(hwnd, 0, 96, LWA_ALPHA) == 0 || SetTimer(hwnd, 1, 150, None) == 0 {
                return Err("No se pudo mostrar el selector.");
            }
            Ok(curtain)
        }
    }

    #[test]
    fn el_selector_recibe_el_primer_clic_sin_atravesar_la_capa() {
        // La ventana permanece oculta. La prueba no simula entrada ni lee la pantalla.
        let curtain = new_curtain(Region { x: 0, y: 0, w: 150, h: 150 }).unwrap();
        let hit = unsafe { SendMessageW(curtain.0, WM_NCHITTEST, 0, 70 | (70 << 16)) };
        assert_eq!(hit, HTCLIENT as isize);
    }

    fn select(place: &Place, requested: Instant) -> Result<Value, &'static str> {
        let cancelled = || Ok(json!({"cancelled":true}));
        unsafe {
            let screen = Region {
                x: GetSystemMetrics(SM_XVIRTUALSCREEN),
                y: GetSystemMetrics(SM_YVIRTUALSCREEN),
                w: GetSystemMetrics(SM_CXVIRTUALSCREEN),
                h: GetSystemMetrics(SM_CYVIRTUALSCREEN),
            };
            let previous = GetForegroundWindow();
            let curtain = new_curtain(screen)?;
            let hwnd = curtain.0;
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            let cursor = LoadCursorW(null_mut(), IDC_CROSS);
            SetCursor(cursor);
            let mut start = None;
            let mut msg = MSG::default();
            let opened = Instant::now();
            // Tiempo nativo hasta aceptar la selección. No incluye el tiempo
            // del usuario, el viaje desde el HUD ni el refresco del monitor.
            let ready_ms = opened.duration_since(requested).as_millis() as u64;
            let selected = loop {
                if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                    break None;
                }
                if opened.elapsed() > Duration::from_secs(60) || GetForegroundWindow() != hwnd {
                    break None;
                }
                if start.is_some() && GetCapture() != hwnd {
                    break None;
                }
                // Usar la posición del evento evita desplazar los extremos si el
                // puntero ya se movió cuando atendemos un arrastre rápido.
                let point = (msg.pt.x, msg.pt.y);
                match msg.message {
                    WM_KEYDOWN if msg.wParam == VK_ESCAPE as usize => break None,
                    WM_RBUTTONDOWN | WM_CANCELMODE => break None,
                    WM_LBUTTONDOWN => {
                        start = Some(point);
                        SetCapture(hwnd);
                    }
                    WM_MOUSEMOVE => {
                        SetCursor(cursor);
                        if let Some(first) = start {
                            highlight(hwnd, screen, Region::between(first, point));
                        }
                    }
                    WM_LBUTTONUP => break start.map(|first| Region::between(first, point)),
                    _ => {
                        DispatchMessageW(&msg);
                    }
                }
            };
            let released = Instant::now();
            let ours = GetForegroundWindow() == hwnd;
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            ShowWindow(hwnd, SW_HIDE);
            if ours && !previous.is_null() && IsWindow(previous) != 0 {
                SetForegroundWindow(previous);
            }
            let Some(rect) = selected else {
                return cancelled();
            };
            if rect.w < 2 || rect.h < 2 {
                return cancelled();
            }
            let thumb = rect.preview().ok_or("Selecciona una zona más pequeña.")?;
            let visible = place.desktop.visible();
            if visible {
                place.desktop.hide();
            }
            DwmFlush();
            let copied = copy(hwnd, rect, thumb, released);
            if visible {
                place.desktop.show();
            }
            drop(curtain);
            copied.map(|mut detail| {
                detail["readyMs"] = ready_ms.into();
                detail
            })
        }
    }

    fn copy(owner: HWND, r: Region, (w, h): (i32, i32), released: Instant) -> Result<Value, &'static str> {
        unsafe {
            let display = GetDC(null_mut());
            if display.is_null() {
                return Err("No se pudo acceder al escritorio.");
            }
            let dc = CreateCompatibleDC(display);
            if dc.is_null() {
                ReleaseDC(null_mut(), display);
                return Err("No se pudo preparar el recorte.");
            }
            let bitmap = CreateCompatibleBitmap(display, r.w, r.h);
            if bitmap.is_null() {
                DeleteDC(dc);
                ReleaseDC(null_mut(), display);
                return Err("No se pudo reservar memoria para el recorte.");
            }
            let previous = SelectObject(dc, bitmap);
            let valid = !previous.is_null() && BitBlt(dc, 0, 0, r.w, r.h, display, r.x, r.y, SRCCOPY | CAPTUREBLT) != 0;
            ReleaseDC(null_mut(), display);
            let preview = if valid { thumbnail(dc, r, w, h) } else { Vec::new() };
            if !previous.is_null() {
                SelectObject(dc, previous);
            }
            DeleteDC(dc);
            if !valid {
                DeleteObject(bitmap);
                return Err("No se pudo copiar la zona elegida.");
            }
            // Solo se cambia el portapapeles después de capturar una zona válida.
            for _ in 0..6 {
                if OpenClipboard(owner) != 0 {
                    let ok = EmptyClipboard() != 0 && !SetClipboardData(2 /* CF_BITMAP */, bitmap).is_null();
                    CloseClipboard();
                    if ok {
                        // La propiedad del bitmap se transfirió al sistema.
                        let copy_ms = released.elapsed().as_millis() as u64;
                        return Ok(json!({"w":w, "h":h, "width":r.w, "height":r.h, "pixels":preview, "copyMs":copy_ms}));
                    }
                    break;
                }
                thread::sleep(Duration::from_millis(12));
            }
            DeleteObject(bitmap);
            Err("El portapapeles está ocupado. Vuelve a intentarlo.")
        }
    }

    fn thumbnail(dc: HDC, r: Region, w: i32, h: i32) -> Vec<u32> {
        unsafe {
            let dst = CreateCompatibleDC(dc);
            if dst.is_null() {
                return vec![];
            }
            let mut info = BITMAPINFO::default();
            let header = &mut info.bmiHeader;
            header.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            header.biWidth = w;
            header.biHeight = -h;
            header.biPlanes = 1;
            header.biBitCount = 32;
            let mut data = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
            let old = SelectObject(dst, bmp);
            SetStretchBltMode(dst, COLORONCOLOR);
            let pixels = if !data.is_null() && !old.is_null() && StretchBlt(dst, 0, 0, w, h, dc, 0, 0, r.w, r.h, SRCCOPY) != 0 {
                GdiFlush();
                std::slice::from_raw_parts(data.cast::<u32>(), (w * h) as usize).to_vec()
            } else {
                vec![]
            };
            if !old.is_null() {
                SelectObject(dst, old);
            }
            if !bmp.is_null() {
                DeleteObject(bmp);
            }
            DeleteDC(dst);
            pixels
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recorta_en_ambos_sentidos_y_con_coordenadas_negativas() {
        let r = Region::between((35, -80), (-1200, 420));
        assert_eq!(
            r,
            Region {
                x: -1200,
                y: -80,
                w: 1235,
                h: 500
            }
        );
        assert_eq!(r, Region::between((-1200, 420), (35, -80)));
        assert_eq!(r.preview(), Some((256, 104)));
    }
    #[test]
    fn descarta_clics_y_limita_la_miniatura() {
        assert_eq!(Region::between((1, 1), (1, 5)).preview(), None);
        assert_eq!(Region::between((0, 0), (16000, 8000)).preview(), None);
        assert_eq!(Region::between((0, 0), (100, 400)).preview(), Some((40, 160)));
    }
}
