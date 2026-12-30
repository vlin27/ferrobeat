//! The sound of Voice. Nothing here allocates after construction.
//!
//! The pitch is heard first. Then the voice is cut into pieces of two waves each, which are laid down again
//! closer together or further apart: that moves the note and leaves the throat as it is.

use super::distortion::{Pair2, pole};
use super::eqfilter::{level, tint};
use super::movement::Glide;
use super::moves::Mover;
use super::vocoder::{Bands, Keys};
use super::*;
use crate::bass::Character;
use crate::moves::nudge;
use crate::parts::Parts;
use crate::voice::{Carrier, Ears, Guide, Heard, SINGERS, Step, Voice, VoiceSound};

/// How many frames of sound are remembered. A power of two.
const KEEP: usize = 1 << 14;
/// The pitch is looked up this often, in frames.
const HOP: usize = 128;
const LOOKS: usize = 512;
const MARKS: usize = 1024;
/// How far apart pieces are where there is no note, in frames.
const LOOSE: f64 = 240.0;
/// The highest note that is understood, in Hz.
const HIGHEST: f32 = 1300.0;
pub const LONGEST: usize = 1200;

/// A note that is down. `on` and `off` are frames of the part of the sound that comes next.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Down {
    pub channel: usize,
    pub key: u8,
    pub vel: f32,
    pub on: usize,
    pub off: usize,
}
#[derive(Clone, Copy, Default)]
pub struct Held {
    pub key: u8,
    pub vel: f32,
}
const CHORD: usize = 8;
#[derive(Clone, Copy, Default)]
struct Chord {
    n: usize,
    all: [Held; CHORD],
}
impl Chord {
    fn list(&self) -> &[Held] {
        &self.all[..self.n]
    }
}

/// How alike `x` is to itself `lag` later, around its middle, -1 to 1.
fn alike(x: &[f32], lag: usize, wide: usize) -> f32 {
    let at = (x.len() - wide - lag) / 2;
    let (a, b) = (&x[at..at + wide], &x[at + lag..at + lag + wide]);
    let (mut ab, mut aa) = ([0.0f32; 8], [0.0f32; 8]);
    for (a, b) in a.chunks_exact(8).zip(b.chunks_exact(8)) {
        for i in 0..8 {
            ab[i] += a[i] * b[i];
            aa[i] += a[i] * a[i] + b[i] * b[i];
        }
    }
    2.0 * ab.iter().sum::<f32>() / (aa.iter().sum::<f32>() + 1e-12)
}
/// The top of a curve through three points, from the middle one.
fn top(a: f32, b: f32, c: f32) -> f32 {
    let d = a - 2.0 * b + c;
    if d < 0.0 { (0.5 * (a - c) / d).clamp(-1.0, 1.0) } else { 0.0 }
}
/// The length of one wave in the middle of `x`, in frames, and how sure that is, 0 to 1. `x` is without its
/// treble and `2 * longest + 32` frames long.
pub fn wave_length(x: &[f32], longest: usize, rate: f32) -> (f32, f32) {
    let mut few = [0.0f32; LONGEST / 2 + 8];
    let few = &mut few[..x.len() / 4];
    // Lower tones count more, because the lowest is the one that is heard as the note even if it is weak.
    let mut y = x[0];
    for (f, x) in few.iter_mut().zip(x.iter().step_by(4)) {
        y += (x - y) * (TAU * 150.0 * 4.0 / rate).min(1.0);
        *f = y;
    }
    let most = longest / 4;
    let wide = most & !7;
    let mut v = [0.0f32; LONGEST / 4 + 2];
    let v = &mut v[..most + 2];
    for (lag, v) in v.iter_mut().enumerate() {
        *v = alike(few, lag, wide);
    }
    let from = v.iter().position(|v| *v < 0.0).unwrap_or_else(|| (1..most).find(|i| v[*i] < v[i + 1]).unwrap_or(most));
    let from = from.max((rate / HIGHEST / 4.0) as usize).max(1);
    let peaks = |i: &usize| v[*i] >= v[i - 1] && v[*i] > v[i + 1];
    let height = |i: usize| v[i] - 0.25 * (v[i - 1] - v[i + 1]) * top(v[i - 1], v[i], v[i + 1]);
    let Some(best) = (from..=most).filter(peaks).map(height).reduce(f32::max) else { return (0.0, 0.0) };
    let Some(i) = (from..=most).filter(peaks).find(|i| height(*i) >= best * 0.93) else { return (0.0, 0.0) };
    if best < 0.15 {
        return (0.0, 0.0);
    }
    // The same again with every frame, then over several waves, which is more exact each time.
    let wide = longest & !7;
    let climb = |near: f32| -> Option<(f32, f32)> {
        let mut at = near.round() as usize;
        let mut is = [0, 1, 2].map(|k| alike(x, at + k - 1, wide));
        for _ in 0..6 {
            if is[0] > is[1] {
                at -= 1;
                is = [alike(x, at - 1, wide), is[0], is[1]];
            } else if is[2] > is[1] {
                at += 1;
                is = [is[1], is[2], alike(x, at + 1, wide)];
            } else {
                return Some((at as f32 + top(is[0], is[1], is[2]), is[1]));
            }
        }
        None
    };
    let Some((mut long, sure)) = climb((i as f32 + top(v[i - 1], v[i], v[i + 1])) * 4.0) else { return (0.0, 0.0) };
    let times = (longest as f32 / long).floor();
    if times >= 2.0
        && let Some((all, still)) = climb(long * times)
        && still > sure * 0.85
        && (all / times - long).abs() < long * 0.02
    {
        long = all / times;
    }
    (long, sure)
}
/// Takes the treble out before listening for the pitch.
#[derive(Clone, Copy, Default)]
pub struct Dull([Svf; 2]);
impl Dull {
    pub fn run(&mut self, x: f32, rate: f32) -> f32 {
        let g = svf_g(2200.0, rate);
        let y = self.0[0].pick(Filter::Low, x, g, 1.848);
        self.0[1].pick(Filter::Low, y, g, 0.765)
    }
}

/// A note that was sung: when it begins and how long it lasts, in seconds, which key it is, how far off that is
/// in hundredths of a half note, and how loud it is, 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sung {
    pub at: f64,
    pub long: f64,
    pub key: u8,
    pub fine: f32,
    pub vel: f32,
}
/// Writes down what one voice sings. Takes a while, so not for the audio thread.
pub fn melody(x: &[[f32; 2]], rate: f32, lowest: crate::voice::Lowest) -> Vec<Sung> {
    let longest = lowest.late() / 3;
    let (need, step) = (longest * 2 + 32, (rate * 0.005) as usize);
    let mut d = Dull::default();
    let low: Vec<f32> = std::iter::repeat_n(0.0, need / 2).chain(x.iter().map(|v| d.run((v[0] + v[1]) * 0.5, rate))).chain(std::iter::repeat_n(0.0, need / 2)).collect();
    let mut looks: Vec<(f32, f32)> = low.windows(need).step_by(step).map(|w| {
        let loud = w.iter().map(|v| v * v).sum::<f32>() / need as f32;
        let (long, sure) = if loud > 1e-6 { wave_length(w, longest, rate) } else { (0.0, 0.0) };
        (if sure > 0.6 { 69.0 + 12.0 * (rate / long / 440.0).log2() } else { f32::NAN }, loud.sqrt())
    }).collect();
    // The middle one of five, so that single slips do not count.
    let raw: Vec<f32> = looks.iter().map(|l| l.0).collect();
    for i in 2..raw.len().saturating_sub(2) {
        let mut near = [raw[i - 2], raw[i - 1], raw[i], raw[i + 1], raw[i + 2]];
        near.sort_by(f32::total_cmp);
        looks[i].0 = near[2];
    }
    let mut out: Vec<(usize, usize)> = vec![];
    let (mut from, mut sum, mut away) = (None::<usize>, 0.0f32, 0);
    for i in 0..=looks.len() {
        let p = looks.get(i).map_or(f32::NAN, |l| l.0);
        let Some(start) = from else {
            if p.is_finite() {
                (from, sum, away) = (Some(i), p, 0);
            }
            continue;
        };
        let middle = sum / (i - start - away).max(1) as f32;
        if p.is_finite() && (p - middle).abs() < 0.7 {
            (sum, away) = (sum + p + middle * away as f32, 0);
            continue;
        }
        // Forty thousandths of a second somewhere else is a new note.
        away += 1;
        if away >= 8 || i >= looks.len() {
            let end = i + 1 - away;
            out.push((start, end));
            let new = looks.get(end..i).unwrap_or_default().iter().position(|l| l.0.is_finite()).map(|k| end + k);
            from = new.filter(|_| p.is_finite());
            if let Some(n) = from {
                (sum, away) = (looks[n..=i].iter().map(|l| if l.0.is_finite() { l.0 } else { p }).sum(), 0);
            }
        }
    }
    let top = looks.iter().map(|l| l.1).fold(1e-6, f32::max);
    out.into_iter().filter(|(a, b)| b - a >= 14).map(|(a, b)| {
        let mut all: Vec<f32> = looks[a..b].iter().map(|l| l.0).filter(|p| p.is_finite()).collect();
        all.sort_by(f32::total_cmp);
        let p = all[all.len() / 2];
        let loud = looks[a..b].iter().map(|l| l.1).fold(0.0, f32::max) / top;
        let at = |i: usize| (i * step) as f64 / rate as f64;
        Sung { at: at(a), long: at(b - a), key: p.round().clamp(0.0, 127.0) as u8, fine: (p - p.round()) * 100.0, vel: loud.powf(0.6).clamp(0.1, 1.0) }
    }).collect()
}

