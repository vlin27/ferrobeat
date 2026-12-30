//! The sound of Distortion. Nothing here allocates after construction.
//!
//! Whatever bends the wave makes new overtones, and those above half the sample rate would fold back as false
//! tones. So all of it runs at up to eight times the rate, and is brought back at the end.

use super::bass::{distort, soft};
use super::eqfilter::{Cell, Section, Strip, Twice, level, toward, warp};
use super::moves::Mover;
use super::*;
use crate::bass::Character;
use crate::distortion::{
    Amp, AmpKind, Bands, Bent, Box_, Damage, Dirt, DirtSound, Distortion, Heard, PEDALS, Pair, Pedal, Place, Quality, SLIDERS, STAGES,
    Speaker, Stage, Steps, Stomp, Way,
};
use crate::eqfilter::{CurveBand, CurveKind, Side, Slope};
use crate::moves::{Drawn, nudge};
use crate::parts::Parts;

/// How late the sound is for each quality, in frames.
pub const LATE: [usize; 4] = [0, 31, 47, 55];
/// The most frames in one go, at the highest rate.
const MOST: usize = SLICE * 8;
pub(super) type Pair2 = [f64; 2];

pub(super) fn band(kind: CurveKind, slope: Slope, freq: f32, gain: f32, q: f32) -> CurveBand {
    CurveBand { on: true, kind, slope, side: Side::Both, freq, gain, q }
}
pub(super) fn low_cut(hz: f32, slope: Slope) -> CurveBand {
    CurveBand { on: hz > 20.0, ..band(CurveKind::LowCut, slope, hz, 0.0, 0.7071) }
}
pub(super) fn high_cut(hz: f32, slope: Slope) -> CurveBand {
    CurveBand { on: hz < 20000.0, ..band(CurveKind::HighCut, slope, hz, 0.0, 0.7071) }
}
fn bell(hz: f32, gain: f32, q: f32) -> CurveBand {
    band(CurveKind::Bell, Slope::S12, hz, gain, q)
}
pub(super) fn shelf(kind: CurveKind, hz: f32, gain: f32) -> CurveBand {
    band(kind, Slope::S12, hz, gain, 0.7071)
}
/// How much a simple filter at `hz` moves in one frame.
pub(super) fn pole(hz: f64, rate: f64) -> f64 {
    1.0 - (-std::f64::consts::TAU * hz / rate).exp()
}

/// The drawn curve, ready to look up: from the full lower half of the wave to the full upper one.
pub struct Table {
    made: Option<Bent>,
    v: Vec<f64>,
}
const HALF: usize = 1024;
impl Table {
    pub fn new() -> Table {
        Table { made: None, v: vec![0.0; HALF * 2 + 1] }
    }
    pub fn make(&mut self, b: &Bent) {
        // Comparing first, because copying a curve would allocate.
        if self.made.as_ref().is_some_and(|m| m == b) {
            return;
        }
        let half = |d: &Drawn, i: usize| d.height(i as f32 / HALF as f32) as f64;
        let mut raw = [0.0f64; HALF * 2 + 1];
        for i in 1..=HALF {
            raw[HALF + i] = half(&b.up, i);
            raw[HALF - i] = -half(b.down.as_ref().unwrap_or(&b.up), i);
        }
        let far = (b.smooth * 0.2 * HALF as f32) as usize;
        if far > 0 {
            let mut sums = [0.0f64; HALF * 2 + 2];
            for i in 0..raw.len() {
                sums[i + 1] = sums[i] + raw[i];
            }
            for (i, v) in raw.iter_mut().enumerate() {
                // As far on both sides, so that straight lines and the ends stay where they are.
                let w = far.min(i).min(HALF * 2 - i);
                *v = (sums[i + w + 1] - sums[i - w]) / (2 * w + 1) as f64;
            }
        }
        self.v.copy_from_slice(&raw);
        self.keep(b);
    }
    fn keep(&mut self, b: &Bent) {
        match &mut self.made {
            Some(m) => {
                let copy = |to: &mut Drawn, from: &Drawn| {
                    to.dots.clear();
                    to.dots.extend_from_slice(&from.dots);
                };
                copy(&mut m.up, &b.up);
                match (&mut m.down, &b.down) {
                    (Some(to), Some(from)) => copy(to, from),
                    (to, from) => to.clone_from(from),
                }
                m.smooth = b.smooth;
            }
            None => self.made = Some(b.clone()),
        }
    }
    pub fn at(&self, u: f64) -> f64 {
        let x = (u.clamp(-1.0, 1.0) + 1.0) * HALF as f64;
        let i = (x as usize).min(HALF * 2 - 1);
        self.v[i] + (self.v[i + 1] - self.v[i]) * (x - i as f64)
    }
}

/// The plain shape of each kind. All but the octave leave quiet sound as it is, and none goes far over 1.
pub fn plain(kind: Dirt, u: f64, table: &Table) -> f64 {
    match kind {
        Dirt::Soft => u / (1.0 + u * u).sqrt(),
        Dirt::Hard => u.clamp(-1.0, 1.0),
        // The lower half gives way sooner, and the slope in the middle is 1.
        Dirt::Valve => {
            const B: f64 = 0.35;
            let (t, b) = ((u * 0.8 + B).tanh(), B.tanh());
            (t - b) / (1.0 - b * b) / 0.8
        }
        Dirt::Tape => u.tanh(),
        Dirt::Diode => u / (1.0 + u.abs()),
        Dirt::Fuzz => (u * (1.0 + 2.0 * u.abs())).clamp(-1.0, 0.75),
        Dirt::Fold => {
            let x = (u + 1.0).rem_euclid(4.0);
            1.0 - (x - 2.0).abs()
        }
        Dirt::Sine => u.sin(),
        Dirt::Rectify => u.abs() / (1.0 + u * u).sqrt(),
        Dirt::Drawn => table.at(u),
    }
}
/// What a stage makes of a slow wave, for drawing it: without what it remembers of the sound before.
pub fn picture(s: &Stage, x: f64, table: &Table) -> f64 {
    let ready = ready(s);
    let (g, top) = (gain(s), db(s.threshold) as f64);
    let u = x * g / top;
    let y = plain(s.kind, u + s.bias as f64, table) - plain(s.kind, s.bias as f64, table);
    (x + (y * top - x) * ready * s.mix as f64) * level(s.level)
}
fn gain(s: &Stage) -> f64 {
    db(s.drive + if s.boost { 40.0 } else { 0.0 }) as f64
}
/// Comes in over the first 6 dB, so that none is really none.
fn ready(s: &Stage) -> f64 {
    if s.kind == Dirt::Drawn || s.boost { 1.0 } else { (s.drive as f64 / 6.0).min(1.0) }
}

