//! Leer las respuestas en voz alta. La voz se descarga aparte, si se quiere, porque pesa más que Steerbar. Todo
//! pasa en este ordenador: ni el texto ni lo que suena salen de él.

mod install;
mod mouth;
mod script;
mod speaker;
mod tuner;
mod voices;
mod worker;

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use std::{env, thread};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{data_dir, note};

/// Con esto, el programa sabe que le toca leer y nada más
const ROLE: &str = "--lector";
/// Muestras por segundo, en un solo canal
const RATE: usize = 24_000;
/// Con más hilos no termina antes de lo que hace falta, y se los quitaría a un juego
const THREADS: &str = "2";

const BUSY: &str = "La voz se está descargando. Espera a que termine.";
const MISSING: &str = "La voz no está descargada.";

fn dir() -> PathBuf {
    data_dir().join("lectura")
}

/// Devuelve si lo han abierto para leer, y entonces ya ha terminado
pub fn read_aloud() -> bool {
    let asked = env::args_os().nth(1).is_some_and(|a| a == ROLE);
    if asked {
        worker::run(&dir());
    }
    asked
}

fn full() -> f32 {
    1.0
}

/// Lo que pide la interfaz
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Wish {
    Install,
    /// Deja la descarga a medias
    Pause,
    Remove,
    /// Lee esto y deja lo que estuviera leyendo
    Read {
        /// Se lo pone la tarjeta, para saber después qué está sonando
        id: String,
        text: String,
        voice: String,
        #[serde(default)]
        tuned: bool,
        #[serde(default = "full")]
        volume: f32,
    },
    /// A qué volumen, de 0 a 1. Se nota en el acto.
    Volume {
        volume: f32,
    },
    Stop,
}

pub struct Reader {
    tell: Box<dyn Fn(Value) + Send + Sync>,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    /// Hacia el proceso que lee, mientras esté abierto
    worker: Option<ChildStdin>,
    /// Cuál es, para que el final de uno no se confunda con el siguiente
    turn: u64,
    /// Qué está leyendo
    reading: Option<String>,
    /// Si se está descargando, cómo pararlo
    installing: Option<Arc<AtomicBool>>,
}

impl Reader {
    pub fn new(tell: impl Fn(Value) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self { tell: Box::new(tell), inner: Mutex::default() })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn state(&self) -> Value {
        let inner = self.lock();
        let state = match () {
            _ if inner.reading.is_some() => "reading",
            _ if inner.installing.is_some() => "installing",
            _ if install::is_ready(&dir()) => "ready",
            _ => "missing",
        };
        let voices: Vec<Value> = voices::VOICES.iter().map(|v| v.card()).collect();
        json!({ "type": "reader", "state": state, "reading": inner.reading, "size": install::size(), "voices": voices })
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
        inner.reading.is_none() && inner.installing.is_none()
    }

    pub fn wish(self: &Arc<Self>, wish: Wish) -> Result<(), String> {
        match wish {
            Wish::Install => self.install()?,
            Wish::Pause => {
                if let Some(stop) = &self.lock().installing {
                    stop.store(true, Ordering::Relaxed);
                }
            }
            Wish::Remove => {
                self.stop();
                self.remove()?;
                self.announce(None);
            }
            Wish::Read { id, text, voice, tuned, volume } => {
                if !install::is_ready(&dir()) {
                    return Err(MISSING.into());
                }
                self.lock().reading = Some(id.clone());
                if let Err(e) = self.order(&json!({ "do": "read", "id": id, "text": text, "voice": voice, "tuned": tuned, "volume": volume })) {
                    self.lock().reading = None;
                    return Err(e);
                }
                self.announce(None);
            }
            // Si no está abierto no hay nada que bajar: cada lectura trae ya el suyo
            Wish::Volume { volume } => {
                if let Some(worker) = &mut self.lock().worker {
                    let _ = writeln!(worker, "{}", json!({ "do": "volume", "volume": volume }));
                }
            }
            Wish::Stop => self.stop(),
        }
        Ok(())
    }

    /// Se calla en el acto
    pub fn stop(&self) {
        let mut inner = self.lock();
        if inner.reading.take().is_none() {
            return;
        }
        // Si ya no escucha es que se ha cerrado, y entonces también se ha callado
        if let Some(worker) = &mut inner.worker {
            let _ = writeln!(worker, "{}", json!({ "do": "stop" }));
        }
        drop(inner);
        self.announce(None);
    }

