//! Puts a sound into a space that is given as a recording of it, its impulse: what a single click sounds like
//! there. The first moments are worked out one by one, so nothing is late, and the rest in blocks.

use super::*;
use crate::echoroom::{EchoRoom, Source};
use crate::eqfilter::{POINTS, point_at};
use crate::listen::fft;
use std::sync::{Arc, Mutex};

const SMALL: usize = 256;
const LARGE: usize = 4096;
/// Small blocks reach until the large ones can take over.
const FEW: usize = 2 * LARGE / SMALL;
/// The longest space, in seconds.
pub const LONGEST: f32 = 10.0;

pub fn turns(n: usize) -> Vec<(f32, f32)> {
    (0..n / 2).map(|k| (-std::f64::consts::TAU * k as f64 / n as f64).sin_cos()).map(|(s, c)| (s as f32, c as f32)).collect()
}

/// A space, ready to be used.
pub struct Impulse {
    head: [[f32; SMALL]; 2],
    /// The spectrum of every block, one after another: real and imaginary part of the left side, then the right.
    small: Vec<f32>,
    large: Vec<f32>,
    /// For drawing it: how loud it is, from its start to its end.
    pub shape: Vec<f32>,
    pub secs: f32,
}
/// The spectra of the parts of `x` from `from` on.
fn spectra(x: &[Vec<f32>; 2], block: usize, from: usize, to: usize) -> Vec<f32> {
    let bins = block + 1;
    let turns = turns(block * 2);
    let mut out = vec![];
    for at in (from..to.min(x[0].len())).step_by(block) {
        for side in x {
            let part = &side[at..(at + block).min(side.len())];
            let (mut re, mut im) = (vec![0.0; block * 2], vec![0.0; block * 2]);
            re[..part.len()].copy_from_slice(part);
            fft(&mut re, &mut im, &turns);
            out.extend_from_slice(&re[..bins]);
            out.extend_from_slice(&im[..bins]);
        }
    }
    out
}

/// One size of blocks. The input is kept as spectra, so that another space takes over at once.
struct Blocks {
    size: usize,
    /// How many blocks before the first of these.
    skip: usize,
    count: usize,
    turns: Vec<(f32, f32)>,
    past: Vec<f32>,
    newest: usize,
    /// How many were taken in since it was empty.
    seen: usize,
    sum: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
}
impl Blocks {
    fn new(size: usize, skip: usize, count: usize) -> Blocks {
        let row = 4 * (size + 1);
        Blocks {
            size,
            skip,
            count,
            turns: turns(size * 2),
            past: vec![0.0; row * count],
            newest: 0,
            seen: 0,
            sum: vec![0.0; row],
            re: vec![0.0; size * 2],
            im: vec![0.0; size * 2],
        }
    }
    fn clear(&mut self) {
        let row = 4 * (self.size + 1);
        if self.seen >= self.count {
            self.past.fill(0.0);
        } else {
            self.past[..row * (self.newest + 1).min(self.count)].fill(0.0);
        }
        (self.newest, self.seen) = (0, 0);
    }
    /// Takes in the last two blocks of sound. Both sides go through one transform, left as the real part.
    fn take(&mut self, x: impl Iterator<Item = [f32; 2]>) {
        let (n, bins) = (self.size * 2, self.size + 1);
        for (i, f) in x.enumerate() {
            (self.re[i], self.im[i]) = (f[0], f[1]);
        }
        fft(&mut self.re, &mut self.im, &self.turns);
        self.newest = if self.seen == 0 { 0 } else { (self.newest + 1) % self.count };
        self.seen += 1;
        let row = &mut self.past[self.newest * 4 * bins..][..4 * bins];
        for k in 0..bins {
            let j = (n - k) % n;
            let (a, b, c, d) = (self.re[k], self.im[k], self.re[j], self.im[j]);
            row[k] = (a + c) * 0.5;
            row[bins + k] = (b - d) * 0.5;
            row[2 * bins + k] = (b + d) * 0.5;
            row[3 * bins + k] = (c - a) * 0.5;
        }
        self.sum.fill(0.0);
    }
    /// Adds up what the blocks from `from` to `to` give.
    fn add(&mut self, space: &[f32], from: usize, to: usize) {
        let bins = self.size + 1;
        let row = 4 * bins;
        let have = (space.len() / row).min(self.count).min(self.seen);
        for q in from..to.min(have) {
            let h = &space[q * row..][..row];
            let x = &self.past[(self.newest + self.count - q) % self.count * row..][..row];
            for side in [0, 2 * bins] {
                let (hr, hi) = h[side..side + 2 * bins].split_at(bins);
                let (xr, xi) = x[side..side + 2 * bins].split_at(bins);
                let (yr, yi) = self.sum[side..side + 2 * bins].split_at_mut(bins);
                for k in 0..bins {
                    yr[k] += xr[k] * hr[k] - xi[k] * hi[k];
                    yi[k] += xr[k] * hi[k] + xi[k] * hr[k];
                }
            }
        }
    }
    /// Turns the sum back into sound.
    fn give(&mut self, out: &mut [[f32; 2]]) {
        let (n, bins) = (self.size * 2, self.size + 1);
        let s = &self.sum;
        // The way back is the way there with the sides of the plane changed.
        for k in 0..bins {
            let (lr, li, rr, ri) = (s[k], s[bins + k], s[2 * bins + k], s[3 * bins + k]);
            (self.im[k], self.re[k]) = (lr - ri, li + rr);
            if k > 0 && k < bins - 1 {
                (self.im[n - k], self.re[n - k]) = (lr + ri, rr - li);
            }
        }
        fft(&mut self.re, &mut self.im, &self.turns);
        let k = 1.0 / n as f32;
        for (i, f) in out.iter_mut().enumerate() {
            *f = [self.im[self.size + i] * k, self.re[self.size + i] * k];
        }
        debug_assert!(self.skip > 0);
    }
}

