//! Plays the measured instruments: struck and plucked things as a sum of fading overtones, bowed and blown things as
//! waves read by one or more players, and an organ. All of them add noise shaped like the real one's.

use super::*;
use crate::measured::{BANDS, *};

const OSC: usize = 224;
const LANES: usize = 8;
const PLAYERS: usize = 12;

/// Room for the many moving parts of one note. Made once for each voice and kept, so that notes never allocate.
#[derive(Clone)]
pub struct Ring {
    /// Oscillators in use, and what the coefficients below were last worked out for.
    n: usize,
    seen: [f32; 6],
    re: [f32; OSC],
    im: [f32; OSC],
    cos: [f32; OSC],
    sin: [f32; OSC],
    ratio: [f32; OSC],
    /// Level at the hit, and now, of the part that fades fast and the one that fades slowly.
    hit: [[f32; OSC]; 2],
    now: [[f32; OSC]; 2],
    keep: [[f32; OSC]; 2],
    time: [[f32; OSC]; 2],
    tilt: [f32; OSC],
    gain: [f32; OSC],
    side: [[f32; OSC]; 2],
    noise: Noise,
    hiss: [Hiss; 12],
    /// Seconds since the last hit.
    since: f32,
    /// The pitch everything was set up for.
    base: f32,
    glide: (f32, f32),
    rise: f32,
    players: [Player; PLAYERS],
    starts: [f32; 3],
    breath: [[f32; 12]; 2],
    onset: [[f32; 12]; 2],
    shape: [Svf; 4],
}

#[derive(Clone, Copy, Default)]
struct Player {
    at: f32,
    below: f32,
    tune: f32,
    pan: [f32; 2],
    late: f32,
    vib: f32,
    pace: f32,
    drift: [f32; 2],
    trem: f32,
}

/// Twelve bands of noise, each two filters deep.
#[derive(Clone, Copy, Default)]
struct Noise {
    z: [[f32; 12]; 4],
    gain: [f32; 12],
    g: [f32; 12],
    a: [f32; 12],
    boost: f32,
}
impl Noise {
    const K: f32 = 0.9;
    fn tune(&mut self, by: f32, rate: f32) {
        for b in 0..12 {
            self.g[b] = svf_g(BANDS[b] * by, rate);
            self.a[b] = 1.0 / (1.0 + self.g[b] * (self.g[b] + Self::K));
        }
        // A higher sample rate spreads the same noise thinner.
        self.boost = 1.732 * (rate / 48000.0).sqrt();
    }
    /// Adds noise that moves to the levels in `goal`. False when there is nothing to hear.
    fn run(&mut self, out: &mut [[f32; 2]], goal: &[f32; 12], width: f32, rng: &mut Rng) -> bool {
        if goal.iter().chain(&self.gain).all(|g| *g < 3e-5) {
            self.gain = *goal;
            return false;
        }
        let k = 1.0 / out.len() as f32;
        let step: [f32; 12] = std::array::from_fn(|b| (goal[b] - self.gain[b]) * k);
        for o in out.iter_mut() {
            // Neighbouring bands get noise of their own, or they would cancel where they overlap.
            let x = [rng.next() * self.boost, rng.next() * self.boost];
            let mut y = [0.0f32; 12];
            for b in 0..12 {
                let (g, a) = (self.g[b], self.a[b]);
                let v1 = a * (self.z[0][b] + g * (x[b % 2] - self.z[1][b]));
                let v2 = self.z[1][b] + g * v1;
                self.z[0][b] = 2.0 * v1 - self.z[0][b];
                self.z[1][b] = 2.0 * v2 - self.z[1][b];
                let w1 = a * (self.z[2][b] + g * (v1 * Self::K - self.z[3][b]));
                let w2 = self.z[3][b] + g * w1;
                self.z[2][b] = 2.0 * w1 - self.z[2][b];
                self.z[3][b] = 2.0 * w2 - self.z[3][b];
                self.gain[b] += step[b];
                y[b] = w1 * Self::K * self.gain[b];
            }
            let (even, odd) = (y[0] + y[2] + y[4] + y[6] + y[8] + y[10], y[1] + y[3] + y[5] + y[7] + y[9] + y[11]);
            o[0] += even * (1.0 + width) + odd * (1.0 - width);
            o[1] += even * (1.0 - width) + odd * (1.0 + width);
        }
        true
    }
}

