//! Dictation, in a separate process. The engine can take up a gigabyte of memory: this way Windows gets it all
//! back when it is no longer used and, if the engine fails, Steerbar keeps running.
//!
//! It reads commands and writes news, one JSON line for each.

use std::env;
use std::error::Error;
use std::io::{self, BufRead};
use std::path::Path;
use std::process;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};

use super::engine::Engine;
use super::install::{Motor, PAUSES, TINY};
use super::tiny::Tiny;
use super::{Hears, LIBRARY, RATE, install, mic};

/// Si no se usa en este rato, se cierra y suelta la memoria
const IDLE: Duration = Duration::from_secs(180);
/// Silencio que se pone delante. Sin él, el modelo se come la primera palabra.
const LEAD: usize = RATE * 3 / 10;
/// Con menos audio nuevo que este no merece la pena volver a escuchar
const STEP: usize = RATE / 2;
/// A partir de aquí se busca una pausa para dar por cerrado lo anterior
const LONG: usize = RATE * 14;
/// Y aquí se cierra aunque no la haya
const TOO_LONG: usize = RATE * 24;
/// Nadie dicta tanto de una vez: se habrá quedado encendido
const LIMIT: usize = RATE * 60 * 5;
/// Se suele soltar la tecla antes de acabar la última palabra
const TAIL: Duration = Duration::from_millis(250);

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
enum Order {
    Start {
        /// Palabras que puede que salgan, como el nombre del proyecto
        #[serde(default)]
        words: Vec<String>,
    },
    Stop,
    Cancel,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Step {
    #[default]
    Waiting,
    Listening,
    /// Ya no se escucha, pero falta pasar a texto lo último
    Ending,
}

/// Lo que comparten el micrófono, las órdenes y el motor
#[derive(Default)]
struct Ear {
    inner: Mutex<Inner>,
    news: Condvar,
}

#[derive(Default)]
struct Inner {
    step: Step,
    /// Cambia con cada dictado, para que el micrófono del anterior no se cuele en este
    turn: u64,
    words: Vec<String>,
    samples: Vec<f32>,
}

impl Ear {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set(&self, change: impl FnOnce(&mut Inner)) {
        change(&mut self.lock());
        self.news.notify_all();
    }

    /// Enciende el micrófono en cuanto llega la orden, aunque el motor aún se esté cargando
    fn start(self: &Arc<Self>, words: Vec<String>) {
        let mut inner = self.lock();
        inner.turn += 1;
        let turn = inner.turn;
        *inner = Inner { step: Step::Listening, turn, words, samples: vec![0.0; LEAD] };
        drop(inner);
        self.news.notify_all();
        let ear = self.clone();
        thread::spawn(move || {
            let mut meter = Meter::default();
            let on = || {
                let inner = ear.lock();
                inner.turn == turn && inner.step == Step::Listening
            };
            let ended = mic::listen(on, |samples| {
                ear.set(|i| if i.turn == turn { i.samples.extend(samples) });
                meter.add(samples);
            });
            if let Err(reason) = ended {
                ear.set(|i| if i.turn == turn { i.step = Step::Waiting });
                say(json!({ "type": "voice", "error": reason }));
            }
        });
    }
}

/// El volumen, diez veces por segundo, para que se vea que te está oyendo
#[derive(Default)]
struct Meter {
    sum: f32,
    count: usize,
}

impl Meter {
    fn add(&mut self, samples: &[f32]) {
        self.sum += samples.iter().map(|s| s * s).sum::<f32>();
        self.count += samples.len();
        if self.count >= RATE / 10 {
            let decibels = 10.0 * (self.sum / self.count as f32).max(1e-9).log10();
            say(json!({ "type": "level", "level": ((decibels + 60.0) / 50.0).clamp(0.0, 1.0) }));
            *self = Self::default();
        }
    }
}

fn say(news: Value) {
    println!("{news}");
}

pub fn run(dir: &Path) {
    if let Err(e) = work(dir) {
        say(json!({ "type": "voice", "error": format!("El dictado no ha podido arrancar: {e}") }));
    }
}

fn work(dir: &Path) -> Result<(), Box<dyn Error>> {
    let (model, language) = install::chosen(dir).ok_or("no hay ningún modelo")?;
    let (home, shared) = (install::home(dir, model), install::shared(dir, model));
    let ear = Arc::new(Ear::default());
    let orders = ear.clone();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            match serde_json::from_str(&line) {
                Ok(Order::Start { words }) => orders.start(words),
                Ok(Order::Stop) => {
                    thread::sleep(TAIL);
                    orders.set(|i| if i.step == Step::Listening { i.step = Step::Ending });
                }
                Ok(Order::Cancel) => orders.set(|i| i.step = Step::Waiting),
                Err(_) => {}
            }
        }
        // Steerbar se ha cerrado
        process::exit(0);
    });
    let engine: Box<dyn Hears> = match model.motor {
        Motor::Tiny => Box::new(Tiny::load(&home.join(TINY), &shared.join(PAUSES), language)?),
        Motor::Sherpa => {
            let library = shared.canonicalize()?.join(LIBRARY);
            env::set_current_dir(home)?;
            Box::new(Engine::load(&library)?)
        }
    };
    loop {
        let inner = ear.lock();
        let (inner, idle) = ear.news.wait_timeout_while(inner, IDLE, |i| i.step == Step::Waiting).unwrap_or_else(|e| e.into_inner());
        if idle.timed_out() {
            return Ok(());
        }
        let turn = inner.turn;
        drop(inner);
        dictate(&*engine, &ear, turn);
    }
}