pub struct Space {
    /// The last two large blocks of sound, going round.
    past: Vec<[f32; 2]>,
    at: usize,
    small: Blocks,
    large: Blocks,
    now: [[f32; 2]; SMALL],
    /// What the large blocks give at the moment and what they are working on.
    far: [Vec<[f32; 2]>; 2],
    /// Which space it last was, and how far a new one has faded in.
    is: usize,
    fade: f32,
    used: bool,
}
impl Space {
    pub fn new(rate: f32) -> Space {
        let count = (LONGEST * rate) as usize / LARGE + 1;
        Space {
            past: vec![[0.0; 2]; LARGE * 2],
            at: 0,
            small: Blocks::new(SMALL, 1, FEW - 1),
            large: Blocks::new(LARGE, 2, count),
            now: [[0.0; 2]; SMALL],
            far: [vec![[0.0; 2]; LARGE], vec![[0.0; 2]; LARGE]],
            is: 0,
            fade: 1.0,
            used: false,
        }
    }
    pub fn clear(&mut self) {
        if !std::mem::take(&mut self.used) {
            return;
        }
        self.past.fill([0.0; 2]);
        self.small.clear();
        self.large.clear();
        self.now = [[0.0; 2]; SMALL];
        self.far.iter_mut().for_each(|f| f.fill([0.0; 2]));
        (self.at, self.is, self.fade) = (0, 0, 1.0);
    }

