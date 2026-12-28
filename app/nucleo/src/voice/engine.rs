//! El motor que pasa la voz a texto: sherpa-onnx, con un modelo de NVIDIA que entiende español.
//! No va dentro del programa. Se carga de la carpeta donde se haya descargado.

use std::error::Error;
use std::ffi::{CStr, CString, c_char, c_float, c_int, c_void};
use std::mem::offset_of;
use std::path::Path;
use std::ptr::null;

use libloading::Library;

/// Muestras por segundo, de un solo canal
pub const RATE: usize = 16_000;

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
    /// Las funciones de arriba valen mientras siga cargada
    _library: Library,
}

impl Engine {
    /// Tarda un par de segundos. Los archivos del modelo se buscan en la carpeta actual, porque el
    /// motor no entiende las rutas con acentos.
    pub fn load(library: &Path) -> Result<Self, Box<dyn Error>> {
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

    /// Lo que se dice en ese audio. `words` son palabras que puede que salgan, separadas por `/`.
    pub fn hear(&self, samples: &[f32], words: &CStr) -> String {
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

/// Las palabras, como las quiere el motor
pub fn hints(words: &[String]) -> CString {
    let clean = |w: &String| w.replace(['/', '\0'], " ").trim().to_owned();
    CString::new(words.iter().map(clean).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("/")).unwrap_or_default()
}