/// Un dictado. El modelo necesita la frase entera, así que se vuelve a escuchar cada poco y el
/// texto se va corrigiendo; en las pausas largas se da por bueno lo que ya hay.
fn dictate(engine: &dyn Hears, ear: &Ear, turn: u64) {
    let mut before = String::new();
    let mut piece: Vec<f32> = Vec::new();
    let mut shown = String::new();
    // Hasta dónde se ha recibido y hasta dónde se ha pasado a texto
    let (mut total, mut seen, mut heard) = (0, 0, 0);
    let (mut last, mut cost) = (Instant::now(), Duration::ZERO);
    loop {
        let (step, words) = {
            let still = |i: &mut Inner| i.turn == turn && i.step == Step::Listening && piece.len() + i.samples.len() < seen + STEP;
            let mut inner = ear.news.wait_while(ear.lock(), still).unwrap_or_else(|e| e.into_inner());
            if inner.turn != turn || inner.step == Step::Waiting {
                return;
            }
            total += inner.samples.len();
            piece.append(&mut inner.samples);
            (inner.step, inner.words.clone())
        };
        seen = piece.len();
        let quiet = quiet_end(&piece);
        let ending = step == Step::Ending || total > LIMIT;
        let hear = |samples: &[f32]| if quiet == seen { String::new() } else { engine.hear(samples, &words) };
        if ending {
            // Un poco de silencio detrás, para que acabe de salir la última palabra
            piece.extend([0.0; LEAD]);
            let text = join(&before, &hear(&piece));
            ear.set(|i| if i.turn == turn { i.step = Step::Waiting });
            return say(json!({ "type": "heard", "text": text, "final": true }));
        }
        // Lo nuevo es silencio y lo de antes ya se oyó hasta el final, o el procesador va justo
        if heard > 0 && quiet >= seen - heard + LEAD || last.elapsed() < cost * 2 {
            continue;
        }
        let start = Instant::now();
        let text = join(&before, &hear(&piece));
        (last, cost, heard) = (Instant::now(), start.elapsed(), seen);
        if text != shown {
            say(json!({ "type": "heard", "text": text, "final": false }));
            shown = text;
        }
        if let Some(cut) = cut(&piece) {
            before = join(&before, &hear(&piece[..cut]));
            piece.drain(..cut);
            (seen, heard) = (piece.len(), 0);
        }
    }
}

fn join(before: &str, text: &str) -> String {
    // Chinese, Japanese, Thai and their neighbours don't put spaces between words
    let together = |c: char| matches!(c, '\u{e00}'..='\u{eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}' | '\u{3000}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}');
    match (before.chars().next_back(), text.chars().next()) {
        (Some(a), Some(b)) if !together(a) && !together(b) => format!("{before} {text}"),
        _ => format!("{before}{text}"),
    }
}

