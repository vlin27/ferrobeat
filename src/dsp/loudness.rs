//! The sound of Loudness. Nothing here allocates after construction.

use super::bass::distort;
use super::eqfilter::{Cell, FINE, Section, Twice, level, toward, warp};
use super::moves::Mover;
use super::*;
use crate::bass::Character;
use crate::eqfilter::SILENT;
use crate::loudness::{Clip, Gate, Grade, Grip, Heard, Limit, Look, LoudSound, Loudness, Measure, Punch, Rule};
use crate::moves::{Drawn, nudge};
use crate::parts::Parts;

type Pair = [f64; 2];
/// How many dB a compressor changes a steady sound of this loudness by, for the picture.
pub fn turned(g: &Grip, loud: f64) -> f64 {
    let lift = ((g.lift_below as f64 - loud) * 0.75).clamp(0.0, g.lift as f64);
    Squeeze::want(&Grip { rule: Rule::Knobs, ..*g }, &Drawn { dots: vec![] }, loud) + lift
}
/// How much later the limiter gives its sound, in frames, so that it sees every peak coming.
pub const LIMIT: usize = 240;
/// The points of the filters that part the sound without shifting it, and how late they are.
const TAPS: usize = 1023;
const LINEAR: usize = TAPS / 2;
/// How early the compressors act, for each choice.
const LOOK: [usize; 3] = [0, 96, 480];
/// Where the peaks between samples are looked for: this many samples on each side.
const NEAR: usize = 6;
/// What can be shown while it plays, in dB: the gate, the three parts, the compressor, the aim and the limiter.
pub const METERS: usize = 7;

pub fn lateness(s: &LoudSound) -> usize {
    let one = LOOK[s.whole.look as usize] + s.whole.fine as usize * FINE;
    s.split.on as usize * (one + s.split.linear as usize * LINEAR)
        + s.comp.on as usize * one
        + (s.clip.on && s.whole.fine) as usize * FINE
        + s.limit.on as usize * LIMIT
}

fn in_db(v: f64) -> f64 {
    8.685_889_638_065_037 * v.max(1e-7).ln()
}
fn from_db(v: f64) -> f64 {
    (v * 0.115_129_254_649_702_29).exp()
}
/// How much of the way is done in one frame.
fn pace(secs: f64, rate: f64) -> f64 {
    1.0 - (-1.0 / (secs * rate).max(1e-3)).exp()
}
fn pole(hz: f64, rate: f64) -> f64 {
    1.0 - (-std::f64::consts::TAU * hz / rate).exp()
}

/// Gives back what came in some frames ago.
struct Wait {
    buf: Vec<Pair>,
    i: usize,
}
impl Wait {
    fn new(n: usize) -> Wait {
        Wait { buf: vec![[0.0; 2]; n + SLICE + 1], i: 0 }
    }
    fn clear(&mut self) {
        self.buf.fill([0.0; 2]);
    }
    fn run(&mut self, x: &mut [Pair], late: usize) {
        let n = self.buf.len();
        for v in x {
            self.buf[self.i] = *v;
            let at = self.i + n - late;
            *v = self.buf[if at >= n { at - n } else { at }];
            self.i = if self.i + 1 == n { 0 } else { self.i + 1 };
        }
    }
}

/// The highest value of the last while.
#[derive(Clone, Copy, Default)]
struct Hold {
    top: [f64; 8],
    i: usize,
    left: usize,
}
impl Hold {
    fn run(&mut self, v: f64, frames: usize) -> f64 {
        if frames < 8 {
            *self = Hold { top: [v; 8], ..Hold::default() };
            return v;
        }
        if self.left == 0 {
            self.i = (self.i + 1) % 8;
            (self.top[self.i], self.left) = (v, frames / 7);
        }
        self.left -= 1;
        self.top[self.i] = self.top[self.i].max(v);
        self.top.iter().copied().fold(f64::MIN, f64::max)
    }
}

/// Hears only a part of the sound.
#[derive(Clone, Copy, Default)]
struct Ear {
    low: Pair,
    high: Pair,
}
impl Ear {
    fn set(low_cut: f32, high_cut: f32, rate: f64) -> Pair {
        [
            if low_cut > 20.0 { pole(low_cut as f64, rate) } else { 0.0 },
            if high_cut < 20000.0 { pole(high_cut as f64, rate) } else { 0.0 },
        ]
    }
    fn run(&mut self, mut v: Pair, [under, over]: Pair) -> Pair {
        for c in 0..2 {
            if over > 0.0 {
                self.high[c] += (v[c] - self.high[c]) * over;
                v[c] = self.high[c];
            }
            if under > 0.0 {
                self.low[c] += (v[c] - self.low[c]) * under;
                v[c] -= self.low[c];
            }
        }
        v
    }
}

/// Rounds a wave off from `from` on, so that it never passes `top`. `hard` is 2 for soft and more for harder.
fn rounded(x: f64, from: f64, top: f64, hard: f64) -> f64 {
    let a = x.abs();
    if a <= from {
        return x;
    }
    let room = top - from;
    if room <= 1e-6 {
        return x.clamp(-top, top);
    }
    let u = (a - from) / room;
    let y = if hard == 2.0 { u / (1.0 + u * u).sqrt() } else { u / (1.0 + u.powf(hard)).powf(1.0 / hard) };
    (from + room * y).copysign(x)
}

/// Takes out a constant offset.
#[derive(Clone, Copy, Default)]
struct Centre(Pair);
impl Centre {
    fn run(&mut self, x: &mut [Pair], rate: f64) {
        let slow = pole(4.0, rate);
        for v in x {
            for c in 0..2 {
                self.0[c] += (v[c] - self.0[c]) * slow;
                v[c] -= self.0[c];
            }
        }
    }
}

/// How the turning down moves: quickly one way, slowly the other.
#[derive(Clone, Copy)]
struct Pace {
    /// The two steps of gripping and of letting go, for each frame.
    down: Pair,
    up: Pair,
    /// Letting go, once it is halfway.
    late: Option<Pair>,
    /// Peaks far above are caught faster.
    jump: bool,
    smart: bool,
    rate: f64,
    up_secs: Pair,
}
impl Pace {
    fn two(secs: f64, curve: f32) -> Pair {
        let k = (curve as f64 - 1.0) / 14.0;
        [secs * (1.0 - k), secs * k]
    }
    fn steps(t: Pair, rate: f64) -> Pair {
        [pace(t[0], rate), if t[1] > 0.0 { pace(t[1], rate) } else { 1.0 }]
    }
}
#[derive(Clone, Copy, Default)]
struct Moving {
    one: f64,
    two: f64,
    deep: f64,
    long: f64,
}
impl Moving {
    /// Goes towards `to`, in dB, where 0 is no change.
    fn run(&mut self, to: f64, p: &Pace) -> f64 {
        if to == 0.0 && self.two == 0.0 && self.one == 0.0 {
            self.long *= 1.0 - 2.0 / p.rate;
            return 0.0;
        }
        let grips = to.abs() > self.one.abs();
        let by = if grips {
            self.deep = to;
            let far = (to - self.one).abs();
            let k = p.down;
            if p.jump { [(k[0] * (1.0 + far / 6.0)).min(1.0), k[1]] } else { k }
        } else {
            match p.late {
                Some(l) if self.one.abs() < self.deep.abs() * 0.5 => l,
                _ if p.smart => {
                    let long = (self.long / (self.one.abs() + 0.5)).min(1.0);
                    Pace::steps(p.up_secs.map(|t| t * (0.4 + 3.6 * long * long)), p.rate)
                }
                _ => p.up,
            }
        };
        self.one += (to - self.one) * by[0];
        self.two += (self.one - self.two) * by[1];
        if p.smart {
            self.long += (self.one.abs() - self.long) * 2.0 / p.rate;
        }
        if to == 0.0 && self.one.abs() < 1e-4 && self.two.abs() < 1e-4 {
            (self.one, self.two, self.deep) = (0.0, 0.0, 0.0);
        }
        self.two
    }
}

