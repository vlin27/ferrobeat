//! The sound of EQ and filters. Nothing here allocates after construction.
//!
//! Every shape is worked out as an ideal analog filter first, a chain of small sections, and each section
//! then runs as a state variable filter, which stays stable while its knobs move.

use super::bass::{Ladder, bend, distort, soft};
use super::moves::Mover;
use super::*;
use crate::bass::Character;
use crate::eqfilter::{
    BANDS, BANKS, CurveBand, CurveKind, Draw, EqFilter, EqSound, Listen, POINTS, Route, SILENT, Side, Slope, Split, UNITS, Unit, UnitKind,
    point_at, point_hz,
};
use crate::moves::nudge;
use std::f64::consts::PI as PI64;

/// How late the sound is with `linear`, and with `fine`, in frames.
pub const LINEAR: usize = 4096;
pub const FINE: usize = 31;
/// The most sections in one band.
pub(super) const CHAIN: usize = 4;

/// (b2 s² + b1 s + b0) / (s² + a1 s + a0), where 1 is the frequency of the band.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Section {
    pub(super) b: [f64; 3],
    pub(super) a: [f64; 2],
}
/// The whole shape of a band.
#[derive(Clone, Copy, Default)]
pub struct Form {
    pub(super) list: [Section; CHAIN],
    pub(super) n: usize,
}
impl Form {
    fn add(&mut self, b: [f64; 3], a: [f64; 2]) {
        self.list[self.n] = Section { b, a };
        self.n += 1;
    }
    /// How much it lets through at `w` times its frequency.
    pub fn gain(&self, w: f64) -> f64 {
        let w2 = w * w;
        let one = |s: &Section| {
            let up = (s.b[2] - s.b[0] * w2).powi(2) + (s.b[1] * w).powi(2);
            up / ((s.a[1] - w2).powi(2) + (s.a[0] * w).powi(2)).max(1e-30)
        };
        self.list[..self.n].iter().map(one).product::<f64>().sqrt()
    }
}

/// Turns the pair of roots with this damping and distance into two pairs around 1, for band shapes. Gives a1
/// and a0 of each, the lower one first.
fn around(damp: f64, far: f64, q: f64) -> [[f64; 2]; 2] {
    let r = far / q;
    let (re, im) = (-r * damp / 2.0, r * (1.0 - damp * damp / 4.0).max(0.0).sqrt());
    // s² - (re + i im) s + 1 = 0
    let (x, y) = (re * re - im * im - 4.0, 2.0 * re * im);
    let len = x.hypot(y);
    let (p, mut o) = (((len + x) / 2.0).max(0.0).sqrt(), ((len - x) / 2.0).max(0.0).sqrt());
    if y < 0.0 {
        o = -o;
    }
    let (a, b) = ((re + p) / 2.0, (im + o) / 2.0);
    let size = a * a + b * b;
    let one = [-2.0 * a, size];
    let two = [-2.0 * a / size, 1.0 / size];
    if size < 1.0 { [one, two] } else { [two, one] }
}

/// The shape of a band: `m` pairs of poles, with `q` as people know it and `gain` in dB.
pub fn form(kind: CurveKind, slope: Slope, gain: f64, q: f64) -> Form {
    let m = slope as usize + 1;
    let mut f = Form::default();
    // Butterworth: as flat as can be. The least damped pair, which comes first, takes the Q.
    let damp = |i: usize| {
        let d = 2.0 * ((2 * i + 1) as f64 * PI64 / (4 * m) as f64).sin();
        if i == 0 { d * std::f64::consts::FRAC_1_SQRT_2 / q } else { d }
    };
    let all = 10f64.powf(gain / 20.0);
    match kind {
        CurveKind::LowCut => (0..m).for_each(|i| f.add([1.0, 0.0, 0.0], [damp(i), 1.0])),
        CurveKind::HighCut => (0..m).for_each(|i| f.add([0.0, 0.0, 1.0], [damp(i), 1.0])),
        CurveKind::LowShelf | CurveKind::HighShelf => {
            let r = all.powf(0.25 / m as f64);
            for i in 0..m {
                let d = damp(i);
                if kind == CurveKind::LowShelf {
                    f.add([1.0, d * r, r * r], [d / r, 1.0 / (r * r)]);
                } else {
                    let r2 = r * r;
                    f.add([r2 * r2, d * r * r2, r2], [d * r, r2]);
                }
            }
        }
        CurveKind::Phase => (0..m).for_each(|_| f.add([1.0, -1.0 / q, 1.0], [1.0 / q, 1.0])),
        CurveKind::Bell | CurveKind::Band | CurveKind::Notch => {
            let r = if kind == CurveKind::Bell { all.powf(0.5 / m as f64) } else { 1.0 };
            for i in 0..m / 2 {
                let d = 2.0 * ((2 * i + 1) as f64 * PI64 / (2 * m) as f64).sin();
                let (up, down) = (around(d, r, q), around(d, 1.0 / r, q));
                for (u, d) in up.into_iter().zip(down) {
                    let b = match kind {
                        CurveKind::Bell => [1.0, u[0], u[1]],
                        CurveKind::Band => [0.0, 1.0 / q, 0.0],
                        _ => [1.0, 0.0, 1.0],
                    };
                    f.add(b, d);
                }
            }
            if m % 2 == 1 {
                let b = match kind {
                    CurveKind::Bell => [1.0, r / q, 1.0],
                    CurveKind::Band => [0.0, 1.0 / q, 0.0],
                    _ => [1.0, 0.0, 1.0],
                };
                f.add(b, [1.0 / (r * q), 1.0]);
            }
        }
    }
    f
}
fn band_form(b: &CurveBand) -> Form {
    form(b.kind, b.slope, b.gain as f64, b.q as f64)
}
/// Where a frequency lies in the analog shape once the shape runs at this rate.
pub(super) fn warp(hz: f64, rate: f64) -> f64 {
    (PI64 * (hz / rate).min(0.495)).tan()
}

/// How much a band raises a frequency, in dB, at this rate. For drawing it.
pub fn band_gain(b: &CurveBand, hz: f32, rate: f32) -> f32 {
    if !b.works() {
        return 0.0;
    }
    let w = warp(hz as f64, rate as f64) / warp(b.freq as f64, rate as f64);
    (20.0 * band_form(b).gain(w).max(1e-6).log10()) as f32
}
/// The same for one of the filters, without its character and its distortion.
pub fn unit_gain(u: &Unit, hz: f32, rate: f32) -> f32 {
    let w = warp(hz as f64, rate as f64) / warp(u.cutoff as f64, rate as f64);
    let g = match u.kind {
        UnitKind::Ladder => {
            // Four equal poles with the resonance fed back around them.
            let k = u.resonance as f64 * 3.92;
            let up = 1.0 + 1.299 * (1.0 - u.resonance as f64).powi(2);
            let w = w / up;
            let (re, im) = (1.0 - w * w, 2.0 * w);
            let (re, im) = (re * re - im * im + k, 2.0 * re * im);
            (1.0 + k * 0.35) / re.hypot(im)
        }
        UnitKind::Comb => {
            let fb = ring_of(u.resonance) as f64;
            let turn = std::f64::consts::TAU * (hz / u.cutoff) as f64;
            (1.0 - fb * fb).sqrt() / (1.0 - 2.0 * fb * turn.cos() + fb * fb).sqrt()
        }
        UnitKind::Vowel => {
            let (mut re, mut im) = (0.0, 0.0);
            for (f, g, q) in formants(u) {
                let w = warp(hz as f64, rate as f64) / warp(f as f64, rate as f64);
                // 1/q s / (s² + 1/q s + 1), as a number with an angle.
                let (a, b) = (1.0 - w * w, w / q as f64);
                let size = a * a + b * b;
                (re, im) = (re + g as f64 * b * b / size, im + g as f64 * a * b / size);
            }
            re.hypot(im)
        }
        _ => unit_form(u).gain(w),
    };
    (20.0 * g.max(1e-6).log10()) as f32
}

/// A section as it runs.
#[derive(Clone, Copy, Default)]
pub(super) struct Cell {
    g: f64,
    k: f64,
    hi: f64,
    band: f64,
    lo: f64,
    a1: f64,
}
impl Cell {
    pub(super) fn new(s: &Section, w: f64) -> Cell {
        let r = s.a[1].sqrt();
        let (g, k) = (w * r, s.a[0] / r);
        Cell { g, k, hi: s.b[0], band: s.b[1] / r, lo: s.b[2] / s.a[1], a1: 1.0 / (1.0 + g * (g + k)) }
    }
    /// Both sides at once.
    pub(super) fn run(&self, z: &mut [[f64; 2]; 2], x: [f64; 2]) -> [f64; 2] {
        let mut y = [0.0; 2];
        for c in 0..2 {
            let v3 = x[c] - z[1][c];
            let v1 = self.a1 * (z[0][c] + self.g * v3);
            let v2 = z[1][c] + self.g * v1;
            z[0][c] = 2.0 * v1 - z[0][c];
            z[1][c] = 2.0 * v2 - z[1][c];
            y[c] = self.hi * (x[c] - self.k * v1 - v2) + self.band * v1 + self.lo * v2;
        }
        y
    }
}
pub(super) fn cells(f: &Form, w: f64) -> [Cell; CHAIN] {
    let mut out = [Cell::default(); CHAIN];
    for (c, s) in out.iter_mut().zip(&f.list[..f.n]) {
        *c = Cell::new(s, w);
    }
    out
}

/// What a raised band adds, coloured. Quiet sound stays as it is, so the curve is right.
pub(super) fn tint(c: Character, d: f64) -> f64 {
    let d = d as f32;
    (match c {
        Character::Clean => d,
        // Uneven, so it adds the octave above.
        Character::Warm => soft(d, 1.5) + 0.12 * d * d / (1.0 + d * d),
        Character::Vintage => d / (1.0 + 0.2 * d.abs()),
        Character::Aggressive => (d * (1.0 + 0.3 * d * d / (1.0 + d * d))).clamp(-1.4, 1.4),
    }) as f64
}