/// Places where a wave of the voice begins, and how long it is.
#[derive(Clone, Copy, Default)]
struct Mark {
    at: f64,
    long: f64,
    sung: bool,
}
/// What the voice does at a moment: how far the note moves and how large the throat is, for the lead and the
/// four others, in half notes.
#[derive(Clone, Copy, Default)]
struct Plan {
    shift: [f32; 1 + SINGERS],
    sings: [f32; 1 + SINGERS],
    /// The note that is sung, and the one that comes out, if there is one.
    sung: Option<f32>,
    note: Option<f32>,
}
/// Listens, and decides what is to be sung.
struct Ear {
    low: Vec<f32>,
    looks: [(f32, f32); LOOKS],
    /// The number of the last look.
    last: i64,
    marks: Vec<Mark>,
    made: usize,
    next: f64,
    sung: bool,
    plans: Vec<Plan>,
    was: Option<Singing>,
    quiet: f32,
    drift: f64,
    held: Option<f32>,
    wait: f32,
}
/// A note while it lasts.
#[derive(Clone, Copy)]
struct Singing {
    /// The middle of what is sung, without its trembling. Smoothed twice, so that it keeps up with a voice that
    /// rises or falls.
    slow: [f32; 2],
    /// The note it goes to.
    note: f32,
    /// Slides from one note to the next.
    from: f32,
    slid: f32,
    fix: f32,
    since: f32,
    turn: f32,
    others: [f32; SINGERS],
}

fn pick(notes: u16, p: f32) -> f32 {
    let near = p.round() as i32;
    let ok = |k: &i32| notes >> k.rem_euclid(12) & 1 == 1;
    let all = (-7..=7).map(|d| near + d).filter(ok);
    all.min_by(|a, b| (*a as f32 - p).abs().total_cmp(&(*b as f32 - p).abs())).unwrap_or(near) as f32
}
/// The note `steps` of the scale above.
fn climb(notes: u16, from: f32, steps: i32) -> f32 {
    let mut k = from.round() as i32;
    let mut left = steps.abs();
    let mut most = 400;
    while left > 0 && most > 0 {
        k += steps.signum();
        left -= (notes >> k.rem_euclid(12) & 1) as i32;
        most -= 1;
    }
    k as f32
}

