//! La lectura, en un proceso aparte: el modelo ocupa un par de cientos de megas y así, cuando deja de usarse,
//! Windows los recupera todos. Si falla, Steerbar sigue en marcha.
//!
//! Recibe órdenes y cuenta novedades, una línea JSON por cada una.

use std::collections::VecDeque;
use std::io::{self, BufRead};
use std::path::Path;
use std::process;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use pokka_core::{GenParams, PokkaFrontend, PokkaModel, SilenceStopMonitor, apply_edge_fade, default_chunk_max_steps, short_chunk_silence_samples, trim_chunk_silence};
use serde::Deserialize;
use serde_json::{Value, json};

use super::mouth::{FRAME, Mouth, mouths};
use super::voices::Voice;
use super::{RATE, script, speaker, tuner};

/// Si no se usa en este rato, se cierra y suelta la memoria. Volver a abrirlo cuesta menos de un segundo.
const IDLE: Duration = Duration::from_secs(60);
/// Lo que se adelanta a lo que está sonando: más sería trabajar para nada si se para
const AHEAD: usize = RATE * 15;
/// Las fichas que caben en una pieza. Con más, el modelo se cansa antes de llegar al final.
const PIECE: usize = 130;
/// Lo que calla entre dos piezas del mismo párrafo, y al cambiar de párrafo
const BREATH: usize = RATE * 22 / 100;
const PAUSE: usize = RATE * 45 / 100;
/// La nota en la que Núcleo suena a máquina, y cuántos semitonos puede subir una voz para acercarse a ella. Con más,
/// suena a pitufo.
const MACHINE: f64 = 55.0;
const LIFT: f64 = 5.0;

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
enum Order {
    Read(Job),
    Volume { volume: f32 },
    Stop,
}

#[derive(Deserialize)]
struct Job {
    /// Cómo llama la tarjeta a esta lectura
    id: String,
    text: String,
    voice: String,
    /// Con el efecto Núcleo
    #[serde(default)]
    tuned: bool,
    volume: f32,
}

/// Lo que comparten las órdenes, quien prepara la voz y el altavoz
#[derive(Default)]
struct Desk {
    inner: Mutex<Inner>,
    news: Condvar,
    /// Lo que se multiplica cada muestra, en bits
    gain: AtomicU32,
}

#[derive(Default)]
struct Inner {
    /// Cambia con cada orden, para que lo que quede de la lectura anterior no se cuele en esta
    turn: u64,
    job: Option<Job>,
    /// Lo que está listo y aún no se le ha dado al altavoz
    samples: VecDeque<f32>,
    /// Desde qué muestra va cada boca
    mouths: VecDeque<(u64, Mouth)>,
    made: u64,
    /// Ya no viene más
    over: bool,
}

impl Desk {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// El oído no va en línea recta: al cuadrado, la mitad de la barra suena más o menos a la mitad
    fn set_volume(&self, volume: f32) {
        self.gain.store(volume.clamp(0.0, 1.0).powi(2).to_bits(), Ordering::Relaxed);
    }

    /// Deja lo que hubiera y, si se pide, empieza con otra cosa
    fn turn_to(&self, job: Option<Job>) {
        let mut inner = self.lock();
        *inner = Inner { turn: inner.turn + 1, job, ..Inner::default() };
        self.news.notify_all();
    }

    /// Hace algo solo si se sigue con la misma lectura. Devuelve si es así.
    fn during(&self, turn: u64, change: impl FnOnce(&mut Inner)) -> bool {
        let mut inner = self.lock();
        let same = inner.turn == turn;
        if same {
            change(&mut inner);
            self.news.notify_all();
        }
        same
    }

    /// Espera a que haga falta más. Si el altavoz ha fallado, `over`, ya no va a hacer sitio.
    fn wait_for_room(&self, turn: u64) {
        drop(self.news.wait_while(self.lock(), |i| i.turn == turn && !i.over && i.samples.len() > AHEAD));
    }

    /// Hace sonar una lectura hasta el final
    fn play(&self, turn: u64) -> Result<(), String> {
        let mut shown = Mouth::Rest;
        let on = || self.lock().turn == turn;
        let fill = |room: &mut [f32]| {
            let mut inner = self.lock();
            if inner.turn != turn || inner.over && inner.samples.is_empty() {
                return None;
            }
            let ready = inner.samples.len().min(room.len());
            for (to, sample) in room.iter_mut().zip(inner.samples.drain(..ready)) {
                *to = sample;
            }
            self.news.notify_all();
            Some(ready)
        };
        let heard = |played: u64| {
            let mut inner = self.lock();
            let mut now = shown;
            while let Some((_, mouth)) = inner.mouths.pop_front_if(|(from, _)| *from <= played) {
                now = mouth;
            }
            drop(inner);
            if now != shown {
                shown = now;
                say(json!({ "type": "mouth", "shape": now.name() }));
            }
        };
        speaker::play(on, || f32::from_bits(self.gain.load(Ordering::Relaxed)), fill, heard)
    }
}

fn say(news: Value) {
    println!("{news}");
}

