//! Voices and effects. Nothing here allocates after construction.

use crate::model::*;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

pub fn db(x: f32) -> f32 {
    10f32.powf(x / 20.0)
}
pub fn key_hz(key: f32) -> f32 {
    440.0 * 2f32.powf((key - 69.0) / 12.0)
}

pub struct Sample {
    pub rate: f32,
    pub frames: Vec<[f32; 2]>,
}

impl Sample {
    /// Loudest point of a stretch, for drawing. Looks at a few dozen frames, so long files stay quick.
    pub fn peak(&self, from: usize, n: usize) -> f32 {
        let part = self.frames.get(from..(from + n).min(self.frames.len())).unwrap_or(&[]);
        part.iter().step_by((n / 32).max(1)).fold(0.0, |m, f| m.max(f[0].abs()).max(f[1].abs()))
    }

    /// The sound between two frames, by Catmull-Rom interpolation. Silent outside the file.
    pub fn at(&self, pos: f64) -> [f32; 2] {
        let i = pos.floor();
        let f = (pos - i) as f32;
        let get =
            |j: i64| usize::try_from(i as i64 + j).ok().and_then(|j| self.frames.get(j)).copied().unwrap_or([0.0; 2]);
        if f == 0.0 {
            return get(0);
        }
        let (a, b, c, d) = (get(-1), get(0), get(1), get(2));
        std::array::from_fn(|n| {
            let c1 = 0.5 * (c[n] - a[n]);
            let c2 = a[n] - 2.5 * b[n] + 2.0 * c[n] - 0.5 * d[n];
            let c3 = 0.5 * (d[n] - a[n]) + 1.5 * (b[n] - c[n]);
            ((c3 * f + c2) * f + c1) * f + b[n]
        })
    }
}

#[derive(Clone, Copy)]
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Smooths the jump in saw and square waves so they do not alias badly.
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}
fn osc(w: Wave, t: f32, dt: f32) -> f32 {
    match w {
        Wave::Sine => (t * TAU).sin(),
        Wave::Triangle => 1.0 - 4.0 * (t - 0.5).abs(),
        Wave::Saw => 2.0 * t - 1.0 - blep(t, dt),
        Wave::Square => {
            let s = if t < 0.5 { 1.0 } else { -1.0 };
            s + blep(t, dt) - blep((t + 0.5).fract(), dt)
        }
    }
}

/// State variable filter (Zavalishin / Simper form); stays stable while the cutoff moves.
#[derive(Clone, Copy, Default)]
struct Svf {
    a: f32,
    b: f32,
}
impl Svf {
    /// Returns (low, band, high).
    fn run(&mut self, x: f32, g: f32, k: f32) -> (f32, f32, f32) {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let v3 = x - self.b;
        let v1 = a1 * (self.a + g * v3);
        let v2 = self.b + g * v1;
        self.a = 2.0 * v1 - self.a;
        self.b = 2.0 * v2 - self.b;
        (v2, v1, x - k * v1 - v2)
    }
}
fn svf_g(hz: f32, rate: f32) -> f32 {
    (PI * hz.clamp(20.0, rate * 0.45) / rate).tan()
}

/// One sounding note.
#[derive(Clone)]
pub struct Voice {
    pub active: bool,
    pub channel: usize,
    pub key: u8,
    pub live: bool,
    /// Order of birth, for stealing the oldest.
    pub age: u64,
    vel: f32,
    delay: usize,
    gate: f64, // ticks left until note-off
    released: bool,
    time: f32,
    env: f32,
    attacking: bool,
    pa: f32,
    pb: f32,
    filt: Svf,
    filt2: Svf,
    rng: Rng,
    pos: f64,
    /// Fades a voice that was cut, so it does not click.
    kill: Option<f32>,
    /// For plugin channels: the note as the plugin knows it, once it has been told.
    pub note: Option<vst3_host::NoteId>,
}

