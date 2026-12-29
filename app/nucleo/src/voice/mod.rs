//! Speaking instead of typing. The model is downloaded separately, if wanted, because it is larger than
//! Steerbar. Everything happens on this computer: neither the voice nor the text leaves it.

mod engine;
mod install;
pub use install::{Part, Running, WRONG, curl, cut_short, erase, explain, fetch, gone, is_whole, system};
mod mic;
mod tiny;
mod worker;

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::{env, thread};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{data_dir, note};
use install::{Model, Progress};

const LIBRARY: &str = if cfg!(windows) { "sherpa-onnx-c-api.dll" } else { "libsherpa-onnx-c-api.so" };
/// Con esto, el programa sabe que le toca hacer de dictado y nada más
const ROLE: &str = "--dictado";

/// Samples per second, on a single channel
const RATE: usize = 16_000;

/// What turns speech into text. `words` are words that may come up.
trait Hears {
    fn hear(&self, samples: &[f32], words: &[String]) -> String;
}

const BUSY: &str = "El dictado está ocupado. Espera a que termine.";

#[cfg(windows)]
pub const NO_WINDOW: u32 = 0x0800_0000; // CREATE_NO_WINDOW
#[cfg(windows)]
pub const AFTER_THE_GAME: u32 = 0x0000_4000; // BELOW_NORMAL_PRIORITY_CLASS

fn dir() -> PathBuf {
    data_dir().join("voz")
}

/// Devuelve si lo han abierto para dictar, y entonces ya ha terminado
pub fn dictate() -> bool {
    let asked = env::args_os().nth(1).is_some_and(|a| a == ROLE);
    if asked {
        worker::run(&dir());
    }
    asked
}

/// Lo que pide la interfaz
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Wish {
    /// Downloads it and puts it to use
    Install {
        model: String,
        language: String,
    },
    /// Deja la descarga a medias
    Pause,
    /// Switches to another one already downloaded, or to another language of the same one
    Use {
        model: String,
        language: String,
    },
    Remove {
        model: String,
    },
    Start {
        #[serde(default)]
        words: Vec<String>,
    },
    /// Termina y espera el texto
    Stop,
    /// Termina y lo tira
    Cancel,
}

pub struct Voice {
    tell: Box<dyn Fn(Value) + Send + Sync>,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    /// Hacia el proceso que dicta, mientras esté abierto
    worker: Option<ChildStdin>,
    /// Cuál es, para que el final de uno no se confunda con el siguiente
    turn: u64,
    listening: bool,
    installing: Option<Download>,
}

struct Download {
    /// Everything there was to download at the start
    size: u64,
    stop: Arc<AtomicBool>,
}

impl Voice {
    pub fn new(tell: impl Fn(Value) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self { tell: Box::new(tell), inner: Mutex::default() })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn state(&self) -> Value {
        let (inner, using) = (self.lock(), install::chosen(&dir()));
        let state = match () {
            _ if inner.listening => "listening",
            _ if inner.installing.is_some() => "installing",
            _ if using.is_some() => "ready",
            _ => "missing",
        };
        let models: Vec<Value> = install::MODELS.iter().map(|m| m.card(&dir())).collect();
        let mut news = json!({ "type": "voice", "state": state, "model": using.map(|(m, _)| m.id), "language": using.map(|(_, language)| language), "models": models });
        if let Some(download) = &inner.installing {
            news["size"] = download.size.into();
        }
        news
    }

    /// Dice cómo está ahora y, si algo ha ido mal, qué
    fn announce(&self, error: Option<&str>) {
        let mut news = self.state();
        if let Some(error) = error.filter(|e| !e.is_empty()) {
            news["error"] = error.into();
        }
        (self.tell)(news);
    }

    pub fn is_idle(&self) -> bool {
        let inner = self.lock();
        !inner.listening && inner.installing.is_none()
    }

    pub fn wish(self: &Arc<Self>, wish: Wish) -> Result<(), String> {
        match wish {
            Wish::Install { model, language } => self.install(Model::find(&model)?, language)?,
            Wish::Pause => {
                if let Some(download) = &self.lock().installing {
                    download.stop.store(true, Ordering::Relaxed);
                }
            }
            Wish::Use { model, language } => {
                let model = Model::find(&model)?;
                if !install::is_ready(&dir(), model) {
                    return Err("El dictado no está descargado.".into());
                }
                self.rest()?;
                install::choose(&dir(), model, &language)?;
                note(&format!("Dictado: en uso «{}» ({language})", model.id));
                self.announce(None);
            }
            Wish::Remove { model } => {
                let model = Model::find(&model)?;
                self.rest()?;
                self.remove(model)?;
                self.announce(None);
            }
            Wish::Start { words } => {
                if self.lock().installing.is_some() {
                    return Err(BUSY.into());
                }
                if install::chosen(&dir()).is_none() {
                    return Err("El dictado no está descargado.".into());
                }
                // Antes de pedirlo: si no hay micrófono, contesta enseguida
                self.lock().listening = true;
                if let Err(e) = self.order(&json!({ "do": "start", "words": words })) {
                    self.lock().listening = false;
                    return Err(e);
                }
                self.announce(None);
            }
            Wish::Stop => self.order(&json!({ "do": "stop" }))?,
            Wish::Cancel => {
                self.order(&json!({ "do": "cancel" }))?;
                self.lock().listening = false;
                self.announce(None);
            }
        }
        Ok(())
    }