/// Moves towards a value so that turning a knob does not crackle. About two milliseconds.
pub(super) fn ease(now: &mut f64, to: f64, by: f64) -> bool {
    if *now == to {
        return false;
    }
    *now += (to - *now) * by;
    if (*now - to).abs() < 1e-5 {
        *now = to;
    }
    true
}

/// One band of the tone curve.
#[derive(Clone, Copy, Default)]
pub(super) struct Strip {
    is: Option<(CurveKind, Slope)>,
    /// Logarithm of the frequency, gain, logarithm of Q.
    at: [f64; 3],
    cells: [Cell; CHAIN],
    n: usize,
    z: [[[f64; 2]; 2]; CHAIN],
}
impl Strip {
    pub(super) fn run(&mut self, x: &mut [[f64; 2]], b: &CurveBand, c: Character, rate: f64, by: f64) {
        // A band that comes back to zero first glides there.
        if !b.works() && (!b.on || !b.kind.has_gain() || self.at[1].abs() < 1e-4 || self.is.is_none()) {
            self.is = None;
            return;
        }
        let to = [(b.freq as f64).ln(), if b.kind.has_gain() { b.gain as f64 } else { 0.0 }, (b.q as f64).ln()];
        let fresh = self.is != Some((b.kind, b.slope));
        if fresh {
            if self.is.is_none() {
                self.z = Default::default();
                self.at = [to[0], if b.kind.has_gain() { 0.0 } else { to[1] }, to[2]];
            }
            self.is = Some((b.kind, b.slope));
        }
        let moved = (0..3).fold(false, |m, i| ease(&mut self.at[i], to[i], by) | m);
        if fresh || moved {
            let f = form(b.kind, b.slope, self.at[1], self.at[2].exp());
            self.cells = cells(&f, warp(self.at[0].exp(), rate));
            self.n = f.n;
        }
        let color = c != Character::Clean && b.kind.has_gain() && self.at[1] > 0.0;
        for f in x {
            let from = match b.side {
                Side::Mid | Side::Sides => [(f[0] + f[1]) * 0.5, (f[0] - f[1]) * 0.5],
                _ => *f,
            };
            let mut y = from;
            for (cell, z) in self.cells[..self.n].iter().zip(&mut self.z) {
                y = cell.run(z, y);
            }
            if color {
                y = std::array::from_fn(|i| from[i] + tint(c, y[i] - from[i]));
            }
            *f = match b.side {
                Side::Both => y,
                Side::Left => [y[0], from[1]],
                Side::Right => [from[0], y[1]],
                Side::Mid => [y[0] + from[1], y[0] - from[1]],
                Side::Sides => [from[0] + y[1], from[0] - y[1]],
            };
        }
    }
}

/// The next step of a volume, which takes about a millisecond to arrive.
pub(super) fn toward(now: f64, to: f64, secs: f64) -> f64 {
    let v = now + (to - now) * (1.0 - (-secs / 0.001).exp());
    if (v - to).abs() < 1e-6 { to } else { v }
}

pub(super) fn level(v: f32) -> f64 {
    if v <= SILENT { 0.0 } else { db(v) as f64 }
}
/// How loud each of the three parts of the split is to be.
fn split_levels(s: &Split) -> [f64; 3] {
    let on = |l: Listen| if s.listen == Listen::All || s.listen == l { 1.0 } else { 0.0 };
    [level(s.low_level) * on(Listen::Low), level(s.middle_level) * on(Listen::Middle), level(s.high_level) * on(Listen::High)]
}

/// Bass, middle and treble, whose sum is as even as before.
#[derive(Clone, Copy, Default)]
struct Three {
    at: [f64; 2],
    cells: [[Cell; 3]; 2],
    z: [[[f64; 2]; 2]; 10],
    gain: [f64; 3],
    on: bool,
}
impl Three {
    fn run(&mut self, x: &mut [[f64; 2]], s: &Split, rate: f64) {
        if !s.on {
            self.on = false;
            return;
        }
        let want = split_levels(s);
        if !self.on {
            *self = Three { on: true, gain: want, ..Three::default() };
        }
        let at = [s.low as f64, (s.high as f64).max(s.low as f64 * 1.1)];
        if at != self.at {
            self.at = at;
            for (c, hz) in self.cells.iter_mut().zip(at) {
                let a = [std::f64::consts::SQRT_2, 1.0];
                *c = [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, -a[0], 1.0]].map(|b| Cell::new(&Section { b, a }, warp(hz, rate)));
            }
        }
        let n = x.len() as f64;
        let want: [f64; 3] = std::array::from_fn(|i| toward(self.gain[i], want[i], n / rate));
        let grow: [f64; 3] = std::array::from_fn(|i| (want[i] - self.gain[i]) / n);
        let [lo, hi] = &self.cells;
        for f in x {
            let z = &mut self.z;
            let mut two = |c: &Cell, v: [f64; 2], at: usize| {
                let v = c.run(&mut z[at], v);
                c.run(&mut z[at + 1], v)
            };
            let low = two(&lo[0], *f, 0);
            let rest = two(&lo[1], *f, 2);
            let mid = two(&hi[0], rest, 4);
            let high = two(&hi[1], rest, 6);
            // The bass takes the turn that the second split gives the others.
            let low = hi[2].run(&mut z[8], low);
            for i in 0..3 {
                self.gain[i] += grow[i];
            }
            *f = std::array::from_fn(|c| low[c] * self.gain[0] + mid[c] * self.gain[1] + high[c] * self.gain[2]);
        }
        self.gain = want;
    }
}