impl Voice {
    pub fn idle() -> Self {
        Voice {
            active: false,
            channel: 0,
            key: 0,
            live: false,
            age: 0,
            vel: 0.0,
            delay: 0,
            gate: 0.0,
            released: false,
            time: 0.0,
            env: 0.0,
            attacking: true,
            pa: 0.0,
            pb: 0.0,
            filt: Svf::default(),
            filt2: Svf::default(),
            rng: Rng(0x1234_5678),
            pos: 0.0,
            kill: None,
            note: None,
        }
    }
    /// `gate` is in ticks; use infinity for live notes.
    pub fn start(&mut self, channel: usize, key: u8, vel: f32, gate: f64, delay: usize, age: u64) {
        *self = Voice {
            active: true,
            channel,
            key,
            vel,
            gate,
            delay,
            live: gate.is_infinite(),
            age,
            rng: Rng(0x9E37_79B9 ^ (age as u32).wrapping_mul(2_654_435_761) | 1),
            ..Voice::idle()
        };
    }
    pub fn release(&mut self) {
        self.gate = 0.0;
    }
    pub fn kill(&mut self) {
        self.kill.get_or_insert(1.0);
    }

    /// Plays this note on a plugin for the next `frames` frames instead of rendering it here.
    pub fn drive(&mut self, p: &mut vst3_host::Plugin, frames: usize, ticks: f64) {
        let at = self.delay.min(frames - 1);
        self.delay = 0;
        if self.note.is_none() {
            let vel = (self.vel * 127.0).round().clamp(1.0, 127.0) as u8;
            match p.note_on_at(vst3_host::midi::MidiChannel::Ch1, self.key, vel, at as i32) {
                Ok(id) => self.note = Some(id),
                Err(_) => {
                    self.active = false;
                    return;
                }
            }
        }
        let left = (self.gate / ticks).max(0.0);
        self.gate -= (frames - at) as f64 * ticks;
        if self.gate <= 0.0 || self.kill.is_some() {
            if let Some(id) = self.note {
                let _ = p.note_off_at(id, (at + left as usize).min(frames - 1) as i32);
            }
            self.active = false;
        }
    }