impl Ring {
    pub fn new() -> Box<Self> {
        Box::new(Ring {
            n: 0,
            seen: [f32::NAN; 6],
            re: [0.0; OSC],
            im: [0.0; OSC],
            cos: [0.0; OSC],
            sin: [0.0; OSC],
            ratio: [0.0; OSC],
            hit: [[0.0; OSC]; 2],
            now: [[0.0; OSC]; 2],
            keep: [[0.0; OSC]; 2],
            time: [[1.0; OSC]; 2],
            tilt: [0.0; OSC],
            gain: [0.0; OSC],
            side: [[0.0; OSC]; 2],
            noise: Noise::default(),
            hiss: [Hiss::default(); 12],
            since: 0.0,
            base: 0.0,
            glide: (0.0, 1.0),
            rise: 0.001,
            players: [Player::default(); PLAYERS],
            starts: [0.01; 3],
            breath: [[0.0; 12]; 2],
            onset: [[0.0; 12]; 2],
            shape: [Svf::default(); 4],
        })
    }

    /// One more oscillator, if there is room.
    fn add(&mut self, p: &Partial, ratio: f32, k: f32, phase: f32, lean: Option<f32>, width: f32) {
        let n = self.n;
        if n >= OSC {
            return;
        }
        // Overtones sit a little to either side, low ones in the middle.
        let lean = lean.unwrap_or([-0.8, 0.8, 0.35, -0.35][n % 4] * (n as f32 / 6.0).min(1.0)) * width;
        self.ratio[n] = ratio;
        (self.im[n], self.re[n]) = phase.sin_cos();
        self.hit[0][n] = k * (1.0 - p.share);
        self.hit[1][n] = k * p.share;
        self.now[0][n] = self.hit[0][n];
        self.now[1][n] = self.hit[1][n];
        self.time[0][n] = p.fast;
        self.time[1][n] = p.slow;
        self.side[0][n] = 1.0 - lean;
        self.side[1][n] = 1.0 + lean;
        self.n = n + 1;
    }

    /// Adds the sum of all oscillators, moving to the levels in `goal`.
    fn sum(&mut self, out: &mut [[f32; 2]], goal: &[f32; OSC]) -> bool {
        let mut acc = [[[0.0f32; LANES]; 2]; SLICE];
        let k = 1.0 / out.len() as f32;
        let mut any = false;
        for group in 0..self.n.div_ceil(LANES) {
            let r = group * LANES..(group + 1) * LANES;
            let get = |v: &[f32; OSC]| -> [f32; LANES] { v[r.clone()].try_into().unwrap() };
            let (mut gain, to) = (get(&self.gain), get(goal));
            if gain.iter().chain(&to).all(|g| *g < 2e-5) {
                self.gain[r].copy_from_slice(&to);
                continue;
            }
            any = true;
            let (mut re, mut im, c, s) = (get(&self.re), get(&self.im), get(&self.cos), get(&self.sin));
            let (l, r_) = (get(&self.side[0]), get(&self.side[1]));
            let step: [f32; LANES] = std::array::from_fn(|i| (to[i] - gain[i]) * k);
            for a in &mut acc[..out.len()] {
                for i in 0..LANES {
                    let y = re[i] * gain[i];
                    a[0][i] += y * l[i];
                    a[1][i] += y * r_[i];
                    let t = re[i] * c[i] - im[i] * s[i];
                    im[i] = re[i] * s[i] + im[i] * c[i];
                    re[i] = t;
                    gain[i] += step[i];
                }
            }
            self.re[r.clone()].copy_from_slice(&re);
            self.im[r.clone()].copy_from_slice(&im);
            self.gain[r].copy_from_slice(&to);
        }
        if any {
            for (o, a) in out.iter_mut().zip(&acc) {
                o[0] += a[0].iter().sum::<f32>();
                o[1] += a[1].iter().sum::<f32>();
            }
        }
        any
    }
}

fn gain_db(d: f32) -> f32 {
    (d * 0.115_129_25).exp()
}

/// Brightness as gain in dB at a frequency. Flat in the middle position.
fn tilt_db(tone: f32, hz: f32) -> f32 {
    ((tone - 0.5) * 14.0 * (hz.max(20.0) / 700.0).log2()).clamp(-60.0, 18.0)
}

/// The two measured notes around a key, and how far it is from the first to the second.
fn around<T>(list: &[T], key: f32, of: impl Fn(&T) -> f32) -> (usize, usize, f32) {
    let hi = list.iter().position(|t| of(t) >= key).unwrap_or(list.len() - 1);
    let lo = if of(&list[hi]) > key { hi.saturating_sub(1) } else { hi };
    let gap = of(&list[hi]) - of(&list[lo]);
    (lo, hi, if gap > 0.0 { ((key - of(&list[lo])) / gap).clamp(0.0, 1.0) } else { 0.0 })
}