/// A compressor with what belongs to it.
struct Squeeze {
    wait: Wait,
    ear: Ear,
    hold: [Hold; 2],
    mean: Pair,
    down: [Moving; 2],
    lift: Pair,
    twice: Twice,
    centre: Centre,
    vol: Option<[f64; 4]>,
    shown: f64,
}
impl Squeeze {
    fn new() -> Squeeze {
        Squeeze {
            wait: Wait::new(LOOK[2]),
            ear: Ear::default(),
            hold: Default::default(),
            mean: [0.0; 2],
            down: Default::default(),
            lift: [0.0; 2],
            twice: Twice::new(),
            centre: Centre::default(),
            vol: None,
            shown: 0.0,
        }
    }
    fn clear(&mut self) {
        self.wait.clear();
        self.twice.clear();
        (self.ear, self.hold, self.mean, self.down) = (Ear::default(), Default::default(), [0.0; 2], Default::default());
        (self.lift, self.centre, self.vol, self.shown) = ([0.0; 2], Centre::default(), None, 0.0);
    }

    /// How many dB to turn down, below 0, when the sound is this loud.
    fn want(g: &Grip, curve: &Drawn, loud: f64) -> f64 {
        let down = if g.rule == Rule::Drawn {
            let at = (loud / 60.0 + 1.0).clamp(0.0, 1.0);
            // Beyond the picture it goes on flat at the top and unchanged at the bottom.
            (curve.height(at as f32) as f64 - 1.0) * 60.0 - loud.max(-60.0)
        } else {
            let (over, knee) = (loud - g.threshold as f64, g.knee as f64);
            let over = if over * 2.0 <= -knee {
                return 0.0;
            } else if over * 2.0 >= knee {
                over
            } else {
                (over + knee * 0.5).powi(2) / (2.0 * knee)
            };
            let ratio = match g.character {
                // Reaches the ratio at 12 dB above, and goes on.
                Character::Vintage => 1.0 + (g.ratio as f64 - 1.0) * (over / 12.0).min(2.0),
                _ => g.ratio as f64,
            };
            over * (1.0 / ratio - 1.0)
        };
        down.clamp(-g.most as f64, 24.0)
    }