    pub fn run(&mut self, x: &mut [[f64; 2]], space: Option<&Impulse>) {
        let Some(s) = space else { return };
        let is = s as *const Impulse as usize;
        if self.is != is {
            self.fade = if self.is == 0 { 1.0 } else { 0.0 };
            self.is = is;
        }
        self.used = true;
        let mut x = x;
        while !x.is_empty() {
            let room = SMALL - self.at % SMALL;
            let n = x.len().min(room).min(SLICE);
            let (part, rest) = x.split_at_mut(n);
            self.some(part, s);
            x = rest;
        }
    }
    fn some(&mut self, x: &mut [[f64; 2]], s: &Impulse) {
        let (n, mask) = (x.len(), self.past.len() - 1);
        for (i, f) in x.iter().enumerate() {
            self.past[self.at + i] = f.map(|v| v as f32);
        }
        // The first moments, one by one.
        let mut y = [[0.0f32; SLICE]; 2];
        let mut last = [[0.0f32; SMALL + SLICE]; 2];
        for i in 0..SMALL + n {
            let f = self.past[(self.at + i).wrapping_sub(SMALL) & mask];
            (last[0][i], last[1][i]) = (f[0], f[1]);
        }
        for c in 0..2 {
            for (k, h) in s.head[c].iter().enumerate() {
                let from: &[f32; SLICE] = last[c][SMALL - k..SMALL - k + SLICE].try_into().unwrap();
                for i in 0..SLICE {
                    y[c][i] += h * from[i];
                }
            }
        }
        let (near, far) = (self.at % SMALL, self.at % LARGE);
        for (i, f) in x.iter_mut().enumerate() {
            self.fade = (self.fade + 1.0 / 1024.0).min(1.0);
            for c in 0..2 {
                f[c] = ((y[c][i] + self.now[near + i][c] + self.far[0][far + i][c]) * self.fade) as f64;
            }
        }
        self.at = (self.at + n) & mask;
        if self.at % SMALL != 0 {
            return;
        }
        let end = self.at;
        let past = &self.past;
        self.small.take((0..SMALL * 2).map(|i| past[(end + i).wrapping_sub(SMALL * 2) & mask]));
        self.small.add(&s.small, 0, usize::MAX);
        self.small.give(&mut self.now);
        // The large blocks have the length of one of them to work, and do it in sixteen parts.
        let part = (self.at % LARGE) / SMALL;
        let many = (s.large.len() / (4 * (LARGE + 1))).div_ceil(14);
        match part {
            0 => {
                self.far.swap(0, 1);
                self.large.take((0..LARGE * 2).map(|i| past[(end + i) & mask]));
            }
            15 => self.large.give(&mut self.far[1]),
            p => self.large.add(&s.large, (p - 1) * many, p * many),
        }
    }
}

/// Makes the space of an effect, or finds the one made before.
pub fn made(fx: &EchoRoom, rate: f32) -> Result<Arc<Impulse>, String> {
    static KEPT: Mutex<Vec<(String, Arc<Impulse>)>> = Mutex::new(vec![]);
    let age = std::fs::metadata(&fx.file).and_then(|m| m.modified()).ok();
    let key = format!("{:?} {:?} {:?} {:?} {:?} {:?} {rate} {age:?}", fx.make, fx.file, fx.volume, fx.pan, fx.width, fx.tone);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = kept.iter().position(|k| k.0 == key) {
        let k = kept.remove(i);
        kept.push(k);
        return Ok(kept[kept.len() - 1].1.clone());
    }
    let new = Arc::new(ready(&make(fx, rate)?, rate));
    kept.push((key, new.clone()));
    if kept.len() > 16 {
        kept.remove(0);
    }
    Ok(new)
}
fn ready(x: &[Vec<f32>; 2], rate: f32) -> Impulse {
    let n = x[0].len();
    let looks = 240;
    let shape = (0..looks).map(|i| {
        let part = i * n / looks..((i + 1) * n / looks).max(i * n / looks + 1).min(n);
        x.iter().flat_map(|c| &c[part.clone()]).fold(0f32, |m, v| m.max(v.abs()))
    });
    Impulse {
        head: std::array::from_fn(|c| std::array::from_fn(|i| x[c].get(i).copied().unwrap_or(0.0))),
        small: spectra(x, SMALL, SMALL, 2 * LARGE),
        large: spectra(x, LARGE, 2 * LARGE, usize::MAX),
        shape: shape.collect(),
        secs: n as f32 / rate,
    }
}