    /// Closes the dictation process: once it runs out of commands it lets go of the files, and the next one
    /// opens the right model
    fn rest(&self) -> Result<(), String> {
        let mut inner = self.lock();
        if inner.listening || inner.installing.is_some() {
            return Err(BUSY.into());
        }
        inner.worker = None;
        Ok(())
    }

    fn remove(&self, model: &Model) -> Result<(), String> {
        let attempt = install::remover(&dir(), model);
        for _ in 0..30 {
            match attempt() {
                Err(e) => {
                    note(&format!("Quitar el dictado: {e}"));
                    thread::sleep(std::time::Duration::from_millis(100));
                }
                Ok(()) => {
                    note(&format!("Dictado: quitado «{}»", model.id));
                    return Ok(());
                }
            }
        }
        Err("No se ha podido borrar. Prueba a cerrar Steerbar y abrirlo otra vez.".into())
    }

    fn install(self: &Arc<Self>, model: &'static Model, language: String) -> Result<(), String> {
        let (stop, size) = (Arc::new(AtomicBool::new(false)), install::size(&dir(), model));
        let mut inner = self.lock();
        if inner.listening || inner.installing.is_some() {
            return Err(BUSY.into());
        }
        inner.worker = None;
        inner.installing = Some(Download { size, stop: stop.clone() });
        drop(inner);
        note(&format!("Descargando el dictado «{}»", model.id));
        self.announce(None);
        let voice = self.clone();
        thread::spawn(move || {
            let told = Mutex::new((false, 0u64));
            let ended = install::install(&dir(), model, &language, &stop, |progress| {
                // Se cuenta de medio en medio por ciento: más no se vería
                let (unpacking, done) = match progress {
                    Progress::Fetched(part) => (false, part),
                    Progress::Unpacked(part) => (true, part),
                };
                let step = (unpacking, (done * 200.0) as u64);
                let mut told = told.lock().unwrap_or_else(|e| e.into_inner());
                if *told != step {
                    *told = step;
                    (voice.tell)(json!({ "type": "voice", "state": "installing", "size": size, "done": done, "unpacking": unpacking }));
                }
            });
            voice.lock().installing = None;
            let problem = ended.err();
            note(&match &problem {
                None => "Dictado listo".to_owned(),
                Some(e) if e.is_empty() => "Descarga del dictado en pausa".to_owned(),
                Some(e) => format!("Dictado sin instalar: {e}"),
            });
            voice.announce(problem.as_deref());
        });
        Ok(())
    }

    /// Le pasa una orden al proceso que dicta y, si hace falta, lo abre
    fn order(self: &Arc<Self>, order: &Value) -> Result<(), String> {
        let mut inner = self.lock();
        if inner.worker.is_none() {
            if order["do"] != "start" {
                return Ok(());
            }
            self.open(&mut inner).map_err(|e| format!("El dictado no se abre: {e}"))?;
        }
        let sent = inner.worker.as_mut().is_some_and(|w| writeln!(w, "{order}").is_ok());
        if sent { Ok(()) } else { Err("El dictado no contesta.".into()) }
    }

    fn open(self: &Arc<Self>, inner: &mut Inner) -> std::io::Result<()> {
        let mut command = Command::new(env::current_exe()?);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, NO_WINDOW | AFTER_THE_GAME);
        let mut child = command.arg(ROLE).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        inner.turn += 1;
        inner.worker = child.stdin.take();
        let (voice, turn, output) = (self.clone(), inner.turn, child.stdout.take());
        thread::spawn(move || {
            for line in output.into_iter().flat_map(|o| BufReader::new(o).lines()).map_while(Result::ok) {
                if let Ok(news) = serde_json::from_str(&line) {
                    voice.hear(turn, news);
                }
            }
            let ended = child.wait();
            let mut inner = voice.lock();
            if inner.turn == turn {
                inner.worker = None;
                if inner.listening {
                    inner.listening = false;
                    drop(inner);
                    note(&format!("El dictado se ha cerrado a medias: {}", ended.map_or_else(|e| e.to_string(), |s| s.to_string())));
                    voice.announce(Some("El dictado se ha cerrado sin avisar. Vuelve a intentarlo."));
                }
            }
        });
        Ok(())
    }

    /// Lo que cuenta el proceso que dicta
    fn hear(&self, turn: u64, news: Value) {
        let mut inner = self.lock();
        if inner.turn != turn || !inner.listening {
            return;
        }
        let error = news["error"].as_str().map(str::to_owned);
        let over = error.is_some() || news["final"] == true;
        inner.listening = !over;
        drop(inner);
        if let Some(error) = &error {
            note(&format!("Dictado: {error}"));
        } else {
            (self.tell)(news);
        }
        if over {
            self.announce(error.as_deref());
        }
    }
}
