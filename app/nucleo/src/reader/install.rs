//! La voz que lee: qué archivos son y cómo se descargan. No se usa nada que no sea, byte a byte, lo que se probó
//! al hacer esta versión de Steerbar.

use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use std::{fs, io, thread};

use super::voices::VOICES;
use crate::voice::{Part, Running, WRONG, curl, cut_short, erase, explain, fetch, gone, is_whole};

/// Siempre la misma versión, para que las huellas valgan
macro_rules! version {
    () => {
        "1d01f1defb43f71f35869675f0dd00be3a366ed1"
    };
}
macro_rules! published {
    ($file:expr) => {
        concat!("https://huggingface.co/bgub/pokka/resolve/", version!(), "/", $file)
    };
}

const MODEL: &str = "model.safetensors";
/// Casi todo lo que pesa. Va aparte para que, si se corta, siga por donde iba.
const WEIGHTS: Part = Part {
    url: published!("pokka-mini-q8/model.safetensors"),
    size: 151_480_484,
    disk: 151_480_484,
    sha256: "67bc4bab4f51d418e4252bb4cdacfe4f68e52df6de38977519cc12731d7d869c",
    files: &[],
};

/// Lo demás: el archivo, lo que pesa y su huella. Cada voz tiene además el suyo.
const SMALL: [(&str, u64, &str); 10] = [
    ("config.json", 1_687, "315296e750449ce832c087687698a7d61ffd7b29407d9e45d9b91c1812931cdf"),
    ("tokenizer-v5.json", 961_201, "631b948cc618319785a833f1d210b2d4c4278e7a2690cc0d559578e771036b46"),
    ("assets/en_us.json.gz", 1_347_651, "321b89f9cb51f374bee52c06d29a12af8bace6319266568d37c61185163f99b0"),
    ("assets/en_gb.json.gz", 1_425_942, "d428710d59953a0025471750112ba8c60f2e9c355d6127cc3341d49097242a55"),
    ("assets/en_pos.bin.gz", 1_217_674, "bc01b62dbef62ebc5620f0b43671598dd4b2543bba663fc7e4ff4c46a21f5327"),
    ("assets/fr_ipa.json.gz", 1_087_353, "48d90776a0cbcf27e947a4a48f24c73117ae3a2aba37d53ea1568740a9e3dae9"),
    ("assets/ru_stress.json.gz", 2_319_790, "c90d5eb5144d828b1ba92b423ead39d18c765eef3060e3345f5afb5688539901"),
    // De quién es cada cosa: van con ella
    ("LICENSE", 10_701, "b8d6188d3eb6135d92374df20b5e1821b768db79538ecc6b2a787ca582b925b4"),
    ("assets/LICENSES.md", 1_729, "d5898d84283c4c819a9fd378bc82f52bda6e7d1181421c2a082b26755b1969c5"),
    ("voices/ATTRIBUTION.md", 7_961, "17b1ce618419fe2aa438b66138e4d65997b3bfd3c0bc01f5ea571c72f81e836a"),
];

/// Se escribe al final: si está, está todo. Dice de qué versión es, por si otra trae archivos distintos.
const DONE: &str = "completo";

struct Small {
    name: String,
    size: u64,
    sha256: &'static str,
}

impl Small {
    fn url(&self) -> String {
        // La licencia es una para todo lo que publica, y está fuera de la carpeta del modelo
        let folder = if self.name == "LICENSE" { "" } else { "pokka-mini-q8/" };
        format!("{}{folder}{}", published!(""), self.name)
    }
}

fn small() -> Vec<Small> {
    let common = SMALL.iter().map(|(name, size, sha256)| Small { name: (*name).into(), size: *size, sha256 });
    let voices = VOICES.iter().map(|v| Small { name: format!("voices/presets/{}.safetensors", v.id), size: v.size, sha256: v.sha256 });
    common.chain(voices).collect()
}

/// Lo que se descarga, que es también lo que ocupa
pub fn size() -> u64 {
    WEIGHTS.size + small().iter().map(|f| f.size).sum::<u64>()
}

pub fn is_ready(dir: &Path) -> bool {
    fs::read_to_string(dir.join(DONE)).is_ok_and(|version| version == version!())
}

/// Cuenta la parte que lleva. Si se corta, la próxima vez sigue por donde iba.
pub fn install(dir: &Path, stop: &AtomicBool, tell: impl Fn(f64)) -> Result<(), String> {
    let (small, whole) = (small(), size() as f64);
    bring(dir, &small, stop, |got| tell(got as f64 / whole))?;
    let before = small.iter().map(|f| f.size).sum::<u64>();
    fetch(&WEIGHTS, &dir.join(MODEL), stop, |got| tell((before + got) as f64 / whole))?;
    fs::write(dir.join(DONE), version!()).map_err(explain)
}