impl Voice {
    fn strike(&mut self, r: &mut Ring, s: &Struck, key: f32, rate: f32) {
        let notes = s.body.notes();
        let pitched = s.body.pitched();
        let key = key + s.tune;
        let (lo, hi, t) = around(notes, key, |h| h.key);
        // The nearer note leads, and what it has in common with the other is blended.
        let (hit, other, t) = if t > 0.5 { (&notes[hi], &notes[lo], 1.0 - t) } else { (&notes[lo], &notes[hi], t) };
        let base = if pitched { key_hz(key) } else { 2f32.powf((key - STEP_KEY as f32) / 12.0) };
        r.base = key;
        r.rise = hit.rise;
        r.glide = hit.glide;
        r.since = 0.0;
        r.seen = [f32::NAN; 6];
        let soft = ((1.0 - self.vel) / 0.7).clamp(0.0, 1.3) * s.velocity / 0.7;
        r.n = 0;
        let copies = if s.detune > 0.0 { 2 } else { 1 };
        let mean = s.position > 0.0;
        // What the partials come to before and after a finger takes most of them away.
        let mut sum = [0f32; 2];
        for up in 0..if s.octave > 0.0 { 2 } else { 1 } {
            for p in &hit.partials {
                if up == 1 && p.ratio > 12.0 {
                    continue;
                }
                let mut q = *p;
                if pitched && t > 0.02 {
                    let at = other.partials.partition_point(|o| o.ratio < p.ratio);
                    let near = other.partials[at.saturating_sub(1)..(at + 1).min(other.partials.len())]
                        .iter()
                        .min_by(|a, b| (a.ratio - p.ratio).abs().total_cmp(&(b.ratio - p.ratio).abs()));
                    if let Some(o) = near.filter(|o| (o.ratio / p.ratio - 1.0).abs() < 0.02) {
                        q.level = q.level.max(1e-7) * (o.level.max(1e-7) / q.level.max(1e-7)).powf(t);
                        q.fast *= (o.fast / q.fast).powf(t);
                        q.slow *= (o.slow / q.slow).powf(t);
                        q.share += (o.share - q.share) * t;
                        q.soft += (o.soft - q.soft) * t;
                    }
                }
                let mut level = q.level * gain_db(q.soft * soft + self.rng.next() * 3.0 * s.human);
                if mean {
                    level *= (PI * q.ratio * s.position).sin().abs() * 1.4;
                }
                if up == 1 {
                    level *= s.octave;
                }
                if self.harmonic > 1.0 {
                    // A finger rests where the string would swing, and only what is still there goes on.
                    let off = (q.ratio / self.harmonic - (q.ratio / self.harmonic).round()).abs();
                    sum[0] += level * level;
                    level *= if q.ratio < self.harmonic * 0.7 || off > 0.12 { 0.006 } else { 1.0 };
                    sum[1] += level * level;
                }
                let ratio = q.ratio * q.ratio.max(0.1).powf(s.stretch) * if up == 1 { 2.0 } else { 1.0 };
                for c in 0..copies {
                    let phase = q.phase + if up == 1 || c == 1 { self.rng.next() * 0.6 } else { 0.0 };
                    let k = level / copies as f32 * if copies == 2 { 1.3 } else { 1.0 };
                    let off = if copies == 2 { (c as f32 - 0.5) * s.detune / 1200.0 } else { 0.0 };
                    let lean = if copies == 2 { Some((c as f32 * 2.0 - 1.0) * 0.6) } else { None };
                    r.add(&q, ratio * off.exp2(), k, phase, lean, s.width);
                }
            }
        }
        if sum[1] > 0.0 {
            // The hand makes up for some of it.
            let k = (0.4 * sum[0] / sum[1]).sqrt().clamp(1.0, 5.0);
            r.hit.iter_mut().chain(&mut r.now).flatten().for_each(|v| *v *= k);
        }
        // The rest are silent.
        let n = r.n;
        for v in r.hit.iter_mut().chain(&mut r.now) {
            v[n..].fill(0.0);
        }
        r.gain.fill(0.0);
        r.hiss = hit.noise;
        for h in &mut r.hiss {
            h.level *= gain_db(h.soft * soft + self.rng.next() * 2.0 * s.human);
        }
        r.noise = Noise::default();
        r.noise.tune(if pitched { 1.0 } else { base }, rate);
        r.shape = Default::default();
    }