#[derive(Clone, Copy, Default)]
struct Bender {
    on: bool,
    /// Push, blend, volume and offset, as they move.
    vol: [f64; 4],
    /// How loud the sound was, for what gives way.
    env: f64,
    tape: Pair2,
    warm: Pair2,
    pre: Pair2,
    post: Pair2,
    power: [f64; 2],
    tone: Strip,
}
impl Bender {
    fn run(&mut self, x: &mut [Pair2], s: &Stage, table: &Table, rate: f64, by: f64) {
        let n = x.len() as f64;
        let top = db(s.threshold) as f64;
        let want = [gain(s) / top, ready(s) * s.mix as f64, level(s.level), s.bias as f64];
        if !self.on {
            *self = Bender { on: true, vol: want, ..Bender::default() };
        }
        let to: [f64; 4] = std::array::from_fn(|i| toward(self.vol[i], want[i], n / rate));
        let grow: [f64; 4] = std::array::from_fn(|i| (to[i] - self.vol[i]) / n);
        if want[1] == 0.0 && self.vol[1] == 0.0 {
            for v in x.iter_mut() {
                self.vol[2] += grow[2];
                *v = v.map(|v| v * self.vol[2]);
            }
        } else {
            let c = s.character;
            let (up, down) = (pole(1.0 / (std::f64::consts::TAU * 0.008), rate), pole(1.0 / (std::f64::consts::TAU * 0.16), rate));
            let lag = 1.0 - (-1.0 / (0.1 * rate)).exp();
            let edge = pole(1500.0, rate);
            let dull = pole(7500.0, rate);
            const BITE: f64 = 1.3;
            for v in x.iter_mut() {
                for i in 0..4 {
                    self.vol[i] += grow[i];
                }
                let [push, blend, loud, off] = self.vol;
                let u = v.map(|v| v * push);
                let one = |u: f64, off: f64| plain(s.kind, u + off, table) - plain(s.kind, off, table);
                let mut y = match c {
                    Character::Clean => u.map(|u| one(u, off)),
                    Character::Warm => std::array::from_fn(|i| {
                        let y = one(u[i], off);
                        let y = y + 0.28 * y * y;
                        self.warm[i] += (y - self.warm[i]) * dull;
                        y + (self.warm[i] - y) * 0.6
                    }),
                    Character::Vintage => {
                        let now = u[0].abs().max(u[1].abs());
                        self.env += (now - self.env) * if now > self.env { up } else { down };
                        let sag = self.env / (1.0 + self.env);
                        u.map(|u| one(u * (1.0 - 0.45 * sag), off + 0.3 * sag))
                    }
                    Character::Aggressive => std::array::from_fn(|i| {
                        self.pre[i] += (u[i] - self.pre[i]) * edge;
                        let u = u[i] + BITE * (u[i] - self.pre[i]);
                        let y = one(u * (1.0 + 0.6 * u * u / (1.0 + u * u)), off);
                        // Exactly the other way round, so that quiet sound keeps its tone.
                        let k = BITE * (1.0 - edge);
                        let y = (y + k * self.post[i]) / (1.0 + k);
                        self.post[i] += (y - self.post[i]) * edge;
                        y
                    }),
                };
                if s.kind == Dirt::Tape {
                    // The louder, the duller.
                    for i in 0..2 {
                        let a = pole(16000.0 / (1.0 + 3.0 * y[i].abs() * (u[i].abs() / (1.0 + u[i].abs()))), rate);
                        self.tape[i] += (y[i] - self.tape[i]) * a;
                        y[i] = self.tape[i];
                    }
                }
                if c != Character::Clean {
                    // As loud as the plain shape would be, whatever the sound.
                    let p = u.map(|u| one(u, off));
                    for (now, v) in self.power.iter_mut().zip([p, y]) {
                        let new = v[0] * v[0] + v[1] * v[1];
                        *now = if *now == 0.0 { new } else { *now + (new - *now) * lag };
                    }
                    if self.power[1] > 1e-14 {
                        let even = (self.power[0] / self.power[1]).sqrt().clamp(0.25, 4.0);
                        y = y.map(|v| v * even);
                    }
                }
                *v = std::array::from_fn(|i| (v[i] + (y[i] * top - v[i]) * blend) * loud);
            }
        }
        self.vol = to;
        self.tone.run(x, &high_cut(s.tone, Slope::S12), Character::Clean, rate, by);
    }
}

/// Leaves out what is not to be distorted. The three parts together are as even as before.
#[derive(Clone, Copy, Default)]
struct Apart {
    at: [f64; 2],
    cells: [[Cell; 3]; 2],
    z: [[Pair2; 2]; 9],
}
impl Apart {
    fn run(&mut self, x: Pair2) -> [Pair2; 3] {
        let [lo, hi] = &self.cells;
        let z = &mut self.z;
        let mut two = |c: &Cell, v: Pair2, at: usize| {
            let v = c.run(&mut z[at], v);
            c.run(&mut z[at + 1], v)
        };
        let low = two(&lo[0], x, 0);
        let rest = two(&lo[1], x, 2);
        let mid = two(&hi[0], rest, 4);
        let high = two(&hi[1], rest, 6);
        [hi[2].run(&mut z[8], low), mid, high]
    }
    fn aim(&mut self, b: &Bands, rate: f64) {
        let at = [b.low as f64, (b.high as f64).max(b.low as f64 * 1.1)];
        if at != self.at {
            self.at = at;
            for (c, hz) in self.cells.iter_mut().zip(at) {
                let a = [std::f64::consts::SQRT_2, 1.0];
                *c = [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, -a[0], 1.0]].map(|b| Cell::new(&Section { b, a }, warp(hz, rate)));
            }
        }
    }
}