/// How far a band of the drawn curve reaches.
const REACH: f64 = 2.4;
/// The drawn curve: a bell for every point, turned so that together they meet every point.
struct Graphic {
    /// How strongly each point has to pull for each wanted point, at the usual rate and at twice that.
    pull: [Box<[[f64; POINTS]; POINTS]>; 2],
    /// The wanted curve of each side, as it moves.
    want: [[f64; POINTS]; 2],
    made: [[f64; POINTS]; 2],
    double: bool,
    rate: f64,
    /// Coefficients and memory, side by side for the two sides.
    g: [f64; POINTS],
    k: [[f64; 2]; POINTS],
    a1: [[f64; 2]; POINTS],
    m: [[f64; 2]; POINTS],
    z: [[[f64; 2]; 2]; POINTS],
    flat: bool,
    wait: usize,
    fresh: bool,
}
fn bell(gain: f64, w: f64) -> f64 {
    20.0 * form(CurveKind::Bell, Slope::S12, gain, REACH).gain(w).log10()
}
impl Graphic {
    fn new(rate: f64) -> Graphic {
        let pull = |rate: f64| {
            let w: [f64; POINTS] = std::array::from_fn(|i| warp(point_hz(i as f32) as f64, rate));
            let mut a: Vec<Vec<f64>> = (0..POINTS)
                .map(|i| (0..POINTS * 2).map(|j| if j < POINTS { bell(10.0, w[i] / w[j]) / 10.0 } else { (j - POINTS == i) as u8 as f64 }).collect())
                .collect();
            for i in 0..POINTS {
                let best = (i..POINTS).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs())).unwrap_or(i);
                a.swap(i, best);
                let d = a[i][i];
                a[i].iter_mut().for_each(|v| *v /= d);
                let row = a[i].clone();
                for (_, other) in a.iter_mut().enumerate().filter(|(n, _)| *n != i) {
                    let d = other[i];
                    other.iter_mut().zip(&row).for_each(|(v, r)| *v -= d * r);
                }
            }
            Box::new(std::array::from_fn(|i| std::array::from_fn(|j| a[i][j + POINTS])))
        };
        Graphic {
            pull: [pull(rate), pull(rate * 2.0)],
            want: [[0.0; POINTS]; 2],
            made: [[f64::NAN; POINTS]; 2],
            double: false,
            rate,
            g: [0.0; POINTS],
            k: [[1.0; 2]; POINTS],
            a1: [[1.0; 2]; POINTS],
            m: [[0.0; 2]; POINTS],
            z: [[[0.0; 2]; 2]; POINTS],
            flat: true,
            wait: 0,
            fresh: true,
        }
    }
    fn clear(&mut self) {
        self.z = [[[0.0; 2]; 2]; POINTS];
        (self.fresh, self.wait) = (true, 0);
    }
    /// Lets the curve move on, by a stretch of this many seconds.
    fn follow(&mut self, fx: &EqFilter, d: &Draw, secs: f32) {
        let to = drawn(fx, d);
        let by = if self.fresh || d.smooth <= 0.0 { 1.0 } else { 1.0 - (-secs as f64 / (d.smooth as f64 * 0.4)).exp() };
        self.fresh = false;
        for (now, to) in self.want.iter_mut().zip(&to) {
            for (n, t) in now.iter_mut().zip(to) {
                *n = if (*t - *n).abs() < 1e-3 { *t } else { *n + (*t - *n) * by };
            }
        }
    }
    fn run(&mut self, x: &mut [[f64; 2]], double: bool) {
        let first = double != self.double;
        self.double = double;
        self.wait += x.len();
        // Working the bells out takes a while, so it happens at most every 64 frames.
        if self.made != self.want && (first || self.wait >= 64 || self.made[0][0].is_nan()) || first {
            self.wait = 0;
            self.solve();
        }
        if self.flat {
            return;
        }
        for i in 0..POINTS {
            if self.m[i] == [0.0; 2] {
                self.z[i] = [[0.0; 2]; 2];
                continue;
            }
            let (g, k, a1, m, z) = (self.g[i], self.k[i], self.a1[i], self.m[i], &mut self.z[i]);
            for f in x.iter_mut() {
                for c in 0..2 {
                    let v3 = f[c] - z[1][c];
                    let v1 = a1[c] * (z[0][c] + g * v3);
                    let v2 = z[1][c] + g * v1;
                    z[0][c] = 2.0 * v1 - z[0][c];
                    z[1][c] = 2.0 * v2 - z[1][c];
                    f[c] += m[c] * k[c] * v1;
                }
            }
        }
    }
    fn solve(&mut self) {
        self.made = self.want;
        self.flat = self.want.iter().flatten().all(|v| v.abs() < 1e-3);
        if self.flat {
            self.m = [[0.0; 2]; POINTS];
            return;
        }
        let rate = self.rate * if self.double { 2.0 } else { 1.0 };
        let pull = &self.pull[self.double as usize];
        let w: [f64; POINTS] = std::array::from_fn(|i| warp(point_hz(i as f32) as f64, rate));
        let apply = |d: &[f64; POINTS]| -> [f64; POINTS] { std::array::from_fn(|i| pull[i].iter().zip(d).map(|(a, b)| a * b).sum()) };
        let same = self.want[0] == self.want[1];
        for c in 0..2 {
            if c == 1 && same {
                for i in 0..POINTS {
                    (self.k[i][1], self.a1[i][1], self.m[i][1]) = (self.k[i][0], self.a1[i][0], self.m[i][0]);
                }
                break;
            }
            let want = &self.want[c];
            let mut gains = apply(want);
            // The bells add up almost, but not quite, so look at what came out and correct it.
            for _ in 0..2 {
                let forms = gains.map(|g| form(CurveKind::Bell, Slope::S12, g.clamp(-40.0, 40.0), REACH).list[0]);
                let off: [f64; POINTS] = std::array::from_fn(|i| {
                    let size = |b: f64, x2: f64| (1.0 - x2).powi(2) + b * b * x2;
                    let all: f64 = (0..POINTS).map(|j| {
                        let x2 = (w[i] / w[j]).powi(2);
                        size(forms[j].b[1], x2) / size(forms[j].a[0], x2)
                    }).product();
                    want[i] - 10.0 * all.log10()
                });
                gains.iter_mut().zip(apply(&off)).for_each(|(g, o)| *g += o);
            }
            for (i, v) in gains.iter().enumerate() {
                let s = form(CurveKind::Bell, Slope::S12, v.clamp(-40.0, 40.0), REACH).list[0];
                let (g, k) = (w[i], s.a[0]);
                self.g[i] = g;
                self.k[i][c] = k;
                self.a1[i][c] = 1.0 / (1.0 + g * (g + k));
                self.m[i][c] = s.b[1] / k - 1.0;
            }
        }
    }
}
/// The curve that is wanted of each side, in dB at each point.
pub fn drawn(fx: &EqFilter, d: &Draw) -> [[f64; POINTS]; 2] {
    let at = d.bank.clamp(1.0, BANKS as f32) - 1.0;
    let (i, f) = (at.floor() as usize, at.fract() as f64);
    let bank = |i: usize| fx.banks.get(i);
    let from = |i: usize, n: usize, pan: bool| bank(i).map_or(0.0, |b| if pan { b.pan[n] } else { b.volume[n] }) as f64;
    let raw = |n: usize, pan: bool| {
        let base = if pan { fx.base.pan[n] } else { fx.base.volume[n] } as f64;
        base + from(i, n, pan) * (1.0 - f) + if f > 0.0 { from(i + 1, n, pan) * f } else { 0.0 }
    };
    let mut out = [[0.0; POINTS]; 2];
    let mut line: [[f64; POINTS]; 2] = std::array::from_fn(|p| std::array::from_fn(|n| raw(n, p == 1)));
    if d.shift != 0.0 {
        let old = line;
        for (l, o) in line.iter_mut().zip(&old) {
            for (n, v) in l.iter_mut().enumerate() {
                let x = (n as f64 - d.shift as f64).clamp(0.0, POINTS as f64 - 1.0);
                let (a, f) = (x.floor() as usize, x.fract());
                *v = o[a] * (1.0 - f) + o[(a + 1).min(POINTS - 1)] * f;
            }
        }
    }
    if d.width > 0.0 {
        let old = line;
        let far = (d.width as f64 * 4.0).max(0.05);
        for (l, o) in line.iter_mut().zip(&old) {
            for (n, v) in l.iter_mut().enumerate() {
                let (mut sum, mut all) = (0.0, 0.0);
                for (j, x) in o.iter().enumerate() {
                    let w = (-((n as f64 - j as f64) / far).powi(2)).exp();
                    (sum, all) = (sum + w * x, all + w);
                }
                *v = sum / all;
            }
        }
    }
    for n in 0..POINTS {
        let (v, p) = (line[0][n], line[1][n].clamp(-1.0, 1.0));
        // Turning towards one side lowers the other, by 24 dB at the end.
        let side = |away: f64| 20.0 * (1.0 - 0.937 * away.max(0.0)).log10();
        for (c, s) in [side(p), side(-p)].into_iter().enumerate() {
            out[c][n] = ((v + s) * d.mix as f64).clamp(-36.0, 36.0);
        }
    }
    out
}

/// How much of a comb comes round again.
fn ring_of(resonance: f32) -> f32 {
    1.0 - 0.7 * 0.012f32.powf(resonance)
}
/// The three strongest tones of a voice, for a, e, i, o and u: frequency, level and narrowness.
fn formants(u: &Unit) -> [(f32, f32, f32); 3] {
    const VOICE: [[(f32, f32); 3]; 5] = [
        [(730.0, 1.0), (1090.0, 0.55), (2440.0, 0.12)],
        [(530.0, 1.0), (1840.0, 0.35), (2480.0, 0.2)],
        [(290.0, 1.0), (2250.0, 0.25), (3010.0, 0.2)],
        [(520.0, 1.0), (840.0, 0.5), (2410.0, 0.06)],
        [(310.0, 1.0), (870.0, 0.3), (2240.0, 0.05)],
    ];
    let v = u.vowel.clamp(0.0, 4.0);
    let (i, f) = ((v as usize).min(3), v - (v as usize).min(3) as f32);
    let size = (u.cutoff / 1000.0).clamp(0.1, 8.0);
    let q = 3.0 * 6f32.powf(u.resonance);
    std::array::from_fn(|n| {
        let (a, b) = (VOICE[i][n], VOICE[i + 1][n]);
        let hz = a.0 * (b.0 / a.0).powf(f) * size;
        // Narrow bands let less through, so they are raised.
        (hz.min(20000.0), (a.1 + (b.1 - a.1) * f) * 2.2 * (q / 3.0).powf(0.35), q * (hz / size / 700.0).sqrt().clamp(0.8, 2.0))
    })
}
/// The resonance knob as a Q.
pub(super) fn unit_q(resonance: f32) -> f64 {
    std::f64::consts::FRAC_1_SQRT_2 * 25f64.powf(resonance as f64)
}
fn unit_form(u: &Unit) -> Form {
    let kind = match u.kind {
        UnitKind::Low | UnitKind::Ladder => CurveKind::HighCut,
        UnitKind::High => CurveKind::LowCut,
        UnitKind::Band | UnitKind::Comb | UnitKind::Vowel => CurveKind::Band,
        UnitKind::Notch => CurveKind::Notch,
        UnitKind::LowShelf => CurveKind::LowShelf,
        UnitKind::HighShelf => CurveKind::HighShelf,
        UnitKind::Bell => CurveKind::Bell,
        UnitKind::Phase => CurveKind::Phase,
        UnitKind::Mix => {
            let mut f = Form::default();
            let d = 1.0 / unit_q(u.resonance);
            for i in 0..=u.slope as usize {
                let d = if i == 0 { d } else { std::f64::consts::SQRT_2 };
                f.add([u.high as f64, u.band as f64 * d, u.low as f64], [d, 1.0]);
            }
            return f;
        }
    };
    form(kind, u.slope, u.gain as f64, unit_q(u.resonance))
}

