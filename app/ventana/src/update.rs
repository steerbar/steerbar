//! Cambiar de versión sin molestar. Una versión nueva llega a la carpeta `version-nueva` de
//! Steerbar con su firma, y solo se instala si la ha firmado quien hace Steerbar y es posterior a
//! esta. La que había se guarda en `version-anterior`, al lado del programa, por si hubiera que
//! volver.
//!
//! A esa carpeta la trae [`watch`], de donde se publican, si no se le ha dicho que no. De internet
//! no se cree nada: lo que vale es la firma.

use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use std::{env, fs, io, thread};

use minisign_verify::{PublicKey, Signature};
use steerbar_nucleo::{curl, data_dir, note};

use crate::desktop::confirm;

/// Con esta clave se comprueba la firma. La que firma no está en el programa ni en el código.
const KEY: &str = include_str!("../firma.pub");
const PROGRAM: &str = "Steerbar.exe";
const PREVIOUS: &str = "version-anterior";
const AFTER: &str = "--despues-de";
const ARRIVED: &str = "version-nueva";
/// Aquí está siempre la última versión publicada
const SOURCE: &str = "https://github.com/steerbar/steerbar/releases/latest/download";
const EVERY: Duration = Duration::from_secs(6 * 3600);
/// Nadie va a llenar el disco con algo que diga ser Steerbar
const LARGEST: u64 = 100 << 20;

/// Mira de vez en cuando si ha llegado una versión nueva, y la instala cuando no estorba
pub fn follow(idle: impl Fn() -> bool, exit: impl Fn()) {
    let dir = data_dir().join(ARRIVED);
    let mut problem = String::new();
    loop {
        thread::sleep(Duration::from_secs(4));
        match waiting(&dir, KEY, env!("CARGO_PKG_VERSION")) {
            Ok(None) => {}
            Ok(Some((version, program))) if idle() => {
                note(&format!("Instalando Steerbar {version}"));
                match env::current_exe().and_then(|here| replace(&here, &program, open)) {
                    Ok(()) => {
                        let _ = fs::remove_dir_all(&dir);
                        return exit();
                    }
                    Err(e) => note(&format!("No se ha podido instalar: {e}")),
                }
                // Lo que ha fallado una vez volvería a fallar cada cuatro segundos
                thread::sleep(Duration::from_secs(600));
            }
            Ok(Some(_)) => {}
            // Puede estar todavía a medio copiar: se apunta una vez y se vuelve a mirar
            Err(e) if e != problem => {
                note(&format!("Hay una versión nueva que no vale: {e}"));
                problem = e;
            }
            Err(_) => {}
        }
    }
}

/// Mira de vez en cuando si se ha publicado una versión nueva. Instalarla es cosa de [`follow`].
pub fn watch(wanted: impl Fn() -> bool) {
    let mut problem = String::new();
    // Al arrancar hay cosas más urgentes
    thread::sleep(Duration::from_secs(60));
    loop {
        if wanted() {
            match bring(&data_dir(), KEY, env!("CARGO_PKG_VERSION"), download) {
                Ok(Some(version)) => note(&format!("Descargado Steerbar {version}")),
                Ok(None) => problem.clear(),
                // Sin internet se repetiría todo el día
                Err(e) if e != problem => {
                    note(&format!("No se ha podido mirar si hay una versión nueva: {e}"));
                    problem = e;
                }
                Err(_) => {}
            }
        }
        thread::sleep(EVERY);
    }
}

/// La firma ocupa poco y dice de qué versión es: el programa solo se descarga si hace falta
fn bring(data: &Path, key: &str, current: &str, get: impl Fn(&str, &Path, u64) -> Result<(), String>) -> Result<Option<String>, String> {
    let (dir, ready) = (data.join("descarga"), data.join(ARRIVED));
    let (program, signature) = (dir.join(PROGRAM), dir.join(PROGRAM).with_extension("exe.minisig"));
    let text = |e: io::Error| e.to_string();
    fs::create_dir_all(&dir).map_err(text)?;
    let brought = (|| {
        get("Steerbar.exe.minisig", &signature, 4096)?;
        let said = Signature::decode(&fs::read_to_string(&signature).map_err(text)?).map_err(|e| e.to_string())?;
        let version = version(&said)?;
        let here = waiting(&ready, key, current).ok().flatten();
        if numbers(version) <= numbers(here.as_ref().map_or(current, |(version, _)| version)) {
            return Ok(None);
        }
        get(PROGRAM, &program, LARGEST)?;
        let Some((version, _)) = waiting(&dir, key, current)? else { return Ok(None) };
        fs::create_dir_all(&ready).map_err(text)?;
        // La firma, al final: mientras no esté, no hay nada que instalar
        let _ = fs::remove_file(ready.join("Steerbar.exe.minisig"));
        for file in [&program, &signature] {
            fs::rename(file, ready.join(file.file_name().unwrap_or_default())).map_err(text)?;
        }
        Ok(Some(version))
    })();
    let _ = fs::remove_dir_all(&dir);
    brought
}

