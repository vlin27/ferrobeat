//! The Synth instrument. One player per channel with up to four synths in it, each with its own notes,
//! rhythm gate and effects. The waves, filters and distortion run at twice the rate. Nothing here
//! allocates after construction.

use super::bass::{Beat, Curve, Halve, Held, Hit, Ladder, Wave1, arp_place, bend, distort, fall, soft, swept};
use super::*;
use crate::bass::{Character, PATTERNS, PlayMode, SILENT};
use crate::motion::{ENVS, Env, LFOS, Link, MAX_LINKS, SOURCES, Source};
use crate::overtones::HOME;
use crate::sounds::Numbered;
use crate::super_synth::*;

const HELD: usize = 24;
const QUEUE: usize = 64;
/// How many more notes there are than can sound at once, so that those that give way can fade out.
const SPARE: usize = 8;
/// Frames of a slice at twice the rate.
pub(super) const WIDE: usize = SLICE * 2;
/// How many overtones a tone has in all its copies together.
const BANK: usize = 1024;
const COMB: usize = 4096;
/// Leaves room for chords.
const LOUD: f32 = 0.35;

pub(super) type Pair = [[f32; WIDE]; 2];

/// The part after the point, for anything above -64.
#[inline(always)]
pub(super) fn fract(x: f32) -> f32 {
    let v = x + 64.0;
    v - v as i32 as f32
}
/// The sine of a turn from 0 to 1, right to a ten-millionth.
#[inline(always)]
pub(super) fn sine(t: f32) -> f32 {
    let p = 2.0 * t - 1.0;
    let q = p.abs();
    let z = q * (1.0 - q);
    -p * (1.0 - q) * (3.141_592 + z * (3.141_680_9 + z * (1.113_666_6 + z * 0.216_499_17)))
}
/// A quick e^x for x up to 0 or so, right to a few millionths.
#[inline(always)]
fn exp(x: f32) -> f32 {
    let y = (x * std::f32::consts::LOG2_E).clamp(-100.0, 100.0) + 128.0;
    let i = y as i32;
    let f = y - i as f32;
    let p = 1.0 + f * (0.693_147_2 + f * (0.240_226_5 + f * (0.055_502_86 + f * (0.009_618_13 + f * 0.001_339_36 + f * f * 0.000_154_0))));
    p * f32::from_bits(((i - 1) as u32) << 23)
}
/// `blep` without a question in it, so that several can run at once.
#[inline(always)]
fn step(t: f32, d: f32) -> f32 {
    let a = (1.0 - t / d).max(0.0);
    let b = (1.0 - (1.0 - t) / d).max(0.0);
    b * b - a * a
}

/// The wave itself, for a place in it from 0 to 1, without anything done about its jumps.
#[inline(always)]
fn plain(w: ToneWave, t: f32, pulse: f32) -> f32 {
    match w {
        ToneWave::Triangle => 1.0 - 4.0 * (fract(t + 0.25) - 0.5).abs(),
        ToneWave::Saw => 2.0 * t - 1.0,
        ToneWave::Square => (if t < pulse { 1.0 } else { -1.0 }) - (2.0 * pulse - 1.0),
        ToneWave::Soft => {
            let s = sine(t) * 3.0;
            s / (1.0 + s * s).sqrt() * 1.05
        }
        ToneWave::Half => sine(t).max(0.0) * 2.0 - std::f32::consts::FRAC_2_PI,
        ToneWave::Hump => sine(t * 0.5) * 2.0 - 2.0 * std::f32::consts::FRAC_2_PI,
        _ => sine(t),
    }
}
/// How far the wave jumps where it starts over.
fn jump(w: ToneWave) -> f32 {
    match w {
        ToneWave::Saw => -2.0,
        ToneWave::Square => 2.0,
        _ => 0.0,
    }
}

/// What each character makes of the tones together, before the filters. Stronger than in Bass, where a low note
/// has to stay clean. The numbers behind them make all about equally loud.
fn tint(c: Character, v: f32, old: &mut [f32; 2], [leak, dull]: [f32; 2]) -> f32 {
    match c {
        Character::Clean => v,
        // Uneven, as valves are, which adds the octave.
        Character::Warm => ((1.7 * v + 0.6).tanh() - 0.537_050) * 0.94,
        // It sags towards the middle, gives way early and loses its edge.
        Character::Vintage => {
            old[0] += (v - old[0]) * leak;
            old[1] += (soft((v - old[0]) * 2.2, 1.0) - old[1]) * dull;
            old[1] * 0.82
        }
        // Loud parts fold back down.
        Character::Aggressive => sine(fract(v.clamp(-3.0, 3.0) * 2.3 / TAU)) * 0.76,
    }
}

/// How a wave is bent before it is read.
#[derive(Clone, Copy)]
struct Warp {
    wave: ToneWave,
    pulse: f32,
    /// Where the middle of the wave has gone.
    mid: f32,
    sync: f32,
    /// How far it jumps when `sync` starts it over.
    reset: f32,
}
impl Warp {
    fn new(s: &ToneSettings) -> Warp {
        let mut w = Warp { wave: s.wave, pulse: s.pulse, mid: 0.5 + 0.46 * s.lean, sync: s.sync, reset: 0.0 };
        let end = s.sync.fract();
        let end = if end < 1e-3 { 0.999_999 } else { end };
        w.reset = plain(s.wave, w.lean(0.0), s.pulse) - plain(s.wave, w.lean(end), s.pulse);
        w
    }
    fn is_plain(&self) -> bool {
        self.mid == 0.5 && self.sync <= 1.0
    }
    #[inline(always)]
    fn lean(&self, t: f32) -> f32 {
        if t < self.mid { t * 0.5 / self.mid } else { 0.5 + (t - self.mid) * 0.5 / (1.0 - self.mid) }
    }
    #[inline(always)]
    fn read(&self, t: f32, d: f32) -> f32 {
        let s = t * self.sync;
        let turn = s as i32 as f32;
        let (u, du) = (s - turn, (d * self.sync).min(0.5));
        let mut y = plain(self.wave, self.lean(u), self.pulse);
        let j = jump(self.wave) * 0.5;
        if j != 0.0 {
            // Its own jumps, except where the note's cycle starts it over.
            if turn >= 1.0 {
                y -= j * (1.0 - u / du).max(0.0).powi(2);
            }
            if turn + 1.0 < self.sync - 1e-3 {
                y += j * (1.0 - (1.0 - u) / du).max(0.0).powi(2);
            }
        }
        if self.wave == ToneWave::Square {
            let at = if self.pulse < 0.5 { self.pulse * 2.0 * self.mid } else { self.mid + (self.pulse - 0.5) * 2.0 * (1.0 - self.mid) };
            let far = u - at;
            if far.abs() < du {
                let x = 1.0 - far.abs() / du;
                y += if far >= 0.0 { x * x } else { -x * x };
            }
        }
        y + self.reset * 0.5 * step(t, d)
    }
}

/// Where the copies of a tone are.
#[derive(Clone, Copy)]
struct Copies {
    n: usize,
    /// Phase per sample and how loud on each side.
    step: [f32; MAX_COPIES],
    gain: [[f32; MAX_COPIES]; 2],
}
impl Copies {
    fn new(s: &ToneSettings, wide: f32, step: f32) -> Copies {
        let n = (s.copies.round() as usize).clamp(1, MAX_COPIES);
        let mut c = Copies { n, step: [step.min(0.45); MAX_COPIES], gain: [[0.0; MAX_COPIES]; 2] };
        if n == 1 {
            c.gain[0][0] = 1.0;
            c.gain[1][0] = 1.0;
            return c;
        }
        let mut power = 0.0;
        for i in 0..n {
            let t = i as f32 / (n - 1) as f32 * 2.0 - 1.0;
            // Not quite evenly apart, or they would all meet again and again.
            let off = t * (0.82 + 0.18 * t.abs());
            c.step[i] = (step * 2f32.powf(off * s.spread * wide / 1200.0)).min(0.45);
            let pan = if i % 2 == 0 { t } else { -t } * s.width;
            let g = 1.0 - (1.0 - s.sides) * if n > 2 { t.abs() } else { (t > 0.0) as u8 as f32 };
            power += g * g;
            (c.gain[0][i], c.gain[1][i]) = (g * (1.0 - pan.max(0.0)), g * (1.0 + pan.min(0.0)));
        }
        let even = 1.0 / power.max(1e-6).sqrt();
        c.gain.iter_mut().flatten().for_each(|g| *g *= even);
        c
    }
}

/// Runs the copies of a tone. `push` is how far others push its phase, in turns.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn copies<const N: usize, const PUSHED: bool>(
    ph: &mut [f32; MAX_COPIES],
    c: &Copies,
    push: &[f32; WIDE],
    back: f32,
    last: &mut [f32; 2],
    out: &mut Pair,
    at: std::ops::Range<usize>,
    f: impl Fn(f32, f32) -> f32,
) {
    let mut p: [f32; N] = std::array::from_fn(|i| ph[i]);
    let d: [f32; N] = std::array::from_fn(|i| c.step[i]);
    let gl: [f32; N] = std::array::from_fn(|i| c.gain[0][i]);
    let gr: [f32; N] = std::array::from_fn(|i| c.gain[1][i]);
    for s in at {
        let by = if PUSHED { push[s] + (last[0] + last[1]) * 0.5 * back } else { 0.0 };
        let (mut l, mut r) = ([0.0; N], [0.0; N]);
        for i in 0..N {
            let y = f(if PUSHED { fract(p[i] + by) } else { p[i] }, d[i]);
            (l[i], r[i]) = (y * gl[i], y * gr[i]);
            let next = p[i] + d[i];
            p[i] = next - (next >= 1.0) as u8 as f32;
        }
        let (l, r) = (l.iter().sum::<f32>(), r.iter().sum::<f32>());
        (out[0][s], out[1][s]) = (l, r);
        *last = [last[1], (l + r) * 0.5];
    }
    ph[..N].copy_from_slice(&p);
}

/// The overtones of one tone, each a wheel that turns at its own speed.
struct Bank {
    re: [f32; BANK],
    im: [f32; BANK],
    c: [f32; BANK],
    s: [f32; BANK],
    now: [[f32; BANK]; 2],
    goal: [[f32; BANK]; 2],
    /// How loud each is, smoothed over time.
    slow: [f32; MAX_PARTIALS],
    /// Where chance puts each, and for which number that was worked out.
    odd: [f32; MAX_PARTIALS],
    odd_for: f32,
    used: usize,
    fresh: bool,
    /// Natural logarithms of 1 to 256.
    ln: [f32; MAX_PARTIALS],
}
impl Bank {
    fn new() -> Box<Bank> {
        Box::new(Bank {
            re: [0.0; BANK],
            im: [0.0; BANK],
            c: [0.0; BANK],
            s: [0.0; BANK],
            now: [[0.0; BANK]; 2],
            goal: [[0.0; BANK]; 2],
            slow: [0.0; MAX_PARTIALS],
            odd: [0.0; MAX_PARTIALS],
            odd_for: f32::NAN,
            used: 0,
            fresh: true,
            ln: std::array::from_fn(|k| ((k + 1) as f32).ln()),
        })
    }
    /// Sets the wheels up for the next stretch. `hz` is the pitch of the note.
    #[allow(clippy::too_many_arguments)]
    fn aim(&mut self, s: &OverSettings, frames: &[crate::overtones::Frame], c: &Copies, hz: f32, since: f32, dt: f32, rng: &mut Rng) {
        let most = (BANK / c.n).min(MAX_PARTIALS).min(s.count.round().max(1.0) as usize);
        let k_of = |k: usize| (k + 1) as f32;
        // Where in the frames.
        let far = since / s.time;
        let n = frames.len();
        let ends = (n - 1) as f32;
        let place = match s.run {
            Run::Still => s.place * ends,
            Run::Once => (s.place + far).min(1.0) * ends,
            Run::Loop => (s.place + far).fract() * n as f32,
            Run::Sway => {
                let t = (s.place + far) * 0.5;
                (1.0 - (2.0 * t.fract() - 1.0).abs()) * ends
            }
        };
        let (i, part) = (place as usize % n, place.fract());
        let (a, b) = (&frames[i], &frames[if i + 1 < n { i + 1 } else if s.run == Run::Loop { 0 } else { i }]);
        let top = frames.iter().fold(1e-9f32, |m, f| m.max(f.power));
        // The character moves by reading the frame somewhere else.
        let shift = 2f32.powf(-s.formant / 12.0) * (hz / HOME).powf(s.voice);
        let read = |f: &crate::overtones::Frame, k: usize| {
            if (shift - 1.0).abs() < 1e-4 {
                return f.amps.get(k).copied().unwrap_or(0.0);
            }
            let x = k_of(k) * shift - 1.0;
            let j = x.max(0.0) as usize;
            let get = |j: usize| f.amps.get(j).copied().unwrap_or(0.0);
            if x < 0.0 { get(0) } else { get(j) + (get(j + 1) - get(j)) * x.fract() }
        };
        let mut amp = [0.0f32; MAX_PARTIALS];
        let tilt = s.tilt / 6.020_6;
        let every = (s.comb_every.round() as usize).max(2);
        let (even, odd) = (1.0 + s.odd_even.min(0.0), 1.0 - s.odd_even.max(0.0));
        for (k, v) in amp[..most].iter_mut().enumerate() {
            *v = read(a, k) * (1.0 - part) + read(b, k) * part;
            if k > 0 {
                *v *= if k % 2 == 1 { even } else { odd };
            }
            if (k + 1) % every == 0 {
                *v *= 1.0 - s.comb;
            }
        }
        if tilt != 0.0 {
            for (v, l) in amp[..most].iter_mut().zip(&self.ln) {
                *v *= exp(l * tilt);
            }
        }
        if s.blur > 0.0 {
            for _ in 0..(s.blur * 12.0).ceil() as usize {
                let mut before = amp[0];
                for k in 0..most {
                    let after = if k + 1 < most { amp[k + 1] } else { amp[k] };
                    let now = amp[k];
                    amp[k] = now + (before + after - 2.0 * now) * 0.3 * s.blur;
                    before = now;
                }
            }
        }
        let power: f32 = amp[..most].iter().map(|a| a * a).sum();
        let whole = a.power + (b.power - a.power) * part;
        let gain = 0.816 / power.max(1e-9).sqrt() * (whole / top).sqrt().min(1.0);
        if s.ring_out < 30.0 {
            let fade = -6.9 / 9.0 * since / s.ring_out;
            amp[..most].iter_mut().enumerate().for_each(|(k, v)| *v *= exp((fade * k as f32).max(-60.0)));
        }
        if s.rise > 0.0 {
            let whole = 1.0 / self.ln[most.max(2) - 1];
            for (v, l) in amp[..most].iter_mut().zip(&self.ln) {
                *v *= ((since - s.rise * l * whole * 0.85) / (s.rise * 0.15)).clamp(0.0, 1.0);
            }
        }
        if s.swirl > 0.0 {
            let at = since * s.swirl_rate;
            for (k, v) in amp[..most].iter_mut().enumerate() {
                *v *= 1.0 - s.swirl * (0.5 - 0.5 * sine(fract((k as f32 / s.swirl_size - at).rem_euclid(1.0) + 0.25)));
            }
        }
        let keep = if s.lag > 0.0 && !self.fresh { (-dt * 3.0 / s.lag).exp() } else { 0.0 };
        for (o, v) in self.slow[..most].iter_mut().zip(&amp) {
            *o = v * gain + (*o - v * gain) * keep;
        }
        if s.scatter > 0.0 && self.odd_for != s.seed.round() {
            self.odd_for = s.seed.round();
            let mut r = Rng((self.odd_for as u32).wrapping_mul(2_654_435_761) | 1);
            for _ in 0..8 {
                r.next();
            }
            self.odd.iter_mut().for_each(|o| *o = r.next());
            self.odd[0] = 0.0;
        }
        self.goal.iter_mut().for_each(|g| g[..self.used].fill(0.0));
        for q in 0..c.n {
            let at = q * most;
            for k in 0..most {
                let mut f = c.step[q] * k_of(k);
                if s.stretch != 0.0 {
                    f *= exp(self.ln[k] * s.stretch);
                }
                if s.scatter > 0.0 {
                    f *= 1.0 + s.scatter * 0.45 * self.odd[k];
                }
                // Nothing above what the usual rate can hold. The last bit fades.
                let v = self.slow[k] * ((0.245 - f) * 100.0).clamp(0.0, 1.0);
                let f = f.min(0.249);
                (self.c[at + k], self.s[at + k]) = (sine(f + 0.25), sine(f));
                let (l, r) = if k == 0 { (1.0, 1.0) } else if k % 2 == 1 { (1.0, 1.0 - s.sides) } else { (1.0 - s.sides, 1.0) };
                self.goal[0][at + k] = v * c.gain[0][q] * l;
                self.goal[1][at + k] = v * c.gain[1][q] * r;
            }
        }
        let used = (most * c.n).next_multiple_of(8).min(BANK);
        if self.fresh {
            self.fresh = false;
            for i in 0..BANK {
                let t = if s.scattered || i >= most { rng.next() * 0.5 + 0.5 } else { 0.0 };
                (self.re[i], self.im[i]) = (sine(fract(t + 0.25)), sine(t.min(0.999_999)));
            }
            self.now = self.goal;
        }
        self.used = self.used.max(used);
        for i in 0..self.used {
            // Keeps the wheels from growing or shrinking.
            let m = 1.5 - 0.5 * (self.re[i] * self.re[i] + self.im[i] * self.im[i]);
            self.re[i] *= m;
            self.im[i] *= m;
        }
        // What the wheels beyond do from now on is not heard.
        if used < self.used && self.now.iter().all(|x| x[used..self.used].iter().all(|v| *v == 0.0)) {
            self.used = used;
        }
    }
    fn run(&mut self, out: &mut Pair, n: usize) {
        let mut sum = [[[0.0f32; 8]; WIDE]; 2];
        let per = 1.0 / n as f32;
        for at in (0..self.used).step_by(8) {
            let eight = |x: &[f32]| -> [f32; 8] { x[at..at + 8].try_into().unwrap() };
            let (mut re, mut im) = (eight(&self.re), eight(&self.im));
            let (c, s) = (eight(&self.c), eight(&self.s));
            let (mut l, mut r) = (eight(&self.now[0]), eight(&self.now[1]));
            let (gl, gr) = (eight(&self.goal[0]), eight(&self.goal[1]));
            if (0..8).all(|i| l[i] == 0.0 && r[i] == 0.0 && gl[i] == 0.0 && gr[i] == 0.0) {
                continue;
            }
            let (dl, dr): ([f32; 8], [f32; 8]) = (std::array::from_fn(|i| (gl[i] - l[i]) * per), std::array::from_fn(|i| (gr[i] - r[i]) * per));
            let [suml, sumr] = &mut sum;
            for (a, b) in suml[..n].iter_mut().zip(&mut sumr[..n]) {
                for i in 0..8 {
                    l[i] += dl[i];
                    r[i] += dr[i];
                    a[i] += im[i] * l[i];
                    b[i] += im[i] * r[i];
                    let x = re[i] * c[i] - im[i] * s[i];
                    im[i] = re[i] * s[i] + im[i] * c[i];
                    re[i] = x;
                }
            }
            self.re[at..at + 8].copy_from_slice(&re);
            self.im[at..at + 8].copy_from_slice(&im);
            self.now[0][at..at + 8].copy_from_slice(&gl);
            self.now[1][at..at + 8].copy_from_slice(&gr);
        }
        for (o, s) in out.iter_mut().zip(&sum) {
            for (o, s) in o[..n].iter_mut().zip(s) {
                *o = s.iter().sum();
            }
        }
    }
}