    /// Adds this voice to `out`. Gains must already include the channel volume and pan.
    pub fn render(
        &mut self,
        out: &mut [[f32; 2]],
        ins: &Instrument,
        sample: Option<&Arc<Sample>>,
        rate: f32,
        ticks: f64,
    ) {
        let skip = self.delay.min(out.len());
        self.delay -= skip;
        let dt = 1.0 / rate;
        match ins {
            Instrument::Synth(s) => {
                let hz_a = key_hz(self.key as f32 - s.detune / 200.0);
                let hz_b = key_hz(self.key as f32 + s.semi_b + s.detune / 200.0);
                let (da, db_) = ((hz_a * dt).min(0.49), (hz_b * dt).min(0.49));
                let k = 2.0 - 1.9 * s.resonance;
                let atk = dt / s.attack;
                let dec = (-dt / (s.decay * 0.35)).exp();
                let rel = (-dt / (s.release * 0.35)).exp();
                let mut g = 0.0;
                for (i, o) in out[skip..].iter_mut().enumerate() {
                    self.tick_gate(ticks);
                    if self.released {
                        self.env *= rel;
                        if self.env < 1e-4 {
                            self.active = false;
                            return;
                        }
                    } else if self.attacking {
                        self.env += atk;
                        if self.env >= 1.0 {
                            self.env = 1.0;
                            self.attacking = false;
                        }
                    } else {
                        self.env = s.sustain + (self.env - s.sustain) * dec;
                    }
                    if i % 16 == 0 {
                        let e = (-self.time / (s.env_decay * 0.5)).exp();
                        g = svf_g(s.cutoff * 2f32.powf(s.env_amount * e), rate);
                    }
                    let mut x = osc(s.wave_a, self.pa, da) * (1.0 - s.mix) + osc(s.wave_b, self.pb, db_) * s.mix;
                    x += self.rng.next() * s.noise;
                    self.pa = (self.pa + da).fract();
                    self.pb = (self.pb + db_).fract();
                    self.time += dt;
                    let y = self.filt.run(x, g, k).0 * self.env * self.vel * 0.5;
                    if !self.emit(o, [y, y], dt) {
                        return;
                    }
                }
            }
            Instrument::Drum(d) => {
                let tune = 2f32.powf((d.tune + self.key as f32 - STEP_KEY as f32) / 12.0);
                let end = d.decay * 7.0 + 0.05;
                let g_hi = svf_g(
                    match d.kind {
                        DrumKind::Hat => (5000.0 + 5000.0 * d.tone) * tune,
                        DrumKind::Snare => (1200.0 + 3000.0 * d.tone) * tune,
                        _ => (800.0 + 1400.0 * d.tone) * tune,
                    },
                    rate,
                );
                for o in &mut out[skip..] {
                    let t = self.time;
                    self.time += dt;
                    if t > end {
                        self.active = false;
                        return;
                    }
                    let e = (-t / d.decay).exp();
                    let y = match d.kind {
                        DrumKind::Kick => {
                            let hz = (46.0 + 190.0 * (-t / 0.028).exp()) * tune;
                            self.pa = (self.pa + hz * dt).fract();
                            let click = self.rng.next() * (-t / 0.003).exp() * d.tone * 0.5;
                            ((self.pa * TAU).sin() * e * 1.6 + click).tanh()
                        }
                        DrumKind::Snare => {
                            let hz = (175.0 + 90.0 * (-t / 0.02).exp()) * tune;
                            self.pa = (self.pa + hz * dt).fract();
                            let body = (self.pa * TAU).sin() * (-t / (d.decay * 0.5)).exp();
                            let n = self.filt.run(self.rng.next(), g_hi, 1.2).2;
                            body * 0.6 * (1.2 - d.tone) + n * e * 0.6
                        }
                        DrumKind::Clap => {
                            // Three quick bursts, then the tail.
                            let burst = if t < 0.03 {
                                (-(t % 0.01) / 0.003).exp()
                            } else {
                                (-(t - 0.03) / (d.decay * 0.6)).exp()
                            };
                            self.filt.run(self.rng.next(), g_hi, 0.6).1 * burst * 1.3
                        }
                        DrumKind::Hat => {
                            let n = self.filt.run(self.rng.next(), g_hi, 0.9).2;
                            self.filt2.run(n, g_hi, 1.2).2 * e * 0.7
                        }
                    } * self.vel
                        * 0.8
                        * (t / 0.0005).min(1.0);
                    if !self.emit(o, [y, y], dt) {
                        return;
                    }
                }
            }
            Instrument::Plugin(_) => self.active = false,
            Instrument::Sampler(s) => {
                let Some(smp) = sample else {
                    self.active = false;
                    return;
                };
                let step = 2f64.powf((self.key as f64 - s.root as f64) / 12.0) * (smp.rate / rate) as f64;
                let rel = (-dt / (s.release * 0.35)).exp();
                self.env = 1.0f32.min(if self.time == 0.0 { 1.0 } else { self.env });
                for o in &mut out[skip..] {
                    self.tick_gate(ticks);
                    let i = self.pos as usize;
                    if i >= smp.frames.len() {
                        self.active = false;
                        return;
                    }
                    if self.released && !s.one_shot {
                        self.env *= rel;
                        if self.env < 1e-4 {
                            self.active = false;
                            return;
                        }
                    }
                    let amp = self.env * self.vel * if s.attack > 0.0 { (self.time / s.attack).min(1.0) } else { 1.0 };
                    let y = smp.at(self.pos).map(|x| x * amp);
                    self.pos += step;
                    self.time += dt;
                    if !self.emit(o, y, dt) {
                        return;
                    }
                }
            }
        }
    }

    fn tick_gate(&mut self, ticks: f64) {
        if self.gate <= 0.0 {
            self.released = true;
        } else {
            self.gate -= ticks;
        }
    }