fn download(name: &str, to: &Path, largest: u64) -> Result<(), String> {
    let mut curl = curl();
    curl.args(["--fail", "--location", "--silent", "--proto", "=https", "--connect-timeout", "20", "--max-time", "1800", "--retry", "2"]);
    curl.args(["--max-filesize", &largest.to_string(), "--output"]).arg(to).arg(format!("{SOURCE}/{name}"));
    let ended = curl.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e| e.to_string())?;
    if ended.success() { Ok(()) } else { Err(format!("curl {}", ended.code().unwrap_or(-1))) }
}

/// De qué versión dice ser. Solo es verdad cuando se ha comprobado con el programa.
fn version(signature: &Signature) -> Result<&str, String> {
    Ok(signature.trusted_comment().strip_prefix("Steerbar ").ok_or("la firma no dice de qué versión es")?)
}

/// La versión que espera en la carpeta, si está bien firmada y es posterior a la actual
fn waiting(dir: &Path, key: &str, current: &str) -> Result<Option<(String, Vec<u8>)>, String> {
    let Ok(signature) = fs::read_to_string(dir.join(PROGRAM).with_extension("exe.minisig")) else { return Ok(None) };
    let program = fs::read(dir.join(PROGRAM)).map_err(|e| e.to_string())?;
    let signature = Signature::decode(&signature).map_err(|e| e.to_string())?;
    let key = PublicKey::from_base64(key.trim()).map_err(|e| e.to_string())?;
    key.verify(&program, &signature, false).map_err(|e| e.to_string())?;
    // El comentario va firmado junto con el programa
    let version = version(&signature)?;
    Ok((numbers(version) > numbers(current)).then(|| (version.to_owned(), program)))
}

fn numbers(version: &str) -> Vec<u32> {
    version.split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// Pone el programa nuevo en el sitio de este y lo abre; si algo falla, todo queda como estaba.
/// Windows no deja borrar ni cambiar un programa en marcha, pero sí ponerle otro nombre.
fn replace(here: &Path, program: &[u8], open: impl Fn(&Path) -> io::Result<()>) -> io::Result<()> {
    let folder = here.parent().ok_or(io::ErrorKind::NotFound)?;
    // Has vuelto a la anterior: la nueva va en el sitio de siempre
    let back = folder.ends_with(PREVIOUS);
    let place = if back { folder.with_file_name(PROGRAM) } else { here.to_owned() };
    let ready = place.with_file_name("Steerbar-nueva.exe");
    fs::write(&ready, program)?;
    fs::set_permissions(&ready, fs::metadata(here)?.permissions())?;
    if back {
        fs::rename(&ready, &place)?;
        return open(&place);
    }
    keep(here, folder)?;
    fs::rename(&ready, here).and_then(|()| open(here)).inspect_err(|_| _ = fs::rename(folder.join(PREVIOUS).join(PROGRAM), here))
}

/// Guarda un programa como la versión anterior
fn keep(program: &Path, folder: &Path) -> io::Result<()> {
    let old = folder.join(PREVIOUS).join(PROGRAM);
    fs::create_dir_all(folder.join(PREVIOUS))?;
    let _ = fs::remove_file(&old);
    fs::rename(program, old)
}

/// Hasta la 0.4, la versión anterior se quedaba al lado del programa y era fácil abrirla sin querer
pub fn tidy() {
    if let Ok(here) = env::current_exe()
        && let Some(folder) = here.parent()
    {
        let stray = folder.join("Steerbar-anterior.exe");
        if stray != here && stray.exists() {
            let _ = keep(&stray, folder);
        }
    }
}

/// Si se puso con el instalador, Windows enseña en sus ajustes la versión que se instaló entonces
#[cfg(windows)]
pub fn tell_windows() {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Steerbar"), wide("DisplayVersion"));
    let version = wide(env!("CARGO_PKG_VERSION"));
    unsafe {
        let known = RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        if known == 0 {
            RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, version.as_ptr().cast(), (version.len() * 2) as u32);
        }
    }
}