/// What one tone remembers.
#[derive(Clone, Copy, Default)]
struct ToneState {
    ph: [f32; MAX_COPIES],
    last: [f32; 2],
    env: Curve,
    /// How loud it was at the end of the last stretch: as a source of bending, and in the mix.
    amp: f32,
    level: f32,
    pink: [[f32; 3]; 2],
    held: [f32; 2],
    hold: f32,
    soft: [f32; 2],
}

/// What one filter remembers.
pub(super) struct FilterState {
    svf: [[Svf; 3]; 2],
    ladder: [Ladder; 2],
    comb: Box<[[f32; COMB]; 2]>,
    at: usize,
    /// How far the row of the comb has been written.
    filled: usize,
    g: [f32; 3],
    delay: f32,
    gain: [f32; 2],
    pub(super) env: Curve,
}
impl FilterState {
    pub(super) fn new() -> FilterState {
        FilterState {
            svf: Default::default(),
            ladder: Default::default(),
            comb: Box::new([[0.0; COMB]; 2]),
            at: 0,
            filled: 0,
            g: [0.0; 3],
            delay: 0.0,
            gain: [f32::NAN; 2],
            env: Curve::default(),
        }
    }
    pub(super) fn clear(&mut self) {
        (self.svf, self.ladder) = Default::default();
        let n = self.filled.min(COMB);
        self.comb.iter_mut().for_each(|c| c[..n].fill(0.0));
        (self.at, self.filled, self.g, self.delay, self.gain, self.env) = (0, 0, [0.0; 3], 0.0, [f32::NAN; 2], Curve::default());
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn run(&mut self, x: &mut Pair, m: usize, sides: usize, s: &FilterSettings, hz: f32, rate: f32, c: Character, dirt: Character) {
        const R2: f32 = std::f32::consts::SQRT_2;
        let dry = *x;
        if s.drive > 0.0 {
            for x in &mut x[..sides] {
                x[..m].iter_mut().for_each(|v| *v = distort(dirt, *v, s.drive));
            }
        }
        let res = s.resonance;
        let ring = 0.045f32.powf(res);
        let top = rate * 0.45;
        let (bite, held) = match c {
            Character::Clean => (1.0, 0.0),
            Character::Warm => (1.0, 0.12),
            Character::Vintage => (0.9, 0.35),
            Character::Aggressive => (0.6, 0.06),
        };
        let even = [1.0, 1.04, 1.18, 1.12][c as usize];
        let shape = bend(c);
        let g_of = |hz: f32| (PI * hz.clamp(10.0, top) / rate).tan();
        // Three frequencies at most, each on its way from where it was.
        let mut to = [g_of(hz); 3];
        match s.kind {
            // Ladders go down early when they do not ring: this puts the knob back where the sound is 3 dB down.
            FilterKind::Acid => to[0] = g_of(hz * (1.0 + 1.299 * (1.0 - res).powi(2))),
            FilterKind::Notches => {
                let half = 2f32.powf(s.gap * 0.5);
                (to[0], to[1]) = (g_of(hz / half), g_of(hz * half));
            }
            FilterKind::Vowel => {
                let tops = vowel(s.vowel);
                for (t, top) in to.iter_mut().zip(tops) {
                    *t = g_of(top * hz / 2000.0);
                }
            }
            _ => {}
        }
        if self.g[0] == 0.0 {
            self.g = to;
        }
        let from = std::mem::replace(&mut self.g, to);
        let per = 1.0 / m as f32;
        let grow: [f32; 3] = std::array::from_fn(|i| (to[i] - from[i]) * per);
        let still = c == Character::Clean || res == 0.0;
        // Loud ringing damps itself, more or less depending on the character.
        let damp = |k: f32, k0: f32, a: f32| if still { k } else { k * bite + (k0 - k * bite).max(0.0) * (a * a * held).min(1.0) };
        for (side, x) in x[..sides].iter_mut().enumerate() {
            let x = &mut x[..m];
            let svf = &mut self.svf[side];
            let mut g = from;
            let mut each = |f: &mut dyn FnMut(f32, [f32; 3]) -> f32| {
                for v in x.iter_mut() {
                    (0..3).for_each(|i| g[i] += grow[i]);
                    *v = f(shape(*v), g) * even;
                }
            };
            // One stage after another, the last of which rings.
            let row = |svf: &mut [Svf; 3], kind: Filter, ks: &[f32], v: f32, g: f32| {
                let mut v = v;
                for (i, k) in ks.iter().enumerate() {
                    let k = if i + 1 == ks.len() { damp(*k * ring, *k, svf[i].a) } else { *k };
                    v = svf[i].pick(kind, v, g, k);
                }
                v
            };
            const K4: [f32; 2] = [1.847_759, 0.765_367];
            match s.kind {
                FilterKind::Low12 => each(&mut |v, g| row(svf, Filter::Low, &[R2], v, g[0])),
                FilterKind::Low24 => each(&mut |v, g| row(svf, Filter::Low, &K4, v, g[0])),
                FilterKind::Low36 => each(&mut |v, g| row(svf, Filter::Low, &[1.931_852, R2, 0.517_638], v, g[0])),
                FilterKind::High12 => each(&mut |v, g| row(svf, Filter::High, &[R2], v, g[0])),
                FilterKind::High24 => each(&mut |v, g| row(svf, Filter::High, &K4, v, g[0])),
                FilterKind::Band12 => each(&mut |v, g| row(svf, Filter::Band, &[R2], v, g[0])),
                FilterKind::Band24 => {
                    let k = damp(R2 * ring, R2, svf[1].a);
                    each(&mut |v, g| {
                        let v = svf[0].pick(Filter::Band, v, g[0], k);
                        svf[1].pick(Filter::Band, v, g[0], k)
                    })
                }
                FilterKind::Notch => each(&mut |v, g| row(svf, Filter::Notch, &[R2], v, g[0])),
                FilterKind::Notches => {
                    let k = R2 * ring;
                    each(&mut |v, g| {
                        let v = svf[0].pick(Filter::Notch, v, g[0], k);
                        svf[1].pick(Filter::Notch, v, g[1], k)
                    })
                }
                FilterKind::Peak => {
                    // Up to 24 dB, about two thirds of an octave wide.
                    let up = db(24.0 * res) - 1.0;
                    each(&mut |v, g| v + svf[0].pick(Filter::Band, v, g[0], 0.45) * up)
                }
                FilterKind::Vowel => {
                    let k = 0.35 * 0.12f32.powf(res);
                    each(&mut |v, g| {
                        let mut y = v * 0.06;
                        for (i, gain) in [1.6, 1.1, 0.7].into_iter().enumerate() {
                            y += svf[i].pick(Filter::Band, v, g[i], k) * gain;
                        }
                        y * (1.0 + res * 0.8)
                    })
                }
                FilterKind::Acid => {
                    let feed = res * if c == Character::Aggressive { 4.5 } else { 3.92 };
                    let lad = &mut self.ladder[side];
                    each(&mut |v, g| lad.run(v * (1.0 + feed * 0.35), g[0], feed, shape));
                }
                FilterKind::Comb => {
                    let far = (rate / hz.max(1.0)).clamp(2.0, (COMB - 4) as f32);
                    let was = if self.delay > 0.0 { self.delay } else { far };
                    let row = &mut self.comb[side];
                    let feed = res * 0.985;
                    let quiet = 1.0 - feed * 0.6;
                    for (i, v) in x.iter_mut().enumerate() {
                        let d = was + (far - was) * (i + 1) as f32 * per;
                        let w = self.at + i;
                        let back = d as usize;
                        let part = d - back as f32;
                        let get = |b: usize| row[(w + COMB - b) % COMB];
                        // The curve through four points keeps the high peaks.
                        let (p0, p1, p2, p3) = (get(back - 1), get(back), get(back + 1), get(back + 2));
                        let c1 = 0.5 * (p2 - p0);
                        let c2 = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
                        let c3 = 0.5 * (p3 - p0) + 1.5 * (p1 - p2);
                        let y = shape(*v + feed * (((c3 * part + c2) * part + c1) * part + p1));
                        row[w % COMB] = y;
                        *v = y * quiet;
                    }
                    if side + 1 == sides {
                        self.delay = far;
                        self.at = (self.at + m) % COMB;
                        self.filled = (self.filled + m).min(COMB);
                    }
                }
            }
        }
        // What is left of the plain sound, and the volume.
        let level = db(s.level);
        let to = [level * (1.0 - s.pan.max(0.0)), level * (1.0 + s.pan.min(0.0))];
        let from = if self.gain[0].is_nan() { to } else { self.gain };
        self.gain = to;
        for (c, (x, dry)) in x[..sides].iter_mut().zip(&dry).enumerate() {
            for (i, (v, d)) in x[..m].iter_mut().zip(dry).enumerate() {
                let g = from[c] + (to[c] - from[c]) * (i + 1) as f32 * per;
                *v = (*v * s.mix + d * (1.0 - s.mix)) * g;
            }
        }
    }
}

/// A link with its knob already found.
#[derive(Clone, Copy)]
struct Pull {
    from: Source,
    by: Source,
    spot: Spot,
    amount: f32,
}
/// The links of a stretch of sound, sorted by what they turn.
struct Pulls {
    list: [Option<Pull>; MAX_LINKS],
    n: usize,
    /// Whether any turns an envelope or wobble, and whether any turns the gate or an effect.
    moves: bool,
    after: bool,
}
impl Pulls {
    fn new(core: &Core) -> Pulls {
        let mut p = Pulls { list: [None; MAX_LINKS], n: 0, moves: false, after: false };
        for l in core.motion.links.iter().take(MAX_LINKS) {
            if let Some(spot) = Knobs::find(&l.to) {
                p.list[p.n] = Some(Pull { from: l.from, by: l.by, spot, amount: l.amount });
                p.n += 1;
            } else if l.to.starts_with("lfo") || l.to.starts_with("env") {
                p.moves = true;
            } else {
                p.after = true;
            }
        }
        p
    }
    fn turn(&self, k: &mut Knobs, now: &[f32; SOURCES]) {
        for l in self.list[..self.n].iter().flatten() {
            let by = now[l.from as usize] * now[l.by as usize] * l.amount;
            if by != 0.0
                && let Some((v, r)) = k.at(l.spot)
            {
                *v = r.real(r.height(*v) + by).clamp(r.lo, r.hi);
            }
        }
    }
}

/// One sounding note.
struct Note {
    on: bool,
    /// Frames until it begins.
    wait: usize,
    /// Which key it belongs to, and which place in a chord of the pattern, for steps that slide.
    key: u8,
    lane: u8,
    stepped: bool,
    live: bool,
    gate: bool,
    /// Ticks until it is let go. Endless for held keys.
    left: f64,
    age: u64,
    vel: f32,
    accent: bool,
    feel: Feel,
    side: f32,
    pitch: f32,
    goal: f32,
    slide: f32,
    since: f32,
    swept: f32,
    bent: f64,
    span: f64,
    random: f32,
    wander: [f32; 3],
    vibrato: f32,
    volume: Curve,
    env: [Curve; ENVS],
    lfo: [Wave1; LFOS],
    now: [f32; SOURCES],
    amp: f32,
    kill: f32,
    fresh: bool,
    tones: [ToneState; TONES],
    banks: [Box<Bank>; OVERS],
    filters: [FilterState; FILTERS],
    /// What the character of the tones remembers, for each filter and side.
    old: [[[f32; 2]; 2]; 2],
    rng: Rng,
}

/// What a note needs to know about its synth.
struct Around<'a> {
    core: &'a Core,
    pulls: &'a Pulls,
    play: &'a Beat,
    /// The wobbles that never start over, which all notes share.
    lfo: &'a [f32; LFOS],
}

