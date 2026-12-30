//! The sound of Movement. Nothing here allocates after construction.

use super::bass::{distort, soft};
use super::distortion::{Foot, Line, Pair2, band, high_cut, pole, shelf};
use super::eqfilter::{Part, Strip, toward, warp};
use super::moves::Mover;
use super::*;
use crate::bass::Character;
use crate::distortion::{Pedal, Stomp};
use crate::eqfilter::{CurveKind, Slope, Unit, UnitKind};
use crate::motion::Shape;
use crate::movement::{Chop, Chorus, Flanger, Grid, MEMORY, MoveSound, Movement, Parted, Phaser, SLOTS, Set, Shift, ShiftKind, Stutter, Tape, Then, Touch, Trick};
use crate::moves::{Drawn, nudge};
use crate::parts::Parts;
use std::f64::consts::TAU as TAU64;

/// How high a pattern is, worked out finely enough to be a place in time.
pub fn height(d: &Drawn, t: f64) -> f64 {
    let next = d.dots.partition_point(|p| p.at as f64 <= t);
    let Some(a) = next.checked_sub(1).map(|i| d.dots[i]) else {
        return d.dots.first().map_or(0.0, |p| p.to as f64);
    };
    match d.dots.get(next) {
        Some(b) if !a.hold => {
            let x = (t - a.at as f64) / (b.at as f64 - a.at as f64);
            let x = if a.bend == 0.0 { x } else { x.powf(4f64.powf(a.bend as f64)) };
            a.to as f64 + (b.to as f64 - a.to as f64) * x
        }
        _ => a.to as f64,
    }
}
/// A number from -1 to 1 that looks random and is always the same for the same place.
fn chance(n: i64, seed: u32) -> f64 {
    let mut x = (n as u32).wrapping_mul(0x9e37_79b9) ^ seed.wrapping_mul(0x85eb_ca6b);
    x = (x ^ x >> 15).wrapping_mul(0x2c1b_3c6d);
    x = (x ^ x >> 12).wrapping_mul(0x297a_2d39);
    (x ^ x >> 15) as f64 / u32::MAX as f64 * 2.0 - 1.0
}
/// Where a repeating movement is after `t` turns.
pub(super) fn wave(s: Shape, t: f64, seed: u32) -> f64 {
    let f = t - t.floor();
    match s {
        Shape::Sine => (f * TAU64).sin(),
        Shape::Triangle => 1.0 - 4.0 * ((f + 0.25).fract() - 0.5).abs(),
        Shape::Rise => 2.0 * f - 1.0,
        Shape::Fall => 1.0 - 2.0 * f,
        Shape::Square => if f < 0.5 { 1.0 } else { -1.0 },
        Shape::Steps => chance(t.floor() as i64, seed),
        Shape::Drift => {
            let (a, b) = (chance(t.floor() as i64, seed), chance(t.floor() as i64 + 1, seed));
            a + (b - a) * (0.5 - 0.5 * (f * TAU64 / 2.0).cos())
        }
    }
}

/// Where the sound is: steps of the song at the start of a stretch, and how many frames one is.
#[derive(Clone, Copy)]
struct Clock {
    step: f64,
    frames: f64,
    rate: f64,
    hit: bool,
}

/// Which pattern plays, and how far it is.
#[derive(Clone, Copy, Default)]
struct Seq {
    slot: Option<usize>,
    asked: usize,
    waits: bool,
    began: f64,
    last: f64,
}
impl Seq {
    /// The slot and the place in it, 0 to 1, at `p` steps into the song.
    fn at(&mut self, p: f64, want: f32, long: f64, grid: Grid, again: bool, then: Then, hit: bool) -> (usize, f64) {
        let want = (want.round() as usize).clamp(1, SLOTS) - 1;
        if self.slot.is_none() {
            *self = Seq { slot: Some(want), asked: want, began: if again { p } else { 0.0 }, last: p, waits: false };
        }
        if want != self.asked {
            (self.asked, self.waits) = (want, true);
        }
        let g = grid.steps();
        let line = g == 0.0 || (p / g).floor() != (self.last / g).floor();
        if self.waits && line {
            (self.slot, self.waits) = (Some(want), false);
            self.began = if g == 0.0 { p } else { (p / g).floor() * g };
        }
        // The song went back to its beginning.
        if p < self.last - 0.01 && again {
            self.began = p;
        }
        if hit {
            self.began = p;
        }
        self.last = p;
        let slot = self.slot.unwrap_or(want);
        let t = if again { (p - self.began) / long } else { p / long };
        if t < 1.0 || then == Then::Repeat || !again {
            return (slot, t - t.floor());
        }
        match then {
            Then::Stay | Then::Repeat => (slot, 1.0),
            Then::Next | Then::First => {
                let slot = if then == Then::Next { (slot + 1) % SLOTS } else { 0 };
                (self.slot, self.began) = (Some(slot), self.began + long);
                (slot, (t - 1.0).fract())
            }
        }
    }
}

