//! Qué forma tiene la boca mientras habla. Sale de cómo suena, así que vale para cualquier idioma: el volumen
//! dice cuánto se abre y el timbre, si es de «a», de «e» o de «o».

use std::f64::consts::PI;

use super::RATE;

/// Una boca cada 50 ms: más deprisa no se distinguen
pub const FRAME: usize = RATE / 20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mouth {
    /// No está diciendo nada
    Rest,
    /// Se junta entre dos sonidos, como en una «p»
    Closed,
    Small,
    A,
    E,
    I,
    O,
}

impl Mouth {
    /// Como la llama la tarjeta (`cara.js`)
    pub fn name(self) -> &'static str {
        match self {
            Self::Rest => "rest",
            Self::Closed => "closed",
            Self::Small => "small",
            Self::A => "aa",
            Self::E => "ee",
            Self::I => "ii",
            Self::O => "oo",
        }
    }
}

/// Deja pasar lo que suena alrededor de una frecuencia
struct Band {
    gain: f64,
    a1: f64,
    a2: f64,
    x: [f64; 2],
    y: [f64; 2],
}

impl Band {
    fn new(hz: f64, width: f64) -> Self {
        let w = 2.0 * PI * hz / RATE as f64;
        let alpha = w.sin() * width / hz / 2.0;
        Self { gain: alpha / (1.0 + alpha), a1: -2.0 * w.cos() / (1.0 + alpha), a2: (1.0 - alpha) / (1.0 + alpha), x: [0.0; 2], y: [0.0; 2] }
    }

    fn pass(&mut self, x: f64) -> f64 {
        let y = self.gain * (x - self.x[1]) - self.a1 * self.y[0] - self.a2 * self.y[1];
        (self.x, self.y) = ([x, self.x[0]], [y, self.y[0]]);
        y
    }
}

/// Cuánto suena un trozo en total y en cada zona del timbre
#[derive(Default)]
struct Sound {
    loud: f64,
    zones: [f64; 4],
}

fn listen(samples: &[f32]) -> Vec<Sound> {
    let mut bands = [Band::new(330.0, 330.0), Band::new(850.0, 500.0), Band::new(2_200.0, 1_300.0), Band::new(6_500.0, 4_000.0)];
    samples
        .chunks(FRAME)
        .map(|frame| {
            let mut sound = Sound::default();
            for s in frame.iter().map(|s| f64::from(*s)) {
                sound.loud += s * s;
                for (zone, band) in sound.zones.iter_mut().zip(&mut bands) {
                    *zone += band.pass(s).powi(2);
                }
            }
            sound.loud = (sound.loud / frame.len() as f64).sqrt();
            sound
        })
        .collect()
}

/// Las bocas de una frase, una por cada [`FRAME`]
pub fn mouths(samples: &[f32]) -> Vec<Mouth> {
    let sounds = listen(samples);
    let mut sorted: Vec<f64> = sounds.iter().map(|s| s.loud).collect();
    sorted.sort_by(f64::total_cmp);
    // Lo fuerte que habla esta voz, sin contar los golpes sueltos
    let top = sorted.get(sorted.len() * 9 / 10).copied().unwrap_or_default().max(1e-4);
    let mut out: Vec<Mouth> = sounds.iter().map(|s| shape(s, top)).collect();
    // Un silencio largo es una pausa: descansa
    let mut start = 0;
    for run in out.clone().chunk_by(|a, b| a == b) {
        if run[0] == Mouth::Closed && run.len() >= 4 {
            out[start..start + run.len()].fill(Mouth::Rest);
        }
        start += run.len();
    }
    out
}

fn shape(sound: &Sound, top: f64) -> Mouth {
    let (open, [low, middle, high, hiss]) = (sound.loud / top, sound.zones);
    let voice = low + middle + high + 1e-12;
    // Los límites salen de medir las cinco vocales en cuatro voces, de hombre y de mujer
    match () {
        _ if open < 0.12 => Mouth::Closed,
        // Una «s» enseña los dientes
        _ if hiss > voice => Mouth::I,
        _ if open < 0.35 => Mouth::Small,
        _ if middle > 0.34 * voice => Mouth::A,
        _ if high < 0.24 * middle => Mouth::O,
        _ if low > 0.84 * voice => Mouth::I,
        _ => Mouth::E,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Una vocal: un zumbido grave con sus dos resonancias
    fn vowel(first: f64, second: (f64, f64), seconds: f64) -> Vec<f32> {
        let tone = |i: usize, hz: f64| (2.0 * PI * hz * i as f64 / RATE as f64).sin();
        (0..(seconds * RATE as f64) as usize).map(|i| (0.2 * tone(i, first) + 0.2 * second.1 * tone(i, second.0)) as f32).collect()
    }

    #[test]
    fn cada_vocal_tiene_su_boca() {
        for (name, sound, mouth) in [
            ("a", vowel(780.0, (1_350.0, 0.6), 0.5), Mouth::A),
            ("e", vowel(430.0, (2_100.0, 0.4), 0.5), Mouth::E),
            ("i", vowel(290.0, (2_300.0, 0.25), 0.5), Mouth::I),
            ("o", vowel(470.0, (850.0, 0.4), 0.5), Mouth::O),
            ("u", vowel(320.0, (700.0, 0.3), 0.5), Mouth::O),
        ] {
            let seen = mouths(&sound);
            assert_eq!(seen.len(), 10);
            // La primera pilla el arranque de los filtros
            assert!(seen[1..].iter().all(|m| *m == mouth), "{name}: {seen:?}");
        }
    }

    #[test]
    fn en_las_pausas_descansa_y_entre_silabas_solo_se_cierra() {
        let (ah, gap, pause) = (vowel(780.0, (1_350.0, 0.6), 0.3), vec![0.0; FRAME * 2], vec![0.0; FRAME * 6]);
        let seen = mouths(&[&ah[..], &gap, &ah, &pause, &ah].concat());
        assert!(seen[6..8].iter().all(|m| *m == Mouth::Closed), "{seen:?}");
        assert!(seen[14..20].iter().all(|m| *m == Mouth::Rest), "{seen:?}");
        assert!(mouths(&[]).is_empty() && mouths(&pause).iter().all(|m| *m == Mouth::Rest));
    }
}
