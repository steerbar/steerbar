//! Lo que depende del sistema. En Windows se le habla directamente, porque las funciones de más
//! alto nivel activan la ventana al enseñarla o al cambiarla y le quitarían el foco al juego.

/// Un rectángulo de la pantalla, en píxeles de los de verdad
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[cfg(windows)]
pub use windows::{Desktop, alert, confirm};

#[cfg(windows)]
mod windows {
    use std::mem::{size_of, zeroed};
    use std::ptr::{null, null_mut};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::thread;
    use std::time::Duration;

    use steerbar_nucleo::note;
    use tauri::WebviewWindow;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_H, VK_LBUTTON, VK_LWIN, VK_RBUTTON,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetCursorPos, GetForegroundWindow, GetShellWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, HWND_TOPMOST, IsWindow, IDYES, IsWindowVisible, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONWARNING, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MessageBoxW,
        SW_HIDE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowDisplayAffinity,
        SetWindowLongPtrW, SetWindowPos, ShowWindow, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };

    use super::Area;

    impl From<RECT> for Area {
        fn from(r: RECT) -> Self {
            Self { left: r.left.into(), top: r.top.into(), right: r.right.into(), bottom: r.bottom.into() }
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// Pregunta algo por encima de todo. Si solo se pulsa Intro, es que no.
    pub fn confirm(text: &str) -> bool {
        unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("Steerbar").as_ptr(), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_TOPMOST | MB_SETFOREGROUND) == IDYES }
    }

    pub fn alert(text: &str) {
        unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("Steerbar").as_ptr(), MB_ICONERROR) };
    }

    pub struct Desktop {
        hwnd: isize,
        /// La ventana que tenía el foco antes de que escribieras en Steerbar
        before: AtomicIsize,
        /// Si sale en las capturas de pantalla
        captured: AtomicBool,
        /// Los estilos que tiene que llevar y los que no
        style: Mutex<(u32, u32)>,
    }

    impl Desktop {
        pub fn new(window: &WebviewWindow) -> tauri::Result<Self> {
            Ok(Self::of(window.hwnd()?.0 as isize))
        }

        fn of(hwnd: isize) -> Self {
            let desktop = Self { hwnd, before: AtomicIsize::new(0), captured: AtomicBool::new(false), style: Mutex::default() };
            // Ni en la barra de tareas ni en Alt+Tab
            desktop.restyle(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_EX_APPWINDOW);
            desktop
        }

        fn hwnd(&self) -> HWND {
            self.hwnd as HWND
        }

        pub fn handle(&self) -> isize {
            self.hwnd
        }

        pub fn visible(&self) -> bool {
            unsafe { IsWindowVisible(self.hwnd()) != 0 }
        }

        /// Dos cambios a la vez se pisarían, y el ratón podría dejar de atravesarla: quien acaba el último mira si
        /// lo que ha puesto sigue siendo lo que toca. El cerrojo se suelta antes de ponerlo: eso espera al hilo de
        /// la ventana, y si él estuviera esperando el cerrojo no seguiría ninguno.
        fn restyle(&self, add: u32, remove: u32) {
            let style = || self.style.lock().unwrap_or_else(|e| e.into_inner());
            let change = |(on, off): (u32, u32)| ((on | add) & !remove, (off | remove) & !add);
            let mut wanted = { let mut now = style(); *now = change(*now); *now };
            loop {
                unsafe {
                    let old = GetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE);
                    let new = (old | wanted.0 as isize) & !(wanted.1 as isize);
                    if new != old {
                        SetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE, new);
                    }
                }
                let now = *style();
                if now == wanted {
                    return;
                }
                wanted = now;
            }
        }

        pub fn show(&self) {
            unsafe { ShowWindow(self.hwnd(), SW_SHOWNOACTIVATE) };
            // Windows puede olvidar esto al ocultar la ventana y volver a enseñarla
            self.capture(self.is_captured());
            self.restyle(WS_EX_LAYERED, 0);
            self.raise();
        }

        pub fn is_captured(&self) -> bool {
            self.captured.load(Ordering::Relaxed)
        }

        /// Con `false` no sale en ninguna captura ni grabación de la pantalla
        pub fn capture(&self, visible: bool) {
            self.captured.store(visible, Ordering::Relaxed);
            let affinity = if visible { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE };
            if unsafe { SetWindowDisplayAffinity(self.hwnd(), affinity) } == 0 {
                note("Windows no ha dejado cambiar si la ventana sale en las capturas");
            }
        }

        pub fn hide(&self) {
            self.unfocus();
            unsafe { ShowWindow(self.hwnd(), SW_HIDE) };
        }

        /// La pone por encima de las demás que también están siempre encima
        pub fn raise(&self) {
            unsafe { SetWindowPos(self.hwnd(), HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        }

        pub fn put(&self, to: Area) {
            let [x, y, right, bottom] = [to.left, to.top, to.right, to.bottom].map(|v| v.round() as i32);
            unsafe { SetWindowPos(self.hwnd(), HWND_TOPMOST, x, y, right - x, bottom - y, SWP_NOZORDER | SWP_NOACTIVATE) };
        }

        /// Con `true`, el ratón la atraviesa y llega a lo que haya detrás
        pub fn let_through(&self, through: bool) {
            if through { self.restyle(WS_EX_TRANSPARENT, 0) } else { self.restyle(0, WS_EX_TRANSPARENT) }
        }

        /// Solo cuando pulsas para escribir. Si lo tenía la otra ventana de Steerbar, luego hay que devolvérselo a
        /// quien se lo cogió ella.
        pub fn focus(&self, other: Option<&Self>) {
            let mut before = self.foreground();
            if let Some(other) = other.filter(|other| other.hwnd == before) {
                before = other.before.swap(0, Ordering::Relaxed);
                other.restyle(WS_EX_NOACTIVATE, 0);
            }
            if before != self.hwnd {
                self.before.store(before, Ordering::Relaxed);
            }
            self.restyle(0, WS_EX_NOACTIVATE);
            unsafe {
                // Un movimiento de ratón vacío: Windows solo deja pasar al frente a quien haya
                // tenido la última entrada, y el clic lo ha recibido el proceso de la página
                SendInput(1, &zeroed::<INPUT>(), size_of::<INPUT>() as i32);
                if SetForegroundWindow(self.hwnd()) == 0 {
                    note("Windows no ha dado el foco a Steerbar");
                }
            }
        }

        pub fn is_focused(&self) -> bool {
            self.foreground() == self.hwnd
        }

        /// Devuelve el foco a lo que estuvieras usando, si no te has ido ya a otra ventana
        pub fn unfocus(&self) {
            let before = self.before.swap(0, Ordering::Relaxed);
            unsafe {
                if before != 0 && self.foreground() == self.hwnd && IsWindow(before as HWND) != 0 {
                    SetForegroundWindow(before as HWND);
                }
            }
            self.restyle(WS_EX_NOACTIVATE, 0);
        }

        /// Suelta el foco aunque no se sepa de quién era: lo que se teclee ahora no es para Steerbar
        pub fn let_go(&self) {
            self.unfocus();
            if self.is_focused() {
                unsafe { SetForegroundWindow(GetShellWindow()) };
            }
        }

        /// El dictado de Windows (Win + H) escribe donde esté el cursor
        pub fn dictate(&self, other: Option<&Self>) {
            self.focus(other);
            thread::spawn(|| {
                // El cuadro de texto tarda un instante en tener el cursor
                thread::sleep(Duration::from_millis(200));
                let key = |key: VIRTUAL_KEY, flags| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
                };
                let keys = [key(VK_LWIN, 0), key(VK_H, 0), key(VK_H, KEYEVENTF_KEYUP), key(VK_LWIN, KEYEVENTF_KEYUP)];
                unsafe { SendInput(keys.len() as u32, keys.as_ptr(), size_of::<INPUT>() as i32) };
            });
        }

        /// Abre una dirección en el navegador de la persona. Solo llegan webs: lo mira el núcleo.
        pub fn browse(&self, url: &str) -> bool {
            unsafe {
                // Como al coger el foco: así Windows deja que el navegador salga delante
                SendInput(1, &zeroed::<INPUT>(), size_of::<INPUT>() as i32);
                let done = ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), SW_SHOWNORMAL);
                // Por debajo de 32 son errores
                done as isize > 32
            }
        }

        /// Qué ventana estás usando
        pub fn foreground(&self) -> isize {
            unsafe { GetForegroundWindow() as isize }
        }

        /// De qué programa es una ventana: el nombre de su `.exe`
        pub fn program(&self, window: isize) -> Option<String> {
            let (mut process, mut path, mut length) = (0, [0u16; 1024], 1024);
            unsafe {
                GetWindowThreadProcessId(window as HWND, &mut process);
                let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
                if handle.is_null() {
                    return None;
                }
                let found = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length) != 0;
                CloseHandle(handle);
                found.then(|| String::from_utf16_lossy(&path[..length as usize]).rsplit('\\').next().map(str::to_owned))?
            }
        }

        pub fn cursor(&self) -> Option<(f64, f64)> {
            let mut p = POINT { x: 0, y: 0 };
            (unsafe { GetCursorPos(&mut p) } != 0).then(|| (p.x.into(), p.y.into()))
        }

        /// Lo que ocupa la ventana
        pub fn frame(&self) -> Option<Area> {
            let mut r = RECT::default();
            (unsafe { GetWindowRect(self.hwnd(), &mut r) } != 0).then(|| r.into())
        }

        /// La pantalla en la que está ese punto o, si no se da ninguno, la ventana, sin la barra de tareas
        pub fn screen(&self, at: Option<(f64, f64)>) -> Option<Area> {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            unsafe {
                let monitor = match at {
                    Some((x, y)) => MonitorFromPoint(POINT { x: x as i32, y: y as i32 }, MONITOR_DEFAULTTONEAREST),
                    None => MonitorFromWindow(self.hwnd(), MONITOR_DEFAULTTONEAREST),
                };
                (GetMonitorInfoW(monitor, &mut info) != 0).then(|| info.rcWork.into())
            }
        }

        pub fn scale(&self) -> f64 {
            f64::from(unsafe { GetDpiForWindow(self.hwnd()) }.max(96)) / 96.0
        }

        /// Cualquiera de los dos: con el ratón para zurdos el principal es el derecho
        pub fn button_down(&self) -> bool {
            [VK_LBUTTON, VK_RBUTTON].iter().any(|b| unsafe { GetAsyncKeyState((*b).into()) } < 0)
        }
    }

    #[cfg(test)]
    mod tests {
        use std::sync::mpsc::channel;
        use std::time::Instant;

        use super::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DispatchMessageW, GetMessageW, IsWindowVisible, PM_REMOVE, PeekMessageW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE, WindowFromPoint,
        };

        /// Una ventana corriente con su propio hilo y su cola de mensajes, como la de otro programa
        fn window(style: u32, ex_style: u32) -> isize {
            let (created, wait) = channel();
            thread::spawn(move || unsafe {
                let class = wide("STATIC");
                let hwnd = CreateWindowExW(ex_style, class.as_ptr(), null(), WS_POPUP | style, 100, 100, 300, 200, null_mut(), null_mut(), null_mut(), null());
                created.send(hwnd as isize).unwrap();
                let mut message = zeroed();
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&message);
                }
            });
            wait.recv().unwrap()
        }

        #[test]
        fn cambiar_el_estilo_desde_dos_hilos_no_bloquea_ni_se_pisa() {
            let (created, wait) = channel();
            let (done, end) = channel();
            let finished = done.clone();
            // El hilo de la ventana también lo cambia, como al enseñarla desde la bandeja
            thread::spawn(move || unsafe {
                let class = wide("STATIC");
                let hwnd = CreateWindowExW(0, class.as_ptr(), null(), WS_POPUP, 0, 0, 10, 10, null_mut(), null_mut(), null_mut(), null());
                let hud = std::sync::Arc::new(Desktop::of(hwnd as isize));
                created.send(hud.clone()).unwrap();
                let mut message = zeroed();
                for n in 0..20_001 {
                    if n % 2 == 0 { hud.restyle(WS_EX_LAYERED, 0) } else { hud.restyle(0, WS_EX_LAYERED) }
                    while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        DispatchMessageW(&message);
                    }
                }
                finished.send(()).unwrap();
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&message);
                }
            });
            let hud = wait.recv().unwrap();
            let other = hud.clone();
            thread::spawn(move || {
                for n in 0..20_001 {
                    other.let_through(n % 2 == 0);
                }
                done.send(()).unwrap();
            });
            for _ in 0..2 {
                end.recv_timeout(Duration::from_secs(20)).expect("los dos hilos se esperan el uno al otro");
            }
            let both = (WS_EX_LAYERED | WS_EX_TRANSPARENT) as isize;
            assert_eq!(unsafe { GetWindowLongPtrW(hud.hwnd(), GWL_EXSTYLE) } & both, both);
        }

        fn soon(what: &str, test: impl Fn() -> bool) {
            let start = Instant::now();
            while !test() {
                assert!(start.elapsed() < Duration::from_secs(3), "{what}");
                thread::sleep(Duration::from_millis(10));
            }
        }

        #[test]
        #[ignore = "mide cambios de posición de una ventana oculta, sin foco ni entradas"]
        fn medir_arrastre_oculto() {
            let desktop = Desktop::of(window(0, 0));
            let screen = desktop.screen(None).unwrap();
            let mut clock = crate::frames::Clock::new();
            let mut count = 0;
            let mut slowest = Duration::ZERO;
            let start = Instant::now();
            let mut last = start;
            while start.elapsed() < Duration::from_secs(3) {
                let now = Instant::now();
                slowest = slowest.max(now - last);
                last = now;
                let _ = desktop.frame().unwrap();
                let _ = desktop.cursor();
                let scale = desktop.scale();
                let x = screen.left + 100.0 + f64::from(count % 250);
                let target = desktop.screen(Some((x, screen.top + 10.0))).unwrap();
                desktop.put(Area { left: x, right: x + crate::WIDTH * scale, ..target });
                assert_eq!(desktop.frame().unwrap().left, x);
                assert!(!desktop.visible());
                count += 1;
                clock.wait(target, now);
            }
            println!("{count} posiciones, {:.2} pasos/s, intervalo máximo {:.3} ms",
                f64::from(count) / start.elapsed().as_secs_f64(), slowest.as_secs_f64() * 1000.0);
        }

        #[test]
        fn sabe_de_que_programa_es_una_ventana() {
            let desktop = Desktop::of(window(0, 0));
            let own = std::env::current_exe().unwrap();
            assert_eq!(desktop.program(desktop.hwnd).as_deref(), own.file_name().unwrap().to_str());
            assert_eq!(desktop.program(0), None);
        }

        #[test]
        fn no_quita_el_foco_salvo_para_escribir_y_luego_lo_devuelve() {
            let game = window(WS_VISIBLE, 0);
            unsafe { SetForegroundWindow(game as HWND) };
            let hud = Desktop::of(window(0, WS_EX_TOPMOST | WS_EX_APPWINDOW));
            let style = || unsafe { GetWindowLongPtrW(hud.hwnd(), GWL_EXSTYLE) } as u32;
            let visible = || unsafe { IsWindowVisible(hud.hwnd()) } != 0;
            let under_mouse = || unsafe { WindowFromPoint(POINT { x: 150, y: 150 }) } as isize;
            let calm = |what: &str| {
                thread::sleep(Duration::from_millis(150));
                assert_eq!(hud.foreground(), game, "{what}");
            };
            soon("el juego tiene el foco", || hud.foreground() == game);

            hud.show();
            calm("al enseñarse");
            assert!(visible());
            assert_eq!(style() & (WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW), WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW);
            assert_eq!(style() & WS_EX_APPWINDOW, 0);

            assert_eq!(under_mouse(), hud.hwnd);
            hud.let_through(true);
            assert_eq!(under_mouse(), game);
            hud.let_through(false);
            assert_eq!(under_mouse(), hud.hwnd);
            calm("al dejar pasar el ratón");

            hud.focus(None);
            soon("Steerbar tiene el foco para escribir", || hud.foreground() == hud.hwnd);
            hud.unfocus();
            soon("el foco vuelve al juego", || hud.foreground() == game);
            assert_ne!(style() & WS_EX_NOACTIVATE, 0);

            // De la tarjeta al lienzo y vuelta, sigue siendo del juego
            let canvas = Desktop::of(window(0, WS_EX_TOPMOST));
            canvas.show();
            calm("al salir el lienzo");
            hud.focus(Some(&canvas));
            soon("la tarjeta tiene el foco", || hud.foreground() == hud.hwnd);
            canvas.focus(Some(&hud));
            soon("el lienzo tiene el foco", || hud.foreground() == canvas.hwnd);
            assert_ne!(style() & WS_EX_NOACTIVATE, 0, "la tarjeta ya no lo coge con un clic");
            hud.unfocus();
            assert_eq!(hud.foreground(), canvas.hwnd, "y al enterarse de que lo ha perdido no se lo quita");
            canvas.hide();
            soon("al cerrar el lienzo vuelve al juego", || hud.foreground() == game);

            let place = Area { left: 40.0, top: 60.0, right: 300.0, bottom: 500.0 };
            hud.put(place);
            assert_eq!(hud.frame(), Some(place));
            let screen = hud.screen(None).unwrap();
            assert!(screen.left <= 40.0 && screen.right >= 300.0 && screen.top <= 60.0, "{screen:?}");
            assert_eq!(hud.screen(Some((41.0, 61.0))), Some(screen));
            hud.raise();
            hud.hide();
            assert!(!visible());
            hud.show();
            assert!(visible());
            calm("al moverse, ocultarse y volver");
        }
    }
}