    fn run(&mut self, x: &mut [Pair], key: &[Pair], g: &Grip, curve: &Drawn, how: &Whole2) {
        let (n, rate) = (x.len(), how.rate);
        let want = [level(g.input), level(g.gain), g.width as f64, g.mix as f64];
        let mut vol = self.vol.unwrap_or(want);
        let to: [f64; 4] = std::array::from_fn(|i| toward(vol[i], want[i], n as f64 / rate));
        let grow: [f64; 4] = std::array::from_fn(|i| (to[i] - vol[i]) / n as f64);
        self.vol = Some(to);
        for (i, v) in x.iter_mut().enumerate() {
            let k = vol[0] + grow[0] * (i + 1) as f64;
            *v = v.map(|v| v * k);
        }

        let mut gains = [[0.0f64; 2]; SLICE];
        let busy = g.on || self.down.iter().any(|d| d.two != 0.0) || self.lift != [0.0; 2];
        if busy {
            let ear = Ear::set(g.low_cut, g.high_cut, rate);
            // A short hold hides the single waves of a low note, or the volume would shake along with them.
            let least = (g.release as f64 * 0.2).min(0.012);
            let hold = if g.measure == Measure::Peak { least.max(g.sustain as f64) } else { 0.0 };
            let frames = (hold * rate) as usize;
            let mean = pace((g.sustain as f64).max(0.01) * 0.5, rate);
            let up = Pace::two((g.release as f64 - if g.measure == Measure::Peak { least } else { 0.0 }).max(1e-4), g.release_curve);
            let late = match g.character {
                Character::Warm => g.release_late.max(g.release * 4.0),
                _ => g.release_late,
            };
            let p = Pace {
                down: Pace::steps(Pace::two(g.attack as f64, g.attack_curve), rate),
                up: Pace::steps(up, rate),
                late: (late > 0.0).then(|| Pace::steps(Pace::two(late as f64, g.release_curve), rate)),
                jump: g.character == Character::Aggressive,
                smart: g.smart,
                rate,
                up_secs: up,
            };
            let quick = p.down[0];
            let slow = p.up[0];
            for i in 0..n {
                let v = self.ear.run(if g.key { key[i] } else { x[i] }, ear);
                let loud: Pair = std::array::from_fn(|c| match g.measure {
                    Measure::Peak => self.hold[c].run(v[c].abs(), frames),
                    Measure::Average => {
                        self.mean[c] += (v[c] * v[c] - self.mean[c]) * mean;
                        // So that a plain tone reads the same both ways.
                        (self.mean[c] * 2.0).max(0.0).sqrt()
                    }
                });
                let both = loud[0].max(loud[1]);
                let link = g.link as f64;
                let one = |c: usize| in_db(loud[c] + (both - loud[c]) * link);
                let same = link >= 1.0 || loud[0] == loud[1];
                for c in 0..if same { 1 } else { 2 } {
                    let l = one(c);
                    let to = if g.on { Self::want(g, curve, l) } else { 0.0 };
                    let mut d = self.down[c].run(to, &p);
                    let lift = if g.on && g.lift > 0.0 {
                        // Hiss and silence stay where they are.
                        ((g.lift_below as f64 - l) * 0.75).clamp(0.0, g.lift as f64) * ((l + 84.0) / 14.0).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    if lift != self.lift[c] {
                        self.lift[c] += (lift - self.lift[c]) * if lift < self.lift[c] { quick } else { slow };
                        if lift == 0.0 && self.lift[c] < 1e-4 {
                            self.lift[c] = 0.0;
                        }
                    }
                    d += self.lift[c];
                    gains[i][c] = d;
                }
                if same {
                    (self.down[1], self.lift[1], gains[i][1]) = (self.down[0], self.lift[0], gains[i][0]);
                }
            }
        } else {
            (self.ear, self.hold, self.mean) = (Ear::default(), Default::default(), [0.0; 2]);
        }
        self.shown = gains[n - 1][0].min(gains[n - 1][1]);

        self.wait.run(x, LOOK[how.look as usize]);
        if busy {
            for (i, (v, d)) in x.iter_mut().zip(&gains).enumerate() {
                let mix = vol[3] + grow[3] * (i + 1) as f64;
                for c in 0..2 {
                    if d[c] != 0.0 {
                        v[c] *= 1.0 + (from_db(d[c]) - 1.0) * mix;
                        v[c] = coloured(g.character, v[c], (d[c].abs() / 12.0).min(1.0) * mix);
                    }
                }
            }
        }
        for (i, v) in x.iter_mut().enumerate() {
            let k = vol[1] + grow[1] * (i + 1) as f64;
            *v = v.map(|v| v * k);
        }
        let top = db(g.top) as f64;
        let from = (db(g.soft) as f64).min(top);
        let works = g.soft < 0.0 || g.top < 0.0;
        // The lower half keeps more of itself.
        let low = (from + (top - from) * g.uneven as f64, 2.0 + 14.0 * g.uneven as f64);
        let round = |x: &mut [Pair]| {
            if works {
                for v in x {
                    *v = v.map(|v| if v > 0.0 { rounded(v, from, top, 2.0) } else { rounded(v, low.0.min(top), top, low.1) });
                }
            }
        };
        if how.fine { self.twice.run::<{ SLICE * 2 }>(x, round) } else { round(x) }
        if works && g.uneven > 0.0 || busy && g.character == Character::Warm {
            self.centre.run(x, rate);
        } else {
            self.centre = Centre::default();
        }
        if vol[2] != 1.0 || to[2] != 1.0 {
            for (i, v) in x.iter_mut().enumerate() {
                let k = vol[2] + grow[2] * (i + 1) as f64;
                let (m, s) = ((v[0] + v[1]) * 0.5, (v[0] - v[1]) * 0.5 * k);
                *v = [m + s, m - s];
            }
        }
        vol = to;
        self.vol = Some(vol);
    }
}
/// The tone of a compressor: more of it the harder it works.
fn coloured(c: Character, x: f64, much: f64) -> f64 {
    match c {
        Character::Clean => x,
        Character::Warm => x + much * 0.16 * x * x / (1.0 + x.abs()),
        Character::Vintage => x - much * 0.18 * x * x * x / (1.0 + x * x),
        Character::Aggressive => x + much * 0.5 * x * (x * x) / (1.0 + 3.0 * x * x) - much * 0.12 * x,
    }
}
/// What all parts need to know.
struct Whole2 {
    rate: f64,
    look: Look,
    fine: bool,
}

/// Parts the sound in three. The three together are the sound again, only turned in time a little, and `turn`
/// gives the original that same turn.
#[derive(Clone, Copy, Default)]
struct Parted {
    is: Option<(Grade, Grade)>,
    at: Pair,
    /// For each of the two places: low, high, and both together.
    cells: [[Cell; 3]; 2],
    z: [[Pair; 2]; 9],
    turned: [[[Pair; 2]; 2]; 2],
}
impl Parted {
    fn set(&mut self, grades: (Grade, Grade), to: Pair, rate: f64, by: f64) {
        let old = self.at;
        if self.is.is_none() {
            self.at = to;
        }
        for (a, t) in self.at.iter_mut().zip(to) {
            *a = if (t / *a).ln().abs() < 1e-4 { t } else { *a * (t / *a).powf(by) };
        }
        if self.is == Some(grades) && old == self.at {
            return;
        }
        self.is = Some(grades);
        for ((c, hz), g) in self.cells.iter_mut().zip(self.at).zip([grades.0, grades.1]) {
            let (a, up) = if g == Grade::S24 { (std::f64::consts::SQRT_2, 1.0) } else { (2.0, -1.0) };
            let together = if g == Grade::S24 { [1.0, -a, 1.0] } else { [-1.0, 0.0, 1.0] };
            *c = [[0.0, 0.0, 1.0], [up, 0.0, 0.0], together].map(|b| Cell::new(&Section { b, a: [a, 1.0] }, warp(hz, rate)));
        }
    }
    fn run(&mut self, x: Pair) -> [Pair; 3] {
        let Some(grades) = self.is else { return [x, [0.0; 2], [0.0; 2]] };
        let (z, cells) = (&mut self.z, &self.cells);
        let mut part = |at: usize, which: usize, z0: usize, v: Pair| {
            let v = cells[at][which].run(&mut z[z0], v);
            if [grades.0, grades.1][at] == Grade::S24 { cells[at][which].run(&mut z[z0 + 1], v) } else { v }
        };
        let (low, rest) = (part(0, 0, 0, x), part(0, 1, 2, x));
        let (mid, high) = (part(1, 0, 4, rest), part(1, 1, 6, rest));
        [cells[1][2].run(&mut z[8], low), mid, high]
    }
    fn turn(&mut self, which: usize, x: Pair) -> Pair {
        let [a, b] = &self.cells;
        let z = &mut self.turned[which];
        let x = a[2].run(&mut z[0], x);
        b[2].run(&mut z[1], x)
    }
}

/// The same without any turn in time.
struct Straight {
    window: Vec<f64>,
    /// The two filters, the first half of each, and the frequencies they are for.
    h: [Vec<f32>; 2],
    at: Pair,
    /// What came in, twice after another, so that it can be read in one go.
    past: [Vec<f32>; 2],
    i: usize,
}
impl Straight {
    fn new() -> Straight {
        let window = (0..=LINEAR).map(|n| {
            let t = n as f64 / (TAPS - 1) as f64 * std::f64::consts::TAU;
            0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos()
        });
        Straight { window: window.collect(), h: [vec![0.0; LINEAR + 1], vec![0.0; LINEAR + 1]], at: [0.0; 2], past: [vec![0.0; TAPS * 2], vec![0.0; TAPS * 2]], i: 0 }
    }
    fn clear(&mut self) {
        self.past.iter_mut().for_each(|p| p.fill(0.0));
    }
    fn set(&mut self, to: Pair, rate: f64) {
        for i in 0..2 {
            if self.at[i] > 0.0 && (to[i] / self.at[i]).ln().abs() < 0.002 {
                continue;
            }
            self.at[i] = to[i];
            let w = std::f64::consts::TAU * (to[i] / rate).min(0.49);
            let h = &mut self.h[i];
            let mut sum = 0.0;
            // The sine of each step from that of the one before.
            let (s1, c1) = w.sin_cos();
            let (mut s, mut c) = (0.0, 1.0);
            for k in 0..=LINEAR {
                let v = if k == 0 { w } else { s / k as f64 } * self.window[LINEAR - k];
                h[LINEAR - k] = v as f32;
                sum += v * if k == 0 { 1.0 } else { 2.0 };
                (s, c) = (s * c1 + c * s1, c * c1 - s * s1);
            }
            h.iter_mut().for_each(|v| *v = (*v as f64 / sum) as f32);
        }
    }
    fn run(&mut self, x: Pair) -> [Pair; 3] {
        self.i = if self.i + 1 == TAPS { 0 } else { self.i + 1 };
        let mut out = [[0.0f64; 2]; 3];
        for c in 0..2 {
            let p = &mut self.past[c];
            (p[self.i], p[self.i + TAPS]) = (x[c] as f32, x[c] as f32);
            let all = &p[self.i + 1..self.i + 1 + TAPS];
            let (first, last) = all.split_at(LINEAR);
            let mid = last[0];
            let last = &last[1..];
            let mut sum = [[0.0f32; 8]; 2];
            let (h0, h1) = (&self.h[0], &self.h[1]);
            let whole = LINEAR / 8 * 8;
            for k in (0..whole).step_by(8) {
                let (a, b) = (&first[k..k + 8], &last[LINEAR - k - 8..LINEAR - k]);
                let (g0, g1) = (&h0[k..k + 8], &h1[k..k + 8]);
                for j in 0..8 {
                    let v = a[j] + b[7 - j];
                    sum[0][j] += v * g0[j];
                    sum[1][j] += v * g1[j];
                }
            }
            let mut y = sum.map(|s| s.iter().sum::<f32>());
            for k in whole..LINEAR {
                let v = first[k] + last[LINEAR - 1 - k];
                y[0] += v * h0[k];
                y[1] += v * h1[k];
            }
            let [low, more] = [y[0] + mid * h0[LINEAR], y[1] + mid * h1[LINEAR]].map(|v| v as f64);
            // The treble's border is never below that of the bass.
            (out[0][c], out[1][c], out[2][c]) = (low, more - low, mid as f64 - more);
        }
        out
    }
}

/// Finds out how loud something seems, as ITU-R BS.1770 has it.
#[derive(Clone, Copy, Default)]
struct Meter {
    q: [[f64; 5]; 2],
    z: [[Pair; 2]; 2],
    power: f64,
}
impl Meter {
    fn new(rate: f64) -> Meter {
        Meter { q: crate::listen::weights(rate), ..Meter::default() }
    }
    fn clear(&mut self) {
        (self.z, self.power) = (Default::default(), 0.0);
    }
    fn run(&mut self, x: &[Pair], secs: f64, rate: f64) {
        let mut sum = 0.0;
        for v in x {
            for c in 0..2 {
                let mut v = v[c];
                for (q, z) in self.q.iter().zip(&mut self.z) {
                    let y = q[0] * v + z[0][c];
                    z[0][c] = q[1] * v - q[3] * y + z[1][c];
                    z[1][c] = q[2] * v - q[4] * y;
                    v = y;
                }
                sum += v * v;
            }
        }
        self.power += (sum / x.len() as f64 - self.power) * (1.0 - (-(x.len() as f64) / (secs * rate)).exp());
    }
    fn lufs(&self) -> f64 {
        -0.691 + 10.0 * self.power.max(1e-15).log10()
    }
}

#[derive(Clone, Copy, Default)]
struct Shut {
    ear: Ear,
    open: bool,
    left: usize,
    loud: f64,
    now: f64,
}
impl Shut {
    fn run(&mut self, x: &mut [Pair], key: &[Pair], g: &Gate, rate: f64) {
        if !g.on && self.now == 0.0 {
            *self = Shut { open: true, ..Shut::default() };
            return;
        }
        let ear = Ear::set(g.low_cut, g.high_cut, rate);
        let (over, under) = (db(g.threshold) as f64, db(g.threshold - g.back) as f64);
        let (up, down) = (pace(g.attack as f64 * 0.5, rate), pace(g.release as f64, rate));
        let fall = 1.0 - pace(0.01, rate);
        for (v, k) in x.iter_mut().zip(key) {
            let e = self.ear.run(if g.key { *k } else { *v }, ear);
            self.loud = (self.loud * fall).max(e[0].abs()).max(e[1].abs());
            if self.loud >= if self.open { under } else { over } || !g.on {
                (self.open, self.left) = (true, (g.hold as f64 * rate) as usize);
            } else if self.left > 0 {
                self.left -= 1;
            } else {
                self.open = false;
            }
            // `now` is how far it is shut, so that a new one is open.
            let to = if self.open { 0.0 } else { 1.0 };
            self.now += (to - self.now) * if self.open { up } else { down };
            if self.open && self.now < 1e-5 {
                self.now = 0.0;
            }
            if self.now > 0.0 {
                // In dB, so that it closes evenly, and quite silent at the end.
                let far = g.floor as f64 * self.now;
                let k = if g.floor <= SILENT { from_db(-60.0 * self.now) * (1.0 - self.now.powi(8)) } else { from_db(far) };
                *v = v.map(|v| v * k);
            }
        }
    }
    fn shown(&self, g: &Gate) -> f64 {
        g.floor as f64 * self.now
    }
}

#[derive(Clone, Copy, Default)]
struct Hit {
    /// The sound followed fast and slowly, for the start and for the tail.
    env: [f64; 4],
    gain: f64,
    low: [[Pair; 2]; 2],
    high: [[Pair; 2]; 2],
    vol: Option<Pair>,
}
impl Hit {
    fn run(&mut self, x: &mut [Pair], p: &Punch, rate: f64) {
        if !p.on {
            *self = Hit::default();
            return;
        }
        let a = [0.004, 0.012, 0.035][p.attack_shape as usize];
        let r = [0.06, 0.18, 0.5][p.release_shape as usize];
        let quick = pace(0.0004, rate);
        let (body, fall) = (pace(a, rate), pace(0.02 + a * 2.0, rate));
        let (soon, late) = (pace(0.015, rate), pace(r, rate));
        let (calm, brisk) = (pace(0.0006, rate), pace(0.00015, rate));
        let want = [level(p.low_level), level(p.high_level)];
        let vol = self.vol.unwrap_or(want);
        let to = std::array::from_fn(|i| toward(vol[i], want[i], x.len() as f64 / rate));
        let n = x.len() as f64;
        let split = p.split > 20.0;
        let cell = |b: [f64; 3]| Cell::new(&Section { b, a: [std::f64::consts::SQRT_2, 1.0] }, warp(p.split as f64, rate));
        let (low, high) = (cell([0.0, 0.0, 1.0]), cell([1.0, 0.0, 0.0]));
        for (i, v) in x.iter_mut().enumerate() {
            let k: Pair = std::array::from_fn(|j| vol[j] + (to[j] - vol[j]) * (i + 1) as f64 / n);
            let mut own = *v;
            let mut rest = [0.0; 2];
            if split {
                for (z, h) in self.low.iter_mut().zip(0..2) {
                    rest = low.run(z, if h == 0 { *v } else { rest });
                }
                for z in &mut self.high {
                    own = high.run(z, own);
                }
            }
            let l = own[0].abs().max(own[1].abs());
            let go = |e: &mut f64, up: f64, down: f64| *e += (l - *e) * if l > *e { up } else { down };
            go(&mut self.env[0], quick, fall);
            go(&mut self.env[1], body, fall);
            go(&mut self.env[2], quick, soon);
            go(&mut self.env[3], quick, late);
            // Both are full at a difference of 12 dB.
            let far = |a: f64, b: f64| (in_db((a + 1e-5) / (b + 1e-5)) / 12.0).clamp(0.0, 1.0);
            let want = far(self.env[0], self.env[1]) * p.attack as f64 + far(self.env[3], self.env[2]) * p.release as f64;
            // A new hit must not begin with the volume of the last tail.
            self.gain += (want - self.gain) * if want < self.gain && l > self.env[2] * 0.7 { brisk } else { calm };
            let g = from_db(self.gain);
            for c in 0..2 {
                let y = distort(Character::Warm, (own[c] * g) as f32, p.drive) as f64;
                v[c] = if p.drive > 0.0 { y } else { own[c] * g } * k[1] + rest[c] * k[0];
            }
        }
        self.vol = Some(to);
    }
}

/// The last word on how high the wave gets.
struct Lid {
    wait: Wait,
    /// The last samples, to find the peaks between them.
    past: [[f64; NEAR * 2]; 2],
    between: [[f64; NEAR * 2]; 3],
    /// How far each frame must be turned down, in dB, and how far it is, for each side. The place in the first
    /// is that of the frame, in the others that of the frame that goes out.
    want: [Box<[f64; 512]>; 2],
    held: [Box<[f64; 512]>; 2],
    first: [Box<[f64; 512]>; 2],
    sums: [Pair; 2],
    low: [std::collections::VecDeque<(u64, f64)>; 2],
    spans: [usize; 2],
    now: u64,
    hold: [Hold; 2],
    moving: [Moving; 2],
    shown: f64,
    run: bool,
    /// How much the last cut had to do, which a test looks at.
    #[cfg(test)]
    slow: f64,
}
impl Lid {
    fn new() -> Lid {
        let ring = || [Box::new([0.0; 512]), Box::new([0.0; 512])];
        Lid {
            wait: Wait::new(LIMIT),
            past: [[0.0; NEAR * 2]; 2],
            between: std::array::from_fn(|p| {
                let h: [f64; NEAR * 2] = std::array::from_fn(|i| {
                    let t = i as f64 - (NEAR - 1) as f64 - (p + 1) as f64 * 0.25;
                    let win = 0.5 + 0.5 * (std::f64::consts::PI * t / NEAR as f64).cos();
                    let a = std::f64::consts::PI * t;
                    a.sin() / a * win
                });
                let sum: f64 = h.iter().sum();
                h.map(|v| v / sum)
            }),
            want: ring(),
            held: ring(),
            first: ring(),
            sums: [[0.0; 2]; 2],
            low: std::array::from_fn(|_| std::collections::VecDeque::with_capacity(LIMIT + 4)),
            spans: [0; 2],
            now: 1 << 20,
            hold: Default::default(),
            moving: Default::default(),
            shown: 0.0,
            run: false,
            #[cfg(test)]
            slow: 0.0,
        }
    }
    fn clear(&mut self) {
        if !std::mem::take(&mut self.run) {
            return;
        }
        self.wait.clear();
        self.past = [[0.0; NEAR * 2]; 2];
        for r in self.want.iter_mut().chain(&mut self.held).chain(&mut self.first) {
            r.fill(0.0);
        }
        self.low.iter_mut().for_each(|l| l.clear());
        (self.sums, self.spans) = ([[0.0; 2]; 2], [0; 2]);
        (self.hold, self.moving, self.shown) = (Default::default(), Default::default(), 0.0);
    }
    fn run(&mut self, x: &mut [Pair], s: &Limit, rate: f64) {
        self.run = true;
        let top = db(s.ceiling) as f64;
        let off = s.ceiling >= 12.0;
        // How early it begins, as two averages after another.
        let early = ((s.attack as f64 * rate) as usize).clamp(2, LIMIT - NEAR - 2);
        let second = (early as f64 * (s.attack_curve as f64 - 1.0) / 14.0) as usize + 1;
        let spans = [early + 1 - second, second];
        if spans != self.spans {
            // Slowly, so that a peak on its way is still seen early enough.
            let near = |now: usize, to: usize| if now == 0 { to } else { to.clamp(now.saturating_sub(4).max(1), now + 4) };
            self.respan(std::array::from_fn(|i| near(self.spans[i], spans[i])));
        }
        let release = s.release as f64 * if s.character == Character::Aggressive { 0.4 } else { 1.0 };
        let up = Pace::two(release, s.release_curve);
        let p = Pace {
            down: [1.0; 2],
            up: Pace::steps(up, rate),
            late: (s.character == Character::Warm).then(|| Pace::steps(up.map(|t| t * 4.0), rate)),
            jump: false,
            smart: s.smart,
            rate,
            up_secs: up,
        };
        let sustain = (s.sustain as f64 * rate) as usize;
        let link = s.link as f64;
        let soft = if s.character == Character::Vintage { s.soft.min(-4.0) } else { s.soft };
        let from = top * db(soft) as f64;
        let safe = top * 0.999_99;
        let (a, reach) = (LIMIT as u64, (self.spans[0] + self.spans[1] - 1) as u64);
        let mut need = [[0.0f64; 2]; SLICE];
        for (v, need) in x.iter_mut().zip(&mut need) {
            if soft < 0.0 && !off {
                *v = v.map(|v| rounded(v, from, top * 2.0, 2.0));
            }
            let mut peak: Pair = [0.0; 2];
            for c in 0..2 {
                let q = &mut self.past[c];
                q.copy_within(1.., 0);
                q[NEAR * 2 - 1] = v[c];
                // The frame in the middle, and three places between it and the next.
                let (here, next) = (q[NEAR - 1].abs(), q[NEAR].abs());
                peak[c] = here;
                if s.between && here.max(next) > top * 0.6 {
                    for h in &self.between {
                        let y: f64 = h.iter().zip(q.iter()).map(|(h, v)| h * v).sum();
                        peak[c] = peak[c].max(y.abs());
                    }
                }
            }
            let both = peak[0].max(peak[1]);
            *need = peak.map(|p| {
                let p = p + (both - p) * link;
                if p > safe && !off { in_db(safe / p) } else { 0.0 }
            });
        }
        self.wait.run(x, LIMIT);
        let spans = self.spans;
        for (v, need) in x.iter_mut().zip(&need) {
            self.now += 1;
            let t = self.now;
            // The frame that was just judged, the one that goes out, and the last that matters for it.
            let (seen, out) = (t - NEAR as u64, t - a);
            let enters = out + reach;
            for c in 0..2 {
                self.want[c][(seen % 512) as usize] = need[c];
                let w = self.want[c][(enters % 512) as usize];
                let low = &mut self.low[c];
                while low.back().is_some_and(|l| l.1 >= w) {
                    low.pop_back();
                }
                low.push_back((enters, w));
                while low.front().is_some_and(|l| l.0 < out) {
                    low.pop_front();
                }
                let least = low.front().map_or(0.0, |l| l.1);
                let least = -self.hold[c].run(-least, sustain);
                let m = self.moving[c].run(least, &p).min(least);
                self.moving[c].two = m;
                let at = (out % 512) as usize;
                let back = |n: usize| ((out + 512 - n as u64) % 512) as usize;
                self.held[c][at] = m;
                self.sums[c][0] += m - self.held[c][back(spans[0])];
                self.first[c][at] = self.sums[c][0] / spans[0] as f64;
                self.sums[c][1] += self.first[c][at] - self.first[c][back(spans[1])];
                let g = (self.sums[c][1] / spans[1] as f64).min(self.want[c][(out % 512) as usize]);
                if g < -1e-9 {
                    v[c] *= from_db(g);
                }
                if !off {
                    #[cfg(test)]
                    {
                        self.slow = self.slow.max(v[c].abs() - top);
                    }
                    v[c] = v[c].clamp(-top, top);
                }
                self.shown = if c == 0 { g } else { self.shown.min(g) };
            }
        }
    }
    /// Works the averages out again for another length.
    fn respan(&mut self, spans: [usize; 2]) {
        self.spans = spans;
        let out = self.now - LIMIT as u64;
        let reach = (spans[0] + spans[1] - 1) as u64;
        let back = |n: usize| ((out + 512 - n as u64) % 512) as usize;
        for c in 0..2 {
            let mut sum: f64 = (0..spans[0]).map(|k| self.held[c][back(k)]).sum();
            for i in 0..=spans[1] {
                self.first[c][back(i)] = sum / spans[0] as f64;
                sum += self.held[c][back(i + spans[0])] - self.held[c][back(i)];
            }
            self.sums[c] = [(0..spans[0]).map(|k| self.held[c][back(k)]).sum(), (0..spans[1]).map(|k| self.first[c][back(k)]).sum()];
            let low = &mut self.low[c];
            low.clear();
            for t in out..=out + reach {
                let w = self.want[c][(t % 512) as usize];
                while low.back().is_some_and(|l| l.1 >= w) {
                    low.pop_back();
                }
                low.push_back((t, w));
            }
        }
    }
}

/// What decides how late the sound is. When it changes, the sound jumps in time anyway.
type Mode = (Look, bool, bool, bool, bool, bool, bool);

pub struct Player {
    rate: f32,
    mover: Mover,
    mode: Option<Mode>,
    vol: Option<[f64; 5]>,
    rumble: [Pair; 2],
    gate: Shut,
    hit: Hit,
    parted: Parted,
    straight: Straight,
    grips: [Squeeze; 4],
    /// The original for the mix of the whole, and for that of the three parts.
    dry: Wait,
    own: Wait,
    clip: Twice,
    clip_centre: Centre,
    sag: f64,
    lid: Lid,
    before: Meter,
    after: Meter,
    out: Meter,
    aim: f64,
    pub meters: [f32; METERS],
}
impl Player {
    pub fn new(rate: f32) -> Player {
        let m = Meter::new(rate as f64);
        Player {
            rate,
            mover: Mover::new(),
            mode: None,
            vol: None,
            rumble: [[0.0; 2]; 2],
            gate: Shut { open: true, ..Shut::default() },
            hit: Hit::default(),
            parted: Parted::default(),
            straight: Straight::new(),
            grips: std::array::from_fn(|_| Squeeze::new()),
            dry: Wait::new(LINEAR + 2 * LOOK[2] + 3 * FINE + LIMIT),
            own: Wait::new(LINEAR + LOOK[2] + FINE),
            clip: Twice::new(),
            clip_centre: Centre::default(),
            sag: 0.0,
            lid: Lid::new(),
            before: m,
            after: m,
            out: m,
            aim: 0.0,
            meters: [0.0; METERS],
        }
    }
    pub fn clear(&mut self) {
        self.mover = Mover::new();
        (self.vol, self.rumble, self.gate, self.hit) = (None, [[0.0; 2]; 2], Shut { open: true, ..Shut::default() }, Hit::default());
        self.parted = Parted::default();
        self.straight.clear();
        self.grips.iter_mut().for_each(Squeeze::clear);
        self.dry.clear();
        self.own.clear();
        self.clip.clear();
        (self.clip_centre, self.sag, self.aim) = (Centre::default(), 0.0, 0.0);
        self.lid.clear();
        [&mut self.before, &mut self.after, &mut self.out].into_iter().for_each(Meter::clear);
        self.meters = [0.0; METERS];
    }
    pub fn run(&mut self, buf: &mut [[f32; 2]], fx: &Loudness, s: &Scene) -> bool {
        let f = &fx.sound;
        let mode = (f.whole.look, f.whole.fine, f.split.on, f.split.linear, f.comp.on, f.clip.on, f.limit.on);
        if self.mode != Some(mode) {
            if self.mode.is_some() {
                self.clear();
            }
            self.mode = Some(mode);
        }
        let mut pos = s.pos;
        let mut at = 0;
        for part in buf.chunks_mut(SLICE) {
            self.mover.step(&fx.motion, part, self.rate, pos, s.ticks);
            let mut sound = fx.sound;
            fx.motion.bend(&self.mover.now, |to, by| {
                if let Some(k) = sound.knob(to) {
                    nudge(k, by);
                }
            });
            let mut key = [[0.0f64; 2]; SLICE];
            if f.whole.key_from > 0 {
                key.iter_mut().zip(s.key.iter().skip(at)).for_each(|(k, v)| *k = v.map(|v| v as f64));
            } else {
                key.iter_mut().zip(part.iter()).for_each(|(k, v)| *k = v.map(|v| v as f64));
            }
            self.slice(part, &key, fx, &sound);
            at += part.len();
            pos = pos.map(|p| p + s.ticks * part.len() as f64);
        }
        true
    }

