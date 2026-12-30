//! The sound of Stereo and volume. Nothing here allocates after construction.

use super::bass::distort;
use super::distortion::{Line, Pair2, low_cut, pole};
use super::eqfilter::{Cell, Section, Strip, level, tint, toward, warp};
use super::movement::{Glide, wave};
use super::moves::Mover;
use super::*;
use crate::bass::Character;
use crate::eqfilter::{CurveBand, Side, Slope};
use crate::motion::Shape;
use crate::moves::nudge;
use crate::parts::Parts;
use crate::stereo::{Aim, Hear, Law, Spread, Stereo, StereoSound, When, Wide};

/// Delays one side by whole frames, blending from one length to the next.
#[derive(Clone, Copy, Default)]
struct Late {
    now: usize,
    old: usize,
    fade: f64,
}

struct Sides {
    line: Line,
    late: [Late; 2],
    turn: [Option<f64>; 2],
    z: Pair2,
}
impl Sides {
    fn run(&mut self, x: &mut [Pair2], s: &StereoSound, rate: f64) {
        let c = &s.cross;
        let want = [c.left_delay, c.right_delay].map(|d| (d as f64 * rate).round() as usize);
        let speed = 1.0 / (0.008 * rate);
        for (l, w) in self.late.iter_mut().zip(want) {
            if l.fade <= 0.0 && l.now != w {
                (l.old, l.now, l.fade) = (l.now, w, 1.0);
            }
        }
        let still = self.late.iter().all(|l| l.now == 0 && l.fade <= 0.0);
        for v in x.iter_mut() {
            self.line.push(*v);
            if still {
                continue;
            }
            for (i, l) in self.late.iter_mut().enumerate() {
                let at = |n: usize| if n == 0 { v[i] } else { self.line.back(n as f64)[i] };
                let mut y = at(l.now);
                if l.fade > 0.0 {
                    y += (at(l.old) - y) * l.fade;
                    l.fade -= speed;
                }
                v[i] = y;
            }
        }
        for (i, hz) in [c.left_phase, c.right_phase].into_iter().enumerate() {
            if hz >= 22000.0 {
                self.turn[i] = None;
                continue;
            }
            let g = warp((hz as f64).min(rate * 0.45), rate);
            let to = (g - 1.0) / (g + 1.0);
            let from = *self.turn[i].get_or_insert_with(|| {
                self.z[i] = 0.0;
                to
            });
            let end = from + (to - from) * 0.15;
            let n = x.len() as f64;
            for (j, v) in x.iter_mut().enumerate() {
                let a = from + (end - from) * (j + 1) as f64 / n;
                let y = a * v[i] + self.z[i];
                self.z[i] = v[i] - a * y;
                v[i] = y;
            }
            self.turn[i] = Some(end);
        }
    }
}

/// Turns the middle into something that lies only at the sides.
struct Blur {
    lines: [Line; 4],
    size: f64,
    amount: f64,
    cut: Strip,
    dull: f64,
    turn: f64,
    on: bool,
}
impl Blur {
    /// `x` holds the middle and the side.
    fn run(&mut self, x: &mut [Pair2], s: &Spread, rate: f64, by: f64) {
        let secs = x.len() as f64 / rate;
        if !s.on && self.amount == 0.0 {
            if std::mem::take(&mut self.on) {
                self.lines.iter_mut().for_each(Line::clear);
                (self.cut, self.dull) = (Strip::default(), 0.0);
            }
            return;
        }
        if !self.on {
            (self.on, self.size) = (true, s.size as f64);
        }
        self.size += (s.size as f64 - self.size) * (by * 0.1);
        let to = toward(self.amount, if s.on { s.amount as f64 } else { 0.0 }, secs);
        let grow = (to - self.amount) / x.len() as f64;
        let mut own = [[0.0; 2]; SLICE];
        let own = &mut own[..x.len()];
        for (o, v) in own.iter_mut().zip(x.iter()) {
            *o = [v[0], 0.0];
        }
        self.cut.run(own, &CurveBand { on: s.from > 20.0, ..low_cut(s.from, Slope::S12) }, Character::Clean, rate, by);
        let far = self.size * rate;
        let dull = pole(if s.character == Character::Warm { 3500.0 } else { 7000.0 }, rate);
        self.turn += secs * 0.45;
        let sway = [0.0, 0.5].map(|p| 1.0 + 0.12 * wave(Shape::Sine, self.turn + p, 0));
        for (o, v) in own.iter().zip(x) {
            let mut y = o[0];
            if s.character == Character::Vintage {
                self.lines[0].push([y, 0.0]);
                let two = [0.62, 1.0].map(|k| k * far);
                y = (self.lines[0].back(two[0] * sway[0])[0] - self.lines[0].back(two[1] * sway[1])[0]) * 0.707;
                self.dull += (y - self.dull) * dull;
                y = self.dull * 1.08;
            } else {
                for (l, k) in self.lines.iter_mut().zip([0.257, 0.379, 0.563, 0.829]) {
                    let old = l.back((k * far - 1.0).max(0.0))[0];
                    let new = y - 0.6 * old;
                    l.push([new, 0.0]);
                    y = old + 0.6 * new;
                }
                match s.character {
                    Character::Warm => {
                        self.dull += (y - self.dull) * dull;
                        y = self.dull;
                    }
                    Character::Aggressive => {
                        let hard = distort(Character::Aggressive, y as f32, 10.0) as f64;
                        self.dull += (hard - self.dull) * pole(500.0, rate);
                        y = (hard - 0.5 * self.dull) * 0.81;
                    }
                    _ => {}
                }
            }
            self.amount += grow;
            v[1] += y * self.amount;
        }
        self.amount = to;
    }
}