/// The sound of a click in the space, for both sides.
fn make(fx: &EchoRoom, rate: f32) -> Result<[Vec<f32>; 2], String> {
    let m = &fx.make;
    let most = (LONGEST * rate) as usize;
    let mut x: [Vec<f32>; 2] = if m.source == Source::File {
        if fx.file.is_empty() {
            return Err("The space has no sound file yet.".into());
        }
        let s = crate::files::load_audio(std::path::Path::new(&fx.file))?;
        let (a, b) = (m.start.min(m.end) as f64, m.end.max(m.start) as f64);
        let all = s.frames.len() as f64;
        let step = (s.rate / rate / m.stretch) as f64;
        let n = (((b - a) * all / step) as usize).clamp(1, most);
        // Going faster through the file would fold high tones down, so they are taken out first.
        let mut dull = [[0.0f64; 2]; 2];
        let frames = if step > 1.0 {
            let k = 1.0 - (-std::f64::consts::TAU * 0.42 / step).exp();
            let one = |f: &[f32; 2]| {
                std::array::from_fn(|c| {
                    dull[0][c] += (f[c] as f64 - dull[0][c]) * k;
                    dull[1][c] += (dull[0][c] - dull[1][c]) * k;
                    dull[1][c] as f32
                })
            };
            s.frames.iter().map(one).collect()
        } else {
            s.frames
        };
        let s = Sample { rate: s.rate, frames };
        let at = |i: usize| s.at(a * all + i as f64 * step);
        [(0..n).map(|i| at(i)[0]).collect(), (0..n).map(|i| at(i)[1]).collect()]
    } else {
        generated(m.source, ((m.length * m.stretch * rate) as usize).clamp(64, most), rate, m.stretch)
    };
    if m.reverse {
        x.iter_mut().for_each(|c| c.reverse());
    }
    let n = x[0].len();
    let draw = |d: &Option<crate::moves::Drawn>, t: f32, plain: f32| d.as_ref().map_or(plain, |d| d.height(t));
    for i in 0..n {
        let t = i as f32 / n as f32;
        let g = draw(&fx.volume, t, 1.0) * db(-m.fall * t);
        let (p, w) = (draw(&fx.pan, t, 0.5) * 2.0 - 1.0, draw(&fx.width, t, 0.5) * 2.0);
        let (mid, side) = ((x[0][i] + x[1][i]) * 0.5, (x[0][i] - x[1][i]) * 0.5 * w);
        x[0][i] = (mid + side) * g * (1.0 - p.max(0.0));
        x[1][i] = (mid - side) * g * (1.0 + p.min(0.0));
    }
    let blur = m.blur.round() as i32;
    let toned = m.tone_mix != 0.0 && fx.tone.iter().any(|v| *v != 0.0);
    if blur > 0 || toned {
        let long = ((n * (blur as usize + 1)).min(most) + 4096).min(most + 4096);
        let size = (n * (blur as usize + 1) + 4096).next_power_of_two().min(1 << 21);
        let turns = turns(size);
        let tone = toned.then(|| smallest(size, &turns, |hz| {
            let at = point_at(hz.max(20.0)).clamp(0.0, POINTS as f32 - 1.001);
            let (i, k) = (at as usize, at.fract());
            (fx.tone[i] + (fx.tone[i + 1] - fx.tone[i]) * k) * m.tone_mix
        }, rate));
        for c in &mut x {
            // Keeps it from growing without end when it is multiplied with itself.
            let all = c.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
            let mut re: Vec<f32> = c.iter().map(|v| v / all).collect();
            re.resize(size, 0.0);
            let mut im = vec![0.0; size];
            fft(&mut re, &mut im, &turns);
            for k in 0..size {
                let (a, b) = (re[k], im[k]);
                let (mut p, mut q) = (a, b);
                for _ in 0..blur {
                    (p, q) = (p * a - q * b, p * b + q * a);
                }
                if let Some((r, i)) = &tone {
                    (p, q) = (p * r[k] - q * i[k], p * i[k] + q * r[k]);
                }
                (im[k], re[k]) = (p, q);
            }
            fft(&mut re, &mut im, &turns);
            *c = im[..long.min(size).min(most)].iter().map(|v| v / size as f32 * all).collect();
        }
    }
    // Ends softly.
    let n = x[0].len();
    let soft = (0.005 * rate) as usize;
    for c in &mut x {
        for i in 0..soft.min(n) {
            c[n - 1 - i] *= i as f32 / soft as f32;
        }
    }
    if m.even || m.source != Source::File {
        let all = x.iter().flatten().map(|v| (*v as f64).powi(2)).sum::<f64>() / 2.0;
        let g = if all > 1e-12 { (1.0 / all.sqrt()) as f32 } else { 0.0 };
        x.iter_mut().flatten().for_each(|v| *v *= g);
    }
    Ok(x)
}
/// The spectrum of the filter that reaches a tone, in dB by frequency, with as little delay as can be.
fn smallest(size: usize, turns: &[(f32, f32)], gain: impl Fn(f32) -> f32, rate: f32) -> (Vec<f32>, Vec<f32>) {
    let mut re: Vec<f32> = (0..size).map(|k| gain(k.min(size - k) as f32 * rate / size as f32) * (10f32.ln() / 20.0)).collect();
    let mut im = vec![0.0; size];
    fft(&mut re, &mut im, turns);
    // Folds the second half of time onto the first.
    let k = 1.0 / size as f32;
    for i in 0..size {
        let g = if i == 0 || i == size / 2 { k } else if i < size / 2 { 2.0 * k } else { 0.0 };
        (re[i], im[i]) = (re[i] * g, 0.0);
    }
    fft(&mut re, &mut im, turns);
    for (r, i) in re.iter_mut().zip(&mut im) {
        let g = r.exp();
        let (s, c) = i.sin_cos();
        (*r, *i) = (g * c, g * s);
    }
    (re, im)
}