    fn slice(&mut self, buf: &mut [[f32; 2]], key: &[Pair], fx: &Loudness, s: &LoudSound) {
        let (n, rate) = (buf.len(), self.rate as f64);
        let key = &key[..n];
        let w = &s.whole;
        let secs = n as f64 / rate;
        let want = [level(w.input), level(w.level), w.mix as f64, s.split.mix as f64, level(s.limit.gain)];
        let vol = self.vol.unwrap_or(want);
        let to: [f64; 5] = std::array::from_fn(|i| toward(vol[i], want[i], secs));
        let grow: [f64; 5] = std::array::from_fn(|i| (to[i] - vol[i]) / n as f64);
        self.vol = Some(to);
        let v_at = |k: usize, i: usize| vol[k] + grow[k] * (i + 1) as f64;

        let mut x = [[0.0f64; 2]; SLICE];
        let x = &mut x[..n];
        for (x, b) in x.iter_mut().zip(buf.iter()) {
            *x = b.map(|v| v as f64);
        }
        if w.even {
            self.before.run(x, 1.0, rate);
        }
        for (i, x) in x.iter_mut().enumerate() {
            *x = x.map(|v| v * v_at(0, i));
        }
        if w.low_cut > 10.0 {
            let c = Cell::new(&Section { b: [1.0, 0.0, 0.0], a: [std::f64::consts::SQRT_2, 1.0] }, warp(w.low_cut as f64, rate));
            x.iter_mut().for_each(|v| *v = c.run(&mut self.rumble, *v));
        }
        let mut dry = [[0.0f64; 2]; SLICE];
        let dry = &mut dry[..n];
        dry.copy_from_slice(x);
        self.gate.run(x, key, &s.gate, rate);
        self.hit.run(x, &s.punch, rate);

        let how = Whole2 { rate, look: w.look, fine: w.fine };
        let one = LOOK[w.look as usize] + w.fine as usize * FINE;
        let mut late = 0;
        if s.split.on {
            late += one + s.split.linear as usize * LINEAR;
            let at = [s.split.low.min(s.split.high) as f64, s.split.high as f64];
            let mut own = [[0.0f64; 2]; SLICE];
            let own = &mut own[..n];
            let mut parts = [[[0.0f64; 2]; SLICE]; 3];
            own.copy_from_slice(x);
            if s.split.linear {
                self.straight.set(at, rate);
            } else {
                self.parted.set((s.split.low_slope, s.split.high_slope), at, rate, 1.0 - (-secs / 0.004).exp());
            }
            for i in 0..n {
                let three = if s.split.linear {
                    self.straight.run(x[i])
                } else {
                    dry[i] = self.parted.turn(0, dry[i]);
                    own[i] = self.parted.turn(1, own[i]);
                    self.parted.run(x[i])
                };
                for (p, t) in parts.iter_mut().zip(three) {
                    p[i] = t;
                }
            }
            x.fill([0.0; 2]);
            let grips = [&s.low, &s.middle, &s.high];
            let alone = grips.iter().any(|g| g.hear == Heard::Solo);
            for (j, g) in grips.into_iter().enumerate() {
                let p = &mut parts[j][..n];
                self.grips[j].run(p, key, g, &fx.curves.0[j], &how);
                if if alone { g.hear == Heard::Solo } else { g.hear == Heard::On } {
                    x.iter_mut().zip(p.iter()).for_each(|(x, p)| (x[0], x[1]) = (x[0] + p[0], x[1] + p[1]));
                }
            }
            self.own.run(own, late);
            if vol[3] != 1.0 || to[3] != 1.0 {
                blend(x, own, |i| v_at(3, i));
            }
        }
        if s.comp.on {
            late += one;
            self.grips[3].run(x, key, &s.comp, &fx.curves.0[3], &how);
            if s.comp.hear == Heard::Mute {
                x.fill([0.0; 2]);
            }
        }
        if s.clip.on {
            late += w.fine as usize * FINE;
            self.cut(x, &s.clip, w.fine, rate);
        }
        self.dry.run(dry, late);
        if vol[2] != 1.0 || to[2] != 1.0 {
            blend(x, dry, |i| v_at(2, i));
        }
        let aim = self.aim(s, secs);
        for (i, v) in x.iter_mut().enumerate() {
            let t = (i + 1) as f64 / n as f64;
            let k = (aim[0] + (aim[1] - aim[0]) * t) * if s.limit.on { v_at(4, i) } else { 1.0 };
            *v = v.map(|v| v * k);
        }
        if s.limit.on {
            self.lid.run(x, &s.limit, rate);
        }
        if s.aim.on {
            self.out.run(x, (s.aim.speed as f64 * 0.25).clamp(0.1, 3.0), rate);
        }
        let mut even = 1.0;
        if w.even {
            self.after.run(x, 1.0, rate);
            even = ((self.before.power + 1e-12) / (self.after.power + 1e-12)).sqrt().clamp(0.01, 300.0);
        } else {
            self.before.clear();
            self.after.clear();
        }
        for (i, (b, v)) in buf.iter_mut().zip(x.iter()).enumerate() {
            let k = v_at(1, i) * even;
            *b = v.map(|v| (v * k) as f32);
        }
        let g = &self.grips;
        self.meters = [
            self.gate.shown(&s.gate),
            if s.split.on { g[0].shown } else { 0.0 },
            if s.split.on { g[1].shown } else { 0.0 },
            if s.split.on { g[2].shown } else { 0.0 },
            if s.comp.on { g[3].shown } else { 0.0 },
            self.aim,
            if s.limit.on { self.lid.shown } else { 0.0 },
        ].map(|v| v as f32);
    }