/// One of the eight filters.
pub(super) struct Part {
    is: Option<(UnitKind, Slope)>,
    /// Logarithm of the cutoff, as it moves.
    at: f64,
    made: Unit,
    cells: [Cell; CHAIN],
    n: usize,
    z: [[[f64; 2]; 2]; CHAIN],
    ladder: [Ladder; 2],
    g: f32,
    /// The comb's memory, and where it is.
    line: Vec<[f32; 2]>,
    i: usize,
    long: f32,
    vol: [f64; 3],
    dc: [f64; 2],
    /// How loud the plain distortion is, and that of the character in use.
    power: [f64; 2],
}
impl Part {
    pub(super) fn new(rate: f32) -> Part {
        Part {
            is: None,
            at: 0.0,
            made: Unit::default(),
            cells: Default::default(),
            n: 0,
            z: Default::default(),
            ladder: Default::default(),
            g: 0.0,
            line: vec![[0.0; 2]; (rate * 2.0 / 20.0) as usize + 8],
            i: 0,
            long: 0.0,
            vol: [0.0; 3],
            dc: [0.0; 2],
            power: [0.0; 2],
        }
    }
    pub(super) fn reset(&mut self) {
        if self.is.is_some_and(|x| x.0 == UnitKind::Comb) {
            self.line.fill([0.0; 2]);
        }
        (self.is, self.z, self.ladder) = (None, Default::default(), Default::default());
        (self.vol, self.dc, self.power) = ([0.0; 3], [0.0; 2], [0.0; 2]);
    }
    /// Filters `x` in place, without its volume and panning.
    pub(super) fn run(&mut self, x: &mut [[f64; 2]], u: &Unit, rate: f32, by: f64) {
        let fresh = self.is != Some((u.kind, u.slope));
        let to = (u.cutoff as f64).ln();
        if fresh {
            self.reset();
            (self.is, self.at) = (Some((u.kind, u.slope)), to);
            self.vol[0] = level(u.input);
        }
        let old = self.cells;
        let moved = ease(&mut self.at, to, by) || fresh || *u != self.made;
        self.made = *u;
        let hz = self.at.exp();
        let steady = |c: &mut [Cell; CHAIN]| c.iter_mut().for_each(|c| c.a1 = 1.0 / (1.0 + c.g * (c.g + c.k)));
        if moved {
            match u.kind {
                UnitKind::Vowel => {
                    for (c, (f, g, q)) in self.cells.iter_mut().zip(formants(&Unit { cutoff: hz as f32, ..*u })) {
                        let d = 1.0 / q as f64;
                        *c = Cell::new(&Section { b: [0.0, d * g as f64, 0.0], a: [d, 1.0] }, warp(f as f64, rate as f64));
                    }
                    self.n = 3;
                }
                _ => {
                    let f = unit_form(u);
                    self.cells = cells(&f, warp(hz, rate as f64));
                    self.n = f.n;
                }
            }
        }
        let goal = self.cells;
        let glide = moved && !fresh;
        let n = x.len() as f64;
        let mut now = if glide { old } else { goal };

        let volume = toward(self.vol[0], level(u.input), n / rate as f64);
        let grow = (volume - self.vol[0]) / n;
        let (c, dirt) = (u.character, u.drive > 0.0);
        let clean = c == Character::Clean;
        let shape = bend(c);
        // How much stronger the ringing is, and how soon it holds itself back.
        let (bite, held) = [(1.0, 0.0), (1.0, 0.12), (0.95, 0.22), (0.8, 0.06)][c as usize];
        let rings = u.resonance > 0.0 && matches!(u.kind, UnitKind::Low | UnitKind::High | UnitKind::Mix);
        let calm = std::f64::consts::SQRT_2 * if u.kind == UnitKind::Mix { 1.0 } else { [1.0, 0.541_196, 0.366_025, 0.275_899][u.slope as usize] };
        let slow = 1.0 - (-TAU as f64 * 5.0 / rate as f64).exp();
        // Each character distorts as loudly as the plain one would, whatever the sound.
        let lag = 1.0 - (-1.0 / (0.1 * rate as f64)).exp();
        let power = &mut self.power;
        let mut dirty = |v: [f64; 2]| {
            let one = |c: Character, v: f64| (v as f32 + (distort(c, v as f32, u.drive) - v as f32) * u.drive_mix) as f64;
            let y = v.map(|v| one(c, v));
            if clean {
                return y;
            }
            let p = v.map(|v| one(Character::Clean, v));
            for (now, v) in power.iter_mut().zip([p, y]) {
                let new = v[0] * v[0] + v[1] * v[1];
                *now = if *now == 0.0 { new } else { *now + (new - *now) * lag };
            }
            let even = if power[1] > 1e-12 { (power[0] / power[1]).sqrt().clamp(0.25, 4.0) } else { 1.0 };
            y.map(|v| v * even)
        };
        let feed = u.resonance * if c == Character::Aggressive { 4.3 } else { 3.92 };
        let wide = hz as f32 * (1.0 + 1.299 * (1.0 - u.resonance).powi(2));
        let g = (PI * wide.min(rate * 0.47) / rate).tan();
        let mut g_now = if self.g > 0.0 && glide { self.g } else { g };
        self.g = g;
        let long = rate / hz as f32;
        let mut long_now = if glide && self.long > 0.0 { self.long } else { long };
        self.long = long;
        let back = ring_of(u.resonance);
        let calm_comb = (1.0 - back * back).sqrt();
        for f in x {
            self.vol[0] += grow;
            let mut v = f.map(|v| v * self.vol[0]);
            if dirt && !u.drive_after {
                v = dirty(v);
            }
            if !clean {
                v = v.map(|v| shape(v as f32) as f64);
            }
            match u.kind {
                UnitKind::Ladder => {
                    g_now += (g - g_now) / 8.0;
                    v = std::array::from_fn(|i| self.ladder[i].run(v[i] as f32 * (1.0 + feed * 0.35), g_now, feed, shape) as f64);
                }
                UnitKind::Comb => {
                    long_now += (long - long_now) / 8.0;
                    let len = self.line.len();
                    let d = long_now.clamp(2.0, len as f32 - 4.0);
                    let (whole, part) = (d as usize, d.fract());
                    let at = |k: usize| self.line[(self.i + len - k) % len];
                    let (p, q, r, s) = (at(whole - 1), at(whole), at(whole + 1), at(whole + 2));
                    for i in 0..2 {
                        // Four points around the place, by a cubic curve.
                        let c1 = 0.5 * (r[i] - p[i]);
                        let c2 = p[i] - 2.5 * q[i] + 2.0 * r[i] - 0.5 * s[i];
                        let c3 = 0.5 * (s[i] - p[i]) + 1.5 * (q[i] - r[i]);
                        let old = ((c3 * part + c2) * part + c1) * part + q[i];
                        let y = v[i] as f32 + old * back;
                        self.line[self.i][i] = if clean { y } else { shape(y * 0.5) * 2.0 };
                        v[i] = (y * calm_comb) as f64;
                    }
                    self.i = (self.i + 1) % len;
                }
                _ => {
                    if glide {
                        for (a, b) in now[..self.n].iter_mut().zip(&goal) {
                            a.g += (b.g - a.g) / 8.0;
                            a.k += (b.k - a.k) / 8.0;
                            a.hi += (b.hi - a.hi) / 8.0;
                            a.band += (b.band - a.band) / 8.0;
                            a.lo += (b.lo - a.lo) / 8.0;
                        }
                        steady(&mut now);
                    }
                    if u.kind == UnitKind::Vowel {
                        let mut y = [0.0; 2];
                        for (cell, z) in now[..3].iter().zip(&mut self.z) {
                            let o = cell.run(z, v);
                            y = [y[0] + o[0], y[1] + o[1]];
                        }
                        v = y;
                    } else {
                        for (i, (cell, z)) in now[..self.n].iter().zip(&mut self.z).enumerate() {
                            if i == 0 && rings && !clean {
                                // Loud ringing damps itself, more or less depending on the character.
                                let a = z[0][0].abs().max(z[0][1].abs());
                                let k = cell.k * bite;
                                let k = k + (calm - k).max(0.0) * (a * a * held).min(1.0);
                                let mut c = *cell;
                                (c.k, c.a1) = (k, 1.0 / (1.0 + c.g * (c.g + k)));
                                v = c.run(z, v);
                            } else {
                                v = cell.run(z, v);
                            }
                        }
                    }
                }
            }
            if dirt && u.drive_after {
                v = dirty(v);
            }
            if dirt || !clean {
                for i in 0..2 {
                    self.dc[i] += (v[i] - self.dc[i]) * slow;
                    v[i] -= self.dc[i];
                }
            }
            *f = v;
        }
        self.vol[0] = volume;
        if glide {
            self.cells = now;
            // Catch the rest up at once: it is far below hearing.
            if to == self.at {
                self.cells = goal;
            }
        }
    }
}

/// Twice the rate and back, by a filter that keeps everything up to 20 kHz.
pub(super) struct Twice {
    even: [f64; 32],
    up: [[f64; 2]; 64],
    down: [[[f64; 2]; 64]; 2],
    i: usize,
}
impl Twice {
    pub(super) fn new() -> Twice {
        // 63 points, every other of which is zero but for the middle.
        let bessel = |x: f64| (1..30).fold((1.0, 1.0), |(sum, t), k| {
            let t: f64 = t * (x / 2.0 / k as f64).powi(2);
            (sum + t, t)
        }).0;
        let mut even: [f64; 32] = std::array::from_fn(|j| {
            let x = (2 * j) as f64 - 31.0;
            let win = bessel(8.0 * (1.0 - (x / 32.0).powi(2)).sqrt()) / bessel(8.0);
            (PI64 * x / 2.0).sin() / (PI64 * x) * win
        });
        let sum: f64 = even.iter().sum();
        even.iter_mut().for_each(|v| *v *= 0.5 / sum);
        Twice { even, up: [[0.0; 2]; 64], down: [[[0.0; 2]; 64]; 2], i: 0 }
    }
    pub(super) fn clear(&mut self) {
        (self.up, self.down) = ([[0.0; 2]; 64], [[[0.0; 2]; 64]; 2]);
    }
    /// The last 32 values of a memory that keeps everything twice, oldest first.
    fn last(b: &[[f64; 2]; 64], i: usize) -> &[[f64; 2]] {
        &b[i + 1..i + 33]
    }
    fn sum(&self, b: &[[f64; 2]; 64]) -> [f64; 2] {
        // The filter is the same from both ends, so the order does not matter.
        let mut y = [0.0; 2];
        for (h, v) in self.even.iter().zip(Self::last(b, self.i)) {
            y[0] += h * v[0];
            y[1] += h * v[1];
        }
        y
    }
    fn put(b: &mut [[f64; 2]; 64], i: usize, v: [f64; 2]) {
        (b[i], b[(i + 32) % 64]) = (v, v);
    }
    /// `N` is twice as many as there are at most.
    pub(super) fn run<const N: usize>(&mut self, x: &mut [[f64; 2]], f: impl FnOnce(&mut [[f64; 2]])) {
        let mut hi = [[0.0; 2]; N];
        let start = self.i;
        for (n, v) in x.iter().enumerate() {
            self.i = (self.i + 1) % 32;
            Self::put(&mut self.up, self.i, *v);
            hi[n * 2] = self.sum(&self.up).map(|v| v * 2.0);
            hi[n * 2 + 1] = self.up[self.i + 32 - 15];
        }
        f(&mut hi[..x.len() * 2]);
        self.i = start;
        for (n, v) in x.iter_mut().enumerate() {
            self.i = (self.i + 1) % 32;
            Self::put(&mut self.down[0], self.i, hi[n * 2]);
            Self::put(&mut self.down[1], self.i, hi[n * 2 + 1]);
            let (e, o) = (self.sum(&self.down[0]), self.down[1][self.i + 32 - 16]);
            *v = [e[0] + o[0] * 0.5, e[1] + o[1] * 0.5];
        }
    }
}

