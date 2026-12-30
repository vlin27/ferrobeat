//! The robot of Voice: a synth, and the bands through which a voice shapes it. Nothing here allocates after
//! construction.

use super::bass::distort;
use super::distortion::Pair2;
use super::eqfilter::{level, tint};
use super::voice::Held;
use super::*;
use crate::bass::Character;
use crate::voice::{BANDS, Player as Plays, Robot, Slope, Spacing, Synth};

/// The most notes of the synth at once, and the most copies of each.
const NOTES: usize = 8;
const COPIES: usize = 7;

#[derive(Clone, Copy, Default)]
struct Note {
    key: Option<u8>,
    held: bool,
    pitch: f32,
    vel: f32,
    gain: f32,
    age: u64,
    ph: [f32; COPIES],
    low: f32,
}
pub struct Keys {
    notes: [Note; NOTES],
    born: u64,
    rng: Rng,
}
impl Keys {
    pub fn new() -> Keys {
        let mut k = Keys { notes: Default::default(), born: 0, rng: Rng(0x51f0_77a3) };
        k.clear();
        k
    }
    pub fn clear(&mut self) {
        // Copies that begin together would sound like one loud click.
        let mut r = Rng(0x1b2c_33d5);
        self.notes = std::array::from_fn(|_| Note { ph: std::array::from_fn(|_| r.next() * 0.5 + 0.5), ..Note::default() });
    }
    /// Starts and ends notes. `sung` is the note of the voice, if there is one.
    fn follow(&mut self, s: &Synth, held: &[Held], sung: Option<f32>) {
        let one = match s.play {
            Plays::Voice => Some(sung),
            Plays::Fixed => Some(Some(s.note)),
            Plays::Notes => None,
        };
        if let Some(pitch) = one {
            for n in &mut self.notes[1..] {
                n.held = false;
            }
            let n = &mut self.notes[0];
            if let Some(p) = pitch {
                if n.gain == 0.0 && n.key.is_none() {
                    n.pitch = p;
                }
                (n.vel, n.held, n.key) = (1.0, true, None);
            }
            return;
        }
        for n in &mut self.notes {
            n.held = n.key.is_some_and(|k| held.iter().any(|h| h.key == k));
        }
        for h in held {
            if self.notes.iter().any(|n| n.key == Some(h.key) && n.held) {
                continue;
            }
            self.born += 1;
            let last = self.notes.iter().filter(|n| n.key.is_some()).max_by_key(|n| n.age).map(|n| n.pitch);
            let free = |n: &Note| (n.held, n.gain > 0.0, n.age);
            if let Some(n) = self.notes.iter_mut().min_by_key(|n| free(n)) {
                let pitch = last.filter(|_| s.glide > 0.0).unwrap_or(h.key as f32);
                *n = Note { key: Some(h.key), held: true, pitch, vel: h.vel, age: self.born, ..*n };
            }
        }
    }
    /// Plays the synth into `out`, about as loud whatever is chosen.
    pub fn play(&mut self, out: &mut [Pair2], s: &Synth, held: &[Held], sung: Option<f32>, reference: f32, rate: f32) {
        self.follow(s, held, sung);
        let secs = out.len() as f32 / rate;
        let copies = (s.copies.round() as usize).clamp(1, COPIES);
        let up = 1.0 - (-secs / 0.002).exp();
        let down = 1.0 - (-secs / (s.release * 0.4)).exp();
        let slide = if s.glide > 0.0 { 1.0 - (-secs / (s.glide * 0.35)).exp() } else { 1.0 };
        // A saw is quieter than a pulse of the same height.
        let (saw, pulse) = (s.saw * 0.62, s.pulse * 0.36);
        let share = 0.8 / (copies as f32).sqrt();
        let place: [[f32; 2]; COPIES] = std::array::from_fn(|c| {
            let p = if copies < 2 { 0.0 } else { (c as f32 / (copies - 1) as f32 * 2.0 - 1.0) * s.wide };
            // Neighbours lie on opposite sides, so that neither side is higher.
            let p = if c % 2 == 1 { -p } else { p };
            [(1.0 - p.max(0.0)) * share, (1.0 + p.min(0.0)) * share]
        });
        for n in &mut self.notes {
            let to = if n.held { n.vel } else { 0.0 };
            if n.gain == 0.0 && to == 0.0 {
                n.key = None;
                continue;
            }
            let goal = match (n.key, s.play) {
                (Some(k), _) => k as f32,
                (None, Plays::Voice) => sung.unwrap_or(n.pitch),
                (None, _) => s.note,
            };
            n.pitch += (goal - n.pitch) * slide;
            let mut end = n.gain + (to - n.gain) * if to > n.gain { up } else { down };
            if (end - to).abs() < 1e-4 {
                end = to;
            }
            let grow = (end - n.gain) / out.len() as f32;
            let pitch = n.pitch + s.octave.round() * 12.0 + s.fine / 100.0;
            let base = reference * 2f32.powf((pitch - 69.0) / 12.0) / rate;
            let dt: [f32; COPIES] = std::array::from_fn(|c| {
                let by = if copies < 2 { 0.0 } else { (c as f32 / (copies - 1) as f32 * 2.0 - 1.0) * s.detune * 0.5 };
                (base * 2f32.powf(by / 1200.0)).min(0.45)
            });
            for v in out.iter_mut() {
                n.gain += grow;
                let mut y = [0.0f32; 2];
                for c in 0..copies {
                    let t = n.ph[c];
                    let mut o = 0.0;
                    if saw > 0.0 {
                        o += osc(Wave::Saw, t, dt[c], 0.5) * saw;
                    }
                    if pulse > 0.0 {
                        o += osc(Wave::Square, t, dt[c], s.pulse_width) * pulse;
                    }
                    n.ph[c] = (t + dt[c]).fract();
                    (y[0], y[1]) = (y[0] + o * place[c][0], y[1] + o * place[c][1]);
                }
                if s.sub > 0.0 {
                    let o = (n.low * TAU).sin() * s.sub * 0.5;
                    n.low = (n.low + base * 0.5).fract();
                    (y[0], y[1]) = (y[0] + o, y[1] + o);
                }
                for c in 0..2 {
                    v[c] += (y[c] * n.gain) as f64;
                }
            }
            n.gain = end;
        }
        if s.noise > 0.0 {
            for v in out {
                for v in v {
                    *v += (self.rng.next() * s.noise * 0.6) as f64;
                }
            }
        }
    }
}