    /// The volume that leads to the wished loudness, before and after this moment.
    fn aim(&mut self, s: &LoudSound, secs: f64) -> Pair {
        let was = self.aim;
        let a = &s.aim;
        if a.on {
            let now = self.out.lufs();
            let far = a.loud as f64 - now;
            // Not in pauses, or it would turn up the silence.
            if now > -60.0 && far - (a.most as f64 - self.aim).max(0.0) < 12.0 {
                self.aim += far.clamp(-12.0, 12.0) * (secs / a.speed as f64);
            }
            self.aim = self.aim.clamp(-a.most as f64, a.most as f64);
        } else {
            self.aim -= self.aim * (secs / 0.05).min(1.0);
            if self.aim.abs() < 1e-3 {
                self.aim = 0.0;
            }
        }
        if was == 0.0 && self.aim == 0.0 { [1.0; 2] } else { [from_db(was), from_db(self.aim)] }
    }

    fn cut(&mut self, x: &mut [Pair], c: &Clip, fine: bool, rate: f64) {
        let (drive, gain, mix) = (db(c.drive) as f64, db(c.gain) as f64, c.mix as f64);
        let top = db(c.ceiling) as f64;
        let from = (db(c.threshold) as f64).min(top);
        let hard = 2.0 * 16f64.powf(c.shape as f64);
        let hard = if hard < 2.0001 { 2.0 } else { hard };
        let slow = pace(0.08, rate * if fine { 2.0 } else { 1.0 });
        let sag = &mut self.sag;
        let mut work = |x: &mut [Pair]| {
            for v in x {
                let d = v.map(|v| v * drive);
                let y = match c.character {
                    Character::Clean => d.map(|v| rounded(v, from, top, hard)),
                    Character::Warm => d.map(|v| if v > 0.0 { rounded(v, from * 0.7, top * 0.9, hard) } else { rounded(v, from, top, hard) }),
                    Character::Vintage => {
                        let l = d[0].abs().max(d[1].abs());
                        *sag += ((l / top).min(2.0) - *sag) * slow;
                        let k = 1.0 / (1.0 + 0.35 * *sag);
                        d.map(|v| rounded(v, from * k, top, hard))
                    }
                    Character::Aggressive => d.map(|v| {
                        let y = rounded(v, from, top, hard * 2.0);
                        let over = (v.abs() / top - 1.0).clamp(0.0, 2.0);
                        y * (1.0 - 0.12 * (1.0 - (over * std::f64::consts::PI).cos()))
                    }),
                };
                *v = std::array::from_fn(|i| (d[i] + (y[i] - d[i]) * mix) * gain);
            }
        };
        if fine { self.clip.run::<{ SLICE * 2 }>(x, work) } else { work(x) }
        if c.character == Character::Warm {
            self.clip_centre.run(x, rate);
        } else {
            self.clip_centre = Centre::default();
        }
    }
}
/// `mix` of the first, the rest from the second.
fn blend(x: &mut [Pair], dry: &[Pair], mix: impl Fn(usize) -> f64) {
    for (i, (x, d)) in x.iter_mut().zip(dry).enumerate() {
        let k = mix(i);
        *x = std::array::from_fn(|c| d[c] + (x[c] - d[c]) * k);
    }
}

#[cfg(test)]
mod tests {
    use super::check::*;
    use super::*;
    use serde_json::{Value, json};