const N: usize = 8192;
const HOP: usize = 2048;
/// The curve, the split and the drawn curve as one filter that shifts nothing in time.
struct Spectral {
    rate: f64,
    turns: Vec<(f32, f32)>,
    win: Vec<f32>,
    /// Where each step of the spectrum lies among the drawn points.
    place: Vec<f32>,
    /// What came in, and what goes out.
    input: Vec<[f32; 2]>,
    output: Vec<[f32; 2]>,
    i: usize,
    /// What goes from left to left, right to left, left to right and right to right: now, next, and as it is
    /// being worked out.
    now: [Vec<f32>; 4],
    next: [Vec<f32>; 4],
    work: [Vec<f32>; 2],
    re: Vec<f32>,
    im: Vec<f32>,
    keep: [Vec<f32>; 2],
    /// What the filter is being made for, and how far that is. `N / 2 + 1` steps, then two more.
    aim: Option<(EqSound, [[f64; POINTS]; 2])>,
    forms: [Form; BANDS],
    step: usize,
    ready: bool,
    begun: bool,
}
const BINS: usize = N / 2 + 1;
impl Spectral {
    fn new(rate: f64) -> Spectral {
        let v = || vec![0.0f32; N];
        let four = || std::array::from_fn(|_| vec![0.0f32; BINS]);
        Spectral {
            rate,
            turns: (0..N / 2).map(|k| (-TAU * k as f32 / N as f32).sin_cos()).collect(),
            win: (0..N).map(|i| {
                let far = i.min(N - i) as f32 / HOP as f32;
                if far >= 1.0 { 0.0 } else { 0.5 + 0.5 * (PI * far).cos() }
            }).collect(),
            place: (0..BINS).map(|k| point_at((k.max(1) as f64 * rate / N as f64) as f32)).collect(),
            input: vec![[0.0; 2]; N],
            output: vec![[0.0; 2]; HOP],
            i: 0,
            now: four(),
            next: four(),
            work: [v(), v()],
            re: v(),
            im: v(),
            keep: [v(), v()],
            aim: None,
            forms: Default::default(),
            step: 0,
            ready: false,
            begun: false,
        }
    }
    fn clear(&mut self) {
        self.input.fill([0.0; 2]);
        self.output.fill([0.0; 2]);
        (self.i, self.aim, self.ready, self.begun) = (0, None, false, false);
    }
    fn run(&mut self, x: &mut [[f64; 2]], s: &EqSound, want: &[[f64; POINTS]; 2]) {
        self.design(s, want, x.len());
        for f in x {
            let out = self.output[self.i];
            self.input[N - HOP + self.i] = f.map(|v| v as f32);
            *f = out.map(|v| v as f64);
            self.i += 1;
            if self.i == HOP {
                self.i = 0;
                self.block();
            }
        }
    }
    /// Works the filter out bit by bit, so that no moment takes long.
    fn design(&mut self, s: &EqSound, want: &[[f64; POINTS]; 2], frames: usize) {
        let same = self.aim.as_ref().is_some_and(|(a, w)| a.curve == s.curve && a.split == s.split && w == want);
        let idle = self.step >= BINS + 2;
        if idle && !self.ready && !same || self.aim.is_none() {
            self.aim = Some((*s, *want));
            self.step = 0;
            for (f, b) in self.forms.iter_mut().zip(&s.curve) {
                *f = band_form(b);
            }
        } else if idle {
            return;
        }
        if self.step < BINS {
            // Ready well before the block is full.
            let end = (self.step + BINS * frames / (HOP * 3 / 4) + 1).min(BINS);
            let Some((s, want)) = self.aim else { return };
            for k in self.step..end {
                let m = self.matrix(k, &s, &want);
                for (n, v) in m.into_iter().enumerate() {
                    self.next[n][k] = v as f32;
                }
            }
            self.step = end;
            return;
        }
        // Two of the four at a time: into time, cut to length, and back.
        let two = (self.step - BINS) * 2;
        let [re, im] = &mut self.work;
        for k in 0..N {
            let b = k.min(N - k);
            (re[k], im[k]) = (self.next[two][b], self.next[two + 1][b]);
        }
        crate::listen::fft(re, im, &self.turns);
        for k in 0..N {
            let w = self.win[k] / N as f32;
            (re[k], im[k]) = (re[k] * w, im[k] * w);
        }
        crate::listen::fft(re, im, &self.turns);
        self.next[two].copy_from_slice(&re[..BINS]);
        self.next[two + 1].copy_from_slice(&im[..BINS]);
        self.step += 1;
        self.ready = self.step == BINS + 2;
    }
    /// What the whole does to one step of the spectrum.
    fn matrix(&self, k: usize, s: &EqSound, want: &[[f64; POINTS]; 2]) -> [f64; 4] {
        let hz = k as f64 * self.rate / N as f64;
        let mut m = [1.0, 0.0, 0.0, 1.0];
        for (b, f) in s.curve.iter().zip(&self.forms).filter(|(b, _)| b.works()) {
            let g = f.gain(hz / b.freq as f64);
            let (a, d, x) = match b.side {
                Side::Both => (g, g, 0.0),
                Side::Left => (g, 1.0, 0.0),
                Side::Right => (1.0, g, 0.0),
                Side::Mid => ((g + 1.0) / 2.0, (g + 1.0) / 2.0, (g - 1.0) / 2.0),
                Side::Sides => ((g + 1.0) / 2.0, (g + 1.0) / 2.0, (1.0 - g) / 2.0),
            };
            m = [a * m[0] + x * m[2], a * m[1] + x * m[3], x * m[0] + d * m[2], x * m[1] + d * m[3]];
        }
        if s.split.on {
            let v = split_levels(&s.split);
            let low = |cut: f64| 1.0 / (1.0 + (hz / cut).powi(4));
            let (a, b) = (low(s.split.low as f64), low((s.split.high as f64).max(s.split.low as f64 * 1.1)));
            let g = a * v[0] + (1.0 - a) * (b * v[1] + (1.0 - b) * v[2]);
            m = m.map(|v| v * g);
        }
        // Between the points by a curve that runs through all of them.
        let x = self.place[k].clamp(0.0, POINTS as f32 - 1.0) as f64;
        let (i, t) = (x.floor() as usize, x.fract());
        for c in 0..2 {
            let p = |j: isize| want[c][(i as isize + j).clamp(0, POINTS as isize - 1) as usize];
            let (p0, p1, p2, p3) = (p(-1), p(0), p(1), p(2));
            let v = p1 + 0.5 * t * (p2 - p0 + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)));
            let g = if v == 0.0 { 1.0 } else { 10f64.powf(v / 20.0) };
            m[c * 2] *= g;
            m[c * 2 + 1] *= g;
        }
        m
    }
    fn block(&mut self) {
        for (k, f) in self.input.iter().enumerate() {
            (self.re[k], self.im[k]) = (f[0], f[1]);
        }
        self.input.copy_within(HOP.., 0);
        crate::listen::fft(&mut self.re, &mut self.im, &self.turns);
        let change = self.ready;
        if !self.begun && change {
            std::mem::swap(&mut self.now, &mut self.next);
            (self.begun, self.ready) = (true, false);
        }
        let change = change && self.ready;
        if change {
            Self::through(&self.re, &self.im, &self.next, &mut self.keep, &self.turns);
        }
        Self::through(&self.re, &self.im, &self.now, &mut self.work, &self.turns);
        const AT: usize = N - 2 * HOP;
        for (i, o) in self.output.iter_mut().enumerate() {
            let old = [self.work[1][AT + i], self.work[0][AT + i]];
            *o = if change {
                let t = 0.5 - 0.5 * (PI * (i as f32 + 0.5) / HOP as f32).cos();
                [old[0] + (self.keep[1][AT + i] - old[0]) * t, old[1] + (self.keep[0][AT + i] - old[1]) * t]
            } else {
                old
            };
        }
        if change {
            std::mem::swap(&mut self.now, &mut self.next);
            self.ready = false;
        }
    }
    /// Filters a spectrum that holds left and right in its two halves. The sides come out swapped, which is
    /// how the same transform works backwards.
    fn through(re: &[f32], im: &[f32], h: &[Vec<f32>; 4], out: &mut [Vec<f32>; 2], turns: &[(f32, f32)]) {
        let [o_re, o_im] = out;
        for k in 0..N {
            let (j, b) = ((N - k) % N, k.min(N - k));
            let l = [(re[k] + re[j]) * 0.5, (im[k] - im[j]) * 0.5];
            let r = [(im[k] + im[j]) * 0.5, (re[j] - re[k]) * 0.5];
            let y = |i: usize| (l[i] * h[0][b] + r[i] * h[1][b], l[i] * h[2][b] + r[i] * h[3][b]);
            let ((la, ra), (lb, rb)) = (y(0), y(1));
            // left + i right, with its two parts exchanged.
            (o_im[k], o_re[k]) = ((la - rb) / N as f32, (lb + ra) / N as f32);
        }
        crate::listen::fft(o_re, o_im, turns);
    }
}

