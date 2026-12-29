//! El efecto Núcleo: una voz de máquina que habla casi cantando. Va encima de la lectura, como un inserto en
//! una mesa de mezclas, así que vale para cualquier voz y el modelo ni se entera.
//!
//! Mide el tono de la frase cada 5 ms, lo lleva a unas pocas notas y vuelve a montar la voz con sus mismos
//! pulsos, más juntos o más separados. Lo que no tiene tono, como una «s», se queda como estaba. Es el mismo
//! filtro que se afinó de oído en el laboratorio, y una prueba comprueba que sale lo mismo que allí.

use std::f64::consts::PI;

/// Semitonos entre una nota y la siguiente
const STEP: f64 = 4.0;
/// Cuánto queda de las subidas y bajadas de la voz
const RANGE: f64 = 0.64;
/// Lo que tarda en llegar a la nota, en segundos: tan poco que se nota el salto
const GLIDE: f64 = 0.002;
/// Semitonos que se aclara el timbre, sin tocar el tono
const FORMANT: f64 = 2.4;

/// La frase, con su tono medido
struct Take<'a> {
    input: &'a [f32],
    rate: f64,
    /// Muestras entre una medida y la siguiente
    hop: usize,
    /// El tono de cada medida, en notas MIDI
    notes: Vec<f32>,
    /// Cuánto tiene de voz con tono, de 0 a 1
    weight: Vec<f32>,
    regions: Vec<Region>,
}

/// Un tramo seguido de voz con tono
struct Region {
    start: usize,
    last: usize,
    lo: usize,
    hi: usize,
    /// Dónde está cada pulso
    marks: Vec<f64>,
}

fn hz(note: f64) -> f64 {
    440.0 * 2f64.powf((note - 69.0) / 12.0)
}