/// Replays what it remembers.
struct Reel {
    buf: Vec<[f32; 2]>,
    i: usize,
    seq: Seq,
    /// How many frames back it plays, and where it was before it jumped.
    now: f64,
    old: f64,
    fade: f64,
    back: f64,
    mix: f64,
    held: Option<f64>,
    last: f64,
    used: bool,
    on: bool,
}
impl Reel {
    fn new(frames: usize) -> Reel {
        Reel {
            buf: vec![[0.0; 2]; frames],
            i: 0,
            seq: Seq::default(),
            now: 0.0,
            old: 0.0,
            fade: 0.0,
            back: 0.0,
            mix: 0.0,
            held: None,
            last: 0.0,
            used: false,
            on: false,
        }
    }
    fn clear(&mut self) {
        if std::mem::take(&mut self.used) {
            self.buf.fill([0.0; 2]);
        }
        (self.seq, self.on, self.held, self.fade) = (Seq::default(), false, None, 0.0);
    }
    fn put(&mut self, v: Pair2) {
        self.i = if self.i + 1 == self.buf.len() { 0 } else { self.i + 1 };
        self.buf[self.i] = v.map(|v| v as f32);
        self.used = true;
    }
    fn get(&self, by: f64) -> Pair2 {
        let n = self.buf.len();
        let by = by.clamp(0.0, n as f64 - 8.0);
        let (k, f) = (by as usize, by.fract());
        let at = |j: usize| self.buf[if self.i >= j { self.i - j } else { self.i + n - j }].map(|v| v as f64);
        let b = at(k);
        if f == 0.0 {
            return b;
        }
        let c = at(k + 1);
        if k == 0 {
            return [b[0] + (c[0] - b[0]) * f, b[1] + (c[1] - b[1]) * f];
        }
        let (a, d) = (at(k - 1), at(k + 2));
        std::array::from_fn(|i| {
            let c1 = 0.5 * (c[i] - a[i]);
            let c2 = a[i] - 2.5 * b[i] + 2.0 * c[i] - 0.5 * d[i];
            let c3 = 0.5 * (d[i] - a[i]) + 1.5 * (b[i] - c[i]);
            ((c3 * f + c2) * f + c1) * f + b[i]
        })
    }
    fn run(&mut self, x: &mut [Pair2], fx: &Movement, t: &Tape, slot: f32, k: &Clock) {
        // It always remembers, so that it has something to play when it is switched on.
        if !t.on {
            x.iter().for_each(|v| self.put(*v));
            if self.on {
                (self.on, self.seq, self.held) = (false, Seq::default(), None);
            }
            self.last = k.step + x.len() as f64 / k.frames;
            return;
        }
        if !self.on {
            (self.on, self.now, self.fade, self.back) = (true, 0.0, 0.0, t.back as f64);
            self.mix = t.mix as f64;
        }
        let most = self.buf.len() as f64 - 8.0;
        let ease = pole(12.0, k.rate);
        let soft = 1.0 / (t.smooth as f64 * k.rate).max(1e-9);
        let mix = toward(self.mix, t.mix as f64, x.len() as f64 / k.rate);
        let grow = (mix - self.mix) / x.len() as f64;
        let long = t.steps as f64;
        let mut p = k.step;
        for v in x.iter_mut() {
            self.back += (t.back as f64 - self.back) * ease;
            if (self.back - t.back as f64).abs() < 1e-5 {
                self.back = t.back as f64;
            }
            // Beginning and ending to hold, on the grid.
            let g = t.start.steps();
            if t.hold != self.held.is_some() && (g == 0.0 || (p / g).floor() != (self.last / g).floor()) {
                if t.hold {
                    self.held = Some(0.0);
                } else {
                    self.held = None;
                    self.jump(t);
                }
            }
            self.last = p;
            let (slot, at) = self.seq.at(p, slot, long, t.start, t.again, t.then, false);
            let (by, run) = match &mut self.held {
                Some(n) => {
                    let l = (t.hold_steps as f64 * k.frames).min(most);
                    let by = l - *n;
                    *n += 1.0;
                    if *n >= l {
                        *n = 0.0;
                    }
                    (by, 1.0)
                }
                None => {
                    self.put(*v);
                    let far = (1.0 - height(fx.drawn(Set::Time, slot), at)) * t.reach as f64 + self.back;
                    (far * k.frames, 0.0)
                }
            };
            let by = by.min(most);
            // Faster than any hand moves is a jump.
            if (by - (self.now - run)).abs() > 40.0 {
                self.jump(t);
            } else {
                self.old -= run;
            }
            self.now = by;
            let mut y = self.get(by);
            if self.fade > 0.0 {
                let o = self.get(self.old);
                let f = self.fade;
                y = std::array::from_fn(|i| y[i] + (o[i] - y[i]) * f);
                self.fade -= soft;
            }
            self.mix += grow;
            *v = if self.mix == 1.0 { y } else { std::array::from_fn(|i| v[i] + (y[i] - v[i]) * self.mix) };
            p += 1.0 / k.frames;
        }
        self.mix = mix;
    }
    fn jump(&mut self, t: &Tape) {
        (self.old, self.fade) = (self.now, if t.smooth > 0.0 { 1.0 } else { 0.0 });
    }
}