pub struct Player {
    rate: f32,
    mover: Mover,
    mode: (bool, bool),
    curve: [Strip; BANDS],
    three: Three,
    graphic: Graphic,
    parts: Vec<Part>,
    twice: Twice,
    spectral: Spectral,
    /// The original, held back until the changed sound is ready.
    dry: Vec<[f32; 2]>,
    at: usize,
    /// Volume in, volume out and mix, as they move.
    vol: Option<[f64; 3]>,
    dc: [f64; 2],
}
impl Player {
    pub fn new(rate: f32) -> Player {
        Player {
            rate,
            mover: Mover::new(),
            mode: (false, false),
            curve: Default::default(),
            three: Three::default(),
            graphic: Graphic::new(rate as f64),
            parts: (0..UNITS).map(|_| Part::new(rate)).collect(),
            twice: Twice::new(),
            spectral: Spectral::new(rate as f64),
            dry: vec![[0.0; 2]; 8192],
            at: 0,
            vol: None,
            dc: [0.0; 2],
        }
    }
    pub fn clear(&mut self) {
        self.mover = Mover::new();
        self.curve = Default::default();
        self.three = Three::default();
        self.graphic.clear();
        self.parts.iter_mut().for_each(Part::reset);
        self.twice.clear();
        self.spectral.clear();
        self.dry.fill([0.0; 2]);
        (self.vol, self.dc) = (None, [0.0; 2]);
    }

    pub fn run(&mut self, buf: &mut [[f32; 2]], fx: &EqFilter, s: &Scene) -> bool {
        let mode = (fx.sound.whole.linear, fx.sound.whole.fine);
        if mode != self.mode {
            // The sound jumps in time here anyway.
            self.clear();
            self.mode = mode;
        }
        let late = fx.lateness();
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
            self.slice(part, fx, &sound, late);
        }
        true
    }

    fn slice(&mut self, buf: &mut [[f32; 2]], fx: &EqFilter, s: &EqSound, late: usize) {
        let n = buf.len();
        let want = [db(s.whole.input) as f64, db(s.whole.level) as f64, s.whole.mix as f64];
        let mut vol = self.vol.unwrap_or(want);
        let want: [f64; 3] = std::array::from_fn(|i| toward(vol[i], want[i], n as f64 / self.rate as f64));
        self.vol = Some(want);
        let grow: [f64; 3] = std::array::from_fn(|i| (want[i] - vol[i]) / n as f64);
        let mut wet = [[0.0f64; 2]; SLICE];
        let wet = &mut wet[..n];
        for (w, f) in wet.iter_mut().zip(buf.iter()) {
            vol[0] += grow[0];
            *w = f.map(|v| v as f64 * vol[0]);
        }
        let secs = n as f32 / self.rate;
        let by = 1.0 - (-secs as f64 / 0.002).exp();
        self.graphic.follow(fx, &s.draw, secs);
        let (linear, fine) = self.mode;
        if linear {
            self.spectral.run(wet, s, &self.graphic.want);
        }
        let color = s.whole.curve_character;
        let rate = self.rate * if fine { 2.0 } else { 1.0 };
        let (curve, three, graphic, parts) = (&mut self.curve, &mut self.three, &mut self.graphic, &mut self.parts);
        let mut work = |x: &mut [[f64; 2]]| {
            if !linear {
                for (b, k) in curve.iter_mut().zip(&s.curve) {
                    b.run(x, k, color, rate as f64, by);
                }
                three.run(x, &s.split, rate as f64);
                graphic.run(x, fine);
            }
            filters(parts, x, s, rate, by);
        };
        if fine { self.twice.run::<{ SLICE * 2 }>(wet, work) } else { work(wet) }
        // The warm colour is uneven, which would leave the sound off its middle.
        if color == Character::Warm && !linear {
            let slow = 1.0 - (-TAU as f64 * 5.0 / self.rate as f64).exp();
            for w in wet.iter_mut() {
                for c in 0..2 {
                    self.dc[c] += (w[c] - self.dc[c]) * slow;
                    w[c] -= self.dc[c];
                }
            }
        }
        let len = self.dry.len();
        for (w, f) in wet.iter().zip(buf) {
            vol[1] += grow[1];
            vol[2] += grow[2];
            self.dry[self.at] = *f;
            let old = self.dry[(self.at + len - late) % len];
            self.at = (self.at + 1) % len;
            for c in 0..2 {
                let o = old[c] as f64;
                f[c] = if vol[2] == 1.0 { w[c] * vol[1] } else { (o + (w[c] - o) * vol[2]) * vol[1] } as f32;
            }
        }
    }
}

/// The eight filters, connected as their routes say.
fn filters(parts: &mut [Part], x: &mut [[f64; 2]], s: &EqSound, rate: f32, by: f64) {
    if !s.filter.iter().any(|u| u.on) {
        parts.iter_mut().filter(|p| p.is.is_some()).for_each(Part::reset);
        return;
    }
    let n = x.len();
    let mut source = [[0.0f64; 2]; SLICE * 2];
    source[..n].copy_from_slice(x);
    let mut sum = [[0.0f64; 2]; SLICE * 2];
    let mut fed = [[0.0f64; 2]; SLICE * 2];
    let mut row = false;
    for (p, u) in parts.iter_mut().zip(&s.filter) {
        if !u.on {
            if p.is.is_some() {
                p.reset();
            }
            continue;
        }
        let mut y = [[0.0f64; 2]; SLICE * 2];
        for i in 0..n {
            let from = match u.route {
                Route::Row => x[i],
                Route::Side => source[i],
                Route::Fed => [0.0; 2],
            };
            y[i] = [from[0] + fed[i][0], from[1] + fed[i][1]];
        }
        let first = p.is.is_none();
        p.run(&mut y[..n], u, rate, by);
        for i in 0..n {
            fed[i] = y[i].map(|v| v * u.next as f64);
        }
        // Straight ahead leaves the volume alone, and turning to a side lowers the other.
        let to = [1.0 - u.pan.max(0.0), 1.0 + u.pan.min(0.0)].map(|v| v as f64 * level(u.level));
        if first {
            (p.vol[1], p.vol[2]) = (to[0], to[1]);
        }
        let to = [1, 2].map(|i| toward(p.vol[i], to[i - 1], n as f64 / rate as f64));
        let grow = [(to[0] - p.vol[1]) / n as f64, (to[1] - p.vol[2]) / n as f64];
        for v in &mut y[..n] {
            p.vol[1] += grow[0];
            p.vol[2] += grow[1];
            *v = [v[0] * p.vol[1], v[1] * p.vol[2]];
        }
        (p.vol[1], p.vol[2]) = (to[0], to[1]);
        if u.route == Route::Row {
            row = true;
            x.copy_from_slice(&y[..n]);
        } else {
            for (s, v) in sum.iter_mut().zip(&y[..n]) {
                *s = [s[0] + v[0], s[1] + v[1]];
            }
        }
    }
    for (v, s) in x.iter_mut().zip(&sum) {
        *v = if row { [v[0] + s[0], v[1] + s[1]] } else { *s };
    }
}

#[cfg(test)]
mod tests {
    use crate::effects::Large;
    use super::*;
    use crate::sounds::Settings;

    const RATE: f32 = 48000.0;