    fn make(v: Value) -> Effect {
        set(FxKind::Loudness, v)
    }
    fn late(e: &Effect) -> usize {
        super::super::lateness(e)
    }
    /// The loudness of a tone afterwards, against the one that went in.
    fn change(e: &Effect, hz: f64, loud_db: f32) -> f64 {
        to_db(at_hz(&play(e, &tone(hz, db(loud_db), 3.0), false), hz)[0]) - loud_db as f64
    }

    #[test]
    fn nothing_changes_until_something_is_set() {
        let x = music(1.0);
        for v in [json!({"comp.on": false}), json!({"comp.on": false, "split.on": true, "split.linear": true}), json!({"comp.threshold": 0, "comp.knee": 0, "look": "Long"}),
            json!({"comp.on": false, "limit.on": true}), json!({"comp.on": false, "split.on": true, "split.linear": true, "look": "Short", "limit.on": true})] {
            let e = make(v.clone());
            let y = play(&e, &x, true);
            let n = late(&e);
            let off = (n..x.len()).map(|i| (y[i][0] - x[i - n][0]).abs().max((y[i][1] - x[i - n][1]).abs())).fold(0.0, f32::max);
            assert!(off < 2e-6, "{v}: {off}");
        }
        // Parted and put together again, every frequency is as loud as before.
        for (a, b) in [("S24", "S24"), ("S12", "S12"), ("S12", "S24")] {
            let e = make(json!({"comp.on": false, "split.on": true, "split.low_slope": a, "split.high_slope": b}));
            for hz in [30.0, 120.0, 500.0, 2500.0, 9000.0] {
                near(gain(&e, hz)[0], 0.0, 0.02, &format!("{a} {b} {hz}"));
            }
            // And the original for the mix has the same turn in time, so that nothing cancels out.
            for m in ["mix", "split.mix"] {
                let mut half = e.clone();
                half.turn(json!({m: 0.5}).as_object().unwrap()).unwrap();
                near(gain(&half, 130.0)[0], 0.0, 0.02, m);
                near(gain(&half, 2400.0)[0], 0.0, 0.02, m);
            }
        }
    }