type Row = [f32; BANDS];
/// The same filter in every band, side by side so that the processor can do several at once.
#[derive(Clone, Copy)]
struct Bank {
    a1: Row,
    a2: Row,
    a3: Row,
    k: Row,
}
impl Bank {
    const NEW: Bank = Bank { a1: [0.0; BANDS], a2: [0.0; BANDS], a3: [0.0; BANDS], k: [0.0; BANDS] };
    fn set(&mut self, i: usize, hz: f32, q: f32, rate: f32) {
        // Too high to exist, so it stays silent.
        if hz >= rate * 0.46 {
            (self.a1[i], self.a2[i], self.a3[i], self.k[i]) = (0.0, 0.0, 0.0, 0.0);
            return;
        }
        let g = (std::f32::consts::PI * hz / rate).tan();
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        (self.a1[i], self.a2[i], self.a3[i], self.k[i]) = (a1, g * a1, g * g * a1, k);
    }
    /// Turns what is in `x` into the bands of it.
    #[inline]
    fn run(&self, z: &mut [Row; 2], x: &mut Row, n: usize) {
        let [z1, z2] = z;
        let n = n.min(BANDS);
        for i in 0..n {
            let v3 = x[i] - z2[i];
            let v1 = self.a1[i] * z1[i] + self.a2[i] * v3;
            let v2 = z2[i] + self.a2[i] * z1[i] + self.a3[i] * v3;
            z1[i] = 2.0 * v1 - z1[i];
            z2[i] = 2.0 * v2 - z2[i];
            x[i] = self.k[i] * v1;
        }
    }
}