/// The spaces that need no file.
fn generated(s: Source, n: usize, rate: f32, stretch: f32) -> [Vec<f32>; 2] {
    let mut rng = [Rng(0x51a7_90d3), Rng(0x0bad_f00d)];
    let mut low = [0.0f32; 2];
    let mut one = |c: usize, i: usize| -> f32 {
        let (t, secs) = (i as f32 / n as f32, i as f32 / rate);
        let mut noise = |dull: f32| {
            low[c] += (rng[c].next() - low[c]) * dull;
            low[c]
        };
        match s {
            Source::File => 0.0,
            // Opens up as it rises.
            Source::Swell => noise(0.04 + 0.5 * t * t) * db(-42.0 * (1.0 - t)) * ((1.0 - t) * 60.0).min(1.0),
            Source::Burst => noise(0.55) * (1.0 - 0.35 * t) * ((1.0 - t) * 25.0).min(1.0),
            Source::Tube => {
                // The tones of an open pipe, each fading faster than the one below.
                let base = 98.0 / stretch * if c == 0 { 1.0 } else { 1.006 };
                let tones: f32 = (1..=24).map(|k| {
                    let k = k as f32;
                    (TAU * base * k * (1.0 + 0.0004 * k * k) * secs + k * k).sin() * (-t * (3.0 + 0.7 * k)).exp() / k.powf(0.35)
                }).sum();
                tones + noise(0.8) * 3.0 * (-secs * 180.0).exp()
            }
            Source::Box => {
                let of = |hz: f32, fall: f32, g: f32| (TAU * hz / stretch * secs + hz).sin() * (-secs * fall / stretch).exp() * g;
                let click = if i == 0 { 9.0 } else { 0.0 };
                click + of(310.0, 95.0, 1.0) + of(820.0 * if c == 0 { 1.0 } else { 1.03 }, 150.0, 1.2) + of(1730.0, 260.0, 1.3) + of(2950.0, 420.0, 1.1)
            }
            Source::Dust => {
                let v = rng[c].next();
                let rare = 0.9985 + 0.0012 * t;
                if v.abs() > rare { v.signum() * db(-36.0 * t) } else { 0.0 }
            }
        }
    };
    [0, 1].map(|c| (0..n).map(|i| one(c, i)).collect())
}