    fn play(fx: &EqFilter, x: &[[f32; 2]], pos: Option<f64>) -> Vec<[f32; 2]> {
        let mut p = Player::new(RATE);
        let ticks = 140.0 / 60.0 * PPQ as f64 / RATE as f64;
        let mut out = x.to_vec();
        for (i, b) in out.chunks_mut(61).enumerate() {
            let pos = pos.map(|p| p + (i * 61) as f64 * ticks);
            p.run(b, fx, &Scene { rate: RATE, bpm: 140.0, pos, ticks, key: &[] });
        }
        out
    }
    /// A tone with a whole number of turns in the part that is measured.
    fn tone(hz: f64, loud: f32, secs: f32) -> Vec<[f32; 2]> {
        (0..(secs * RATE) as usize).map(|i| [(i as f64 * hz / RATE as f64 * std::f64::consts::TAU).sin() as f32 * loud; 2]).collect()
    }
    /// How strong a frequency is in the last half second, for each side.
    fn at_hz(x: &[[f32; 2]], hz: f64) -> [f64; 2] {
        let w = &x[x.len() - 24000..];
        std::array::from_fn(|c| {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, f) in w.iter().enumerate() {
                let (s, co) = (i as f64 * hz / RATE as f64 * std::f64::consts::TAU).sin_cos();
                let v = f[c] as f64 * (1.0 - (i as f64 / 24000.0 * std::f64::consts::TAU).cos());
                (re, im) = (re + v * co, im + v * s);
            }
            2.0 * re.hypot(im) / w.len() as f64
        })
    }
    fn to_db(v: f64) -> f64 {
        20.0 * v.max(1e-9).log10()
    }
    /// How many dB an effect changes a frequency by.
    fn gain(fx: &EqFilter, hz: f64) -> [f64; 2] {
        at_hz(&play(fx, &tone(hz, 0.05, 1.0), None), hz).map(|v| to_db(v / 0.05))
    }
    fn near(a: f64, b: f64, by: f64, what: &str) {
        assert!((a - b).abs() <= by, "{what}: {a:.3} instead of {b:.3}");
    }
    fn noise(n: usize) -> Vec<[f32; 2]> {
        let mut r = Rng(77);
        (0..n).map(|_| [r.next() * 0.3, r.next() * 0.3]).collect()
    }
    fn with(f: impl FnOnce(&mut EqFilter)) -> EqFilter {
        let mut x = EqFilter::default();
        f(&mut x);
        x
    }
    fn band(kind: CurveKind, slope: Slope, freq: f32, gain: f32, q: f32) -> EqFilter {
        with(|x| x.sound.curve[3] = CurveBand { on: true, kind, slope, freq, gain, q, side: Side::Both })
    }

    #[test]
    fn a_new_one_changes_nothing_at_all() {
        let x = noise(5000);
        assert_eq!(play(&EqFilter::default(), &x, None), x);
        // The other two modes only make it late.
        for (linear, fine, by) in [(true, false, 1e-4), (false, true, 2e-2), (true, true, 2e-2)] {
            let e = with(|e| (e.sound.whole.linear, e.sound.whole.fine) = (linear, fine));
            let y = play(&e, &tone(1000.0, 0.5, 0.5), None);
            let late = e.lateness();
            assert_eq!(late, linear as usize * LINEAR + fine as usize * FINE);
            let x = tone(1000.0, 0.5, 0.5);
            let off = (LINEAR * 2..20000).map(|i| (y[i][0] - x[i - late][0]).abs()).fold(0.0, f32::max);
            assert!(off < by * 0.1, "{linear} {fine}: {off}");
        }
        let e = with(|e| e.sound.whole.fine = true);
        for hz in [20.0, 1000.0, 10000.0, 18000.0, 20000.0] {
            near(gain(&e, hz)[0], 0.0, 0.02, &format!("fine at {hz}"));
        }
    }

    #[test]
    fn bands_are_where_the_knobs_say() {
        use CurveKind::*;
        for slope in Slope::ALL.iter().copied() {
            let m = slope as u32 as f64 + 1.0;
            for hz in [50.0, 1000.0, 8000.0] {
                for db in [-12.0, 6.0, 24.0] {
                    near(gain(&band(Bell, slope, hz as f32, db, 1.0), hz)[0], db as f64, 0.02, "bell");
                    for k in [LowShelf, HighShelf] {
                        near(gain(&band(k, slope, hz as f32, db, 0.7071), hz)[0], db as f64 / 2.0, 0.02, "shelf");
                    }
                }
                for k in [LowCut, HighCut] {
                    let b = band(k, slope, hz as f32, 0.0, 0.7071);
                    near(gain(&b, hz)[0], -3.01, 0.02, "cut");
                }
                near(gain(&band(Band, slope, hz as f32, 0.0, 2.0), hz)[0], 0.0, 0.02, "band");
                assert!(gain(&band(Notch, slope, hz as f32, 0.0, 2.0), hz)[0] < -60.0);
                near(gain(&band(Phase, slope, hz as f32, 0.0, 2.0), hz)[0], 0.0, 0.01, "phase");
            }
            // An octave further, and as steep as it says. 200 Hz is far enough down for the ideal shape.
            near(gain(&band(HighCut, slope, 100.0, 0.0, 0.7071), 200.0)[0], -10.0 * (1.0 + 2f64.powf(4.0 * m)).log10(), 0.05, "octave up");
            near(gain(&band(LowCut, slope, 400.0, 0.0, 0.7071), 200.0)[0], -10.0 * (1.0 + 2f64.powf(4.0 * m)).log10(), 0.05, "octave down");
            // The far ends of the shelves.
            near(gain(&band(LowShelf, slope, 2000.0, 9.0, 0.7071), 60.0)[0], 9.0, 0.03, "low end");
            near(gain(&band(HighShelf, slope, 500.0, -9.0, 0.7071), 16000.0)[0], -9.0, 0.03, "high end");
        }
        // Half of a bell's gain is where its Q says: Q 1.4142 is an octave wide.
        for hz in [1000.0 / 2f64.sqrt(), 1000.0 * 2f64.sqrt()] {
            let hz = (hz / 2.0).round() * 2.0;
            near(gain(&band(Bell, Slope::S12, 1000.0, 12.0, 1.4142), hz)[0], 6.0, 0.06, "width");
        }
    }

    #[test]
    fn what_is_drawn_is_what_sounds() {
        for (kind, slope) in [(CurveKind::Bell, Slope::S48), (CurveKind::HighShelf, Slope::S36), (CurveKind::Notch, Slope::S24)] {
            let e = band(kind, slope, 3000.0, 10.0, 1.5);
            for hz in [500.0, 2000.0, 4000.0, 9000.0, 18000.0] {
                near(gain(&e, hz)[0], band_gain(&e.sound.curve[3], hz as f32, RATE) as f64, 0.05, &format!("{kind:?} {hz}"));
            }
        }
        for kind in UnitKind::ALL.iter().copied() {
            for resonance in [0.1, 0.6] {
                let u = Unit { on: true, kind, slope: Slope::S24, cutoff: 1500.0, resonance, gain: 8.0, high: 0.4, band: -0.5, vowel: 1.3, ..Unit::default() };
                let e = with(|e| e.sound.filter[0] = u);
                for hz in [300.0, 1500.0, 2400.0, 6000.0] {
                    let (a, b) = (gain(&e, hz)[0], unit_gain(&u, hz as f32, RATE) as f64);
                    let by = if kind == UnitKind::Ladder { 1.0 } else { 0.15 };
                    near(a.max(-60.0), b.max(-60.0), by, &format!("{kind:?} {resonance} {hz}"));
                }
            }
        }
    }

    #[test]
    fn fine_and_linear_keep_the_ideal_shape() {
        let ideal = |e: &EqFilter, hz: f64| 20.0 * band_form(&e.sound.curve[3]).gain(hz / e.sound.curve[3].freq as f64).log10();
        // Doubling the rate takes away most of what the highest treble is off by.
        for (linear, fine) in [(true, false), (false, true)] {
            for (k, s) in [(CurveKind::Bell, Slope::S12), (CurveKind::HighShelf, Slope::S24), (CurveKind::HighCut, Slope::S24)] {
                let mut e = band(k, s, 9000.0, 9.0, 1.0);
                (e.sound.whole.linear, e.sound.whole.fine) = (linear, fine);
                for hz in [1000.0, 6000.0, 12000.0, 16000.0] {
                    let plain = band_gain(&e.sound.curve[3], hz as f32, RATE) as f64 - ideal(&e, hz);
                    let by = 0.05 + if fine { plain.abs() * 0.3 } else { 0.0 };
                    near(gain(&e, hz)[0], ideal(&e, hz), by, &format!("{k:?} linear {linear} fine {fine} {hz}"));
                }
            }
        }
        // Linear moves every frequency by the same time.
        let mut e = band(CurveKind::Bell, Slope::S12, 1000.0, 12.0, 1.0);
        e.sound.whole.linear = true;
        let mut x = vec![[0.0f32; 2]; 14000];
        x[2000] = [1.0, 0.5];
        let y = play(&e, &x, None);
        for i in 1..1500 {
            let (a, b) = (y[2000 + LINEAR - i], y[2000 + LINEAR + i]);
            assert!((a[0] - b[0]).abs() < 1e-4 && (a[1] * 2.0 - a[0]).abs() < 1e-4, "{i} {a:?} {b:?}");
        }
    }

    #[test]
    fn sides_and_middle_are_apart() {
        for linear in [false, true] {
            for (side, tones) in [
                (Side::Left, [9.0, 0.0, 9.0, 0.0]), (Side::Right, [0.0, 9.0, 0.0, 9.0]), (Side::Mid, [9.0, 9.0, 0.0, 0.0]), (Side::Sides, [0.0, 0.0, 9.0, 9.0]),
            ] {
                let mut e = band(CurveKind::Bell, Slope::S12, 1000.0, 9.0, 1.0);
                (e.sound.curve[3].side, e.sound.whole.linear) = (side, linear);
                let x = tone(1000.0, 0.1, 1.0);
                let y = at_hz(&play(&e, &x, None), 1000.0);
                let turned: Vec<_> = x.iter().map(|f| [f[0], -f[1]]).collect();
                let z = at_hz(&play(&e, &turned, None), 1000.0);
                for (a, b) in [y[0], y[1], z[0], z[1]].into_iter().zip(tones) {
                    near(to_db(a / 0.1), b, 0.03, &format!("{side:?} {linear}"));
                }
            }
        }
    }

    #[test]
    fn the_split_adds_up_and_its_volumes_are_exact() {
        for linear in [false, true] {
            let e = |a: f32, b: f32, c: f32| with(|e| {
                e.sound.whole.linear = linear;
                e.sound.split = Split { on: true, low_level: a, middle_level: b, high_level: c, ..Split::default() };
            });
            for hz in [40.0, 200.0, 800.0, 3000.0, 12000.0] {
                near(gain(&e(0.0, 0.0, 0.0), hz)[0], 0.0, 0.02, "split");
            }
            let x = e(6.0, -60.0, -12.0);
            near(gain(&x, 30.0)[0], 6.0, 0.05, "bass");
            near(gain(&x, 14000.0)[0], -12.0, 0.05, "treble");
            assert!(gain(&x, 800.0)[0] < -25.0);
        }
    }

    #[test]
    fn a_drawn_curve_meets_its_points() {
        let mut r = Rng(5);
        let jumpy: [f32; POINTS] = std::array::from_fn(|_| r.next() * 9.0);
        let smooth: [f32; POINTS] = std::array::from_fn(|i| 10.0 * (i as f32 * 0.5).sin());
        for (volume, by) in [(jumpy, 0.35), (smooth, 0.15)] {
            for (linear, fine) in [(false, false), (false, true), (true, false)] {
                let e = with(|e| {
                    e.bank_mut(0).volume = volume;
                    (e.sound.whole.linear, e.sound.whole.fine) = (linear, fine);
                });
                // The narrow ones at the bottom are more than `linear` can tell apart.
                for i in if linear { 14 } else { 0 }..POINTS {
                    let hz = point_hz(i as f32) as f64;
                    near(gain(&e, hz)[0], volume[i] as f64, by, &format!("{hz} linear {linear} fine {fine}"));
                }
            }
        }
    }

    #[test]
    fn drawn_curves_blend_shift_and_turn_over() {
        let mut e = with(|e| {
            e.bank_mut(0).volume = [6.0; POINTS];
            e.bank_mut(1).volume = [-2.0; POINTS];
            e.base.volume = [1.0; POINTS];
        });
        e.sound.draw.bank = 1.5;
        assert!(drawn(&e, &e.sound.draw)[0].iter().all(|v| (v - 3.0).abs() < 1e-6));
        e.sound.draw.mix = -1.0;
        assert!(drawn(&e, &e.sound.draw)[1].iter().all(|v| (v + 3.0).abs() < 1e-6));
        let mut e = EqFilter::default();
        e.bank_mut(0).volume[10] = 8.0;
        e.sound.draw.shift = 3.0;
        assert_eq!(drawn(&e, &e.sound.draw)[0][13], 8.0);
        e.sound.draw.shift = 0.0;
        e.bank_mut(0).pan = [1.0; POINTS];
        let d = drawn(&e, &e.sound.draw);
        assert!(d[0][5] < -23.0 && d[1][5] == 0.0);
    }

    #[test]
    fn filters_connect_as_their_routes_say() {
        let unit = |kind, cutoff, route| Unit { on: true, kind, cutoff, route, slope: Slope::S48, ..Unit::default() };
        let mut e = EqFilter::default();
        e.sound.filter[0] = unit(UnitKind::Low, 300.0, Route::Row);
        e.sound.filter[1] = unit(UnitKind::High, 3000.0, Route::Row);
        assert!(gain(&e, 1000.0)[0] < -60.0 && gain(&e, 100.0)[0] < -60.0, "in a row nothing is left");
        e.sound.filter[0].route = Route::Side;
        e.sound.filter[1].route = Route::Side;
        near(gain(&e, 60.0)[0], 0.0, 0.05, "side by side below");
        near(gain(&e, 12000.0)[0], 0.0, 0.05, "side by side above");
        assert!(gain(&e, 1000.0)[0] < -30.0);
        // Fed only by what the first sends on, upside down, it takes away what the first gives.
        e.sound.filter[1] = Unit { on: true, kind: UnitKind::Mix, low: 1.0, band: 1.0, high: 1.0, route: Route::Fed, resonance: 0.0, ..Unit::default() };
        e.sound.filter[0].next = -1.0;
        let y = gain(&e, 100.0)[0];
        assert!(y < -10.0, "{y}");
        e.sound.filter[0].pan = -1.0;
        e.sound.filter[1].on = false;
        let [l, r] = gain(&e, 60.0);
        near(l, 0.0, 0.05, "left");
        assert!(r < -100.0);
    }

    fn rms(x: &[[f32; 2]]) -> f64 {
        to_db((x[12000..].iter().flatten().map(|v| (*v as f64).powi(2)).sum::<f64>() / (x.len() - 12000) as f64 / 2.0).sqrt())
    }

    #[test]
    fn characters_are_about_as_loud_and_not_the_same() {
        // Three saws as an example of real sound, not a loud one and a loud one.
        let saws = |loud: f32| -> Vec<[f32; 2]> {
            (0..48000).map(|i| [[110.0f32, 165.0, 221.0].iter().map(|h| ((i as f32 * h / RATE).fract() * 2.0 - 1.0) * loud).sum::<f32>(); 2]).collect()
        };
        for loud in [0.05, 0.2] {
            let x = saws(loud);
            let mut list: Vec<(String, EqFilter)> = vec![("bell".into(), band(CurveKind::Bell, Slope::S12, 900.0, 12.0, 1.0)), ("shelf".into(), band(CurveKind::LowShelf, Slope::S12, 200.0, 9.0, 0.7))];
            for kind in UnitKind::ALL.iter().copied() {
                for (resonance, drive) in [(0.0, 0.0), (0.6, 0.0), (0.3, 18.0)] {
                    let u = Unit { on: true, kind, cutoff: 900.0, resonance, drive, gain: 9.0, band: 0.5, slope: Slope::S24, ..Unit::default() };
                    list.push((format!("{kind:?} {resonance} {drive}"), with(|e| e.sound.filter[0] = u)));
                }
            }
            for (name, mut e) in list {
                let all: Vec<_> = Character::ALL.iter().map(|c| {
                    e.set_character(*c);
                    play(&e, &x, None)
                }).collect();
                let l: Vec<f64> = all.iter().map(|y| rms(y)).collect();
                println!("LOUD {name} {loud} {:?}", l.iter().map(|v| ((v - l[0]) * 100.0).round() / 100.0).collect::<Vec<_>>());
                for (i, v) in l.iter().enumerate() {
                    assert!((v - l[0]).abs() < 1.0, "{name} {loud} {i}: {l:?}");
                }
                for i in 1..4 {
                    for j in 0..i {
                        let d: Vec<_> = all[i].iter().zip(&all[j]).map(|(a, b)| [a[0] - b[0], a[1] - b[1]]).collect();
                        assert!(rms(&d) > l[0] - 75.0, "{name} {i} and {j} are the same");
                    }
                }
            }
        }
    }

    #[test]
    fn nothing_clicks_or_blows_up() {
        let x = noise(24000);
        let mut r = Rng(9);
        for round in 0..60 {
            let mut e = EqFilter::default();
            let any = |r: &mut Rng, n: usize| ((r.next() * 0.5 + 0.5) * n as f32) as usize % n;
            for b in &mut e.sound.curve {
                (b.on, b.kind, b.slope, b.side) = (r.next() > 0.0, CurveKind::ALL[any(&mut r, 8)], Slope::ALL[any(&mut r, 4)], Side::ALL[any(&mut r, 5)]);
            }
            for u in &mut e.sound.filter {
                (u.on, u.kind, u.slope) = (r.next() > 0.0, UnitKind::ALL[any(&mut r, 12)], Slope::ALL[any(&mut r, 4)]);
                (u.route, u.character) = (Route::ALL[any(&mut r, 3)], Character::ALL[any(&mut r, 4)]);
            }
            (e.sound.split.on, e.sound.whole.linear, e.sound.whole.fine) = (r.next() > 0.0, round % 4 == 1, round % 3 == 1);
            let mut names = vec![];
            for i in 1..=8 {
                names.extend(["freq", "gain", "q"].map(|k| format!("curve{i}.{k}")));
                names.extend(["cutoff", "resonance", "gain", "drive", "vowel", "next"].map(|k| format!("filter{i}.{k}")));
            }
            for n in names {
                let (v, range) = e.sound.knob(&n).unwrap();
                *v = range.real(r.next() * 0.5 + 0.5);
            }
            // Fast movement of what is hardest to move.
            e.motion.lfo[0].rate = 40.0;
            e.motion.lfo[0].sync = false;
            for to in ["curve2.freq", "curve5.q", "filter1.cutoff", "filter2.cutoff", "filter3.resonance", "filter4.cutoff"] {
                e.motion.links.push(crate::moves::Tie { from: crate::moves::From::Lfo1, by: crate::moves::From::Always, to: to.into(), amount: 0.5 });
            }
            e.tame();
            let y = play(&e, &x, Some(0.0));
            assert!(y.iter().flatten().all(|v| v.is_finite()), "round {round}");
        }
        // Turning a knob in the middle of a held tone makes no click: the fastest change stays that of a tone.
        let x = tone(200.0, 0.3, 0.6);
        for name in ["curve4.gain", "curve4.freq", "filter1.cutoff", "level", "input", "filter1.level", "filter1.pan", "split.low_level"] {
            let mut e = band(CurveKind::Bell, Slope::S12, 700.0, 6.0, 1.0);
            (e.sound.filter[0].on, e.sound.split.on, e.sound.filter[0].cutoff) = (true, true, 3000.0);
            let mut p = Player::new(RATE);
            let mut y = x.clone();
            for (i, b) in y.chunks_mut(64).enumerate() {
                if i == 200 {
                    let (v, r) = e.sound.knob(name).unwrap();
                    *v = r.real(0.7);
                }
                p.run(b, &e, &Scene { rate: RATE, bpm: 140.0, pos: None, ticks: 0.0, key: &[] });
            }
            let top = y[6000..].iter().map(|f| f[0].abs().max(f[1].abs())).fold(0.0, f32::max);
            let bend = y[6000..].windows(3).map(|w| (w[0][0] - 2.0 * w[1][0] + w[2][0]).abs()).fold(0.0, f32::max);
            println!("CLICK {name} {:.4}", bend / top);
            assert!(bend / top < 0.03, "{name}: {bend} of {top}");
        }
    }

    #[test]
    fn it_moves_in_time_with_the_song() {
        // A pattern of four steps that opens and shuts the volume, half a bar in.
        let mut e = EqFilter::default();
        e.turn(serde_json::json!({"pattern.1": "steps 1 0 0.5 0", "lane1.steps": 4, "lane1.smooth": 0, "filter1.on": true, "filter1.kind": "Mix",
            "filter1.high": 1, "filter1.band": 1, "filter1.level": -60, "links": [{"from": "Lane1", "to": "filter1.level", "amount": 0.8333}]}).as_object().unwrap()).unwrap().unwrap();
        let step = (60.0 / 140.0 / 4.0 * RATE) as usize;
        let y = play(&e, &tone(1000.0, 0.5, 1.0), Some(8.0 * STEP as f64));
        let loud = |i: usize| {
            let w = &y[i * step + 600..(i + 1) * step - 600];
            to_db((w.iter().map(|f| (f[0] as f64).powi(2)).sum::<f64>() / w.len() as f64 * 2.0).sqrt() / 0.5)
        };
        for round in 0..2 {
            near(loud(round * 4), 0.0, 0.05, "open");
            assert!(loud(round * 4 + 1) < -80.0 && loud(round * 4 + 3) < -80.0);
            near(loud(round * 4 + 2), -30.0, 0.05, "half");
        }
        // The follower opens a filter with the sound.
        let mut e = EqFilter::default();
        e.turn(serde_json::json!({"follow.floor": -40, "follow.top": 0, "links": [{"from": "Loud", "to": "level", "amount": 0.5}]}).as_object().unwrap()).unwrap().unwrap();
        near(gain(&e, 1000.0)[0], 60.0 * 0.5 * (40.0 - 26.02) / 40.0, 0.3, "follower");
    }
}