    /// Returns false once a killed voice has faded out.
    fn emit(&mut self, o: &mut [f32; 2], y: [f32; 2], dt: f32) -> bool {
        let mut g = 1.0;
        if let Some(k) = &mut self.kill {
            *k -= dt / 0.005;
            if *k <= 0.0 {
                self.active = false;
                return false;
            }
            g = *k;
        }
        o[0] += y[0] * g;
        o[1] += y[1] * g;
        true
    }
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    c: [f32; 5],
    z: [[f32; 2]; 2],
}
impl Biquad {
    /// kind: 0 low shelf, 1 peak, 2 high shelf (RBJ cookbook).
    fn set(&mut self, kind: u8, hz: f32, gain: f32, rate: f32) {
        let a = 10f32.powf(gain / 40.0);
        let w = TAU * hz.min(rate * 0.45) / rate;
        let (sn, cs) = w.sin_cos();
        let q = if kind == 1 { 0.9 } else { 0.707 };
        let al = sn / (2.0 * q);
        let (b0, b1, b2, a0, a1, a2);
        if kind == 1 {
            (b0, b1, b2) = (1.0 + al * a, -2.0 * cs, 1.0 - al * a);
            (a0, a1, a2) = (1.0 + al / a, -2.0 * cs, 1.0 - al / a);
        } else {
            let s = if kind == 0 { 1.0 } else { -1.0 };
            let r = 2.0 * a.sqrt() * al;
            b0 = a * ((a + 1.0) - s * (a - 1.0) * cs + r);
            b1 = s * 2.0 * a * ((a - 1.0) - s * (a + 1.0) * cs);
            b2 = a * ((a + 1.0) - s * (a - 1.0) * cs - r);
            a0 = (a + 1.0) + s * (a - 1.0) * cs + r;
            a1 = -s * 2.0 * ((a - 1.0) + s * (a + 1.0) * cs);
            a2 = (a + 1.0) + s * (a - 1.0) * cs - r;
        }
        self.c = [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0];
    }
    fn run(&mut self, x: f32, ch: usize) -> f32 {
        let [b0, b1, b2, a1, a2] = self.c;
        let z = &mut self.z[ch];
        let y = b0 * x + z[0];
        z[0] = b1 * x - a1 * y + z[1];
        z[1] = b2 * x - a2 * y;
        y
    }
}

struct Comb {
    buf: Vec<f32>,
    i: usize,
    lp: f32,
}
impl Comb {
    fn run(&mut self, x: f32, fb: f32, damp: f32) -> f32 {
        let y = self.buf[self.i];
        // The tiny offset keeps the decaying tail out of slow denormal numbers.
        self.lp = y * (1.0 - damp) + self.lp * damp + 1e-20;
        self.buf[self.i] = x + self.lp * fb;
        self.i = (self.i + 1) % self.buf.len();
        y
    }
    fn allpass(&mut self, x: f32) -> f32 {
        let y = self.buf[self.i];
        self.buf[self.i] = x + y * 0.5 + 1e-20;
        self.i = (self.i + 1) % self.buf.len();
        y - x
    }
}

pub struct FxState {
    eq: [Biquad; 3],
    env: f32,
    delay: Vec<[f32; 2]>,
    di: usize,
    dlen: f32,
    combs: [Vec<Comb>; 2],
    aps: [Vec<Comb>; 2],
}

impl FxState {
    pub fn new(rate: f32) -> Self {
        let mk = |lens: &[usize], spread: usize| -> Vec<Comb> {
            lens.iter()
                .map(|l| Comb { buf: vec![0.0; ((l + spread) as f32 * rate / 44100.0) as usize + 1], i: 0, lp: 0.0 })
                .collect()
        };
        const C: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
        const A: [usize; 4] = [556, 441, 341, 225];
        Self {
            eq: Default::default(),
            env: 0.0,
            delay: vec![[0.0; 2]; (rate * 4.0) as usize],
            di: 0,
            dlen: 0.0,
            combs: [mk(&C, 0), mk(&C, 23)],
            aps: [mk(&A, 0), mk(&A, 23)],
        }
    }

    pub fn clear(&mut self) {
        self.delay.fill([0.0; 2]);
        for c in self.combs.iter_mut().chain(&mut self.aps).flatten() {
            c.buf.fill(0.0);
            c.lp = 0.0;
        }
        for e in &mut self.eq {
            e.z = [[0.0; 2]; 2];
        }
        self.env = 0.0;
    }

