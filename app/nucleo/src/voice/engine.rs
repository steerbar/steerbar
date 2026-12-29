//! The large engine: sherpa-onnx, with NVIDIA's Parakeet TDT 0.6B v3 model. It isn't part of the program: it is
//! loaded from the folder it was downloaded to.

use std::collections::HashSet;
use std::error::Error;
use std::ffi::{CStr, CString, c_char, c_float, c_int, c_void};
use std::fs;
use std::io;
use std::mem::offset_of;
use std::path::Path;
use std::ptr::null;

use libloading::Library;

use super::{Hears, RATE};

/// Cuánto se empuja hacia las palabras que se esperan. Con más, empieza a oírlas donde no están.
const PUSH: c_float = 3.0;

type Text = *const c_char;

/// `SherpaOnnxOfflineRecognizerConfig`, tal como es en la versión que se descarga. De los modelos
/// de otras clases solo importa el hueco que ocupan.
#[repr(C)]
struct Config {
    rate: c_int,
    features: c_int,
    encoder: Text,
    decoder: Text,
    joiner: Text,
    _other_models: [usize; 9],
    tokens: Text,
    threads: c_int,
    debug: c_int,
    provider: Text,
    model_type: Text,
    modeling_unit: Text,
    bpe_vocab: Text,
    _more_models: [usize; 49],
    decoding_method: Text,
    max_active_paths: c_int,
    hotwords_file: Text,
    hotwords_score: c_float,
    _rules: [usize; 8],
}

const _: () = assert!(size_of::<Config>() == 640 && offset_of!(Config, tokens) == 104 && offset_of!(Config, decoding_method) == 544);

pub struct Engine {
    recognizer: *const c_void,
    open: unsafe extern "C" fn(*const c_void, Text) -> *const c_void,
    accept: unsafe extern "C" fn(*const c_void, c_int, *const c_float, c_int),
    decode: unsafe extern "C" fn(*const c_void, *const c_void),
    result: unsafe extern "C" fn(*const c_void) -> *const Text,
    free_result: unsafe extern "C" fn(*const Text),
    close: unsafe extern "C" fn(*const c_void),
    /// The letters it can write
    known: HashSet<char>,
    /// Las funciones de arriba valen mientras siga cargada
    _library: Library,
}

impl Engine {
    /// Tarda un par de segundos. Los archivos del modelo se buscan en la carpeta actual, porque el
    /// motor no entiende las rutas con acentos.
    pub fn load(library: &Path) -> Result<Self, Box<dyn Error>> {
        let known = letters(Path::new("tokens.txt"))?;
        let config = Config {
            rate: RATE as c_int,
            features: 80,
            encoder: c"encoder.int8.onnx".as_ptr(),
            decoder: c"decoder.int8.onnx".as_ptr(),
            joiner: c"joiner.int8.onnx".as_ptr(),
            _other_models: [0; 9],
            tokens: c"tokens.txt".as_ptr(),
            // Con más hilos va poco más rápido y le quita procesador al juego
            threads: 2,
            debug: 0,
            provider: c"cpu".as_ptr(),
            model_type: c"nemo_transducer".as_ptr(),
            modeling_unit: c"bpe".as_ptr(),
            bpe_vocab: c"bpe.vocab".as_ptr(),
            _more_models: [0; 49],
            decoding_method: c"modified_beam_search".as_ptr(),
            max_active_paths: 4,
            hotwords_file: null(),
            hotwords_score: PUSH,
            _rules: [0; 8],
        };
        unsafe {
            let library = open(library)?;
            let create = library.get::<unsafe extern "C" fn(*const Config) -> *const c_void>(c"SherpaOnnxCreateOfflineRecognizer")?;
            let recognizer = create(&config);
            if recognizer.is_null() {
                return Err("el motor no ha podido abrir el modelo".into());
            }
            Ok(Self {
                recognizer,
                known,
                open: *library.get(c"SherpaOnnxCreateOfflineStreamWithHotwords")?,
                accept: *library.get(c"SherpaOnnxAcceptWaveformOffline")?,
                decode: *library.get(c"SherpaOnnxDecodeOfflineStream")?,
                result: *library.get(c"SherpaOnnxGetOfflineStreamResult")?,
                free_result: *library.get(c"SherpaOnnxDestroyOfflineRecognizerResult")?,
                close: *library.get(c"SherpaOnnxDestroyOfflineStream")?,
                _library: library,
            })
        }
    }

}