const PASSES: usize = 3;
pub struct Bands {
    is: Option<([f32; 5], Slope, Spacing)>,
    count: usize,
    passes: usize,
    ears: Bank,
    mouth: Bank,
    /// The voice, then both sides of the synth.
    z: [[[Row; 2]; PASSES]; 3],
    env: Row,
    synth: Row,
    gain: [Row; 2],
    /// How strong the voice and the robot were lately.
    power: Pair2,
    even: f64,
}
impl Bands {
    pub fn new() -> Box<Bands> {
        Box::new(Bands {
            is: None,
            count: 0,
            passes: 1,
            ears: Bank::NEW,
            mouth: Bank::NEW,
            z: [[[[0.0; BANDS]; 2]; PASSES]; 3],
            env: [0.0; BANDS],
            synth: [0.0; BANDS],
            gain: [[0.0; BANDS]; 2],
            power: [0.0; 2],
            even: 0.0,
        })
    }
    pub fn clear(&mut self) {
        self.is = None;
        self.z = [[[[0.0; BANDS]; 2]; PASSES]; 3];
        (self.env, self.synth, self.gain) = ([0.0; BANDS], [0.0; BANDS], [[0.0; BANDS]; 2]);
        (self.power, self.even) = ([0.0; 2], 0.0);
    }
    fn set(&mut self, r: &Robot, rate: f32) {
        let count = (r.bands.round() as usize).clamp(4, BANDS);
        let key = ([count as f32, r.low, r.high.max(r.low * 2.0), r.width, r.throat], r.slope, r.spacing);
        if self.is == Some(key) {
            return;
        }
        if self.is.is_none_or(|k| k.0[0] != key.0[0] || k.1 != key.1) {
            self.z = [[[[0.0; BANDS]; 2]; PASSES]; 3];
            self.env.fill(0.0);
        }
        self.is = Some(key);
        (self.count, self.passes) = (count, r.slope as usize + 1);
        let (lo, hi) = (key.0[1], key.0[2]);
        // Filters behind each other are narrower together, so each has to be wider.
        let wider = [1.0, 1.55, 1.96][r.slope as usize];
        let at = |i: f32| match r.spacing {
            Spacing::Even => lo * (hi / lo).powf(i / (count - 1) as f32),
            Spacing::Straight => lo + (hi - lo) * i / (count - 1) as f32,
        };
        let up = 2f32.powf(r.throat / 12.0);
        for i in 0..count {
            let hz = at(i as f32);
            let wide = ((at(i as f32 + 0.5) - at(i as f32 - 0.5)).abs() * r.width * wider).max(8.0);
            let q = (hz / wide).max(0.3);
            self.ears.set(i, hz, q, rate);
            self.mouth.set(i, hz * up, q, rate);
        }
    }
    /// Speaks `voice` with `synth`, which becomes the result. `levels` and `places` are the drawn curves.
    pub fn run(&mut self, voice: &[f64], synth: &mut [Pair2], r: &Robot, levels: &crate::moves::Drawn, places: &crate::moves::Drawn, rate: f32) {
        self.set(r, rate);
        let (n, count) = (synth.len(), self.count);
        let secs = n as f32 / rate;
        let ways = [r.attack, r.release].map(|t| 1.0 - (-1.0 / (t * 0.4 * rate)).exp());
        let slow = 1.0 - (-1.0 / (0.03 * rate)).exp();
        let mut row = [0.0f32; BANDS];
        for v in voice {
            row[..count].fill(*v as f32);
            for z in &mut self.z[0][..self.passes] {
                self.ears.run(z, &mut row, count);
            }
            if r.freeze {
                continue;
            }
            for i in 0..count {
                let now = row[i] * row[i];
                let by = if now > self.env[i] { ways[0] } else { ways[1] };
                self.env[i] += (now - self.env[i]) * by;
            }
        }
        let mut to = [[0.0f32; BANDS]; 2];
        let top = self.env[..count].iter().fold(1e-12f32, |a, v| a.max(*v)).sqrt();
        for i in 0..count {
            let from = if r.invert { count - 1 - i } else { i };
            let at = i as f32 / (count - 1) as f32;
            let mut g = self.env[from].sqrt();
            if r.character == Character::Vintage {
                g = g * g / (g + top * 0.12) * 1.1;
            }
            let own = self.synth[i].sqrt();
            // 0.18 is about how strong a band of the synth is.
            g /= (own + 0.002).powf(r.full) * 0.18f32.powf(1.0 - r.full);
            let h = levels.height(at) * 2.0;
            let p = places.height(at) * 2.0 - 1.0;
            g *= h * h;
            (to[0][i], to[1][i]) = (g * (1.0 - p.max(0.0)), g * (1.0 + p.min(0.0)));
        }
        let by = 1.0 / n as f32;
        let mut grow = [[0.0f32; BANDS]; 2];
        for c in 0..2 {
            for i in 0..count {
                grow[c][i] = (to[c][i] - self.gain[c][i]) * by;
            }
        }
        let mut out = [[0.0f64; 2]; SLICE];
        for (v, o) in synth.iter_mut().zip(&mut out) {
            if r.character == Character::Aggressive {
                *v = v.map(|v| distort(Character::Aggressive, v as f32, 14.0) as f64);
            }
            let mut both = [0.0f32; BANDS];
            for c in 0..2 {
                row[..count].fill(v[c] as f32);
                for z in &mut self.z[c + 1][..self.passes] {
                    self.mouth.run(z, &mut row, count);
                }
                let (g, d) = (&mut self.gain[c], &grow[c]);
                let mut sum = [0.0f32; 4];
                for i in 0..count {
                    both[i] += row[i] * row[i] * 0.5;
                    g[i] += d[i];
                    sum[i & 3] += row[i] * g[i];
                }
                o[c] = sum.iter().sum::<f32>() as f64;
            }
            for i in 0..count {
                self.synth[i] += (both[i] - self.synth[i]) * slow;
            }
        }
        self.gain = to;
        self.finish(voice, synth, &out[..n], r, secs as f64);
    }
    /// Makes the robot as loud as the voice.
    fn finish(&mut self, voice: &[f64], synth: &mut [Pair2], out: &[Pair2], r: &Robot, secs: f64) {
        let n = voice.len() as f64;
        let now = [voice.iter().map(|v| v * v).sum::<f64>() / n, out.iter().map(|v| (v[0] * v[0] + v[1] * v[1]) * 0.5).sum::<f64>() / n];
        if !r.freeze {
            let by = 1.0 - (-secs / 0.25).exp();
            for c in 0..2 {
                self.power[c] += (now[c] - self.power[c]) * by;
            }
        }
        let to = if self.power[1] > 1e-14 { (self.power[0] / self.power[1]).sqrt().clamp(0.02, 30.0) } else { 1.0 };
        // At the very start there is nothing to go by yet, so the first guess counts at once.
        let to = if self.even == 0.0 { to } else { toward_slow(self.even, to, secs) };
        let from = if self.even == 0.0 { to } else { self.even };
        self.even = to;
        let loud = level(r.level);
        for (i, (v, o)) in synth.iter_mut().zip(out).enumerate() {
            let g = from + (to - from) * (i + 1) as f64 / n;
            *v = o.map(|o| {
                let y = o * g;
                (if r.character == Character::Warm { tint(Character::Warm, y * 1.6) / 1.6 } else { y }) * loud
            });
        }
    }
}
fn toward_slow(now: f64, to: f64, secs: f64) -> f64 {
    now * (to / now).powf(1.0 - (-secs / 0.05).exp())
}
