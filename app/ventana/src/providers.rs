//! Solo las dos aplicaciones conocidas. La interfaz nunca proporciona rutas ni argumentos.
use crate::desktop::Desktop;
use serde_json::{Value, json};

#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::{env, path::PathBuf, process::Command};
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowTextLengthW, IsIconic, IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
    };

    type Window = (&'static str, isize);

    /// Claude Code en una consola también se llama `claude.exe`, y Windows dice que la ventana es suya
    fn is_console(hwnd: HWND) -> bool {
        let mut class = [0; 64];
        let length = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
        String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0)]) == "ConsoleWindowClass"
    }

    /// La trae delante, si se deja
    fn front(hwnd: HWND) -> bool {
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindowAsync(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd) != 0
        }
    }

    // Examina solo el proceso de ventanas con título. No guarda los títulos.
    pub fn windows(desktop: &Desktop) -> [Window; 2] {
        struct Search<'a>(&'a Desktop, [Window; 2]);
        unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> i32 {
            let search = unsafe { &mut *(data as *mut Search<'_>) };
            if unsafe { IsWindowVisible(hwnd) != 0 && GetWindowTextLengthW(hwnd) > 0 } && !is_console(hwnd) {
                if let Some(exe) = search.0.program(hwnd as isize) {
                    for (name, found) in &mut search.1 {
                        if *found == 0 && exe.eq_ignore_ascii_case(name) {
                            *found = hwnd as isize;
                        }
                    }
                }
            }
            search.1.iter().any(|(_, id)| *id == 0) as i32
        }
        let mut search = Search(desktop, [("claude.exe", 0), ("chatgpt.exe", 0)]);
        unsafe {
            EnumWindows(Some(visit), (&mut search as *mut Search<'_>) as LPARAM);
        }
        search.1
    }

    fn destination(index: usize) -> Option<String> {
        let home = PathBuf::from(env::var_os("LOCALAPPDATA")?);
        let (family, app, name) = [
            ("Claude_pzs8sxrjxfjjc", "Claude", "Claude"),
            ("OpenAI.Codex_2p2nqsd0c76g0", "App", "ChatGPT"),
        ][index];
        if home.join("Packages").join(family).is_dir() {
            return Some(format!(r"shell:AppsFolder\{family}!{app}"));
        }
        let shortcut = PathBuf::from(env::var_os("APPDATA")?).join(r"Microsoft\Windows\Start Menu\Programs");
        [shortcut.join(format!("{name}.lnk")), shortcut.join(name).join(format!("{name}.lnk"))]
            .into_iter()
            .find(|p| p.is_file())
            .map(|p| p.to_string_lossy().into_owned())
    }

    pub fn available(desktop: &Desktop) -> Value {
        let found = windows(desktop);
        let has = |i: usize| found[i].1 != 0 || destination(i).is_some();
        json!({ "claude": has(0), "chatgpt": has(1) })
    }

    /// `terminal` es la ventana donde está esa sesión, si no es de la aplicación
    pub fn open(desktop: &Desktop, provider: &str, terminal: Option<isize>) -> Result<(), String> {
        let index = match provider {
            "claude" => 0,
            "chatgpt" => 1,
            _ => return Err("Esta aplicación solo se puede observar.".into()),
        };
        if let Some(hwnd) = terminal {
            return if front(hwnd as HWND) { Ok(()) } else { Err("Windows no ha dejado traer esa terminal delante.".into()) };
        }
        let hwnd = windows(desktop)[index].1 as HWND;
        if !hwnd.is_null() && front(hwnd) {
            return Ok(());
        }
        let to = destination(index).ok_or("Abre la aplicación desde Inicio para que Steerbar pueda encontrarla.")?;
        let root = env::var_os("SystemRoot").ok_or("Windows no está disponible.")?;
        Command::new(PathBuf::from(root).join("explorer.exe"))
            .arg(to)
            .creation_flags(0x08000000)
            .spawn()
            .map(|_| ())
            .map_err(|_| "No se pudo abrir la aplicación. Prueba desde Inicio.".into())
    }
}
#[cfg(windows)]
pub use win::{available, open};

#[cfg(not(windows))]
pub fn available(_: &Desktop) -> Value {
    json!({})
}
#[cfg(not(windows))]
pub fn open(_: &Desktop, _: &str, _: Option<isize>) -> Result<(), String> {
    Err("Disponible en Windows.".into())
}
