//! Las ventanas de otras aplicaciones vistas con lo que Windows ofrece a los lectores de pantalla. Leerlas,
//! escribir en su cuadro y pulsar su botón no las pone delante ni te quita el foco.

use std::fmt::Display;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GA_ROOT, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, WindowFromPoint};
use windows::core::{BOOL, BSTR, PWSTR, Result};

use super::page::{COMPOSER, Node, Spot};

pub struct Eyes {
    automation: IUIAutomation,
    wanted: IUIAutomationCacheRequest,
}

/// Por qué no se ha podido, dicho a quien usa Steerbar
fn sorry(e: impl Display) -> String {
    format!("Windows no me ha dejado escribir en esa ventana: {e}")
}

impl Eyes {
    pub fn open() -> std::result::Result<Self, String> {
        // Windows falla si dos hilos lo encienden a la vez
        static ONE: Mutex<()> = Mutex::new(());
        let _turn = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut tries = 0;
        loop {
            match Self::start() {
                Err(_) if tries < 10 => tries += 1,
                done => return done.map_err(|e| e.to_string()),
            }
            thread::sleep(Duration::from_millis(300));
        }
    }

    fn start() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            // Todo de una vez, para no ir y volver a la otra aplicación por cada caja
            let wanted = automation.CreateCacheRequest()?;
            for property in [UIA_ControlTypePropertyId, UIA_AutomationIdPropertyId, UIA_ClassNamePropertyId, UIA_AriaRolePropertyId, UIA_NamePropertyId, UIA_ValueValuePropertyId, UIA_BoundingRectanglePropertyId] {
                wanted.AddProperty(property)?;
            }
            wanted.SetTreeScope(TreeScope_Subtree)?;
            wanted.SetAutomationElementMode(AutomationElementMode_None)?;
            Ok(Self { automation, wanted })
        }
    }

    /// Las que hay abiertas, también las minimizadas
    pub fn windows(&mut self, program: &str) -> Vec<isize> {
        windows_of(program).into_iter().map(|window| window.0 as isize).collect()
    }

    pub fn title(&self, window: isize) -> String {
        let mut text = [0; 512];
        let length = unsafe { GetWindowTextW(HWND(window as _), &mut text) };
        String::from_utf16_lossy(&text[..usize::try_from(length).unwrap_or(0)])
    }

    /// Si no se ve ni un trozo, deja de contar lo que cambia
    pub fn is_hidden(&self, window: isize) -> bool {
        is_hidden(HWND(window as _))
    }

    pub fn read(&mut self, window: isize) -> Option<Node> {
        let whole = unsafe { self.automation.ElementFromHandle(HWND(window as _)).and_then(|one| one.BuildUpdatedCache(&self.wanted)) };
        Some(node(&whole.ok()?, 0, &mut MAX_BOXES.clone()).alone())
    }

    /// Pedirle que enseñe el cuadro de escribir, que siempre está a la vista, no mueve nada, y hace
    /// que cuente lo que ha cambiado
    pub fn nudge(&mut self, window: isize) {
        let _ = self.composer(window, 0).and_then(|one| unsafe { one.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId)?.ScrollIntoView() });
    }

    pub fn write(&mut self, window: isize, nth: usize, text: &str) -> std::result::Result<(), String> {
        let composer = self.composer(window, nth).map_err(sorry)?;
        unsafe { composer.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|value| value.SetValue(&BSTR::from(text))) }.map_err(sorry)
    }

    pub fn press(&mut self, window: isize, spot: &Spot) -> std::result::Result<(), String> {
        let button = self.find(window, UIA_ButtonControlTypeId, spot.nth, |one| unsafe { one.CurrentName().is_ok_and(|name| name == spot.name.as_str()) && one.CurrentClassName().is_ok_and(|class| class.to_string().contains(spot.class)) }).map_err(|_| "Ha cambiado justo al enviarlo. Inténtalo otra vez".to_owned())?;
        if !unsafe { button.CurrentIsEnabled() }.map_err(sorry)?.as_bool() {
            return Err("No deja enviar nada en esta conversación. Prueba en una nueva".into());
        }
        unsafe { button.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).and_then(|button| button.Invoke()) }.map_err(sorry)
    }

    /// Está en una página metida dentro de la suya: de esas, [`Node::alone`] tampoco enseña nada
    fn is_embedded(&self, one: &IUIAutomationElement) -> bool {
        let up = |walker: &IUIAutomationTreeWalker, one: &IUIAutomationElement| unsafe { walker.GetParentElement(one) }.ok();
        let Ok(walker) = (unsafe { self.automation.ControlViewWalker() }) else { return true };
        let (mut at, mut within) = (up(&walker, one), false);
        for _ in 0..DEEPEST {
            let Some(here) = at else { return false };
            if unsafe { here.CurrentControlType() }.is_ok_and(|kind| kind == UIA_DocumentControlTypeId) {
                let address = unsafe { here.GetCurrentPropertyValue(UIA_ValueValuePropertyId) }.map(|value| value.to_string()).unwrap_or_default();
                if within && address.contains("://") {
                    return true;
                }
                within = true;
            }
            at = up(&walker, &here);
        }
        true
    }

    fn composer(&self, window: isize, nth: usize) -> Result<IUIAutomationElement> {
        self.find(window, UIA_EditControlTypeId, nth, |one| unsafe { one.CurrentClassName() }.is_ok_and(|class| class.to_string().contains(COMPOSER)))
    }

    /// La caja de un tipo que hace ese número entre las que cumplen algo, de arriba abajo
    fn find(&self, window: isize, kind: UIA_CONTROLTYPE_ID, nth: usize, fits: impl Fn(&IUIAutomationElement) -> bool) -> Result<IUIAutomationElement> {
        unsafe {
            let same = self.automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(kind.0))?;
            let all = self.automation.ElementFromHandle(HWND(window as _))?.FindAll(TreeScope_Descendants, &same)?;
            let found = (0..all.Length()?).filter_map(|n| all.GetElement(n).ok()).filter(|one| fits(one) && !self.is_embedded(one)).nth(nth);
            found.ok_or_else(|| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, "no encuentro su cuadro de escribir"))
        }
    }
}