/// Los pequeños, todos de una vez: de uno en uno se iría más tiempo en saludar que en traerlos
fn bring(dir: &Path, files: &[Small], stop: &AtomicBool, tell: impl Fn(u64)) -> Result<(), String> {
    let missing = || files.iter().filter(|f| !is_whole(&dir.join(&f.name), f.size, f.sha256).unwrap_or_default());
    let mut curl = curl();
    curl.args(["--fail", "--location", "--silent", "--proto", "=https", "--proto-redir", "=https", "--retry", "5", "--retry-all-errors", "--parallel"]);
    let mut any = false;
    for file in missing() {
        let to = dir.join(&file.name);
        fs::create_dir_all(to.parent().unwrap_or(dir)).map_err(explain)?;
        curl.arg("--output").arg(to).arg(file.url());
        any = true;
    }
    if !any {
        return Ok(());
    }
    let run = curl.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let mut run = Running(run.map_err(|e| format!("No se ha podido empezar a descargar: {e}"))?);
    let ended = loop {
        if stop.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        tell(files.iter().map(|f| fs::metadata(dir.join(&f.name)).map_or(0, |m| m.len().min(f.size))).sum());
        if let Some(status) = run.0.try_wait().map_err(explain)? {
            break status;
        }
        thread::sleep(Duration::from_millis(100));
    };
    match missing().next() {
        None => Ok(()),
        Some(_) if ended.success() => Err(WRONG.into()),
        Some(_) => Err(cut_short(ended)),
    }
}

pub fn remove(dir: &Path) -> io::Result<()> {
    // Primero la marca: lo que se quede a medio borrar no puede parecer entero
    gone(fs::remove_file(dir.join(DONE)))?;
    erase(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_archivos_cuadran() {
        assert!(WEIGHTS.url.ends_with(MODEL) && WEIGHTS.url.starts_with("https://"));
        let files = small();
        assert_eq!(files.len(), SMALL.len() + VOICES.len());
        for (i, file) in files.iter().enumerate() {
            assert!(files[..i].iter().all(|other| other.name != file.name), "{}: repetido", file.name);
            assert!(file.sha256.len() == 64 && file.size > 0 && !file.name.contains(".."), "{}", file.name);
        }
        assert_eq!(size() / 1_000_000, 160, "es lo que dice la guía");
    }

    #[test]
    fn solo_vale_si_esta_entera_y_es_de_esta_version() {
        let dir = std::env::temp_dir().join(format!("lectura-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert!(!is_ready(&dir));
        for (mark, ready) in [("", false), ("otra", false), (version!(), true)] {
            fs::write(dir.join(DONE), mark).unwrap();
            assert_eq!(is_ready(&dir), ready, "«{mark}»");
        }
        remove(&dir).unwrap();
        assert!(!dir.exists());
        remove(&dir).unwrap();
    }

    /// Sin bajar nada: pregunta por cada archivo en el sitio de verdad. `cargo test -- --ignored la_voz_sigue_en_su_sitio`
    #[test]
    #[ignore]
    fn la_voz_sigue_en_su_sitio() {
        let asked = small().into_iter().map(|f| f.url()).chain([WEIGHTS.url.to_owned()]).map(|url| {
            let run = curl().args(["--fail", "--silent", "--head", "--proto", "=https", "--max-time", "20"]).arg(&url).stdout(Stdio::null()).spawn();
            (url, run.unwrap())
        });
        let lost: Vec<_> = asked.collect::<Vec<_>>().into_iter().filter_map(|(url, mut run)| (!run.wait().unwrap().success()).then_some(url)).collect();
        assert!(lost.is_empty(), "no están: {lost:#?}");
    }

    /// La descarga entera, contra lo que haya en `huggingface.co`: `cargo test -- --ignored la_voz_se_descarga`
    #[test]
    #[ignore]
    fn la_voz_se_descarga() {
        let dir = std::env::temp_dir().join("steerbar-lectura");
        let last = std::cell::Cell::new(0.0);
        install(&dir, &AtomicBool::new(false), |done| {
            assert!((last.get()..=1.0).contains(&done), "el progreso no va hacia atrás: {done} después de {}", last.get());
            last.set(done);
        })
        .unwrap();
        assert!(is_ready(&dir) && last.get() == 1.0);
    }
}