#[cfg(not(windows))]
pub fn tell_windows() {}

fn open(program: &Path) -> io::Result<()> {
    Command::new(program).args([AFTER, &process::id().to_string()]).spawn().map(drop)
}

/// Han abierto otro Steerbar estando este en marcha: dónde está, si es otro programa y no este mismo
pub fn another(args: &[String]) -> Option<PathBuf> {
    let (other, here) = (PathBuf::from(args.first()?), env::current_exe().ok()?);
    let same = |a: &Path, b: &Path| a.canonicalize().ok() == b.canonicalize().ok();
    (other.is_absolute() && other.is_file() && !same(&other, &here)).then_some(other)
}

/// Por ejemplo una versión recién descargada. Se abre esa y esta se cierra. El aviso lo puede mandar
/// cualquier programa, así que solo se le hace caso sin preguntar si trae la firma de una versión posterior.
pub fn give_way(other: &Path) -> bool {
    static ASKING: AtomicBool = AtomicBool::new(false);
    let Ok(_held) = hold(other) else { return false };
    let signed = other.file_name().is_some_and(|name| name == PROGRAM) && other.parent().is_some_and(|dir| matches!(waiting(dir, KEY, env!("CARGO_PKG_VERSION")), Ok(Some(_))));
    if !signed {
        if ASKING.swap(true, Ordering::SeqCst) {
            return false;
        }
        let yes = confirm(&crate::language::startup()["tray.another"].replace("{path}", &other.display().to_string()));
        ASKING.store(false, Ordering::SeqCst);
        if !yes {
            return false;
        }
    }
    open(other).is_ok()
}

/// Mientras se tenga, nadie puede cambiar el archivo por otro
fn hold(program: &Path) -> io::Result<fs::File> {
    let mut options = fs::File::options();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ);
    options.open(program)
}

/// Recién abierto en lugar de otro Steerbar, espera a que ese termine de cerrarse
pub fn wait_for_previous() {
    let mut args = env::args().skip_while(|a| a != AFTER).skip(1);
    if let Some(pid) = args.next().and_then(|pid| pid.parse().ok()) {
        wait(pid);
    }
}

#[cfg(windows)]
fn wait(pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !process.is_null() {
            WaitForSingleObject(process, 10_000);
            CloseHandle(process);
        }
    }
}