impl Note {
    fn new(i: u32) -> Note {
        Note {
            on: false,
            wait: 0,
            key: 0,
            lane: 0,
            stepped: false,
            live: false,
            gate: false,
            left: 0.0,
            age: 0,
            vel: 0.0,
            accent: false,
            feel: Feel::default(),
            side: 0.0,
            pitch: 60.0,
            goal: 60.0,
            slide: 0.0,
            since: 0.0,
            swept: 0.0,
            bent: 0.0,
            span: 1.0,
            random: 0.0,
            wander: [0.0; 3],
            vibrato: 0.0,
            volume: Curve::default(),
            env: Default::default(),
            lfo: Default::default(),
            now: [0.0; SOURCES],
            amp: 0.0,
            kill: 1.0,
            fresh: true,
            tones: Default::default(),
            banks: [Bank::new(), Bank::new()],
            filters: [FilterState::new(), FilterState::new()],
            old: [[[0.0; 2]; 2]; 2],
            rng: Note::seed(i),
        }
    }
    fn seed(i: u32) -> Rng {
        Rng(0x5EED_5EED ^ (i + 1).wrapping_mul(2_654_435_761) | 1)
    }
    /// Starts every envelope. From silence it starts the waves too.
    fn begin(&mut self, core: &Core) {
        let k = &core.knobs;
        self.since = 0.0;
        self.random = self.rng.next() * 0.5 + 0.5;
        if !self.on {
            for (t, s) in self.tones.iter_mut().zip(&k.osc) {
                *t = ToneState::default();
                let many = s.copies.round() > 1.0;
                for p in &mut t.ph {
                    *p = if many || s.free { (self.rng.next() * 0.5 + 0.5).min(0.999_999) } else { s.phase.fract() };
                }
            }
            self.banks.iter_mut().for_each(|b| b.fresh = true);
            self.filters.iter_mut().for_each(FilterState::clear);
            (self.old, self.amp, self.vibrato) = ([[[0.0; 2]; 2]; 2], 0.0, 0.0);
            (self.volume, self.env) = Default::default();
            self.wander = [self.rng.next(), self.rng.next(), 0.0];
            self.now = [0.0; SOURCES];
            self.now[Source::Sweep as usize] = if self.feel.sweep < 0.0 && core.knobs.sound.sweep_round == 0.0 { 1.0 } else { 0.0 };
            for w in &mut self.lfo {
                *w = Wave1 { at: 0.0, rnd: [self.rng.next(), self.rng.next()] };
            }
            self.fresh = true;
        }
        self.volume.start();
        self.env.iter_mut().for_each(Curve::start);
        self.filters.iter_mut().for_each(|f| f.env.start());
        for (t, s) in self.tones.iter_mut().zip(&k.osc) {
            // One without an envelope of its own just goes on.
            if s.sustain < 1.0 || s.delay > 0.0 || !self.on {
                t.env.start();
            }
        }
        for (w, l) in self.lfo.iter_mut().zip(&core.motion.lfo) {
            if !l.free {
                w.at = 0.0;
            }
        }
        (self.on, self.gate, self.kill) = (true, true, 1.0);
    }
    fn look(&mut self, core: &Core) {
        let m = &core.motion;
        self.now[Source::Always as usize] = 1.0;
        self.now[Source::Macro1 as usize..][..m.macros.len()].copy_from_slice(&m.macros);
        self.now[Source::PadX as usize] = m.pad[0];
        self.now[Source::PadY as usize] = m.pad[1];
        self.now[Source::Velocity as usize] = self.vel;
        self.now[Source::Key as usize] = ((self.pitch - 24.0) / 72.0).clamp(0.0, 1.0);
        self.now[Source::Accent as usize] = self.accent as u8 as f32;
        self.now[Source::Random as usize] = self.random;
    }

    /// Adds at most `SLICE` frames, at twice the rate, in which nothing starts or ends.
    fn stretch(&mut self, out: &mut Pair, n: usize, at: &Around) {
        let core = at.core;
        let m = n * 2;
        let dt = n as f32 / at.play.rate;
        let ticks = at.play.ticks * n as f64;
        let rate = at.play.rate * 2.0;
        self.look(core);
        // What moves is a moment old here, at most a third of a millisecond.
        let mut turned;
        let mut k = &core.knobs;
        if at.pulls.n > 0 {
            turned = *k;
            at.pulls.turn(&mut turned, &self.now);
            k = &turned;
        }
        let s = &k.sound;
        if !self.gate {
            self.volume.stop();
            self.env.iter_mut().for_each(Curve::stop);
            self.filters.iter_mut().for_each(|f| f.env.stop());
        }
        let release = (s.release * self.feel.release).clamp(0.005, 60.0);
        self.volume.step(&Env { attack: s.attack, decay: s.decay, sustain: s.sustain, release, ..Env::default() }, dt);
        for (f, s) in self.filters.iter_mut().zip(&k.filter) {
            f.env.step(&Env { attack: s.attack, decay: s.decay, sustain: s.sustain, release: s.release, ..Env::default() }, dt);
        }
        self.now[Source::Volume as usize] = self.volume.now;
        self.now[Source::Filter as usize] = self.filters[0].env.now;
        let (envs, lfos) = if at.pulls.moves { core.motion.bent(&self.now) } else { (core.motion.env, core.motion.lfo) };
        for (i, (c, e)) in self.env.iter_mut().zip(&envs).enumerate() {
            self.now[Source::Env1 as usize + i] = c.step(e, dt);
        }
        for (i, (w, l)) in self.lfo.iter_mut().zip(&lfos).enumerate() {
            self.now[Source::Lfo1 as usize + i] = if l.free {
                at.lfo[i] * if l.rise > 0.0 { (self.since / l.rise).min(1.0) } else { 1.0 }
            } else {
                w.step(l, dt, ticks, self.since, &mut self.rng)
            };
        }
        // The sweep and the bend of the note itself, as in Bass.
        self.swept += ticks as f32 / STEP as f32;
        self.bent = (self.bent + ticks / self.span.max(1.0)).min(1.0);
        let goal = swept(self.feel.sweep, self.swept, s.sweep_round);
        let up = &mut self.now[Source::Sweep as usize];
        *up += (goal - *up).clamp(-dt / 0.005, dt / 0.005);
        let up = *up;
        if at.pulls.n > 0 {
            turned = core.knobs;
            at.pulls.turn(&mut turned, &self.now);
            k = &turned;
        }
        let s = &k.sound;

        // The pitch, in the middle of the stretch.
        let far = self.slide * n as f32;
        let from = self.pitch;
        self.pitch += (self.goal - self.pitch).clamp(-far, far);
        let mut key = (from + self.pitch) * 0.5 + at.play.pitch + s.tune;
        let moved = s.sweep_pitch * up + self.feel.bend * self.bent as f32;
        if s.pitch_start != 0.0 {
            key += s.pitch_start * fall(self.since / s.pitch_time);
        }
        if s.vibrato > 0.0 {
            let ready = if s.vibrato_delay > 0.0 { ((self.since - s.vibrato_delay) / 0.3).clamp(0.0, 1.0) } else { 1.0 };
            key += (self.vibrato * TAU).sin() * s.vibrato / 100.0 * ready;
            self.vibrato = (self.vibrato + s.vibrato_rate * dt).fract();
        }
        if s.drift > 0.0 {
            self.wander[2] += (self.rng.next() * 6.0 - self.wander[2]) * (dt * 0.8).min(1.0);
            key += s.drift * (self.wander[0] * 0.05 + self.wander[2] * 0.05).clamp(-0.1, 0.1);
        }
        self.since += dt;

        // How loud.
        let kill = self.kill;
        if kill < 1.0 {
            self.kill = (kill - dt / 0.004).max(0.0);
        }
        let punch = 1.0 + s.punch * 1.5 * fall(self.since / 0.03);
        let amp = [self.amp, self.volume.now * self.kill.min(1.0) * punch];
        self.amp = amp[1];
        let accent = if self.accent { s.accent } else { 0.0 };
        let gain = LOUD * db(s.level) * (1.0 - s.velocity * (1.0 - self.vel)) * (1.0 + accent);

        // The tones.
        let need = k.needed();
        let mut on = [false; FILTERS];
        let mut bus = [[[0.0f32; WIDE]; 2]; FILTERS];
        let mut dry = [[0.0f32; WIDE]; 2];
        let wide = self.tones(k, need, core, [key + moved, key], rate, dt, m, &mut bus, &mut dry, &mut on);
        let pan = (self.feel.pan + self.side * s.alternate).clamp(-1.0, 1.0);
        let sides = if wide || k.filter.iter().any(|f| f.on && f.pan != 0.0) { 2 } else { 1 };

        // The filters, side by side or one after the other.
        let slow = |hz: f32| 1.0 - (-TAU * hz / rate).exp();
        let (leak, dull) = (slow(60.0), slow(3500.0));
        let wander = if s.drift > 0.0 { self.wander[1] * 0.12 * s.drift } else { 0.0 };
        for i in 0..FILTERS {
            if !on[i] {
                continue;
            }
            let f = &k.filter[i];
            let x = &mut bus[i];
            if s.tone_character != Character::Clean {
                for (x, old) in x[..sides].iter_mut().zip(&mut self.old[i]) {
                    x[..m].iter_mut().for_each(|v| *v = tint(s.tone_character, *v, old, [leak, dull]));
                }
            }
            if f.on {
                let open = f.env * self.filters[i].env.now + f.key * (key - 60.0) / 12.0 - f.velocity * (1.0 - self.vel)
                    + s.brightness + s.sweep_filter * up + self.feel.filter * 4.0 + accent * 1.5 + wander;
                let hz = (f.cutoff * 2f32.powf(open)).clamp(20.0, at.play.rate * 0.45);
                self.filters[i].run(x, m, sides, f, hz, rate, s.filter_character, s.drive_character);
            }
            // Part of the first goes on into the second.
            let on_to = if i == 0 { s.serial } else { 0.0 };
            let x = bus[i];
            for c in 0..sides {
                for j in 0..m {
                    dry[c][j] += x[c][j] * (1.0 - on_to);
                    if on_to > 0.0 {
                        bus[1][c][j] += x[c][j] * on_to;
                    }
                }
            }
            on[1] |= on_to > 0.0;
        }
        let per = 1.0 / m as f32;
        let side = [1.0 - pan.max(0.0), 1.0 + pan.min(0.0)];
        for c in 0..2 {
            let from = &dry[if sides == 2 { c } else { 0 }];
            let gain = gain * side[c];
            for (j, (o, v)) in out[c][..m].iter_mut().zip(from).enumerate() {
                let a = amp[0] + (amp[1] - amp[0]) * (j + 1) as f32 * per;
                *o += distort(s.drive_character, v * a, s.drive) * gain;
            }
        }
        self.fresh = false;
        if (self.volume.off && self.volume.done || self.kill <= 0.0) && amp[0] == 0.0 {
            self.on = false;
        }
    }
    /// Runs the tones that are needed and hands them to the filters. Says whether left and right differ.
    #[allow(clippy::too_many_arguments)]
    fn tones(&mut self, k: &Knobs, need: [bool; TONES], core: &Core, keys: [f32; 2], rate: f32, dt: f32, m: usize,
        bus: &mut [Pair; FILTERS], dry: &mut Pair, on: &mut [bool; FILTERS]) -> bool {
        let s = &k.sound;
        let mut hz = [0.0f32; TONES];
        let mut fm = [[0.0f32; TONES]; TONES];
        let mut leads = [0u8; TONES];
        for i in (0..TONES).filter(|i| need[*i]) {
            let o = &k.osc[i];
            hz[i] = if o.fixed { o.hz } else {
                let semis = 12.0 * o.octave.round() + o.semi.round() + o.fine * s.detune / 100.0;
                (key_hz(keys[o.still as usize] + semis) * o.ratio + o.shift).max(0.01)
            };
        }
        for i in (0..TONES).filter(|i| need[*i]) {
            let o = &k.osc[i];
            for (j, much) in o.fm().into_iter().enumerate() {
                if much > 0.0 && need[j] {
                    // Not more than the rate can hold, or it turns to noise.
                    fm[i][j] = (much * s.bend_all).min((0.45 * rate / hz[j] - 1.0).max(0.0)) / TAU;
                    if i != j {
                        leads[i] |= 1 << j;
                    }
                }
            }
            if o.ring > 0.0 && need[o.ring_with as usize] && o.ring_with as usize != i {
                leads[i] |= 1 << o.ring_with as u8;
            }
        }
        // Those that bend others come first. If they bend each other in a circle, one sample at a time.
        let (mut order, mut n, mut done) = ([0usize; TONES], 0, 0u8);
        while n < TONES {
            let next = (0..TONES).find(|i| done & 1 << i == 0 && leads[*i] & !done == 0);
            let Some(i) = next else { break };
            (order[n], n, done) = (i, n + 1, done | 1 << i);
        }
        let round = n < TONES;
        for i in 0..TONES {
            if done & 1 << i == 0 {
                (order[n], n) = (i, n + 1);
            }
        }

        // Everything that holds for the whole stretch.
        let per = 1.0 / m as f32;
        let mut set = [Copies { n: 1, step: [0.0; MAX_COPIES], gain: [[1.0; MAX_COPIES]; 2] }; TONES];
        let mut warp = [None; TONES];
        let mut wide = [false; TONES];
        // How loud each is as a source of bending and in the mix, before and after.
        let mut amp = [[0.0f32; 4]; TONES];
        let mut raw = [[[0.0f32; WIDE]; 2]; TONES];
        let mut banks = 0;
        for i in 0..TONES {
            let (o, t) = (&k.osc[i], &mut self.tones[i]);
            if !need[i] {
                continue;
            }
            let e = Env { delay: o.delay, attack: o.attack, decay: o.decay, sustain: o.sustain, ..Env::default() };
            t.env.step(&e, dt);
            let to = t.env.now * (1.0 - o.velocity * (1.0 - self.vel)) * if o.invert { -1.0 } else { 1.0 };
            let level = if o.level > SILENT { db(o.level) } else { 0.0 };
            if self.fresh {
                t.level = level;
            }
            amp[i] = [t.amp, to, t.level, level];
            (t.amp, t.level) = (to, level);
            set[i] = Copies::new(o, s.detune, hz[i] / rate);
            wide[i] = set[i].n > 1 && o.width > 0.0;
            match o.wave {
                ToneWave::Over1 | ToneWave::Over2 => {
                    let which = (o.wave == ToneWave::Over2) as usize;
                    wide[i] |= k.over[which].sides > 0.0;
                    // Two tones at most, because each needs a thousand wheels.
                    if let Some(b) = self.banks.get_mut(banks) {
                        b.aim(&k.over[which], &core.frames[which], &set[i], hz[i], self.since, dt, &mut self.rng);
                        b.run(&mut raw[i], m);
                    }
                    banks += 1;
                }
                ToneWave::White | ToneWave::Pink => wide[i] = o.width > 0.0,
                _ => {
                    let w = Warp::new(o);
                    warp[i] = (!w.is_plain()).then_some(w);
                }
            }
        }

        // The waves.
        let mut heard = raw;
        let mut bent = [[0.0f32; WIDE]; TONES];
        let size = if round { 1 } else { m };
        let mut at = 0;
        while at < m {
            let part = at..at + size;
            for &i in &order {
                if !need[i] {
                    continue;
                }
                let (o, t) = (&k.osc[i], &mut self.tones[i]);
                let y = &mut heard[i];
                match o.wave {
                    ToneWave::Over1 | ToneWave::Over2 => {}
                    ToneWave::White | ToneWave::Pink => {
                        for c in 0..if wide[i] { 2 } else { 1 } {
                            for v in &mut y[c][part.clone()] {
                                let x = self.rng.next();
                                *v = if o.wave == ToneWave::White { x } else {
                                    // Three slow averages together fall by 3 dB per octave.
                                    let p = &mut t.pink[c];
                                    p[0] = 0.997_65 * p[0] + x * 0.099_046;
                                    p[1] = 0.963 * p[1] + x * 0.296_516_4;
                                    p[2] = 0.57 * p[2] + x * 1.052_691_3;
                                    (p[0] + p[1] + p[2] + x * 0.1848) * 0.35
                                };
                            }
                        }
                        if !wide[i] {
                            y[1] = y[0];
                        }
                    }
                    _ => {
                        let mut push = [0.0f32; WIDE];
                        let back = fm[i][i];
                        let pushed = back > 0.0 || fm[i].iter().any(|f| *f > 0.0);
                        for j in (0..TONES).filter(|j| *j != i && fm[i][*j] > 0.0) {
                            for (p, b) in push[part.clone()].iter_mut().zip(&bent[j][part.clone()]) {
                                *p += b * fm[i][j];
                            }
                        }
                        waves(o, warp[i].as_ref(), pushed, &mut t.ph, &set[i], &push, back, &mut t.last, y, part.clone());
                    }
                }
                finish(o, t, &bent, y, if wide[i] { 2 } else { 1 }, part.clone(), rate, s.drive_character, wide[i]);
                let a = amp[i];
                for j in part.clone() {
                    let g = a[0] + (a[1] - a[0]) * (j + 1) as f32 * per;
                    y[0][j] *= g;
                    y[1][j] *= g;
                    bent[i][j] = (y[0][j] + y[1][j]) * 0.5;
                }
            }
            at += size;
        }

        // Where they go.
        let mut any = false;
        for i in (0..TONES).filter(|i| need[*i]) {
            let (o, a) = (&k.osc[i], amp[i]);
            if a[2] == 0.0 && a[3] == 0.0 {
                continue;
            }
            any |= wide[i] || o.pan != 0.0;
            let pan = [1.0 - o.pan.max(0.0), 1.0 + o.pan.min(0.0)];
            let past = 1.0 - o.dry;
            for (share, to) in [(past * (1.0 - o.to), 0), (past * o.to, 1), (o.dry, 2)] {
                if share <= 0.0 {
                    continue;
                }
                let out = if to < 2 { on[to] = true; &mut bus[to] } else { &mut *dry };
                for c in 0..2 {
                    for j in 0..m {
                        let g = a[2] + (a[3] - a[2]) * (j + 1) as f32 * per;
                        out[c][j] += heard[i][c][j] * g * share * pan[c];
                    }
                }
            }
        }
        any
    }
}