/// Repeats slices of what just passed.
struct Repeater {
    line: Vec<[f32; 2]>,
    n: usize,
    /// The round it is in, where it began in steps, and whether it happens.
    round: i64,
    began: f64,
    active: bool,
    /// How many frames of the slice are there.
    got: usize,
    /// Which repeat, and how far it is in it, in frames of the slice.
    turn: usize,
    q: f64,
    blend: f64,
    rng: Rng,
}
impl Repeater {
    fn new(frames: usize) -> Repeater {
        Repeater {
            line: vec![[0.0; 2]; frames],
            n: 0,
            round: i64::MIN,
            began: 0.0,
            active: false,
            got: 0,
            turn: 0,
            q: 0.0,
            blend: 0.0,
            rng: Rng(0x77e1_2b05),
        }
    }
    fn reset(&mut self) {
        (self.round, self.active, self.got, self.turn, self.blend) = (i64::MIN, false, 0, 0, 0.0);
    }
    fn run(&mut self, x: &mut [Pair2], s: &Stutter, k: &Clock) {
        let mut p = k.step;
        let long = (s.steps as f64 * k.frames).clamp(8.0, self.line.len() as f64);
        let edge = (0.0012 * k.rate).min(long * 0.2);
        let speed = 1.0 / (0.001 * k.rate);
        for (i, v) in x.iter_mut().enumerate() {
            let round = (p / s.every as f64).floor() as i64;
            let start = if s.hits { k.hit && i == 0 } else { round != self.round };
            if start {
                self.active = self.rng.next() * 0.5 + 0.5 <= s.chance && (s.chance > 0.0);
                self.began = if s.hits { p } else { round as f64 * s.every as f64 + s.wait as f64 };
                (self.got, self.turn, self.q) = (0, 0, 0.0);
            }
            self.round = round;
            let u = (p - self.began) * k.frames;
            let mut y = [0.0; 2];
            let mut on = false;
            if self.active && u >= -0.5 {
                if self.got < long as usize {
                    self.line[self.got] = v.map(|v| v as f32);
                    self.got += 1;
                    self.n = self.got;
                } else {
                    let turn = ((u + 0.5) / long) as usize;
                    if turn != self.turn {
                        (self.turn, self.q) = (turn, 0.0);
                    }
                    on = turn >= 1 && turn as f32 <= s.repeats.round();
                    if on {
                        let pitch = (s.pitch + s.climb * (turn as f32 - 1.0)).clamp(-48.0, 48.0);
                        let at = self.q % self.n as f64;
                        let at = if s.reverse { (self.n as f64 - 1.0 - at).max(0.0) } else { at };
                        let (j, f) = (at as usize, at.fract() as f32);
                        let (a, b) = (self.line[j.min(self.n - 1)], self.line[(j + 1).min(self.n - 1)]);
                        // Rounded at both ends, and where only a part of it is heard.
                        let t = u - turn as f64 * long;
                        let heard = long * s.length as f64;
                        let w = ((t + 1.0) / (edge * 0.4)).min((heard - t) / edge).clamp(0.0, 1.0);
                        let loud = w * db(s.fade * (turn as f32 - 1.0)) as f64;
                        y = std::array::from_fn(|c| (a[c] + (b[c] - a[c]) * f) as f64 * loud);
                        self.q += 2f64.powf(pitch as f64 / 12.0);
                    }
                }
            }
            self.blend = if on { (self.blend + speed).min(1.0) } else { (self.blend - speed).max(0.0) };
            if self.blend > 0.0 {
                let b = self.blend * s.mix as f64;
                *v = std::array::from_fn(|c| v[c] + (y[c] - v[c]) * b);
            }
            p += 1.0 / k.frames;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Gate {
    seq: Seq,
    gain: Pair2,
    on: bool,
}
impl Gate {
    fn run(&mut self, x: &mut [Pair2], fx: &Movement, c: &Chop, k: &Clock) {
        if !c.on {
            self.on = false;
            return;
        }
        let way = |secs: f32| if secs > 0.0 { 1.0 - (-1.0 / (secs as f64 * 0.4 * k.rate)).exp() } else { 1.0 };
        let (up, down) = (way(c.attack), way(c.release));
        let bent = 4f64.powf(c.tension as f64);
        let mut p = k.step;
        if !self.on {
            (self.on, self.seq, self.gain) = (true, Seq::default(), [1.0; 2]);
        }
        for (i, v) in x.iter_mut().enumerate() {
            let (slot, t) = self.seq.at(p, c.slot, c.steps as f64, c.start, c.again || c.hits, c.then, c.hits && k.hit && i == 0);
            let d = fx.drawn(Set::Volume, slot);
            let left = height(d, t);
            let right = if c.apart > 0.0 { height(d, (t - c.apart as f64).rem_euclid(1.0)) } else { left };
            for (n, h) in [left, right].into_iter().enumerate() {
                let h = if c.tension == 0.0 { h } else { h.powf(bent) };
                let to = 1.0 - c.mix as f64 * (1.0 - h);
                let now = &mut self.gain[n];
                *now += (to - *now) * if to > *now { up } else { down };
                v[n] *= *now;
            }
            p += 1.0 / k.frames;
        }
    }
}

/// Values that a slice glides between.
#[derive(Clone, Copy, Default)]
pub(super) struct Glide {
    at: [f64; 32],
    on: bool,
}
impl Glide {
    /// Starts of the way for this slice, and how far each moves in one frame.
    pub(super) fn go(&mut self, to: &[f64], n: usize, rate: f64) -> ([f64; 32], [f64; 32]) {
        let from = self.at;
        let mut grow = [0.0; 32];
        // What jumps arrives within about two milliseconds.
        let by = 1.0 - (-(n as f64) / rate / 0.0008).exp();
        for (i, t) in to.iter().enumerate() {
            let next = if self.on { from[i] + (t - from[i]) * by } else { *t };
            let next = if (next - t).abs() < 1e-7 { *t } else { next };
            grow[i] = if self.on { (next - from[i]) / n as f64 } else { 0.0 };
            self.at[i] = next;
        }
        let start = if self.on { from } else { self.at };
        self.on = true;
        (start, grow)
    }
}

struct Ensemble {
    line: Line,
    ways: Glide,
    turn: [f64; 4],
    low: [Pair2; 2],
    dull: Pair2,
    fed: Pair2,
    on: bool,
}
impl Ensemble {
    fn run(&mut self, x: &mut [Pair2], c: &Chorus, k: &Clock, pos: bool) {
        if !c.on {
            if self.on {
                (self.on, self.ways.on, self.low, self.dull, self.fed) = (false, false, Default::default(), [0.0; 2], [0.0; 2]);
                self.line.clear();
            }
            return;
        }
        self.on = true;
        let (n, m) = (x.len(), (c.voices.round() as usize).clamp(1, 8));
        let secs = n as f64 / k.rate;
        self.turn[0] = if c.sync && pos { k.step / c.steps as f64 } else { self.turn[0] + if c.sync { n as f64 / k.frames / c.steps as f64 } else { c.rate1 as f64 * secs } };
        self.turn[1] += c.rate2 as f64 * secs;
        self.turn[2] += c.rate3 as f64 * secs;
        self.turn[3] += 0.7 * secs;
        let all = 1.0 + (c.amount2 + c.amount3) as f64;
        let mut to = [0.0; 16];
        for side in 0..2 {
            for i in 0..m {
                let off = i as f64 / m as f64 + side as f64 * c.stereo as f64 / 360.0;
                let one = |s: Shape, n: usize| wave(s, self.turn[n] + off, 7 + n as u32);
                let mut w = one(c.wave1, 0);
                if c.amount2 > 0.0 {
                    w += one(c.wave2, 1) * c.amount2 as f64;
                }
                if c.amount3 > 0.0 {
                    w += one(c.wave3, 2) * c.amount3 as f64;
                }
                let mut far = c.delay as f64 + c.depth as f64 * (0.5 + 0.5 * w / all);
                if c.character == Character::Vintage {
                    far += 0.00025 * (1.0 + wave(Shape::Drift, self.turn[3] * 3.0 + i as f64 * 0.37, 50 + (side * 8 + i) as u32));
                }
                to[side * 8 + i] = far * k.rate;
            }
        }
        let (mut far, grow) = self.ways.go(&to, n, k.rate);
        let loud = 1.0 / (m as f64).sqrt();
        let pan: [Pair2; 8] = std::array::from_fn(|i| {
            let at = if m == 1 { 0.0 } else { (i as f64 / (m - 1) as f64 * 2.0 - 1.0) * c.width as f64 };
            [1.0 - at.max(0.0), 1.0 + at.min(0.0)].map(|v| v * loud * (1.0 + 0.25 * at.abs()))
        });
        let split = pole(c.split as f64, k.rate);
        let (dull, up) = match c.character {
            Character::Warm => (pole(8000.0, k.rate), 1.03),
            Character::Vintage => (pole(5000.0, k.rate), 1.07),
            _ => (1.0, 1.0),
        };
        let mix = c.mix as f64;
        for v in x {
            let mut part = *v;
            let mut rest = [0.0; 2];
            if c.only != Parted::All {
                for i in 0..2 {
                    self.low[0][i] += (v[i] - self.low[0][i]) * split;
                    let low = self.low[0][i];
                    (part[i], rest[i]) = if c.only == Parted::Lows { (low, v[i] - low) } else { (v[i] - low, low) };
                }
            }
            self.line.push(std::array::from_fn(|i| part[i] + self.fed[i] * c.feedback as f64));
            let mut wet = [0.0; 2];
            for side in 0..2 {
                for i in 0..m {
                    let at = side * 8 + i;
                    far[at] += grow[at];
                    wet[side] += self.line.back(far[at])[side] * pan[i][side];
                }
            }
            if c.character != Character::Clean {
                for i in 0..2 {
                    let y = match c.character {
                        Character::Warm => soft(wet[i] as f32, 1.6) as f64,
                        Character::Vintage => { let y = wet[i]; y / (1.0 + 0.25 * y.abs()) }
                        _ => distort(Character::Aggressive, wet[i] as f32, 9.0) as f64 * 0.52,
                    };
                    self.dull[i] += (y - self.dull[i]) * dull;
                    wet[i] = self.dull[i] * up;
                }
            }
            self.fed = wet.map(|v| soft((v * loud) as f32, 3.0) as f64);
            *v = std::array::from_fn(|i| rest[i] + part[i] + (wet[i] - part[i]) * mix);
        }
    }
}

struct Jet {
    line: Line,
    ways: Glide,
    turn: f64,
    slow: f64,
    dull: Pair2,
    vol: [f64; 3],
    on: bool,
}
impl Jet {
    fn run(&mut self, x: &mut [Pair2], f: &Flanger, k: &Clock, pos: bool) {
        if !f.on {
            if self.on {
                (self.on, self.ways.on, self.dull) = (false, false, [0.0; 2]);
                self.line.clear();
            }
            return;
        }
        let want = [f.dry as f64, f.wet as f64, f.cross as f64];
        if !self.on {
            (self.on, self.vol) = (true, want);
        }
        let (n, m) = (x.len(), (f.layers.round() as usize).clamp(1, 8));
        let secs = n as f64 / k.rate;
        self.turn = if f.sync && pos { k.step / f.steps as f64 } else { self.turn + if f.sync { n as f64 / k.frames / f.steps as f64 } else { f.rate as f64 * secs } };
        self.slow += secs;
        let mut to = [0.0; 16];
        for side in 0..2 {
            for i in 0..m {
                let other = i as f64 * f.spread as f64;
                let t = self.turn * (1.0 + 0.21 * other) + i as f64 * 0.382 + side as f64 * f.stereo as f64 / 360.0;
                let (a, b) = (wave(Shape::Sine, t, 0), wave(Shape::Triangle, t, 0));
                let w = a + (b - a) * f.shape as f64;
                // Starts at its shortest.
                let mut far = f.delay as f64 * (1.0 + 0.4 * other) + f.depth as f64 * (0.5 - 0.5 * w);
                if f.character == Character::Vintage {
                    far += 0.00006 * (1.0 + wave(Shape::Drift, self.slow * 2.3, 90 + side as u32));
                }
                to[side * 8 + i] = far * k.rate;
            }
        }
        let (mut far, grow) = self.ways.go(&to, n, k.rate);
        let damp = match f.character {
            Character::Vintage => f.damp.min(7000.0),
            _ => f.damp,
        };
        let dull = if damp >= 20000.0 { 1.0 } else { pole(damp as f64, k.rate) };
        // What goes round makes it louder, which is taken back.
        let ring = (1.0 - (f.feedback as f64).powi(2)).sqrt();
        let shares = [1.0 / m as f64, (m as f64).sqrt() * ring];
        let end: [f64; 3] = std::array::from_fn(|i| toward(self.vol[i], want[i], secs));
        let step: [f64; 3] = std::array::from_fn(|i| (end[i] - self.vol[i]) / n as f64);
        for v in x {
            let mut wet = [0.0; 2];
            for side in 0..2 {
                for i in 0..m {
                    let at = side * 8 + i;
                    far[at] += grow[at];
                    // One frame less, because the newest is not in the line yet.
                    wet[side] += self.line.back(far[at] - 1.0)[side];
                }
                let y = wet[side] * shares[0];
                self.dull[side] += (y - self.dull[side]) * dull;
                wet[side] = self.dull[side];
            }
            let back = wet.map(|y| {
                let y = y * f.feedback as f64;
                match f.character {
                    Character::Clean => y,
                    Character::Warm => soft(y as f32, 0.9) as f64,
                    Character::Vintage => y / (1.0 + 0.3 * y.abs()),
                    Character::Aggressive => (y * (1.0 + 0.35 * y * y / (1.0 + y * y))).clamp(-1.2, 1.2) * if y.abs() < 0.7 { 1.0 } else { 0.97 },
                }
            });
            self.line.push([v[0] + back[0], v[1] + back[1]]);
            for i in 0..3 {
                self.vol[i] += step[i];
            }
            let [dry, loud, cross] = self.vol;
            *v = std::array::from_fn(|i| v[i] * dry + (wet[i] * loud + wet[1 - i] * cross) * shares[1]);
        }
        self.vol = end;
    }
}

#[derive(Clone, Copy)]
struct Swirl {
    z: [Pair2; 24],
    a: [Pair2; 24],
    last: Pair2,
    turn: f64,
    m: usize,
    on: bool,
    sweep: Pair2,
}
impl Swirl {
    fn new() -> Swirl {
        Swirl { z: [[0.0; 2]; 24], a: [[0.0; 2]; 24], last: [0.0; 2], turn: 0.0, m: 0, on: false, sweep: [0.0; 2] }
    }
    fn run(&mut self, x: &mut [Pair2], p: &Phaser, k: &Clock, pos: bool) {
        if !p.on {
            self.on = false;
            return;
        }
        let m = (p.stages.round() as usize).clamp(1, 24);
        let fresh = !self.on;
        if fresh || m != self.m {
            *self = Swirl { turn: self.turn, on: true, m, ..Swirl::new() };
        }
        let n = x.len() as f64;
        self.turn = if p.sync && pos { k.step / p.steps as f64 } else { self.turn + if p.sync { n / k.frames / p.steps as f64 } else { p.rate as f64 * n / k.rate } };
        let mut to = self.a;
        let span = p.high as f64 / p.low as f64;
        for side in 0..2 {
            let w = 0.5 + 0.5 * wave(p.shape, self.turn + side as f64 * p.stereo as f64 / 360.0, 3);
            // A lamp lights up faster than it goes out.
            let w = if p.character == Character::Vintage { w.powf(1.6) } else { w };
            self.sweep[side] = if fresh { w } else { self.sweep[side] + (w - self.sweep[side]) * (1.0 - (-n / k.rate / 0.002).exp()) };
            let hz = p.low as f64 * span.powf(self.sweep[side]);
            let mut done = 0.0;
            for i in 0..m {
                let mut off = if m > 1 { (i as f64 / (m - 1) as f64 * 2.0 - 1.0) * p.spread as f64 * 1.5 } else { 0.0 };
                if p.character == Character::Vintage {
                    off += [-0.9, 0.7, -0.35, 0.55][i % 4];
                }
                if i == 0 || off != 0.0 || p.spread > 0.0 {
                    let g = warp((hz * 2f64.powf(off)).clamp(10.0, k.rate * 0.46), k.rate);
                    done = (g - 1.0) / (g + 1.0);
                }
                to[i][side] = done;
            }
        }
        if fresh {
            self.a = to;
        }
        let from = self.a;
        let loud = db(p.level) as f64;
        let ring = (1.0 - (p.feedback as f64).powi(2)).sqrt();
        for (j, v) in x.iter_mut().enumerate() {
            let t = (j + 1) as f64 / n;
            for c in 0..2 {
                let back = self.last[c] * p.feedback as f64;
                let back = match p.character {
                    Character::Clean => back,
                    Character::Warm => soft(back as f32, 0.9) as f64,
                    Character::Vintage => back / (1.0 + 0.3 * back.abs()),
                    Character::Aggressive => (back * (1.0 + 0.35 * back * back / (1.0 + back * back))).clamp(-1.2, 1.2) * if back.abs() < 0.7 { 1.0 } else { 0.97 },
                };
                let mut y = v[c] + back;
                for i in 0..m {
                    let a = from[i][c] + (to[i][c] - from[i][c]) * t;
                    let o = a * y + self.z[i][c];
                    self.z[i][c] = y - a * o;
                    y = o;
                }
                self.last[c] = y;
                v[c] = (v[c] + (y * ring - v[c]) * p.mix as f64) * loud;
            }
        }
        self.a = to;
    }
}

/// Two chains whose outputs are a quarter turn apart at every frequency.
#[derive(Clone, Copy, Default)]
struct Quarter {
    z: [[[f64; 4]; 4]; 2],
    late: f64,
}
impl Quarter {
    const C: [[f64; 4]; 2] = [
        [0.692_387_8, 0.936_065_432_295_9, 0.988_229_522_686, 0.998_748_845_273_7],
        [0.402_192_116_242_6, 0.856_171_088_242, 0.972_290_954_565_1, 0.995_288_479_127_8],
    ];
    fn run(&mut self, x: f64) -> [f64; 2] {
        let mut out = [0.0; 2];
        for (n, o) in out.iter_mut().enumerate() {
            let mut y = x;
            for (c, z) in Self::C[n].iter().zip(&mut self.z[n]) {
                // What went in and came out, one and two frames ago.
                let new = c * c * (y + z[3]) - z[1];
                *z = [y, z[0], new, z[2]];
                y = new;
            }
            *o = y;
        }
        let a = std::mem::replace(&mut self.late, out[0]);
        [a, out[1]]
    }
}
struct Mover2 {
    parts: [Quarter; 2],
    turn: Pair2,
    slow: f64,
    line: Line,
    low: Pair2,
    on: bool,
}
impl Mover2 {
    fn run(&mut self, x: &mut [Pair2], s: &Shift, k: &Clock) {
        if !s.on {
            if self.on {
                (self.on, self.parts, self.low) = (false, Default::default(), [0.0; 2]);
                self.line.clear();
            }
            return;
        }
        self.on = true;
        self.slow += x.len() as f64 / k.rate;
        let mut hz = s.amount as f64;
        if s.character == Character::Vintage {
            hz *= 1.0 + 0.03 * wave(Shape::Drift, self.slow * 0.9, 21);
        }
        let way = match s.kind {
            ShiftKind::Up | ShiftKind::Ring => [1.0, 1.0],
            ShiftKind::Down => [-1.0, -1.0],
            ShiftKind::Apart => [1.0, -1.0],
        };
        let cut = pole(s.low_cut as f64, k.rate);
        let back = (s.delay as f64 * k.rate).max(2.0);
        for v in x {
            let fed = if s.feedback > 0.0 { self.line.back(back).map(|v| v * s.feedback as f64) } else { [0.0; 2] };
            let mut wet = [0.0; 2];
            for c in 0..2 {
                let mut high = v[c];
                let mut under = 0.0;
                if s.low_cut > 20.0 {
                    self.low[c] += (v[c] - self.low[c]) * cut;
                    (under, high) = (self.low[c], v[c] - self.low[c]);
                }
                let y = high + fed[c];
                let [i, q] = self.parts[c].run(y);
                let (sin, cos) = (self.turn[c] * TAU64).sin_cos();
                let mut y = if s.kind == ShiftKind::Ring { i * cos * std::f64::consts::SQRT_2 } else { i * cos + q * sin };
                y = match s.character {
                    Character::Clean => y,
                    Character::Warm => soft(y as f32, 1.3) as f64 * 1.02,
                    Character::Vintage => y / (1.0 + 0.2 * y.abs()) * 1.03,
                    Character::Aggressive => distort(Character::Aggressive, y as f32, 9.0) as f64 * 0.5,
                };
                wet[c] = y;
                self.turn[c] = (self.turn[c] + hz * way[c] / k.rate).rem_euclid(1.0);
                v[c] += (y + under - v[c]) * s.mix as f64;
            }
            self.line.push(wet.map(|v| soft(v as f32, 4.0) as f64));
        }
    }
}

struct Hand {
    is: Option<Trick>,
    at: Pair2,
    open: f64,
    foot: Foot,
    strips: [Strip; 3],
    vowel: Part,
    grain: Repeater,
    line: Line,
    held: Pair2,
    phase: f64,
    gain: f64,
    turn: f64,
    /// How strong the sound was lately before and after, and what evens that out.
    power: Pair2,
    even: f64,
}
impl Hand {
    fn run(&mut self, x: &mut [Pair2], h: &Touch, k: &Clock) {
        if !h.on && self.open == 0.0 {
            if self.is.is_some() {
                self.reset();
            }
            return;
        }
        if self.is != Some(h.kind) {
            self.reset();
            (self.is, self.at) = (Some(h.kind), [h.x as f64, h.y as f64]);
        }
        let n = x.len();
        let secs = n as f64 / k.rate;
        let by = if h.smooth > 0.0 { 1.0 - (-secs / (h.smooth as f64 * 0.4)).exp() } else { 1.0 };
        self.at[0] += (h.x as f64 - self.at[0]) * by;
        self.at[1] += (h.y as f64 - self.at[1]) * by;
        let [px, py] = self.at;
        let (fx, fy) = (px as f32, py as f32);
        let ease = 1.0 - (-secs / 0.002).exp();
        let rate = (k.rate / (h.steps as f64 * k.frames)) as f32;
        let clean = Character::Clean;
        let mut wet = [[0.0; 2]; SLICE];
        let wet = &mut wet[..n];
        wet.copy_from_slice(x);
        let r = k.rate;
        match h.kind {
            Trick::Distort => {
                wet.iter_mut().for_each(|v| *v = v.map(|v| distort(clean, v as f32, fx * 48.0) as f64));
                self.strips[0].run(wet, &high_cut(700.0 * 28.0f32.powf(fy), Slope::S12), clean, r, ease);
            }
            Trick::LoFi => {
                let step = 0.012f64.powf(px);
                let steps = 2f64.powf(15.0 - 12.5 * px);
                for v in wet.iter_mut() {
                    self.phase += step;
                    if self.phase >= 1.0 {
                        self.phase -= 1.0;
                        self.held = v.map(|v| (v * steps).round() / steps);
                    }
                    *v = self.held;
                }
                self.strips[0].run(wet, &high_cut(20000.0 * 0.03f32.powf(fy), Slope::S12), clean, r, ease);
            }
            Trick::Flanger | Trick::Phaser => {
                let kind = if h.kind == Trick::Flanger { Pedal::Flanger } else { Pedal::Phaser };
                let p = Stomp { on: true, kind, rate: rate.clamp(0.001, 40.0), depth: fx, feedback: fy * 0.92, mix: 0.5, freq: 800.0, ..Stomp::default() };
                self.foot.run(wet, &p, r, ease);
            }
            Trick::Filter => {
                let q = 0.7071 * 18f32.powf(fy);
                let (low, high) = ((1.0 - fx * 2.0).max(0.0), (fx * 2.0 - 1.0).max(0.0));
                let a = band(CurveKind::HighCut, Slope::S24, 20000.0 * 0.004f32.powf(low), 0.0, q);
                let b = band(CurveKind::LowCut, Slope::S24, 20.0 * 400f32.powf(high), 0.0, q);
                self.strips[0].run(wet, &crate::eqfilter::CurveBand { on: low > 0.0, ..a }, clean, r, ease);
                self.strips[1].run(wet, &crate::eqfilter::CurveBand { on: high > 0.0, ..b }, clean, r, ease);
            }
            Trick::Echo => {
                let time = ((h.steps as f64 * k.frames / r) as f32).clamp(0.01, 1.0);
                let p = Stomp { on: true, kind: Pedal::Echo, time, feedback: fx * 0.92, high_cut: 700.0 * 28.0f32.powf(fy), low_cut: 150.0, mix: 0.45, level: 2.0, ..Stomp::default() };
                self.foot.run(wet, &p, r, ease);
            }
            Trick::Room => {
                let p = Stomp { on: true, kind: Pedal::Room, decay: 0.2 * 40f32.powf(fx), mix: fy, low_cut: 120.0, ..Stomp::default() };
                self.foot.run(wet, &p, r, ease);
            }
            Trick::Stereo => {
                let side = px * 2.0 - 1.0;
                let up = fy * 2.0 - 1.0;
                for v in wet.iter_mut() {
                    self.line.push(*v);
                    // The far ear hears it later and quieter.
                    let l = self.line.back(1.0 + side.max(0.0) * 0.0006 * r)[0] * (1.0 - 0.85 * side.max(0.0));
                    let rr = self.line.back(1.0 + (-side).max(0.0) * 0.0006 * r)[1] * (1.0 - 0.85 * (-side).max(0.0));
                    *v = [l, rr];
                }
                self.strips[0].run(wet, &band(CurveKind::Bell, Slope::S12, 7800.0, up * 9.0, 1.4), clean, r, ease);
                self.strips[1].run(wet, &shelf(CurveKind::LowShelf, 400.0, -up * 4.0), clean, r, ease);
                self.strips[2].run(wet, &shelf(CurveKind::HighShelf, 3000.0, up.min(0.0) * 6.0), clean, r, ease);
            }
            Trick::Trance => {
                let long = h.steps as f64 * k.frames;
                let up = 1.0 - (-1.0 / (0.001 * r)).exp();
                let down = 1.0 - (-1.0 / ((0.001 + 0.35 * px * px) * long).max(0.001 * r)).exp();
                for (i, v) in wet.iter_mut().enumerate() {
                    let t = ((k.step + i as f64 / k.frames) / h.steps as f64).fract();
                    let to = if t < 0.5 { 1.0 } else { 0.0 };
                    self.gain += (to - self.gain) * if to > self.gain { up } else { down };
                    *v = v.map(|v| v * (1.0 - py * (1.0 - self.gain)));
                }
            }
            Trick::Grain => {
                let s = Stutter {
                    on: true, hits: false, reverse: false, steps: (h.steps * 0.5 * 0.06f32.powf(1.0 - fx)).max(0.02), every: h.steps, wait: 0.0, repeats: 64.0,
                    chance: 1.0, pitch: (fy * 2.0 - 1.0) * 12.0, climb: 0.0, fade: 0.0, length: 1.0, mix: 1.0,
                };
                self.grain.run(wet, &s, k);
            }
            Trick::Vowel => {
                let u = Unit {
                    on: true, kind: UnitKind::Vowel, vowel: fx * 4.0, cutoff: 600.0 * 3f32.powf(fy), resonance: 0.35, drive: 15.0, character: Character::Warm, ..Unit::default()
                };
                self.vowel.run(wet, &u, k.rate as f32, ease);
                wet.iter_mut().for_each(|v| *v = v.map(|v| v * 1.3));
            }
            Trick::Ring => {
                let step = 20.0 * 250f64.powf(px) / r;
                for v in wet.iter_mut() {
                    let c = (self.turn * TAU64).cos() * std::f64::consts::SQRT_2;
                    self.turn = (self.turn + step).fract();
                    // High tones sound louder for the same strength.
                    *v = v.map(|v| v + (v * c * (1.0 - 0.4 * px) - v) * py);
                }
            }
        }
        // What distorts would be far louder, so it is made as loud as the sound that comes in.
        if matches!(h.kind, Trick::Distort | Trick::LoFi | Trick::Vowel) {
            let slow = 1.0 - (-secs / 0.15).exp();
            let strong = |x: &[Pair2]| x.iter().flatten().map(|v| v * v).sum::<f64>();
            let now = [strong(x), strong(wet)];
            if now[0] > self.power[0] * 0.01 {
                (0..2).for_each(|i| self.power[i] += (now[i] - self.power[i]) * slow);
            }
            let to = if self.power[1] > 1e-12 { (self.power[0] / self.power[1]).sqrt().clamp(0.02, 4.0) } else { self.even };
            let grow = (to - self.even) / n as f64;
            for w in wet.iter_mut() {
                self.even += grow;
                *w = w.map(|w| w * self.even);
            }
            self.even = to;
        }
        let speed = 1.0 / (0.004 * r);
        for (v, w) in x.iter_mut().zip(wet) {
            self.open = if h.on { (self.open + speed).min(1.0) } else { (self.open - speed).max(0.0) };
            let m = self.open * h.mix as f64;
            *v = std::array::from_fn(|i| v[i] + (w[i] - v[i]) * m);
        }
    }
    fn reset(&mut self) {
        self.foot.reset();
        self.vowel.reset();
        self.grain.reset();
        self.line.clear();
        (self.is, self.strips, self.held, self.phase, self.gain) = (None, Default::default(), [0.0; 2], 1.0, 1.0);
        (self.power, self.even) = ([0.0; 2], 1.0);
    }
}

pub struct Player {
    rate: f32,
    mover: Mover,
    /// How far it is when the song stands still, in steps.
    free: f64,
    reel: Reel,
    stutter: Repeater,
    gate: Gate,
    chorus: Ensemble,
    flanger: Jet,
    phaser: Swirl,
    shift: Mover2,
    hand: Hand,
    vol: Option<[f64; 3]>,
}
impl Player {
    pub fn new(rate: f32) -> Player {
        let n = |secs: f32| (rate * secs) as usize;
        Player {
            rate,
            mover: Mover::new(),
            free: 0.0,
            reel: Reel::new(n(MEMORY)),
            stutter: Repeater::new(n(4.0)),
            gate: Gate::default(),
            chorus: Ensemble { line: Line::new(n(0.1)), ways: Glide::default(), turn: [0.0; 4], low: Default::default(), dull: [0.0; 2], fed: [0.0; 2], on: false },
            flanger: Jet { line: Line::new(n(0.13)), ways: Glide::default(), turn: 0.0, slow: 0.0, dull: [0.0; 2], vol: [0.0; 3], on: false },
            phaser: Swirl::new(),
            shift: Mover2 { parts: Default::default(), turn: [0.0; 2], slow: 0.0, line: Line::new(n(1.02)), low: [0.0; 2], on: false },
            hand: Hand {
                is: None,
                at: [0.5; 2],
                open: 0.0,
                foot: Foot::new(n(1.02)),
                strips: Default::default(),
                vowel: Part::new(rate),
                grain: Repeater::new(n(4.0)),
                line: Line::new(64),
                held: [0.0; 2],
                phase: 1.0,
                gain: 1.0,
                turn: 0.0,
                power: [0.0; 2],
                even: 1.0,
            },
            vol: None,
        }
    }
    pub fn clear(&mut self) {
        self.mover = Mover::new();
        self.reel.clear();
        self.stutter.reset();
        self.gate = Gate::default();
        (self.chorus.on, self.flanger.on, self.shift.on) = (false, false, false);
        for l in [&mut self.chorus.line, &mut self.flanger.line, &mut self.shift.line] {
            l.clear();
        }
        (self.chorus.ways.on, self.chorus.fed, self.chorus.dull) = (false, [0.0; 2], [0.0; 2]);
        (self.flanger.ways.on, self.flanger.dull, self.flanger.turn, self.chorus.turn) = (false, [0.0; 2], 0.0, [0.0; 4]);
        (self.shift.parts, self.phaser) = (Default::default(), Swirl::new());
        self.hand.reset();
        self.hand.open = 0.0;
        (self.vol, self.free) = (None, 0.0);
    }
    pub fn run(&mut self, buf: &mut [[f32; 2]], fx: &Movement, s: &Scene) -> bool {
        let mut pos = s.pos;
        for part in buf.chunks_mut(SLICE) {
            self.mover.step(&fx.motion, part, self.rate, pos, s.ticks);
            let mut sound = fx.sound;
            fx.motion.bend(&self.mover.now, |to, by| {
                if let Some(k) = sound.knob(to) {
                    nudge(k, by);
                }
            });
            self.slice(part, fx, &sound, pos, s.ticks);
            pos = pos.map(|p| p + s.ticks * part.len() as f64);
        }
        true
    }
    fn slice(&mut self, buf: &mut [[f32; 2]], fx: &Movement, s: &MoveSound, pos: Option<f64>, ticks: f64) {
        let n = buf.len();
        let rate = self.rate as f64;
        // At a hundred beats a minute where no tempo is known.
        let frames = if ticks > 0.0 { STEP as f64 / ticks } else { rate * 0.15 };
        let step = pos.map_or(self.free, |p| p / STEP as f64);
        self.free = step + n as f64 / frames;
        let k = Clock { step, frames, rate, hit: self.mover.hit };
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
        let playing = pos.is_some();
        self.reel.run(wet, fx, &s.tape, if s.chop.link { s.chop.slot } else { s.tape.slot }, &k);
        if s.stutter.on {
            self.stutter.run(wet, &s.stutter, &k);
        } else {
            self.stutter.reset();
        }
        self.gate.run(wet, fx, &s.chop, &k);
        self.chorus.run(wet, &s.chorus, &k, playing);
        self.flanger.run(wet, &s.flanger, &k, playing);
        self.phaser.run(wet, &s.phaser, &k, playing);
        self.shift.run(wet, &s.shift, &k);
        self.hand.run(wet, &s.touch, &k);
        for (w, f) in wet.iter().zip(buf) {
            vol[1] += grow[1];
            vol[2] += grow[2];
            for c in 0..2 {
                let o = f[c] as f64;
                f[c] = if vol[2] == 1.0 { w[c] * vol[1] } else { (o + (w[c] - o) * vol[2]) * vol[1] } as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::check::*;
    use super::*;
    use crate::sounds::{Effect, FxKind};
    use serde_json::{Value, json};

    fn fx(v: Value) -> Effect {
        set(FxKind::Movement, v)
    }
    fn far(a: &[[f32; 2]], b: &[[f32; 2]]) -> f32 {
        a.iter().zip(b).map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs())).fold(0.0, f32::max)
    }

    #[test]
    fn a_new_one_changes_nothing() {
        let x = noise(9000);
        assert_eq!(play(&fx(json!({})), &x, true), x);
        // Slot 1 of both sets, and what is turned right down.
        let e = fx(json!({"tape.on": true, "chop.on": true, "chorus.on": true, "chorus.mix": 0, "phaser.on": true, "phaser.mix": 0,
            "flanger.on": true, "flanger.wet": 0, "shift.on": true, "shift.mix": 0, "stutter.on": true, "stutter.chance": 0, "touch.on": true, "touch.mix": 0}));
        let off = far(&play(&e, &x, true), &x);
        assert!(off < 1e-6, "{off}");
    }

    #[test]
    fn time_patterns_play_what_they_draw() {
        // A flat line below the top is an exact echo in the past.
        let x = noise(STEPS * 20);
        let e = fx(json!({"tape.on": true, "tape.slot": 2, "time.2": "0:0.875 1:0.875", "tape.smooth": 0}));
        let y = play(&e, &x, true);
        let late = STEPS * 4;
        let off = far(&y[late + 500..], &x[500..x.len() - late]);
        assert!(off < 1e-5, "four steps back: {off}");
        // Half speed: a tone an octave lower.
        let x = tone(800.0, 0.5, 2.0);
        let y = play(&fx(json!({"tape.on": true, "tape.slot": 2, "time.2": "0:1 1:0.75"})), &x, true);
        let at = |hz: f64| at_hz(&y[..80000], hz)[0];
        near(at(400.0), 0.5, 0.01, "half speed");
        assert!(at(800.0) < 0.002, "{}", at(800.0));
        // Hold repeats the last beat.
        let x = noise(STEPS * 24);
        let mut p = FxState::new(1, FxKind::Movement, RATE);
        let mut y = x.clone();
        let ticks = STEP as f64 / STEPS as f64;
        for (i, b) in y.chunks_mut(480).enumerate() {
            let e = fx(json!({"tape.on": true, "tape.hold": i * 480 >= STEPS * 8, "tape.hold_steps": 4, "tape.start": "Beat", "tape.smooth": 0}));
            p.run(b, &e, &Scene { rate: RATE, bpm: 125.0, pos: Some(i as f64 * 480.0 * ticks), ticks, key: &[] });
        }
        for turn in [8, 12, 16, 20] {
            let off = far(&y[STEPS * turn + 10..STEPS * (turn + 4) - 10], &x[STEPS * 4 + 10..STEPS * 8 - 10]);
            let off = off.min(far(&y[STEPS * turn + 10..STEPS * (turn + 4) - 10], &x[STEPS * 4 + 9..STEPS * 8 - 11])).min(far(&y[STEPS * turn + 10..STEPS * (turn + 4) - 10], &x[STEPS * 4 + 11..STEPS * 8 - 9]));
            assert!(off < 1e-3, "turn {turn}: {off}");
        }
    }

    #[test]
    fn a_stutter_repeats_the_slice() {
        let x = noise(STEPS * 16);
        let e = fx(json!({"stutter.on": true, "stutter.steps": 1, "stutter.every": 16, "stutter.wait": 4, "stutter.repeats": 6}));
        let y = play(&e, &x, true);
        assert!(far(&y[..STEPS * 5 - 80], &x[..STEPS * 5 - 80]) < 1e-6, "before");
        for turn in 5..11 {
            let off = far(&y[STEPS * turn + 80..STEPS * (turn + 1) - 80], &x[STEPS * 4 + 80..STEPS * 5 - 80]);
            assert!(off < 2e-3, "{turn}: {off}");
        }
        assert!(far(&y[STEPS * 11 + 80..], &x[STEPS * 11 + 80..]) < 1e-6, "after");
        // An octave up doubles a tone.
        let e = fx(json!({"stutter.on": true, "stutter.steps": 2, "stutter.every": 64, "stutter.wait": 0, "stutter.repeats": 64, "stutter.pitch": 12}));
        let y = play(&e, &tone(500.0, 0.5, 2.0), true);
        assert!(at_hz(&y, 1000.0)[0] > 0.3 && at_hz(&y, 500.0)[0] < 0.02, "{:?}", at_hz(&y, 1000.0));
    }

    #[test]
    fn a_chop_follows_its_pattern() {
        let x = vec![[0.5; 2]; STEPS * 16];
        let e = fx(json!({"chop.on": true, "chop.slot": 5, "volume.5": "steps 1 0 0.5 0", "chop.steps": 4, "chop.attack": 0, "chop.release": 0}));
        let y = play(&e, &x, true);
        for (i, want) in [1.0, 0.0, 0.5, 0.0, 1.0].into_iter().enumerate() {
            near(y[STEPS * i + STEPS / 2][0] as f64, want * 0.5, 1e-4, &format!("step {i}"));
        }
        // The next one waits for the bar, and 'Next' goes on by itself.
        let e = |slot: i32| fx(json!({"chop.on": true, "chop.slot": slot, "chop.start": "Bar", "volume.2": "0:1 1:1", "volume.3": "0:0.25 1:0.25", "chop.attack": 0, "chop.release": 0}));
        let mut p = FxState::new(1, FxKind::Movement, RATE);
        let mut y = vec![[0.5f32; 2]; STEPS * 40];
        let ticks = STEP as f64 / STEPS as f64;
        for (i, b) in y.chunks_mut(480).enumerate() {
            let slot = if i * 480 < STEPS * 5 { 2 } else { 3 };
            p.run(b, &e(slot), &Scene { rate: RATE, bpm: 125.0, pos: Some(i as f64 * 480.0 * ticks), ticks, key: &[] });
        }
        assert_eq!((y[STEPS * 15][0], y[STEPS * 17][0]), (0.5, 0.125));
        let e = fx(json!({"chop.on": true, "chop.slot": 2, "chop.again": true, "chop.then": "Next", "volume.2": "0:1 1:1", "volume.3": "0:0.25 1:0.25", "chop.steps": 4, "chop.attack": 0, "chop.release": 0}));
        let y = play(&e, &vec![[0.5; 2]; STEPS * 8], true);
        assert_eq!((y[STEPS * 3][0], y[STEPS * 6][0]), (0.5, 0.125));
    }

    #[test]
    fn a_shifter_moves_by_exactly_that_many_hz() {
        for (hz, by) in [(300.0, 7.0), (1000.0, 430.0), (5000.0, 55.0)] {
            let y = play(&fx(json!({"shift.on": true, "shift.amount": by})), &tone(hz, 0.5, 1.5), true);
            near(at_hz(&y, hz + by)[0], 0.5, 0.01, "up");
            let other = to_db(at_hz(&y, hz - by)[0] / 0.5);
            assert!(other < -35.0, "{hz} {by}: {other}");
            let y = play(&fx(json!({"shift.on": true, "shift.amount": by, "shift.kind": "Down"})), &tone(hz, 0.5, 1.5), true);
            near(at_hz(&y, hz - by)[0], 0.5, 0.01, "down");
        }
    }

    #[test]
    fn a_phaser_has_its_notches_where_the_knobs_say() {
        // Two stages without movement cancel where both turn by half a circle together: at their frequency.
        let e = fx(json!({"phaser.on": true, "phaser.stages": 2, "phaser.low": 900, "phaser.high": 900, "phaser.feedback": 0, "phaser.mix": 0.5}));
        let g = gain(&e, 900.0)[0];
        assert!(g < -40.0, "{g}");
        // A still flanger of one millisecond cancels 500 Hz.
        let e = fx(json!({"flanger.on": true, "flanger.delay": 0.001, "flanger.depth": 0, "flanger.feedback": 0, "flanger.wet": 1}));
        let g = gain(&e, 500.0)[0];
        assert!(g < -40.0, "{g}");
        near(gain(&e, 1000.0)[0], 6.02, 0.05, "flanger peak");
    }

    #[test]
    fn everything_sounds_and_nothing_runs_away() {
        let x = music(3.0);
        let goal = loud(&x);
        let mut seen: Vec<(String, Vec<[f32; 2]>)> = vec![];
        for (head, base) in [
            ("chorus", json!({"chorus.on": true})), ("flanger", json!({"flanger.on": true, "flanger.feedback": 0.8})),
            ("phaser", json!({"phaser.on": true, "phaser.feedback": 0.8})), ("shift", json!({"shift.on": true, "shift.amount": 40})),
        ] {
            for c in ["Clean", "Warm", "Vintage", "Aggressive"] {
                let mut v = base.clone();
                v[format!("{head}.character")] = json!(c);
                let y = play(&fx(v), &x, true);
                println!("MOVE {head} {c}: {:+.2} peak {:.2}", loud(&y) - goal, peak(&y));
                near(loud(&y), goal, 4.5, &format!("{head} {c}"));
                seen.push((format!("{head} {c}"), y));
            }
        }
        let mut bad = vec![];
        for t in ["Distort", "LoFi", "Flanger", "Phaser", "Filter", "Echo", "Room", "Stereo", "Trance", "Grain", "Vowel", "Ring"] {
            for (px, py) in [(0.3, 0.6), (0.9, 0.9), (0.0, 0.0), (1.0, 1.0)] {
                let y = play(&fx(json!({"touch.on": true, "touch.kind": t, "touch.x": px, "touch.y": py})), &x, true);
                println!("PAD {t} {px} {py}: {:+.2} peak {:.2}", loud(&y) - goal, peak(&y));
                if loud(&y) - goal > 4.0 || peak(&y) > 3.0 {
                    bad.push(format!("{t} {px} {py}"));
                }
                if px == 0.3 {
                    seen.push((t.into(), y));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
        for i in 0..seen.len() {
            for j in 0..i {
                let d = far(&seen[i].1, &seen[j].1);
                assert!(d > 0.01, "{} and {} are the same", seen[i].0, seen[j].0);
            }
        }
    }

    #[test]
    fn it_never_blows_up() {
        torture(FxKind::Movement, 60, 24.0);
    }

    /// Switching parts on and off while a low tone plays must not click.
    #[test]
    fn switches_do_not_click() {
        for (v, most) in [(json!({"touch.kind": "Filter", "touch.x": 0.2}), 0.02), (json!({"touch.kind": "Echo"}), 0.02), (json!({"touch.kind": "Grain", "touch.x": 0.9}), 0.03)] {
            let mut p = FxState::new(1, FxKind::Movement, RATE);
            let mut y = tone(100.0, 0.5, 1.0);
            for (i, b) in y.chunks_mut(480).enumerate() {
                let mut v = v.clone();
                v["touch.on"] = json!(i / 20 % 2 == 1);
                p.run(b, &fx(v), &Scene { rate: RATE, bpm: 125.0, pos: None, ticks: STEP as f64 / STEPS as f64, key: &[] });
            }
            let jump = y.windows(3).map(|w| (w[2][0] - 2.0 * w[1][0] + w[0][0]).abs()).fold(0.0, f32::max);
            assert!(jump < most, "{v}: {jump}");
        }
    }
}
