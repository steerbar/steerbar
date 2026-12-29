//! The dictation models: which there are, how they are downloaded and which one is in use. Each comes from
//! where it is published, and nothing is used unless it matches, byte for byte, what was tested when this
//! version of Steerbar was built.

use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use bzip2::read::BzDecoder;
use flate2::read::GzDecoder;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tar::Archive;

pub struct Part {
    pub url: &'static str,
    pub size: u64,
    /// Its size once unpacked
    pub disk: u64,
    pub sha256: &'static str,
    pub files: &'static [&'static str],
}

/// One of the models to choose from. Adding another only takes a row: the card gets the languages, the sizes
/// and the credit from here.
pub struct Model {
    /// It is also the name of its folder: it can't be changed or repeated
    pub id: &'static str,
    /// The ones it knows. Each person is offered the first model on the list that knows their language.
    pub languages: &'static [&'static str],
    pub motor: Motor,
    part: Part,
}

/// What a model runs on
#[derive(Clone, Copy, PartialEq)]
pub enum Motor {
    /// It is part of Steerbar (`app/tinyasr`). It has to be told which language is spoken.
    Tiny,
    /// It is downloaded. It detects the language by itself.
    Sherpa,
}

/// Always the same version, so that the hash stays valid
macro_rules! tinyasr {
    ($file:expr) => {
        concat!("https://raw.githubusercontent.com/dkaraush/tinyasr/39021c5372df3d311c9968583c60331e03ab097b/models/", $file, ".gz")
    };
}

macro_rules! tiny {
    ($file:literal, $languages:expr, $size:literal, $disk:literal, $sha256:literal) => {
        Model { id: $file, languages: $languages, motor: Motor::Tiny, part: Part { url: tinyasr!(concat!($file, ".tzf")), size: $size, disk: $disk, sha256: $sha256, files: &[TINY] } }
    };
}