    pub(super) fn struck(&mut self, r: &mut Ring, out: &mut [[f32; 2]], s: &Struck, key: f32, play: &Play) {
        let (dt, len) = (1.0 / play.rate, out.len());
        if self.fresh {
            self.strike(r, s, key, play.rate);
            self.env = 1.0;
        }
        for _ in 0..len {
            self.tick_gate(play.ticks);
        }
        let off = self.released && !s.let_ring;
        let pitched = s.body.pitched();
        let t = self.time;
        if s.roll > 0.0 && !self.released && r.since > 1.0 / s.roll {
            // The same thing hit again: it starts over from wherever it was.
            r.since = self.rng.next() * 0.06 / s.roll;
            let k = 1.0 - 0.25 * (self.rng.next() * 0.5 + 0.5);
            for p in 0..2 {
                for i in 0..r.n {
                    r.now[p][i] = r.now[p][i].max(r.hit[p][i] * k);
                }
            }
        }
        self.lfo = (self.lfo + s.vib_rate * dt * len as f32).fract();
        self.pa = (self.pa + s.trem_rate * dt * len as f32).fract();
        let bend = if s.bend != 0.0 { s.bend * (-t / (s.bend_time * 0.4)).exp() } else { 0.0 };
        let vib = s.vibrato / 100.0 * (self.lfo * TAU).sin() * ((t - 0.1) / 0.3).clamp(0.0, 1.0);
        let steady = key + s.tune + bend + vib;
        let sharp = r.glide.0 * (-r.since / r.glide.1).exp();
        let pitch = steady + if sharp > 0.005 { sharp } else { 0.0 };
        let again = if !self.again {
            0.0
        } else if pitched {
            1.0 / 0.06
        } else {
            1.0 / 0.4
        };
        let now = [pitch, s.tone, s.ring, s.damping, off as u8 as f32 + again, s.release];
        if now != r.seen {
            let hz = if pitched { key_hz(pitch) } else { 2f32.powf((pitch - STEP_KEY as f32) / 12.0) };
            let turn = now[0] != r.seen[0];
            let rest = now[1..] != r.seen[1..];
            let full = rest || (pitch - r.seen[0]).abs() > 0.5;
            let stop = again + if off { 1.0 / (s.release * self.feel.release * 0.3) } else { 0.0 };
            for i in 0..r.n {
                let f = r.ratio[i] * hz;
                if turn {
                    (r.sin[i], r.cos[i]) = (TAU * f * dt).min(PI).sin_cos();
                }
                if full {
                    r.tilt[i] = if f < play.rate * 0.45 { gain_db(tilt_db(s.tone, f)) } else { 0.0 };
                    let pull = stop + s.damping * s.damping * 40.0 * (f / 700.0).powf(1.2);
                    for p in 0..2 {
                        r.keep[p][i] = (-(1.0 / (r.time[p][i] * s.ring) + pull) * dt * SLICE as f32).exp();
                    }
                }
            }
            if !pitched && (steady - r.base).abs() > 0.02 {
                r.noise.tune(2f32.powf((steady - STEP_KEY as f32) / 12.0), play.rate);
                r.base = steady;
            }
            r.seen = now;
        }
        let mut goal = [0.0; OSC];
        for i in 0..r.n {
            r.now[0][i] *= r.keep[0][i];
            r.now[1][i] *= r.keep[1][i];
            goal[i] = (r.now[0][i] + r.now[1][i]) * r.tilt[i];
        }
        let mut y = [[0.0f32; 2]; SLICE];
        let y = &mut y[..len];
        if self.fresh {
            // The first moments are the loudest, so do not fade into them here.
            for i in 0..r.n {
                r.gain[i] = (r.hit[0][i] + r.hit[1][i]) * r.tilt[i];
            }
        }
        let ringing = r.sum(y, &goal);
        let u = r.since + len as f32 * 0.5 * dt;
        let gone =
            (-dt * len as f32 * (again + if off { 1.0 / (s.release * self.feel.release * 0.3) } else { 0.0 })).exp();
        self.env *= gone;
        let hiss: [f32; 12] = std::array::from_fn(|b| {
            let h = &r.hiss[b];
            let fade = (1.0 - h.share) * (-u / (h.fast * s.ring)).exp() + h.share * (-u / (h.slow * s.ring)).exp();
            let bloom = if h.swell > 0.0 { 1.0 - (-u / h.swell).exp() } else { 1.0 };
            let v = h.level * s.knock * self.env * fade * bloom * gain_db(tilt_db(s.tone, BANDS[b]));
            if s.damping > 0.0 { v * (-u * s.damping * s.damping * 40.0 * (BANDS[b] / 700.0)).exp() } else { v }
        });
        let hissing = r.noise.run(y, &hiss, 0.35 * s.width, &mut self.rng);
        r.since += dt * len as f32;
        if !ringing && !hissing && t > 0.05 && (s.roll == 0.0 || self.released) {
            self.active = false;
            return;
        }
        let rise = (r.rise / 3.0).max(0.0003) + s.attack / 3.0;
        let (mut a, b) = (1.0 - (-t / rise).exp(), (-dt / rise).exp());
        let swing = s.trem_depth * (self.pa * TAU).sin();
        let side = [1.0 - s.trem_depth * 0.5 - swing * 0.5, 1.0 - s.trem_depth * 0.5 + swing * 0.5];
        let mut shape = r.shape;
        let wah = svf_g(350.0 * 2f32.powf(2.8 * self.vel * (-t / 0.16).exp() + 0.4), play.rate);
        let (cab_hi, cab_lo) = (svf_g(4300.0, play.rate), svf_g(95.0, play.rate));
        let loud = self.vel * s.level * 0.5;
        for (o, y) in out.iter_mut().zip(y) {
            a = 1.0 - (1.0 - a) * b;
            self.time += dt;
            let mut v = [y[0] * a * 4.0, y[1] * a * 4.0];
            if s.wah > 0.0 {
                for c in 0..2 {
                    v[c] += (shape[c].run(v[c], wah, 0.35).1 * 1.2 - v[c]) * s.wah;
                }
            }
            if s.drive > 0.0 {
                v = v.map(|x| saturate(x * (1.0 + 2.0 * s.drive), s.drive) * (1.0 - 0.45 * s.drive));
            }
            if s.amp > 0.0 {
                for c in 0..2 {
                    let x = self.filt[c].run(v[c], cab_hi, 1.0).0;
                    let x = self.filt2[c].run(x, cab_hi, 1.6).0;
                    let x = shape[c + 2].run(x, cab_lo, 1.2).2;
                    v[c] += (x * 1.15 - v[c]) * s.amp;
                }
            }
            if !self.emit(o, [v[0] * side[0] * loud, v[1] * side[1] * loud], dt) {
                return;
            }
        }
        r.shape = shape;
    }