/// Picks the loop made for this wave, so that the loop itself asks no questions.
#[allow(clippy::too_many_arguments)]
fn waves(o: &ToneSettings, warp: Option<&Warp>, pushed: bool, ph: &mut [f32; MAX_COPIES], c: &Copies, push: &[f32; WIDE], back: f32,
    last: &mut [f32; 2], out: &mut Pair, at: std::ops::Range<usize>) {
    macro_rules! go {
        ($f:expr) => {
            match (c.n, pushed) {
                (1, false) => copies::<1, false>(ph, c, push, back, last, out, at, $f),
                (2..=4, false) => copies::<4, false>(ph, c, push, back, last, out, at, $f),
                (5..=8, false) => copies::<8, false>(ph, c, push, back, last, out, at, $f),
                (_, false) => copies::<16, false>(ph, c, push, back, last, out, at, $f),
                (1, true) => copies::<1, true>(ph, c, push, back, last, out, at, $f),
                (2..=4, true) => copies::<4, true>(ph, c, push, back, last, out, at, $f),
                (5..=8, true) => copies::<8, true>(ph, c, push, back, last, out, at, $f),
                (_, true) => copies::<16, true>(ph, c, push, back, last, out, at, $f),
            }
        };
    }
    if let Some(w) = warp {
        return go!(|t, d| w.read(t, d));
    }
    let pulse = o.pulse;
    match o.wave {
        ToneWave::Saw => go!(|t, d| 2.0 * t - 1.0 - step(t, d)),
        ToneWave::Square => go!(|t, d| (if t < pulse { 1.0 } else { -1.0 }) - (2.0 * pulse - 1.0) + step(t, d) - step(fract(t + 1.0 - pulse), d)),
        ToneWave::Triangle => go!(|t, _| plain(ToneWave::Triangle, t, 0.5)),
        ToneWave::Soft => go!(|t, _| plain(ToneWave::Soft, t, 0.5)),
        ToneWave::Half => go!(|t, _| plain(ToneWave::Half, t, 0.5)),
        ToneWave::Hump => go!(|t, _| plain(ToneWave::Hump, t, 0.5)),
        _ => go!(|t, _| sine(t)),
    }
}

/// What happens to one tone after its wave: ring modulation, folding, distortion and the low-fi knobs.
#[allow(clippy::too_many_arguments)]
fn finish(o: &ToneSettings, t: &mut ToneState, bent: &[[f32; WIDE]; TONES], y: &mut Pair, sides: usize, at: std::ops::Range<usize>, rate: f32, c: Character, wide: bool) {
    if o.ring > 0.0 {
        let with = &bent[o.ring_with as usize];
        for y in &mut y[..sides] {
            y[at.clone()].iter_mut().zip(&with[at.clone()]).for_each(|(v, w)| *v *= 1.0 - o.ring + o.ring * w * 1.4);
        }
    }
    if o.fold > 0.0 {
        let much = 0.25 * (1.0 + 7.0 * o.fold * o.fold);
        let ready = (o.fold * 5.0).min(1.0);
        for y in &mut y[..sides] {
            y[at.clone()].iter_mut().for_each(|v| *v += (sine(fract(*v * much)) - *v) * ready);
        }
    }
    if o.drive > 0.0 {
        for y in &mut y[..sides] {
            y[at.clone()].iter_mut().for_each(|v| *v = distort(c, *v, o.drive));
        }
    }
    if o.crush > 0.0 {
        // From 12 bits down to not quite one.
        let steps = 2f32.powf(11.0 * (1.0 - o.crush).powf(0.7));
        for y in &mut y[..sides] {
            y[at.clone()].iter_mut().for_each(|v| *v = (*v * steps).round() / steps);
        }
    }
    if o.hold > 0.0 {
        // From half the usual rate down to 500 Hz.
        let hz = 22_000.0 * (500.0f32 / 22_000.0).powf(o.hold);
        let far = hz / rate;
        let mut when = t.hold;
        for (c, y) in y[..sides].iter_mut().enumerate() {
            when = t.hold;
            for v in &mut y[at.clone()] {
                when += far;
                if when >= 1.0 {
                    when -= 1.0;
                    t.held[c] = *v;
                }
                *v = t.held[c];
            }
        }
        t.hold = when;
    }
    if o.soften > 0.0 {
        let g = 1.0 - (-TAU * 18_000.0 * (150.0f32 / 18_000.0).powf(o.soften) / rate).exp();
        for (y, z) in y[..sides].iter_mut().zip(&mut t.soft) {
            for v in &mut y[at.clone()] {
                *z += (*v - *z) * g;
                *v = *z;
            }
        }
    }
    if !wide {
        let [a, b] = y;
        b[at.clone()].copy_from_slice(&a[at]);
    }
}

/// The rhythm gate of one synth.
#[derive(Clone, Copy, Default)]
struct Gate {
    /// Steps since it began, and how open each side is.
    at: f64,
    secs: f32,
    open: [f32; 2],
}
impl Gate {
    fn run(&mut self, out: &mut [[f32; 2]], g: &GateSettings, steps: &[f32], ticks: f64, rate: f32) {
        let full = g.speed.ticks();
        let per = ticks / full;
        // Never so sudden that it clicks.
        let secs = (g.smooth as f64 * 0.5 / per / rate as f64).max(0.0015) as f32;
        let pace = 1.0 / (secs * rate);
        let late = g.swing as f64 * 0.5;
        let goal = |p: f64| {
            if p < 0.0 {
                return 1.0;
            }
            let pair = (p / 2.0).floor();
            let q = p - pair * 2.0;
            let (i, from) = if q < 1.0 + late { (0, 0.0) } else { (1, 1.0 + late) };
            let step = steps[(pair as usize * 2 + i) % steps.len()];
            if q - from < g.length as f64 { step } else { 0.0 }
        };
        for f in out {
            let ready = if self.secs < g.wait { 0.0 } else if g.fade > 0.0 { ((self.secs - g.wait) / g.fade).min(1.0) } else { 1.0 };
            for c in 0..2 {
                let to = goal(self.at - if c == 1 { g.side as f64 } else { 0.0 });
                self.open[c] += (to - self.open[c]).clamp(-pace, pace);
                f[c] *= 1.0 - g.depth * ready * (1.0 - self.open[c]);
            }
            self.at += per;
            self.secs += 1.0 / rate;
        }
    }
}

/// Notes that nobody uses any more. They are large, and every edit of a song makes a new player, so they go
/// round. Only threads that may wait come here, never the one that makes the sound.
static UNUSED: std::sync::Mutex<Vec<Vec<Note>>> = std::sync::Mutex::new(vec![]);
fn notes(n: usize) -> Vec<Note> {
    let mut all = UNUSED.lock().unwrap_or_else(|e| e.into_inner());
    let old = all.iter().position(|v| v.len() == n).map(|i| all.swap_remove(i));
    drop(all);
    let mut v = old.unwrap_or_else(|| (0..n as u32).map(Note::new).collect());
    // As good as new: everything else is set when a note begins.
    for (i, n) in v.iter_mut().enumerate() {
        (n.on, n.age, n.rng) = (false, 0, Note::seed(i as u32));
    }
    v
}
fn need(core: &Core) -> usize {
    (core.knobs.sound.voices.round() as usize).clamp(1, MAX_VOICES) + SPARE
}
impl Drop for Synth1 {
    fn drop(&mut self) {
        let mut all = UNUSED.lock().unwrap_or_else(|e| e.into_inner());
        if all.len() < 16 {
            all.push(std::mem::take(&mut self.notes));
        }
    }
}

/// One synth of the stack, with its own notes.
struct Synth1 {
    notes: Vec<Note>,
    queue: [(usize, Hit); QUEUE],
    queued: usize,
    held: [Held; HELD],
    holding: usize,
    born: u64,
    last: f32,
    // The step pattern, as in Bass.
    running: bool,
    step: usize,
    walk: usize,
    step_left: f64,
    tied: bool,
    lfo: [Wave1; LFOS],
    lfo_now: [f32; LFOS],
    gate: Gate,
    halve: [Halve; 2],
    dc: [f32; 2],
    /// Frames of silence still inside the last filter.
    tail: usize,
    fx: Vec<FxState>,
    rng: Rng,
}

impl Synth1 {
    fn new(core: &Core, rate: f32) -> Synth1 {
        let hit = Hit { key: 0, vel: 0.0, gate: 0.0, slide: false, feel: Feel::default() };
        Synth1 {
            notes: notes(need(core)),
            queue: [(0, hit); QUEUE],
            queued: 0,
            held: [Held { hit, left: 0.0 }; HELD],
            holding: 0,
            born: 0,
            last: f32::NAN,
            running: false,
            step: 0,
            walk: 0,
            step_left: 0.0,
            tied: false,
            lfo: Default::default(),
            lfo_now: [0.0; LFOS],
            gate: Gate::default(),
            halve: Default::default(),
            dc: [0.0; 2],
            tail: 0,
            fx: core.fx.iter().map(|s| FxState::new(s.id, s.effect.kind(), rate)).collect(),
            rng: Rng(0x5EED_CAFE),
        }
    }
    fn play(&mut self, hit: Hit, delay: usize) {
        if self.queued < QUEUE {
            self.queue[self.queued] = (delay, hit);
            self.queued += 1;
        }
    }
    fn let_go(&mut self, key: u8) {
        for h in self.held[..self.holding].iter_mut().filter(|h| h.hit.key == key && h.left.is_infinite()) {
            h.left = 0.0;
        }
        for n in self.notes.iter_mut().filter(|n| n.on && n.live && n.key == key) {
            n.left = 0.0;
        }
        for (_, h) in &mut self.queue[..self.queued] {
            if h.key == key && h.gate.is_infinite() {
                h.gate = 0.0;
            }
        }
    }
    fn let_go_all(&mut self) {
        self.held[..self.holding].iter_mut().for_each(|h| h.left = 0.0);
        self.notes.iter_mut().for_each(|n| n.left = 0.0);
        self.queued = 0;
    }
    fn silence(&mut self) {
        self.let_go_all();
        self.notes.iter_mut().filter(|n| n.on).for_each(|n| n.kill = 0.999);
    }
    fn sounding(&self) -> usize {
        self.notes.iter().filter(|n| n.on).count()
    }
    fn busy(&self) -> bool {
        self.holding > 0 || self.queued > 0 || self.tail > 0 || self.notes.iter().any(|n| n.on)
    }

    fn take(&mut self, hit: Hit, core: &Core, rate: f32) {
        if hit.slide {
            for n in self.notes.iter_mut().filter(|n| n.on && n.gate) {
                n.goal = hit.key as f32 + hit.feel.fine / 100.0;
                // `gate` was turned into frames by the caller.
                n.slide = (n.goal - n.pitch).abs() / (hit.gate as f32).max(1.0);
            }
            return;
        }
        let was = self.held[..self.holding].iter().any(|h| h.left > 1.0);
        let mut n = 0;
        for i in 0..self.holding {
            if self.held[i].hit.key != hit.key && self.held[i].left > 1.0 {
                self.held[n] = self.held[i];
                n += 1;
            }
        }
        if n == HELD {
            self.held.copy_within(1.., 0);
            n -= 1;
        }
        let s = &core.knobs.sound;
        let notes = core.line.mode == PlayMode::Notes;
        let left = hit.gate * if notes && hit.gate.is_finite() { s.length as f64 } else { 1.0 };
        self.held[n] = Held { hit, left };
        self.holding = n + 1;
        if notes {
            self.chord(hit.key as f32, hit, false, was, left, 0, core, rate);
        } else if !was || !self.running {
            (self.running, self.step, self.walk, self.step_left, self.tied) = (true, 0, 0, 0.0, false);
        }
    }