struct Digital {
    phase: f64,
    next: f64,
    held: Pair2,
    /// Seconds into the untouched and the held part.
    t: f64,
    stuck: Option<Pair2>,
    /// How loud the sound was a moment ago.
    loud: f64,
    rng: Rng,
}
impl Digital {
    fn new() -> Digital {
        Digital { phase: 1.0, next: 1.0, held: [0.0; 2], t: 0.0, stuck: None, loud: 0.0, rng: Rng(0x51c3_77e9) }
    }
    fn run(&mut self, x: &mut [Pair2], d: &Damage, rate: f64) {
        let bits = d.bits as f64;
        let steps = 2f64.powf(bits - 1.0);
        let slow = d.rate < 47999.0 || d.jitter > 0.0;
        let step = if slow { d.rate as f64 / rate } else { 1.0 };
        let wrong = (d.errors as f64).powi(2) * 4000.0 / (step * rate);
        let keep = d.punch_keep as f64;
        let hold = match d.punch_link {
            Pair::Free => d.punch_hold as f64,
            Pair::Equal => keep,
            Pair::Double => keep * 2.0,
            Pair::Half => keep * 0.5,
        };
        for v in x {
            self.phase += step;
            if self.phase >= self.next {
                self.phase -= self.next;
                self.next = 1.0 + d.jitter as f64 * 0.95 * if d.jitter > 0.0 { self.rng.next() as f64 } else { 0.0 };
                let mut y = *v;
                if bits < 24.0 {
                    y = y.map(|v| {
                        let v = v.clamp(-1.0, 1.0);
                        match d.steps {
                            Steps::Even => (v * steps).round() / steps,
                            Steps::Fine => {
                                let c = (1.0 + 255.0 * v.abs()).ln() / 256f64.ln();
                                let c = (c * steps).round() / steps;
                                (256f64.powf(c) - 1.0) / 255.0 * v.signum()
                            }
                        }
                    });
                }
                if wrong > 0.0 {
                    // Nothing breaks where there is nothing, so that pauses stay quiet.
                    self.loud = y[0].abs().max(y[1].abs()).max(self.loud * (-1.0 / (0.05 * step * rate)).exp());
                    let sure = (self.loud * 10.0).min(1.0);
                    for v in &mut y {
                        if ((self.rng.next() * 0.5 + 0.5) as f64) < wrong {
                            // One bit of the value turns over.
                            let bit = 1i32 << (8.0 + (self.rng.next() * 0.5 + 0.5) * 6.99) as i32;
                            let bad = ((v.clamp(-1.0, 1.0) * 32767.0) as i32 ^ bit) as f64 / 32767.0;
                            *v += (bad - *v) * sure;
                        }
                    }
                }
                self.held = y;
            }
            let mut y = self.held;
            if d.punch > 0.0 {
                self.t += 1.0 / rate;
                if self.t >= keep + hold {
                    (self.t, self.stuck) = (0.0, None);
                }
                if self.t >= keep {
                    let s = *self.stuck.get_or_insert(y);
                    y = std::array::from_fn(|i| y[i] + (s[i] - y[i]) * d.punch as f64);
                }
            }
            *v = std::array::from_fn(|i| v[i] + (y[i] - v[i]) * d.mix as f64);
        }
    }
}

/// A line that remembers the sound for up to a second.
pub(super) struct Line {
    buf: Vec<[f32; 2]>,
    i: usize,
    used: bool,
}
impl Line {
    pub(super) fn new(n: usize) -> Line {
        Line { buf: vec![[0.0; 2]; n], i: 0, used: false }
    }
    pub(super) fn clear(&mut self) {
        if std::mem::take(&mut self.used) {
            self.buf.fill([0.0; 2]);
        }
        self.i = 0;
    }
    pub(super) fn push(&mut self, v: Pair2) {
        self.used = true;
        self.i = if self.i + 1 == self.buf.len() { 0 } else { self.i + 1 };
        self.buf[self.i] = v.map(|v| v as f32);
    }
    /// `by` frames ago, between them by a curve.
    pub(super) fn back(&self, by: f64) -> Pair2 {
        let n = self.buf.len();
        let by = by.clamp(1.0, n as f64 - 4.0);
        let (k, f) = (by as usize, by.fract());
        let at = |j: usize| self.buf[(self.i + n - j) % n];
        let (a, b, c, d) = (at(k - 1), at(k), at(k + 1), at(k + 2));
        std::array::from_fn(|i| {
            let (a, b, c, d) = (a[i] as f64, b[i] as f64, c[i] as f64, d[i] as f64);
            let c1 = 0.5 * (c - a);
            let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
            let c3 = 0.5 * (d - a) + 1.5 * (b - c);
            ((c3 * f + c2) * f + c1) * f + b
        })
    }
}