    fn install(self: &Arc<Self>) -> Result<(), String> {
        let stop = Arc::new(AtomicBool::new(false));
        let mut inner = self.lock();
        if inner.installing.is_some() {
            return Err(BUSY.into());
        }
        inner.installing = Some(stop.clone());
        drop(inner);
        note("Descargando la voz que lee");
        self.announce(None);
        let reader = self.clone();
        thread::spawn(move || {
            let told = Mutex::new(u64::MAX);
            let ended = install::install(&dir(), &stop, |done| {
                // Se cuenta de medio en medio por ciento: más no se vería
                let step = (done * 200.0) as u64;
                let mut told = told.lock().unwrap_or_else(|e| e.into_inner());
                if *told != step {
                    *told = step;
                    (reader.tell)(json!({ "type": "reader", "state": "installing", "done": done }));
                }
            });
            reader.lock().installing = None;
            let problem = ended.err();
            note(&match &problem {
                None => "La voz que lee está lista".to_owned(),
                Some(e) if e.is_empty() => "Descarga de la voz que lee, en pausa".to_owned(),
                Some(e) => format!("Voz que lee, sin instalar: {e}"),
            });
            reader.announce(problem.as_deref());
        });
        Ok(())
    }

    fn remove(&self) -> Result<(), String> {
        let mut inner = self.lock();
        if inner.installing.is_some() {
            return Err(BUSY.into());
        }
        // Al quedarse sin órdenes se cierra y suelta los archivos
        inner.worker = None;
        drop(inner);
        for _ in 0..30 {
            match install::remove(&dir()) {
                Err(e) => {
                    note(&format!("Quitar la voz que lee: {e}"));
                    thread::sleep(Duration::from_millis(100));
                }
                Ok(()) => {
                    note("Quitada la voz que lee");
                    return Ok(());
                }
            }
        }
        Err("No se ha podido borrar. Prueba a cerrar Steerbar y abrirlo otra vez.".into())
    }

    /// Le pasa una orden al proceso que lee y, si hace falta, lo abre
    fn order(self: &Arc<Self>, order: &Value) -> Result<(), String> {
        let mut inner = self.lock();
        // Puede haberse cerrado hace un momento, por no usarse, y que aún no se sepa: entonces se abre otro
        for _ in 0..2 {
            if inner.worker.is_none() {
                self.open(&mut inner).map_err(|e| format!("La lectura no se abre: {e}"))?;
            }
            if inner.worker.as_mut().is_some_and(|w| writeln!(w, "{order}").is_ok()) {
                return Ok(());
            }
            inner.worker = None;
        }
        Err("La lectura no contesta.".into())
    }

    fn open(self: &Arc<Self>, inner: &mut Inner) -> std::io::Result<()> {
        let mut command = Command::new(env::current_exe()?);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, crate::voice::NO_WINDOW | crate::voice::AFTER_THE_GAME);
        let mut child = command.arg(ROLE).env("RAYON_NUM_THREADS", THREADS).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        inner.turn += 1;
        inner.worker = child.stdin.take();
        let (reader, turn, output) = (self.clone(), inner.turn, child.stdout.take());
        thread::spawn(move || {
            for line in output.into_iter().flat_map(|o| BufReader::new(o).lines()).map_while(Result::ok) {
                if let Ok(news) = serde_json::from_str(&line) {
                    reader.hear(turn, news);
                }
            }
            let ended = child.wait();
            let mut inner = reader.lock();
            if inner.turn == turn {
                inner.worker = None;
                if inner.reading.take().is_some() {
                    drop(inner);
                    note(&format!("La lectura se ha cerrado a medias: {}", ended.map_or_else(|e| e.to_string(), |s| s.to_string())));
                    reader.announce(Some("La lectura se ha cerrado sin avisar. Vuelve a intentarlo."));
                }
            }
        });
        Ok(())
    }

    /// Lo que cuenta el proceso que lee
    fn hear(&self, turn: u64, news: Value) {
        let mut inner = self.lock();
        if inner.turn != turn || inner.reading.is_none() {
            return;
        }
        if news["type"] == "mouth" {
            drop(inner);
            return (self.tell)(news);
        }
        // El final de una que se ha dejado por otra no cuenta. Si no dice de cuál es, es que no ha arrancado.
        if news["id"].as_str().is_some_and(|id| inner.reading.as_deref() != Some(id)) {
            return;
        }
        inner.reading = None;
        drop(inner);
        let error = news["error"].as_str();
        if let Some(error) = error {
            note(&format!("Lectura: {error}"));
        }
        self.announce(error);
    }
}