/// Each language appears once among the TinyASR ones
pub const MODELS: [Model; 38] = [
    tiny!("en-es-it-pt", &["en", "es", "it", "pt"], 32_201_841, 36_923_569, "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20"),
    tiny!("fr-de", &["fr", "de"], 32_274_593, 37_013_290, "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226"),
    tiny!("en-ru-uk", &["ru", "uk"], 33_400_935, 38_257_705, "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53"),
    tiny!("pl-cs-sk", &["pl", "cs", "sk"], 31_813_790, 39_697_123, "571550b959e5214de3d8426db75cf108eda63bb532795200c32f0838fbb91849"),
    tiny!("nl-sv-no-da-is-af", &["nl", "sv", "no", "da", "is", "af"], 38_278_216, 42_774_575, "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234"),
    tiny!("ro-sq", &["ro", "sq"], 36_809_390, 41_175_750, "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91"),
    tiny!("el", &["el"], 35_845_004, 40_113_843, "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361"),
    tiny!("hu-fi-et", &["hu", "fi", "et"], 37_774_766, 42_240_304, "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353"),
    tiny!("lt-lv", &["lt", "lv"], 36_807_639, 41_175_992, "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991"),
    tiny!("bg-sr-hr-bs-sl-mk", &["bg", "sr", "sr-Latn", "hr", "bs", "sl", "mk"], 36_792_926, 41_178_617, "633afa5ce0d5f8395bf340c40d74135e8c688e9039d7a29b2f3793ceb1fe55a9"),
    tiny!("be", &["be"], 36_771_925, 41_182_431, "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744"),
    tiny!("tr-az", &["tr", "az"], 31_313_514, 37_020_527, "84120b4649fa4d0d44888ef149d03cac9e4cdfd895d3dd17739f07cc63c85f67"),
    tiny!("zh", &["zh-Hans", "zh-Hant"], 37_248_441, 49_852_403, "5c381dab6ed388ac485c957835e3fe0d67edaebf00c98163b0666dabab478eea"),
    tiny!("yue", &["yue"], 39_728_127, 44_359_429, "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e"),
    tiny!("ja", &["ja"], 38_764_152, 43_302_166, "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7"),
    tiny!("ko", &["ko"], 37_771_646, 42_241_406, "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0"),
    tiny!("vi", &["vi"], 36_794_081, 41_179_177, "3181dd5e2382c447fb09e204b90dd43f5cf93d44dab32ee20bb2b162cee139bb"),
    tiny!("th-lo", &["th", "lo"], 36_804_890, 41_183_271, "eb8454822468b5d6b84846cd51ad92b1714278d435cefb818f8b43de68916e5c"),
    tiny!("id-ms", &["id", "ms"], 31_307_751, 37_020_915, "6182c427226c7ac59e92690fb86cde8414eba8ecb41af1d048bfb19d0e552756"),
    tiny!("my", &["my"], 35_838_550, 40_117_529, "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce"),
    tiny!("en-km", &["km"], 30_127_841, 34_618_350, "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590"),
    tiny!("hi-mr-ur", &["hi", "mr", "ur"], 31_845_599, 42_916_681, "5f537351717b1770462a9d5b5c073e02a8f861b7610afcf517f7b7127cff3840"),
    tiny!("bn", &["bn"], 35_834_382, 40_115_488, "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791"),
    tiny!("gu-bn-pa-si-or-as", &["gu", "pa", "si", "or", "as"], 38_290_793, 42_788_832, "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d"),
    tiny!("ta-te-kn-ml", &["ta", "te", "kn", "ml"], 38_749_394, 43_324_246, "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853"),
    tiny!("ar", &["ar"], 31_288_207, 47_732_701, "5fe1ead077de58c3ad899b9ca8f25bf64797872ca8f8a380d41a8ed927e8cbb4"),
    tiny!("fa", &["fa"], 35_815_700, 40_114_515, "aaec798b1752cac92070a21f76ade1eb5773d118990345006f92891978a81514"),
    tiny!("he", &["he"], 37_799_563, 42_249_722, "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365"),
    tiny!("ku", &["ku", "ku-Sorani"], 36_787_172, 41_178_347, "9036cad19914bbdef6e57e75632c397bfea8a38fa2c247ac07098deb73e4b04a"),
    tiny!("am", &["am"], 36_730_123, 41_182_851, "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827"),
    tiny!("ka-hy", &["ka", "hy"], 36_813_389, 41_183_471, "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b"),
    tiny!("kk-ky", &["kk", "ky"], 37_766_871, 42_249_763, "8cebf29c2f128fbbeed46a93681f47303dc80d0418a723671ba56fe2c2da1f06"),
    tiny!("uz", &["uz-Latn", "uz-Cyrl"], 34_192_850, 39_151_265, "525696fb30a35ca5adb5615faec55553f451b9c2aa5401b33fa15bec2ae833b6"),
    tiny!("tg", &["tg"], 36_742_404, 41_182_427, "33eaf337b15c98673606e8865be06aa5847c329aed16fd623ac80cdf46592785"),
    tiny!("tk", &["tk"], 36_778_359, 41_178_490, "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967"),
    tiny!("tt-ba", &["tt", "ba"], 37_754_690, 42_248_672, "ef115fb5378a2dfed47504c39383fb64a57561fdc417044e1732a2959b7feb7c"),
    tiny!("mn", &["mn"], 36_715_471, 41_184_009, "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295"),
    Model {
        id: FIRST,
        languages: &["bg", "cs", "da", "de", "el", "en", "es", "et", "fi", "fr", "hr", "hu", "it", "lt", "lv", "mt", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sv", "uk"],
        motor: Motor::Sherpa,
        part: Part {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
            size: 488_140_948,
            disk: 671_765_509,
            sha256: "45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d",
            // The December model keeps the encoder weights in a separate file.
            files: &["encoder.int8.onnx", "encoder.int8.weights", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt", "bpe.vocab"],
        },
    },
];

/// The only one there was up to 1.0.2, which left it next to its engine, without a folder of its own
const FIRST: &str = "parakeet-v3";
pub const TINY: &str = "modelo.tzf";
pub const PAUSES: &str = "silero_vad.onnx";

impl Motor {
    /// What all of its models need, and which folder it goes in
    fn shared(self) -> (&'static Part, &'static str) {
        match self {
            // Tells speech from silence
            Self::Tiny => (&Part { url: tinyasr!("silero_vad.onnx"), size: 1_936_861, disk: 2_204_103, sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13", files: &[PAUSES] }, "pausas"),
            Self::Sherpa => (
                &Part {
                    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-Release.tar.bz2",
                    size: 33_731_595,
                    disk: 23_664_128,
                    sha256: "111d4a471e049b65137bef589837f4fdcab4d4732cc4e4a7f2412f16063d41bc",
                    files: &["sherpa-onnx-c-api.dll", "onnxruntime.dll"],
                },
                "motor",
            ),
        }
    }

    fn credit(self) -> [&'static str; 3] {
        match self {
            Self::Tiny => ["TinyASR", "Telegram", "GPL 3.0"],
            Self::Sherpa => ["Parakeet TDT 0.6B v3", "NVIDIA", "CC BY 4.0"],
        }
    }
}

/// Se escribe al final: si está, está todo
const DONE: &str = "completo";
/// Says which one is in use and in which language
const CHOSEN: &str = "elegido";

impl Model {
    pub fn find(id: &str) -> Result<&'static Self, String> {
        MODELS.iter().find(|m| m.id == id).ok_or_else(|| "Ese modelo de dictado no existe.".into())
    }

    /// What the card needs to know about it
    pub fn card(&'static self, dir: &Path) -> Value {
        let (common, _) = self.motor.shared();
        let disk = self.part.disk + if shared(dir, self).join(DONE).is_file() { 0 } else { common.disk };
        let [name, author, license] = self.motor.credit();
        json!({
            "id": self.id, "languages": self.languages, "any": self.motor == Motor::Sherpa, "size": size(dir, self), "disk": disk,
            "name": name, "author": author, "license": license, "ready": is_ready(dir, self),
        })
    }
}

fn old(dir: &Path) -> bool {
    dir.join(DONE).is_file()
}

/// Where the files it shares with the others on its engine are
pub fn shared(dir: &Path, model: &Model) -> PathBuf {
    if model.motor == Motor::Sherpa && old(dir) { dir.into() } else { dir.join(model.motor.shared().1) }
}

pub fn home(dir: &Path, model: &Model) -> PathBuf {
    if model.id == FIRST && old(dir) { dir.into() } else { dir.join(model.id) }
}

pub fn is_ready(dir: &Path, model: &Model) -> bool {
    [shared(dir, model), home(dir, model)].iter().all(|part| part.join(DONE).is_file())
}

/// The one in use and its language. If it's no longer there, any of the others will do.
pub fn chosen(dir: &Path) -> Option<(&'static Model, &'static str)> {
    let saved = fs::read_to_string(dir.join(CHOSEN)).unwrap_or_default();
    let (id, language) = saved.split_once(' ').unwrap_or_default();
    let model = MODELS.iter().filter(|m| is_ready(dir, m)).min_by_key(|m| m.id != id)?;
    Some((model, model.languages.iter().find(|l| **l == language).unwrap_or(&model.languages[0])))
}

pub fn choose(dir: &Path, model: &Model, language: &str) -> Result<(), String> {
    fs::write(dir.join(CHOSEN), format!("{} {language}", model.id)).map_err(explain)
}

/// What is left to download: the shared files are only needed the first time
fn missing(dir: &Path, model: &'static Model) -> Vec<(&'static Part, PathBuf, PathBuf)> {
    let (common, name) = model.motor.shared();
    [(common, shared(dir, model), name), (&model.part, home(dir, model), model.id)]
        .into_iter()
        .filter(|(_, to, _)| !to.join(DONE).is_file())
        .map(|(part, to, name)| (part, to, dir.join(format!("{name}.parte"))))
        .collect()
}

pub fn size(dir: &Path, model: &'static Model) -> u64 {
    missing(dir, model).iter().map(|(part, ..)| part.size).sum()
}

/// Whatever another model left half done is no longer needed. What 1.0.2 left half done is.
fn tidy(dir: &Path, needed: &[(&Part, PathBuf, PathBuf)]) {
    for (before, now) in [("descarga-0.parte", "motor"), ("descarga-1.parte", FIRST)] {
        let _ = fs::rename(dir.join(before), dir.join(format!("{now}.parte")));
    }
    for file in fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()) {
        if file.extension().is_some_and(|e| e == "parte") && !needed.iter().any(|(_, _, archive)| *archive == file) {
            let _ = fs::remove_file(file);
        }
    }
}

/// Reports its progress: first downloading, then unpacking
pub enum Progress {
    Fetched(f64),
    Unpacked(f64),
}

/// Si se corta, la próxima vez sigue por donde iba
pub fn install(dir: &Path, model: &'static Model, language: &str, stop: &AtomicBool, tell: impl Fn(Progress)) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(explain)?;
    let needed = missing(dir, model);
    tidy(dir, &needed);
    let total = needed.iter().map(|(part, ..)| part.size).sum::<u64>() as f64;
    let mut before = 0;
    for (part, _, archive) in &needed {
        fetch(part, archive, stop, |got| tell(Progress::Fetched((before + got) as f64 / total)))?;
        before += part.size;
    }
    let mut before = 0;
    for (part, to, archive) in &needed {
        fs::create_dir_all(to).map_err(explain)?;
        unpack(part, archive, to, stop, |read| tell(Progress::Unpacked((before + read) as f64 / total)))?;
        before += part.size;
        fs::write(to.join(DONE), "").map_err(explain)?;
        let _ = fs::remove_file(archive);
    }
    choose(dir, model, language)
}

/// Removes a model. When it's the last one on its engine, the files they shared go too.
#[cfg(test)]
pub fn remove(dir: &Path, model: &Model) -> io::Result<()> {
    remover(dir, model)()
}

/// The same, to be tried as many times as needed. Where everything is gets worked out only once: after an attempt
/// that fails halfway its mark is gone, and the one from 1.0.2 would no longer know it is loose.
pub fn remover(dir: &Path, model: &Model) -> impl Fn() -> io::Result<()> + use<> {
    let others = |same: bool| MODELS.iter().any(|m| m.id != model.id && (!same || m.motor == model.motor) && is_ready(dir, m));
    let (last, last_of_motor) = (!others(false), !others(true));
    let (home, common, dir) = (home(dir, model), shared(dir, model), dir.to_owned());
    move || {
        unmark(&home)?;
        if last_of_motor {
            unmark(&common)?;
        }
        if last {
            return erase(&dir);
        }
        if home == dir {
            // The one from 1.0.2 is loose, next to the folders of the others
            for file in fs::read_dir(&dir)?.flatten().map(|f| f.path()).filter(|f| f.is_file() && !f.ends_with(CHOSEN)) {
                fs::remove_file(file)?;
            }
            return Ok(());
        }
        erase(&home)?;
        if last_of_motor { erase(&common) } else { Ok(()) }
    }
}

/// Before deleting anything: what is left half deleted must not look complete
fn unmark(part: &Path) -> io::Result<()> {
    gone(fs::remove_file(part.join(DONE)))
}

pub fn erase(dir: &Path) -> io::Result<()> {
    gone(fs::remove_dir_all(dir))
}

pub fn gone(done: io::Result<()>) -> io::Result<()> {
    done.or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

pub fn explain(e: io::Error) -> String {
    if e.kind() == io::ErrorKind::StorageFull { "No queda sitio en el disco.".into() } else { format!("No se ha podido guardar: {e}") }
}

/// Lo descarga el `curl` que trae Windows, que ya sabe de certificados y de proxys
pub fn curl() -> Command {
    system("curl")
}

/// One of the programs that come with Windows, and not another with the same name. No console.
pub fn system(name: &str) -> Command {
    let own = std::env::var_os("SystemRoot").map(|root| PathBuf::from(root).join("System32").join(format!("{name}.exe")));
    #[allow(unused_mut)]
    let mut command = Command::new(own.unwrap_or_else(|| name.into()));
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, super::NO_WINDOW);
    command
}

/// Si se deja de esperar, la descarga no se queda sola
pub struct Running(pub Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn fetch(part: &Part, to: &Path, stop: &AtomicBool, tell: impl Fn(u64)) -> Result<(), String> {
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
    Err(WRONG.into())
}

pub const WRONG: &str = "El archivo de voz no coincide con la versión verificada. Comprueba si hay una actualización de Steerbar.";

pub fn cut_short(status: ExitStatus) -> String {
    format!("La descarga de voz se ha cortado (curl {}). Vuelve a intentarlo para continuar.", status.code().unwrap_or(-1))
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
            return if ended.success() { Ok(false) } else { Err(cut_short(ended)) };
        }
    }
    is_whole(to, part.size, part.sha256).map_err(explain)
}

/// Si un archivo es, byte a byte, el que se probó
pub fn is_whole(file: &Path, size: u64, sha256: &str) -> io::Result<bool> {
    let mut hash = Sha256::new();
    let read = io::copy(&mut File::open(file)?, &mut hash)?;
    Ok(read == size && hex(&hash.finalize()) == sha256)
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
    if !part.url.ends_with(".tar.bz2") {
        // A single compressed file
        let to = File::create(dir.join(part.files[0])).map_err(explain)?;
        return io::copy(&mut GzDecoder::new(file), &mut &to).map(|_| ()).map_err(explain);
    }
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
        let part = Part { url: "", size: 3, disk: 3, sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", files: &[] };
        let stop = AtomicBool::new(false);
        fs::write(&file, b"xyz").unwrap();
        assert!(!verified(&part, &file, &stop, |_| {}).unwrap());
        fs::write(&file, b"abc").unwrap();
        fetch(&part, &file, &stop, |done| assert_eq!(done, 3)).unwrap();
        fs::remove_file(file).unwrap();
    }

    /// A fake dictation folder, with whatever it's told to put inside
    fn place(name: &str, files: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("voz-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for file in files {
            let file = dir.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, file.file_name().unwrap().to_str().unwrap()).unwrap();
        }
        dir
    }

    fn ready(dir: &Path) -> Vec<&'static str> {
        MODELS.iter().filter(|m| is_ready(dir, m)).map(|m| m.id).collect()
    }

    #[test]
    fn the_model_rows_are_consistent() {
        let mut spoken = Vec::new();
        for (i, m) in MODELS.iter().enumerate() {
            assert!(MODELS[..i].iter().all(|other| other.id != m.id) && !["motor", "pausas", CHOSEN, DONE].contains(&m.id), "{}: repeated name", m.id);
            assert!(m.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !m.languages.is_empty(), "{}", m.id);
            assert!(m.part.url.starts_with("https://") && m.part.sha256.len() == 64 && m.part.disk > m.part.size, "{}", m.id);
            if m.motor == Motor::Tiny {
                assert!(m.part.url.ends_with(&format!("/models/{}.tzf.gz", m.id)), "{}", m.part.url);
                assert!(m.languages.iter().all(|l| !spoken.contains(l)), "{}: another one already knows that language", m.id);
                spoken.extend(m.languages);
            }
        }
        assert!(MODELS[0].languages.contains(&"es") && MODELS[0].languages.contains(&"en"), "switching between them downloads nothing");
    }

    #[test]
    fn existing_dictation_is_kept_and_more_can_be_added() {
        let dir = place("antes", &["completo", "sherpa-onnx-c-api.dll", "onnxruntime.dll", "encoder.int8.onnx", "tokens.txt"]);
        let (first, light) = (Model::find(FIRST).unwrap(), &MODELS[0]);
        assert_eq!((ready(&dir), chosen(&dir).unwrap().0.id, home(&dir, first), size(&dir, first)), (vec![FIRST], FIRST, dir.clone(), 0));
        for part in ["pausas", light.id] {
            fs::create_dir_all(dir.join(part)).unwrap();
            assert_eq!(ready(&dir), [FIRST], "a folder without the mark is half done");
            fs::write(dir.join(part).join(DONE), "").unwrap();
        }
        choose(&dir, light, "es").unwrap();
        assert_eq!(ready(&dir), [light.id, FIRST]);
        assert!(chosen(&dir).is_some_and(|(m, language)| (m.id, language) == (light.id, "es")));
        // Removing the old one takes its own files and nothing else
        remove(&dir, first).unwrap();
        assert_eq!(ready(&dir), [light.id]);
        assert!(!dir.join("onnxruntime.dll").exists() && !dir.join("encoder.int8.onnx").exists() && chosen(&dir).unwrap().1 == "es");
        remove(&dir, light).unwrap();
        assert!(!dir.exists(), "removing the last one removes everything");
    }

    /// The one from 1.0.2, when the process that was dictating takes a moment to let go of its engine
    #[cfg(windows)]
    #[test]
    fn a_removal_that_fails_halfway_is_finished_on_the_next_attempt() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = place("ocupado", &["completo", "decoder.int8.onnx", "encoder.int8.onnx", "joiner.int8.onnx", "onnxruntime.dll", "sherpa-onnx-c-api.dll", "tokens.txt", "pausas/completo", "en-es-it-pt/completo"]);
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(dir.join("onnxruntime.dll")).unwrap();
        let attempt = remover(&dir, Model::find(FIRST).unwrap());
        assert!(attempt().is_err(), "its engine is still open");
        drop(held);
        attempt().unwrap();
        assert_eq!(ready(&dir), ["en-es-it-pt"], "the other one stays");
        let loose: Vec<_> = fs::read_dir(&dir).unwrap().flatten().filter(|f| f.path().is_file()).map(|f| f.file_name()).collect();
        assert!(loose.is_empty(), "left behind: {loose:?}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn removing_the_one_in_use_switches_to_another() {
        let dir = place("varios", &["pausas/completo", "en-es-it-pt/completo", "fr-de/completo"]);
        let german = Model::find("fr-de").unwrap();
        choose(&dir, german, "de").unwrap();
        assert!(chosen(&dir).is_some_and(|(m, language)| (m.id, language) == ("fr-de", "de")));
        remove(&dir, german).unwrap();
        assert!(chosen(&dir).is_some_and(|(m, language)| (m.id, language) == ("en-es-it-pt", "en")) && !dir.join("fr-de").exists());
        assert!(dir.join("pausas/completo").is_file(), "the other one still needs it");
        choose(&dir, &MODELS[0], "de").unwrap();
        assert_eq!(chosen(&dir).unwrap().1, "en", "a language it doesn't know isn't valid");
        fs::remove_dir_all(&dir).unwrap();
        assert!(chosen(&dir).is_none() && size(&dir, &MODELS[0]) == MODELS[0].part.size + Motor::Tiny.shared().0.size);
    }

    #[test]
    fn only_downloads_that_will_resume_are_kept_half_done() {
        let dir = place("partes", &["descarga-0.parte", "descarga-1.parte", "fr-de.parte", "elegido"]);
        tidy(&dir, &missing(&dir, Model::find(FIRST).unwrap()));
        assert_eq!(["motor.parte", "parakeet-v3.parte", "fr-de.parte", "elegido"].map(|f| dir.join(f).exists()), [true, true, false, true]);
        tidy(&dir, &missing(&dir, &MODELS[0]));
        assert_eq!(["motor.parte", "parakeet-v3.parte"].map(|f| dir.join(f).exists()), [false, false]);
        fs::remove_dir_all(dir).unwrap();
    }

    /// Downloads each model for real: `cargo test -- --ignored descarga`
    #[test]
    #[ignore]
    fn descarga_y_descomprime_lo_de_verdad() {
        let dir = std::env::temp_dir().join("steerbar-voz");
        for model in &MODELS {
            let last = std::cell::Cell::new(0.0);
            install(&dir, model, model.languages[0], &AtomicBool::new(false), |p| {
                let done = match p {
                    Progress::Fetched(part) => part,
                    Progress::Unpacked(part) => 1.0 + part,
                };
                assert!(done >= last.get(), "progress never goes backwards");
                last.set(done);
            })
            .unwrap();
            assert!(is_ready(&dir, model) && last.get() > 1.9 && chosen(&dir).unwrap().0.id == model.id);
            for file in model.part.files {
                assert!(home(&dir, model).join(file).is_file(), "{}: {file}", model.id);
            }
            if model.motor == Motor::Tiny {
                let engine = |language| super::super::tiny::Tiny::load(&home(&dir, model).join(TINY), &shared(&dir, model).join(PAUSES), language);
                assert!(model.languages.iter().all(|l| engine(l).is_ok()) && engine("xx").is_err(), "{}: it doesn't know one of the languages in its row", model.id);
            }
        }
    }
}