/// Fuera de Windows solo se usa para probar la ventana durante el desarrollo
#[cfg(not(windows))]
pub use other::{Desktop, alert, confirm};

#[cfg(not(windows))]
mod other {
    use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

    use super::Area;

    pub fn alert(text: &str) {
        eprintln!("{text}");
    }

    /// Sin ventana donde preguntarlo, no
    pub fn confirm(text: &str) -> bool {
        eprintln!("{text}");
        false
    }

    pub struct Desktop(WebviewWindow);

    impl Desktop {
        pub fn visible(&self) -> bool { self.0.is_visible().unwrap_or(false) }

        pub fn new(window: &WebviewWindow) -> tauri::Result<Self> {
            Ok(Self(window.clone()))
        }

        pub fn show(&self) {
            let _ = self.0.show();
        }

        pub fn hide(&self) {
            let _ = self.0.hide();
        }

        pub fn raise(&self) {}

        pub fn handle(&self) -> isize { 0 }

        pub fn is_captured(&self) -> bool { false }

        pub fn capture(&self, _visible: bool) {}

        pub fn put(&self, to: Area) {
            let _ = self.0.set_size(PhysicalSize::new(to.right - to.left, to.bottom - to.top));
            let _ = self.0.set_position(PhysicalPosition::new(to.left, to.top));
        }