    /// Mixes the waves measured around a key into the voice's own two: soft and loud.
    fn blend(&mut self, r: &mut Ring, bank: &[Reed], key: f32) {
        let (lo, hi, t) = around(bank, key, |b| b.key);
        let (a, b) = (&bank[lo], &bank[hi]);
        for l in 0..2 {
            let to = &mut self.string[l * (WAVE + 1)..][..WAVE + 1];
            for (i, o) in to.iter_mut().take(WAVE).enumerate() {
                *o = a.wave[l][i] + (b.wave[l][i] - a.wave[l][i]) * t;
            }
            to[WAVE] = to[0];
            for n in 0..12 {
                r.breath[l][n] = a.noise[l][n] + (b.noise[l][n] - a.noise[l][n]) * t;
                r.onset[l][n] = a.onset[l][n] + (b.onset[l][n] - a.onset[l][n]) * t;
            }
        }
        r.starts = std::array::from_fn(|i| a.starts[i] + (b.starts[i] - a.starts[i]) * t);
        r.base = key;
    }

    pub(super) fn held_note(&mut self, r: &mut Ring, out: &mut [[f32; 2]], s: &Held, key: f32, play: &Play) {
        let Some(bank) = s.body.ready().filter(|_| self.string.len() > 2 * WAVE + 2) else {
            self.active = false;
            return;
        };
        let (dt, len) = (1.0 / play.rate, out.len());
        let step = dt * len as f32;
        let key = key + s.tune;
        let count = (s.players.round() as usize).clamp(1, PLAYERS);
        if self.fresh || (key - r.base).abs() > 0.7 {
            self.blend(r, bank, key);
        }
        if self.fresh {
            let many = count > 1;
            r.noise = Noise::default();
            r.noise.tune(1.0, play.rate);
            r.shape = Default::default();
            for (i, p) in r.players.iter_mut().enumerate() {
                let mut x = || self.rng.next();
                let t = if many { i as f32 / (count - 1) as f32 * 2.0 - 1.0 } else { 0.0 };
                *p = Player {
                    at: if many { x() * 0.5 + 0.5 } else { 0.0 },
                    below: x() * 0.5 + 0.5,
                    // The first sits in the middle, the others further and further out.
                    tune: if many { (x() * 0.5 + t * 0.7).clamp(-1.0, 1.0) } else { 0.0 },
                    pan: [t, 0.0],
                    late: if many { (x() * 0.5 + 0.5) * 0.045 } else { 0.0 },
                    vib: x() * 0.5 + 0.5,
                    pace: 1.0 + if many { x() * 0.12 } else { 0.0 },
                    drift: [x() * 0.5, x() * 0.5],
                    trem: x() * 0.5 + 0.5,
                };
            }
            self.env = 0.0;
        }
        let t = self.time;
        for _ in 0..len {
            self.tick_gate(play.ticks);
        }
        let mut d = self.vel + (s.dynamics - 0.5) * 1.6;
        if s.swell > 0.0 {
            d *= 0.12 + 0.88 * (t / s.swell).min(1.0);
        }
        d = d.clamp(0.0, 1.0);
        let punch = s.accent * (-t / 0.1).exp();
        let bright = (d + punch * 0.5).min(1.0);
        let vib_in = ((t - s.vib_delay) / 0.4).clamp(0.0, 1.0);
        let depth = s.vibrato / 1200.0 * vib_in * vib_in * (3.0 - 2.0 * vib_in);
        let slide = if s.scoop != 0.0 { -s.scoop / 12.0 * (-t / (s.scoop_time * 0.4)).exp() } else { 0.0 };
        self.lfo = (self.lfo + 27.0 * step).fract();
        let growl = s.growl * ((self.lfo * TAU).sin() * 0.7 + self.rng.next() * 0.5);
        let hz = key_hz(key) * dt;
        // Each slice moves every player a little.
        let mut speed = [0.0f32; PLAYERS];
        let mut loud = [[0.0f32; 2]; PLAYERS];
        let mut mix = [0.0f32; PLAYERS];
        let share = 1.0 / (count as f32).sqrt();
        for (i, p) in r.players.iter_mut().enumerate().take(count) {
            p.vib = (p.vib + s.vib_rate * p.pace * step).fract();
            p.trem = (p.trem + s.trem_rate * p.pace * step).fract();
            for (n, d) in p.drift.iter_mut().enumerate() {
                // Wanders about three times a second.
                *d += (self.rng.next() * [14.0, 10.0][n] - *d) * (step * 12.0).min(1.0);
            }
            let w = (p.vib * TAU).sin();
            let oct = slide
                + depth * w
                + (p.tune * s.spread + p.drift[0].clamp(-3.0, 3.0) * 1.6 * s.human) / 1200.0
                + growl * 0.02;
            speed[i] = (hz * oct.exp2()).min(0.45);
            let shake = if s.tremolo > 0.0 { 1.0 - s.tremolo * (0.5 + 0.5 * (p.trem * TAU).cos()) } else { 1.0 };
            let up = ((t - p.late) / 0.004).clamp(0.0, 1.0);
            let v =
                share * up * shake * (1.0 + p.drift[1].clamp(-3.0, 3.0) * 0.035 * s.human) * (1.0 - 0.5 * growl.abs());
            let pan = p.pan[0] * s.width * 0.8;
            loud[i] = [v * (1.0 - pan.max(0.0)), v * (1.0 + pan.min(0.0))];
            // Vibrato also moves the colour, as the resonances of the body stay where they are.
            mix[i] = (bright + depth * 12.0 * 0.5 * w).clamp(0.0, 1.0);
        }
        let mut y = [[0.0f32; 2]; SLICE];
        let y = &mut y[..len];
        let (soft, hard) = self.string[..2 * (WAVE + 1)].split_at(WAVE + 1);
        let read = |w: &[f32], at: f32| {
            let x = at * WAVE as f32;
            let i = (x as usize).min(WAVE - 1);
            w[i] + (w[i + 1] - w[i]) * (x - i as f32)
        };
        for i in 0..count {
            let p = &mut r.players[i];
            let (m, l) = (mix[i], loud[i]);
            for o in y.iter_mut() {
                let mut v = read(soft, p.at) * (1.0 - m) + read(hard, p.at) * m;
                p.at += speed[i];
                p.at -= p.at.floor();
                if s.octave > 0.0 {
                    v += (read(soft, p.below) * (1.0 - m) + read(hard, p.below) * m) * s.octave;
                    p.below += speed[i] * 0.5;
                    p.below -= p.below.floor();
                }
                o[0] += v * l[0];
                o[1] += v * l[1];
            }
        }
        // The high overtones of most instruments come in last.
        let start = r.starts.map(|v| v * s.attack);
        let open = if start[2] > start[0] * 1.05 { (t / start[2]).min(1.0) } else { 1.0 };
        if open < 1.0 {
            let f0 = key_hz(key);
            let g = svf_g(f0 * 3.0 * (20000.0 / (f0 * 3.0)).max(1.0).powf(open), play.rate);
            for y in y.iter_mut() {
                for c in 0..2 {
                    y[c] = r.shape[c].run(y[c], g, 1.4).0;
                }
            }
        }
        let rate_in = dt / (start[0] / 1.8).max(0.0015);
        let fall = (-dt / (s.release * self.feel.release * 0.35)).exp();
        let chiff = s.chiff * (-t / (0.05 * s.attack.sqrt())).exp();
        let level = self.env;
        let hiss: [f32; 12] = std::array::from_fn(|b| {
            let steady = r.breath[0][b] + (r.breath[1][b] - r.breath[0][b]) * bright;
            let first = r.onset[0][b] + (r.onset[1][b] - r.onset[0][b]) * bright;
            let more = (first - steady).clamp(0.0, steady * 6.0) + steady * 0.3;
            steady * s.breath * level + more * chiff * if self.released { level } else { (t / 0.004).min(1.0) }
        });
        r.noise.run(y, &hiss, 0.4 * s.width * (count > 1) as u8 as f32, &mut self.rng);
        let amp = (0.1 + 0.9 * d.powf(1.3)) * (1.0 + punch * 1.2) * s.level * 0.55;
        let g = svf_g(1200.0, play.rate);
        let lean = (s.tone - 0.5) * 3.6;
        let (low, high) = ((-lean * 0.45).exp2(), (lean * 1.1).exp2());
        for (o, y) in out.iter_mut().zip(y) {
            if self.released {
                self.env *= fall;
                if self.env < 1e-4 {
                    self.active = false;
                    return;
                }
            } else {
                self.env += (1.0 - self.env) * rate_in;
            }
            self.time += dt;
            let mut v = *y;
            if lean != 0.0 {
                for c in 0..2 {
                    // One gentle slope: what is under the corner and what is over it.
                    let x = &mut self.last[c];
                    *x += (v[c] - *x) * (g / (1.0 + g));
                    v[c] = *x * low + (v[c] - *x) * high;
                }
            }
            // The noise already follows the level.
            let v = v.map(|x| saturate(x * self.env.max(1e-3), s.drive) * amp);
            if !self.emit(o, v, dt) {
                return;
            }
        }
    }