impl Hears for Engine {
    fn hear(&self, samples: &[f32], words: &[String]) -> String {
        let words = hints(words, &self.known);
        unsafe {
            let stream = (self.open)(self.recognizer, words.as_ptr());
            (self.accept)(stream, RATE as c_int, samples.as_ptr(), samples.len() as c_int);
            (self.decode)(self.recognizer, stream);
            // El texto es lo primero que lleva el resultado
            let result = (self.result)(stream);
            let text = if result.is_null() || (*result).is_null() { String::new() } else { CStr::from_ptr(*result).to_string_lossy().trim().to_owned() };
            (self.free_result)(result);
            (self.close)(stream);
            text
        }
    }
}

/// Windows trae un `onnxruntime.dll` suyo, más antiguo: hay que decirle que use el de al lado
#[cfg(windows)]
unsafe fn open(path: &Path) -> Result<Library, libloading::Error> {
    use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};
    unsafe { Library::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) }.map(Into::into)
}

#[cfg(not(windows))]
unsafe fn open(path: &Path) -> Result<Library, libloading::Error> {
    unsafe { Library::new(path) }
}

/// The letters and digits the model knows
fn letters(tokens: &Path) -> io::Result<HashSet<char>> {
    // Pieces starting with `<` are model markers, not text
    Ok(fs::read_to_string(tokens)?.lines().filter(|l| !l.starts_with('<')).filter_map(|l| l.rsplit_once(' ')).flat_map(|(piece, _)| piece.chars()).filter(|c| c.is_alphanumeric()).collect())
}

/// The words, the way the engine wants them. If one contains anything the model doesn't know, it drops them all
/// without a warning: signs and digits are removed, and a word with an unknown letter is left out.
fn hints(words: &[String], known: &HashSet<char>) -> CString {
    let clean = |w: &String| {
        let said = w.replace(|c: char| !c.is_alphabetic() && !known.contains(&c), " ");
        let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
        (!said.is_empty() && said.chars().all(|c| c == ' ' || known.contains(&c))).then_some(said)
    };
    CString::new(words.iter().filter_map(clean).collect::<Vec<_>>().join("/")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_in_one_word_does_not_drop_the_other_hints() {
        let file = std::env::temp_dir().join(format!("voz-{}-tokens.txt", std::process::id()));
        fs::write(&file, "<unk> 0\n<|es|> 1\n\u{2581}mi 2\nproyecto 3\nClaude 4\nhola 5\n_ 6\n2 7\n<blk> 8\n").unwrap();
        let mut known = letters(&file).unwrap();
        fs::remove_file(file).unwrap();
        assert!(known.contains(&'y') && !known.contains(&'_') && !known.contains(&'\u{2581}') && !known.contains(&'s'));
        let hints = |words: &[&str], known: &HashSet<char>| hints(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>(), known).into_string().unwrap();
        assert_eq!(hints(&["Claude", "mi_proyecto", "hola-2", "a/b", "", "#"], &known), "Claude/mi proyecto/hola 2", "it doesn't know the “b”");
        assert_eq!(hints(&["Claude", "año", "日本"], &known), "Claude", "an unknown letter only leaves that word out");
        known.remove(&'2');
        assert_eq!(hints(&["hola2", "2"], &known), "hola", "some models have no digits");
    }
}
