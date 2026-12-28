//! Una tecla que le llega a Steerbar aunque estés en otro programa: Ctrl y la que hay a la
//! izquierda del 1, que en un teclado español es la º. Los demás dejan de recibirla, así que solo
//! se le pide a Windows mientras sirva para algo.

#[cfg(windows)]
pub use windows::Key;

#[cfg(windows)]
mod windows {
    use std::mem::zeroed;
    use std::ptr::null_mut;
    use std::sync::mpsc::channel;
    use std::thread;
    use std::time::Duration;

    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetKeyNameTextW, MAPVK_VSC_TO_VK, MOD_CONTROL, MOD_NOREPEAT, MapVirtualKeyW, RegisterHotKey, UnregisterHotKey,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, PostThreadMessageW, WM_HOTKEY, WM_QUIT};

    /// Su sitio en el teclado, que es el mismo en todos los idiomas
    const BESIDE_ONE: u32 = 0x29;

    /// Mientras exista, la tecla es de Steerbar
    pub struct Key {
        thread: u32,
    }

    impl Key {
        /// `pressed` recibe `true` al pulsarla y `false` al soltarla
        pub fn watch(pressed: impl Fn(bool) + Send + 'static) -> Result<Self, String> {
            let (tell, told) = channel();
            thread::spawn(move || unsafe {
                let key = MapVirtualKeyW(BESIDE_ONE, MAPVK_VSC_TO_VK);
                let ours = RegisterHotKey(null_mut(), 1, MOD_CONTROL | MOD_NOREPEAT, key) != 0;
                let _ = tell.send(ours.then(|| GetCurrentThreadId()));
                if !ours {
                    return;
                }
                let mut message = zeroed();
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                    if message.message == WM_HOTKEY {
                        pressed(true);
                        // Windows avisa de que se ha pulsado, pero no de que se ha soltado
                        while GetAsyncKeyState(key as i32) < 0 {
                            thread::sleep(Duration::from_millis(15));
                        }
                        pressed(false);
                    }
                }
                UnregisterHotKey(null_mut(), 1);
            });
            let thread = told.recv().ok().flatten().ok_or_else(|| format!("Otro programa ya usa {}.", Self::name()))?;
            Ok(Self { thread })
        }

        /// Cómo se llama en este teclado, como «Ctrl + º»
        pub fn name() -> String {
            let mut text = [0u16; 32];
            let length = unsafe { GetKeyNameTextW((BESIDE_ONE << 16) as i32, text.as_mut_ptr(), text.len() as i32) };
            format!("Ctrl + {}", String::from_utf16_lossy(&text[..length.max(0) as usize]))
        }
    }

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
        }
    }

    #[cfg(test)]
    mod tests {
        use std::time::Instant;

        use super::*;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_CONTROL};

        fn send(key: u32, up: bool) {
            let input = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key as u16, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 } },
            };
            unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
        }

        #[test]
        fn avisa_al_pulsarla_y_al_soltarla_y_no_se_la_quita_a_otro() {
            let (tell, told) = channel();
            let key = Key::watch(move |down| tell.send((down, Instant::now())).unwrap()).unwrap();
            assert!(Key::name().len() > "Ctrl + ".len(), "{}", Key::name());
            let taken = Key::watch(|_| {});
            assert!(taken.is_err_and(|e| e.contains("Ctrl + ")), "ya es de otro");

            let code = unsafe { MapVirtualKeyW(BESIDE_ONE, MAPVK_VSC_TO_VK) };
            send(VK_CONTROL.into(), false);
            send(code, false);
            let (down, at) = told.recv_timeout(Duration::from_secs(2)).unwrap();
            assert!(down);
            thread::sleep(Duration::from_millis(300));
            assert!(told.try_recv().is_err(), "sigue pulsada");
            send(code, true);
            send(VK_CONTROL.into(), true);
            let (down, later) = told.recv_timeout(Duration::from_secs(2)).unwrap();
            assert!(!down && later - at >= Duration::from_millis(300));

            drop(key);
            thread::sleep(Duration::from_millis(200));
            assert!(Key::watch(|_| {}).is_ok(), "al soltarla queda libre");
        }
    }
}

#[cfg(not(windows))]
pub struct Key;

#[cfg(not(windows))]
impl Key {
    pub fn watch(_pressed: impl Fn(bool) + Send + 'static) -> Result<Self, String> {
        Err("Solo la hay en Windows.".into())
    }

    pub fn name() -> String {
        String::new()
    }
}