    #[test]
    fn a_steady_tone_is_turned_down_by_what_the_knobs_say() {
        for (hz, measure) in [(60.0, "Peak"), (1000.0, "Peak"), (60.0, "Average"), (1000.0, "Average")] {
            for (t, r) in [(-18.0, 3.0), (-30.0, 10.0), (-12.0, 1.5), (-24.0, 0.7)] {
                let e = make(json!({"comp.threshold": t, "comp.ratio": r, "comp.knee": 0, "comp.measure": measure, "comp.sustain": if measure == "Average" { 0.1 } else { 0.0 }}));
                let want = (-6.0 - t) * (1.0 / r - 1.0);
                near(change(&e, hz, -6.0), want, 0.25, &format!("{hz} {measure} {t} {r}"));
                near(change(&e, hz, t as f32 - 6.0), 0.0, 0.05, "below it");
            }
        }
        // In the middle of the knee it is an eighth of its width, times the ratio's share.
        let e = make(json!({"comp.threshold": -20, "comp.ratio": 4, "comp.knee": 16}));
        near(change(&e, 1000.0, -20.0), -2.0 * 0.75, 0.1, "knee");
        near(change(&make(json!({"comp.threshold": -40, "comp.ratio": 30, "comp.most": 5})), 1000.0, -6.0), -5.0, 0.1, "most");
        near(change(&make(json!({"comp.threshold": 0, "comp.lift": 9, "comp.lift_below": -30})), 1000.0, -50.0), 9.0, 0.1, "lift");
        near(change(&make(json!({"comp.threshold": -20, "comp.ratio": 4, "comp.knee": 0, "comp.mix": 0})), 1000.0, -6.0), 0.0, 0.01, "mix");
        // A drawn one: at -30 dB in, half way, it gives -18.
        near(change(&make(json!({"comp.rule": "Drawn", "comp.curve": "0:0 0.5:0.7 1:0.8"})), 1000.0, -30.0), 12.0, 0.1, "drawn");
        for c in ["Warm", "Vintage", "Aggressive"] {
            let e = make(json!({"comp.threshold": -18, "comp.ratio": 4, "comp.knee": 0, "comp.character": c}));
            near(change(&e, 1000.0, -6.0), -9.0, 0.9, c);
        }
    }

    /// When a tone jumps up or down, two thirds of the way are done after the time that is set.
    #[test]
    fn it_grips_and_lets_go_as_fast_as_the_knobs_say() {
        for (a, r, ca, cr) in [(0.01, 0.2, 1.0, 1.0), (0.05, 0.4, 8.0, 8.0), (0.001, 0.05, 1.0, 4.0), (0.2, 1.0, 4.0, 1.0)] {
            let e = make(json!({"comp.threshold": -30, "comp.ratio": 10, "comp.knee": 0, "comp.attack": a, "comp.release": r, "comp.attack_curve": ca, "comp.release_curve": cr}));
            let n = 48000;
            let hz = 6000.0;
            let x: Vec<_> = (0..n * 6).map(|i| [(i as f64 * hz / 48000.0 * std::f64::consts::TAU + 0.7).sin() as f32 * if (n..n * 3).contains(&i) { 0.5 } else { 0.01 }; 2]).collect();
            let y = play(&e, &x, false);
            let g = |i: usize| {
                let (a, b) = (0..8).fold((0.0f64, 0.0f64), |(p, q), k| (p + (x[i + k][0] as f64).powi(2), q + (y[i + k][0] as f64).powi(2)));
                10.0 * (b / a).log10()
            };
            let deep = g(n * 3 - 100);
            near(deep, -21.6, 0.2, "deep");
            let gripped = (0..n).find(|i| g(n + i) < deep * 0.632).unwrap() as f64 / 48000.0;
            let gone = (0..n * 2).find(|i| g(n * 3 + i) > deep * 0.368).unwrap() as f64 / 48000.0;
            println!("attack {a}: {gripped:.5}, release {r}: {gone:.5}");
            near(gripped / a, 1.0, 0.15, "attack");
            near(gone / r, 1.0, 0.15, "release");
        }
    }

    #[test]
    fn nothing_passes_the_limiter_and_quiet_sound_goes_through() {
        let x = music(3.0);
        for (i, c) in ["Clean", "Warm", "Vintage", "Aggressive"].into_iter().enumerate() {
            for (attack, curve) in [(0.0001, 1.0), (0.0015, 4.0), (0.0045, 8.0)] {
                let e = make(json!({"comp.on": false, "limit.on": true, "limit.gain": 14, "limit.ceiling": -1, "limit.attack": attack, "limit.attack_curve": curve, "limit.character": c, "limit.link": i as f64 / 3.0}));
                let y = play(&e, &x, true);
                let top = to_db(peak(&y) as f64);
                assert!((-1.6..=-0.9999).contains(&top), "{c} {attack}: {top}");
                // The peaks between the samples, found with a much longer filter.
                let part = &y[60000..64096];
                let mut most = 0.0f64;
                for i in 40..part.len() - 40 {
                    if part[i][0].abs() > 0.6 {
                        for q in [0.25f64, 0.5, 0.75] {
                            let v: f64 = (0..80).map(|k| {
                                let t = k as f64 - 39.0 - q;
                                let a = std::f64::consts::PI * t;
                                part[i + k - 39][0] as f64 * a.sin() / a * (0.5 + 0.5 * (a / 41.0).cos())
                            }).sum();
                            most = most.max(v.abs());
                        }
                    }
                }
                assert!(to_db(most) < -0.6, "{c} {attack}: {:.2} between samples", to_db(most));
            }
        }
        let e = make(json!({"comp.on": false, "limit.on": true, "limit.gain": 6}));
        near(change(&e, 1000.0, -20.0), 6.0, 0.001, "quiet");
        near(change(&e, 1000.0, -3.0), 2.0, 0.05, "loud");
    }

