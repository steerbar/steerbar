//! Lo que se le pide a Windows: dónde están los Documentos, la hora, la Papelera y cambiar un archivo por otro sin
//! quedarse a medias. Son cuatro funciones: no merece la pena traer una biblioteca.

use std::io;
use std::path::{Path, PathBuf};

#[cfg(windows)]
mod native {
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    use super::{Path, PathBuf, io};

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const DOCUMENTS: Guid = Guid(0xfdd3_9ad0, 0x238f, 0x46af, [0xad, 0xb4, 0x6c, 0x85, 0x48, 0x03, 0x69, 0xc7]);

    #[cfg(not(test))]
    #[repr(C)]
    struct FileOperation {
        window: *mut c_void,
        what: u32,
        from: *const u16,
        to: *const u16,
        how: u16,
        aborted: i32,
        names: *mut c_void,
        title: *const u16,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: *mut c_void, path: *mut *mut u16) -> i32;
        #[cfg(not(test))]
        fn SHFileOperationW(order: *mut FileOperation) -> i32;
    }
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoTaskMemFree(what: *mut c_void);
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(time: *mut [u16; 8]);
        fn ReplaceFileW(old: *const u16, new: *const u16, backup: *const u16, flags: u32, _: *mut c_void, _: *mut c_void) -> i32;
    }

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain([0]).collect()
    }

    pub fn documents() -> Option<PathBuf> {
        let mut path = std::ptr::null_mut();
        // SAFETY: si contesta que sí, `path` acaba en cero. Hay que soltarlo siempre, también si contesta que no.
        unsafe {
            let good = SHGetKnownFolderPath(&DOCUMENTS, 0, std::ptr::null_mut(), &mut path) == 0 && !path.is_null();
            let found = good.then(|| {
                let long = (0..).take_while(|n| *path.add(*n) != 0).count();
                PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(path, long)))
            });
            CoTaskMemFree(path.cast());
            found
        }
    }

    /// Año, mes, día, hora, minuto y segundo
    pub fn clock() -> [u16; 6] {
        let mut time = [0; 8];
        // SAFETY: son los ocho números que rellena
        unsafe { GetLocalTime(&mut time) };
        let [year, month, _, day, hour, minute, second, _] = time;
        [year, month, day, hour, minute, second]
    }

    #[cfg(not(test))]
    pub fn throw(path: &Path) -> bool {
        const DELETE: u32 = 3;
        // Sin preguntar ni enseñar nada, a la Papelera. Si no cabe en ella, Windows avisa antes de borrarlo del todo.
        const HOW: u16 = 0x40 | 0x10 | 0x4 | 0x400 | 0x4000;
        let Ok(path) = std::path::absolute(path) else { return false };
        // Es una lista, que acaba en otro cero
        let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
        let mut order = FileOperation { window: std::ptr::null_mut(), what: DELETE, from: from.as_ptr(), to: std::ptr::null(), how: HOW, aborted: 0, names: std::ptr::null_mut(), title: std::ptr::null() };
        // SAFETY: `from` vive hasta que acaba, y lo demás va vacío
        (unsafe { SHFileOperationW(&mut order) }) == 0 && order.aborted == 0
    }

    /// Conserva la fecha en que se creó y quién puede abrirlo, que con un cambio de nombre se perderían
    pub fn replace(old: &Path, new: &Path) -> io::Result<()> {
        const EVEN_IF_NOT_ALL_IS_KEPT: u32 = 2;
        let (old, new) = (wide(old), wide(new));
        // SAFETY: las dos rutas acaban en cero y viven hasta que acaba
        let done = unsafe { ReplaceFileW(old.as_ptr(), new.as_ptr(), std::ptr::null(), EVEN_IF_NOT_ALL_IS_KEPT, std::ptr::null_mut(), std::ptr::null_mut()) };
        if done == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }
}

#[cfg(windows)]
pub use native::{clock, documents, replace};

#[cfg(not(windows))]
pub fn documents() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join("Documents"))
}

#[cfg(not(windows))]
pub fn clock() -> [u16; 6] {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let (days, rest) = (now / 86400 + 719_468, now % 86400);
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36524 - day / 146_096) / 365;
    let of_year = day - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let (day, month) = (of_year - (153 * month + 2) / 5 + 1, if month < 10 { month + 3 } else { month - 9 });
    [year + era * 400 + u64::from(month <= 2), month, day, rest / 3600, rest / 60 % 60, rest % 60].map(|n| n as u16)
}

#[cfg(not(windows))]
pub fn replace(old: &Path, new: &Path) -> io::Result<()> {
    std::fs::rename(new, old)
}

/// A la Papelera. Las pruebas no se la llenan a nadie.
pub fn throw(path: &Path) -> bool {
    #[cfg(all(windows, not(test)))]
    return native::throw(path);
    #[cfg(any(not(windows), test))]
    std::fs::remove_file(path).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sabe_donde_estan_los_documentos_y_que_hora_es() {
        assert!(documents().is_none_or(|path| path.is_absolute()));
        let [year, month, day, hour, minute, second] = clock();
        assert!(year >= 2026 && (1..=12).contains(&month) && (1..=31).contains(&day) && hour < 24 && minute < 60 && second < 61);
    }
}
