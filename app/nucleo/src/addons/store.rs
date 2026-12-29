//! Adding and removing plugins from the card, without looking for folders. The ones on offer are made by
//! Steerbar; anyone else's are copied by hand into the plugins folder. A newly added one starts turned off,
//! like any other.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::voice::curl;

/// They all come together in the published release. Nothing is used unless it matches, byte for byte, what was
/// checked when this version of Steerbar was built: when new ones are published, update the address, the size
/// and the hash here.
const PACK: &str = "https://github.com/steerbar/steerbar/releases/download/v1.2.0/Steerbar-plugins.zip";
const SIZE: usize = 1_565_102;
const SHA256: &str = "a243bbe4e6d7e3f988070f0ea6d23f93e76c30f24a587c6b58dd72ca4f70969e";

macro_rules! ours {
    ($($id:literal),*) => { [$(($id, include_str!(concat!("../../../../plugins/", $id, "/steerbar.json")))),*] };
}

/// What each one says about itself
const OURS: [(&str, &str); 4] = ours!["hermes", "pi", "apariencias", "hyperglass-live"];

/// The ones that can be added right now
pub fn offers(is_here: impl Fn(&str) -> bool) -> Vec<Value> {
    let sheet = |text: &str| serde_json::from_str::<Value>(text).ok();
    let shown = |all: Value| json!({ "id": all["id"], "name": all["name"], "description": all["description"], "translations": all["translations"], "agent": all["agent"].is_object() });
    OURS.iter().filter(|(id, _)| !is_here(id)).filter_map(|(_, text)| sheet(text).map(shown)).collect()
}

/// Downloads one and leaves it in the plugins folder, whole or not at all
pub fn add(id: &str, plugins: &Path) -> Result<(), String> {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    if !OURS.iter().any(|(known, _)| *known == id) {
        return Err("Ese plugin ya no está en su carpeta".into());
    }
    let to = plugins.join(id);
    if to.exists() {
        return Err("Ya hay una carpeta con ese nombre en la de los plugins".into());
    }
    // Starts with a dot: while it's being prepared it doesn't count as a plugin
    let draft = plugins.join(".nuevo");
    let _ = fs::remove_dir_all(&draft);
    let done = fs::create_dir_all(&draft).map_err(explain).and_then(|()| fetch(&draft.join(ZIP))).and_then(|()| unpack(&draft, id)).and_then(|()| fs::rename(draft.join(id), &to).map_err(explain));
    let _ = fs::remove_dir_all(&draft);
    done
}

const ZIP: &str = "plugins.zip";

fn explain(e: std::io::Error) -> String {
    format!("No se ha podido guardar: {e}")
}

fn fetch(to: &Path) -> Result<(), String> {
    let mut curl = curl();
    curl.args(["--fail", "--location", "--silent", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "20", "--max-time", "300", "--retry", "2"]);
    curl.args(["--max-filesize", &SIZE.to_string(), "--output"]).arg(to).arg(PACK);
    let ended = curl.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let ended = ended.map_err(|e| format!("No se ha podido empezar a descargar: {e}"))?;
    if !ended.success() {
        return Err(format!("No se ha podido descargar (curl {}). Mira si tienes conexión a internet", ended.code().unwrap_or(-1)));
    }
    if is_ours(&fs::read(to).map_err(explain)?) { Ok(()) } else { Err("Lo descargado no es lo que se comprobó al hacer esta versión de Steerbar, y no se ha puesto".into()) }
}

fn is_ours(pack: &[u8]) -> bool {
    pack.len() == SIZE && Sha256::digest(pack).iter().map(|b| format!("{b:02x}")).collect::<String>() == SHA256
}

/// Opened with the `tar` that comes with Windows, which also understands zip
fn unpack(draft: &Path, id: &str) -> Result<(), String> {
    let mut tar = crate::voice::system("tar");
    let ended = tar.arg("-xf").arg(draft.join(ZIP)).arg("-C").arg(draft).arg(id).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    if ended.is_ok_and(|ended| ended.success()) { Ok(()) } else { Err("No se ha podido abrir lo descargado".into()) }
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
    use crate::addons::manifest::Manifest;

    #[test]
    fn offers_the_steerbar_ones_that_are_missing() {
        let ids = |all: &[Value]| all.iter().map(|one| one["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        let all = offers(|_| false);
        assert_eq!(ids(&all), ["hermes", "pi", "apariencias", "hyperglass-live"]);
        assert!(all.iter().all(|one| one["name"].is_string() && one["description"].is_string() && one["translations"]["en"]["description"].is_string()));
        assert_eq!(all.iter().map(|one| one["agent"] == true).collect::<Vec<_>>(), [true, true, false, false]);
        assert_eq!(ids(&offers(|id| id == "pi")), ["hermes", "apariencias", "hyperglass-live"]);
        for (id, _) in OURS {
            let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins").join(id);
            assert_eq!(Manifest::read(&folder).unwrap().id, id, "its folder is called the same");
        }
    }

    #[test]
    fn only_what_was_checked_is_accepted() {
        assert!(!is_ours(b"otra cosa") && !is_ours(&vec![0; SIZE]));
        let nowhere = Path::new("no-hay");
        assert!(add("de-otro", nowhere).is_err() && !nowhere.exists());
    }
}