/// Bass, middle and treble apart, for the width of each. Middle and side take the same turns in time, so what
/// lies left stays left.
#[derive(Clone, Copy, Default)]
struct Zones {
    at: [f64; 2],
    cells: [[Cell; 3]; 2],
    z: [[Pair2; 2]; 10],
    on: bool,
}
impl Zones {
    fn set(&mut self, at: [f64; 2], rate: f64) {
        if at != self.at {
            self.at = at;
            for (c, hz) in self.cells.iter_mut().zip(at) {
                let a = [std::f64::consts::SQRT_2, 1.0];
                *c = [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, -a[0], 1.0]].map(|b| Cell::new(&Section { b, a }, warp(hz, rate)));
            }
        }
    }
    fn run(&mut self, x: Pair2) -> [Pair2; 3] {
        let [lo, hi] = &self.cells;
        let z = &mut self.z;
        let mut two = |c: &Cell, v: Pair2, at: usize| {
            let v = c.run(&mut z[at], v);
            c.run(&mut z[at + 1], v)
        };
        let (low, rest) = (two(&lo[0], x, 0), two(&lo[1], x, 2));
        let (mid, high) = (two(&hi[0], rest, 4), two(&hi[1], rest, 6));
        [hi[2].run(&mut z[8], low), mid, high]
    }
}

pub struct Player {
    rate: f32,
    mover: Mover,
    ways: Glide,
    zones: Zones,
    mono: Strip,
    dc: Pair2,
    sides: Sides,
    blur: Blur,
    /// How strong middle and side were lately, and how far the guard has closed.
    power: Pair2,
    close: f64,
    turn: f64,
    swing: f64,
}
/// The places in `ways`.
const FROM_LEFT: usize = 0;
const FROM_RIGHT: usize = 2;
const MID: usize = 4;
const SIDE: usize = 5;
const ZONES: usize = 6;
const OUT_LEFT: usize = 9;
const OUT_RIGHT: usize = 11;
const MIX: usize = 13;
const WAYS: usize = 14;