impl Ear {
    fn new() -> Ear {
        Ear {
            low: vec![0.0; KEEP],
            looks: [(0.0, 0.0); LOOKS],
            last: 0,
            marks: vec![Mark::default(); MARKS],
            made: 0,
            next: 0.0,
            sung: false,
            plans: vec![Plan::default(); 1024],
            was: None,
            quiet: 0.0,
            drift: 0.0,
            held: None,
            wait: 0.0,
        }
    }
    fn clear(&mut self) {
        self.low.fill(0.0);
        self.looks.fill((0.0, 0.0));
        self.marks.fill(Mark::default());
        self.plans.fill(Plan::default());
        (self.last, self.made, self.next, self.sung, self.was, self.quiet, self.drift) = (0, 0, 0.0, false, None, 0.0, 0.0);
        (self.held, self.wait) = (None, 0.0);
    }
    fn look(&mut self, number: i64, longest: usize, rate: f32) {
        let mut x = [0.0f32; LONGEST * 2 + 32];
        let x = &mut x[..longest * 2 + 32];
        let from = number as usize * HOP;
        if from < x.len() {
            return;
        }
        let from = from - x.len();
        x.iter_mut().enumerate().for_each(|(i, x)| *x = self.low[(from + i) % KEEP]);
        let loud = x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32;
        let new = if loud < 1e-7 { (0.0, 0.0) } else { wave_length(x, longest, rate) };
        self.looks[number as usize % LOOKS] = new;
        self.last = number;
    }
    /// The wave length at a moment and how sure it is. Single slips of an octave are ignored.
    fn long(&self, at: f64, longest: usize) -> (f32, f32) {
        // A look hears the middle of what it is given.
        let n = ((at + (longest + 16) as f64) / HOP as f64).clamp(2.0, (self.last - 1).max(2) as f64);
        let one = |n: i64| {
            let [a, b, c] = [n - 1, n, n + 1].map(|i| self.looks[i as usize % LOOKS]);
            let middle = |a: f32, b: f32, c: f32| a.max(b).min(a.min(b).max(c));
            let sure = middle(a.1, b.1, c.1);
            let even = middle(a.0, b.0, c.0);
            // The exact one, unless it is the odd one out.
            if (b.0 / even.max(1.0) - 1.0).abs() < 0.12 { (b.0, sure) } else { (even, sure) }
        };
        let (a, b, t) = (one(n as i64), one((n as i64 + 1).min(self.last - 1).max(2)), n.fract() as f32);
        if a.0 > 0.0 && b.0 > 0.0 && (a.0 / b.0 - 1.0).abs() < 0.2 {
            (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        } else if t < 0.5 {
            a
        } else {
            b
        }
    }
    /// Finds where the waves begin, up to `end`.
    fn mark(&mut self, end: f64, longest: usize, sure: f32) {
        if self.next < end - KEEP as f64 / 2.0 {
            self.next = end - KEEP as f64 / 2.0;
        }
        while self.next < end {
            let (long, is) = self.long(self.next, longest);
            let sung = is >= sure && long > 1.0;
            let mut m = Mark { at: self.next, long: LOOSE, sung };
            if sung {
                // The middle of its strength is a steady place in every wave.
                let half = (long * 0.5) as i64;
                let (mut re, mut im, mut all) = (0.0f32, 0.0f32, 1e-12f32);
                let (s1, c1) = (TAU / long).sin_cos();
                let (mut s, mut c) = (-(half as f32) * TAU / long).sin_cos();
                for i in -half..=half {
                    let v = self.low[(self.next as i64 + i).rem_euclid(KEEP as i64) as usize];
                    let e = v * v;
                    (re, im, all) = (re + e * c, im + e * s, all + e);
                    (s, c) = (s * c1 + c * s1, c * c1 - s * s1);
                }
                let clear = (re.hypot(im) / all).min(1.0);
                let off = im.atan2(re) / TAU * long;
                let by = if self.sung { 0.15 * clear } else if clear > 0.05 { 1.0 } else { 0.0 };
                m.at += (off * by) as f64;
                m.long = long as f64;
            }
            self.sung = sung;
            self.marks[self.made % MARKS] = m;
            self.made += 1;
            self.next = m.at + m.long;
        }
    }
    fn nearest(&self, at: f64) -> Mark {
        let mut best = Mark { at, long: LOOSE, sung: false };
        let mut off = f64::MAX;
        for i in (self.made.saturating_sub(MARKS - 1)..self.made).rev() {
            let m = self.marks[i % MARKS];
            let d = (m.at - at).abs();
            if d > off {
                break;
            }
            (best, off) = (m, d);
        }
        best
    }
    fn plan(&self, at: f64) -> &Plan {
        &self.plans[(at.max(0.0) as usize / SLICE) % self.plans.len()]
    }
    /// Decides about the moment `at`.
    fn decide(&mut self, at: f64, secs: f32, s: &VoiceSound, fx: &Voice, chord: &Chord, longest: usize, rate: f32) {
        let t = &s.tune;
        let (mut long, sure) = self.long(at, longest);
        let sung = sure >= t.sure && long > 1.0;
        self.drift += secs as f64;
        let mut plan = Plan::default();
        if sung && t.on && t.character == Character::Vintage {
            // Early machines looked less often.
            self.wait -= secs;
            match self.held {
                Some(l) if self.wait > 0.0 && (l / long - 1.0).abs() < 0.1 => long = l,
                _ => (self.held, self.wait) = (Some(long), 0.012),
            }
        }
        if !sung {
            self.quiet += secs;
            self.held = None;
            if self.quiet > 0.04 {
                self.was = None;
            }
            // What is left of a breath keeps the note.
            if let Some(w) = &self.was {
                plan.shift[0] = w.fix;
            }
            self.plans[(at.max(0.0) as usize / SLICE) % 1024] = plan;
            return;
        }
        self.quiet = 0.0;
        let p = 69.0 + 12.0 * (rate / long / t.reference).log2();
        let scale = fx.allowed();
        let fresh = self.was.is_none();
        let mut w = self.was.unwrap_or(Singing { slow: [p; 2], note: f32::NAN, from: f32::NAN, slid: 1.0, fix: 0.0, since: 0.0, turn: 0.0, others: [f32::NAN; SINGERS] });
        let near = |a: f32, secs: f32, long: f32| if long > 0.0 { a * (1.0 - (-secs / long).exp()) } else { a };
        w.slow[0] += near(p - w.slow[0], secs, 0.07);
        w.slow[1] += near(w.slow[0] - w.slow[1], secs, 0.07);
        if (p - w.slow[0]).abs() > 0.8 {
            w.slow = [p; 2];
        }
        let shaking = p - (2.0 * w.slow[0] - w.slow[1]);
        // The note it belongs to.
        let of_scale = pick(scale, p);
        let to = match t.by {
            Guide::Scale => Some(of_scale),
            Guide::Notes => {
                let fit = |h: &Held| {
                    let k = h.key as f32;
                    if t.exact { k } else { k + 12.0 * ((p - k) / 12.0).round() }
                };
                chord.list().iter().map(fit).min_by(|a, b| (a - p).abs().total_cmp(&(b - p).abs()))
            }
        };
        let left = to.is_none_or(|n| t.by == Guide::Scale && fx.leave >> (n as i32).rem_euclid(12) & 1 == 1);
        let mut note = to.unwrap_or(of_scale);
        let known = w.note.is_finite();
        let still = match t.by {
            Guide::Scale => scale >> (w.note as i32).rem_euclid(12) & 1 == 1,
            Guide::Notes => chord.list().iter().any(|h| if t.exact { h.key as f32 == w.note } else { (h.key as i32 - w.note as i32) % 12 == 0 }),
        };
        if known && still && (p - w.note).abs() < (p - note).abs() + t.stick * 2.0 {
            note = w.note;
        }
        if !known || note != w.note {
            let now = if known { w.from + (w.note - w.from) * w.slid } else { note };
            (w.from, w.note, w.slid) = (now, note, if known && t.glide > 0.0 { 0.0 } else { 1.0 });
            (w.since, w.turn) = (0.0, 0.0);
        }
        if w.slid < 1.0 {
            w.slid = (w.slid + secs / t.glide.max(1e-3)).min(1.0);
        }
        let goal = w.from + (w.note - w.from) * (w.slid * w.slid * (3.0 - 2.0 * w.slid));
        let mut want = if left { 0.0 } else { goal - p + t.natural * shaking };
        if t.character == Character::Warm {
            want *= want.abs() / (want.abs() + 0.06);
        }
        if t.on {
            w.fix += near(want * t.amount - w.fix, secs, t.speed * 0.4);
            if fresh && t.speed == 0.0 {
                w.fix = want * t.amount;
            }
        } else {
            w.fix = 0.0;
        }
        // Trembling that is added.
        w.since += secs;
        let grown = if s.vibrato.grow > 0.0 { ((w.since - s.vibrato.after) / s.vibrato.grow).clamp(0.0, 1.0) } else { (w.since >= s.vibrato.after) as i32 as f32 };
        let mut shake = 0.0;
        if grown > 0.0 {
            w.turn = (w.turn + s.vibrato.rate * secs).fract();
            shake = (w.turn * TAU).sin() * grown * s.vibrato.depth / 100.0;
        }
        let moved = if t.on { t.transpose + t.fine / 100.0 + shake } else { 0.0 };
        let mut lead = w.fix + moved;
        if t.on && t.character == Character::Vintage {
            lead = (lead * 20.0).round() / 20.0;
        }
        plan.shift[0] = lead;
        plan.sings[0] = 1.0;
        (plan.sung, plan.note) = (Some(p), Some(p + lead));
        // The others sing something that belongs to the same note.
        for (i, v) in s.voice.iter().enumerate() {
            let step = v.interval.round();
            let to = match v.by {
                Step::Scale => Some(climb(scale, w.note, step as i32) - w.note),
                Step::Halves => Some(step),
                Step::Notes => chord.list().get(i).map(|h| {
                    plan.sings[i + 1] = 1.0 - s.harmony.velocity * (1.0 - h.vel.min(1.0));
                    h.key as f32
                }),
            };
            let Some(to) = to.filter(|_| v.on) else {
                w.others[i] = f32::NAN;
                continue;
            };
            let o = &mut w.others[i];
            *o = if o.is_finite() { *o + near(to - *o, secs, s.harmony.glide * 0.35) } else { to };
            let own = if v.by == Step::Notes { *o - p + t.natural * shaking + shake } else { lead + *o };
            if v.by != Step::Notes {
                plan.sings[i + 1] = 1.0;
            }
            let sway = (self.drift * (0.31 + 0.13 * i as f64) + 0.27 * i as f64).fract() as f32;
            plan.shift[i + 1] = own + v.fine / 100.0 + s.harmony.loose * 0.14 * (sway * TAU).sin();
        }
        self.was = Some(w);
        self.plans[(at.max(0.0) as usize / SLICE) % 1024] = plan;
    }
}

/// A piece of the voice: it is laid down around `to` and comes from around `from`.
#[derive(Clone, Copy, Default)]
struct Piece {
    to: f64,
    from: f64,
    left: f64,
    right: f64,
    size: f64,
    gain: f32,
}
const PIECES: usize = 32;
/// One throat, for the lead or a voice of the harmony.
#[derive(Clone, Copy)]
struct Throat {
    on: bool,
    next: f64,
    left: f64,
    pieces: [Piece; PIECES],
    n: usize,
}
/// What a throat needs to know.
struct Song<'a> {
    ear: &'a Ear,
    sound: &'a [[f32; 2]],
    sinc: &'a [[f32; TAPS]],
    /// The moment that comes out next.
    at: f64,
    who: usize,
    late: f64,
    size: f32,
    follows: f32,
    breath: f32,
    character: Character,
}
const TAPS: usize = 12;
const FINE: usize = 256;
fn sinc() -> Vec<[f32; TAPS]> {
    (0..=FINE).map(|i| {
        let t = i as f64 / FINE as f64;
        let mut row = [0.0f64; TAPS];
        for (k, r) in row.iter_mut().enumerate() {
            let x = k as f64 - (TAPS / 2 - 1) as f64 - t;
            let w = (x / (TAPS / 2) as f64 * std::f64::consts::FRAC_PI_2).cos().max(0.0).powi(2);
            *r = if x.abs() < 1e-9 { 1.0 } else { (x * std::f64::consts::PI).sin() / (x * std::f64::consts::PI) * w };
        }
        let sum: f64 = row.iter().sum();
        row.map(|v| (v / sum) as f32)
    }).collect()
}
fn taps(sinc: &[[f32; TAPS]], t: f64) -> [f32; TAPS] {
    let x = t * FINE as f64;
    let i = (x as usize).min(FINE - 1);
    let f = (x - i as f64) as f32;
    let (a, b) = (&sinc[i], &sinc[i + 1]);
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * f)
}
fn read(sound: &[[f32; 2]], at: i64, w: &[f32; TAPS]) -> [f32; 2] {
    let first = (at - (TAPS / 2 - 1) as i64).rem_euclid(KEEP as i64) as usize;
    // Hardly ever across the end, and in one piece it is much faster.
    let near: [[f32; 2]; TAPS] = match sound.get(first..first + TAPS).and_then(|s| s.try_into().ok()) {
        Some(s) => s,
        None => std::array::from_fn(|k| sound[(first + k) % KEEP]),
    };
    let mut y = [[0.0f32; 2]; 2];
    for (k, (v, w)) in near.iter().zip(w).enumerate() {
        for c in 0..2 {
            y[k & 1][c] += v[c] * w;
        }
    }
    [y[0][0] + y[1][0], y[0][1] + y[1][1]]
}
impl Throat {
    const NEW: Throat = Throat { on: false, next: 0.0, left: LOOSE, pieces: [Piece { to: 0.0, from: 0.0, left: 1.0, right: 1.0, size: 1.0, gain: 0.0 }; PIECES], n: 0 };
    /// Adds what it sings to `out`.
    fn sing(&mut self, out: &mut [[f32; 2]], s: &Song) {
        let end = s.at + out.len() as f64;
        if !self.on || self.next < s.at - 4.0 * LOOSE {
            *self = Throat { on: true, next: s.at, ..Throat::NEW };
        }
        while self.next - self.left < end {
            let to = self.next;
            let source = to - s.late;
            let plan = s.ear.plan(source);
            let mark = s.ear.nearest(source);
            let near = (mark.at - source).abs() <= mark.long;
            let shift = plan.shift[s.who];
            let size = 2f32.powf((s.size + s.follows * shift) / 12.0).clamp(0.4, 2.5) as f64;
            let p = if mark.sung && near {
                let ratio = 2f64.powf(shift as f64 / 12.0).clamp(0.2, 5.0);
                let gap = mark.long / ratio;
                let mut reach = mark.long / size;
                let mut gain = (size / ratio).sqrt();
                if s.character == Character::Aggressive {
                    // Shorter pieces ring less, so every wave stands out.
                    reach *= 0.62;
                    gain *= 1.22;
                }
                self.next += gap;
                Piece { to, from: mark.at, left: self.left, right: reach, size, gain: gain as f32 * plan.sings[s.who].max(0.0) }
            } else {
                self.next += LOOSE;
                Piece { to, from: source, left: self.left, right: LOOSE, size, gain: if s.who == 0 { 1.0 } else { s.breath } }
            };
            self.left = p.right;
            if self.n == PIECES {
                self.pieces.copy_within(1.., 0);
                self.n -= 1;
            }
            self.pieces[self.n] = p;
            self.n += 1;
        }
        for p in &self.pieces[..self.n] {
            if p.gain == 0.0 {
                continue;
            }
            let first = ((p.to - p.left - s.at).ceil().max(0.0) as usize).min(out.len());
            let last = ((p.to + p.right - s.at).floor() + 1.0).clamp(0.0, out.len() as f64) as usize;
            let mut at = p.from + (s.at - p.to + first as f64) * p.size;
            // At its own speed the place between two frames stays the same.
            let still = (p.size == 1.0).then(|| taps(s.sinc, at.rem_euclid(1.0)));
            for (i, o) in out[..last.max(first)].iter_mut().enumerate().skip(first) {
                let u = s.at + i as f64 - p.to;
                let u = if u < 0.0 { u / p.left } else { u / p.right };
                let w = (0.5 + 0.5 * cosine(u as f32)) * p.gain;
                let k = at.floor();
                let v = if s.character == Character::Vintage && s.who == 0 {
                    let f = (at - k) as f32;
                    let [a, b] = [0, 1].map(|j| s.sound[(k as i64 + j).rem_euclid(KEEP as i64) as usize]);
                    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
                } else {
                    match &still {
                        Some(w) => read(s.sound, k as i64, w),
                        None => read(s.sound, k as i64, &taps(s.sinc, at - k)),
                    }
                };
                (o[0], o[1]) = (o[0] + v[0] * w, o[1] + v[1] * w);
                at += p.size;
            }
        }
        // Those that are over make room.
        let mut n = 0;
        for i in 0..self.n {
            if self.pieces[i].to + self.pieces[i].right > end {
                self.pieces[n] = self.pieces[i];
                n += 1;
            }
        }
        self.n = n;
    }
}
/// The cosine of half a turn times `u`, for -1 to 1.
fn cosine(u: f32) -> f32 {
    let x = u.abs().min(1.0);
    // Exactly opposite around the half, so that two that cross always add up to one.
    let (x, sign) = if x > 0.5 { (1.0 - x, -1.0) } else { (x, 1.0) };
    let z = (x * std::f32::consts::PI) * (x * std::f32::consts::PI);
    sign * (1.0 - z * (0.5 - z * (1.0 / 24.0 - z * (1.0 / 720.0 - z * (1.0 / 40320.0 - z / 3628800.0)))))
}