    pub fn run(&mut self, buf: &mut [[f32; 2]], fx: &Fx, rate: f32, bpm: f32) {
        if fx.drive_on {
            let g = db(fx.drive);
            let norm = 1.0 / g.powf(0.6);
            for s in buf.iter_mut().flatten() {
                *s = (*s * g).tanh() * norm;
            }
        }
        if fx.eq_on {
            self.eq[0].set(0, 150.0, fx.low, rate);
            self.eq[1].set(1, fx.mid_freq, fx.mid, rate);
            self.eq[2].set(2, 5000.0, fx.high, rate);
            for f in buf.iter_mut() {
                for ch in 0..2 {
                    for e in &mut self.eq {
                        f[ch] = e.run(f[ch], ch);
                    }
                }
            }
        }
        if fx.comp_on {
            let atk = (-1.0 / (0.005 * rate)).exp();
            let rel = (-1.0 / (0.12 * rate)).exp();
            let thr = db(fx.threshold);
            let slope = 1.0 / fx.ratio - 1.0;
            let makeup = db(fx.makeup);
            for f in buf.iter_mut() {
                let p = f[0].abs().max(f[1].abs());
                let c = if p > self.env { atk } else { rel };
                self.env = p + (self.env - p) * c;
                let g = if self.env > thr { (self.env / thr).powf(slope) } else { 1.0 } * makeup;
                f[0] *= g;
                f[1] *= g;
            }
        }
        if fx.delay_on {
            let n = self.delay.len();
            let want = (fx.delay_steps * 15.0 / bpm * rate).clamp(1.0, (n - 2) as f32);
            if self.dlen == 0.0 {
                self.dlen = want;
            }
            for f in buf.iter_mut() {
                self.dlen += (want - self.dlen) * 0.0005;
                let whole = self.dlen as usize;
                let fr = self.dlen - whole as f32;
                let a = self.delay[(self.di + n - whole) % n];
                let b = self.delay[(self.di + n - whole - 1) % n];
                let y = [a[0] + (b[0] - a[0]) * fr, a[1] + (b[1] - a[1]) * fr];
                // Crossed feedback bounces the echoes between left and right.
                self.delay[self.di] =
                    [f[0] * 1.2 + y[1] * fx.feedback + 1e-20, f[1] * 0.4 + y[0] * fx.feedback + 1e-20];
                self.di = (self.di + 1) % n;
                f[0] += y[0] * fx.delay_mix;
                f[1] += y[1] * fx.delay_mix;
            }
        }
        if fx.reverb_on {
            let fb = 0.7 + 0.28 * fx.size;
            let damp = fx.damp * 0.6;
            for f in buf.iter_mut() {
                let x = (f[0] + f[1]) * 0.03;
                for ch in 0..2 {
                    let mut y = 0.0;
                    for c in &mut self.combs[ch] {
                        y += c.run(x, fb, damp);
                    }
                    for a in &mut self.aps[ch] {
                        y = a.allpass(y);
                    }
                    f[ch] = f[ch] * (1.0 - fx.reverb_mix * 0.5) + y * fx.reverb_mix;
                }
            }
        }
    }
}

/// Keeps the master below 0 dBFS: instant attack, smooth recovery.
pub struct Limiter {
    g: f32,
}
impl Limiter {
    pub fn new() -> Self {
        Self { g: 1.0 }
    }
    pub fn run(&mut self, buf: &mut [[f32; 2]], rate: f32) {
        let up = 1.0 - (-1.0 / (0.15 * rate)).exp();
        for f in buf {
            self.g += (1.0 - self.g) * up;
            let p = f[0].abs().max(f[1].abs());
            if p * self.g > 0.98 {
                self.g = 0.98 / p;
            }
            for s in f {
                *s = if s.is_finite() { (*s * self.g).clamp(-1.0, 1.0) } else { 0.0 };
            }
        }
    }
}