impl Player {
    pub fn new(rate: f32) -> Player {
        let n = |secs: f32| (rate * secs) as usize;
        Player {
            rate,
            mover: Mover::new(),
            ways: Glide::default(),
            zones: Zones::default(),
            mono: Strip::default(),
            dc: [0.0; 2],
            sides: Sides { line: Line::new(n(0.52)), late: Default::default(), turn: [None; 2], z: [0.0; 2] },
            blur: Blur { lines: std::array::from_fn(|_| Line::new(n(0.06))), size: 0.012, amount: 0.0, cut: Strip::default(), dull: 0.0, turn: 0.0, on: false },
            power: [0.0; 2],
            close: 1.0,
            turn: 0.0,
            swing: 0.0,
        }
    }
    pub fn clear(&mut self) {
        self.mover = Mover::new();
        (self.ways, self.zones, self.mono, self.dc) = (Glide::default(), Zones::default(), Strip::default(), [0.0; 2]);
        self.sides.line.clear();
        (self.sides.late, self.sides.turn) = (Default::default(), [None; 2]);
        self.blur.lines.iter_mut().for_each(Line::clear);
        (self.blur.cut, self.blur.dull, self.blur.amount, self.blur.turn, self.blur.on) = (Strip::default(), 0.0, 0.0, 0.0, false);
        (self.power, self.close, self.turn, self.swing) = ([0.0; 2], 1.0, 0.0, 0.0);
    }
    pub fn run(&mut self, buf: &mut [[f32; 2]], fx: &Stereo, s: &Scene) -> bool {
        let mut pos = s.pos;
        for part in buf.chunks_mut(SLICE) {
            self.mover.step(&fx.motion, part, self.rate, pos, s.ticks);
            let mut sound = fx.sound;
            fx.motion.bend(&self.mover.now, |to, by| {
                if let Some(k) = sound.knob(to) {
                    nudge(k, by);
                }
            });
            self.slice(part, &sound, pos, s.ticks);
            pos = pos.map(|p| p + s.ticks * part.len() as f64);
        }
        true
    }
    /// Where the automatic movement is, -1 to 1.
    fn swung(&mut self, s: &StereoSound, n: usize, pos: Option<f64>, ticks: f64) -> f64 {
        let (w, secs) = (&s.swing, n as f64 / self.rate as f64);
        if !w.on {
            (self.turn, self.swing) = (0.0, 0.0);
            return 0.0;
        }
        let long = w.steps as f64 * STEP as f64;
        self.turn = match pos {
            Some(p) if w.sync => p / long,
            _ => self.turn + if w.sync && ticks > 0.0 { ticks * n as f64 / long } else { w.rate as f64 * secs },
        };
        let to = wave(w.shape, self.turn + w.phase as f64, 11);
        self.swing += (to - self.swing) * if w.smooth > 0.0 { 1.0 - (-secs / (w.smooth as f64 * 0.4)).exp() } else { 1.0 };
        self.swing * w.amount as f64
    }
    fn slice(&mut self, buf: &mut [[f32; 2]], s: &StereoSound, pos: Option<f64>, ticks: f64) {
        let (n, rate) = (buf.len(), self.rate as f64);
        let by = 1.0 - (-(n as f64) / rate / 0.002).exp();
        let swing = self.swung(s, n, pos, ticks);
        let aim = |a: Aim| if s.swing.to == a { swing } else { 0.0 };
        let (w, c, all) = (&s.wide, &s.cross, &s.whole);

        // Every volume, so that turning one does not crackle.
        let mut to = [0.0; WAYS];
        let own = [level(c.left_level), level(c.right_level)];
        let into = [c.right_into_left as f64, c.left_into_right as f64];
        for side in 0..2 {
            let mut from = [0.0; 2];
            from[side] = own[side];
            from[1 - side] = into[side];
            if all.swap {
                from.swap(0, 1);
            }
            (to[FROM_LEFT + side], to[FROM_RIGHT + side]) = (from[0], from[1]);
        }
        let width = (w.width as f64 * (1.0 + aim(Aim::Width))).clamp(0.0, 2.0);
        (to[MID], to[SIDE]) = (level(w.middle), level(w.sides) * width);
        let zones = if w.bands { [w.low_width, w.middle_width, w.high_width] } else { [1.0; 3] };
        to[ZONES..ZONES + 3].copy_from_slice(&zones.map(|v| v as f64));
        let shake = if s.swing.on && s.swing.to == Aim::Volume { 1.0 - s.swing.amount as f64 * 0.5 + swing * 0.5 } else { 1.0 };
        let loud = level(all.level) * shake.max(0.0);
        let pan = (all.pan as f64 + aim(Aim::Pan)).clamp(-1.0, 1.0);
        let out = placed(pan, all.law);
        for side in 0..2 {
            let on = if all.mute.is(side) { 0.0 } else if all.flip.is(side) { -loud } else { loud };
            to[OUT_LEFT + side] = out[side][0] * on;
            to[OUT_RIGHT + side] = out[side][1] * on;
        }
        to[MIX] = all.mix as f64;
        let (mut g, grow) = self.ways.go(&to, n, rate);
        let step = move |g: &mut [f64; 32], from: usize, to: usize| (from..to).for_each(|i| g[i] += grow[i]);

        let mut x = [[0.0f64; 2]; SLICE];
        let x = &mut x[..n];
        for (x, b) in x.iter_mut().zip(buf.iter()) {
            *x = b.map(|v| v as f64);
        }
        if all.centre {
            let slow = pole(5.0, rate);
            for v in x.iter_mut() {
                for c in 0..2 {
                    self.dc[c] += (v[c] - self.dc[c]) * slow;
                    v[c] -= self.dc[c];
                }
            }
        }
        if c.when == When::First {
            self.sides.run(x, s, rate);
        }
        for v in x.iter_mut() {
            step(&mut g, 0, MID);
            *v = std::array::from_fn(|i| v[0] * g[FROM_LEFT + i] + v[1] * g[FROM_RIGHT + i]);
        }
        if c.when == When::Mixed {
            self.sides.run(x, s, rate);
        }

        // From here on it is the middle and the side.
        x.iter_mut().for_each(|v| *v = [(v[0] + v[1]) * 0.5, (v[0] - v[1]) * 0.5]);
        self.widen(x, w, &mut g, &grow, rate);
        self.blur.run(x, &s.spread, rate, by);
        let mono = CurveBand { on: w.centre_below > 20.0, side: Side::Right, ..low_cut(w.centre_below, Slope::S24) };
        self.mono.run(x, &mono, Character::Clean, rate, by);
        self.watch(x, s, rate);
        x.iter_mut().for_each(|v| *v = [v[0] + v[1], v[0] - v[1]]);

        if c.when == When::Last {
            self.sides.run(x, s, rate);
        }
        for (v, b) in x.iter().zip(buf) {
            step(&mut g, OUT_LEFT, WAYS);
            let from = b.map(|v| v as f64);
            let y: Pair2 = std::array::from_fn(|i| v[0] * g[OUT_LEFT + i] + v[1] * g[OUT_RIGHT + i]);
            let y: Pair2 = if g[MIX] == 1.0 { y } else { std::array::from_fn(|i| from[i] + (y[i] - from[i]) * g[MIX]) };
            *b = match all.hear {
                Hear::All => y,
                Hear::Middle => [(y[0] + y[1]) * 0.5; 2],
                Hear::Sides => [(y[0] - y[1]) * 0.5, (y[1] - y[0]) * 0.5],
                Hear::Changed => [y[0] - from[0], y[1] - from[1]],
            }
            .map(|v| v as f32);
        }
    }
    fn widen(&mut self, x: &mut [Pair2], w: &Wide, g: &mut [f64; 32], grow: &[f64; 32], rate: f64) {
        if w.bands != self.zones.on {
            self.zones = Zones { on: w.bands, ..Zones::default() };
        }
        if w.bands {
            self.zones.set([w.low as f64, w.high.max(w.low * 1.1) as f64], rate);
        }
        for v in x {
            for i in MID..OUT_LEFT {
                g[i] += grow[i];
            }
            let mut wide = 0.0;
            if w.bands {
                let parts = self.zones.run(*v);
                *v = std::array::from_fn(|c| parts.iter().map(|p| p[c]).sum());
                wide = (0..3).map(|i| parts[i][1] * (g[ZONES + i] - 1.0)).sum();
            }
            let from = v[1];
            let mut side = from + wide;
            let more = side * g[SIDE] - from;
            side = if more == 0.0 || w.character == Character::Clean { from + more } else { from + tint(w.character, more) };
            *v = [v[0] * g[MID], side];
        }
    }
    /// Narrows what would cancel itself out.
    fn watch(&mut self, x: &mut [Pair2], s: &StereoSound, rate: f64) {
        let d = &s.guard;
        if !d.on && self.close == 1.0 {
            self.power = [0.0; 2];
            return;
        }
        let secs = x.len() as f64 / rate;
        let slow = 1.0 - (-secs / 0.05).exp();
        for c in 0..2 {
            let now = x.iter().map(|v| v[c] * v[c]).sum::<f64>() / x.len() as f64;
            self.power[c] += (now - self.power[c]) * slow;
        }
        let least = d.least as f64;
        let most = self.power[0] * (1.0 - least) / (1.0 + least);
        let to = if d.on && self.power[1] > most.max(1e-12) { (most / self.power[1]).sqrt() } else { 1.0 };
        let long = if to < self.close { 0.01 } else { d.release as f64 * 0.4 };
        let mut end = self.close + (to - self.close) * (1.0 - (-secs / long).exp());
        if (end - to).abs() < 1e-5 {
            end = to;
        }
        let grow = (end - self.close) / x.len() as f64;
        for v in x {
            self.close += grow;
            v[1] *= self.close;
        }
        self.close = end;
    }
}
/// How much of the left and of the right side each side gets.
fn placed(pan: f64, law: Law) -> [Pair2; 2] {
    let (r, l) = (pan.max(0.0), (-pan).max(0.0));
    if pan == 0.0 {
        return [[1.0, 0.0], [0.0, 1.0]];
    }
    match law {
        Law::Balance => [[1.0 - r, 0.0], [0.0, 1.0 - l]],
        Law::Turn => {
            let (sin, cos) = ((r + l) * std::f64::consts::FRAC_PI_2).sin_cos();
            // As strong as before for a sound that is the same on both sides.
            let g = (2.0 / (cos * cos + (1.0 + sin) * (1.0 + sin))).sqrt();
            if pan > 0.0 { [[cos * g, 0.0], [sin * g, g]] } else { [[g, sin * g], [0.0, cos * g]] }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::check::*;
    use crate::sounds::{Effect, FxKind};
    use serde_json::{Value, json};

    fn fx(v: Value) -> Effect {
        set(FxKind::Stereo, v)
    }
    fn mono(x: &[[f32; 2]]) -> Vec<f32> {
        x.iter().map(|v| (v[0] + v[1]) * 0.5).collect()
    }
    fn power(x: impl Iterator<Item = f32>) -> f64 {
        let (s, n) = x.fold((0.0, 0), |(s, n), v| (s + (v as f64).powi(2), n + 1));
        10.0 * (s / n as f64).max(1e-20).log10()
    }
    fn side(x: &[[f32; 2]]) -> f64 {
        power(x.iter().map(|v| (v[0] - v[1]) * 0.5))
    }

    #[test]
    fn a_new_one_changes_nothing() {
        let x = noise(9000);
        assert_eq!(play(&fx(json!({"mix": 0.0})), &x, true), x);
        let y = play(&fx(json!({})), &x, true);
        let off = y.iter().zip(&x).map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs())).fold(0.0, f32::max);
        assert!(off < 1e-7, "{off}");
    }

    #[test]
    fn knobs_do_what_they_say() {
        let x = noise(48000);
        let run = |v: Value| play(&fx(v), &x, true)[4800..].to_vec();
        let base = &x[4800..];
        let of = |x: &[[f32; 2]], c: usize| power(x.iter().map(|v| v[c]));
        near(of(&run(json!({"level": -7.3})), 0) - of(base, 0), -7.3, 0.01, "level");
        assert_eq!(peak(&run(json!({"level": -60}))), 0.0);
        assert_eq!(peak(&run(json!({"wide.width": 0})).iter().map(|v| [v[0] - v[1]; 2]).collect::<Vec<_>>()), 0.0);
        near(side(&run(json!({"wide.width": 2}))) - side(base), 6.02, 0.01, "width");
        near(side(&run(json!({"wide.sides": -4.5}))) - side(base), -4.5, 0.01, "sides");
        near(of(&run(json!({"pan": 0.5})), 0) - of(base, 0), -6.02, 0.01, "pan");
        near(of(&run(json!({"pan": 0.5})), 1) - of(base, 1), 0.0, 0.01, "pan, other side");
        let y = run(json!({"swap": true}));
        assert!(y.iter().zip(base).all(|(a, b)| a[0] == b[1] && a[1] == b[0]));
        let y = run(json!({"flip": "Left"}));
        assert!(y.iter().zip(base).all(|(a, b)| (a[0] + b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6));
        let y = run(json!({"mute": "Right"}));
        assert!(y.iter().all(|v| v[1] == 0.0));
        let y = run(json!({"cross.right_into_left": -0.4}));
        assert!(y.iter().zip(base).all(|(a, b)| (a[0] - (b[0] - 0.4 * b[1])).abs() < 1e-6));
        // Turning moves everything over, and one sound in the middle stays as strong.
        let t = tone(300.0, 0.5, 0.5);
        for p in [0.3, 1.0] {
            let y = play(&fx(json!({"law": "Turn", "pan": p})), &t, true)[4800..].to_vec();
            let sum = 10.0 * (10f64.powf(of(&y, 0) / 10.0) + 10f64.powf(of(&y, 1) / 10.0)).log10();
            near(sum, of(&t, 0) + 3.01, 0.05, "turn");
        }
        // Delays are exact.
        for when in ["First", "Mixed", "Last"] {
            let y = play(&fx(json!({"cross.when": when, "cross.right_delay": 0.0125})), &x, true);
            assert!((5000..40000).all(|i| (y[i][1] - x[i - 600][1]).abs() < 1e-6 && (y[i][0] - x[i][0]).abs() < 1e-6), "{when}");
        }
        // The phase changes only when, not how loud, and turns a quarter at its frequency.
        let y = play(&fx(json!({"cross.left_phase": 1000})), &tone(1000.0, 0.5, 1.5), true);
        near(at_hz(&y, 1000.0)[0], 0.5, 0.001, "phase");
        near(at_hz(&y.iter().map(|v| [v[0] + v[1]; 2]).collect::<Vec<_>>(), 1000.0)[0], 0.5 * 2f64.sqrt(), 0.002, "a quarter turn");
        // A shift of the wave goes away.
        let y = play(&fx(json!({"centre": true})), &vec![[0.3, -0.2]; 96000], true);
        assert!(y[90000][0].abs() < 1e-3);
        // Listening.
        let y = run(json!({"hear": "Changed", "level": -6.0206}));
        assert!(y.iter().zip(base).all(|(a, b)| (a[0] + b[0] * 0.5).abs() < 1e-4));
    }

    #[test]
    fn bass_goes_to_the_centre_and_bands_have_their_own_width() {
        let wide = |hz: f64| tone(hz, 0.3, 1.5).iter().map(|v| [v[0], -v[1]]).collect::<Vec<_>>();
        let g = |v: Value, hz: f64| to_db(at_hz(&play(&fx(v), &wide(hz), true), hz)[0] / 0.3);
        near(g(json!({"wide.centre_below": 150}), 150.0), -3.0, 0.1, "edge");
        assert!(g(json!({"wide.centre_below": 150}), 50.0) < -35.0);
        near(g(json!({"wide.centre_below": 150}), 2000.0), 0.0, 0.02, "above");
        let b = json!({"wide.bands": true, "wide.low_width": 0, "wide.middle_width": 1, "wide.high_width": 2, "wide.low": 200, "wide.high": 3000});
        assert!(g(b.clone(), 40.0) < -40.0);
        near(g(b.clone(), 800.0), 0.0, 0.1, "middle");
        near(g(b, 16000.0), 6.02, 0.1, "treble");
    }

    #[test]
    fn a_spread_sound_is_wide_and_the_same_on_one_speaker() {
        let x: Vec<[f32; 2]> = music(3.0).iter().map(|v| [(v[0] + v[1]) * 0.5; 2]).collect();
        for c in ["Clean", "Warm", "Vintage", "Aggressive"] {
            let y = play(&fx(json!({"spread.on": true, "spread.amount": 1, "spread.from": 20, "spread.character": c})), &x, true);
            let off = mono(&y).iter().zip(mono(&x)).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(off < 1e-6, "{c}: {off}");
            let from = play(&fx(json!({"cross.right_into_left": 0, "wide.sides": 0})), &x, true);
            let w = side(&y) - power(mono(&from).into_iter());
            println!("SPREAD {c}: sides {w:.2} dB, loudness {:+.2}", loud(&y) - loud(&x));
            assert!((-3.0..1.5).contains(&w), "{c}: {w}");
        }
    }

    #[test]
    fn the_guard_keeps_it_working_on_one_speaker() {
        let x: Vec<[f32; 2]> = noise(96000).iter().map(|v| [v[0] * 0.2 + v[1], v[0] * 0.2 - v[1]]).collect();
        for least in [0.0, 0.5] {
            let y = play(&fx(json!({"guard.on": true, "guard.least": least})), &x, true)[48000..].to_vec();
            let (m, s) = (power(mono(&y).into_iter()), side(&y));
            let (m, s) = (10f64.powf(m / 10.0), 10f64.powf(s / 10.0));
            near((m - s) / (m + s), least, 0.06, "how alike");
        }
    }

    #[test]
    fn it_swings_in_time() {
        let x = vec![[0.5f32; 2]; STEPS * 16];
        let y = play(&fx(json!({"swing.on": true, "swing.to": "Pan", "swing.amount": 1, "swing.steps": 16})), &x, true);
        near(y[STEPS * 4][0] as f64, 0.0, 0.01, "right at a quarter");
        near(y[STEPS * 12][1] as f64, 0.0, 0.01, "left at three");
        let y = play(&fx(json!({"swing.on": true, "swing.to": "Volume", "swing.amount": 1, "swing.shape": "Square", "swing.steps": 4})), &x, true);
        near(y[STEPS][0] as f64, 0.5, 0.01, "open");
        near(y[STEPS * 3][0] as f64, 0.0, 0.01, "shut");
    }

    #[test]
    fn it_never_blows_up() {
        torture(FxKind::Stereo, 60, 12.0);
    }
}