pub fn run(dir: &Path) {
    let desk = Arc::new(Desk::default());
    let orders = desk.clone();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            match serde_json::from_str(&line) {
                Ok(Order::Read(job)) => {
                    orders.set_volume(job.volume);
                    orders.turn_to(Some(job));
                }
                Ok(Order::Volume { volume }) => orders.set_volume(volume),
                Ok(Order::Stop) => orders.turn_to(None),
                Err(_) => {}
            }
        }
        // Steerbar se ha cerrado
        process::exit(0);
    });
    let loaded = PokkaFrontend::from_bundle_dir(dir).and_then(|text| Ok(Reader { text, model: PokkaModel::from_dir(dir, true)? }));
    let reader = match loaded {
        Ok(reader) => reader,
        Err(e) => return say(json!({ "type": "read", "error": format!("La lectura no ha podido arrancar: {e}") })),
    };
    loop {
        let (mut inner, idle) = desk.news.wait_timeout_while(desk.lock(), IDLE, |i| i.job.is_none()).unwrap_or_else(|e| e.into_inner());
        if idle.timed_out() {
            return;
        }
        let (job, turn) = (inner.job.take(), inner.turn);
        drop(inner);
        let Some(job) = job else { continue };
        let ended = reader.read(&desk, turn, &job);
        // Si la han parado o ya hay otra, de esta no hay nada que contar
        if desk.during(turn, |_| {}) {
            say(json!({ "type": "read", "id": job.id, "error": ended.err() }));
        }
    }
}

struct Reader {
    text: PokkaFrontend,
    model: PokkaModel,
}

impl Reader {
    fn read(&self, desk: &Arc<Desk>, turn: u64, job: &Job) -> Result<(), String> {
        let text = script::speakable(&job.text);
        if text.is_empty() {
            return Err("Aquí no hay nada que leer.".into());
        }
        let voice = Voice::find(&job.voice).ok_or("Esa voz no existe.")?.reading(&text)?;
        let pieces = self.text.split_text_for_tts(&text, voice.language, voice.variety, PIECE);
        thread::scope(|scope| {
            let sound = scope.spawn(|| {
                let played = desk.play(turn);
                if played.is_err() {
                    // Sin altavoz, quien prepara la voz no tiene que seguir
                    desk.during(turn, |i| i.over = true);
                }
                played
            });
            let last = pieces.len().saturating_sub(1);
            let mut problem = None;
            for (i, (piece, paragraph)) in pieces.iter().enumerate() {
                desk.wait_for_room(turn);
                let gap = if i == last { 0 } else if *paragraph { PAUSE } else { BREATH };
                let mut made = match self.piece(voice, piece, || desk.lock().turn == turn && !sound.is_finished()) {
                    Ok(made) => made,
                    // Sin salir de aquí: el altavoz sigue esperando a que se le diga que no viene más
                    Err(e) => {
                        problem = Some(e);
                        break;
                    }
                };
                let shapes = mouths(&made);
                if job.tuned {
                    made = tuner::tune(&made, RATE, voice.center, (MACHINE - voice.center).clamp(0.0, LIFT));
                }
                let going = desk.during(turn, |inner| {
                    let from = inner.made;
                    inner.mouths.extend(shapes.into_iter().chain([Mouth::Rest]).enumerate().map(|(n, mouth)| (from + (n * FRAME).min(made.len()) as u64, mouth)));
                    inner.samples.extend(&made);
                    inner.samples.extend(std::iter::repeat_n(0.0, gap));
                    inner.made += (made.len() + gap) as u64;
                });
                if !going || sound.is_finished() {
                    break;
                }
            }
            desk.during(turn, |inner| inner.over = true);
            let played = sound.join().unwrap_or_else(|_| Err("La lectura no contesta.".into()));
            problem.map_or(played, Err)
        })
    }

    /// Una pieza ya dicha, sin los silencios de los lados. Si deja de hacer falta, se queda a medias.
    fn piece(&self, voice: &Voice, text: &str, needed: impl Fn() -> bool) -> Result<Vec<f32>, String> {
        let tokens = self.text.encode(voice.language, text, voice.variety);
        let (frames, latent) = self.model.resolve_voice(voice.id, None).map_err(|e| format!("La lectura no ha podido arrancar: {e}"))?;
        let mut made = Vec::new();
        // De vez en cuando se le va la voz y sigue hasta el tope. Empezando de otra manera, no.
        for seed in 0..3 {
            let most = default_chunk_max_steps(tokens.len());
            let settings = GenParams { max_steps: most, seed: GenParams::default().seed + seed, ..GenParams::default() };
            // Tras una frase muy corta puede no saber que ha terminado: lo dice el silencio
            let mut quiet = short_chunk_silence_samples(text, tokens.len()).map(SilenceStopMonitor::new);
            made.clear();
            let stats = self.model.stream_until(&tokens, latent, frames, &settings, None, |pcm: &[f32]| {
                let end = quiet.as_mut().and_then(|quiet| quiet.check(pcm));
                made.extend_from_slice(&pcm[..end.unwrap_or(pcm.len())]);
                end.is_none() && needed()
            });
            if stats.steps < most || !needed() {
                break;
            }
        }
        let mut made = trim_chunk_silence(&made);
        apply_edge_fade(&mut made, RATE / 200);
        Ok(made)
    }
}