    /// Plays a key, with all that `chord` adds to it. `flow` says that it overlaps the one before.
    #[allow(clippy::too_many_arguments)]
    fn chord(&mut self, key: f32, hit: Hit, accent: bool, flow: bool, left: f64, lane: u8, core: &Core, rate: f32) {
        let s = &core.knobs.sound;
        let many = !core.chord.is_empty();
        let count = if many { core.chord.len() } else { 1 };
        let base = std::mem::replace(&mut self.last, key + hit.feel.fine / 100.0);
        for i in 0..count {
            let off = if many { core.chord[i] as f32 } else { 0.0 };
            let wait = (i as f32 * s.strum * rate) as usize;
            self.sound(key + off, base + off, hit, accent, flow, left, lane.wrapping_mul(MAX_CHORD as u8).wrapping_add(i as u8), wait, core, rate);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn sound(&mut self, key: f32, before: f32, hit: Hit, accent: bool, flow: bool, left: f64, lane: u8, wait: usize, core: &Core, rate: f32) {
        let s = &core.knobs.sound;
        let single = s.voicing != Voicing::Poly;
        let stepped = core.line.mode != PlayMode::Notes;
        let goal = key + hit.feel.fine / 100.0;
        // With one note at a time each place in the chord has one note, and slides in patterns work the same way.
        let old = (single || stepped && flow).then(|| {
            self.notes.iter().position(|n| n.on && n.kill >= 1.0 && n.lane == lane && (single || n.stepped && n.gate))
        });
        let old = old.flatten();
        let glide = |n: &mut Note, from: f32| {
            let far = (goal - from).abs();
            let secs = s.glide * (far / 12.0).powf(s.glide_by_distance);
            (n.pitch, n.goal) = (from, goal);
            if s.glide > 0.0 && far > 0.0 && before.is_finite() && (flow || s.glide_always) {
                n.slide = far / (secs * rate).max(1.0);
            } else {
                n.pitch = goal;
            }
        };
        // A pattern's slide always takes a moment, or it would not be one.
        let at_least = |n: &mut Note, from: f32| {
            glide(n, from);
            if stepped && flow && n.pitch == n.goal && from != goal {
                n.pitch = from;
                n.slide = (goal - from).abs() / (0.06 * rate);
            }
        };
        self.born += 1;
        if self.born == 1 || !self.notes.iter().any(|n| n.on) {
            if !core.gate.free {
                self.gate = Gate { open: [core.gate_steps[0], 1.0], ..Gate::default() };
            }
        }
        let common = |n: &mut Note, born: u64| {
            if hit.feel.sweep != 0.0 || !flow {
                n.swept = 0.0;
            }
            (n.key, n.lane, n.stepped, n.live, n.left, n.age) = (hit.key, lane, stepped, hit.gate.is_infinite() && !stepped, left, born);
            (n.accent, n.feel, n.bent) = (accent, hit.feel, 0.0);
            n.span = if left.is_finite() { left } else { 4.0 * STEP as f64 };
        };
        if let Some(i) = old {
            let n = &mut self.notes[i];
            let from = n.pitch;
            at_least(n, from);
            common(n, self.born);
            if !(flow && n.gate && (s.voicing != Voicing::Mono || stepped)) {
                n.vel = hit.vel;
                n.begin(core);
            }
            return;
        }
        // The oldest gives way, first of all one that is already let go.
        let most = (s.voices.round() as usize).clamp(1, self.notes.len() - SPARE);
        while self.notes.iter().filter(|n| n.on && n.kill >= 1.0).count() >= most {
            let old = self.notes.iter_mut().filter(|n| n.on && n.kill >= 1.0).min_by_key(|n| (n.gate, n.age));
            old.map(|n| n.kill = 0.999);
        }
        let i = self.notes.iter().position(|n| !n.on).or_else(|| (0..self.notes.len()).min_by_key(|i| self.notes[*i].age)).unwrap_or(0);
        let side = if self.born % 2 == 0 { 1.0 } else { -1.0 };
        let n = &mut self.notes[i];
        n.on = false;
        common(n, self.born);
        (n.vel, n.side, n.wait) = (hit.vel, side, wait);
        at_least(n, if before.is_finite() { before } else { goal });
        n.begin(core);
    }

    /// Plays the next step of the pattern, or the next note of the arpeggio. Returns its length in ticks.
    fn next_step(&mut self, core: &Core, rate: f32) -> f64 {
        let l = &core.line;
        let top = self.held[self.holding - 1].hit;
        let arp = l.mode == PlayMode::Arp;
        let pick = l.pick && !arp;
        let slot = if pick { (top.key as usize).saturating_sub(36).min(PATTERNS - 1) } else { core.slot() };
        let riff = core.riff(slot.min(PATTERNS - 1));
        let st = riff.map_or(crate::bass::Step::default(), |r| r.steps[self.step % r.steps.len()]);
        let full = l.speed.ticks();
        let late = l.swing as f64 * full * 0.5;
        let long = if self.step % 2 == 0 { full + late } else { full - late };
        self.step += 1;
        if st.rest {
            self.tied = false;
            self.end_steps();
            return long;
        }
        let flow = std::mem::replace(&mut self.tied, st.slide);
        if !flow {
            self.end_steps();
        }
        let left = if st.slide { long + 1e-3 } else { full * (st.length * core.knobs.sound.length) as f64 };
        let feel = |h: &Hit| Feel { sweep: st.sweep, bend: st.bend, ..h.feel };
        if arp || pick {
            let key = if arp { self.arp_key(core) as f32 } else { 60.0 + st.pitch as f32 };
            let hit = Hit { vel: top.vel * st.loud, feel: feel(&top), ..top };
            self.chord(key, hit, st.accent, flow, left, 0, core, rate);
        } else {
            for i in 0..self.holding {
                let h = self.held[i].hit;
                let hit = Hit { vel: h.vel * st.loud, feel: feel(&h), ..h };
                self.last = f32::NAN;
                self.chord(h.key as f32 + st.pitch as f32, hit, st.accent, flow, left, i as u8, core, rate);
            }
        }
        long
    }
    fn end_steps(&mut self) {
        self.notes.iter_mut().filter(|n| n.on && n.stepped).for_each(|n| n.left = 0.0);
    }
    fn arp_key(&mut self, core: &Core) -> i32 {
        let mut keys = [0u8; HELD];
        let n = self.holding;
        for (k, h) in keys.iter_mut().zip(&self.held[..n]) {
            *k = h.hit.key;
        }
        if core.line.order != crate::bass::ArpOrder::Played {
            keys[..n].sort_unstable();
        }
        let all = n * (core.line.octaves.round() as usize).clamp(1, 4);
        let i = arp_place(core.line.order, self.walk, all, &mut self.rng);
        self.walk += 1;
        keys[i % n] as i32 + 12 * (i / n) as i32
    }

    /// Fills `out` with the next stretch, effects and all.
    fn render(&mut self, out: &mut [[f32; 2]], core: &Core, play: &Beat, scene: &Scene) {
        let total = out.len();
        let ticks = play.ticks.max(1e-9);
        let own = core.line.own_tempo >= 40.0;
        let step_ticks = if own { core.line.own_tempo as f64 * PPQ as f64 / 60.0 / play.rate as f64 } else { ticks };
        let pulls = Pulls::new(core);
        let single = core.knobs.sound.voicing != Voicing::Poly;
        let notes = core.line.mode == PlayMode::Notes;
        let mut at = 0;
        while at < total {
            if !self.busy() {
                // The free wobbles and the free gate go on in silence.
                for (w, l) in self.lfo.iter_mut().zip(&core.motion.lfo).filter(|x| x.1.free) {
                    w.step(l, (total - at) as f32 / play.rate, ticks * (total - at) as f64, 0.0, &mut self.rng);
                }
                self.gate.at += ticks * (total - at) as f64 / core.gate.speed.ticks();
                break;
            }
            while self.queued > 0 && self.queue[0].0 <= at {
                let mut h = self.queue[0].1;
                self.queue.copy_within(1..self.queued, 0);
                self.queued -= 1;
                if h.slide {
                    h.gate /= ticks;
                }
                self.take(h, core, play.rate);
            }
            // Keys that ended. With one note at a time the one before comes back if it is still held.
            let before = self.holding;
            let mut keep = 0;
            for i in 0..self.holding {
                if self.held[i].left > 1e-6 {
                    self.held[keep] = self.held[i];
                    keep += 1;
                }
            }
            if keep < before {
                let last = self.held[before - 1].hit.key;
                let top_ended = keep == 0 || self.held[keep - 1].hit.key != last;
                self.holding = keep;
                if keep == 0 && !notes {
                    self.running = false;
                    self.end_steps();
                }
                if notes && single && keep > 0 && top_ended {
                    let h = self.held[keep - 1];
                    self.back(h, core, play.rate);
                }
            }
            if notes {
                self.running = false;
            }
            for n in self.notes.iter_mut().filter(|n| n.on && n.wait == 0) {
                if n.left <= 1e-6 && n.gate {
                    n.gate = false;
                }
            }
            if self.running && self.step_left <= 1e-6 {
                self.step_left += self.next_step(core, play.rate);
            }
            // Up to the next thing that happens, so that everything is on time to the frame.
            let mut seg = SLICE.min(total - at);
            if self.queued > 0 {
                seg = seg.min(self.queue[0].0 - at);
            }
            let frames = |left: f64, per: f64| (left / per).ceil().clamp(1.0, 1e6) as usize;
            for h in &self.held[..self.holding] {
                seg = seg.min(frames(h.left, ticks));
            }
            if self.running {
                seg = seg.min(frames(self.step_left, step_ticks));
            }
            for n in self.notes.iter().filter(|n| n.on) {
                if n.wait > 0 {
                    seg = seg.min(n.wait);
                } else if n.gate {
                    seg = seg.min(frames(n.left, if n.stepped { step_ticks } else { ticks }));
                }
            }
            let far = seg as f64 * ticks;
            self.held[..self.holding].iter_mut().for_each(|h| h.left -= far);
            if self.running {
                self.step_left -= seg as f64 * step_ticks;
            }
            for (i, (w, l)) in self.lfo.iter_mut().zip(&core.motion.lfo).enumerate().filter(|x| x.1.1.free) {
                self.lfo_now[i] = w.step(l, seg as f32 / play.rate, far, f32::INFINITY, &mut self.rng);
            }
            let mut sum = [[0.0f32; WIDE]; 2];
            let around = Around { core, pulls: &pulls, play, lfo: &self.lfo_now };
            let mut any = false;
            for n in self.notes.iter_mut().filter(|n| n.on) {
                if n.wait > 0 {
                    n.wait -= seg;
                    continue;
                }
                n.left -= seg as f64 * if n.stepped { step_ticks } else { ticks };
                n.stretch(&mut sum, seg, &around);
                any = true;
            }
            self.tail = if any { 64 } else { self.tail.saturating_sub(seg) };
            let slow = 1.0 - (-TAU * 5.0 / play.rate).exp();
            for c in 0..2 {
                for (i, o) in out[at..at + seg].iter_mut().enumerate() {
                    let v = self.halve[c].run(sum[c][i * 2], sum[c][i * 2 + 1]);
                    self.dc[c] += (v - self.dc[c]) * slow;
                    o[c] = v - self.dc[c];
                }
            }
            if !any && self.tail == 0 {
                (self.halve, self.dc) = Default::default();
            }
            if core.gate.on || core.gate.free {
                let g = if pulls.after { self.turned_gate(core) } else { core.gate };
                if g.on {
                    self.gate.run(&mut out[at..at + seg], &g, &core.gate_steps, step_ticks, play.rate);
                } else {
                    self.gate.at += seg as f64 * step_ticks / g.speed.ticks();
                }
            }
            at += seg;
        }
        for q in &mut self.queue[..self.queued] {
            q.0 = q.0.saturating_sub(total);
        }
        self.effects(out, core, pulls.after, scene);
    }
    /// Goes back to a note that is still held under the one that ended.
    fn back(&mut self, h: Held, core: &Core, rate: f32) {
        let hit = h.hit;
        let from = self.last;
        self.last = hit.key as f32 + hit.feel.fine / 100.0;
        let s = &core.knobs.sound;
        for n in self.notes.iter_mut().filter(|n| n.on && n.gate && n.kill >= 1.0) {
            let goal = n.goal + self.last - from;
            let far = (goal - n.pitch).abs();
            (n.goal, n.key, n.left, n.live) = (goal, hit.key, h.left, hit.gate.is_infinite());
            if s.glide > 0.0 && far > 0.0 {
                n.slide = far / (s.glide * (far / 12.0).powf(s.glide_by_distance) * rate).max(1.0);
            } else {
                n.pitch = goal;
            }
        }
    }

    /// How far each source is for what works on all notes together: the newest note counts.
    fn newest(&self, core: &Core) -> [f32; SOURCES] {
        let mut now = self.notes.iter().filter(|n| n.on && n.wait == 0).max_by_key(|n| n.age).map_or([0.0; SOURCES], |n| n.now);
        let m = &core.motion;
        now[Source::Always as usize] = 1.0;
        now[Source::Macro1 as usize..][..m.macros.len()].copy_from_slice(&m.macros);
        now[Source::PadX as usize] = m.pad[0];
        now[Source::PadY as usize] = m.pad[1];
        for i in (0..LFOS).filter(|i| m.lfo[*i].free) {
            now[Source::Lfo1 as usize + i] = self.lfo_now[i];
        }
        now
    }
    fn turned_gate(&self, core: &Core) -> GateSettings {
        let now = self.newest(core);
        let mut g = core.gate;
        for l in &core.motion.links {
            let by = now[l.from as usize] * now[l.by as usize] * l.amount;
            if let Some(k) = l.to.strip_prefix("gate.")
                && by != 0.0
                && let Some(i) = GateSettings::NAMES.iter().position(|n| *n == k)
                && let Some((v, r)) = g.nth(i)
            {
                *v = r.real(r.height(*v) + by).clamp(r.lo, r.hi);
            }
        }
        g
    }
    fn effects(&mut self, out: &mut [[f32; 2]], core: &Core, linked: bool, scene: &Scene) {
        let any = self.busy() || self.fx.iter().any(FxState::rings);
        if !any {
            return;
        }
        let now = if linked { self.newest(core) } else { [0.0; SOURCES] };
        chain(out, &core.fx, &mut self.fx, linked.then_some((&core.motion.links, &now)), scene);
    }
}

/// Runs the effects of an instrument, turned by its links as far as `now` says.
pub(super) fn chain(out: &mut [[f32; 2]], fx: &[Slot], states: &mut [FxState], links: Option<(&Vec<Link>, &[f32; SOURCES])>, scene: &Scene) {
    for (slot, state) in fx.iter().zip(states) {
        if !slot.on || slot.id != state.id || slot.effect.kind() != state.kind {
            continue;
        }
        let mut turned = None;
        for (l, now) in links.iter().flat_map(|(l, now)| l.iter().map(move |l| (l, now))) {
            let by = now[l.from as usize] * now[l.by as usize] * l.amount;
            if by != 0.0
                && let Some((id, k)) = crate::auto::in_slot(&l.to)
                && id == slot.id
                && let Some((v, r)) = turned.get_or_insert_with(|| slot.effect.clone()).knob(k)
            {
                *v = r.real(r.height(*v) + by).clamp(r.lo, r.hi);
            }
        }
        state.run(out, turned.as_ref().unwrap_or(&slot.effect), scene);
    }
}

/// Plays a whole stack.
pub struct SuperPlayer {
    first: Synth1,
    more: Vec<Synth1>,
}
impl SuperPlayer {
    pub fn new(s: &SuperSynth, rate: f32) -> SuperPlayer {
        SuperPlayer { first: Synth1::new(&s.core, rate), more: s.stack.iter().map(|l| Synth1::new(&l.core, rate)).collect() }
    }
    /// Goes on where the player before it was, after an edit. Its own state goes to the old one.
    pub fn go_on(&mut self, old: &mut SuperPlayer) {
        let more = self.more.iter_mut().zip(&mut old.more);
        for (new, old) in std::iter::once((&mut self.first, &mut old.first)).chain(more) {
            if new.notes.len() == old.notes.len() {
                std::mem::swap(new, old);
                std::mem::swap(&mut new.fx, &mut old.fx);
            }
            for n in &mut new.fx {
                if let Some(o) = old.fx.iter_mut().find(|o| o.id == n.id && o.kind == n.kind) {
                    std::mem::swap(n, o);
                }
            }
        }
    }
    fn all(&mut self) -> impl Iterator<Item = &mut Synth1> {
        std::iter::once(&mut self.first).chain(&mut self.more)
    }
    /// Plays or bends a note, `delay` frames into the next stretch.
    pub fn play(&mut self, hit: Hit, delay: usize, s: &SuperSynth) {
        self.first.play(hit, delay);
        for (p, l) in self.more.iter_mut().zip(&s.stack) {
            let l = &l.set;
            let key = hit.key as f32;
            if l.on && key >= l.low.round() && key <= l.high.round() && (hit.slide || hit.vel >= l.soft && hit.vel <= l.hard) {
                p.play(hit, delay);
            }
        }
    }
    pub fn let_go(&mut self, key: u8) {
        self.all().for_each(|p| p.let_go(key));
    }
    pub fn let_go_all(&mut self) {
        self.all().for_each(Synth1::let_go_all);
    }
    /// Fades out at once.
    pub fn silence(&mut self) {
        for p in self.all() {
            p.silence();
            p.fx.iter_mut().for_each(FxState::clear);
        }
    }
    /// The number of notes that sound.
    pub fn sounding(&self) -> usize {
        self.first.sounding() + self.more.iter().map(Synth1::sounding).sum::<usize>()
    }
    pub fn busy(&self) -> bool {
        std::iter::once(&self.first).chain(&self.more).any(|p| p.busy() || p.fx.iter().any(FxState::rings))
    }
    /// Fills `out`, which is silent, with the next stretch.
    pub fn render(&mut self, out: &mut [[f32; 2]], s: &SuperSynth, play: &Beat, scene: &Scene) {
        self.first.render(out, &s.core, play, scene);
        for (p, l) in self.more.iter_mut().zip(&s.stack) {
            let mut one = [[0.0f32; 2]; crate::plugins::BLOCK];
            let one = &mut one[..out.len()];
            p.render(one, &l.core, &Beat { pitch: play.pitch + l.set.shift, ..*play }, scene);
            let g = if l.set.on && l.set.volume > SILENT { db(l.set.volume) } else { 0.0 };
            let side = [g * (1.0 - l.set.pan.max(0.0)), g * (1.0 + l.set.pan.min(0.0))];
            for (o, v) in out.iter_mut().zip(one) {
                o[0] += v[0] * side[0];
                o[1] += v[1] * side[1];
            }
        }
    }
}

/// The three peaks of a mouth, in Hz: A, E, I, O and U, and all between them.
fn vowel(v: f32) -> [f32; 3] {
    const TOPS: [[f32; 3]; 5] = [[730.0, 1090.0, 2440.0], [530.0, 1840.0, 2480.0], [280.0, 2250.0, 3000.0], [520.0, 850.0, 2410.0], [310.0, 870.0, 2240.0]];
    let at = v * 4.0;
    let i = (at as usize).min(3);
    std::array::from_fn(|n| TOPS[i][n] * (TOPS[i + 1][n] / TOPS[i][n]).powf(at - i as f32))
}

/// The wave of a tone at a place from 0 to 1, for drawing.
pub fn look(c: &Core, tone: usize, t: f32) -> f32 {
    let s = &c.knobs.osc[tone];
    if let ToneWave::Over1 | ToneWave::Over2 = s.wave {
        let set = (s.wave == ToneWave::Over2) as usize;
        let (all, o) = (&c.frames[set], &c.knobs.over[set]);
        let at = o.place * (all.len() - 1) as f32;
        let (a, b) = (&all[at as usize], &all[(at as usize + 1).min(all.len() - 1)]);
        let amp = |k: usize| {
            let of = |f: &crate::overtones::Frame| f.amps.get(k).copied().unwrap_or(0.0);
            of(a) + (of(b) - of(a)) * at.fract()
        };
        let count = (o.count as usize).min(48);
        let (mut y, mut power) = (0.0, 1e-9);
        for k in 0..count {
            y += amp(k) * sine(fract(t * (k + 1) as f32));
            power += amp(k) * amp(k);
        }
        return (y / power.sqrt() * 0.55).clamp(-1.0, 1.0);
    }
    if matches!(s.wave, ToneWave::White | ToneWave::Pink) {
        return ((t * 91.7).sin() * 43758.547).fract() * 0.8;
    }
    let y = Warp::new(s).read(t, 0.004);
    let y = if s.fold > 0.0 { y + (sine(fract(y * 0.25 * (1.0 + 7.0 * s.fold * s.fold))) - y) * (s.fold * 5.0).min(1.0) } else { y };
    y * if s.invert { -1.0 } else { 1.0 }
}

/// How many places across the picture of the overtones there are, from 40 Hz to 16 kHz.
pub const SEEN: usize = 480;
/// The frequency at such a place, from 0 to 1.
pub fn seen_hz(t: f32) -> f32 {
    40.0 * 400f32.powf(t)
}
/// What a note is made of, for drawing: how strong it is at each place in dB, before and after the filters, 0 being the
/// strongest before them, and a few turns of its wave. It is a real note, without effects and patterns.
#[derive(Clone)]
pub struct Sketch {
    pub before: Vec<f32>,
    pub after: Vec<f32>,
    pub wave: Vec<f32>,
    /// How far into the note this was, in seconds.
    pub at: f32,
}
pub fn sketch(c: &Core) -> Sketch {
    const RATE: f32 = 44100.0;
    const N: usize = 8192;
    let mut c = c.clone();
    (c.fx, c.chord) = (vec![], vec![]);
    (c.line.mode, c.gate.on, c.knobs.sound.glide) = (crate::bass::PlayMode::Notes, false, 0.0);
    // Slow notes are looked at a little later, when there is something to see.
    let skip = (RATE * (c.knobs.sound.attack * 0.7).clamp(0.02, 0.4)) as usize;
    let note = |c: &Core| {
        let s = SuperSynth { core: c.clone(), ..SuperSynth::default() };
        let mut p = SuperPlayer::new(&s, RATE);
        let ticks = 120.0 * PPQ as f64 / 60.0 / RATE as f64;
        p.play(Hit { key: 45, vel: 0.8, gate: 1e9, slide: false, feel: Feel::default() }, 0, &s);
        let mut x = vec![[0.0f32; 2]; skip + N];
        for x in x.chunks_mut(64) {
            p.render(x, &s, &Beat { rate: RATE, ticks, pitch: 0.0 }, &Scene { rate: RATE, bpm: 120.0, pos: None, ticks, key: &[] });
        }
        x.iter().skip(skip).map(|f| (f[0] + f[1]) * 0.5).collect::<Vec<f32>>()
    };
    let turns: Vec<_> = (0..N / 2).map(|k| (-TAU * k as f32 / N as f32).sin_cos()).collect();
    let strong = |x: &[f32]| {
        let mut re: Vec<f32> = x.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (TAU * i as f32 / N as f32).cos())).collect();
        let mut im = vec![0.0; N];
        crate::listen::fft(&mut re, &mut im, &turns);
        let power: Vec<f32> = (0..N / 2).map(|k| re[k] * re[k] + im[k] * im[k]).collect();
        let bin = |t: f32| seen_hz(t) * N as f32 / RATE;
        (0..SEEN).map(|i| {
            let (a, b) = (bin(i as f32 / SEEN as f32), bin((i + 1) as f32 / SEEN as f32));
            // Down low several places share one step of the measurement: between two steps goes a straight line.
            if b - a < 1.0 {
                let (k, part) = (a as usize, a.fract());
                let of = |k: usize| 10.0 * power[k].max(1e-12).log10();
                return of(k) + (of(k + 1) - of(k)) * part;
            }
            let (from, to) = (a.round() as usize, (b.round() as usize).max(a.round() as usize + 1).min(N / 2));
            10.0 * power[from.min(to - 1)..to].iter().fold(1e-12f32, |m, v| m.max(*v)).log10()
        }).collect::<Vec<f32>>()
    };
    let after = note(&c);
    let after_db = strong(&after);
    c.knobs.filter.iter_mut().for_each(|f| f.on = false);
    let before_db = strong(&note(&c));
    let top = before_db.iter().fold(-100.0f32, |m, v| m.max(*v));
    let to = |x: Vec<f32>| x.into_iter().map(|v| (v - top).max(-120.0)).collect();
    // From where the wave goes up through the middle.
    let from = (1..2000).find(|i| after[i - 1] <= 0.0 && after[*i] > 0.0).unwrap_or(0);
    let wave = after[from..from + (RATE / 110.0 * 4.0) as usize].to_vec();
    Sketch { before: to(before_db), after: to(after_db), wave, at: (skip + N / 2) as f32 / RATE }
}
/// About how much a filter lets through at a frequency, as a factor, `at` seconds into a note. For drawing.
pub fn passes(s: &FilterSettings, brightness: f32, at: f32, hz: f32) -> f32 {
    let open = if at < s.attack { at / s.attack.max(1e-3) } else { s.sustain + (1.0 - s.sustain) * (-4.0 * (at - s.attack) / s.decay.max(1e-3)).exp() };
    let cut = (s.cutoff * 2f32.powf(brightness + s.env * open)).clamp(20.0, 20000.0);
    const R2: f32 = std::f32::consts::SQRT_2;
    let ring = 0.03f32.powf(s.resonance);
    // The three outputs of one stage of the second order.
    let one = |cut: f32, k: f32| {
        let x = hz / cut;
        let d = (1.0 - x * x).hypot(k * x).max(1e-4);
        (1.0 / d, x * x / d, x / d, (1.0 - x * x).abs() / d)
    };
    match s.kind {
        FilterKind::Low12 => one(cut, R2 * ring).0,
        FilterKind::Low24 | FilterKind::Acid => one(cut, 1.848).0 * one(cut, 0.765 * ring).0,
        FilterKind::Low36 => one(cut, 1.932).0 * one(cut, R2).0 * one(cut, 0.518 * ring).0,
        FilterKind::High12 => one(cut, R2 * ring).1,
        FilterKind::High24 => one(cut, 1.848).1 * one(cut, 0.765 * ring).1,
        FilterKind::Band12 => one(cut, R2 * ring).2,
        FilterKind::Band24 => one(cut, R2 * ring).2.powi(2),
        FilterKind::Notch => one(cut, R2 * ring).3,
        FilterKind::Notches => {
            let half = 2f32.powf(s.gap * 0.5);
            one(cut / half, R2 * ring).3 * one(cut * half, R2 * ring).3
        }
        FilterKind::Peak => 1.0 + one(cut, 0.45).2 * 0.45 * (db(24.0 * s.resonance) - 1.0),
        FilterKind::Vowel => {
            let to = vowel(s.vowel);
            0.06 + (0..3).map(|i| one(to[i] * cut / 2000.0, 0.35 * 0.12f32.powf(s.resonance)).2 * [1.6, 1.1, 0.7][i]).sum::<f32>() * 0.5
        }
        FilterKind::Comb => {
            let (feed, a) = (s.resonance * 0.985, TAU * hz / cut);
            (1.0 - feed * 0.6) / (1.0 - feed * a.cos()).hypot(feed * a.sin()).max(1e-3)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bass::{ArpOrder, Riff};
    use crate::motion::{Link, Shape};
    use crate::overtones::Frame;
    use crate::sounds::Settings;

    const RATE: f32 = 48000.0;
    const TICKS: f64 = 0.004;
    const STEPS: f64 = STEP as f64 / TICKS;

    fn hit(key: u8, secs: f64) -> Hit {
        Hit { key, vel: 1.0, gate: secs * RATE as f64 * TICKS, slide: false, feel: Feel::default() }
    }
    fn both(s: &SuperSynth, notes: &[(f64, Hit)], secs: f64) -> Vec<[f32; 2]> {
        let n = (secs * RATE as f64) as usize;
        let mut out = vec![[0.0; 2]; n];
        let mut p = SuperPlayer::new(s, RATE);
        let scene = Scene { rate: RATE, bpm: 120.0, pos: None, ticks: TICKS, key: &[] };
        for at in (0..n).step_by(64) {
            let end = (at + 64).min(n);
            for (t, h) in notes {
                let f = (t * RATE as f64).round() as usize;
                if (at..end).contains(&f) {
                    p.play(*h, f - at, s);
                }
            }
            p.render(&mut out[at..end], s, &Beat { rate: RATE, ticks: TICKS, pitch: 0.0 }, &scene);
        }
        out
    }
    fn mono(s: &SuperSynth, notes: &[(f64, Hit)], secs: f64) -> Vec<f32> {
        both(s, notes, secs).iter().map(|f| f[0]).collect()
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }
    fn to_db(x: f32) -> f32 {
        20.0 * x.max(1e-9).log10()
    }
    fn at_hz(x: &[f32], hz: f64) -> f32 {
        let n = x.len() as f64;
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
            let a = std::f64::consts::TAU * hz * i as f64 / RATE as f64;
            re += *v as f64 * w * a.cos();
            im += *v as f64 * w * a.sin();
        }
        ((re * re + im * im).sqrt() * 4.0 / n) as f32
    }
    fn pitch(x: &[f32], guess: f64) -> f64 {
        let (mut best, mut wide) = (guess, 40.0);
        while wide > 0.02 {
            let c = (-10..=10).map(|i| best * 2f64.powf(i as f64 * wide / 10.0 / 1200.0));
            best = c.max_by(|a, b| at_hz(x, *a).total_cmp(&at_hz(x, *b))).unwrap();
            wide /= 4.0;
        }
        best
    }
    fn cents(a: f64, b: f64) -> f64 {
        1200.0 * (a / b).log2()
    }
    fn hz(key: f32) -> f64 {
        key_hz(key) as f64
    }
    /// One tone and no filter.
    fn bare(f: impl Fn(&mut Core)) -> SuperSynth {
        let mut s = SuperSynth::default();
        s.core.knobs.filter[0].on = false;
        s.core.knobs.sound.attack = 0.001;
        f(&mut s.core);
        s
    }

    #[test]
    fn it_is_in_tune_and_the_sine_is_a_sine() {
        for i in 0..4096 {
            let t = i as f32 / 4096.0;
            assert!((sine(t) - (t as f64 * std::f64::consts::TAU).sin() as f32).abs() < 1e-6);
            assert!((exp(-t * 20.0) / (-t * 20.0).exp() - 1.0).abs() < 2e-4);
        }
        let waves = [ToneWave::Sine, ToneWave::Triangle, ToneWave::Saw, ToneWave::Square, ToneWave::Soft, ToneWave::Half, ToneWave::Hump, ToneWave::Over1];
        for key in [36u8, 60, 84] {
            for w in waves {
                let s = bare(|c| c.knobs.osc[0].wave = w);
                let x = mono(&s, &[(0.0, hit(key, 3.0))], 1.5);
                let off = cents(pitch(&x[24000..], hz(key as f32)), hz(key as f32));
                assert!(off.abs() < 0.5, "{w:?} {key}: {off} cents");
            }
        }
        // Every pitch knob at once.
        let s = bare(|c| {
            let o = &mut c.knobs.osc[0];
            (o.wave, o.octave, o.semi, o.fine, o.ratio, o.shift) = (ToneWave::Sine, 1.0, -5.0, 25.0, 1.5, 10.0);
        });
        let want = hz(60.0 + 12.0 - 5.0 + 0.25) * 1.5 + 10.0;
        assert!(cents(pitch(&mono(&s, &[(0.0, hit(60, 3.0))], 1.5)[24000..], want), want).abs() < 0.5);
        let s = bare(|c| (c.knobs.osc[0].wave, c.knobs.osc[0].fixed, c.knobs.osc[0].hz) = (ToneWave::Sine, true, 333.0));
        assert!(cents(pitch(&mono(&s, &[(0.0, hit(80, 3.0))], 1.5)[24000..], 333.0), 333.0).abs() < 0.5);
    }

    #[test]
    fn waves_do_not_fold_back() {
        // What is not a multiple of the note, on a high key where it would show.
        for (name, set) in [
            ("saw", Box::new(|_: &mut ToneSettings| {}) as Box<dyn Fn(&mut ToneSettings)>),
            ("square", Box::new(|o| (o.wave, o.pulse) = (ToneWave::Square, 0.3))),
            ("sync", Box::new(|o| o.sync = 2.7)),
            ("sync square", Box::new(|o| (o.wave, o.sync) = (ToneWave::Square, 3.3))),
            ("lean", Box::new(|o| (o.wave, o.lean) = (ToneWave::Sine, 0.5))),
            ("overtones", Box::new(|o| o.wave = ToneWave::Over1)),
        ] {
            let s = bare(|c| set(&mut c.knobs.osc[0]));
            let x = mono(&s, &[(0.0, hit(86, 3.0))], 1.0);
            let x = &x[14400..];
            let f = hz(86.0);
            let whole = rms(x);
            let own: f32 = (1..=((23000.0 / f) as usize)).map(|k| at_hz(x, f * k as f64).powi(2) / 2.0).sum::<f32>().sqrt();
            // Halfway between the overtones, where only what folded back can be.
            let between = (1..14).map(|k| at_hz(x, f * (k as f64 + 0.37))).fold(0.0, f32::max);
            println!("{name}: whole {:.1} own {:.1} between {:.1}", to_db(whole), to_db(own), to_db(between / whole));
            assert!((to_db(own) - to_db(whole)).abs() < 0.3, "{name}");
            assert!(to_db(between / whole) < -50.0, "{name}: {}", to_db(between / whole));
        }
    }

    #[test]
    fn the_cutoff_is_where_the_knob_says() {
        for c in Character::ALL {
            for kind in [FilterKind::Low12, FilterKind::Low24, FilterKind::Low36, FilterKind::Acid, FilterKind::High12, FilterKind::High24] {
                let f = hz(48.0) * 6.0;
                let run = |cut: Option<f64>| {
                    let mut s = bare(|k| {
                        (k.knobs.osc[0].level, k.knobs.filter[0].on) = (-40.0, cut.is_some());
                        let g = &mut k.knobs.filter[0];
                        (g.kind, g.cutoff, g.resonance) = (kind, cut.unwrap_or(1000.0) as f32, 0.0);
                    });
                    s.core.knobs.sound.filter_character = *c;
                    to_db(at_hz(&mono(&s, &[(0.0, hit(48, 3.0))], 1.2)[24000..], f))
                };
                // The characters differ a little in loudness, so against the same filter far away.
                let high = matches!(kind, FilterKind::High12 | FilterKind::High24);
                let open = run(Some(if high { 20.0 } else { 20000.0 }));
                let (a, b) = (run(Some(f * 0.98)) - open, run(Some(f * 1.02)) - open);
                let (lo, hi) = if high { (b, a) } else { (a, b) };
                assert!(lo < -3.0 && hi > -3.02, "{c:?} {kind:?}: {lo} {hi}");
                if *c == Character::Clean {
                    assert!((open - run(None)).abs() < 0.15, "{kind:?}: open is open");
                }
            }
        }
    }

    #[test]
    fn levels_and_envelopes_are_exact() {
        let sine = |f: &dyn Fn(&mut Core)| {
            let mut s = bare(|c| c.knobs.osc[0].wave = ToneWave::Sine);
            f(&mut s.core);
            s
        };
        let loud = |s: &SuperSynth| to_db(rms(&mono(s, &[(0.0, hit(69, 3.0))], 1.0)[24000..]));
        let base = loud(&sine(&|_| {}));
        for db in [-20.0f32, -6.0, 6.0] {
            for which in 0..3 {
                let s = sine(&|c| match which {
                    0 => c.knobs.osc[0].level = db,
                    1 => c.knobs.sound.level = db,
                    _ => (c.knobs.filter[0].on, c.knobs.filter[0].cutoff, c.knobs.filter[0].level) = (true, 20000.0, db),
                });
                assert!((loud(&s) - base - db).abs() < 0.05, "{which} {db}");
            }
        }
        // The overtones of a saw are as loud as a saw.
        let saw = loud(&bare(|_| {}));
        assert!((loud(&bare(|c| c.knobs.osc[0].wave = ToneWave::Over1)) - saw).abs() < 0.3);
        for secs in [0.02f32, 0.2, 1.0] {
            let full = LOUD;
            let end = |x: &[f32]| x.iter().rposition(|v| v.abs() > full * 0.001).unwrap() as f32 / RATE;
            let s = sine(&|c| c.knobs.sound.attack = secs);
            let x = mono(&s, &[(0.0, hit(108, 3.0))], 1.5);
            let to = x.iter().position(|v| v.abs() > full * 0.99).unwrap() as f32 / RATE;
            assert!((to - secs * 0.99).abs() < (secs * 0.02).max(0.001), "attack {secs}: {to}");
            let s = sine(&|c| (c.knobs.sound.decay, c.knobs.sound.sustain) = (secs, 0.0));
            let d = end(&mono(&s, &[(0.0, hit(108, 3.0))], 1.5));
            assert!((d - secs).abs() < (secs * 0.03).max(0.002), "decay {secs}: {d}");
            let s = sine(&|c| c.knobs.sound.release = secs);
            let d = end(&mono(&s, &[(0.0, hit(108, 0.3))], 1.5)) - 0.3;
            assert!((d - secs).abs() < (secs * 0.03).max(0.002), "release {secs}: {d}");
        }
    }

    #[test]
    fn tones_bend_each_other_whichever_comes_first() {
        // The strength of the overtones of FM is known exactly: Bessel functions.
        let fm = |from: usize, to: usize| {
            let s = bare(|c| {
                c.knobs.osc[0].on = false;
                for i in [from, to] {
                    (c.knobs.osc[i].on, c.knobs.osc[i].wave) = (true, ToneWave::Sine);
                }
                c.knobs.osc[from].level = -60.0;
                c.knobs.osc[from].ratio = 3.0;
                *c.knobs.osc[to].knob(&format!("fm{}", from + 1)).unwrap().0 = 1.5;
            });
            let x = mono(&s, &[(0.0, hit(60, 3.0))], 1.0);
            [1.0, 2.0, 4.0, 5.0, 7.0].map(|k| at_hz(&x[14400..], hz(60.0) * k) / LOUD)
        };
        let want = [0.5118, 0.5579, 0.5579, 0.2321, 0.2321];
        for (from, to) in [(0, 1), (4, 2)] {
            for (a, b) in fm(from, to).iter().zip(want) {
                assert!((a - b).abs() < 0.01, "{from} {to}: {a} {b}");
            }
        }
        // Two that bend each other in a circle, and one that bends itself: rough, but never broken.
        for set in [[(0usize, "fm2", 6.0f32), (1, "fm1", 6.0)], [(0, "fm1", 12.0), (1, "fm2", 12.0)]] {
            let s = bare(|c| {
                for (i, k, v) in set {
                    (c.knobs.osc[i].on, c.knobs.osc[i].wave) = (true, ToneWave::Sine);
                    *c.knobs.osc[i].knob(k).unwrap().0 = v;
                }
            });
            let x = mono(&s, &[(0.0, hit(60, 3.0))], 0.5);
            assert!(x.iter().all(|v| v.is_finite() && v.abs() < 2.0) && rms(&x[4800..]) > 0.05);
        }
        // Ring modulation leaves the sum and the difference.
        let s = bare(|c| {
            for i in [0, 1] {
                (c.knobs.osc[i].on, c.knobs.osc[i].wave) = (true, ToneWave::Sine);
            }
            (c.knobs.osc[1].level, c.knobs.osc[1].ratio) = (-60.0, 5.0);
            (c.knobs.osc[0].ring, c.knobs.osc[0].ring_with) = (1.0, Tone::Tone2);
        });
        let x = mono(&s, &[(0.0, hit(60, 3.0))], 1.0);
        let at = |k: f64| at_hz(&x[14400..], hz(60.0) * k);
        assert!(at(4.0) > 0.2 && at(6.0) > 0.2 && at(1.0) < 0.001 && at(5.0) < 0.001);
    }

    #[test]
    fn overtones_do_what_their_knobs_say() {
        let run = |f: &dyn Fn(&mut Core)| {
            let s = bare(|c| {
                c.knobs.osc[0].wave = ToneWave::Over1;
                f(c);
            });
            mono(&s, &[(0.0, hit(48, 3.0))], 1.2)
        };
        let f = hz(48.0);
        let at = |x: &[f32], k: f64| to_db(at_hz(&x[14400..], f * k));
        let drawn = |t: &str| vec![Frame::read(t).unwrap()];
        let x = run(&|c| c.frames[0] = drawn("1 0 0.5 0.25"));
        assert!((at(&x, 3.0) - at(&x, 1.0) + 6.02).abs() < 0.1 && (at(&x, 4.0) - at(&x, 1.0) + 12.04).abs() < 0.1 && at(&x, 2.0) < -80.0);
        let x = run(&|c| c.knobs.over[0].tilt = -6.0);
        assert!((at(&x, 8.0) - at(&x, 1.0) + 36.06).abs() < 0.2, "saw falls by 6 dB per octave, and 6 more");
        let x = run(&|c| c.knobs.over[0].odd_even = -1.0);
        assert!(at(&x, 2.0) < -80.0 && at(&x, 3.0) > -40.0);
        let x = run(&|c| (c.knobs.over[0].comb, c.knobs.over[0].comb_every) = (1.0, 4.0));
        assert!(at(&x, 4.0) < -80.0 && at(&x, 8.0) < -80.0 && at(&x, 3.0) > -40.0);
        let x = run(&|c| c.knobs.over[0].count = 5.0);
        assert!(at(&x, 5.0) > -40.0 && at(&x, 6.0) < -80.0);
        let x = run(&|c| c.knobs.over[0].stretch = 0.1);
        assert!(at(&x, 2f64.powf(1.1)) > -40.0 && at(&x, 2.0) < -60.0);
        // An octave up, the mouth stays.
        let x = run(&|c| (c.frames[0], c.knobs.over[0].formant) = (drawn("0 0 0 1"), -12.0));
        assert!(at(&x, 2.0) > at(&x, 4.0) + 20.0);
        // The tenth is down by 60 dB after its time.
        let x = run(&|c| (c.frames[0], c.knobs.over[0].ring_out) = (drawn("1 0 0 0 0 0 0 0 0 1"), 0.8));
        let part = |a: usize| to_db(at_hz(&x[a..a + 4800], f * 10.0));
        assert!((part(2400) - part(2400 + 19200) - 30.0).abs() < 1.5, "{}", part(2400) - part(21600));
        // From one frame to the next, and back.
        let two = |c: &mut Core| c.frames[0] = vec![Frame::read("1").unwrap(), Frame::read("0 1").unwrap()];
        let x = run(&|c| {
            two(c);
            (c.knobs.over[0].run, c.knobs.over[0].time) = (Run::Sway, 0.5);
        });
        let part = |a: f32, k: f64| at_hz(&x[(a * RATE) as usize - 1200..(a * RATE) as usize + 1200], f * k);
        assert!(part(0.5, 2.0) > 5.0 * part(0.5, 1.0) && part(1.0, 1.0) > 5.0 * part(1.0, 2.0));
    }

    #[test]
    fn chords_slides_and_voices() {
        let s = bare(|c| {
            c.knobs.osc[0].wave = ToneWave::Sine;
            c.chord = vec![0, 4, 7];
        });
        let x = mono(&s, &[(0.0, hit(60, 3.0))], 1.0);
        for k in [60.0, 64.0, 67.0] {
            assert!(at_hz(&x[14400..], hz(k)) > 0.3, "{k}");
        }
        // At most so many at once: the first gives way.
        let s = bare(|c| (c.knobs.osc[0].wave, c.knobs.sound.voices) = (ToneWave::Sine, 2.0));
        let x = mono(&s, &[(0.0, hit(60, 3.0)), (0.1, hit(64, 3.0)), (0.2, hit(67, 3.0))], 1.0);
        assert!(at_hz(&x[14400..], hz(60.0)) < 0.001 && at_hz(&x[14400..], hz(64.0)) > 0.3);
        // One at a time, sliding, and back to the first.
        for v in [Voicing::Legato, Voicing::Mono] {
            let s = bare(|c| (c.knobs.osc[0].wave, c.knobs.sound.voicing, c.knobs.sound.glide) = (ToneWave::Sine, v, 0.1));
            let x = mono(&s, &[(0.0, hit(60, 3.0)), (0.4, hit(72, 0.8))], 2.0);
            let part = |a: f32, b: f32, key: f32| cents(pitch(&x[(a * RATE) as usize..(b * RATE) as usize], hz(key)), hz(key)).abs();
            assert!(part(0.44, 0.46, 66.0) < 60.0 && part(0.6, 1.1, 72.0) < 1.0 && part(1.4, 2.0, 60.0) < 1.0, "{v:?}");
            assert!(at_hz(&x[33600..52800], hz(60.0)) < 0.01, "only one sounds");
        }
        // A key that is let go stops.
        let s = bare(|c| c.knobs.osc[0].wave = ToneWave::Sine);
        let mut p = SuperPlayer::new(&s, RATE);
        let scene = Scene { rate: RATE, bpm: 120.0, pos: None, ticks: TICKS, key: &[] };
        let mut out = [[0.0; 2]; 64];
        p.play(Hit { gate: f64::INFINITY, ..hit(60, 1.0) }, 0, &s);
        for i in 0..400 {
            out = [[0.0; 2]; 64];
            p.render(&mut out, &s, &Beat { rate: RATE, ticks: TICKS, pitch: 0.0 }, &scene);
            if i == 100 {
                assert!(p.busy());
                p.let_go(60);
            }
        }
        assert!(!p.busy() && out == [[0.0; 2]; 64]);
    }

    #[test]
    fn patterns_the_arpeggiator_and_the_gate_keep_time() {
        let mut s = bare(|c| {
            (c.knobs.osc[0].wave, c.knobs.sound.release) = (ToneWave::Sine, 0.005);
            c.line.mode = PlayMode::Pattern;
            c.patterns = vec![Riff::read("0:0.5 - 12:0.5@0.5 0~ 7").unwrap()];
        });
        let loud = |x: &[f32], a: f64, b: f64| rms(&x[(a * STEPS) as usize..(b * STEPS) as usize]);
        let x = mono(&s, &[(0.0, hit(60, 3.0)), (0.0, hit(64, 3.0))], 1.0);
        assert!(loud(&x, 0.05, 0.45) > 0.2 && loud(&x, 0.6, 1.95) < 0.01);
        s.core.knobs.sound.velocity = 1.0;
        let y = mono(&s, &[(0.0, hit(60, 3.0)), (0.0, hit(64, 3.0))], 1.0);
        assert!((loud(&y, 2.05, 2.45) / loud(&y, 0.05, 0.45) - 0.5).abs() < 0.04, "half as loud");
        let part = &x[(2.05 * STEPS) as usize..(2.45 * STEPS) as usize];
        let (a, b) = (at_hz(part, hz(72.0)), at_hz(part, hz(76.0)));
        assert!(a > 0.2 && b > 0.2, "both keys, moved: {a} {b}");
        // A slide: the same notes go on to the next pitch.
        let part = &x[(4.4 * STEPS) as usize..(4.49 * STEPS) as usize];
        assert!(rms(part) > 0.2 && loud(&x, 3.05, 4.4) > 0.2);
        s.core.line.mode = PlayMode::Arp;
        s.core.line.order = ArpOrder::DownUp;
        s.core.patterns.clear();
        let x = mono(&s, &[(0.0, hit(67, 3.0)), (0.0, hit(60, 3.0)), (0.0, hit(64, 3.0))], 1.0);
        for (i, key) in [67.0, 64.0, 60.0, 64.0, 67.0].into_iter().enumerate() {
            let part = &x[((i as f64 + 0.03) * STEPS) as usize..((i as f64 + 0.48) * STEPS) as usize];
            assert!(cents(pitch(part, hz(key)), hz(key)).abs() < 12.0, "{i}");
        }
        let s = bare(|c| {
            (c.knobs.osc[0].wave, c.gate.on, c.gate.length, c.gate.smooth) = (ToneWave::Sine, true, 0.5, 0.0);
            c.gate_steps = vec![1.0, 0.0, 0.5];
            c.gate.side = 1.0;
        });
        let x = both(&s, &[(0.0, hit(69, 3.0))], 1.0);
        let l: Vec<f32> = x.iter().map(|f| f[0]).collect();
        let r: Vec<f32> = x.iter().map(|f| f[1]).collect();
        assert!(loud(&l, 0.1, 0.45) > 0.2 && loud(&l, 0.6, 1.95) < 1e-3 && (loud(&l, 2.1, 2.45) / loud(&l, 0.1, 0.45) - 0.5).abs() < 0.02);
        assert!(loud(&r, 1.1, 1.45) > 0.2 && loud(&r, 1.6, 2.95) < 1e-3, "the right side is a step behind");
    }

    #[test]
    fn links_reach_every_part() {
        let mut s = bare(|c| {
            c.knobs.osc[0].wave = ToneWave::Sine;
            crate::sounds::put_slot(&mut c.fx, 0, FxKind::Filter);
            *c.fx[0].effect.knob("filter_cutoff").or(None).map_or(&mut 0.0, |x| x.0) = 18000.0;
        });
        let run = |s: &SuperSynth| mono(s, &[(0.0, hit(60, 1.0))], 0.4);
        let plain = run(&s);
        for to in ["osc1.level", "sound", "filter1.cutoff", "over1.tilt", "gate.depth", "lfo2.rate"] {
            let mut t = s.clone();
            t.core.knobs.filter[0].on = to.starts_with("filter");
            if to.starts_with("over") {
                t.core.knobs.osc[0].wave = ToneWave::Over1;
            }
            t.core.gate.on = to.starts_with("gate");
            t.core.gate.depth = 0.2;
            t.core.motion.lfo[1].sync = false;
            t.core.motion.links.push(Link { from: Source::Lfo2, by: Source::Always, to: "tune".into(), amount: 0.1 });
            let before = run(&t);
            let to = if to == "sound" { "pitch_start" } else { to };
            t.core.motion.macros[0] = 1.0;
            t.core.motion.links.push(Link { from: Source::Macro1, by: Source::Always, to: to.into(), amount: if to == "osc1.level" { -0.5 } else { 0.4 } });
            assert!(run(&t) != before, "{to}");
        }
        s.core.motion.lfo[0].shape = Shape::Square;
        s.core.motion.links.push(Link { from: Source::Lfo1, by: Source::Always, to: "osc1.level".into(), amount: 0.5 });
        let x = run(&s);
        assert!(rms(&x[2000..11000]) > 10.0 * rms(&x[13000..19000]) && x != plain);
    }

    #[test]
    fn the_characters_are_about_as_loud_and_not_the_same() {
        type Set = fn(&mut Core);
        let sounds: [(&str, Set); 4] = [
            ("saw", |c| c.knobs.filter[0].on = true),
            ("7 saws", |c| (c.knobs.osc[0].copies, c.knobs.filter[0].on) = (7.0, true)),
            ("sine", |c| c.knobs.osc[0].wave = ToneWave::Sine),
            ("ringing", |c| {
                (c.knobs.osc[0].wave, c.knobs.sound.drive) = (ToneWave::Square, 9.0);
                (c.knobs.filter[0].on, c.knobs.filter[0].cutoff, c.knobs.filter[0].resonance) = (true, 900.0, 0.6);
            }),
        ];
        for (name, set) in sounds {
            let runs: Vec<_> = Character::ALL.iter().map(|c| {
                let mut s = bare(set);
                s.core.set_character(*c);
                let x = mono(&s, &[(0.0, hit(57, 3.0))], 1.2);
                let tops: Vec<f32> = (1..=20).map(|k| to_db(at_hz(&x[19200..], hz(57.0) * k as f64)).max(-60.0)).collect();
                (to_db(rms(&x[19200..])), tops)
            }).collect();
            for (i, a) in runs.iter().enumerate() {
                assert!((a.0 - runs[0].0).abs() < 1.6, "{name} {i}: {} {}", a.0, runs[0].0);
                for (j, b) in runs[..i].iter().enumerate() {
                    let far = (a.1.iter().zip(&b.1).map(|(x, y)| (x - y).powi(2)).sum::<f32>() / 20.0).sqrt();
                    println!("{name} {i}{j}: {far:.1} dB apart, level {:.1}", a.0 - b.0);
                    assert!(far > 1.2, "{name}: {i} and {j} are only {far} dB apart");
                }
            }
        }
    }

    #[test]
    fn notes_sweep_and_bend_on_their_own() {
        let mut s = bare(|c| {
            for i in [0, 1] {
                (c.knobs.osc[i].on, c.knobs.osc[i].wave) = (true, ToneWave::Sine);
            }
            (c.knobs.osc[1].octave, c.knobs.osc[1].still) = (-1.0, true);
            c.knobs.sound.sweep_pitch = 12.0;
        });
        let long = STEPS / RATE as f64;
        let run = |s: &SuperSynth, sweep: f32, bend: f32| mono(s, &[(0.0, Hit { feel: Feel { sweep, bend, ..Feel::default() }, ..hit(60, 8.0 * long) })], 8.0 * long);
        let part = |x: &[f32], at: f64, key: f32| at_hz(&x[(at * STEPS) as usize..][..4800], hz(key));
        let x = run(&s, 2.0, 0.0);
        assert!(part(&x, 5.0, 72.0) > 0.3 && part(&x, 5.0, 60.0) < 0.01 && part(&x, 5.0, 48.0) > 0.3, "up, and the still one stays");
        s.core.knobs.sound.sweep_round = 1.0;
        for sweep in [2.0, -2.0] {
            let x = run(&s, sweep, 0.0);
            assert!(part(&x, 5.0, 60.0) > 0.3 && part(&x, 5.0, 72.0) < 0.01, "and back");
        }
        let x = run(&s, 0.0, 7.0);
        assert!(part(&x, 7.0, 66.6) > 0.15 && part(&x, 7.0, 48.0) > 0.3);
    }

    #[test]
    fn nothing_clicks_or_blows_up() {
        for kind in FilterKind::ALL {
            for c in Character::ALL {
                let mut s = SuperSynth::default();
                s.core.set_character(*c);
                let k = &mut s.core.knobs;
                for i in 0..TONES {
                    k.osc[i].on = true;
                    (k.osc[i].copies, k.osc[i].fold, k.osc[i].drive, k.osc[i].sync) = (1.0 + 3.0 * i as f32, 1.0, 36.0, 7.3);
                }
                (k.osc[0].fm2, k.osc[1].fm1, k.osc[2].ring, k.osc[3].wave) = (12.0, 12.0, 1.0, ToneWave::Over1);
                k.over[0].tilt = 24.0;
                for f in &mut k.filter {
                    (f.on, f.kind, f.resonance, f.drive, f.env, f.decay) = (true, *kind, 1.0, 48.0, 8.0, 0.02);
                }
                (k.sound.serial, k.sound.drive, k.sound.release) = (1.0, 48.0, 0.01);
                let x = mono(&s, &[(0.0, hit(24, 0.05)), (0.03, hit(110, 0.05)), (0.05, hit(60, 0.05))], 0.25);
                assert!(x.iter().all(|v| v.is_finite() && v.abs() < 40.0), "{kind:?} {c:?} {}", x.iter().fold(0f32, |m, v| m.max(v.abs())));
                assert!(x[11000..].iter().all(|v| v.abs() < 2e-3), "{kind:?} {c:?} ends");
            }
        }
        // Notes that give way fade, whenever the next one comes.
        let s = bare(|c| (c.knobs.osc[0].wave, c.knobs.sound.voices, c.knobs.sound.attack) = (ToneWave::Sine, 1.0, 0.01));
        for cut in 0..20 {
            let t = 0.1 + cut as f64 * 0.0007;
            let x = mono(&s, &[(0.0, hit(48, 1.0)), (t, hit(55, 0.1))], 0.3);
            let jump = x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(jump < 0.02, "{cut}: {jump}");
        }
    }

    #[test]
    fn layers_keep_to_their_keys() {
        let mut s = bare(|c| c.knobs.osc[0].wave = ToneWave::Sine);
        let mut l = Layer { core: s.core.clone(), ..Layer::default() };
        (l.set.shift, l.set.low, l.set.volume) = (12.0, 60.0, -6.0);
        s.stack.push(l);
        let x = mono(&s, &[(0.0, hit(60, 1.0))], 0.6);
        let (a, b) = (at_hz(&x[9600..], hz(60.0)), at_hz(&x[9600..], hz(72.0)));
        assert!((to_db(b / a) + 6.0).abs() < 0.1);
        let x = mono(&s, &[(0.0, hit(59, 1.0))], 0.6);
        assert!(at_hz(&x[9600..], hz(71.0)) < 1e-3);
    }

    #[test]
    fn every_knob_does_something() {
        let mut base = SuperSynth::default();
        let k = &mut base.core.knobs;
        for i in 0..3 {
            k.osc[i].on = true;
        }
        (k.osc[1].level, k.osc[1].wave, k.osc[2].wave) = (-10.0, ToneWave::Square, ToneWave::Over1);
        let o = &mut k.osc[0];
        (o.copies, o.fm1, o.sustain, o.decay, o.velocity) = (3.0, 0.3, 0.6, 0.1, 0.2);
        let v = &mut k.over[0];
        (v.run, v.comb, v.scatter, v.swirl, v.place) = (Run::Once, 0.5, 0.2, 0.3, 0.1);
        base.core.frames[0] = vec![Frame::named("saw"), Frame::named("choir_a")];
        let k = &mut base.core.knobs;
        (k.osc[1].to, k.filter[1].on, k.sound.serial) = (1.0, true, 0.2);
        for f in &mut k.filter {
            (f.env, f.cutoff, f.sustain, f.decay, f.velocity) = (1.0, 1500.0, 0.3, 0.1, 0.5);
        }
        let s = &mut k.sound;
        (s.decay, s.sustain, s.pitch_start, s.vibrato, s.vibrato_delay, s.glide, s.drift) = (0.1, 0.5, 2.0, 20.0, 0.05, 0.05, 0.3);
        (s.glide_always, s.voices) = (true, 2.0);
        base.core.chord = vec![0, 7];
        base.core.gate.on = true;
        base.core.gate.depth = 0.5;
        base.core.patterns = vec![Riff::read("0! 0 0 0").unwrap()];
        let bent = Feel { sweep: 1.0, ..Feel::default() };
        let run = |b: &SuperSynth| both(b, &[(0.0, Hit { vel: 0.95, feel: bent, ..hit(43, 0.2) }), (0.1, Hit { vel: 0.6, ..hit(36, 0.1) })], 0.4);
        let same = run(&base);
        assert!(same == run(&base), "the same every time");
        let mut names: Vec<String> = SynthSound::NAMES.iter().map(|k| k.to_string()).collect();
        for (h, list) in [("osc1.", ToneSettings::NAMES), ("over1.", OverSettings::NAMES), ("filter1.", FilterSettings::NAMES), ("gate.", GateSettings::NAMES)] {
            names.extend(list.iter().map(|k| format!("{h}{k}")));
        }
        let dead: Vec<_> = names.into_iter().filter(|n| {
            let mut b = base.clone();
            match n.as_str() {
                "osc1.pulse" => b.core.knobs.osc[0].wave = ToneWave::Square,
                "osc1.phase" => b.core.knobs.osc[0].copies = 1.0,
                "osc1.hz" => b.core.knobs.osc[0].fixed = true,
                "osc1.fm3" => b.core.knobs.osc[0].fm1 = 0.0,
                "filter1.gap" => b.core.knobs.filter[0].kind = FilterKind::Notches,
                "filter1.vowel" => b.core.knobs.filter[0].kind = FilterKind::Vowel,
                "accent" => b.core.line.mode = PlayMode::Pattern,
                "osc1.ring" => b.core.knobs.osc[0].ring_with = Tone::Tone2,
                _ => {}
            }
            if matches!(n.as_str(), "osc1.fm4" | "osc1.fm5" | "osc1.fm6") {
                b.core.knobs.osc[n.as_bytes()[7] as usize - b'1' as usize].on = true;
                b.core.knobs.osc[n.as_bytes()[7] as usize - b'1' as usize].level = -60.0;
            }
            let old = run(&b);
            let (v, r) = b.knob(n).unwrap();
            // A whole turn of the phase would be no change.
            *v = if n == "osc1.phase" { 0.3 } else if *v < (r.lo + r.hi) / 2.0 { r.hi } else { r.lo };
            run(&b) == old
        }).collect();
        assert!(dead.is_empty(), "{dead:?} do nothing");
    }

    /// `cargo test --release speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn speed() {
        let notes: Vec<_> = [48u8, 52, 55, 60, 64, 67, 72, 76].iter().map(|k| (0.0, hit(*k, 9.0))).collect();
        for (name, set) in [
            ("one saw", Box::new(|_: &mut Core| {}) as Box<dyn Fn(&mut Core)>),
            ("7 saws", Box::new(|c| c.knobs.osc[0].copies = 7.0)),
            ("two of 7 saws, two filters", Box::new(|c| {
                c.knobs.osc[1].on = true;
                (c.knobs.osc[0].copies, c.knobs.osc[1].copies, c.knobs.filter[1].on, c.knobs.sound.serial) = (7.0, 7.0, true, 1.0);
            })),
            ("two sines, FM", Box::new(|c| {
                (c.knobs.osc[0].wave, c.knobs.osc[1].wave, c.knobs.osc[1].on, c.knobs.osc[0].fm2, c.knobs.osc[1].level) = (ToneWave::Sine, ToneWave::Sine, true, 2.0, -60.0);
            })),
            ("overtones", Box::new(|c| c.knobs.osc[0].wave = ToneWave::Over1)),
            ("overtones, 4 copies", Box::new(|c| (c.knobs.osc[0].wave, c.knobs.osc[0].copies) = (ToneWave::Over1, 4.0))),
        ] {
            let mut s = SuperSynth::default();
            set(&mut s.core);
            let t = std::time::Instant::now();
            both(&s, &notes, 5.0);
            println!("{name}: 8 notes take {:.2}% of a core", t.elapsed().as_secs_f32() / 5.0 * 100.0);
        }
    }
}