/// Una ventana de verdad tiene unos miles de cajas, y no llega a cien una dentro de otra
const MAX_BOXES: usize = 60_000;
const DEEPEST: usize = 250;

/// `left` es cuántas quedan por leer
fn node(one: &IUIAutomationElement, depth: usize, left: &mut usize) -> Node {
    let text = |s: Result<BSTR>| s.map(|s| s.to_string()).unwrap_or_default();
    unsafe {
        let children = one.GetCachedChildren().ok();
        let count = if depth < DEEPEST { children.as_ref().and_then(|all| all.Length().ok()).unwrap_or(0) } else { 0 };
        let area = one.CachedBoundingRectangle().unwrap_or_default();
        Node {
            kind: one.CachedControlType().map_or(0, |kind| kind.0),
            id: text(one.CachedAutomationId()),
            class: text(one.CachedClassName()),
            aria: text(one.CachedAriaRole()),
            name: text(one.CachedName()),
            value: one.GetCachedPropertyValue(UIA_ValueValuePropertyId).map(|v| v.to_string()).unwrap_or_default(),
            area: [area.left, area.top, area.right, area.bottom],
            children: (0..count).map_while(|n| { *left = left.checked_sub(1)?; Some(children.as_ref()?.GetElement(n).ok().map(|child| node(&child, depth + 1, left))) }).flatten().collect(),
        }
    }
}

/// Las ventanas con título que tiene abiertas un programa, también las minimizadas
fn windows_of(program: &str) -> Vec<HWND> {
    unsafe extern "system" fn add(window: HWND, all: LPARAM) -> BOOL {
        let all = unsafe { &mut *(all.0 as *mut Vec<HWND>) };
        if unsafe { IsWindowVisible(window).as_bool() && GetWindowTextLengthW(window) > 0 } && !is_console(window) {
            all.push(window);
        }
        true.into()
    }
    let mut all = Vec::<HWND>::new();
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut all as isize)) };
    all.retain(|&window| program_of(window).is_some_and(|name| name.eq_ignore_ascii_case(program)));
    all
}

/// Claude Code en una consola también se llama `claude.exe`, y Windows dice que la ventana es suya
fn is_console(window: HWND) -> bool {
    let mut class = [0; 64];
    let length = unsafe { GetClassNameW(window, &mut class) };
    String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0)]) == "ConsoleWindowClass"
}

fn program_of(window: HWND) -> Option<String> {
    let (mut process, mut path, mut length) = (0, [0u16; 1024], 1024);
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut process));
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let found = QueryFullProcessImageNameW(handle, PROCESS_NAME_FORMAT(0), PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(handle);
        found.ok()?;
    }
    String::from_utf16_lossy(&path[..length as usize]).rsplit('\\').next().map(str::to_owned)
}

fn is_hidden(window: HWND) -> bool {
    unsafe {
        if IsIconic(window).as_bool() {
            return true;
        }
        if GetForegroundWindow() == window {
            return false;
        }
        let mut r = RECT::default();
        let _ = GetWindowRect(window, &mut r);
        !(1..12).flat_map(|x| (1..12).map(move |y| (x, y))).any(|(x, y)| {
            let at = POINT { x: r.left + (r.right - r.left) * x / 12, y: r.top + (r.bottom - r.top) * y / 12 };
            GetAncestor(WindowFromPoint(at), GA_ROOT) == window
        })
    }
}