    #[test]
    fn turning_the_attack_of_the_limiter_lets_nothing_through() {
        let x = music(2.0);
        let mut p = FxState::new(1, FxKind::Loudness, RATE);
        let mut top = 0.0f32;
        let mut jump = 0.0f32;
        for (i, part) in x.chunks(256).enumerate() {
            let e = make(json!({"comp.on": false, "limit.on": true, "limit.gain": 12, "limit.between": false, "limit.attack": ([0.0001, 0.004, 0.0007, 0.0045][i % 4]), "limit.attack_curve": ([1, 8, 3][i % 3])}));
            let mut b = part.to_vec();
            p.run(&mut b, &e, &Scene { rate: RATE, bpm: 125.0, pos: None, ticks: 0.1, key: &[] });
            // How much the last clamp had to do: nothing, if the windows are right.
            jump = jump.max(p.loudness.as_ref().unwrap().lid.slow as f32);
            top = top.max(peak(&b));
        }
        assert!(top <= db(-1.0) * 1.00001, "{top}");
        println!("cut off by {jump}");
        assert!(jump < 0.06, "{jump}");
    }

    #[test]
    fn it_reaches_the_loudness_that_is_asked_for() {
        let x = music(14.0);
        for goal in [-20.0, -14.0, -9.0] {
            let e = make(json!({"comp.on": false, "limit.on": true, "aim.on": true, "aim.loud": goal, "aim.speed": 1.0, "aim.most": 24}));
            let y = play(&e, &x, true);
            near(loud(&y[48000 * 7..]), goal, 0.6, "aim");
        }
        let e = make(json!({"even": true, "input": 12, "comp.threshold": -40, "comp.ratio": 10}));
        near(loud(&play(&e, &x, true)[48000..]), loud(&x[48000..]), 1.0, "even");
    }

    #[test]
    fn the_gate_opens_and_closes() {
        let e = make(json!({"comp.on": false, "gate.on": true, "gate.threshold": -30, "gate.back": 6, "gate.floor": -40, "gate.release": 0.05, "gate.hold": 0.1}));
        near(change(&e, 1000.0, -20.0), 0.0, 0.001, "open");
        near(change(&e, 1000.0, -33.0), -40.0, 0.05, "shut");
        let step = |from: f32, to: f32| {
            let mut x = tone(1000.0, db(from), 1.0);
            x.extend(tone(1000.0, db(to), 2.0));
            to_db(at_hz(&play(&e, &x, false), 1000.0)[0]) - to as f64
        };
        near(step(-20.0, -34.0), 0.0, 0.01, "stays open within the slack");
        near(step(-20.0, -40.0), -40.0, 0.05, "closes below it");
        assert!(peak(&play(&make(json!({"comp.on": false, "gate.on": true})), &tone(500.0, 0.001, 3.0), false)[96000..]) < 1e-6);
    }

    #[test]
    fn punch_works_on_the_start_and_the_tail() {
        // Hits of noise that fade within a tenth of a second.
        let mut r = Rng(3);
        let x: Vec<_> = (0..96000).map(|i| [r.next() * 0.3 * (-((i % 24000) as f32) / 4000.0).exp(); 2]).collect();
        let part = |y: &[[f32; 2]], from: usize, to: usize| 10.0 * ((48000 + from..48000 + to).map(|i| (y[i][0] as f64).powi(2)).sum::<f64>()).log10();
        for loudness in [1.0f32, 0.1] {
            let x: Vec<_> = x.iter().map(|v| v.map(|v| v * loudness)).collect();
            let diff = |v: Value, from: usize, to: usize| part(&play(&make(v), &x, false), from, to) - part(&x, from, to);
            for shape in ["Sharp", "Medium", "Soft"] {
                let start = diff(json!({"comp.on": false, "punch.on": true, "punch.attack": 12, "punch.attack_shape": shape}), 30, 200);
                let tail = diff(json!({"comp.on": false, "punch.on": true, "punch.attack": 12, "punch.attack_shape": shape}), 14000, 22000);
                println!("{shape} start {start:.1}, tail {tail:.1}");
                assert!((5.0..12.1).contains(&start) && tail.abs() < 3.0, "{shape} {start} {tail}");
                let start = diff(json!({"comp.on": false, "punch.on": true, "punch.release": 12, "punch.release_shape": shape}), 0, 200);
                let tail = diff(json!({"comp.on": false, "punch.on": true, "punch.release": 12, "punch.release_shape": shape}), 6000, 14000);
                println!("{shape} release: start {start:.1}, tail {tail:.1}");
                assert!((2.5..12.1).contains(&tail) && start.abs() < 4.0, "{shape} {start} {tail}");
            }
        }
        let e = make(json!({"comp.on": false, "punch.on": true, "punch.attack": 20, "punch.split": 200}));
        near(gain(&e, 40.0)[0], 0.0, 0.1, "the bass is left alone");
    }

    #[test]
    fn parts_and_other_tracks() {
        // Only the bass is held down.
        let e = make(json!({"comp.on": false, "split.on": true, "low.on": true, "low.threshold": -30, "low.ratio": 30, "low.knee": 0}));
        assert!(change(&e, 40.0, -6.0) < -21.0);
        near(change(&e, 4000.0, -6.0), 0.0, 0.05, "treble");
        let e = make(json!({"comp.on": false, "split.on": true, "split.linear": true, "middle.hear": "Solo"}));
        near(change(&e, 600.0, -6.0), 0.0, 0.05, "middle alone");
        assert!(change(&e, 9000.0, -6.0) < -60.0);
        // Nothing passes the clipper.
        for c in ["Clean", "Warm", "Vintage", "Aggressive"] {
            let y = play(&make(json!({"comp.on": false, "clip.on": true, "clip.drive": 20, "clip.ceiling": -3, "clip.character": c})), &tone(200.0, 0.9, 1.0), false);
            let top = to_db(peak(&y[24000..]) as f64);
            assert!((-6.0..=-2.4).contains(&top), "{c} {top}");
        }
        // Another track pushes it down.
        let e = make(json!({"key_from": 2, "comp.key": true, "comp.threshold": -30, "comp.ratio": 30, "comp.knee": 0}));
        assert!(e.key() == Some(2));
        let (x, key) = (tone(1000.0, 0.01, 1.0), tone(50.0, 0.9, 1.0));
        let mut p = FxState::new(1, FxKind::Loudness, RATE);
        let mut y = x.clone();
        for (b, k) in y.chunks_mut(256).zip(key.chunks(256)) {
            p.run(b, &e, &Scene { rate: RATE, bpm: 125.0, pos: None, ticks: 0.1, key: k });
        }
        near(to_db(at_hz(&y, 1000.0)[0]), -40.0 - 29.1 * (29.0 / 30.0), 1.0, "ducked");
    }

    #[test]
    fn it_never_breaks() {
        torture(FxKind::Loudness, 60, 60.0);
    }

    #[test]
    #[ignore = "takes a while, and is only right when nothing else runs"]
    fn speed() {
        let x = music(4.0);
        let grips = json!({"comp.attack": 0.003});
        let three = json!({"split.on": true, "low.on": true, "middle.on": true, "high.on": true});
        let mut all = three.clone();
        for (k, v) in json!({"gate.on": true, "punch.on": true, "clip.on": true, "limit.on": true, "aim.on": true, "limit.gain": 10}).as_object().unwrap() {
            all[k] = v.clone();
        }
        let mut most = all.clone();
        for (k, v) in json!({"fine": true, "split.linear": true, "look": "Long", "comp.soft": -6, "clip.shape": 0.5}).as_object().unwrap() {
            most[k] = v.clone();
        }
        for (name, v) in [("nothing", json!({"comp.on": false})), ("compressor", grips), ("three parts", three), ("limiter", json!({"comp.on": false, "limit.on": true, "limit.gain": 10})), ("all", all), ("most", most)] {
            let e = make(v);
            let t = std::time::Instant::now();
            play(&e, &x, true);
            println!("{name}: {:.2}% of a core", t.elapsed().as_secs_f64() / 4.0 * 100.0);
        }
    }
}
