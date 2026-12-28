//! Durante el arrastre seguimos el modo de la pantalla de destino. El plazo
//! anterior marca el siguiente, para que el trabajo de cada paso no se sume
//! al período. En reposo el temporizador no está armado.
use std::time::{Duration, Instant};

use crate::desktop::Area;

pub struct Clock {
    screen: Option<Area>,
    period: Duration,
    next: Instant,
    #[cfg(windows)]
    timer: win::Timer,
}

fn interval(hz: u32) -> Duration {
    let hz = if (20..=1000).contains(&hz) { hz } else { 60 };
    Duration::from_secs_f64(1.0 / f64::from(hz))
}

impl Clock {
    pub fn new() -> Self {
        Self {
            screen: None,
            period: interval(60),
            next: Instant::now(),
            #[cfg(windows)]
            timer: win::Timer::new(),
        }
    }

    pub fn idle(&mut self) {
        self.screen = None;
    }

    pub fn wait(&mut self, screen: Area, started: Instant) {
        if self.screen != Some(screen) {
            self.screen = Some(screen);
            #[cfg(windows)]
            { self.period = interval(win::refresh(screen)); }
            self.next = started;
        }
        self.step();
    }

    fn step(&mut self) {
        let now = Instant::now();
        self.next += self.period;
        // Si un cambio de monitor bloqueó el hilo, tomar una muestra nueva
        // enseguida. Nunca reproducir una cola de posiciones antiguas.
        if self.next <= now {
            self.next = now;
            return;
        }
        let delay = self.next - now;
        #[cfg(windows)]
        if self.timer.wait(delay) { return; }
        std::thread::sleep(delay);
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::{mem::size_of, ptr::null};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, POINT, WAIT_OBJECT_0};
    use windows_sys::Win32::Graphics::Gdi::{
        DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW,
        MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromPoint,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, SYNCHRONIZATION_SYNCHRONIZE,
        SetWaitableTimer, TIMER_MODIFY_STATE, WaitForSingleObject,
    };

    pub fn refresh(screen: Area) -> u32 {
        let point = POINT {
            x: ((screen.left + screen.right) * 0.5) as i32,
            y: ((screen.top + screen.bottom) * 0.5) as i32,
        };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        unsafe {
            let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
            if GetMonitorInfoW(monitor, &mut info.monitorInfo) != 0
                && EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) != 0
            {
                return mode.dmDisplayFrequency;
            }
        }
        60
    }

    pub struct Timer(HANDLE);
    impl Timer {
        pub fn new() -> Self {
            let access = TIMER_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE;
            Self(unsafe { CreateWaitableTimerExW(null(), null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, access) })
        }

        pub fn wait(&self, delay: Duration) -> bool {
            if self.0.is_null() { return false; }
            // Un solo vencimiento relativo, en unidades de 100 ns.
            let due = -((delay.as_nanos() / 100).max(1) as i64);
            unsafe {
                SetWaitableTimer(self.0, &due, 0, None, null(), 0) != 0
                    && WaitForSingleObject(self.0, 100) == WAIT_OBJECT_0
            }
        }
    }
    impl Drop for Timer {
        fn drop(&mut self) {
            if !self.0.is_null() { unsafe { CloseHandle(self.0); } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periodo_segun_el_monitor() {
        for hz in [60, 75, 120, 144, 165, 240, 288, 360, 500] {
            assert!((interval(hz).as_secs_f64() * f64::from(hz) - 1.0).abs() < 0.000001);
        }
        for hz in [0, 1, u32::MAX] {
            assert_eq!(interval(hz), interval(60));
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "medición manual del reloj sin mover ventanas ni enviar entradas"]
    fn medir_cadencia() {
        use windows_sys::Win32::Foundation::{LPARAM, RECT};
        use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
        unsafe extern "system" fn display(_: HMONITOR, _: HDC, r: *mut RECT, _: LPARAM) -> i32 {
            let screen = Area::from(unsafe { *r });
            let label = if screen.left == 0.0 && screen.top == 0.0 { "principal" } else { "secundaria" };
            println!("Pantalla {label}: {} Hz", win::refresh(screen));
            1
        }
        unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(display), 0); }
        for hz in [60, 144, 280, 288] {
            let mut clock = Clock::new();
            clock.period = interval(hz);
            let mut samples = Vec::new();
            let start = Instant::now();
            let mut prev = start;
            for _ in 0..hz * 2 {
                clock.step();
                let now = Instant::now();
                samples.push((now - prev).as_secs_f64() * 1000.0);
                prev = now;
            }
            samples.sort_by(f64::total_cmp);
            let rate = samples.len() as f64 / (prev - start).as_secs_f64();
            println!("{hz} Hz, {rate:.2} pasos/s, p50 {:.3} ms, p95 {:.3} ms", samples[samples.len()/2], samples[samples.len()*95/100]);
        }
    }
}
