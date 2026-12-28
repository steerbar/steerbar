//! La descarga del dictado: el motor y el modelo, cada uno de donde lo publican. No se usa nada
//! que no sea, byte a byte, lo que se probó al hacer esta versión de Steerbar.

use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use bzip2::read::BzDecoder;
use sha2::{Digest, Sha256};
use tar::Archive;

struct Part {
    url: &'static str,
    size: u64,
    sha256: &'static str,
    files: &'static [&'static str],
}

const PARTS: [Part; 2] = [
    Part {
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-Release.tar.bz2",
        size: 33_731_595,
        sha256: "111d4a471e049b65137bef589837f4fdcab4d4732cc4e4a7f2412f16063d41bc",
        files: &["sherpa-onnx-c-api.dll", "onnxruntime.dll"],
    },
    Part {
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
        size: 488_140_948,
        sha256: "45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d",
        // El modelo de diciembre separa los pesos del encoder en otro archivo.
        files: &["encoder.int8.onnx", "encoder.int8.weights", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt", "bpe.vocab"],
    },
];

/// Lo que hay que descargar
pub const SIZE: u64 = PARTS[0].size + PARTS[1].size;

/// Se escribe al final: si está, está todo
const DONE: &str = "completo";

pub fn is_ready(dir: &Path) -> bool {
    dir.join(DONE).is_file()
}

/// Cuenta lo que lleva: bytes descargados y, después, parte ya descomprimida
pub enum Progress {
    Fetched(u64),
    Unpacked(f64),
}

/// Si se corta, la próxima vez sigue por donde iba
pub fn install(dir: &Path, stop: &AtomicBool, tell: impl Fn(Progress)) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(explain)?;
    let mut before = 0;
    let mut archives = Vec::new();
    for (i, part) in PARTS.iter().enumerate() {
        let archive = dir.join(format!("descarga-{i}.parte"));
        fetch(part, &archive, stop, |got| tell(Progress::Fetched(before + got)))?;
        before += part.size;
        archives.push(archive);
    }
    let mut before = 0;
    for (part, archive) in PARTS.iter().zip(&archives) {
        unpack(part, archive, dir, stop, |read| tell(Progress::Unpacked((before + read) as f64 / SIZE as f64)))?;
        before += part.size;
    }
    fs::write(dir.join(DONE), "").map_err(explain)?;
    for archive in archives {
        let _ = fs::remove_file(archive);
    }
    Ok(())
}

fn explain(e: io::Error) -> String {
    if e.kind() == io::ErrorKind::StorageFull { "No queda sitio en el disco.".into() } else { format!("No se ha podido guardar: {e}") }
}

/// Lo descarga el `curl` que trae Windows, que ya sabe de certificados y de proxys
pub fn curl() -> Command {
    let own = std::env::var_os("SystemRoot").map(|root| PathBuf::from(root).join("System32").join("curl.exe"));
    #[allow(unused_mut)]
    let mut command = Command::new(own.unwrap_or_else(|| "curl".into()));
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, super::NO_WINDOW);
    command
}

/// Si se deja de esperar, la descarga no se queda sola
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn fetch(part: &Part, to: &Path, stop: &AtomicBool, tell: impl Fn(u64)) -> Result<(), String> {
    // El editor puede sustituir el modelo bajo la misma URL. Mezclar una parte antigua
    // con el final nuevo da el tamaño esperado, pero nunca la huella correcta.
    let attempts = if fs::metadata(to).is_ok_and(|m| m.len() > 0) { 2 } else { 1 };
    for _ in 0..attempts {
        if verified(part, to, stop, &tell)? {
            tell(part.size);
            return Ok(());
        }
        fs::remove_file(to).map_err(explain)?;
    }
    Err("El archivo de voz no coincide con la versión verificada. Comprueba si hay una actualización de Steerbar.".into())
}