        pub fn let_through(&self, through: bool) {
            let _ = self.0.set_ignore_cursor_events(through);
        }

        pub fn focus(&self, _other: Option<&Self>) {
            let _ = self.0.set_focusable(true);
            let _ = self.0.set_focus();
        }

        pub fn browse(&self, url: &str) -> bool {
            let program = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
            std::process::Command::new(program).arg(url).spawn().is_ok()
        }

        pub fn is_focused(&self) -> bool {
            self.0.is_focused().unwrap_or_default()
        }

        pub fn unfocus(&self) {
            let _ = self.0.set_focusable(false);
        }

        pub fn let_go(&self) {
            self.unfocus();
        }

        pub fn dictate(&self, other: Option<&Self>) {
            self.focus(other);
        }

        pub fn foreground(&self) -> isize {
            0
        }

        pub fn program(&self, _window: isize) -> Option<String> {
            None
        }

        pub fn cursor(&self) -> Option<(f64, f64)> {
            self.0.cursor_position().ok().map(|p| (p.x, p.y))
        }

        pub fn frame(&self) -> Option<Area> {
            let (p, s) = (self.0.outer_position().ok()?, self.0.outer_size().ok()?);
            Some(area(p, s))
        }

        pub fn screen(&self, at: Option<(f64, f64)>) -> Option<Area> {
            let monitor = at.and_then(|(x, y)| self.0.monitor_from_point(x, y).ok()?);
            let work = *monitor.or(self.0.current_monitor().ok()?).or(self.0.primary_monitor().ok()?)?.work_area();
            Some(area(work.position, work.size))
        }

        pub fn scale(&self) -> f64 {
            self.0.scale_factor().unwrap_or(1.0)
        }

        pub fn button_down(&self) -> bool {
            false
        }
    }

    fn area(p: PhysicalPosition<i32>, s: PhysicalSize<u32>) -> Area {
        let (left, top) = (f64::from(p.x), f64::from(p.y));
        Area { left, top, right: left + f64::from(s.width), bottom: top + f64::from(s.height) }
    }
}