const FRAME: usize = RATE / 50;

/// El volumen de cada 20 ms y a partir de cuál es voz. Cada micrófono tiene su ruido de fondo: el
/// umbral sale de sus momentos más callados.
fn loudness(samples: &[f32]) -> (Vec<f32>, f32) {
    let frames: Vec<f32> = samples.chunks(FRAME).map(|f| (f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32).sqrt()).collect();
    let mut sorted: Vec<f32> = frames.iter().copied().filter(|v| *v > 0.0).collect();
    sorted.sort_by(f32::total_cmp);
    let floor = sorted.get(sorted.len() / 10).copied().unwrap_or_default();
    (frames, (floor * 3.0).clamp(0.003, 0.03))
}

/// Cuánto hace que no se oye nada
fn quiet_end(samples: &[f32]) -> usize {
    let (frames, voice) = loudness(samples);
    let quiet = frames.iter().rev().take_while(|v| **v < voice).count() * FRAME;
    quiet.min(samples.len())
}

/// Por dónde partir un dictado largo sin cortar una palabra: por la mitad de la pausa más larga
fn cut(samples: &[f32]) -> Option<usize> {
    if samples.len() < LONG {
        return None;
    }
    let (frames, voice) = loudness(samples);
    let (mut best, mut start) = ((0, 0), None);
    for (i, level) in frames.iter().chain([&f32::MAX]).enumerate().skip(frames.len() / 3) {
        match (start, *level < voice) {
            (None, true) => start = Some(i),
            (Some(from), false) => {
                best = best.max((i - from, from));
                start = None;
            }
            _ => {}
        }
    }
    let (long, from) = best;
    if long * FRAME >= RATE * 3 / 10 {
        return Some((from + long / 2) * FRAME);
    }
    // Sin pausas: por el momento más callado de los últimos segundos
    (samples.len() >= TOO_LONG).then(|| {
        let tail = frames.len() - 5 * RATE / FRAME;
        let quietest = (tail..frames.len()).min_by(|a, b| frames[*a].total_cmp(&frames[*b])).unwrap_or(tail);
        quietest * FRAME
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Voz fuerte y ruido de fondo flojo, en segundos: positivo es voz y negativo, silencio
    fn sound(parts: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        for part in parts {
            let loud = if *part > 0.0 { 0.2 } else { 0.0008 };
            let from = out.len();
            out.extend((0..(part.abs() * RATE as f32) as usize).map(|i| if (from + i) % 40 < 20 { loud } else { -loud }));
        }
        out
    }

    #[test]
    fn un_dictado_largo_se_parte_por_la_pausa_mas_larga() {
        let at = |samples: &[f32]| cut(samples).map(|c| c as f32 / RATE as f32);
        assert_eq!(at(&sound(&[6.0, -0.8, 3.0])), None, "aún es corto");
        let middle = at(&sound(&[3.0, -0.9, 3.0, -0.4, 4.0, -0.8, 3.0])).unwrap();
        assert!((11.3..12.1).contains(&middle), "{middle}: la del primer tercio no cuenta, que deja un trozo muy corto");
        assert_eq!(at(&sound(&[4.0, -0.1, 12.0])), None, "un hueco entre palabras no es una pausa");
        assert!(at(&sound(&[21.0, -0.1, 4.0])).is_some_and(|c| (21.0..21.1).contains(&c)), "sin pausas, por lo más callado");
    }

    #[test]
    fn pieces_are_joined_the_way_each_language_does() {
        assert_eq!((join("Hola.", "Haz esto"), join("", "Hola"), join("你好。", "再见")), ("Hola. Haz esto".into(), "Hola".into(), "你好。再见".into()));
    }

    #[test]
    fn sabe_cuanto_hace_que_no_hablas() {
        let quiet = |parts: &[f32]| quiet_end(&sound(parts)) as f32 / RATE as f32;
        assert_eq!(quiet(&[2.0, -1.0]), 1.0);
        assert_eq!(quiet(&[-1.0, 2.0]), 0.0);
        assert_eq!(quiet(&[-3.0]), 3.0);
    }
}