pub(super) struct Foot {
    is: Option<Pedal>,
    line: Line,
    strips: [Strip; 6],
    turn: f64,
    cells: [Pair2; 6],
    last: Pair2,
    env: f64,
    gain: f64,
    time: f64,
    lp: [Pair2; 4],
    vol: f64,
}
/// How long the four walls of the room pedal are apart, in seconds.
const WALLS: [f64; 4] = [0.0297, 0.0371, 0.0411, 0.0437];
impl Foot {
    /// `frames` is a little more than a second at the rate it runs at.
    pub(super) fn new(frames: usize) -> Foot {
        Foot {
            is: None,
            line: Line::new(frames),
            strips: Default::default(),
            turn: 0.0,
            cells: [[0.0; 2]; 6],
            last: [0.0; 2],
            env: 0.0,
            gain: 0.0,
            time: 0.0,
            lp: [[0.0; 2]; 4],
            vol: 0.0,
        }
    }
    pub(super) fn reset(&mut self) {
        self.line.clear();
        (self.is, self.strips, self.cells) = (None, Default::default(), Default::default());
        (self.last, self.env, self.gain, self.time, self.lp) = ([0.0; 2], 0.0, 0.0, 0.0, Default::default());
    }
    pub(super) fn run(&mut self, x: &mut [Pair2], p: &Stomp, rate: f64, by: f64) {
        if self.is != Some(p.kind) {
            self.reset();
            (self.is, self.vol) = (Some(p.kind), level(p.level));
        }
        let cut = |x: &mut [Pair2], strips: &mut [Strip; 6]| {
            strips[0].run(x, &low_cut(p.low_cut, Slope::S12), Character::Clean, rate, by);
            strips[1].run(x, &high_cut(p.high_cut, Slope::S12), Character::Clean, rate, by);
        };
        let mix = p.mix as f64;
        let turn = self.turn;
        let step = p.rate as f64 / rate;
        let wave = |i: usize, side: f64| ((turn + step * i as f64 + side) * std::f64::consts::TAU).sin();
        match p.kind {
            Pedal::Overdrive | Pedal::Tube => {
                cut(x, &mut self.strips);
                let c = if p.kind == Pedal::Tube { Character::Warm } else { Character::Vintage };
                x.iter_mut().for_each(|v| *v = v.map(|v| distort(c, v as f32, p.drive) as f64));
                if p.kind == Pedal::Overdrive {
                    self.tones(x, p, rate, by);
                }
            }
            Pedal::Tone => self.tones(x, p, rate, by),
            Pedal::Chorus => {
                for (i, v) in x.iter_mut().enumerate() {
                    self.line.push(*v);
                    let wet: Pair2 = std::array::from_fn(|c| {
                        let far = |tap: f64| (0.011 + 0.006 * tap + 0.005 * p.depth as f64 * wave(i, tap * 0.5 + c as f64 * 0.25)) * rate;
                        (self.line.back(far(0.0))[c] + self.line.back(far(1.0))[c]) * 0.7071
                    });
                    *v = std::array::from_fn(|c| v[c] + (wet[c] - v[c]) * mix);
                }
            }
            Pedal::Flanger => {
                let dull = pole(p.high_cut.min(19999.0) as f64, rate);
                let open = p.high_cut >= 20000.0;
                for (i, v) in x.iter_mut().enumerate() {
                    let wet: Pair2 = std::array::from_fn(|c| {
                        let far = 0.0008 + 0.0055 * p.depth as f64 * (0.5 - 0.5 * wave(i, 0.25 + c as f64 * 0.12));
                        self.line.back(far * rate)[c]
                    });
                    for c in 0..2 {
                        self.last[c] = if open { wet[c] } else { self.last[c] + (wet[c] - self.last[c]) * dull };
                    }
                    self.line.push(std::array::from_fn(|c| v[c] + self.last[c] * p.feedback as f64));
                    *v = std::array::from_fn(|c| v[c] + (self.last[c] - v[c]) * mix);
                }
            }
            Pedal::Phaser => {
                for (n, part) in x.chunks_mut(8).enumerate() {
                    let a: Pair2 = std::array::from_fn(|c| {
                        let hz = p.freq as f64 * 2f64.powf(1.8 * p.depth as f64 * wave(n * 8, c as f64 * 0.12));
                        let g = warp(hz.min(16000.0), rate);
                        (g - 1.0) / (g + 1.0)
                    });
                    for v in part {
                        for c in 0..2 {
                            let mut y = v[c] + self.last[c] * p.feedback as f64;
                            for z in &mut self.cells {
                                let o = a[c] * y + z[c];
                                z[c] = y - a[c] * o;
                                y = o;
                            }
                            self.last[c] = y;
                            v[c] += (y - v[c]) * mix;
                        }
                    }
                }
            }
            Pedal::Room => {
                let mut wet = [[0.0; 2]; MOST];
                let wet = &mut wet[..x.len()];
                wet.copy_from_slice(x);
                cut(wet, &mut self.strips);
                let keep = WALLS.map(|w| 10f64.powf(-3.0 * w / p.decay as f64) * 0.5);
                let lens = WALLS.map(|w| (w * rate) as usize);
                let part = self.line.buf.len() / 4;
                let dull = pole(5200.0, rate);
                self.line.used = true;
                for (v, w) in x.iter_mut().zip(wet.iter()) {
                    let i = self.line.i;
                    let mut o = [[0.0f64; 2]; 4];
                    for k in 0..4 {
                        let f = self.line.buf[k * part + (i + part - lens[k]) % part];
                        for c in 0..2 {
                            self.lp[k][c] += (f[c] as f64 - self.lp[k][c]) * dull;
                            o[k][c] = self.lp[k][c];
                        }
                    }
                    let mut sum = [0.0; 2];
                    for c in 0..2 {
                        let (a, b, d, e) = (o[0][c], o[1][c], o[2][c], o[3][c]);
                        let out = [a + b + d + e, a - b + d - e, a + b - d - e, a - b - d + e];
                        for k in 0..4 {
                            // Every other wall takes the other side, so the room is wide.
                            let from = w[if k % 2 == 0 { c } else { 1 - c }];
                            self.line.buf[k * part + i][c] = (from * 0.5 + out[k] * keep[k]) as f32;
                        }
                        sum[c] = if c == 0 { a - d + b * 0.5 - e * 0.3 } else { b - e + a * 0.5 - d * 0.3 };
                    }
                    self.line.i = (i + 1) % part;
                    *v = std::array::from_fn(|c| v[c] + (sum[c] * 1.4 - v[c]) * mix);
                }
            }
            Pedal::Echo => {
                let to = p.time as f64 * rate;
                if self.time == 0.0 {
                    self.time = to;
                }
                let glide = pole(3.0, rate);
                for v in x.iter_mut() {
                    self.time += (to - self.time) * glide;
                    if (self.time - to).abs() < 0.01 {
                        self.time = to;
                    }
                    let mut wet = [self.line.back(self.time)];
                    cut(&mut wet, &mut self.strips);
                    let wet = wet[0];
                    self.line.push(std::array::from_fn(|c| v[c] + soft((wet[c] * p.feedback as f64) as f32, 2.0) as f64));
                    *v = std::array::from_fn(|c| v[c] + (wet[c] - v[c]) * mix);
                }
            }
            Pedal::Gate | Pedal::Compressor => {
                let gate = p.kind == Pedal::Gate;
                let way = |secs: f32| 1.0 - (-1.0 / (secs as f64 * rate)).exp();
                let (up, down, fall) = (way(p.attack), way(p.release), way(0.02));
                let top = db(p.threshold) as f64;
                for v in x.iter_mut() {
                    let now = v[0].abs().max(v[1].abs());
                    if gate {
                        self.env = if now > self.env { now } else { self.env + (now - self.env) * fall };
                        // Closes a little lower than it opens, so it does not chatter.
                        let open = self.env > if self.last[0] > 0.0 { top * 0.63 } else { top };
                        self.last[0] = open as u8 as f64;
                        self.gain += (self.last[0] - self.gain) * if open { up } else { down };
                        *v = v.map(|v| v * self.gain);
                    } else {
                        self.env += (now - self.env) * if now > self.env { up } else { down };
                        if self.env > top {
                            let g = (self.env / top).powf(1.0 / p.ratio as f64 - 1.0);
                            *v = v.map(|v| v * g);
                        }
                    }
                }
            }
            Pedal::Wobble => {
                let bent = 2f64.powf(p.pitch as f64 / 1200.0) - 1.0;
                let far = (bent / (std::f64::consts::TAU * p.rate as f64)).min(0.45) * rate;
                for (i, v) in x.iter_mut().enumerate() {
                    self.line.push(*v);
                    let w = wave(i, 0.0);
                    if p.pitch > 0.0 {
                        *v = self.line.back(far * (1.0 + w) + 2.0);
                    }
                    let g = 1.0 - p.shake as f64 * (0.5 - 0.5 * w);
                    let s = p.swing as f64 * w;
                    *v = [v[0] * g * (1.0 - s.max(0.0)), v[1] * g * (1.0 + s.min(0.0))];
                }
            }
        }
        self.turn = (turn + step * x.len() as f64).fract();
        let to = toward(self.vol, level(p.level), x.len() as f64 / rate);
        let grow = (to - self.vol) / x.len() as f64;
        for v in x {
            self.vol += grow;
            *v = v.map(|v| v * self.vol);
        }
        self.vol = to;
    }
    fn tones(&mut self, x: &mut [Pair2], p: &Stomp, rate: f64, by: f64) {
        let all = [shelf(CurveKind::LowShelf, 200.0, p.low), bell(600.0, p.middle, 0.8), bell(1800.0, p.treble, 0.8), shelf(CurveKind::HighShelf, 5000.0, p.high)];
        for (s, b) in self.strips[2..].iter_mut().zip(&all) {
            s.run(x, b, Character::Clean, rate, by);
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Head {
    is: Option<AmpKind>,
    strips: [Strip; 7],
    env: f64,
}
impl Head {
    fn run(&mut self, x: &mut [Pair2], a: &Amp, rate: f64, by: f64) {
        if self.is != Some(a.kind) {
            *self = Head { is: Some(a.kind), ..Head::default() };
        }
        // What each kind does to the tone before and after its first valves.
        let (cut, first, second) = match a.kind {
            AmpKind::Clean => (45.0, bell(480.0, -3.0, 0.7), shelf(CurveKind::HighShelf, 3000.0, 3.0)),
            AmpKind::Crunch => (85.0, bell(820.0, 4.0, 0.7), bell(400.0, -2.0, 0.9)),
            AmpKind::Lead => (120.0, bell(1150.0, 6.0, 0.6), bell(500.0, -3.0, 0.8)),
            AmpKind::Bass => (28.0, bell(700.0, 3.0, 0.7), shelf(CurveKind::LowShelf, 110.0, 3.0)),
        };
        let clean = Character::Clean;
        let [s0, s1, s2, s3, s4, s5, s6] = &mut self.strips;
        s0.run(x, &low_cut(cut, Slope::S12), clean, rate, by);
        s1.run(x, &first, clean, rate, by);
        let c = a.character;
        for v in x.iter_mut() {
            *v = v.map(|v| {
                let v = v as f32;
                (match a.kind {
                    // Room above, so it stays clean for longer.
                    AmpKind::Clean => distort(c, v * 0.3, a.gain) / 0.3,
                    AmpKind::Lead => distort(c, distort(c, v, a.gain * 0.6), a.gain * 0.5),
                    _ => distort(c, v, a.gain),
                }) as f64
            });
        }
        s2.run(x, &second, clean, rate, by);
        s3.run(x, &shelf(CurveKind::LowShelf, 130.0, a.bass), clean, rate, by);
        s4.run(x, &bell(650.0, a.middle, 0.6), clean, rate, by);
        s5.run(x, &shelf(CurveKind::HighShelf, 2500.0, a.treble), clean, rate, by);
        if a.power > 0.0 {
            let (up, down) = (pole(20.0, rate), pole(1.2, rate));
            for v in x.iter_mut() {
                let now = v[0].abs().max(v[1].abs());
                self.env += (now - self.env) * if now > self.env { up } else { down };
                let give = 1.0 - 0.4 * self.env / (0.5 + self.env) * (a.power as f64 / 36.0);
                *v = v.map(|v| distort(c, (v * give) as f32, a.power) as f64);
            }
        }
        s6.run(x, &bell(4500.0, a.presence, 0.8), clean, rate, by);
    }
}

/// The tone of a speaker box, as bands. The last one is where the microphone matters.
pub fn box_bands(s: &Speaker) -> [CurveBand; 7] {
    use CurveKind::LowCut;
    let (cut, bands, top) = match s.kind {
        Box_::Small => ((105.0, Slope::S24), [(190.0, 4.0, 1.2), (520.0, -2.0, 0.9), (1500.0, 2.0, 1.2), (2700.0, 5.0, 1.6)], (5600.0, Slope::S36)),
        Box_::Open => ((82.0, Slope::S12), [(135.0, 3.0, 1.3), (380.0, -3.0, 0.8), (1100.0, -1.5, 1.0), (3000.0, 6.0, 1.3)], (6200.0, Slope::S36)),
        Box_::Closed => ((70.0, Slope::S24), [(112.0, 5.0, 1.3), (430.0, -5.0, 0.8), (1700.0, 2.5, 1.2), (3300.0, 4.5, 2.0)], (5200.0, Slope::S48)),
        Box_::Bass => ((38.0, Slope::S24), [(68.0, 5.0, 1.2), (260.0, -4.0, 0.8), (900.0, 2.0, 1.0), (2100.0, 3.0, 1.4)], (4200.0, Slope::S36)),
        Box_::Radio => ((330.0, Slope::S24), [(480.0, 5.0, 3.0), (950.0, 7.0, 3.5), (1600.0, -5.0, 2.5), (2400.0, 8.0, 3.0)], (4600.0, Slope::S36)),
        Box_::Horn => ((520.0, Slope::S36), [(780.0, 6.0, 3.0), (1300.0, 11.0, 2.2), (2000.0, -4.0, 3.0), (2700.0, 8.0, 3.5)], (3700.0, Slope::S48)),
    };
    let scale = 1.0 / s.size;
    // Close to the middle of a speaker is brighter, and close to it at all is fuller.
    let near = (-3.2 * (s.distance / 0.06).log10()).clamp(-7.0, 3.5);
    let b = |i: usize| bell(bands[i].0 * scale, bands[i].1 * if i == 3 { 1.3 - s.edge } else { 1.0 }, bands[i].2);
    [
        band(LowCut, cut.1, (cut.0 * scale).max(20.0), 0.0, 0.9),
        shelf(CurveKind::LowShelf, 160.0 * scale, near),
        b(0),
        b(1),
        b(2),
        b(3),
        band(CurveKind::HighCut, top.1, (top.0 * scale * (1.15 - 0.55 * s.edge)).min(19000.0), 0.0, 0.85),
    ]
}
struct Cabinet {
    is: Option<Box_>,
    strips: [Strip; 7],
    line: Line,
    mix: f64,
}
impl Cabinet {
    fn run(&mut self, x: &mut [Pair2], s: &Speaker, rate: f64, by: f64) {
        if self.is != Some(s.kind) {
            (self.is, self.strips, self.mix) = (Some(s.kind), Default::default(), s.mix as f64);
            self.line.clear();
        }
        let mut wet = [[0.0; 2]; MOST];
        let wet = &mut wet[..x.len()];
        wet.copy_from_slice(x);
        for (t, b) in self.strips.iter_mut().zip(&box_bands(s)) {
            t.run(wet, b, Character::Clean, rate, by);
        }
        // The floor gives the sound back a little later.
        let d = s.distance as f64;
        let way = (d * d + 1.2 * 1.2).sqrt();
        let (late, loud) = ((way - d) / 343.0 * rate, 0.6 * d / way);
        self.mix = toward(self.mix, s.mix as f64, x.len() as f64 / rate);
        for (v, w) in x.iter_mut().zip(wet) {
            self.line.push(*w);
            let floor = self.line.back(late);
            *v = std::array::from_fn(|c| v[c] + (w[c] + floor[c] * loud - v[c]) * self.mix);
        }
    }
}

/// Overtones of the bass, made from its shape alone so that they keep its volume.
#[derive(Clone, Copy, Default)]
struct Lifter {
    on: bool,
    low: [Strip; 2],
    out: [Strip; 2],
    env: Pair2,
}
impl Lifter {
    fn run(&mut self, x: &mut [Pair2], l: &crate::distortion::Lift, rate: f64, by: f64) {
        if !self.on {
            *self = Lifter { on: true, ..Lifter::default() };
        }
        let mut sub = [[0.0; 2]; MOST];
        let sub = &mut sub[..x.len()];
        sub.copy_from_slice(x);
        self.low[0].run(sub, &high_cut(l.from, Slope::S24), Character::Clean, rate, by);
        let mut made = [[0.0; 2]; MOST];
        let made = &mut made[..x.len()];
        let fall = pole(4.0, rate);
        let odd = l.colour as f64;
        let loud = level(l.amount);
        for (m, s) in made.iter_mut().zip(sub.iter()) {
            for c in 0..2 {
                let now = s[c].abs();
                self.env[c] = if now > self.env[c] { now } else { self.env[c] + (now - self.env[c]) * fall };
                let e = self.env[c].max(1e-7);
                let v = s[c] / e;
                let (two, three) = (2.0 * v * v - 1.0, 4.0 * v * v * v - 3.0 * v);
                let four = 2.0 * two * two - 1.0;
                m[c] = (two * (1.0 - odd) + three * odd + 0.35 * four * (1.0 - odd) + 0.35 * odd * (2.0 * three * two - v)) * e * loud;
            }
        }
        self.out[0].run(made, &low_cut(l.from, Slope::S24), Character::Clean, rate, by);
        self.out[1].run(made, &high_cut(l.top, Slope::S24), Character::Clean, rate, by);
        // What is above the bass has to be found with the same filter, or the two would not fit together.
        self.low[1].run(x, &CurveBand { on: l.keep < 0.0, ..band(CurveKind::LowShelf, Slope::S24, l.from, l.keep.max(-60.0), 0.7071) }, Character::Clean, rate, by);
        for (v, m) in x.iter_mut().zip(made) {
            *v = [v[0] + m[0], v[1] + m[1]];
        }
    }
}

/// Everything that runs at the high rate.
struct Works {
    lifter: Lifter,
    before: [Strip; 4],
    apart: Apart,
    apart_on: bool,
    stages: [Bender; STAGES],
    digital: Digital,
    filter: [Strip; 2],
    feet: Vec<Foot>,
    head: Head,
    cabinet: Cabinet,
    sliders: [Strip; 8],
    after: [Strip; 2],
    table: Table,
}
impl Works {
    fn run(&mut self, x: &mut [Pair2], s: &DirtSound, rate: f64, by: f64) {
        let clean = Character::Clean;
        if s.lift.on {
            self.lifter.run(x, &s.lift, rate, by);
        } else {
            self.lifter.on = false;
        }
        let b = &s.before;
        let list = [
            low_cut(b.low_cut, Slope::S12), high_cut(b.high_cut, Slope::S12), shelf(CurveKind::LowShelf, b.bass_from, b.bass),
            shelf(CurveKind::HighShelf, b.treble_from, b.treble),
        ];
        for (t, b) in self.before.iter_mut().zip(&list) {
            t.run(x, b, clean, rate, by);
        }
        let mut rest = [[0.0; 2]; MOST];
        if s.bands.on {
            if !self.apart_on {
                (self.apart, self.apart_on) = (Apart::default(), true);
            }
            self.apart.aim(&s.bands, rate);
            let (a, b) = (level(s.bands.low_level), level(s.bands.high_level));
            for (v, r) in x.iter_mut().zip(&mut rest) {
                let [low, mid, high] = self.apart.run(*v);
                *v = mid;
                *r = [low[0] * a + high[0] * b, low[1] * a + high[1] * b];
            }
        } else {
            self.apart_on = false;
        }
        self.dirt(x, s, rate, by);
        let post = |s: &DirtSound| s.filter.place == Place::After;
        for turn in [false, true] {
            if s.filter.on && post(s) == turn {
                self.tone(x, s, rate, by);
            }
            if !turn && s.digital.on {
                self.digital.run(x, &s.digital, rate);
            }
        }
        if !s.filter.on {
            self.filter = Default::default();
        }
        for (f, p) in self.feet.iter_mut().zip(&s.pedal) {
            if p.on {
                f.run(x, p, rate, by);
            } else if f.is.is_some() {
                f.reset();
            }
        }
        if s.amp.on {
            self.head.run(x, &s.amp, rate, by);
        } else {
            self.head.is = None;
        }
        if s.cabinet.on {
            self.cabinet.run(x, &s.cabinet, rate, by);
        } else {
            self.cabinet.is = None;
        }
        if s.bands.on {
            for (v, r) in x.iter_mut().zip(&rest) {
                *v = match s.bands.hear {
                    Heard::All => [v[0] + r[0], v[1] + r[1]],
                    Heard::Dirt => *v,
                    Heard::Clean => *r,
                };
            }
        }
        for ((t, hz), gain) in self.sliders.iter_mut().zip(SLIDERS).zip(s.sliders.all()) {
            t.run(x, &CurveBand { on: s.sliders.on, ..bell(hz, gain, 1.2) }, clean, rate, by);
        }
        self.after[0].run(x, &low_cut(s.after.low_cut, Slope::S12), clean, rate, by);
        self.after[1].run(x, &high_cut(s.after.high_cut, Slope::S24), clean, rate, by);
    }
    fn dirt(&mut self, x: &mut [Pair2], s: &DirtSound, rate: f64, by: f64) {
        for (b, d) in self.stages.iter_mut().zip(&s.drive) {
            b.on &= d.on;
        }
        if s.drive.iter().all(|d| !d.on) {
            return;
        }
        let n = x.len();
        let mut source = [[0.0; 2]; MOST];
        let mut sum = [[0.0; 2]; MOST];
        let side = s.drive.iter().any(|d| d.on && d.way == Way::Side);
        if side {
            source[..n].copy_from_slice(x);
        }
        let mut row = false;
        for (b, d) in self.stages.iter_mut().zip(&s.drive).filter(|(_, d)| d.on) {
            if d.way == Way::Row {
                row = true;
                b.run(x, d, &self.table, rate, by);
            } else {
                let mut y = source;
                b.run(&mut y[..n], d, &self.table, rate, by);
                sum.iter_mut().zip(&y[..n]).for_each(|(s, y)| *s = [s[0] + y[0], s[1] + y[1]]);
            }
        }
        if side {
            for (v, s) in x.iter_mut().zip(&sum) {
                *v = if row { [v[0] + s[0], v[1] + s[1]] } else { *s };
            }
        }
    }
    fn tone(&mut self, x: &mut [Pair2], s: &DirtSound, rate: f64, by: f64) {
        let f = &s.filter;
        let kind = match f.kind {
            Filter::Low => CurveKind::HighCut,
            Filter::High => CurveKind::LowCut,
            Filter::Band => CurveKind::Band,
            Filter::Notch => CurveKind::Notch,
        };
        let q = 0.7071 * 25f32.powf(f.resonance);
        let slope = if f.steep { Slope::S24 } else { Slope::S12 };
        self.filter[0].run(x, &band(kind, slope, f.cutoff, 0.0, q), Character::Clean, rate, by);
    }
}

/// Weighs the sound roughly as the ear does, to tell how loud it is.
#[derive(Clone, Copy, Default)]
struct Ear {
    low: Pair2,
    high: Pair2,
    /// Over a long and a short time.
    slow: f64,
    fast: f64,
}
impl Ear {
    fn hear(&mut self, v: Pair2, a: f64, b: f64) -> f64 {
        let mut sum = 0.0;
        for c in 0..2 {
            self.low[c] += (v[c] - self.low[c]) * a;
            let y = v[c] - self.low[c];
            self.high[c] += (y - self.high[c]) * b;
            sum += (y + 0.55 * (y - self.high[c])).powi(2);
        }
        sum
    }
}

pub struct Player {
    rate: f32,
    mover: Mover,
    quality: Quality,
    works: Works,
    twice: [Twice; 3],
    pad: [Pair2; 3],
    dry: Vec<[f32; 2]>,
    at: usize,
    vol: Option<[f64; 3]>,
    ears: [Ear; 2],
    even: f64,
    dc: Pair2,
}
impl Player {
    pub fn new(rate: f32) -> Player {
        let r = rate as f64;
        Player {
            rate,
            mover: Mover::new(),
            quality: Quality::Plain,
            works: Works {
                lifter: Lifter::default(),
                before: Default::default(),
                apart: Apart::default(),
                apart_on: false,
                stages: Default::default(),
                digital: Digital::new(),
                filter: Default::default(),
                feet: (0..PEDALS).map(|_| Foot::new((r * 8.0 * 1.02) as usize)).collect(),
                head: Head::default(),
                cabinet: Cabinet { is: None, strips: Default::default(), line: Line::new((r * 8.0 * 0.005) as usize), mix: 1.0 },
                sliders: Default::default(),
                after: Default::default(),
                table: Table::new(),
            },
            twice: std::array::from_fn(|_| Twice::new()),
            pad: [[0.0; 2]; 3],
            dry: vec![[0.0; 2]; 64],
            at: 0,
            vol: None,
            ears: Default::default(),
            even: 1.0,
            dc: [0.0; 2],
        }
    }
    pub fn clear(&mut self) {
        self.mover = Mover::new();
        let w = &mut self.works;
        (w.lifter, w.before, w.apart, w.stages) = Default::default();
        (w.digital, w.filter, w.head) = (Digital::new(), Default::default(), Head::default());
        w.feet.iter_mut().for_each(Foot::reset);
        (w.cabinet.is, w.sliders, w.after) = (None, Default::default(), Default::default());
        self.twice.iter_mut().for_each(Twice::clear);
        self.pad = [[0.0; 2]; 3];
        self.dry.fill([0.0; 2]);
        (self.vol, self.ears, self.even, self.dc) = (None, Default::default(), 1.0, [0.0; 2]);
    }
    pub fn run(&mut self, buf: &mut [[f32; 2]], fx: &Distortion, s: &Scene) -> bool {
        if fx.sound.whole.quality != self.quality {
            self.clear();
            self.quality = fx.sound.whole.quality;
        }
        self.works.table.make(&fx.curve);
        let mut pos = s.pos;
        for part in buf.chunks_mut(SLICE) {
            self.mover.step(&fx.motion, part, self.rate, pos, s.ticks);
            pos = pos.map(|p| p + s.ticks * part.len() as f64);
            let mut sound = fx.sound;
            fx.motion.bend(&self.mover.now, |to, by| {
                if let Some(k) = sound.knob(to) {
                    nudge(k, by);
                }
            });
            self.slice(part, &sound);
        }
        true
    }
    fn slice(&mut self, buf: &mut [[f32; 2]], s: &DirtSound) {
        let n = buf.len();
        let rate = self.rate as f64;
        let want = [db(s.whole.input) as f64, db(s.whole.level) as f64, s.whole.mix as f64];
        let mut vol = self.vol.unwrap_or(want);
        let want: [f64; 3] = std::array::from_fn(|i| toward(vol[i], want[i], n as f64 / rate));
        self.vol = Some(want);
        let grow: [f64; 3] = std::array::from_fn(|i| (want[i] - vol[i]) / n as f64);
        let mut wet = [[0.0f64; 2]; SLICE];
        let wet = &mut wet[..n];
        for (w, f) in wet.iter_mut().zip(buf.iter()) {
            vol[0] += grow[0];
            *w = f.map(|v| v as f64 * vol[0]);
        }
        let by = 1.0 - (-(n as f64) / rate / 0.002).exp();
        let q = self.quality as usize;
        let fast = rate * (1 << q) as f64;
        let works = &mut self.works;
        let mut work = |x: &mut [Pair2]| works.run(x, s, fast, by);
        let [a, b, c] = &mut self.twice;
        let pad = &mut self.pad;
        // Waits so that the whole comes out late by full frames.
        let mut wait = |x: &mut [Pair2], n: usize| {
            for v in x {
                let old = pad[n - 1];
                pad.copy_within(..2, 1);
                pad[0] = *v;
                *v = old;
            }
        };
        match self.quality {
            Quality::Plain => work(wet),
            Quality::Twice => a.run::<{ SLICE * 2 }>(wet, work),
            Quality::Four => a.run::<{ SLICE * 2 }>(wet, |x| {
                b.run::<{ SLICE * 4 }>(x, work);
                wait(x, 1);
            }),
            Quality::Eight => a.run::<{ SLICE * 2 }>(wet, |x| {
                b.run::<{ SLICE * 4 }>(x, |x| {
                    c.run::<{ SLICE * 8 }>(x, work);
                    wait(x, 3);
                })
            }),
        }
        let late = LATE[q];
        let len = self.dry.len();
        let (low, high) = (pole(70.0, rate), pole(1500.0, rate));
        let (slow, quick) = (1.0 - (-1.0 / (0.4 * rate)).exp(), 1.0 - (-1.0 / (0.03 * rate)).exp());
        let off = pole(5.0, rate);
        let dirty = s.drive.iter().any(|d| d.on && (d.drive > 0.0 || d.boost || d.kind == Dirt::Drawn));
        let bent = s.whole.centre && (dirty || s.digital.on || s.amp.on);
        for (w, f) in wet.iter_mut().zip(buf) {
            self.dry[self.at] = *f;
            let old = self.dry[(self.at + len - late) % len].map(|v| v as f64);
            self.at = (self.at + 1) % len;
            if bent {
                for c in 0..2 {
                    self.dc[c] += (w[c] - self.dc[c]) * off;
                    w[c] -= self.dc[c];
                }
            }
            if s.whole.even {
                let heard = [self.ears[0].hear(old, low, high), self.ears[1].hear(*w, low, high)];
                let dry = &mut self.ears[0];
                dry.fast += (heard[0] - dry.fast) * quick;
                // Holds still while only an echo is left, or that would be turned down.
                if dry.fast > dry.slow * 0.02 && dry.fast > 1e-10 {
                    for (e, h) in self.ears.iter_mut().zip(heard) {
                        e.slow += (h - e.slow) * slow;
                    }
                    if self.ears[1].slow > 1e-12 {
                        self.even = (self.ears[0].slow / self.ears[1].slow).sqrt().clamp(0.005, 100.0);
                    }
                }
                *w = w.map(|v| v * self.even);
            }
            vol[1] += grow[1];
            vol[2] += grow[2];
            for c in 0..2 {
                f[c] = if vol[2] == 1.0 { w[c] * vol[1] } else { (old[c] + (w[c] - old[c]) * vol[2]) * vol[1] } as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::check::{gain, *};
    use super::*;
    use crate::sounds::{Effect, FxKind};
    use serde_json::{Value, json};

    fn fx(v: Value) -> Effect {
        set(FxKind::Distortion, v)
    }

    #[test]
    fn a_new_one_changes_nothing() {
        let x = noise(9000);
        assert_eq!(play(&fx(json!({"quality": "Plain"})), &x, true), x);
        for q in ["Twice", "Four", "Eight"] {
            let e = fx(json!({"quality": q}));
            let late = lateness(&e);
            let x = tone(1000.0, 0.5, 0.5);
            let y = play(&e, &x, true);
            let off = (2000..20000).map(|i| (y[i][0] - x[i - late][0]).abs()).fold(0.0, f32::max);
            assert!(off < 2e-3, "{q}: {off}");
            for hz in [30.0, 1000.0, 10000.0, 18000.0] {
                near(gain(&e, hz)[0], 0.0, 0.05, &format!("{q} at {hz}"));
            }
        }
    }

    #[test]
    fn it_stays_as_loud_whatever_is_turned() {
        let x = music(4.0);
        let goal = loud(&x[48000..]);
        for kind in ["Soft", "Hard", "Valve", "Tape", "Diode", "Fuzz", "Fold", "Sine", "Rectify", "Drawn"] {
            for c in ["Clean", "Warm", "Vintage", "Aggressive"] {
                for drive in [6.0, 24.0, 48.0] {
                    let e = fx(json!({"drive1.kind": kind, "character": c, "drive1.drive": drive, "curve.up": "0:0 0.3:0.8 1:1"}));
                    let y = play(&e, &x, true);
                    let l = loud(&y[48000..]);
                    println!("LOUD {kind} {c} {drive}: {:.2} peak {:.2}", l - goal, peak(&y));
                    near(l, goal, 1.5, &format!("{kind} {c} {drive}"));
                }
            }
        }
    }

    #[test]
    fn knobs_do_what_they_say() {
        let raw = |v: Value| {
            let mut m = json!({"even": false, "centre": false});
            m.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
            fx(m)
        };
        near(gain(&raw(json!({"level": -7.3})), 500.0)[0], -7.3, 0.02, "level");
        near(gain(&raw(json!({"input": 4.1})), 500.0)[0], 4.1, 0.02, "input");
        near(gain(&raw(json!({"mix": 0.5, "input": -36})), 500.0)[0], to_db(0.5 + 0.5 * 10f64.powf(-1.8)), 0.05, "mix");
        for (k, hz) in [("before.low_cut", 200.0), ("before.high_cut", 3000.0), ("after.low_cut", 150.0), ("after.high_cut", 5000.0), ("drive1.tone", 4000.0)] {
            let g = gain(&raw(json!({k: hz})), hz)[0];
            println!("EDGE {k} {g:.2}");
            near(g, -3.0, 0.15, k);
        }
        for (i, hz) in crate::distortion::SLIDERS.iter().enumerate() {
            let e = raw(json!({"sliders.on": true, format!("sliders.b{}", i + 1): 9.5}));
            near(gain(&e, *hz as f64)[0], 9.5, 0.05, "slider");
        }
        // Nothing gets over the threshold, and what is far below it stays as it was.
        for t in [-20.0, -6.0] {
            let e = raw(json!({"drive1.kind": "Hard", "drive1.drive": 20, "drive1.threshold": t}));
            let y = play(&e, &tone(200.0, 0.9, 0.5), true);
            // The level part of the wave. Its corners stand out a little, as they do in any sound without highs above 20 kHz.
            let mut all: Vec<f32> = y[9600..].iter().map(|v| v[0].abs()).collect();
            all.sort_by(f32::total_cmp);
            let top = to_db(all[all.len() / 2] as f64);
            println!("THRESHOLD {t} {top:.2}");
            near(top, t, 0.1, "threshold");
        }
        // A bit depth has that many steps.
        let e = raw(json!({"quality": "Plain", "drive1.on": false, "digital.on": true, "digital.bits": 4}));
        let y = play(&e, &tone(77.0, 0.99, 0.5), true);
        let mut steps: Vec<i32> = y[2000..].iter().map(|v| (v[0] * 1000.0).round() as i32).collect();
        steps.sort();
        steps.dedup();
        println!("STEPS {steps:?}");
        assert!((14..=17).contains(&steps.len()), "{}", steps.len());
        // An echo comes when it says.
        let e = raw(json!({"pedal1.on": true, "pedal1.kind": "Echo", "pedal1.time": 0.25, "pedal1.mix": 0.5}));
        let mut x = vec![[0.0; 2]; 30000];
        x[1000] = [1.0; 2];
        let y = play(&e, &x, true);
        let at = (6000..30000).max_by(|a, b| y[*a][0].abs().total_cmp(&y[*b][0].abs())).unwrap();
        near(at as f64, (1000 + 12000 + lateness(&e)) as f64, 2.0, "echo");
    }

    /// Distortion folds tones above half the sample rate back down. More quality must fold less.
    #[test]
    fn quality_is_cleaner() {
        let dirt = |q: &str| {
            let y = play(&fx(json!({"quality": q, "even": false, "drive1.kind": "Hard", "drive1.drive": 24})), &tone(5000.0, 0.5, 1.5), true);
            // The overtones that belong there are at 5 and 15 kHz. All else is folded, but what lands at 23 kHz
            // cannot be heard.
            let w = &y[y.len() - 48000..];
            let all = w.iter().map(|v| (v[0] as f64).powi(2)).sum::<f64>() / w.len() as f64;
            let own: f64 = [5000.0, 15000.0, 23000.0].iter().map(|hz| at_hz(&y, *hz)[0].powi(2) / 2.0).sum();
            10.0 * ((all - own).max(1e-12) / all).log10()
        };
        let all = ["Plain", "Twice", "Four", "Eight"].map(dirt);
        println!("FOLDED {all:?}");
        assert!(all[1] < all[0] - 8.0 && all[2] < all[1] - 3.0 && all[3] < all[2] - 2.0, "{all:?}");
    }

    #[test]
    fn it_never_blows_up() {
        torture(FxKind::Distortion, 60, 24.0);
    }

    #[test]
    fn silence_stays_silent() {
        let mut x = music(1.0);
        x.extend(vec![[0.0; 2]; 48000 * 4]);
        for v in [
            json!({"drive1.drive": 50, "drive1.kind": "Fuzz", "drive1.bias": 0.7, "drive1.boost": true}),
            json!({"amp.on": true, "amp.kind": "Lead", "amp.gain": 50, "cabinet.on": true}), json!({"digital.on": true, "digital.errors": 0.4, "digital.bits": 5}),
            json!({"lift.on": true, "pedal1.on": true, "pedal1.kind": "Compressor", "pedal2.on": true, "pedal2.kind": "Overdrive"}),
        ] {
            let y = play(&fx(v.clone()), &x, true);
            let end = peak(&y[y.len() - 9600..]);
            assert!(end < 1e-3, "{v}: {end}");
        }
    }
}