/// The places in `ways`.
const LEAD: usize = 0;
const TUNED: usize = 1;
const ROBOT: usize = 2;
const OUT: usize = 3;
const MIX: usize = 4;
const OTHERS: usize = 5;
const AIR: usize = OTHERS + 2 * SINGERS;
const WAYS: usize = AIR + 1;

pub struct Player {
    rate: f32,
    mover: Mover,
    ways: Glide,
    /// How many frames have come in.
    now: u64,
    dry: Vec<[f32; 2]>,
    sound: Vec<[f32; 2]>,
    key: Vec<[f32; 2]>,
    dull: Dull,
    cut: [[Svf; 2]; 2],
    sharp: [Svf; 2],
    loud: [f32; 2],
    hold: f64,
    ear: Ear,
    throats: [Throat; 1 + SINGERS],
    sinc: Vec<[f32; TAPS]>,
    keys: Keys,
    bands: Box<Bands>,
    talks: bool,
    hiss: [Svf; 1],
    hissing: [f32; 3],
    air: [Svf; 2],
    rng: Rng,
    down: [Down; 32],
    downs: usize,
    chords: Vec<Chord>,
    late: usize,
}
impl Player {
    pub fn new(rate: f32) -> Player {
        Player {
            rate,
            mover: Mover::new(),
            ways: Glide::default(),
            now: 0,
            dry: vec![[0.0; 2]; KEEP],
            sound: vec![[0.0; 2]; KEEP],
            key: vec![[0.0; 2]; KEEP],
            dull: Dull::default(),
            cut: Default::default(),
            sharp: Default::default(),
            loud: [0.0; 2],
            hold: 1.0,
            ear: Ear::new(),
            throats: [Throat::NEW; 1 + SINGERS],
            sinc: sinc(),
            keys: Keys::new(),
            bands: Bands::new(),
            talks: false,
            hiss: Default::default(),
            hissing: [0.0; 3],
            air: Default::default(),
            rng: Rng(0x2d4f_19b7),
            down: [Down::default(); 32],
            downs: 0,
            chords: vec![Chord::default(); KEEP / SLICE],
            late: 0,
        }
    }
    pub fn clear(&mut self) {
        for b in [&mut self.dry, &mut self.sound, &mut self.key] {
            b.fill([0.0; 2]);
        }
        self.chords.fill(Chord::default());
        (self.mover, self.ways, self.now, self.dull) = (Mover::new(), Glide::default(), 0, Dull::default());
        (self.cut, self.sharp, self.loud, self.hold) = (Default::default(), Default::default(), [0.0; 2], 1.0);
        self.ear.clear();
        self.throats = [Throat::NEW; 1 + SINGERS];
        self.keys.clear();
        self.bands.clear();
        (self.talks, self.hiss, self.hissing, self.air, self.downs) = (false, Default::default(), [0.0; 3], Default::default(), 0);
    }
    /// The notes that are down during the sound that comes next.
    pub fn hear(&mut self, notes: impl Iterator<Item = Down>) {
        self.downs = 0;
        for d in notes.take(self.down.len()) {
            self.down[self.downs] = d;
            self.downs += 1;
        }
    }
    pub fn run(&mut self, buf: &mut [[f32; 2]], fx: &Voice, s: &Scene) -> bool {
        let mut pos = s.pos;
        let late = fx.lateness();
        if late != self.late {
            // Everything is measured from there, so it begins anew.
            let down = self.downs;
            self.clear();
            (self.late, self.downs) = (late, down);
        }
        let mut done = 0;
        for part in buf.chunks_mut(SLICE) {
            self.mover.step(&fx.motion, part, self.rate, pos, s.ticks);
            let mut sound = fx.sound;
            fx.motion.bend(&self.mover.now, |to, by| {
                if let Some(k) = sound.knob(to) {
                    nudge(k, by);
                }
            });
            let mut chord = Chord::default();
            for d in &self.down[..self.downs] {
                if d.on < done + part.len() && d.off > done && chord.n < CHORD && !chord.list().iter().any(|h| h.key == d.key) {
                    chord.all[chord.n] = Held { key: d.key, vel: d.vel };
                    chord.n += 1;
                }
            }
            chord.all[..chord.n].sort_unstable_by_key(|h| h.key);
            let key = s.key.get(done..done + part.len()).unwrap_or(&[]);
            self.slice(part, &sound, fx, &chord, key);
            done += part.len();
            pos = pos.map(|p| p + s.ticks * part.len() as f64);
        }
        self.downs = 0;
        true
    }
    /// The note that is sung now and the one that comes out.
    pub fn notes(&self) -> [f32; 2] {
        let p = self.ear.plan(self.now as f64 - self.late as f64);
        [p.sung, p.note].map(|n| n.unwrap_or(f32::NAN))
    }
    /// Takes the sound in: without rumble and with softer sharp sounds.
    fn take(&mut self, buf: &[[f32; 2]], s: &VoiceSound, key: &[[f32; 2]]) {
        let w = &s.whole;
        let (cut, sharp) = (svf_g(w.low_cut, self.rate), svf_g(w.soften_from, self.rate));
        let slow = pole(60.0, self.rate as f64) as f32;
        let right = s.robot.on && s.robot.carrier == Carrier::Right;
        for (i, b) in buf.iter().enumerate() {
            let at = (self.now as usize + i) % KEEP;
            self.dry[at] = *b;
            self.key[at] = if right { [b[1]; 2] } else { key.get(i).copied().unwrap_or_default() };
            let mut v = if right { [b[0]; 2] } else { *b };
            if w.low_cut > 20.0 {
                for (c, v) in v.iter_mut().enumerate() {
                    *v = self.cut[0][c].pick(Filter::High, *v, cut, 1.848);
                    *v = self.cut[1][c].pick(Filter::High, *v, cut, 0.765);
                }
            }
            if w.soften > 0.0 {
                let parts = [0, 1].map(|c| self.sharp[c].run(v[c], sharp, 1.414));
                let hi = parts.map(|p| p.2);
                let now = [hi[0] * hi[0] + hi[1] * hi[1], v[0] * v[0] + v[1] * v[1]];
                for (l, n) in self.loud.iter_mut().zip(now) {
                    *l += (n - *l) * slow;
                }
                // Up to a tenth of the strength is ordinary treble.
                let over = (self.loud[0] / (self.loud[1] * 0.1 + 1e-9)).max(1.0);
                let g = over.powf(-0.8 * w.soften);
                if g < 1.0 {
                    v = parts.map(|(low, band, high)| low + 1.414 * g.sqrt() * band + g * high);
                }
            }
            self.sound[at] = v;
            let one = match w.listen {
                Ears::Both => (v[0] + v[1]) * 0.5,
                Ears::Left => v[0],
                Ears::Right => v[1],
            };
            self.ear.low[at] = self.dull.run(one, self.rate);
        }
    }
    fn slice(&mut self, buf: &mut [[f32; 2]], s: &VoiceSound, fx: &Voice, chord: &Chord, key: &[[f32; 2]]) {
        let (n, rate, late) = (buf.len(), self.rate, self.late);
        let longest = late / 3;
        self.take(buf, s, key);
        let hop = self.now as usize / HOP;
        self.chords[self.now as usize / SLICE % (KEEP / SLICE)] = *chord;
        self.now += n as u64;
        let at = self.now as f64 - n as f64 - late as f64;
        let robot = s.robot.on;
        let t = &s.tune;
        let tuned = t.on;
        let any = s.voice.iter().any(|v| v.on);
        let secs = n as f32 / rate;
        let looks = tuned || any || robot;
        if self.now as usize / HOP != hop {
            let number = (self.now as usize / HOP) as i64;
            if looks {
                self.ear.look(number, longest, rate);
            } else {
                self.ear.looks[number as usize % LOOKS] = (0.0, 0.0);
                self.ear.last = number;
            }
        }
        // Decides a little ahead, because pieces are laid down before their middle has come.
        let ahead = at + longest as f64;
        let then = self.chords[(ahead.max(0.0) as usize / SLICE) % (KEEP / SLICE)];
        if looks {
            self.ear.decide(ahead, secs, s, fx, &then, longest, rate);
            let end = self.now as f64 - (longest + 16 + HOP * 2) as f64;
            self.ear.mark(end.max(ahead), longest, t.sure);
        } else {
            self.ear.plans[(ahead.max(0.0) as usize / SLICE) % 1024] = Plan::default();
        }

        let w = &s.whole;
        let (mut lead, mut others, mut all) = (level(w.lead), level(s.harmony.level), if robot { s.robot.amount as f64 } else { 0.0 });
        match w.hear {
            Heard::Lead => (others, all) = (0.0, 0.0),
            Heard::Harmony => (lead, all) = (0.0, 0.0),
            Heard::Robot => (lead, others, all) = (0.0, 0.0, if robot { 1.0 } else { 0.0 }),
            _ => {}
        }
        let mut to = [0.0; WAYS];
        (to[LEAD], to[TUNED], to[ROBOT]) = (lead, tuned as i32 as f64, all);
        (to[OUT], to[MIX], to[AIR]) = (level(w.level), w.mix as f64, level(s.robot.air));
        for (i, v) in s.voice.iter().enumerate().filter(|v| v.1.on) {
            let g = level(v.level) * others;
            let p = (v.pan * s.harmony.spread) as f64;
            (to[OTHERS + i * 2], to[OTHERS + i * 2 + 1]) = (g * (1.0 - p.max(0.0)), g * (1.0 + p.min(0.0)));
        }
        let (mut g, grow) = self.ways.go(&to, n, rate as f64);
        let from = |i: usize| (at as i64 + i as i64).rem_euclid(KEEP as i64) as usize;

        let mut own = [[0.0f32; 2]; SLICE];
        let mut choir = [[0.0f32; 2]; SLICE];
        if tuned || g[TUNED] > 0.0 {
            let song = Song {
                ear: &self.ear, sound: &self.sound, sinc: &self.sinc, at, who: 0, late: 0.0, size: t.throat, follows: t.throat_follows, breath: 1.0, character: t.character,
            };
            self.throats[0].sing(&mut own[..n], &song);
            if t.character == Character::Warm {
                own[..n].iter_mut().flatten().for_each(|v| *v = tint(Character::Warm, *v as f64 * 1.5) as f32 / 1.5);
            }
        } else {
            self.throats[0].on = false;
        }
        for i in 0..SINGERS {
            let v = &s.voice[i];
            let ways = [OTHERS + i * 2, OTHERS + i * 2 + 1];
            if !v.on && ways.iter().all(|w| g[*w] == 0.0) {
                self.throats[i + 1].on = false;
                continue;
            }
            let loose = s.harmony.loose as f64 * [0.004, 0.009, 0.006, 0.012][i];
            let song = Song {
                ear: &self.ear,
                sound: &self.sound,
                sinc: &self.sinc,
                at,
                who: i + 1,
                late: ((v.late as f64 + loose) * rate as f64).round(),
                size: v.throat,
                follows: 0.0,
                breath: s.harmony.breath,
                character: t.character,
            };
            let mut one = [[0.0f32; 2]; SLICE];
            self.throats[i + 1].sing(&mut one[..n], &song);
            for (j, (o, c)) in one[..n].iter().zip(&mut choir).enumerate() {
                let m = (o[0] + o[1]) * 0.5;
                for side in 0..2 {
                    c[side] += m * (g[ways[side]] + grow[ways[side]] * (j + 1) as f64) as f32;
                }
            }
        }

        let mut synth = [[0.0f64; 2]; SLICE];
        let mut air = [[0.0f64; 2]; SLICE];
        if robot || g[ROBOT] > 0.0 {
            self.talks = true;
            self.talk(&mut synth[..n], &mut air[..n], s, fx, at);
        } else if std::mem::take(&mut self.talks) {
            self.bands.clear();
            self.keys.clear();
        }
        for (i, b) in buf.iter_mut().enumerate() {
            (0..WAYS).for_each(|k| g[k] += grow[k]);
            let dry = self.dry[from(i)].map(|v| v as f64);
            let plain = self.sound[from(i)];
            *b = std::array::from_fn(|c| {
                let l = if g[TUNED] == 0.0 { plain[c] as f64 } else { plain[c] as f64 + (own[i][c] as f64 - plain[c] as f64) * g[TUNED] };
                let mut y = l * g[LEAD] + choir[i][c] as f64;
                if g[ROBOT] > 0.0 {
                    y += (synth[i][c] + air[i][c] * g[AIR] - y) * g[ROBOT];
                }
                if w.hear == Heard::Carrier {
                    y = synth[i][c];
                }
                y *= g[OUT];
                y = dry[c] + (y - dry[c]) * g[MIX];
                (if w.hear == Heard::Changed { y - dry[c] } else { y }) as f32
            });
        }
    }
    /// Lets the synth speak.
    fn talk(&mut self, synth: &mut [Pair2], air: &mut [Pair2], s: &VoiceSound, fx: &Voice, at: f64) {
        let (n, r) = (synth.len(), &s.robot);
        let from = |i: usize| (at as i64 + i as i64).rem_euclid(KEEP as i64) as usize;
        let mut voice = [0.0f64; SLICE];
        for (i, v) in voice[..n].iter_mut().enumerate() {
            let f = self.sound[from(i)];
            *v = (f[0] + f[1]) as f64 * 0.5;
        }
        if r.carrier == Carrier::Synth {
            let chord = self.chords[(at.max(0.0) as usize / SLICE) % (KEEP / SLICE)];
            let note = self.ear.plan(at).note;
            self.keys.play(synth, &s.synth, chord.list(), note, s.tune.reference, self.rate);
        } else {
            for (i, v) in synth.iter_mut().enumerate() {
                *v = self.key[from(i)].map(|v| v as f64);
            }
        }
        // Where the voice hisses, so does the synth.
        let g = svf_g(3500.0, self.rate);
        let slow = pole(35.0, self.rate as f64) as f32;
        let much = (level(r.consonants) as f32).min(4.0);
        let high = svf_g(r.air_from, self.rate);
        for (i, v) in synth.iter_mut().enumerate() {
            let x = voice[i] as f32;
            let hi = self.hiss[0].pick(Filter::High, x, g, 1.4);
            self.hissing[0] += (hi * hi - self.hissing[0]) * slow;
            self.hissing[1] += (x * x - self.hissing[1]) * slow;
            if much > 0.0 {
                let share = self.hissing[0] / (self.hissing[1] + 1e-9);
                let is = ((share - 0.3) * 2.5).clamp(0.0, 1.0);
                let old = 1.0 - is * much.min(1.0);
                for v in v {
                    *v = *v * old as f64 + (self.rng.next() * is * much * 0.4) as f64;
                }
            }
            if r.air > -60.0 {
                let f = self.sound[from(i)];
                air[i] = [0, 1].map(|c| self.air[c].pick(Filter::High, f[c], high, 1.4) as f64);
            }
        }
        if s.whole.hear != Heard::Carrier {
            self.bands.run(&voice[..n], synth, r, &fx.levels, &fx.places, self.rate);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::check::*;
    use super::*;
    use serde_json::{Value, json};

    const RATE64: f64 = RATE as f64;
    fn fx(v: Value) -> Effect {
        set(FxKind::Voice, v)
    }
    /// Something like an open vowel, sung at `hz`, which may change in time.
    fn vowel(secs: f32, hz: impl Fn(f64) -> f64) -> Vec<[f32; 2]> {
        let mut r = Rng(3);
        let mut ph = 0.0f64;
        let mut z = [Svf::default(); 4];
        (0..(secs * RATE) as usize).map(|i| {
            let t = i as f64 / RATE64;
            let step = hz(t) / RATE64;
            ph = (ph + step).fract();
            let saw = 2.0 * ph as f32 - 1.0 - blep(ph as f32, step as f32) + r.next() * 0.01;
            let y: f32 = [(700.0, 0.1, 1.0), (1150.0, 0.09, 0.5), (2700.0, 0.06, 0.25), (3500.0, 0.06, 0.12)].iter().zip(&mut z).map(|((f, k, g), z)| z.pick(Filter::Band, saw, svf_g(*f, RATE), *k) * g).sum();
            [y * 0.25; 2]
        }).collect()
    }
    /// The pitch in the middle of each hundredth of a second, as a key number.
    fn sung(x: &[[f32; 2]]) -> Vec<f32> {
        let mut d = Dull::default();
        let low: Vec<f32> = x.iter().map(|v| d.run(v[0], RATE)).collect();
        low.windows(1312).step_by(480).map(|w| wave_length(w, 640, RATE)).map(|(l, s)| if s > 0.6 { 69.0 + 12.0 * (RATE / l / 440.0).log2() } else { f32::NAN }).collect()
    }
    fn late() -> usize {
        1920
    }
    fn cents(got: f32, want: f32, by: f32, what: &str) {
        assert!((got - want).abs() * 100.0 <= by, "{what}: {} cents off ({got})", (got - want) * 100.0);
    }
    fn hz(key: f64) -> f64 {
        440.0 * 2f64.powf((key - 69.0) / 12.0)
    }
    fn rms(x: &[[f32; 2]]) -> f64 {
        10.0 * (x.iter().map(|v| (v[0] as f64).powi(2)).sum::<f64>() / x.len() as f64).max(1e-20).log10()
    }
    /// How strong the sound is around a frequency, in dB, with a wide ear.
    fn around(x: &[[f32; 2]], hz: f32) -> f64 {
        let mut z = [Svf::default(); 2];
        let g = svf_g(hz, RATE);
        rms(&x.iter().map(|v| {
            let y = z[0].pick(Filter::Band, v[0], g, 0.3) * 0.3;
            [z[1].pick(Filter::Band, y, g, 0.3) * 0.3; 2]
        }).collect::<Vec<_>>())
    }

    #[test]
    fn the_pitch_is_heard_exactly() {
        for longest in [320usize, 640, 1200] {
            let low = RATE64 * 3.0 / (longest * 3) as f64 * 1.03;
            for i in 0..40 {
                let f = low * (1250.0 / low).powf(i as f64 / 39.0);
                let x = vowel(0.3, |_| f);
                let mut d = Dull::default();
                let y: Vec<f32> = x.iter().map(|v| d.run(v[0], RATE)).collect();
                let (l, sure) = wave_length(&y[8000..8000 + longest * 2 + 32], longest, RATE);
                let off = 1200.0 * (RATE64 / l as f64 / f).log2();
                assert!(off.abs() < 1.5 && sure > 0.8, "{f:.1} Hz with {longest}: {off:.2} cents, {sure}");
            }
        }
        let (_, sure) = wave_length(&noise(1312).iter().map(|v| v[0]).collect::<Vec<_>>(), 640, RATE);
        assert!(sure < 0.6, "noise {sure}");
    }

    #[test]
    fn a_melody_is_written_down() {
        // Four notes with a slide into the last, a pause, and one more with trembling.
        let notes = |t: f64| match t {
            t if t < 0.5 => 60.2,
            t if t < 1.0 => 64.1,
            t if t < 1.25 => 62.0,
            t if t < 1.33 => 62.0 + (t - 1.25) / 0.08 * 5.0,
            t if t < 2.0 => 67.0,
            t => 57.0 + 0.3 * (t * 5.5 * std::f64::consts::TAU).sin(),
        };
        let mut x = vowel(3.0, |t| hz(notes(t)));
        x[86400..100800].fill([0.0; 2]);
        let got = melody(&x, RATE, crate::voice::Lowest::Middle);
        let keys: Vec<_> = got.iter().map(|n| n.key).collect();
        assert_eq!(keys, [60, 64, 62, 67, 57], "{got:?}");
        for (n, at) in got.iter().zip([0.0, 0.5, 1.0, 1.31, 2.1]) {
            near(n.at, at, 0.04, "begins");
        }
        near(got[0].fine as f64, 20.0, 3.0, "fine");
        assert!(melody(&noise(48000), RATE, crate::voice::Lowest::Middle).is_empty());
    }

    #[test]
    fn a_new_one_only_comes_later() {
        let x = noise(20000);
        for v in [json!({}), json!({"tune.on": true, "tune.speed": 0.2, "tune.amount": 0.0}), json!({"mix": 0.0, "voice1.on": true})] {
            let y = play(&fx(v.clone()), &x, true);
            let off = (3000..20000).map(|i| (y[i][0] - x[i - late()][0]).abs().max((y[i][1] - x[i - late()][1]).abs())).fold(0.0, f32::max);
            assert!(off < 1e-5, "{v}: {off}");
        }
        // A sung note as well, if nothing is to be corrected.
        let x = vowel(1.0, |_| 187.3);
        let y = play(&fx(json!({"tune.on": true, "tune.amount": 0.0})), &x, true);
        near(rms(&y[20000..]), rms(&x[20000..]), 0.1, "loudness");
        cents(sung(&y)[60], sung(&x)[60], 0.6, "pitch");
    }

    #[test]
    fn it_puts_notes_in_tune() {
        for key in [40.0, 47.0, 55.0, 60.0, 67.0, 76.0, 83.0] {
            for off in [-0.4, -0.13, 0.27, 0.45] {
                let x = vowel(1.0, |_| hz(key + off));
                let y = sung(&play(&fx(json!({"tune.on": true, "tune.speed": 0.0})), &x, true));
                for p in &y[20..80] {
                    cents(*p, key as f32, 2.0, &format!("{key} {off}"));
                }
            }
        }
        let x = vowel(1.2, |_| hz(61.2));
        let at = |v: Value| {
            let mut all = json!({"tune.on": true, "tune.speed": 0.0});
            all.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
            sung(&play(&fx(all), &x, true))[80]
        };
        cents(at(json!({"tune.scale": "Major"})), 62.0, 2.0, "C major has no C sharp");
        cents(at(json!({"tune.scale": "Major", "tune.key": "A"})), 61.0, 2.0, "A major has one");
        cents(at(json!({"tune.scale": "Own", "notes.own": "F A"})), 65.0, 2.0, "own notes");
        cents(at(json!({"notes.leave": "C#"})), 61.2, 2.0, "left alone");
        cents(at(json!({"tune.amount": 0.5})), 61.1, 2.0, "half");
        cents(at(json!({"tune.transpose": 7, "tune.fine": -30})), 67.7, 2.0, "moved");
        cents(at(json!({"tune.transpose": -12})), 49.0, 2.0, "an octave down");
        cents(at(json!({"tune.reference": 432})), 62.0 + 12.0 * (432f32 / 440.0).log2(), 2.0, "another A");
        cents(at(json!({"tune.character": "Vintage"})), 61.0, 5.0, "vintage");
        cents(at(json!({"tune.character": "Aggressive"})), 61.0, 2.0, "aggressive");
        cents(at(json!({"tune.character": "Warm"})), 61.0, 6.0, "warm");
    }

    #[test]
    fn trembling_and_speed_do_what_they_say() {
        let x = vowel(3.0, |t| hz(60.3 + 0.3 * (t * 5.0 * std::f64::consts::TAU).sin()));
        let span = |v: Value| {
            let y = sung(&play(&fx(v), &x, true));
            let y = &y[150..270];
            let (lo, hi) = y.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
            (lo, hi, y.iter().sum::<f32>() / y.len() as f32)
        };
        let (lo, hi, _) = span(json!({"tune.on": true, "tune.speed": 0, "tune.natural": 0}));
        assert!(hi - lo < 0.08, "flat: {lo} to {hi}");
        let (lo, hi, middle) = span(json!({"tune.on": true, "tune.speed": 0, "tune.natural": 1}));
        assert!((0.4..0.65).contains(&(hi - lo)) && (middle - 60.0).abs() < 0.06, "natural: {lo} to {hi}, {middle}");
        let (lo, hi, middle) = span(json!({"tune.on": true, "tune.speed": 0.5, "tune.natural": 0}));
        assert!(hi - lo > 0.4 && (middle - 60.0).abs() < 0.05, "slow: {lo} to {hi}, {middle}");
        // Trembling that is added.
        let x = vowel(2.0, |_| hz(60.0));
        let y = sung(&play(&fx(json!({"tune.on": true, "vibrato.depth": 50, "vibrato.rate": 5, "vibrato.after": 0.5, "vibrato.grow": 0})), &x, true));
        let span = |y: &[f32]| y.iter().fold(f32::MIN, |a, v| a.max(*v)) - y.iter().fold(f32::MAX, |a, v| a.min(*v));
        assert!(span(&y[15..50]) < 0.05 && (0.85..1.05).contains(&span(&y[80..180])), "{} {}", span(&y[15..50]), span(&y[80..180]));
        // The time it takes.
        let x = vowel(1.5, |t| hz(if t < 0.7 { 60.0 } else { 62.4 }));
        for (speed, least, most) in [(0.0, 0.0, 0.03), (0.2, 0.1, 0.35)] {
            let y = sung(&play(&fx(json!({"tune.on": true, "tune.speed": speed, "tune.natural": 0})), &x, true));
            let from = 74;
            let there = (from..).find(|i| (y[*i] - 62.0).abs() < 0.05).unwrap() - from;
            let took = there as f32 * 0.01;
            assert!((least..=most).contains(&took), "{speed}: {took}");
        }
    }

    #[test]
    fn the_throat_stays_when_the_note_moves() {
        let x = vowel(1.2, |_| hz(55.0));
        let run = |v: Value| play(&fx(v), &x, true)[20000..].to_vec();
        let slope = |y: &[[f32; 2]]| around(y, 700.0) - around(y, 350.0);
        let up = run(json!({"tune.on": true, "tune.transpose": 5}));
        let real = slope(&vowel(1.2, |_| hz(60.0))[20000..]);
        near(slope(&up), real, 1.5, "a fourth up");
        let small = run(json!({"tune.on": true, "tune.throat": 12}));
        assert!(around(&small, 5400.0) > around(&x[20000..], 5400.0) + 6.0);
        cents(sung(&small)[20], 55.0, 3.0, "only the throat");
        for (t, s) in [(0, 0), (12, 0), (-12, 0), (7, 5), (0, -8), (0, 8), (-5, 0)] {
            for c in ["Clean", "Warm", "Vintage", "Aggressive"] {
                let y = run(json!({"tune.on": true, "tune.transpose": t, "tune.throat": s, "tune.character": c}));
                near(rms(&y), rms(&x[20000..]), 2.5, &format!("loudness of {t} {s} {c}"));
            }
        }
    }

    /// Plays with keys held from the start.
    fn with_keys(e: &Effect, x: &[[f32; 2]], keys: &[(u8, usize, usize)]) -> Vec<[f32; 2]> {
        let mut p = FxState::new(1, FxKind::Voice, RATE);
        let mut out = x.to_vec();
        for (i, b) in out.chunks_mut(128).enumerate() {
            let (from, to) = (i * 128, i * 128 + b.len());
            p.hear(keys.iter().filter(|k| k.1 < to && k.2 > from).map(|k| Down { channel: 0, key: k.0, vel: 1.0, on: k.1.saturating_sub(from), off: k.2 - from }));
            p.run(b, e, &Scene { rate: RATE, bpm: 125.0, pos: None, ticks: 0.004, key: &[] });
        }
        out
    }

    #[test]
    fn it_follows_played_notes() {
        let x = vowel(2.0, |_| hz(60.0));
        let e = fx(json!({"tune.on": true, "tune.by": "Notes", "tune.speed": 0, "notes.from": 0}));
        let y = sung(&with_keys(&e, &x, &[(64, 24000, 48000), (79, 48000, 72000)]));
        cents(y[40], 60.0, 2.0, "as sung");
        cents(y[80], 64.0, 2.0, "the first");
        cents(y[130], 55.0, 2.0, "the second, in the nearest octave");
        // Exactly in step with the notes, once the lateness is evened out.
        let from = (0..).find(|i| (y[*i] - 64.0).abs() < 0.1).unwrap() * 480 + 656;
        assert!((from as i64 - 24000 - late() as i64).abs() < 1000, "{from}");
        let e = fx(json!({"tune.on": true, "tune.by": "Notes", "tune.exact": true, "tune.speed": 0, "notes.from": 0}));
        cents(sung(&with_keys(&e, &x, &[(67, 0, 96000)]))[100], 67.0, 2.0, "exact");
    }

    #[test]
    fn harmony_is_in_the_key() {
        let x = vowel(1.5, |_| hz(64.0));
        let one = |v: Value, keys: &[(u8, usize, usize)]| {
            let mut all = json!({"voice1.on": true, "voice1.pan": 0, "hear": "Harmony", "harmony.loose": 0, "tune.scale": "Major", "tune.on": true, "tune.speed": 0});
            all.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
            let y = with_keys(&fx(all), &x, keys);
            (sung(&y)[90], rms(&y[40000..]))
        };
        let same = rms(&x[40000..]);
        cents(one(json!({}), &[]).0, 67.0, 2.0, "a third above E in C is G");
        cents(one(json!({"voice1.interval": 7}), &[]).0, 76.0, 2.0, "an octave");
        cents(one(json!({"voice1.interval": -2}), &[]).0, 60.0, 2.0, "below");
        cents(one(json!({"voice1.by": "Halves", "voice1.interval": 5}), &[]).0, 69.0, 2.0, "half notes");
        cents(one(json!({"voice1.by": "Notes", "notes.from": 0}), &[(62, 0, 72000)]).0, 62.0, 2.0, "played");
        assert!(one(json!({"voice1.by": "Notes", "notes.from": 0}), &[]).1 < -70.0);
        near(one(json!({"voice1.level": 0}), &[]).1, same, 2.5, "level");
        near(one(json!({"voice1.level": -10}), &[]).1, same - 10.0, 2.5, "level");
        let y = play(&fx(json!({"voice1.on": true, "voice1.pan": 1, "hear": "Harmony"})), &x, true);
        assert!(y[20000..].iter().all(|v| v[0] == 0.0) && peak(&y) > 0.01);
        // Without tuning they still belong to the voice.
        cents(one(json!({"tune.on": false}), &[]).0, 67.0, 3.0, "untuned");
    }

    #[test]
    fn the_robot_speaks() {
        let mut x = vowel(2.0, |_| hz(52.0));
        x[48000..].fill([0.0; 2]);
        let e = |v: Value| {
            let mut all = json!({"robot.on": true, "synth.play": "Fixed", "synth.note": 45, "robot.consonants": -60});
            all.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
            fx(all)
        };
        let base = play(&e(json!({})), &x, true);
        cents(sung(&base)[70], 45.0, 3.0, "the note of the synth");
        near(rms(&base[30000..48000]), rms(&x[30000..48000]), 1.0, "as loud");
        assert!(rms(&base[60000..]) < -60.0, "silent with the voice: {}", rms(&base[60000..]));
        // The vowel is still there.
        let slope = |y: &[[f32; 2]]| around(&y[30000..48000], 700.0) - around(&y[30000..48000], 1800.0);
        assert!(slope(&base) > 8.0, "{}", slope(&base));
        let turned = play(&e(json!({"robot.invert": true})), &x, true);
        assert!(slope(&turned) < slope(&base) - 6.0);
        for v in [
            json!({"robot.bands": 4}), json!({"robot.bands": 128}), json!({"robot.slope": "Gentle"}), json!({"robot.slope": "Sharp"}), json!({"robot.spacing": "Straight"}),
            json!({"robot.character": "Warm"}), json!({"robot.character": "Vintage"}), json!({"robot.character": "Aggressive"}), json!({"synth.copies": 7}), json!({"synth.pulse": 1, "synth.saw": 0}),
            json!({"robot.full": 0}), json!({"robot.full": 1}), json!({"robot.width": 0.3}), json!({"robot.width": 3}),
        ] {
            let y = play(&e(v.clone()), &x, true);
            near(rms(&y[30000..48000]), rms(&x[30000..48000]), 1.5, &format!("as loud with {v}"));
        }
        // Chords, and the voice's own note.
        let y = with_keys(&e(json!({"synth.play": "Notes", "notes.from": 0})), &x, &[(57, 0, 90000)]);
        cents(sung(&y)[70], 57.0, 3.0, "a played note");
        let y = play(&e(json!({"synth.play": "Voice", "synth.octave": 1})), &x, true);
        cents(sung(&y)[70], 64.0, 3.0, "an octave above the voice");
        // Holding a vowel.
        let mut p = FxState::new(1, FxKind::Voice, RATE);
        let mut out = x.clone();
        for (i, b) in out.chunks_mut(128).enumerate() {
            p.run(b, &e(json!({"robot.freeze": i * 128 > 40000})), &Scene { rate: RATE, bpm: 125.0, pos: None, ticks: 0.004, key: &[] });
        }
        near(rms(&out[70000..]), rms(&x[30000..48000]), 2.0, "held");
    }

    #[test]
    fn sharp_sounds_are_softened() {
        let hiss: Vec<_> = noise(48000);
        let y = play(&fx(json!({"soften": 1})), &hiss, true);
        assert!(around(&y[10000..], 9000.0) < around(&hiss[10000..], 9000.0) - 4.0);
        let x = vowel(1.0, |_| 200.0);
        let y = play(&fx(json!({"soften": 1})), &x, true);
        near(rms(&y[10000..]), rms(&x[10000..]), 0.3, "a vowel stays");
    }

    #[test]
    fn nothing_breaks() {
        torture(FxKind::Voice, 40, 8.0);
    }
}