fn note(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

fn smooth(x: f64) -> f64 {
    x * x * (3.0 - 2.0 * x)
}

fn unit(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

/// El valor entre dos medidas
fn between(list: &[f32], at: f64) -> f64 {
    let last = list.len() - 1;
    if at <= 0.0 {
        return list[0].into();
    }
    if at >= last as f64 {
        return list[last].into();
    }
    let k = at as usize;
    let (a, b) = (f64::from(list[k]), f64::from(list[k + 1]));
    a + (b - a) * (at - k as f64)
}

fn median(mut list: Vec<f32>) -> Option<f64> {
    list.sort_by(f32::total_cmp);
    list.get(list.len() / 2).copied().map(f64::from)
}

/// Lleva la frase a las notas de `center`, la nota en la que suele hablar esa voz, y la sube `shift` semitonos
pub fn tune(input: &[f32], rate: usize, center: f64, shift: f64) -> Vec<f32> {
    if input.is_empty() { Vec::new() } else { listen(input, rate as f64).sing(center, shift) }
}

/// La nota en la que habla una voz: la de en medio de todo lo que dice
#[cfg(test)]
pub fn center(input: &[f32], rate: usize) -> Option<f64> {
    let take = listen(input, rate as f64);
    median(take.notes.iter().zip(&take.weight).filter(|(_, w)| **w > 0.64).map(|(n, _)| *n).collect()).map(f64::round)
}

fn listen(input: &[f32], rate: f64) -> Take<'_> {
    let n = input.len();
    // El tono se busca en los graves y con menos muestras: más no lo afina y cuesta mucho más
    let stride = ((rate / 8000.0) as usize).max(1);
    let slow = rate / stride as f64;
    let step = (slow * 0.005).round() as usize;
    let hop = step * stride;
    let (shortest, longest) = ((slow / 395.0) as usize, (slow / 66.0).ceil() as usize);
    let w = (slow * 0.021).ceil() as usize;
    let mut x = vec![0f64; n.div_ceil(stride) + 2 * w + 2];
    let (mut dc, mut y1, mut y2, mut y3) = (0f64, 0f64, 0f64, 0f64);
    let (high, low) = (1.0 - (-2.0 * PI * 62.0 / rate).exp(), 1.0 - (-2.0 * PI * 900.0 / rate).exp());
    for (k, s) in input.iter().map(|s| f64::from(*s)).enumerate() {
        dc += high * (s - dc);
        y1 += low * (s - dc - y1);
        y2 += low * (y1 - y2);
        y3 += low * (y2 - y3);
        if k % stride == 0 {
            x[w + k / stride] = y3;
        }
    }
    let count = n.div_ceil(hop);
    let (mut raw, mut sure) = (vec![0f32; count], vec![0f32; count]);
    let mut power = vec![0f64; x.len() + 1];
    for (i, v) in x.iter().enumerate() {
        power[i + 1] = power[i] + v * v;
    }
    let mut alike = vec![0f64; longest + 2];
    let mut before = 0usize;
    for j in 0..count {
        let (from, to) = (j * step, j * step + 2 * w);
        let energy = (power[to] - power[from]) / (2 * w) as f64;
        if energy < 1.6e-7 {
            before = 0;
            continue;
        }
        let mut most = -1f64;
        for lag in shortest - 1..=longest + 1 {
            let sum: f64 = x[from..to - lag].iter().zip(&x[from + lag..to]).map(|(a, b)| a * b).sum();
            let whole = power[to - lag] - power[from] + power[to] - power[from + lag];
            alike[lag] = 2.0 * sum / (whole + 1e-12);
            most = most.max(alike[lag]);
        }
        let (mut best, mut score) = (0, -1f64);
        for k in shortest..=longest {
            let v = alike[k];
            if v < alike[k - 1] || v < alike[k + 1] || v < most * 0.79 || v < 0.37 {
                continue;
            }
            // Entre dos que se parecen gana la más aguda y la más cercana a la de antes: si no, salta de octava
            let far = if before > 0 { 0.095 * (k as f64 / before as f64).log2().abs().min(1.0) } else { 0.0 };
            let s = v - 0.115 * (k as f64 / shortest as f64).log2() - far;
            if s > score {
                (best, score) = (k, s);
            }
        }
        if best == 0 {
            before = 0;
            continue;
        }
        let (l, m, r) = (alike[best - 1], alike[best], alike[best + 1]);
        let bend = l - 2.0 * m + r;
        let period = best as f64 + 0.5 * (l - r) / if bend == 0.0 { -1.0 } else { bend };
        let near = (0.009 * rate).round() as usize;
        let around = &input[(j * hop).saturating_sub(near)..n.min(j * hop + near)];
        let full = around.iter().map(|s| f64::from(*s) * f64::from(*s)).sum::<f64>() / around.len().max(1) as f64;
        let ratio = energy / (full + 1e-10);
        sure[j] = (smooth(unit((m - 0.32) / 0.32)) * smooth(unit((energy.sqrt() - 0.00045) / 0.003)) * unit(ratio * 7.0)) as f32;
        raw[j] = note(slow / period) as f32;
        before = best;
    }
    let (notes, mask) = tidy(&raw, &sure);
    let weight = (0..count)
        .map(|j| {
            let at = |k: Option<usize>| k.and_then(|k| mask.get(k)).copied().map_or(0.0, f64::from);
            ((2.0 * f64::from(mask[j]) + at(j.checked_sub(1)) + at(Some(j + 1))) / 4.0) as f32
        })
        .collect();
    let mut take = Take { input, rate, hop, notes, weight, regions: Vec::new() };
    let mut j = 0;
    while j < count {
        if mask[j] < 0.15 {
            j += 1;
            continue;
        }
        let start = j;
        j += 1;
        while j < count && mask[j] >= 0.15 && (f64::from(take.notes[j]) - f64::from(take.notes[j - 1])).abs() < 6.0 {
            j += 1;
        }
        let last = j - 1;
        if last - start >= 4 {
            let (lo, hi) = (start * hop, (n - 1).min(last * hop));
            let marks = take.pulses(start, last, lo, hi);
            take.regions.push(Region { start, last, lo, hi, marks });
        }
    }
    take
}

/// Quita los saltos sueltos y cierra los huecos muy cortos, sin cruzar consonantes ni pausas
fn tidy(raw: &[f32], sure: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let count = raw.len();
    let (mut notes, mut mask) = (raw.to_vec(), sure.to_vec());
    for i in 0..count {
        let near: Vec<f32> = (i.saturating_sub(2)..count.min(i + 3)).filter(|k| sure[*k] > 0.2).map(|k| raw[k]).collect();
        let Some(m) = median(near.clone()).filter(|_| near.len() >= 2) else {
            mask[i] = 0.0;
            continue;
        };
        let own = f64::from(notes[i]);
        notes[i] = if (m - own).abs() > 1.3 || own == 0.0 { m } else { 0.6 * m + 0.4 * own } as f32;
    }
    let mut before: Option<usize> = None;
    for i in 0..count {
        if mask[i] < 0.24 {
            continue;
        }
        if let Some(from) = before.filter(|from| i - from <= 4 && (f64::from(notes[i]) - f64::from(notes[*from])).abs() < 2.5) {
            for k in from + 1..i {
                let (a, b) = (f64::from(notes[from]), f64::from(notes[i]));
                notes[k] = (a + (k - from) as f64 / (i - from) as f64 * (b - a)) as f32;
                mask[k] = mask[from].min(mask[i]);
            }
        }
        before = Some(i);
    }
    (notes, mask)
}

impl Take<'_> {
    fn sample(&self, at: f64) -> f64 {
        if at < 0.0 { 0.0 } else { self.input.get(at as usize).copied().map_or(0.0, f64::from) }
    }

    /// Dónde está cada pulso. El primero, en el pico más alto; los demás, donde más se parecen al de al lado.
    fn pulses(&self, start: usize, last: usize, lo: usize, hi: usize) -> Vec<f64> {
        let mut anchor = lo;
        for k in lo..hi {
            if self.input[k].abs() > self.input[anchor].abs() {
                anchor = k;
            }
        }
        let period = |t: f64| self.rate / hz(between(&self.notes, (t / self.hop as f64).clamp(start as f64, last as f64)));
        let inc = ((self.rate / 16000.0) as usize).max(1);
        let trace = |sign: f64| {
            let (mut chain, mut m) = (Vec::new(), anchor as f64);
            loop {
                let per = period(m + sign * period(m) * 0.5);
                let guess = (m + sign * per + 0.5).floor();
                if guess < lo as f64 - per || guess > hi as f64 + per {
                    break;
                }
                let (radius, span) = ((0.12 * per).ceil(), (0.46 * per).ceil() as i64);
                let (mut at, mut most) = (guess, -2f64);
                let mut q = guess - radius;
                while q <= guess + radius {
                    let (mut cross, mut whole) = (0f64, 1e-12);
                    for d in (-span..=span).step_by(inc) {
                        let (a, b) = (self.sample(m + d as f64), self.sample(q + d as f64));
                        cross += a * b;
                        whole += a * a + b * b;
                    }
                    let score = 2.0 * cross / whole - 0.08 * ((q - guess) / radius).powi(2);
                    if score > most {
                        (at, most) = (q, score);
                    }
                    q += inc as f64;
                }
                m = at;
                chain.push(m);
                if m < lo as f64 || m > hi as f64 {
                    break;
                }
            }
            chain
        };
        let mut marks = trace(-1.0);
        marks.reverse();
        marks.push(anchor as f64);
        marks.extend(trace(1.0));
        marks
    }

    /// Las notas a las que va cada tramo
    fn goal(&self, region: &Region, center: f64, shift: f64) -> Vec<f32> {
        let root = center + shift;
        let glide = 1.0 - (-(self.hop as f64) / (self.rate * GLIDE)).exp();
        let mut lock: Option<f64> = None;
        let mut goal: Vec<f32> = Vec::with_capacity(region.last - region.start + 1);
        for j in region.start..=region.last {
            let pitch = center + RANGE * (f64::from(self.notes[j]) - center) + shift;
            // No cambia de nota hasta que se aleja un poco de más: si no, en la frontera iría y vendría
            let note = match lock {
                Some(note) if (pitch - note).abs() <= 0.5 * STEP + 0.23 => note,
                _ => root + STEP * ((pitch - root) / STEP + 0.5).floor(),
            };
            lock = Some(note);
            let next = goal.last().map_or(note, |last| f64::from(*last) + glide * (note - f64::from(*last)));
            goal.push(next as f32);
        }
        goal
    }

    fn sing(&self, center: f64, shift: f64) -> Vec<f32> {
        let mut out = self.input.to_vec();
        let formant = 2f64.powf(FORMANT / 12.0);
        let hop = self.hop as f64;
        for region in &self.regions {
            let (start, last, lo, hi) = (region.start as f64, region.last as f64, region.lo as f64, region.hi as f64);
            let goal = self.goal(region, center, shift);
            let size = region.hi - region.lo + 1;
            let (mut wet, mut cover) = (vec![0f32; size], vec![0f32; size]);
            let marks = &region.marks;
            let (mut k, mut pos) = (0, lo - self.rate / hz(goal[0].into()));
            while pos <= hi + self.rate / hz(goal[goal.len() - 1].into()) {
                while k + 1 < marks.len() && (marks[k + 1] - pos).abs() < (marks[k] - pos).abs() {
                    k += 1;
                }
                let from = marks[k];
                let period = self.rate / hz(between(&goal, (pos / hop).clamp(start, last) - start));
                let own = self.rate / hz(between(&self.notes, (from / hop).clamp(start, last)));
                // Los pulsos se separan según la nota nueva. Cada uno se lee algo más deprisa, y eso aclara el
                // timbre sin cambiar lo que dura la frase.
                let half = (own / formant).max(0.90 * period);
                let mut t = lo.max((pos - half).ceil());
                while t <= hi.min(pos + half) {
                    let d = t - pos;
                    let at = from + d * formant;
                    if at >= 0.0 && at < (self.input.len() - 1) as f64 {
                        let w = 0.5 + 0.5 * (PI * d / half).cos();
                        let i = (t - lo) as usize;
                        wet[i] = (f64::from(wet[i]) + w * between(self.input, at)) as f32;
                        cover[i] = (f64::from(cover[i]) + w) as f32;
                    }
                    t += 1.0;
                }
                pos += period;
            }
            let dry = &self.input[region.lo..=region.hi];
            let (mut loud, mut wanted) = (0f64, 0f64);
            for ((wet, cover), dry) in wet.iter_mut().zip(&cover).zip(dry) {
                *wet = if *cover > 0.05 { *wet / *cover } else { *dry };
                loud += f64::from(*wet).powi(2);
                wanted += f64::from(*dry).powi(2);
            }
            let gain = (wanted / (1e-12 + loud)).sqrt().clamp(0.82, 1.38);
            for (j, wet) in wet.iter().enumerate() {
                let t = region.lo + j;
                let edge = smooth(unit(j.min(size - 1 - j) as f64 / (self.rate * 0.008)));
                let amount = edge * smooth(unit(between(&self.weight, t as f64 / hop) * 1.6));
                out[t] = (f64::from(self.input[t]) * (1.0 - amount) + f64::from(*wet) * gain * amount) as f32;
            }
        }
        let peak = out.iter().fold(0f32, |peak, s| peak.max(s.abs()));
        if peak > 0.98 {
            for s in &mut out {
                *s *= 0.98 / peak;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: usize = 24_000;

    /// Algo parecido a una voz: pulsos con dos resonancias, y el tono que diga `pitch` en cada momento
    fn voice(seconds: f64, pitch: impl Fn(f64) -> f64) -> Vec<f32> {
        let n = (seconds * RATE as f64) as usize;
        let (mut out, mut phase) = (Vec::with_capacity(n), 0f64);
        for i in 0..n {
            phase += pitch(i as f64 / RATE as f64) / RATE as f64;
            let t = phase.fract() / pitch(i as f64 / RATE as f64);
            out.push((0.35 * (-t * 260.0).exp() * ((2.0 * PI * 620.0 * t).sin() + 0.5 * (2.0 * PI * 1450.0 * t).sin())) as f32);
        }
        out
    }

    /// El tono de una frase, sin contar los bordes
    fn heard(samples: &[f32]) -> Vec<f64> {
        let take = listen(samples, RATE as f64);
        take.notes.iter().zip(&take.weight).skip(12).filter(|(_, w)| **w > 0.8).map(|(n, _)| f64::from(*n)).collect()
    }

    #[test]
    fn mide_el_tono_de_voces_graves_y_agudas() {
        for hz in [82.0, 110.0, 147.0, 208.0, 262.0, 330.0] {
            let sound = voice(0.8, |_| hz);
            let notes = heard(&sound);
            assert!(notes.len() > 100, "{hz} Hz: solo {} medidas", notes.len());
            assert!(notes.iter().all(|n| (n - note(hz)).abs() < 0.35), "{hz} Hz: {notes:.1?}");
            assert_eq!(center(&sound, RATE), Some(note(hz).round()));
        }
    }

    #[test]
    fn la_voz_acaba_en_unas_pocas_notas() {
        // Una frase que sube y baja seis semitonos, como al hablar
        let sound = voice(1.6, |t| hz(45.0 + 3.0 * (2.0 * PI * 0.9 * t).sin()));
        let before = heard(&sound);
        assert!(before.iter().any(|n| *n < 43.0) && before.iter().any(|n| *n > 47.0));
        for shift in [0.0, 5.0] {
            let tuned = tune(&sound, RATE, 45.0, shift);
            assert_eq!(tuned.len(), sound.len(), "la boca sigue el mismo reloj");
            let after = heard(&tuned);
            let root = 45.0 + shift;
            let on_note = after.iter().filter(|n| ((*n - root) / STEP - ((*n - root) / STEP).round()).abs() * STEP < 0.5).count();
            assert!(on_note * 10 >= after.len() * 9, "{on_note} de {}: {after:.1?}", after.len());
        }
    }

    #[test]
    fn lo_que_no_tiene_tono_se_queda_como_estaba() {
        // Un ruido, como el de una «s»
        let mut seed = 7u32;
        let hiss: Vec<f32> = (0..RATE / 2)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (f64::from(seed) / f64::from(u32::MAX) - 0.5) as f32 * 0.2
            })
            .collect();
        assert_eq!(tune(&hiss, RATE, 45.0, 5.0), hiss);
        assert_eq!(tune(&[0.0; 4000], RATE, 45.0, 5.0), [0.0; 4000]);
        assert!(tune(&[], RATE, 45.0, 5.0).is_empty());
        for short in [1, 2, 100, 500] {
            assert_eq!(tune(&vec![0.1; short], RATE, 45.0, 5.0).len(), short);
        }
    }

    #[test]
    fn nunca_satura() {
        let loud: Vec<f32> = voice(0.7, |_| 120.0).iter().map(|s| (s * 5.0).clamp(-1.0, 1.0)).collect();
        assert!(tune(&loud, RATE, 47.0, 5.0).iter().all(|s| s.is_finite() && s.abs() <= 0.981));
    }

    /// La misma frase, por aquí y por el filtro del laboratorio. `STEERBAR_AFINADOR` es una carpeta con
    /// `antes.f32` y `despues.f32`, y en `nota.txt` la frecuencia, el centro y lo que sube.
    #[test]
    fn sale_lo_mismo_que_en_el_laboratorio() {
        let Some(dir) = std::env::var_os("STEERBAR_AFINADOR").map(std::path::PathBuf::from) else { return };
        let read = |name: &str| -> Vec<f32> { std::fs::read(dir.join(name)).unwrap().as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect() };
        let numbers: Vec<f64> = std::fs::read_to_string(dir.join("nota.txt")).unwrap().split_whitespace().map(|n| n.parse().unwrap()).collect();
        let (before, after) = (read("antes.f32"), read("despues.f32"));
        assert_eq!(center(&before, numbers[0] as usize), Some(numbers[1]));
        let ours = tune(&before, numbers[0] as usize, numbers[1], numbers[2]);
        assert_eq!(ours.len(), after.len());
        let far = ours.iter().zip(&after).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
        assert!(far < 1e-3, "se separan {far}");
    }
}
