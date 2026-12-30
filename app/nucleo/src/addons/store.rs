//! Descarga y sustitución de un plugin sin tocar sus datos ni los demás programas.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use sha2::{Digest, Sha256};

use super::{Addons, Found, catalog::Offer, manifest};
#[cfg(not(all(feature = "pretend", debug_assertions)))]
const SOURCE: &str = "https://github.com/steerbar/steerbar/releases/download/";
const ORIGINAL: &str = "v1.2.0/Steerbar-plugins.zip";
const ZIP: &str = "plugins.zip";
const CHANGED: &str = "Su carpeta ha cambiado mientras lo mirabas. Repásalo y vuelve a pulsar";
const INVALID: &str = "La descarga no coincide con el catálogo de plugins";

/// Se limpia únicamente la carpeta recién creada por esta descarga.
pub(super) struct Draft(PathBuf);

impl Draft {
    pub fn new(home: &Path) -> Result<Self, String> {
        let path = home.join(format!(".nuevo-{}", crate::token().map_err(explain)?));
        fs::create_dir(&path).map_err(explain)?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn explain(e: std::io::Error) -> String {
    format!("No se ha podido guardar: {e}")
}

pub(super) fn fetch(asset: &str, to: &Path, max: u64) -> Result<(), String> {
    #[cfg(all(feature = "pretend", debug_assertions))]
    {
        let source = std::env::var_os("STEERBAR_CATALOGO").ok_or("No se ha podido abrir lo descargado")?;
        fs::copy(PathBuf::from(source).join(asset), to).map_err(explain)?;
    }
    #[cfg(not(all(feature = "pretend", debug_assertions)))]
    {
        let mut curl = crate::voice::curl();
        let limit = if asset.ends_with("/catalog.json") { "15" } else { "300" };
        curl.args(["--disable", "--fail", "--location", "--silent", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "10", "--max-time", limit]);
        curl.args(["--max-filesize", &max.to_string(), "--output"]).arg(to).arg(format!("{SOURCE}{asset}"));
        let ended = curl.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        let ended = ended.map_err(|e| format!("No se ha podido empezar a descargar: {e}"))?;
        if !ended.success() {
            return Err(format!("No se ha podido descargar (curl {}). Mira si tienes conexión a internet", ended.code().unwrap_or(-1)));
        }
    }
    if fs::metadata(to).map_err(explain)?.len() > max {
        return Err(INVALID.into());
    }
    Ok(())
}

impl Offer {
    fn prepare(&self, draft: &Path) -> Result<PathBuf, String> {
        let file = draft.join(ZIP);
        let asset = if self.original() {
            ORIGINAL.to_owned()
        } else {
            format!("plugins-v1/{}-{}.zip", self.id, self.sha256)
        };
        fetch(&asset, &file, self.size)?;
        let bytes = fs::read(&file).map_err(explain)?;
        if bytes.len() as u64 != self.size || format!("{:x}", Sha256::digest(&bytes)) != self.sha256 {
            return Err(INVALID.into());
        }
        // El tar del sistema solo recibe el ZIP ya comprobado y el id de la ficha firmada.
        let mut tar = crate::voice::system("tar");
        let done = tar.arg("-xf").arg(file).arg("-C").arg(draft).arg(&self.id).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        if !done.is_ok_and(|s| s.success()) {
            return Err("No se ha podido abrir lo descargado".into());
        }
        let folder = draft.join(&self.id);
        let plugin = manifest::Manifest::read(&folder)?;
        if plugin.id != self.id || plugin.version != self.version || manifest::print_of(&folder)? != self.print {
            return Err(INVALID.into());
        }
        Ok(folder)
    }

    pub(super) fn can_update(&self, found: &Found) -> bool {
        found.manifest.as_ref().is_ok_and(|m| self.replaces(&m.version, &found.print))
            && found.folder.file_name().is_some_and(|name| name == self.id.as_str())
            && fs::symlink_metadata(&found.folder).is_ok_and(|m| m.is_dir() && !m.is_symlink())
    }
}

impl Addons {
    /// Se descarga sin el cerrojo del estante y sin cerrar el que está funcionando.
    pub(super) fn install(&self, id: &str, target: Option<&str>, update: bool) -> Result<(), String> {
        let to = self.folder().join(id);
        let (offer, before) = {
            let mut shelf = self.lock();
            self.scan(&mut shelf, true);
            let offer = shelf.catalog.find(id).ok_or("Ese plugin ya no está en su carpeta")?;
            if target != Some(&offer.print) {
                return Err(CHANGED.into());
            }
            let before = if update {
                let found = shelf.found.get(id).filter(|f| offer.can_update(f)).ok_or(CHANGED)?;
                Some(found.print.clone())
            } else {
                if shelf.found.contains_key(id) || to.try_exists().map_err(explain)? {
                    return Err("Ya hay una carpeta con ese nombre en la de los plugins".into());
                }
                None
            };
            (offer.clone(), before)
        };
        let draft = Draft::new(&self.home)?;
        let ready = offer.prepare(draft.path())?;
        let _turn = self.changes.lock().unwrap_or_else(|e| e.into_inner());
        let running = {
            let mut shelf = self.lock();
            self.scan(&mut shelf, true);
            if shelf.found.get(id).map(|f| &f.print) != before.as_ref() || shelf.catalog.find(id).map(|p| &p.print) != Some(&offer.print) {
                return Err(CHANGED.into());
            }
            shelf.runs.remove(id)
        };
        let restart = running.is_some();
        if let Some((_, run)) = running {
            run.stop();
        }
        let mut shelf = self.lock();
        let result = if shelf.catalog.find(id).map(|p| &p.print) != Some(&offer.print) || manifest::print_of(&ready).as_ref() != Ok(&offer.print) {
            Err(CHANGED.into())
        } else if let Some(print) = &before {
            replace(&ready, &to, print, &self.home.join("plugins-anteriores"))
        } else if to.exists() {
            Err(CHANGED.into())
        } else {
            fs::rename(ready, &to).map_err(explain)
        };
        self.scan(&mut shelf, true);
        if result.is_ok() {
            // También se olvida cualquier autorización antigua de una carpeta que había desaparecido.
            shelf.saved.on.remove(id);
            self.keep(&shelf);
        } else if restart && shelf.found.get(id).is_some_and(|f| shelf.saved.on.get(id) == Some(&f.print)) {
            self.open(&mut shelf, id);
        }
        result
    }
}

/// Se guarda la versión anterior fuera de la carpeta que se escanea. Nunca se borra al limpiar el borrador.
fn replace(ready: &Path, to: &Path, print: &str, backups: &Path) -> Result<(), String> {
    if !fs::symlink_metadata(to).is_ok_and(|m| m.is_dir() && !m.is_symlink()) || manifest::print_of(to)? != print {
        return Err(CHANGED.into());
    }
    fs::create_dir_all(backups).map_err(explain)?;
    let backup = backups.join(format!("{}-{}", to.file_name().unwrap_or_default().to_string_lossy(), &crate::token().map_err(explain)?[..12]));
    fs::rename(to, &backup).map_err(explain)?;
    if let Err(e) = fs::rename(ready, to) {
        fs::rename(backup, to).map_err(explain)?;
        return Err(explain(e));
    }
    Ok(())
}

/// Removes a plugin that is already closed. Its folder and anything it had saved go to the Recycle Bin, in case
/// you change your mind.
pub fn remove(folder: &Path, data: &Path) -> Result<(), String> {
    let failed = || "No se ha podido quitar su carpeta. Puede que la esté usando otro programa".to_owned();
    // If it's a link to another folder, as when someone is developing it, only the link is removed
    let is_link = fs::symlink_metadata(folder).is_ok_and(|meta| meta.file_type().is_symlink());
    if is_link {
        fs::remove_dir(folder).map_err(|_| failed())?;
    }
    let all: Vec<PathBuf> = [folder, data].into_iter().filter(|path| path.is_dir()).map(Path::to_owned).collect();
    if all.is_empty() || throw(&all) { Ok(()) } else { Err(failed()) }
}

/// To the Windows Recycle Bin
#[cfg(all(windows, not(test)))]
fn throw(all: &[PathBuf]) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW, SHFileOperationW};
    use windows::core::PCWSTR;
    // One after another, each ending in a zero, plus one more zero at the end
    let Ok(all) = all.iter().map(std::path::absolute).collect::<Result<Vec<_>, _>>() else { return false };
    let from: Vec<u16> = all.iter().flat_map(|path| path.as_os_str().encode_wide().chain([0])).chain([0]).collect();
    // If something doesn't fit in the Recycle Bin, Windows asks before deleting it for good
    let how = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOF_WANTNUKEWARNING;
    let mut order = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: how.0 as u16, ..Default::default() };
    (unsafe { SHFileOperationW(&mut order) }) == 0 && !order.fAnyOperationsAborted.as_bool()
}

#[cfg(any(not(windows), test))]
fn throw(all: &[PathBuf]) -> bool {
    all.iter().all(|path| fs::remove_dir_all(path).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn si_no_se_puede_poner_la_nueva_se_recupera_la_anterior() {
        let home = manifest::tests::folder("cambio", json!({}));
        let to = home.join("eco");
        fs::create_dir(&to).unwrap();
        fs::write(to.join("texto"), "antes").unwrap();
        let print = manifest::print_of(&to).unwrap();
        let ready = home.join("nueva");
        assert!(replace(&ready, &to, &print, &home.join("copias")).is_err());
        assert_eq!(manifest::print_of(&to).unwrap(), print);
        fs::create_dir(&ready).unwrap();
        fs::write(to.join("texto"), "local").unwrap();
        assert_eq!(replace(&ready, &to, &print, &home.join("copias")).unwrap_err(), CHANGED);
        assert_eq!(fs::read_to_string(to.join("texto")).unwrap(), "local");
        fs::remove_dir_all(home).unwrap();
    }
}