    pub(super) fn organ(&mut self, out: &mut [[f32; 2]], s: &Organ, key: f32, play: &Play) {
        const RATIO: [f32; 9] = [0.5, 1.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0];
        let dt = 1.0 / play.rate;
        let step = dt * out.len() as f32;
        let adsr = Adsr::new(dt, s.attack, 1.0, 1.0, s.release * self.feel.release);
        if self.fresh {
            for p in &mut self.ph {
                *p = self.rng.next() * 0.5 + 0.5;
            }
            // The speaker is already turning.
            self.pa = 0.25;
            self.pitch = self.goal;
        }
        let turns = if s.fast { s.fast_rate } else { s.slow_rate };
        self.pa = (self.pa + turns * step).fract();
        self.lfo = (self.lfo + 6.9 * step).fract();
        let (sn, cs) = (self.pa * TAU).sin_cos();
        // The horn comes nearer and goes away: pitch, level and brightness all move.
        let bend = s.rotor * sn * 0.0011 * turns.min(8.0) + s.vibrato * 0.006 * (self.lfo * TAU).sin();
        let hz = key_hz(key) * dt * (1.0 + bend);
        let bars = s.bars();
        let mut level = [0.0f32; 9];
        let mut speed = [0.0f32; 9];
        for i in 0..9 {
            // Real organs run out of wheels at the top and use lower ones again.
            speed[i] = hz * RATIO[i];
            while speed[i] > 6500.0 * dt {
                speed[i] *= 0.5;
            }
            level[i] = if bars[i] > 0.0 { db((bars[i] - 8.0) * 3.0) * bars[i].min(1.0) } else { 0.0 };
        }
        let sum: f32 = level.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.6);
        let ping = hz * if s.third { 3.0 } else { 2.0 };
        let mut hit = s.percussion * 1.1 * (-self.time / (s.perc_decay * 0.4)).exp();
        let fade = (-dt / (s.perc_decay * 0.4)).exp();
        let near = s.rotor * if s.fast { 0.42 } else { 0.3 };
        let side = [1.0 - near * (0.5 + 0.5 * cs), 1.0 - near * (0.5 - 0.5 * cs)];
        let g = svf_g(700.0 * 2f32.powf(4.6 * s.tone), play.rate);
        let click = svf_g(2600.0, play.rate);
        for o in out {
            let before = self.released;
            if !self.envelope(&adsr, play.ticks) {
                return;
            }
            if self.released && !before {
                self.last[1] = 0.6;
            } else if self.time == 0.0 {
                self.last[1] = 1.0;
            }
            let mut y = 0.0;
            for i in 0..9 {
                if level[i] > 0.0 {
                    y += (self.ph[i] * TAU).sin() * level[i];
                    self.ph[i] = (self.ph[i] + speed[i]).fract();
                }
            }
            y /= sum;
            y += (self.ph[9] * TAU).sin() * hit;
            self.ph[9] = (self.ph[9] + ping).fract();
            hit *= fade;
            self.time += dt;
            y *= self.env;
            y += self.filt[1].run(self.rng.next(), click, 1.0).1 * self.last[1] * s.click * 0.5;
            self.last[1] *= 1.0 - dt / 0.0025;
            y = self.filt[0].run(saturate(y * 0.7, s.drive), g, 1.3).0 * self.vel.sqrt() * 0.2 * s.level;
            if !self.emit(o, [y * side[0], y * side[1]], dt) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sounds::Settings;

    fn play(ins: &Instrument, key: u8, vel: f32, secs: f32, rate: f32) -> Vec<[f32; 2]> {
        let mut v = Voice::ready();
        v.start(0, key, vel, (secs * 0.6 * rate) as f64, 0, 7);
        let mut out = vec![[0.0; 2]; (secs * rate) as usize];
        for part in out.chunks_mut(300) {
            if v.active {
                v.render(part, &Play { ins, sample: None, rate, ticks: 1.0, pitch: 0.0 });
            }
        }
        out
    }

    /// Turns one knob at a time as far as it goes, at the ends of the keyboard and at odd sample rates.
    #[test]
    fn no_setting_breaks_the_sound() {
        fn all<S: Settings>(s: S, wrap: fn(S) -> Instrument) {
            let names: Vec<String> = S::describe().as_object().unwrap().keys().cloned().collect();
            for n in &names {
                for top in [false, true] {
                    let mut s = s.clone();
                    let Some((v, r)) = s.knob(n) else { continue };
                    *v = if top { r.hi } else { r.lo };
                    let i = wrap(s);
                    for (key, rate) in [(0, 44100.0), (60, 96000.0), (127, 48000.0)] {
                        let y = play(&i, key, 1.0, 0.12, rate);
                        let peak = y.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs()));
                        assert!(y.iter().flatten().all(|v| v.is_finite()) && peak < 12.0, "{n} {top} {key}: {peak}");
                    }
                }
            }
        }
        for b in ["grand", "rock_crash", "steel"] {
            all(Struck { body: Body::new(b).unwrap(), ..Struck::default() }, Instrument::Struck);
        }
        for b in ["violins", "flute", "choir"] {
            let body = Breath::new(b).unwrap();
            body.prepare();
            all(Held { body, ..Held::default() }, Instrument::Held);
        }
        all(Organ::default(), Instrument::Organ);
    }

    /// The strongest pitch near a key, from how often a filtered note crosses zero, is the key's own.
    #[test]
    fn instruments_are_in_tune() {
        let mut held = Held { body: Breath::new("violins").unwrap(), vibrato: 0.0, human: 0.0, ..Held::default() };
        held.body.prepare();
        let check = |i: &Instrument, what: &str| {
            for key in [57u8, 69] {
                let rate = 48000.0;
                let y = play(i, key, 0.8, 1.5, rate);
                let power = |cents: f32| {
                    let w = TAU * key_hz(key as f32 + cents / 100.0) / rate;
                    let (mut a, mut b) = (0.0f64, 0.0f64);
                    for (n, v) in y[4800..40000].iter().enumerate() {
                        let win = (std::f64::consts::PI * n as f64 / 35200.0).sin();
                        let p = w as f64 * n as f64;
                        a += v[0] as f64 * win * p.cos();
                        b += v[0] as f64 * win * p.sin();
                    }
                    a * a + b * b
                };
                let best: i32 =
                    (-60..=60).step_by(3).max_by(|a, b| power(*a as f32).total_cmp(&power(*b as f32))).unwrap();
                assert!(best.abs() <= 9, "{what} at {key} is {best} cents off");
            }
        };
        check(&Instrument::Held(held.clone()), "violins");
        for b in ["flute", "choir", "alto_sax"] {
            held.body = Breath::new(b).unwrap();
            held.body.prepare();
            check(&Instrument::Held(held.clone()), b);
        }
        for b in ["grand", "steel", "rhodes", "vibes", "nylon", "harp"] {
            check(&Instrument::Struck(Struck { body: Body::new(b).unwrap(), ..Struck::default() }), b);
        }
        check(&Instrument::Organ(Organ { bar_16: 0.0, bar_5: 0.0, rotor: 0.0, ..Organ::default() }), "organ");
    }
}