#[cfg(not(windows))]
fn wait(pid: u32) {
    for _ in 0..100 {
        if !Path::new(&format!("/proc/{pid}")).exists() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Una clave de usar y tirar, y el texto «programa nuevo» firmado con ella como Steerbar 0.3.0
    const TEST_KEY: &str = "RWTsVTcYrIX/Q5HK0GIRBc+RXlVGHrWVi0M1dqUbBF1xngqMkVmwymUW";
    const SIGNATURE: &str = "untrusted comment: Steerbar
RUTsVTcYrIX/Q+juxmfMlSYK4ZxIXeA3q1wkyyMEmsdQbv1M9qhuhX6xYsPsXV/BOfuP1tiES/xqJ+rPNO1zOFsJ8vdrSz69mQc=
trusted comment: Steerbar 0.3.0
qJ4m9VG0oQtbvBAo1o4zTNvTx2nq704qSBsDBHtXYErZtFBGhfZ35IRNdr0rnn4Ls2HZHYqcfICky/1koY+PDg==
";

    fn folder(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("steerbar-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn solo_vale_una_version_posterior_y_bien_firmada() {
        let dir = folder("version");
        let (program, signature) = (dir.join("Steerbar.exe"), dir.join("Steerbar.exe.minisig"));
        assert_eq!(waiting(&dir, TEST_KEY, "0.2.0"), Ok(None));

        fs::write(&signature, SIGNATURE).unwrap();
        assert!(waiting(&dir, TEST_KEY, "0.2.0").is_err(), "la firma sin el programa");
        fs::write(&program, "programa nuevo").unwrap();
        let good = Ok(Some(("0.3.0".to_owned(), b"programa nuevo".to_vec())));
        assert_eq!(waiting(&dir, TEST_KEY, "0.2.0"), good);
        assert_eq!(waiting(&dir, TEST_KEY, "0.3.0"), Ok(None), "la misma versión");
        assert_eq!(waiting(&dir, TEST_KEY, "0.10.0"), Ok(None), "una versión anterior");

        assert!(waiting(&dir, KEY, "0.2.0").is_err(), "la clave de otro");
        fs::write(&program, "programa malo").unwrap();
        assert!(waiting(&dir, TEST_KEY, "0.2.0").is_err(), "el programa cambiado");
        fs::write(&program, "programa nuevo").unwrap();
        fs::write(&signature, SIGNATURE.replace("0.3.0", "9.9.9")).unwrap();
        assert!(waiting(&dir, TEST_KEY, "0.2.0").is_err(), "la versión cambiada");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn otro_steerbar_es_un_archivo_que_no_sea_este() {
        let dir = folder("otro");
        let other = dir.join("Steerbar.exe");
        let ask = |path: &Path| another(&[path.display().to_string()]);
        assert_eq!(ask(&other), None, "no está");
        fs::write(&other, "programa").unwrap();
        assert_eq!(ask(&other), Some(other.clone()));
        assert_eq!(ask(&dir), None, "una carpeta");
        assert_eq!(ask(Path::new("Steerbar.exe")), None, "sin decir dónde");
        assert_eq!(ask(&env::current_exe().unwrap()), None, "este mismo");
        assert_eq!(another(&[]), None);
        if cfg!(windows) {
            let held = hold(&other).unwrap();
            assert!(fs::write(&other, "cambiado").is_err() && fs::remove_file(&other).is_err(), "no se cambia mientras se decide");
            drop(held);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn de_internet_solo_trae_lo_que_esta_bien_firmado_y_es_posterior() {
        let data = folder("internet");
        let ready = data.join(ARRIVED);
        let asked = std::cell::RefCell::new(Vec::new());
        let bring = |current: &str, program: &'static str, signature: String| {
            asked.borrow_mut().clear();
            bring(&data, TEST_KEY, current, |name, to, _| {
                asked.borrow_mut().push(name.to_owned());
                fs::write(to, if name == PROGRAM { program } else { &signature }).map_err(|e| e.to_string())
            })
        };
        assert_eq!(bring("0.3.0", "programa nuevo", SIGNATURE.into()), Ok(None), "la que ya tiene");
        assert_eq!(*asked.borrow(), ["Steerbar.exe.minisig"], "y no descarga el programa");
        assert!(bring("0.2.0", "programa malo", SIGNATURE.into()).is_err(), "el programa cambiado");
        assert!(bring("0.2.0", "programa nuevo", SIGNATURE.replace("0.3.0", "9.9.9")).is_err(), "la versión cambiada");
        assert!(bring("0.2.0", "programa nuevo", "<html>".into()).is_err(), "una página de error");
        assert!(!ready.exists(), "lo que no vale no llega a la carpeta que se instala");

        assert_eq!(bring("0.2.0", "programa nuevo", SIGNATURE.into()), Ok(Some("0.3.0".into())));
        assert_eq!(waiting(&ready, TEST_KEY, "0.2.0"), Ok(Some(("0.3.0".into(), b"programa nuevo".to_vec()))));
        assert_eq!(bring("0.2.0", "programa nuevo", SIGNATURE.into()), Ok(None), "ya está esperando");
        assert_eq!(asked.borrow().len(), 1);
        assert_eq!(fs::read_dir(&data).unwrap().count(), 1, "no deja nada por medio");
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn cambia_el_programa_y_guarda_el_anterior() {
        let dir = folder("cambio");
        let (here, old) = (dir.join(PROGRAM), dir.join(PREVIOUS).join(PROGRAM));
        let holds = |path: &Path| fs::read_to_string(path).unwrap_or_default();
        fs::write(&here, "uno").unwrap();
        for (before, new) in [("uno", "dos"), ("dos", "tres")] {
            replace(&here, new.as_bytes(), |program| Ok(assert_eq!(program, here))).unwrap();
            assert_eq!((holds(&here), holds(&old)), (new.into(), before.into()));
        }
        replace(&here, b"roto", |_| Err(io::ErrorKind::PermissionDenied.into())).unwrap_err();
        assert_eq!(holds(&here), "tres", "si el nuevo no abre, vuelve el de antes");

        fs::write(&old, "dos").unwrap();
        replace(&old, b"cuatro", |program| Ok(assert_eq!(program, here))).unwrap();
        assert_eq!((holds(&here), holds(&old)), ("cuatro".into(), "dos".into()), "desde la anterior, la nueva va a su sitio");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "no deja nada por medio");
        fs::remove_dir_all(dir).unwrap();
    }
}