fn verified(part: &Part, to: &Path, stop: &AtomicBool, tell: impl Fn(u64)) -> Result<bool, String> {
    if stop.load(Ordering::Relaxed) {
        return Err(String::new());
    }
    let got = || fs::metadata(to).map_or(0, |m| m.len());
    if got() < part.size {
        let offset = got();
        let mut curl = curl();
        curl.args(["--fail", "--location", "--silent", "--proto", "=https", "--proto-redir", "=https", "--retry", "5", "--retry-all-errors", "--continue-at", "-", "--output"]).arg(to).arg(part.url);
        let run = curl.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        let mut run = Running(run.map_err(|e| format!("No se ha podido empezar a descargar: {e}"))?);
        let ended = loop {
            if stop.load(Ordering::Relaxed) {
                return Err(String::new());
            }
            // Lo que sobra no es lo que se ha pedido, y podría llenar el disco
            if got() > part.size {
                return Ok(false);
            }
            tell(got());
            if let Some(status) = run.0.try_wait().map_err(explain)? {
                break status;
            }
            thread::sleep(Duration::from_millis(250));
        };
        // 23: curl no ha podido escribir
        if ended.code() == Some(23) {
            return Err("No se ha podido guardar. ¿Queda sitio en el disco?".into());
        }
        if offset > 0 && matches!(ended.code(), Some(33 | 36)) {
            // El servidor no admite continuar desde esa posición.
            return Ok(false);
        }
        if got() < part.size {
            return if ended.success() {
                Ok(false)
            } else {
                Err(format!("La descarga de voz se ha cortado (curl {}). Vuelve a intentarlo para continuar.", ended.code().unwrap_or(-1)))
            };
        }
    }
    let mut hash = Sha256::new();
    let copied = File::open(to).and_then(|mut file| io::copy(&mut file, &mut hash));
    Ok(copied.map_err(explain)? == part.size && hex(&hash.finalize()) == part.sha256)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Cuenta lo que se va leyendo de un archivo
struct Counted<R, F> {
    inner: R,
    read: u64,
    tell: F,
}

impl<R: Read, F: Fn(u64)> Read for Counted<R, F> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buffer)?;
        self.read += n as u64;
        (self.tell)(self.read);
        Ok(n)
    }
}

/// Saca solo los archivos que hacen falta
fn unpack(part: &Part, archive: &Path, dir: &Path, stop: &AtomicBool, tell: impl Fn(u64)) -> Result<(), String> {
    let file = BufReader::with_capacity(1 << 20, Counted { inner: File::open(archive).map_err(explain)?, read: 0, tell });
    let mut archive = Archive::new(BzDecoder::new(file));
    let mut left: Vec<&str> = part.files.to_vec();
    for entry in archive.entries().map_err(explain)? {
        let mut entry = entry.map_err(explain)?;
        let name = entry.path().ok().and_then(|p| Some(p.file_name()?.to_str()?.to_owned())).unwrap_or_default();
        // En el del motor cada biblioteca sale dos veces, y son iguales
        let Some(at) = left.iter().position(|file| *file == name) else { continue };
        io::copy(&mut entry, &mut File::create(dir.join(left.swap_remove(at))).map_err(explain)?).map_err(explain)?;
        if stop.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        if left.is_empty() {
            return Ok(());
        }
    }
    Err("A lo descargado le faltan archivos.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rechaza_una_parte_antigua_aunque_mida_lo_mismo() {
        let file = std::env::temp_dir().join(format!("voz-{}-prueba.parte", std::process::id()));
        let part = Part { url: "", size: 3, sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", files: &[] };
        let stop = AtomicBool::new(false);
        fs::write(&file, b"xyz").unwrap();
        assert!(!verified(&part, &file, &stop, |_| {}).unwrap());
        fs::write(&file, b"abc").unwrap();
        fetch(&part, &file, &stop, |done| assert_eq!(done, 3)).unwrap();
        fs::remove_file(file).unwrap();
    }

    /// Descarga medio giga: `cargo test -- --ignored descarga`
    #[test]
    #[ignore]
    fn descarga_y_descomprime_lo_de_verdad() {
        let dir = std::env::temp_dir().join("steerbar-voz");
        let last = std::cell::Cell::new(0.0);
        install(&dir, &AtomicBool::new(false), |p| {
            let done = match p {
                Progress::Fetched(bytes) => bytes as f64 / SIZE as f64,
                Progress::Unpacked(part) => 1.0 + part,
            };
            assert!(done >= last.get(), "el progreso no va hacia atrás");
            last.set(done);
        })
        .unwrap();
        assert!(is_ready(&dir) && last.get() > 1.9);
        for file in PARTS.iter().flat_map(|p| p.files) {
            assert!(dir.join(file).is_file(), "{file}");
        }
    }
}
