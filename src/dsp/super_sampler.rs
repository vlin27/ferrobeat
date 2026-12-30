//! The Sampler instrument. One player per channel. A note reads its recording straight, in pieces that keep
//! the pitch while the time changes, as a cloud of grains, or under a hand. Filters and distortion run at
//! twice the rate, and only when something needs them: a bare recording comes out as it went in. Nothing
//! here allocates after construction.

use super::bass::{Beat, Curve, Halve, Held, Hit, Wave1, distort, fall, soft, swept};
use super::super_synth::{FilterState, Pair, WIDE, chain, fract, sine};
use super::*;
use crate::bass::Character;
use crate::motion::{ENVS, Env, LFOS, MAX_LINKS, SOURCES, Source};
use crate::super_sampler::{Play, *};
use crate::super_synth::Voicing;
use std::sync::{Arc, LazyLock, Mutex};

const HELD: usize = 24;
const QUEUE: usize = 64;
/// How many layers can sound at once, with those that fade out because others took their place.
const NOTES: usize = 48;
/// Seconds in which the end of what plays always fades, so that no cut clicks.
const EDGE: f64 = 0.003;

// ---- Reading a recording ----

/// Points of the wave on each side that a Fine reading looks at.
const HALF: usize = 12;
const PHASES: usize = 512;
/// The curve that a point of the wave stands for, for whole steps and for finer ones.
struct Kernel {
    phases: Vec<[f32; HALF * 2]>,
    fine: Vec<f32>,
}
static KERNEL: LazyLock<Kernel> = LazyLock::new(|| {
    // A Kaiser window around the ideal curve.
    let bessel = |x: f64| {
        let (mut sum, mut t) = (1.0, 1.0);
        for k in 1..30 {
            t *= (x / 2.0 / k as f64).powi(2);
            sum += t;
        }
        sum
    };
    let w = |x: f64| {
        let part = x / HALF as f64;
        if part.abs() >= 1.0 {
            return 0.0;
        }
        let y = x * std::f64::consts::PI;
        let ideal = if y.abs() < 1e-9 { 1.0 } else { y.sin() / y };
        ideal * bessel(8.0 * (1.0 - part * part).sqrt()) / bessel(8.0)
    };
    let phases = (0..=PHASES).map(|p| {
        let f = p as f64 / PHASES as f64;
        let mut v: [f64; HALF * 2] = std::array::from_fn(|k| w(k as f64 - (HALF - 1) as f64 - f));
        // Steady sound keeps its level whatever the phase.
        let sum: f64 = v.iter().sum();
        v.iter_mut().for_each(|x| *x /= sum);
        v.map(|x| x as f32)
    });
    Kernel { phases: phases.collect(), fine: (0..=HALF * PHASES + 1).map(|i| w(i as f64 / PHASES as f64) as f32).collect() }
});

/// A recording made ready to play: also at half the rate, a quarter and so on for high notes, with the places
/// where something in it begins.
pub struct Rec {
    pub sound: Arc<Sample>,
    halves: Vec<Sample>,
    /// In frames.
    hits: Vec<f64>,
}
impl Rec {
    pub fn new(sound: Arc<Sample>) -> Rec {
        const N: i64 = 31;
        // Every other tap of a half-band filter is zero.
        let taps: Vec<(i64, f32)> = (-N..=N)
            .filter(|k| *k == 0 || k % 2 != 0)
            .map(|k| {
                let y = k as f64 * std::f64::consts::FRAC_PI_2;
                let w = 0.42 + 0.5 * (std::f64::consts::PI * k as f64 / (N + 1) as f64).cos() + 0.08 * (2.0 * std::f64::consts::PI * k as f64 / (N + 1) as f64).cos();
                (k, (if k == 0 { 0.5 } else { 0.5 * y.sin() / y } * w) as f32)
            })
            .collect();
        let mut halves: Vec<Sample> = vec![];
        for _ in 0..7 {
            let from = halves.last().unwrap_or(&sound);
            if from.frames.len() < 64 {
                break;
            }
            let get = |i: i64| usize::try_from(i).ok().and_then(|i| from.frames.get(i)).copied().unwrap_or([0.0; 2]);
            let one = |i: usize| {
                let mut y = [0.0; 2];
                for (k, h) in &taps {
                    let f = get(2 * i as i64 + k);
                    (y[0], y[1]) = (y[0] + f[0] * h, y[1] + f[1] * h);
                }
                y
            };
            let frames = (0..from.frames.len().div_ceil(2)).map(one).collect();
            halves.push(Sample { rate: from.rate * 0.5, frames });
        }
        let mono: Vec<f32> = sound.frames.iter().map(|f| f[0] + f[1]).collect();
        let hits = crate::stretch::starts(&mono, sound.rate, 0.6).into_iter().map(|h| h as f64).collect();
        Rec { sound, halves, hits }
    }
    pub fn secs(&self) -> f32 {
        self.sound.frames.len() as f32 / self.sound.rate
    }
}

/// The recordings of every channel of a song, for playing it without a window.
pub fn load_all(p: &Project) -> Result<Vec<Vec<Option<Arc<Rec>>>>, String> {
    let mut known = std::collections::HashMap::<&str, Arc<Rec>>::new();
    let mut all = vec![];
    for c in &p.channels {
        let mut own = vec![];
        if let Instrument::SuperSampler(s) = &c.instrument {
            for r in &s.recs {
                let path = r.set.path.as_str();
                if !path.is_empty() && !known.contains_key(path) {
                    known.insert(path, Arc::new(Rec::new(Arc::new(crate::files::load_audio(std::path::Path::new(path))?))));
                }
                own.push(known.get(path).cloned());
            }
        }
        all.push(own);
    }
    Ok(all)
}

/// The same recording played faster, and so higher, or slower.
pub fn at_speed(x: &Sample, speed: f64) -> Sample {
    let r = Rec::new(Arc::new(Sample { rate: x.rate, frames: x.frames.clone() }));
    let eye = Eye::new(&r, speed, Read::Fine);
    let n = (x.frames.len() as f64 / speed).round() as usize;
    Sample { rate: x.rate, frames: (0..n).map(|i| eye.read(i as f64 * speed)).collect() }
}

/// How a recording is read at some speed.
#[derive(Clone, Copy)]
struct Eye<'a> {
    from: &'a Sample,
    /// Frames of `from` for one of the recording.
    per: f64,
    /// How much wider than usual it looks, so that nothing too high to hear folds back.
    wide: f32,
    how: Read,
    kernel: &'a Kernel,
}
impl<'a> Eye<'a> {
    /// `speed` is in frames of the recording for each one that is wanted.
    fn new(r: &'a Rec, speed: f64, how: Read) -> Eye<'a> {
        let speed = speed.abs();
        let kernel = &*KERNEL;
        if how == Read::Raw || speed < 1.0 + 1e-6 || r.halves.is_empty() {
            return Eye { from: &r.sound, per: 1.0, wide: 1.0, how, kernel };
        }
        let level = (speed.log2() as usize).min(r.halves.len());
        let per = 0.5f64.powi(level as i32);
        let from = if level == 0 { &*r.sound } else { &r.halves[level - 1] };
        Eye { from, per, wide: ((speed * per) as f32).clamp(1.0, 2.0), how, kernel }
    }
    #[inline]
    fn read(&self, pos: f64) -> [f32; 2] {
        let pos = pos * self.per;
        let all = &self.from.frames;
        if pos < -(2.0 * HALF as f64) || pos > all.len() as f64 + 2.0 * HALF as f64 {
            return [0.0; 2];
        }
        match self.how {
            Read::Raw => usize::try_from(pos.floor() as i64).ok().and_then(|i| all.get(i)).copied().unwrap_or([0.0; 2]),
            Read::Smooth => self.from.at(pos),
            Read::Fine => {
                let i = pos.floor();
                let f = (pos - i) as f32;
                let i = i as i64;
                if self.wide > 1.001 {
                    return self.wider(i, f);
                }
                let p = f * PHASES as f32;
                let (a, b) = (&self.kernel.phases[p as usize], &self.kernel.phases[(p as usize + 1).min(PHASES)]);
                let t = p.fract();
                let w: [f32; HALF * 2] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
                let first = i - (HALF as i64 - 1);
                let (mut l, mut r) = ([0.0f32; HALF * 2], [0.0f32; HALF * 2]);
                if let Some(x) = usize::try_from(first).ok().and_then(|n| all.get(n..n + HALF * 2)) {
                    for k in 0..HALF * 2 {
                        (l[k], r[k]) = (x[k][0] * w[k], x[k][1] * w[k]);
                    }
                } else {
                    for k in 0..HALF * 2 {
                        let x = usize::try_from(first + k as i64).ok().and_then(|n| all.get(n)).copied().unwrap_or([0.0; 2]);
                        (l[k], r[k]) = (x[0] * w[k], x[1] * w[k]);
                    }
                }
                [l.iter().sum(), r.iter().sum()]
            }
        }
    }
    fn wider(&self, i: i64, f: f32) -> [f32; 2] {
        let reach = (HALF as f32 * self.wide) as i64;
        let per = PHASES as f32 / self.wide;
        let mut y = [0.0f32; 2];
        for k in 1 - reach..=reach {
            let Some(x) = usize::try_from(i + k).ok().and_then(|n| self.from.frames.get(n)) else { continue };
            let p = (k as f32 - f).abs() * per;
            let n = p as usize;
            let Some([a, b]) = self.kernel.fine.get(n..n + 2) else { continue };
            let w = a + (b - a) * p.fract();
            (y[0], y[1]) = (y[0] + x[0] * w, y[1] + x[1] * w);
        }
        [y[0] / self.wide, y[1] / self.wide]
    }
}

/// The part of a recording that a note plays, in frames. Places in it count from where it begins, also when it
/// plays backwards.
#[derive(Clone, Copy, Default)]
struct Span {
    from: f64,
    to: f64,
    back: bool,
    /// The loop, and over how many frames its seam blends.
    turn: [f64; 2],
    blend: f64,
    /// How alike the two sides of the seam are: 1 the same, 0 not at all.
    like: f32,
}
impl Span {
    #[inline]
    fn place(&self, u: f64) -> f64 {
        if self.back { self.to - 1.0 - u } else { self.from + u }
    }
    fn len(&self) -> f64 {
        self.to - self.from
    }
}

#[derive(Clone, Copy, Default)]
struct Grain {
    on: bool,
    at: f64,
    step: f64,
    /// Samples of it that are over, and how many it has.
    age: f32,
    long: f32,
    soft: f32,
    gain: [f32; 2],
}

/// Where a note is in its recording.
struct Needle {
    span: Span,
    /// The place in the span, and which way it goes in a loop that bounces.
    at: f64,
    way: f64,
    /// The pieces that keep the pitch: where the one that sounds is, the one that goes, how far the change
    /// between them is, and samples until the next.
    now: f64,
    old: f64,
    fade: [f32; 2],
    left: f64,
    grains: [Grain; GRAINS],
    next: f64,
    swing: f32,
    count: u32,
    hit: f64,
    /// Samples for which a hit has the stage to itself.
    alone: f64,
    /// The hand: its place in seconds, the speed of the motor, and how far along its path it is, 0 to 1.
    hand: f64,
    motor: f32,
    along: f64,
    over: f32,
    ended: bool,
}
impl Needle {
    fn new() -> Needle {
        Needle {
            span: Span::default(),
            at: 0.0,
            way: 1.0,
            now: 0.0,
            old: 0.0,
            fade: [1.0; 2],
            left: 0.0,
            grains: [Grain::default(); GRAINS],
            next: 0.0,
            swing: 0.0,
            count: 0,
            hit: -1.0,
            alone: 0.0,
            hand: 0.0,
            motor: 0.0,
            along: 0.0,
            over: 1.0,
            ended: false,
        }
    }
}

/// What a stretch of a note needs to know to read its recording.
struct Way<'a> {
    rec: &'a Rec,
    r: &'a Recording,
    k: &'a Knobs,
    paths: &'a [Path],
    /// Frames of the recording per sample at the pitch of the note.
    step: f64,
    /// Samples a second, and beats and steps of the song a sample.
    rate: f64,
    beats: f64,
    steps: f64,
    /// Whether the key is held, and which key it is, counted from the root.
    gate: bool,
    from_root: i32,
}

impl Needle {
    /// Whether this kind of playing goes to its own end instead of ending with the key.
    fn begin(&mut self, span: Span, w: &Way, later: f32) {
        *self = Needle::new();
        self.set(span, &w.rec.sound);
        self.at = span.len() * later as f64;
        self.now = self.at;
        let g = &w.k.grain;
        if w.k.sound.play == Play::Grains {
            let key = w.from_root as f64;
            let place = g.place as f64 + later as f64 + if g.key_to == KeyTo::Place { key / 24.0 } else { 0.0 };
            self.at = span.len() * if place > 1.0 && place.fract() > 0.0 { place.fract() } else { place.max(0.0) };
            if g.key_to == KeyTo::Hit && key > 0.0 {
                let n = w.rec.hits.iter().filter(|h| **h > span.from + self.at + w.rate * 0.01 && **h < span.to).nth(key as usize - 1);
                self.at = n.map_or(self.at, |h| h - span.from);
            }
            self.hit = self.at;
        }
        self.hand = w.k.scratch.hand as f64;
        self.motor = if w.k.scratch.spin_up > 0.0 { 0.0 } else { w.k.scratch.speed };
        if w.k.sound.play == Play::Scratch && w.k.scratch.by == Hand::Paths {
            self.at = self.path(w).map_or(0.0, |p| height(&p.moves, later) as f64 * span.len());
            self.along = later as f64;
            self.over = self.path(w).map_or(1.0, |p| height(&p.volume, later));
        }
    }
    /// Takes over a part of the recording that may have been changed.
    fn set(&mut self, span: Span, x: &Sample) {
        let was = self.span;
        self.span = span;
        if (was.turn, was.blend, was.from) == (span.turn, span.blend, span.from) {
            self.span.like = was.like;
        } else if span.blend > 1.0 {
            let get = |u: f64| usize::try_from(span.place(u) as i64).ok().and_then(|i| x.frames.get(i)).map_or(0.0, |f| f[0] + f[1]);
            let (mut ab, mut aa, mut bb) = (0.0, 1e-9, 1e-9);
            // Steps of uneven length, or a tone could hide between them.
            for i in 0..256 {
                let u = span.turn[1] - span.blend * (i as f64 * 0.618_034).fract();
                let (a, b) = (get(u), get(u - span.turn[1] + span.turn[0]));
                (ab, aa, bb) = (ab + a * b, aa + a * a, bb + b * b);
            }
            self.span.like = (ab / f32::sqrt(aa * bb)).max(0.0);
        }
    }
    fn path<'a>(&self, w: &Way<'a>) -> Option<&'a Path> {
        (!w.paths.is_empty()).then(|| &w.paths[w.from_root.rem_euclid(w.paths.len() as i32) as usize])
    }

    fn fill(&mut self, out: &mut Pair, m: usize, w: &Way, rng: &mut Rng) {
        match (w.k.sound.play, w.r.set.time) {
            (Play::Grains, _) => self.cloud(out, m, w, rng),
            (Play::Scratch, _) => self.scratch(out, m, w),
            (_, Fit::Stretch | Fit::Free) => self.pieces(out, m, w),
            _ => self.straight(out, m, w),
        }
    }
    /// How loud it is at a place in the span, from the fades at its ends.
    fn edges(&self, u: f64, w: &Way, looped: bool) -> f32 {
        let rate = w.rec.sound.rate as f64;
        let mut g = 1.0;
        let up = w.r.set.fade_in as f64 * rate;
        if u < up && w.k.sound.play == Play::Whole {
            g = (u / up).max(0.0) as f32;
        }
        if !looped {
            let own = if w.k.sound.play == Play::Whole { w.r.set.fade_out as f64 } else { 0.0 };
            let down = (own.max(EDGE) * rate).min(self.span.len() * 0.5).max(1.0);
            let left = self.span.len() - u;
            if left < down {
                g *= (left / down).max(0.0) as f32;
            }
        }
        g
    }
    fn loops(&self, w: &Way) -> Loops {
        let s = &w.r.set;
        if w.k.sound.play != Play::Whole || s.whole && !s.leaves || s.leaves && !w.gate { Loops::Off } else { s.looped }
    }

    fn straight(&mut self, out: &mut Pair, m: usize, w: &Way) {
        let mut step = w.step;
        if w.r.set.time == Fit::Tempo && w.r.set.bpm > 0.0 {
            step *= w.beats * w.rate * 60.0 / w.r.set.bpm.max(20.0) as f64;
        }
        let eye = Eye::new(w.rec, step, w.k.sound.read);
        let looped = self.loops(w);
        let [a, b] = self.span.turn;
        let long = b - a;
        if looped == Loops::Off {
            self.way = 1.0;
        }
        for i in 0..m {
            let u = self.at;
            if u >= self.span.len() {
                self.ended = true;
                break;
            }
            let mut y = eye.read(self.span.place(u));
            let blend = self.span.blend;
            if looped == Loops::Around && blend > 0.0 && u > b - blend {
                // The end of the loop gives way to what comes before its beginning.
                let t = ((u - (b - blend)) / blend) as f32;
                let (go, come) = ((1.0 - t).max(0.0), t.min(1.0));
                // So that it is as loud on the way as on both sides, however alike they are.
                let all = 1.0 / (go * go + come * come + 2.0 * self.span.like * go * come).sqrt();
                let (go, come) = (go * all, come * all);
                let z = eye.read(self.span.place(u - long));
                y = [y[0] * go + z[0] * come, y[1] * go + z[1] * come];
            }
            let g = self.edges(u, w, looped != Loops::Off);
            (out[0][i], out[1][i]) = (y[0] * g, y[1] * g);
            self.at += step * self.way;
            match looped {
                Loops::Around if self.at >= b => self.at -= long * ((self.at - b) / long).floor().max(0.0) + long,
                Loops::Bounce if self.at >= b && self.way > 0.0 => (self.at, self.way) = ((2.0 * b - self.at).max(a), -1.0),
                Loops::Bounce if self.at <= a && self.way < 0.0 => (self.at, self.way) = ((2.0 * a - self.at).min(b), 1.0),
                _ => {}
            }
        }
    }

    /// Where the recording should be after some samples more.
    fn onwards(&self, u: f64, m: f64, w: &Way) -> f64 {
        let own = w.rec.sound.rate as f64 / w.rate;
        let s = &w.r.set;
        if s.time == Fit::Free {
            return u + m * own / s.length as f64;
        }
        if s.bpm <= 0.0 && w.r.marks.is_empty() {
            return u + m * own;
        }
        let rate = w.rec.sound.rate as f64;
        let sec = self.span.place(u) / rate;
        let far = w.beats * m;
        if self.span.back { u + sec * rate - w.r.second(w.r.beat(sec) - far) * rate } else { u + w.r.second(w.r.beat(sec) + far) * rate - sec * rate }
    }
    /// Keeps the pitch while the time changes: short pieces, each from where the wave best continues the last.
    fn pieces(&mut self, out: &mut Pair, m: usize, w: &Way) {
        let step = w.step;
        let hop = w.k.sound.piece as f64 * w.rate * 0.5;
        let eye = Eye::new(w.rec, step, w.k.sound.read);
        let looped = self.loops(w);
        let [a, b] = self.span.turn;
        let ahead = self.onwards(self.at, m as f64, w);
        let per = (ahead - self.at) / m as f64;
        for i in 0..m {
            if self.left <= 0.0 {
                self.piece(per, hop, w);
            }
            if self.at >= self.span.len() {
                self.ended = true;
                break;
            }
            let mut y = eye.read(self.span.place(self.now));
            if self.fade[0] < 1.0 {
                let f = 0.5 - 0.5 * (self.fade[0] * PI).cos();
                let z = eye.read(self.span.place(self.old));
                y = [z[0] + (y[0] - z[0]) * f, z[1] + (y[1] - z[1]) * f];
                self.fade[0] += self.fade[1];
            }
            let g = self.edges(self.at, w, looped != Loops::Off);
            (out[0][i], out[1][i]) = (y[0] * g, y[1] * g);
            self.now += step;
            self.old += step;
            self.at += per;
            self.left -= 1.0;
            // A loop that bounces makes no sense when only the time moves, so both go round.
            if looped != Loops::Off && self.at >= b {
                self.at -= b - a;
                self.left = 0.0;
            }
        }
    }
    /// Chooses the next piece. `per` is how fast the recording should pass.
    fn piece(&mut self, per: f64, hop: f64, w: &Way) {
        let step = w.step;
        let (natural, want) = (self.now, self.at);
        let rate = w.rec.sound.rate as f64;
        let reach = (rate * 0.012).min(hop * step);
        let mut from = best(&w.rec.sound, &self.span, natural, want, reach, (hop * step).min(rate * 0.012) as i64);
        let (mut fade, mut long) = (hop, hop);
        let near = w.rate * 0.002;
        if w.k.sound.sharp_hits && !self.span.back && per > 0.0 && ((per / step - 1.0).abs() > 0.005 || (natural - want).abs() > rate * 0.0005) {
            let past = self.span.from + natural.max(want);
            let i = w.rec.hits.partition_point(|h| *h <= past + 1.0);
            if let Some(h) = w.rec.hits.get(i).map(|h| h - self.span.from).filter(|h| *h < self.span.len()) {
                let t = (h - want) / per;
                if natural.max(from) + hop * step >= h - near * step || hop >= t - near {
                    // Lead it in by itself, exactly on time, before the last piece can run into it.
                    fade = ((h - natural) / step - near).min(t - near).clamp(near * 0.5, hop);
                    from = h - t * step;
                    long = t + hop;
                }
            }
        }
        self.old = natural;
        self.now = from;
        self.fade = if from == natural { [1.0; 2] } else { [0.0, (1.0 / fade) as f32] };
        self.left = long;
    }

    fn cloud(&mut self, out: &mut Pair, m: usize, w: &Way, rng: &mut Rng) {
        let g = &w.k.grain;
        let own = w.rec.sound.rate as f64 / w.rate;
        let len = self.span.len();
        let mut chance = || rng.next();
        for i in 0..m {
            if self.next <= 0.0 && !self.ended {
                let long = (g.size as f64 * w.rate) as f32;
                let mut gap = if g.sync { g.steps as f64 / w.steps.max(1e-9) } else { long as f64 / g.dense as f64 };
                gap *= 1.0 + 0.95 * g.sway as f64 * (self.swing * TAU).sin() as f64;
                // More than there is room for would only cut each other off.
                gap = gap.max(long as f64 / (GRAINS - 2) as f64).max(1.0);
                self.next += gap;
                let mut one = Grain { on: true, at: self.at, step: w.step, age: 0.0, long, soft: g.soft, gain: [1.0; 2] };
                let hit = g.keep_hits.then(|| self.passed(w)).flatten();
                if let Some(h) = hit {
                    one.at = h;
                    one.long = (g.hit_hold as f64 * w.rate) as f32;
                    one.soft = 0.02;
                    self.alone = one.long as f64 * 0.8;
                    self.grains.iter_mut().for_each(|x| x.long = x.long.min(x.age + w.rate as f32 * 0.004));
                } else if self.alone > 0.0 {
                    one.on = false;
                } else {
                    if g.spray > 0.0 {
                        one.at += (chance() * g.spray) as f64 * w.rec.sound.rate as f64;
                    }
                    let mut up = g.pitch + chance() * g.spray_pitch;
                    if chance() * 0.5 + 0.5 < g.octaves {
                        up += 12.0;
                    }
                    one.step *= 2f64.powf(up as f64 / 12.0);
                    if chance() * 0.5 + 0.5 < g.backwards {
                        one.at += one.step * long as f64;
                        one.step = -one.step;
                    }
                    let quiet = 1.0 - g.spray_level * (chance() * 0.5 + 0.5);
                    let side = if self.count % 2 == 0 { g.sides } else { -g.sides };
                    let pan = (side + chance() * g.spray_side).clamp(-1.0, 1.0);
                    // As many as sound at once share the room, half as if they were one sound and half as if they were not.
                    let many = (long as f64 / gap).max(1.0) as f32;
                    let even = quiet * many.powf(-0.7);
                    one.gain = [even * (1.0 - pan.max(0.0)), even * (1.0 + pan.min(0.0))];
                }
                self.count += 1;
                if one.on {
                    let to = self.grains.iter().position(|x| !x.on).unwrap_or(0);
                    self.grains[to] = one;
                }
            }
            self.next -= 1.0;
            self.alone -= 1.0;
            self.at += own * g.speed as f64;
            if self.at >= len || self.at < 0.0 {
                if g.loops {
                    self.at = self.at.rem_euclid(len.max(1.0));
                    self.hit = self.at - 1.0;
                } else {
                    self.at = self.at.clamp(0.0, len);
                    self.ended = true;
                }
            }
            (out[0][i], out[1][i]) = (0.0, 0.0);
        }
        self.swing = (self.swing + g.sway_rate * m as f32 / w.rate as f32).fract();
        for x in self.grains.iter_mut().filter(|x| x.on) {
            let eye = Eye::new(w.rec, x.step, w.k.sound.read);
            for i in 0..m {
                if x.age >= x.long {
                    x.on = false;
                    break;
                }
                let t = x.age / x.long;
                let e = (t.min(1.0 - t) / x.soft).min(1.0);
                let e = 0.5 - 0.5 * (e * PI).cos();
                let y = eye.read(self.span.place(x.at));
                out[0][i] += y[0] * e * x.gain[0];
                out[1][i] += y[1] * e * x.gain[1];
                x.at += x.step;
                x.age += 1.0;
            }
        }
    }
    /// The last hit it moved over since the last grain, as a place in the span.
    fn passed(&mut self, w: &Way) -> Option<f64> {
        let (a, b) = (self.span.from + self.hit, self.span.from + self.at);
        let before = std::mem::replace(&mut self.hit, self.at);
        if self.span.back || self.at <= before {
            return None;
        }
        // A little ahead, so that the hit is not already over.
        let ahead = w.k.grain.size as f64 * w.rec.sound.rate as f64 / w.k.grain.dense as f64;
        let i = w.rec.hits.partition_point(|h| *h < a + ahead);
        w.rec.hits.get(i).filter(|h| **h < b + ahead).map(|h| h - self.span.from)
    }

    fn scratch(&mut self, out: &mut Pair, m: usize, w: &Way) {
        let s = &w.k.scratch;
        let rate = w.rec.sound.rate as f64;
        let len = self.span.len();
        let secs = m as f64 / w.rate;
        let follow = 1.0 - (-secs / s.smooth as f64).exp();
        let before = self.at;
        let mut loud = 1.0;
        if s.by == Hand::Paths {
            let Some(p) = self.path(w) else {
                self.ended = true;
                return;
            };
            let long = if p.set.sync { p.set.steps as f64 / w.steps.max(1e-9) } else { p.set.secs as f64 * w.rate };
            self.along += m as f64 / long * s.speed as f64;
            if !(0.0..=1.0).contains(&self.along) {
                if p.set.again && w.gate {
                    self.along = self.along.rem_euclid(1.0);
                } else {
                    self.ended = true;
                    self.along = self.along.clamp(0.0, 1.0);
                }
            }
            let to = height(&p.moves, self.along as f32) as f64 * len;
            // The finest line is followed exactly.
            self.at += (to - self.at) * if s.smooth <= 0.001 { 1.0 } else { follow };
            loud = height(&p.volume, self.along as f32);
        } else {
            let goal = if w.gate { s.speed } else { 0.0 };
            let ramp = if w.gate { s.spin_up } else { s.spin_down };
            let far = if ramp > 0.0 { secs as f32 / ramp * s.speed.abs().max(0.1) } else { f32::INFINITY };
            self.motor += (goal - self.motor).clamp(-far, far);
            let moved = (s.hand as f64 - self.hand) * follow;
            self.hand += moved;
            self.at += (moved + self.motor as f64 * w.step * w.rate / rate * secs * (1.0 - s.grip as f64)) * rate;
            if self.at >= len && self.motor > 0.0 && moved <= 0.0 && !(w.r.set.looped != Loops::Off) {
                self.ended = true;
            }
            if w.r.set.looped != Loops::Off {
                let turned = self.at.rem_euclid(len.max(1.0));
                if turned != self.at {
                    self.old = before + (turned - self.at);
                    self.at = turned;
                }
            }
        }
        let before = if (self.at - before).abs() > len * 0.5 { self.at } else { before };
        let per = (self.at - before) / m as f64;
        let eye = Eye::new(w.rec, per, w.k.sound.read);
        // The crossfader takes about a millisecond, or it would click.
        let ease = 1.0 - (-1.0 / (0.0004 * w.rate as f32)).exp();
        // A record that hardly moves makes no sound, whatever its groove holds there.
        let still = (per.abs() * w.rate / rate / 0.02).min(1.0) as f32;
        for i in 0..m {
            let u = before + per * i as f64;
            self.over += (loud * still - self.over) * ease;
            let y = eye.read(self.span.place(u));
            let g = self.over * if u < 0.0 || u > len { 0.0 } else { 1.0 };
            (out[0][i], out[1][i]) = (y[0] * g, y[1] * g);
        }
    }
}

/// The place near `want` where the wave looks most like it does at `natural`.
fn best(x: &Sample, span: &Span, natural: f64, want: f64, reach: f64, size: i64) -> f64 {
    if (natural - want).abs() < 1.0 {
        return natural;
    }
    let get = |u: i64| {
        let f = usize::try_from(span.place(u as f64) as i64).ok().and_then(|i| x.frames.get(i)).copied().unwrap_or([0.0; 2]);
        f[0] + f[1]
    };
    const N: usize = 96;
    let each = (size / N as i64).max(1);
    let home = natural.round() as i64;
    let a: [f32; N] = std::array::from_fn(|i| get(home + i as i64 * each));
    let like = |at: i64| {
        let (mut ab, mut bb) = (0.0, 1e-9);
        for (i, p) in a.iter().enumerate() {
            let q = get(at + i as i64 * each);
            ab += p * q;
            bb += q * q;
        }
        ab / f32::sqrt(bb)
    };
    // Going straight on is flawless, so it wins whenever it is close enough.
    let (mut top, mut at) = if (natural - want).abs() <= reach { (like(home), natural) } else { (f32::MIN, want) };
    let (mid, far) = (want.round() as i64, reach as i64);
    for i in (mid - far..=mid + far).step_by(5) {
        let v = like(i);
        if v > top * 1.0001 + 1e-9 {
            (top, at) = (v, i as f64);
        }
    }
    if at != natural {
        let near = at as i64;
        for i in near - 4..=near + 4 {
            let v = like(i);
            if v > top {
                (top, at) = (v, i as f64);
            }
        }
    }
    at
}

// ---- Notes ----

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
    moves: bool,
    after: bool,
}
impl Pulls {
    fn new(s: &SuperSampler) -> Pulls {
        let mut p = Pulls { list: [None; MAX_LINKS], n: 0, moves: false, after: false };
        for l in s.motion.links.iter().take(MAX_LINKS) {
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

/// One recording that sounds for a note.
struct Note {
    on: bool,
    key: u8,
    live: bool,
    gate: bool,
    left: f64,
    /// Which note it belongs to; its layers have the same number.
    age: u64,
    rec: usize,
    slice: Option<usize>,
    /// Which sound it reads, to notice when another takes its place.
    sound: usize,
    /// How much of it plays at this key and touch.
    share: f32,
    cut: u8,
    vel: f32,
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
    odd: [f32; 3],
    vibrato: f32,
    volume: Curve,
    env: [Curve; ENVS],
    lfo: [Wave1; LFOS],
    now: [f32; SOURCES],
    amp: f32,
    kill: f32,
    fresh: bool,
    needle: Needle,
    filters: [FilterState; FILTERS],
    /// What the character of the recording remembers, for each side.
    old: [[f32; 3]; 2],
    held: [f32; 2],
    hold: f32,
    ring: f32,
    shade: [[f32; 2]; 2],
    rng: Rng,
}

/// What a note needs to know about its instrument.
struct Around<'a> {
    s: &'a SuperSampler,
    recs: &'a [Option<Arc<Rec>>],
    pulls: &'a Pulls,
    play: &'a Beat,
    lfo: &'a [f32; LFOS],
    wide: bool,
}

impl Note {
    fn new(i: u32) -> Note {
        Note {
            on: false,
            key: 0,
            live: false,
            gate: false,
            left: 0.0,
            age: 0,
            rec: 0,
            slice: None,
            sound: 0,
            share: 1.0,
            cut: 0,
            vel: 0.0,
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
            odd: [0.0; 3],
            vibrato: 0.0,
            volume: Curve::default(),
            env: Default::default(),
            lfo: Default::default(),
            now: [0.0; SOURCES],
            amp: 0.0,
            kill: 1.0,
            fresh: true,
            needle: Needle::new(),
            filters: [FilterState::new(), FilterState::new()],
            old: [[0.0; 3]; 2],
            held: [0.0; 2],
            hold: 1.0,
            ring: 0.0,
            shade: [[0.0; 2]; 2],
            rng: Note::seed(i),
        }
    }
    fn seed(i: u32) -> Rng {
        Rng(0x0DD_BA11 ^ (i + 1).wrapping_mul(2_654_435_761) | 1)
    }
    fn begin(&mut self, s: &SuperSampler) {
        (self.since, self.swept, self.bent) = (0.0, 0.0, 0.0);
        self.random = self.rng.next() * 0.5 + 0.5;
        self.odd = std::array::from_fn(|_| self.rng.next());
        self.filters.iter_mut().for_each(FilterState::clear);
        (self.old, self.amp, self.vibrato, self.held, self.hold, self.ring) = ([[0.0; 3]; 2], 0.0, 0.0, [0.0; 2], 1.0, 0.0);
        self.shade = [[0.0; 2]; 2];
        (self.volume, self.env) = Default::default();
        self.now = [0.0; SOURCES];
        self.now[Source::Sweep as usize] = if self.feel.sweep < 0.0 && s.knobs.sound.sweep_round == 0.0 { 1.0 } else { 0.0 };
        for (w, l) in self.lfo.iter_mut().zip(&s.motion.lfo) {
            *w = Wave1 { at: if l.free { w.at } else { 0.0 }, rnd: [self.rng.next(), self.rng.next()] };
        }
        (self.on, self.gate, self.kill, self.fresh) = (true, true, 1.0, true);
    }
    fn look(&mut self, s: &SuperSampler) {
        let m = &s.motion;
        self.now[Source::Always as usize] = 1.0;
        self.now[Source::Macro1 as usize..][..m.macros.len()].copy_from_slice(&m.macros);
        self.now[Source::PadX as usize] = m.pad[0];
        self.now[Source::PadY as usize] = m.pad[1];
        self.now[Source::Velocity as usize] = self.vel;
        self.now[Source::Key as usize] = ((self.pitch - 24.0) / 72.0).clamp(0.0, 1.0);
        self.now[Source::Random as usize] = self.random;
    }
    /// What of the recording it plays.
    fn part(&self, r: &Recording, x: &Rec) -> Span {
        let rate = x.sound.rate as f64;
        let all = x.sound.frames.len() as f64;
        let s = &r.set;
        let (mut from, mut to) = (s.start as f64 * all, s.end as f64 * all);
        let mut back = s.reverse;
        if let Some(i) = self.slice {
            let (a, b) = r.part(i, x.secs());
            (from, to) = (a as f64 * rate, b as f64 * rate);
            let edge = to;
            if s.run_on {
                to = (s.end as f64 * all).max(to);
            }
            if let Some(d) = r.slices.get(i) {
                let long = edge - from;
                back ^= d.reverse;
                if back { to -= long * d.begin as f64 } else { from += long * d.begin as f64 }
                if d.length < 1.0 {
                    let long = (edge - from).max(1.0) * d.length as f64;
                    if back { from = (to - long).max(from) } else { to = from + long }
                }
            }
        }
        to = to.max(from + 1.0).min(all.max(from + 1.0));
        let (a, b) = (s.loop_from as f64 * all, s.loop_to as f64 * all);
        let len = to - from;
        let mut turn = if back { [to - b, to - a] } else { [a - from, b - from] };
        turn[1] = turn[1].clamp(2.0f64.min(len), len);
        turn[0] = turn[0].clamp(0.0, turn[1] - 1.0);
        // The blend needs sound before the loop. Without any, a short dip hides the seam.
        let before = if back { all - to + turn[0] } else { from + turn[0] };
        let blend = (s.loop_fade as f64 * rate).min(before.max(rate * 0.002)).min(turn[1] - turn[0]).max(1.0);
        let blend = if s.loop_fade > 0.0 { blend } else { 0.0 };
        Span { from, to, back, turn, blend, like: 0.0 }
    }

    /// Adds at most `SLICE` frames, in which nothing starts or ends.
    fn stretch(&mut self, out: &mut Pair, n: usize, at: &Around) {
        let s = at.s;
        let (Some(r), Some(Some(x))) = (s.recs.get(self.rec), at.recs.get(self.rec)) else {
            self.on = false;
            return;
        };
        if self.sound != Arc::as_ptr(x) as usize || x.sound.frames.is_empty() {
            self.on = false;
            return;
        }
        let m = if at.wide { n * 2 } else { n };
        let dt = n as f32 / at.play.rate;
        let ticks = at.play.ticks * n as f64;
        let rate = at.play.rate * if at.wide { 2.0 } else { 1.0 };
        self.look(s);
        let mut turned;
        let mut k = &s.knobs;
        if at.pulls.n > 0 {
            turned = *k;
            at.pulls.turn(&mut turned, &self.now);
            k = &turned;
        }
        let d = &k.sound;
        // Some go on by themselves after the key.
        let hand = d.play == Play::Scratch && k.scratch.by == Hand::Hand;
        let runs_down = hand && k.scratch.spin_down > 0.0 && !self.gate && self.needle.motor.abs() > 1e-3;
        let own_end = match d.play {
            Play::Whole => r.set.whole || r.set.leaves && r.set.looped != Loops::Off,
            Play::Slices => r.set.whole,
            _ => runs_down,
        };
        if !self.gate && !own_end {
            self.volume.stop();
        }
        if !self.gate {
            self.env.iter_mut().for_each(Curve::stop);
            self.filters.iter_mut().for_each(|f| f.env.stop());
        }
        let release = (d.release * self.feel.release).clamp(0.001, 60.0);
        let first = self.fresh && d.attack <= 0.001;
        let attack = if d.attack <= 0.001 { 0.0 } else { d.attack };
        self.volume.step(&Env { attack, hold: d.hold, decay: d.decay, sustain: d.sustain, release, ..Env::default() }, dt);
        if first {
            self.volume.now = 1.0;
        }
        for (f, s) in self.filters.iter_mut().zip(&k.filter) {
            f.env.step(&Env { attack: s.attack, decay: s.decay, sustain: s.sustain, release: s.release, ..Env::default() }, dt);
        }
        self.now[Source::Volume as usize] = self.volume.now;
        self.now[Source::Filter as usize] = self.filters[0].env.now;
        let (envs, lfos) = if at.pulls.moves { s.motion.bent(&self.now) } else { (s.motion.env, s.motion.lfo) };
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
        self.swept += ticks as f32 / STEP as f32;
        self.bent = (self.bent + ticks / self.span.max(1.0)).min(1.0);
        let goal = swept(self.feel.sweep, self.swept, d.sweep_round);
        let up = &mut self.now[Source::Sweep as usize];
        *up += (goal - *up).clamp(-dt / 0.005, dt / 0.005);
        let up = *up;
        if at.pulls.n > 0 {
            turned = s.knobs;
            at.pulls.turn(&mut turned, &self.now);
            k = &turned;
        }
        let d = &k.sound;
        let cut = self.slice.and_then(|i| r.slices.get(i));

        // The pitch, in the middle of the stretch.
        let far = self.slide * n as f32;
        let from = self.pitch;
        self.pitch += (self.goal - self.pitch).clamp(-far, far);
        let key = (from + self.pitch) * 0.5;
        let mut by = at.play.pitch + d.tune + r.set.semi + r.set.fine / 100.0 + cut.map_or(0.0, |c| c.tune) + d.sweep_pitch * up + self.feel.bend * self.bent as f32;
        if d.pitch_start != 0.0 {
            by += d.pitch_start * fall(self.since / d.pitch_time);
        }
        if d.vibrato > 0.0 {
            let ready = if d.vibrato_delay > 0.0 { ((self.since - d.vibrato_delay) / 0.3).clamp(0.0, 1.0) } else { 1.0 };
            by += (self.vibrato * TAU).sin() * d.vibrato / 100.0 * ready;
            self.vibrato = (self.vibrato + d.vibrato_rate * dt).fract();
        }
        by += d.drift * self.odd[0] * 0.2;
        let tracks = match d.play {
            // The keys choose something else.
            Play::Slices => false,
            Play::Scratch => k.scratch.by == Hand::Hand,
            Play::Grains => k.grain.key_to == KeyTo::Pitch,
            Play::Whole => true,
        };
        let own = key - self.key as f32;
        by += if tracks { (key - r.set.root.round()) * r.set.track } else { own };
        self.since += dt;

        // How loud.
        let kill = self.kill;
        if kill < 1.0 {
            self.kill = (kill - dt / 0.004).max(0.0);
        }
        let mut amp = [self.amp, self.volume.now * self.kill.min(1.0)];
        if let Some(c) = cut {
            if c.attack > 0.0 {
                amp[1] *= (self.since / c.attack).min(1.0);
            }
            if c.fade > 0.0 {
                amp[1] *= fall(self.since / c.fade);
            }
            if !c.on {
                amp[1] = 0.0;
            }
        }
        if first && cut.is_none_or(|c| c.attack <= 0.0) {
            amp[0] = amp[1];
        }
        self.amp = amp[1];
        let level = d.level + r.set.level + cut.map_or(0.0, |c| c.level) + d.drift * self.odd[1] * 1.0;
        let muted = r.set.level <= -60.0 || cut.is_some_and(|c| c.level <= -60.0) || !r.set.on;
        let gain = if muted { 0.0 } else { db(level) * (1.0 - d.velocity * (1.0 - self.vel)) * self.share };

        // The recording itself.
        let way = Way {
            rec: x,
            r,
            k,
            paths: &s.paths,
            step: 2f64.powf(by as f64 / 12.0) * x.sound.rate as f64 / rate as f64,
            rate: rate as f64,
            beats: at.play.ticks * at.play.rate as f64 / rate as f64 / PPQ as f64,
            steps: at.play.ticks * at.play.rate as f64 / rate as f64 / STEP as f64,
            gate: self.gate || runs_down && false,
            from_root: self.key as i32 - r.set.root.round() as i32,
        };
        let part = self.part(r, x);
        if self.fresh {
            self.needle.begin(part, &way, d.later);
        } else if self.slice.is_none() {
            // Edges can be moved while it sounds.
            self.needle.set(part, &x.sound);
        }
        self.fresh = false;
        let mut y = [[0.0f32; WIDE]; 2];
        self.needle.fill(&mut y, m, &way, &mut self.rng);

        let pan = (self.feel.pan + self.side * d.alternate + d.pan + r.set.pan + cut.map_or(0.0, |c| c.pan)).clamp(-1.0, 1.0);
        let open = d.brightness + d.sweep_filter * up + self.feel.filter * 4.0 + r.set.cutoff + cut.map_or(0.0, |c| c.cutoff);
        if at.wide {
            self.colour(&mut y, m, k, rate);
            let open = open + d.drift * self.odd[2] * 0.25;
            let mut dry = [[0.0f32; WIDE]; 2];
            // One after the other, side by side, or something between.
            let on = [k.filter[0].on, k.filter[1].on];
            let mut second = y;
            for i in 0..FILTERS {
                let bus = if i == 0 { &mut y } else { &mut second };
                if on[i] {
                    let mut f = k.filter[i];
                    f.resonance = (f.resonance + cut.map_or(0.0, |c| c.resonance)).min(1.0);
                    let hz = f.cutoff * 2f32.powf(open + f.env * self.filters[i].env.now + f.key * (key + at.play.pitch - 60.0) / 12.0 - f.velocity * (1.0 - self.vel));
                    self.filters[i].run(bus, m, 2, &f, hz.clamp(20.0, at.play.rate * 0.45), rate, d.filter_character, d.drive_character);
                }
                let both = on[0] && on[1];
                for c in 0..2 {
                    for j in 0..m {
                        if i == 0 && both {
                            dry[c][j] += y[c][j] * (1.0 - d.serial);
                            second[c][j] = second[c][j] * (1.0 - d.serial) + y[c][j] * d.serial;
                        } else if i == 1 && both {
                            dry[c][j] += second[c][j];
                        } else if i == 0 && !on[1] || i == 1 && on[1] {
                            dry[c][j] += if i == 0 { y[c][j] } else { second[c][j] };
                        }
                    }
                }
            }
            y = dry;
        }
        if k.filter.iter().all(|f| !f.on) {
            self.shade(&mut y, m, open, rate);
        }
        let per = 1.0 / m as f32;
        let side = [1.0 - pan.max(0.0), 1.0 + pan.min(0.0)];
        let drive = d.drive + cut.map_or(0.0, |c| c.drive);
        for c in 0..2 {
            let gain = gain * side[c];
            for (j, (o, v)) in out[c][..m].iter_mut().zip(&y[c]).enumerate() {
                let a = amp[0] + (amp[1] - amp[0]) * (j + 1) as f32 * per;
                *o += distort(d.drive_character, v * a, drive) * gain;
            }
        }
        let rings = d.play == Play::Grains && self.needle.grains.iter().any(|g| g.on);
        let over = self.needle.ended && !rings;
        if (self.volume.off && self.volume.done || self.kill <= 0.0) && amp[0] == 0.0 || over {
            if over && at.wide && self.kill >= 1.0 {
                // The filters still have something to say.
                self.kill = 0.999;
            } else if !over || !at.wide || self.kill <= 0.0 {
                self.on = false;
            }
        }
    }
    /// With both filters off, darker and thinner still work: a gentle filter that is not there at 0.
    fn shade(&mut self, y: &mut Pair, m: usize, open: f32, rate: f32) {
        if open == 0.0 {
            self.shade = [[0.0; 2]; 2];
            return;
        }
        let hz = if open < 0.0 { 20000.0 * 2f32.powf(open) } else { 20.0 * 2f32.powf(open) };
        let g = (PI * hz.clamp(20.0, rate * 0.45) / rate).tan();
        let k = std::f32::consts::SQRT_2;
        let a = 1.0 / (1.0 + g * (g + k));
        for (y, z) in y.iter_mut().zip(&mut self.shade) {
            for v in &mut y[..m] {
                let c = *v - z[1];
                let band = a * (z[0] + g * c);
                let low = z[1] + g * band;
                *z = [2.0 * band - z[0], 2.0 * low - z[1]];
                *v = if open < 0.0 { low } else { *v - k * band - low };
            }
        }
    }
    /// What the recording goes through before the filters.
    fn colour(&mut self, y: &mut Pair, m: usize, k: &Knobs, rate: f32) {
        let d = &k.sound;
        let vintage = d.sample_character == Character::Vintage;
        // An old sampler works with 26 thousand steps a second and 12 bits.
        let steps = if vintage { d.rate.min(26_040.0) } else { d.rate };
        let bits = if vintage { d.bits.min(12.0) } else { d.bits };
        let hold = steps / rate;
        let fine = 2f32.powf(bits - 1.0);
        let slow = |hz: f32| 1.0 - (-TAU * hz / rate).exp();
        let (dull, low) = (slow(if vintage { 9500.0 } else { 14000.0 }), slow(90.0));
        for j in 0..m {
            let mut v = [y[0][j], y[1][j]];
            match d.sample_character {
                Character::Clean => {}
                // Tape gives way softly, unevenly, and is a little fuller below.
                Character::Warm => {
                    for (v, o) in v.iter_mut().zip(&mut self.old) {
                        o[0] += (*v - o[0]) * low;
                        let x = *v + o[0] * 0.25;
                        let t = soft(x * 1.7 + 0.1, 1.0) - 0.0995;
                        o[1] += (t - o[1]) * dull;
                        *v = o[1] * 0.66;
                    }
                }
                Character::Vintage => {}
                Character::Aggressive => v.iter_mut().for_each(|v| *v = (*v * 2.6).clamp(-0.8, 0.8) * 0.41 + *v * 0.06),
            }
            if d.rate < 48000.0 || vintage {
                self.hold += hold;
                if self.hold >= 1.0 {
                    self.hold = self.hold.fract();
                    self.held = v;
                }
                v = self.held;
            }
            if bits < 24.0 {
                v.iter_mut().for_each(|v| *v = (*v * fine).round() / fine);
            }
            if vintage {
                for (v, o) in v.iter_mut().zip(&mut self.old) {
                    o[1] += (soft(*v * 1.06, 1.4) - o[1]) * dull;
                    o[2] += (o[1] - o[2]) * dull;
                    *v = o[2];
                }
            }
            if d.ring > 0.0 {
                let t = sine(self.ring);
                self.ring = fract(self.ring + d.ring_hz / rate);
                v.iter_mut().for_each(|v| *v *= 1.0 - d.ring + d.ring * t * std::f32::consts::SQRT_2);
            }
            if d.drive_before > 0.0 {
                v.iter_mut().for_each(|v| *v = distort(d.drive_character, *v, d.drive_before));
            }
            (y[0][j], y[1][j]) = (v[0], v[1]);
        }
    }
}

/// Notes take a while to make, so those of old players are used again.
static UNUSED: Mutex<Vec<Vec<Note>>> = Mutex::new(vec![]);
fn notes() -> Vec<Note> {
    let old = UNUSED.lock().unwrap_or_else(|e| e.into_inner()).pop();
    let mut v = old.unwrap_or_else(|| (0..NOTES as u32).map(Note::new).collect());
    // As if they were new, or a song would not come out the same every time.
    for (i, n) in v.iter_mut().enumerate() {
        n.on = false;
        n.rng = Note::seed(i as u32);
        n.lfo = Default::default();
    }
    v
}
impl Drop for SamplerPlayer {
    fn drop(&mut self) {
        let mut all = UNUSED.lock().unwrap_or_else(|e| e.into_inner());
        if all.len() < 16 {
            all.push(std::mem::take(&mut self.notes));
        }
    }
}

pub struct SamplerPlayer {
    notes: Vec<Note>,
    queue: [(usize, Hit); QUEUE],
    queued: usize,
    held: [Held; HELD],
    holding: usize,
    born: u64,
    last: f32,
    /// The recording that each group played last, and how many turns it had.
    turns: [(u16, u16); 100],
    lfo: [Wave1; LFOS],
    lfo_now: [f32; LFOS],
    halve: [Halve; 2],
    dc: [f32; 2],
    tail: usize,
    fx: Vec<FxState>,
    rng: Rng,
    /// Whether any slice has distortion of its own.
    rough: bool,
}

impl SamplerPlayer {
    pub fn new(s: &SuperSampler, rate: f32) -> SamplerPlayer {
        LazyLock::force(&KERNEL);
        let hit = Hit { key: 0, vel: 0.0, gate: 0.0, slide: false, feel: Feel::default() };
        SamplerPlayer {
            notes: notes(),
            queue: [(0, hit); QUEUE],
            queued: 0,
            held: [Held { hit, left: 0.0 }; HELD],
            holding: 0,
            born: 0,
            last: f32::NAN,
            turns: [(u16::MAX, 0); 100],
            lfo: Default::default(),
            lfo_now: [0.0; LFOS],
            halve: Default::default(),
            dc: [0.0; 2],
            tail: 0,
            fx: s.fx.iter().map(|s| FxState::new(s.id, s.effect.kind(), rate)).collect(),
            rng: Rng(0x5A11_CAFE),
            rough: s.recs.iter().flat_map(|r| &r.slices).any(|c| c.drive > 0.0),
        }
    }
    /// Goes on where the player before it was, after an edit. Its own state goes to the old one.
    pub fn go_on(&mut self, old: &mut SamplerPlayer) {
        std::mem::swap(self, old);
        std::mem::swap(&mut self.fx, &mut old.fx);
        std::mem::swap(&mut self.rough, &mut old.rough);
        for n in &mut self.fx {
            if let Some(o) = old.fx.iter_mut().find(|o| o.id == n.id && o.kind == n.kind) {
                std::mem::swap(n, o);
            }
        }
    }
    pub fn play(&mut self, hit: Hit, delay: usize) {
        if self.queued < QUEUE {
            self.queue[self.queued] = (delay, hit);
            self.queued += 1;
        }
    }
    pub fn let_go(&mut self, key: u8) {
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
    pub fn let_go_all(&mut self) {
        self.held[..self.holding].iter_mut().for_each(|h| h.left = 0.0);
        self.notes.iter_mut().for_each(|n| n.left = 0.0);
        self.queued = 0;
    }
    /// Fades out at once.
    pub fn silence(&mut self) {
        self.let_go_all();
        self.notes.iter_mut().filter(|n| n.on).for_each(|n| n.kill = n.kill.min(0.999));
        self.fx.iter_mut().for_each(FxState::clear);
    }
    /// Where in its recording the newest note is: which recording, and how far through the file, 0 to 1.
    pub fn sounding(&self) -> usize {
        self.notes.iter().filter(|n| n.on).count()
    }
    fn awake(&self) -> bool {
        self.holding > 0 || self.queued > 0 || self.tail > 0 || self.notes.iter().any(|n| n.on)
    }
    pub fn busy(&self) -> bool {
        self.awake() || self.fx.iter().any(FxState::rings)
    }

    /// How much of a recording plays at a key and touch, from 0 to 1. None if it does not.
    fn share(r: &Recording, play: Play, key: u8, vel: f32) -> Option<f32> {
        let s = &r.set;
        if !s.on {
            return None;
        }
        let k = key as f32;
        let fade = |x: f32, lo: f32, hi: f32, wide: f32| {
            let out = (lo - x).max(x - hi).max(0.0);
            if out == 0.0 { 1.0 } else if out < wide { ((1.0 - out / wide) * PI * 0.5).sin() } else { 0.0 }
        };
        let a = fade(k, s.low.round(), s.high.round(), s.fade_keys.round() + if s.fade_keys >= 0.5 { 1.0 } else { 0.0 });
        let b = fade(vel, s.soft, s.hard, s.fade_touch);
        let c = play != Play::Slices || r.slice_of(key as i32).is_some();
        (a * b > 0.0 && c).then_some(a * b)
    }
    fn take(&mut self, hit: Hit, s: &SuperSampler, recs: &[Option<Arc<Rec>>], rate: f32, pos: Option<f64>) {
        if hit.slide {
            for n in self.notes.iter_mut().filter(|n| n.on && n.gate) {
                n.goal = hit.key as f32 + hit.feel.fine / 100.0;
                // `gate` was turned into frames by the caller.
                n.slide = (n.goal - n.pitch).abs() / (hit.gate as f32).max(1.0);
            }
            return;
        }
        let d = &s.knobs.sound;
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
        let left = hit.gate * if hit.gate.is_finite() { d.length as f64 } else { 1.0 };
        self.held[n] = Held { hit, left };
        self.holding = n + 1;
        self.sound(hit, was, left, s, recs, rate, pos);
    }

    /// Starts everything that a key plays. `flow` says that it overlaps the one before.
    #[allow(clippy::too_many_arguments)]
    fn sound(&mut self, hit: Hit, flow: bool, left: f64, s: &SuperSampler, recs: &[Option<Arc<Rec>>], rate: f32, pos: Option<f64>) {
        let d = &s.knobs.sound;
        let goal = hit.key as f32 + hit.feel.fine / 100.0;
        let before = std::mem::replace(&mut self.last, goal);
        let glides = d.glide > 0.0 && before.is_finite() && before != goal && (flow || d.glide_always);
        let far = (goal - before).abs();
        let slide = if glides { far / (d.glide * (far / 12.0).powf(d.glide_by_distance) * rate).max(1.0) } else { 0.0 };
        let single = d.voicing != Voicing::Poly;
        if d.voicing == Voicing::Legato && flow && matches!(d.play, Play::Whole | Play::Grains) {
            let mut any = false;
            for n in self.notes.iter_mut().filter(|n| n.on && n.gate && n.kill >= 1.0) {
                (n.key, n.goal, n.left, n.live, n.feel) = (hit.key, goal, left, hit.gate.is_infinite(), hit.feel);
                n.slide = slide;
                if slide == 0.0 {
                    n.pitch = goal;
                }
                any = true;
            }
            if any {
                return;
            }
        }
        if single {
            self.notes.iter_mut().filter(|n| n.on).for_each(|n| n.kill = n.kill.min(0.999));
        }
        self.born += 1;
        // Of those in a group only one plays, so count them first.
        let fits = |i: usize| {
            let r = &s.recs[i];
            recs.get(i).is_some_and(|x| x.is_some()).then(|| Self::share(r, d.play, hit.key, hit.vel)).flatten()
        };
        let mut chosen = [u16::MAX; 100];
        let mut asked = [false; 100];
        let mut layers = 0;
        for i in 0..s.recs.len() {
            if fits(i).is_none() {
                continue;
            }
            let g = s.recs[i].set.group.round() as usize;
            if g == 0 {
                layers += 1;
                continue;
            }
            if asked[g] {
                continue;
            }
            (asked[g], layers) = (true, layers + 1);
            let same = |j: &usize| s.recs[*j].set.group.round() as usize == g && fits(*j).is_some();
            let n = (i..s.recs.len()).filter(same).count();
            let (last, had) = self.turns[g];
            let luck = ((self.rng.next() * 0.5 + 0.5) * n as f32) as usize % n;
            let which = match d.turns {
                Turns::Cycle => had as usize % n,
                Turns::Random => luck,
                Turns::Fresh => {
                    let at = (i..s.recs.len()).filter(same).nth(luck).unwrap_or(i);
                    if at == last as usize && n > 1 { (luck + 1 + (self.rng.next().abs() * (n - 1) as f32) as usize % (n - 1)) % n } else { luck }
                }
                Turns::Pad => ((s.motion.pad[0] * n as f32) as usize).min(n - 1),
                Turns::Bar => pos.map_or(had as usize, |p| (p.max(0.0) / BAR as f64) as usize) % n,
            };
            let at = (i..s.recs.len()).filter(same).nth(which).unwrap_or(i);
            chosen[g] = at as u16;
            self.turns[g] = (at as u16, had.wrapping_add(1));
        }
        if layers == 0 {
            return;
        }
        let even = if d.evened { 1.0 / (layers as f32).sqrt() } else { 1.0 };
        // The oldest note gives way, with all its layers.
        let most = (d.voices.round() as usize).clamp(1, MAX_VOICES);
        loop {
            let (mut ages, mut count) = ([0u64; NOTES], 0);
            for n in self.notes.iter().filter(|n| n.on && n.kill >= 1.0) {
                if !ages[..count].contains(&n.age) {
                    ages[count] = n.age;
                    count += 1;
                }
            }
            if count < most {
                break;
            }
            let old = self.notes.iter().filter(|n| n.on && n.kill >= 1.0).min_by_key(|n| (n.gate, n.age)).map(|n| n.age);
            self.notes.iter_mut().filter(|n| Some(n.age) == old).for_each(|n| n.kill = n.kill.min(0.999));
        }
        let side = if self.born % 2 == 0 { 1.0 } else { -1.0 };
        for (i, r) in s.recs.iter().enumerate() {
            let Some(share) = fits(i) else { continue };
            let g = r.set.group.round() as usize;
            if g > 0 && chosen[g] != i as u16 {
                continue;
            }
            let Some(Some(x)) = recs.get(i) else { continue };
            let slice = if d.play == Play::Slices { r.slice_of(hit.key as i32) } else { None };
            let own = slice.and_then(|n| r.slices.get(n)).map_or(0.0, |c| c.cut);
            let cut = if own >= 0.5 { own } else { r.set.cut }.round() as u8;
            if cut > 0 {
                self.notes.iter_mut().filter(|n| n.on && n.cut == cut && n.age != self.born).for_each(|n| n.kill = n.kill.min(0.999));
            }
            let free = self.notes.iter().position(|n| !n.on);
            let to = free.or_else(|| (0..self.notes.len()).min_by_key(|i| (self.notes[*i].kill >= 1.0, self.notes[*i].age))).unwrap_or(0);
            let n = &mut self.notes[to];
            (n.key, n.live, n.left, n.age, n.rec, n.slice, n.cut) = (hit.key, hit.gate.is_infinite(), left, self.born, i, slice, cut);
            (n.sound, n.share, n.vel, n.feel, n.side) = (Arc::as_ptr(x) as usize, share * even, hit.vel, hit.feel, side);
            n.span = if left.is_finite() { left } else { 4.0 * STEP as f64 };
            (n.pitch, n.goal, n.slide) = (if glides { before } else { goal }, goal, slide);
            n.begin(s);
        }
    }

    /// Whether anything needs the finer work at twice the rate.
    fn wide(&self, s: &SuperSampler) -> bool {
        let k = &s.knobs;
        let d = &k.sound;
        let moved = |l: &crate::motion::Link| matches!(l.to.as_str(), "rate" | "bits" | "ring" | "drive" | "drive_before");
        self.rough || k.filter.iter().any(|f| f.on) || d.drive > 0.0 || d.drive_before > 0.0 || d.ring > 0.0 || d.rate < 48000.0 || d.bits < 24.0
            || d.sample_character != Character::Clean || s.motion.links.iter().any(moved)
    }

    /// Fills `out`, which is silent, with the next stretch, effects and all.
    pub fn render(&mut self, out: &mut [[f32; 2]], s: &SuperSampler, recs: &[Option<Arc<Rec>>], play: &Beat, scene: &Scene) {
        let total = out.len();
        let ticks = play.ticks.max(1e-9);
        let pulls = Pulls::new(s);
        let single = s.knobs.sound.voicing != Voicing::Poly;
        let wide = self.wide(s);
        let mut at = 0;
        while at < total {
            if !self.awake() {
                for (w, l) in self.lfo.iter_mut().zip(&s.motion.lfo).filter(|x| x.1.free) {
                    w.step(l, (total - at) as f32 / play.rate, ticks * (total - at) as f64, 0.0, &mut self.rng);
                }
                break;
            }
            while self.queued > 0 && self.queue[0].0 <= at {
                let mut h = self.queue[0].1;
                self.queue.copy_within(1..self.queued, 0);
                self.queued -= 1;
                if h.slide {
                    h.gate /= ticks;
                }
                self.take(h, s, recs, play.rate, scene.pos.map(|p| p + at as f64 * ticks));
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
                if single && keep > 0 && top_ended {
                    let h = self.held[keep - 1];
                    self.sound(h.hit, true, h.left, s, recs, play.rate, scene.pos.map(|p| p + at as f64 * ticks));
                }
            }
            for n in self.notes.iter_mut().filter(|n| n.on && n.gate && n.left <= 1e-6) {
                n.gate = false;
            }
            // Up to the next thing that happens, so that everything is on time to the frame.
            let mut seg = SLICE.min(total - at);
            if self.queued > 0 {
                seg = seg.min(self.queue[0].0 - at);
            }
            let frames = |left: f64| (left / ticks).ceil().clamp(1.0, 1e6) as usize;
            for h in &self.held[..self.holding] {
                seg = seg.min(frames(h.left));
            }
            for n in self.notes.iter().filter(|n| n.on && n.gate) {
                seg = seg.min(frames(n.left));
            }
            let far = seg as f64 * ticks;
            self.held[..self.holding].iter_mut().for_each(|h| h.left -= far);
            for (i, (w, l)) in self.lfo.iter_mut().zip(&s.motion.lfo).enumerate().filter(|x| x.1.1.free) {
                self.lfo_now[i] = w.step(l, seg as f32 / play.rate, far, f32::INFINITY, &mut self.rng);
            }
            let mut sum = [[0.0f32; WIDE]; 2];
            let around = Around { s, recs, pulls: &pulls, play, lfo: &self.lfo_now, wide };
            let mut any = false;
            for n in self.notes.iter_mut().filter(|n| n.on) {
                n.left -= far;
                n.stretch(&mut sum, seg, &around);
                any = true;
            }
            self.tail = if any && wide { 64 } else { self.tail.saturating_sub(seg) };
            if wide {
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
            } else {
                for (i, o) in out[at..at + seg].iter_mut().enumerate() {
                    *o = [sum[0][i], sum[1][i]];
                }
            }
            at += seg;
        }
        for q in &mut self.queue[..self.queued] {
            q.0 = q.0.saturating_sub(total);
        }
        if !self.busy() {
            return;
        }
        let m = &s.motion;
        let mut now = [0.0; SOURCES];
        if pulls.after {
            // The effects hear all notes together, so there the newest one counts.
            if let Some(n) = self.notes.iter().filter(|n| n.on).max_by_key(|n| n.age) {
                now = n.now;
            }
            now[Source::Always as usize] = 1.0;
            now[Source::Macro1 as usize..][..m.macros.len()].copy_from_slice(&m.macros);
            (now[Source::PadX as usize], now[Source::PadY as usize]) = (m.pad[0], m.pad[1]);
            for i in (0..LFOS).filter(|i| m.lfo[*i].free) {
                now[Source::Lfo1 as usize + i] = self.lfo_now[i];
            }
        }
        chain(out, &s.fx, &mut self.fx, pulls.after.then_some((&m.links, &now)), scene);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::{Link, Shape};
    use crate::sounds::Settings;
    use crate::super_synth::FilterKind;
    use serde_json::json;

    const RATE: f32 = 48000.0;
    /// Ticks a sample at 120 beats a minute.
    const TICKS: f64 = PPQ as f64 * 2.0 / RATE as f64;

    fn rec(f: impl Fn(f64) -> f64, secs: f64) -> Arc<Rec> {
        rec_at(f, secs, RATE)
    }
    fn rec_at(f: impl Fn(f64) -> f64, secs: f64, rate: f32) -> Arc<Rec> {
        let frames = (0..(secs * rate as f64) as usize).map(|i| [f(i as f64 / rate as f64) as f32; 2]).collect();
        Arc::new(Rec::new(Arc::new(Sample { rate, frames })))
    }
    fn tone(hz: f64) -> impl Fn(f64) -> f64 {
        move |t| (t * hz * std::f64::consts::TAU).sin() * 0.5
    }
    fn one(f: impl Fn(&mut SuperSampler)) -> SuperSampler {
        let mut s = SuperSampler::of("x");
        s.knobs.sound.velocity = 0.0;
        f(&mut s);
        s.tame();
        s
    }
    fn hit(key: u8, secs: f64) -> Hit {
        Hit { key, vel: 0.8, gate: secs * RATE as f64 * TICKS, slide: false, feel: Feel::default() }
    }
    fn run_in(p: &mut SamplerPlayer, s: &SuperSampler, recs: &[Arc<Rec>], hits: &[(f64, Hit)], secs: f64, block: usize) -> Vec<[f32; 2]> {
        let recs: Vec<_> = recs.iter().cloned().map(Some).collect();
        let mut out = vec![[0.0; 2]; (secs * RATE as f64) as usize];
        let play = Beat { rate: RATE, ticks: TICKS, pitch: 0.0 };
        for (i, b) in out.chunks_mut(block).enumerate() {
            let at = i * block;
            for (t, h) in hits {
                let n = (t * RATE as f64).round() as usize;
                if (at..at + b.len()).contains(&n) {
                    p.play(*h, n - at);
                }
            }
            let scene = Scene { rate: RATE, bpm: 120.0, pos: Some(at as f64 * TICKS), ticks: TICKS, key: &[] };
            p.render(b, s, &recs, &play, &scene);
        }
        out
    }
    fn run(s: &SuperSampler, recs: &[Arc<Rec>], hits: &[(f64, Hit)], secs: f64) -> Vec<[f32; 2]> {
        run_in(&mut SamplerPlayer::new(s, RATE), s, recs, hits, secs, 256)
    }
    fn part(x: &[[f32; 2]], a: f64, b: f64) -> &[[f32; 2]] {
        &x[(a * RATE as f64) as usize..(b * RATE as f64) as usize]
    }
    fn level(x: &[[f32; 2]]) -> f32 {
        (x.iter().map(|f| (f[0] * f[0]) as f64).sum::<f64>() / x.len() as f64).sqrt() as f32
    }
    fn to_db(x: f32) -> f32 {
        20.0 * x.max(1e-9).log10()
    }
    /// Strength of one tone, whatever its phase.
    fn at_hz(x: &[[f32; 2]], hz: f64) -> f32 {
        let (mut re, mut im, mut all) = (0.0, 0.0, 0.0);
        for (i, f) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (i as f64 / x.len() as f64 * std::f64::consts::TAU).cos();
            let (s, c) = (i as f64 * hz / RATE as f64 * std::f64::consts::TAU).sin_cos();
            (re, im, all) = (re + f[0] as f64 * c * w, im + f[0] as f64 * s * w, all + w);
        }
        (2.0 * (re * re + im * im).sqrt() / all) as f32
    }
    /// How strong everything but one tone is.
    fn rest(x: &[[f32; 2]], hz: f64) -> f32 {
        let w = |i: usize| (i as f64 * hz / RATE as f64 * std::f64::consts::TAU).sin_cos();
        let (mut ss, mut cc, mut sc, mut xs, mut xc) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (i, f) in x.iter().enumerate() {
            let ((s, c), v) = (w(i), f[0] as f64);
            (ss, cc, sc, xs, xc) = (ss + s * s, cc + c * c, sc + s * c, xs + v * s, xc + v * c);
        }
        let d = ss * cc - sc * sc;
        let (a, b) = ((xs * cc - xc * sc) / d, (xc * ss - xs * sc) / d);
        let sum: f64 = x.iter().enumerate().map(|(i, f)| (f[0] as f64 - a * w(i).0 - b * w(i).1).powi(2)).sum();
        (sum / x.len() as f64).sqrt() as f32
    }
    /// The pitch of a clean tone, from where it crosses zero.
    fn hz(x: &[[f32; 2]]) -> f64 {
        let up: Vec<f64> = (x.windows(2).enumerate())
            .filter(|(_, w)| w[0][0] < 0.0 && w[1][0] >= 0.0)
            .map(|(i, w)| i as f64 + (-w[0][0] / (w[1][0] - w[0][0])) as f64)
            .collect();
        (up.len() - 1) as f64 / (up[up.len() - 1] - up[0]) * RATE as f64
    }
    fn cents(a: f64, b: f64) -> f64 {
        1200.0 * (a / b).log2()
    }

    #[test]
    fn a_bare_recording_comes_out_as_it_went_in() {
        let r = rec(|t| (t * 700.0).sin() * 0.3 + (t * 9000.0 * t).sin() * 0.3, 1.0);
        let out = run(&one(|_| {}), &[r.clone()], &[(0.1, hit(60, 0.8))], 1.2);
        for i in 0..38000 {
            assert!((out[4800 + i][0] - r.sound.frames[i][0]).abs() < 2e-6, "frame {i}");
        }
        assert!(out[..4800].iter().all(|f| f[0] == 0.0), "and on time");
        // Whatever size the pieces have in which it is worked out.
        let s = one(|s| {
            s.knobs.filter[0].on = true;
            s.knobs.sound.vibrato = 20.0;
        });
        let go = |block| run_in(&mut SamplerPlayer::new(&s, RATE), &s, &[r.clone()], &[(0.1, hit(64, 0.5))], 1.0, block);
        let (a, b) = (go(256), go(512));
        assert!(a.iter().zip(&b).all(|(a, b)| (a[0] - b[0]).abs() < 0.02));
    }

    #[test]
    fn keys_are_in_tune_and_high_ones_stay_clean() {
        for (rate, key, s) in [(48000.0, 60, 0.0), (44100.0, 60, 0.0), (48000.0, 72, 0.0), (44100.0, 67, 0.35), (48000.0, 43, 0.0), (96000.0, 91, 0.0)] {
            let r = rec_at(tone(441.0), 9.0, rate);
            let set = one(|x| x.recs[0].set.fine = s * 100.0);
            let out = run(&set, &[r], &[(0.0, hit(key, 1.2))], 1.2);
            let want = 441.0 * 2f64.powf((key as f64 - 60.0 + s as f64) / 12.0);
            let d = cents(hz(part(&out, 0.1, 1.1)), want);
            assert!(d.abs() < 1.0, "key {key}: {d} cents off");
            let l = to_db(level(part(&out, 0.1, 1.1)) / (0.5 * std::f32::consts::FRAC_1_SQRT_2));
            assert!(l.abs() < 0.1, "key {key}: {l} dB off");
        }
        // Two octaves up, a tone of 9 kHz is past hearing. It must be gone, and not come back somewhere else.
        let out = run(&one(|_| {}), &[rec(tone(9000.0), 6.0)], &[(0.0, hit(84, 1.0))], 1.0);
        assert!(to_db(level(part(&out, 0.1, 0.9))) < -65.0, "{}", to_db(level(part(&out, 0.1, 0.9))));
        let out = run(&one(|_| {}), &[rec(tone(5000.0), 6.0)], &[(0.0, hit(81, 1.0))], 1.0);
        let l = to_db(at_hz(part(&out, 0.1, 0.9), 5000.0 * 2f64.powf(21.0 / 12.0)) / 0.5);
        assert!(l.abs() < 0.5, "what can be heard stays: {l}");
        // Raw reading has the edges that Fine leaves out.
        let raw = one(|s| s.knobs.sound.read = Read::Raw);
        let (a, b) = [&one(|_| {}), &raw].map(|s| {
            let x = run(s, &[rec(tone(3000.0), 2.0)], &[(0.0, hit(53, 1.0))], 1.0);
            let x = part(&x, 0.1, 0.9);
            to_db(rest(x, 3000.0 * 2f64.powf(-7.0 / 12.0)) / level(x))
        }).into();
        assert!(a < -60.0 && b > -25.0, "{a} {b}");
    }

    #[test]
    fn loops_go_round_and_back_without_a_seam() {
        let r = rec(tone(440.0), 1.0);
        for (how, key) in [(Loops::Around, 60), (Loops::Around, 67), (Loops::Bounce, 60)] {
            let s = one(|s| {
                let x = &mut s.recs[0].set;
                (x.looped, x.loop_from, x.loop_to, x.loop_fade) = (how, 0.3, 0.5, 0.0);
                if how == Loops::Bounce {
                    // At a peak of the wave, so that turning round does not change its shape.
                    (x.loop_from, x.loop_to) = (0.3 + 0.25 / 440.0, 0.5 + 0.25 / 440.0);
                }
            });
            let out = run(&s, &[r.clone()], &[(0.0, hit(key, 4.0))], 4.5);
            let x = part(&out, 2.0, 3.9);
            assert!((level(x) - 0.3535).abs() < 0.004, "{how:?}: {}", level(x));
            let most = 0.5 * std::f32::consts::TAU * 440.0 * 1.5 / RATE;
            assert!(x.windows(2).all(|w| (w[1][0] - w[0][0]).abs() < most * 1.05), "{how:?} {key} clicks");
            assert!(part(&out, 4.1, 4.5).iter().all(|f| f[0] == 0.0), "{how:?} ends");
        }
        // Leaving the loop plays what comes after it.
        let r = rec(|t| if t < 0.5 { tone(440.0)(t) } else { tone(880.0)(t) }, 1.0);
        let s = one(|s| {
            let x = &mut s.recs[0].set;
            (x.looped, x.loop_from, x.loop_to, x.leaves) = (Loops::Around, 0.2, 0.5, true);
        });
        let out = run(&s, &[r], &[(0.0, hit(60, 1.0))], 2.0);
        assert!(at_hz(part(&out, 0.6, 0.95), 880.0) < 0.02 && at_hz(part(&out, 1.25, 1.55), 880.0) > 0.4);
        assert!(level(part(&out, 1.85, 2.0)) < 1e-6);
    }

    #[test]
    fn stretching_keeps_the_pitch_and_puts_hits_on_time() {
        let r = rec(tone(330.0), 4.0);
        for (length, key) in [(0.7, 60), (1.6, 60), (2.5, 65), (1.0, 53)] {
            let s = one(|s| (s.recs[0].set.time, s.recs[0].set.length) = (Fit::Free, length));
            let out = run(&s, &[r.clone()], &[(0.0, hit(key, 20.0))], 11.0);
            let end = out.iter().rposition(|f| f[0].abs() > 1e-3).unwrap() as f32 / RATE;
            assert!((end - 4.0 * length).abs() < 0.03, "{length}: ends at {end}");
            let x = part(&out, 0.3, 2.3);
            let want = 330.0 * 2f64.powf((key as f64 - 60.0) / 12.0);
            assert!(at_hz(x, want) > 0.44, "{length} {key}: {} instead of 0.5", at_hz(x, want));
        }
        // Clicks every quarter of a second, a loop at 240 played at 120: twice as far apart, to the millisecond.
        let click = |t: f64| {
            let x = t % 0.25;
            ((x * 9000.0).sin() + (x * 3000.0).sin()) * 0.4 * (-x * 90.0).exp()
        };
        let r = rec(click, 4.0);
        let s = one(|s| (s.recs[0].set.time, s.recs[0].set.bpm) = (Fit::Stretch, 240.0));
        let out = run(&s, &[r.clone()], &[(0.0, hit(60, 20.0))], 7.0);
        let heard = |out: &[[f32; 2]], at: f64| {
            let (a, b) = ((at - 0.03) * RATE as f64, (at + 0.03) * RATE as f64);
            let w = &out[a as usize..b as usize];
            let top = w.iter().fold(0f32, |m, f| m.max(f[0].abs()));
            (w.iter().position(|f| f[0].abs() > top * 0.4).unwrap() as f64 / RATE as f64 - 0.03, top)
        };
        for i in 1..12 {
            let (d, top) = heard(&out, i as f64 * 0.5);
            assert!(d.abs() < 0.0015 && top > 0.4, "hit {i}: {} ms, {top}", d * 1000.0);
        }
        // Marks bend time so that uneven beats become even: here the third click belongs on beat 1.5.
        let s = one(|s| {
            s.put("rec1.time", &json!("Stretch")).unwrap().unwrap();
            s.put("rec1.marks", &json!([[0.0, 0.0], [0.25, 1.0], [0.5, 1.5], [1.0, 3.0]])).unwrap().unwrap();
        });
        let out = run(&s, &[r.clone()], &[(0.0, hit(60, 20.0))], 2.0);
        for at in [0.5, 0.75, 1.5] {
            let (d, top) = heard(&out, at);
            assert!(d.abs() < 0.0015 && top > 0.35, "{at}: {} ms, {top}", d * 1000.0);
        }
        // Like a record: twice as slow is also an octave down.
        let s = one(|s| (s.recs[0].set.time, s.recs[0].set.bpm) = (Fit::Tempo, 240.0));
        let out = run(&s, &[rec(tone(440.0), 4.0)], &[(0.0, hit(60, 4.0))], 4.0);
        assert!(cents(hz(part(&out, 0.2, 3.5)), 220.0).abs() < 1.0);
    }

    #[test]
    fn slices_have_a_key_and_a_sound_each() {
        let r = rec(|t| tone([200.0, 400.0, 800.0, 1600.0][(t as usize).min(3)])(t), 4.0);
        let s = one(|s| {
            s.recs[0].cut_at(vec![0.0, 1.0, 2.0, 3.0]);
            for (k, v) in [("rec1.slice2.tune", 12.0), ("rec1.slice3.level", -12.0), ("rec1.slice4.pan", 1.0)] {
                *s.knob(k).unwrap().0 = v;
            }
            s.knobs.sound.play = Play::Slices;
        });
        for (key, hz, want) in [(60, 200.0, 0.5), (61, 800.0, 0.5), (62, 800.0, 0.1256), (63, 1600.0, 0.0)] {
            let out = run(&s, &[r.clone()], &[(0.0, hit(key, 3.0))], 1.5);
            assert!((at_hz(part(&out, 0.05, 0.4), hz) - want).abs() < 0.006, "{key}: {}", at_hz(part(&out, 0.05, 0.4), hz));
            // It ends at the next cut.
            let end = if key == 61 { 0.5 } else { 1.0 };
            assert!(part(&out, end + 0.001, 1.5).iter().all(|f| f[0].abs() + f[1].abs() < 1e-6), "{key}");
        }
        assert_eq!(level(&run(&s, &[r.clone()], &[(0.0, hit(64, 1.0))], 0.5)), 0.0);
        let on = one(|x| {
            *x = s.clone();
            (x.recs[0].set.run_on, x.recs[0].slices[1].reverse) = (true, true);
        });
        let out = run(&on, &[r.clone()], &[(0.0, hit(60, 3.0))], 3.0);
        assert!(at_hz(part(&out, 1.1, 1.9), 400.0) > 0.45, "a held key goes on into the next");
    }

    #[test]
    fn layers_answer_by_key_touch_and_turn() {
        let tones: Vec<_> = [300.0, 500.0, 700.0].iter().map(|h| rec(tone(*h), 2.0)).collect();
        let three = |f: &dyn Fn(usize, &mut RecSettings)| {
            one(|s| {
                s.recs = (0..3).map(|_| Recording::new("x")).collect();
                s.recs.iter_mut().enumerate().for_each(|(i, r)| {
                    r.set.track = 0.0;
                    f(i, &mut r.set);
                });
            })
        };
        let heard = |x: &[[f32; 2]]| [300.0, 500.0, 700.0].map(|h| at_hz(x, h) > 0.1);
        let s = three(&|i, r| (r.low, r.high) = [(0.0, 59.0), (60.0, 70.0), (65.0, 127.0)][i]);
        for (k, want) in [(50, [true, false, false]), (62, [false, true, false]), (68, [false, true, true]), (90, [false, false, true])] {
            assert_eq!(heard(&run(&s, &tones, &[(0.0, hit(k, 0.3))], 0.3)), want, "{k}");
        }
        let s = three(&|i, r| (r.soft, r.hard) = [(0.0, 0.4), (0.41, 0.7), (0.71, 1.0)][i]);
        for (v, want) in [(0.2, [true, false, false]), (0.5, [false, true, false]), (0.9, [false, false, true])] {
            assert_eq!(heard(&run(&s, &tones, &[(0.0, Hit { vel: v, ..hit(60, 0.3) })], 0.3)), want, "{v}");
        }
        let mut s = three(&|_, r| r.group = 1.0);
        let hits: Vec<_> = (0..12).map(|i| (i as f64 * 0.2, hit(60, 0.15))).collect();
        let order = |s: &SuperSampler| {
            let out = run(s, &tones, &hits, 2.5);
            (0..12).map(|i| heard(part(&out, i as f64 * 0.2 + 0.01, i as f64 * 0.2 + 0.14)).iter().position(|x| *x).unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(order(&s), [0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2]);
        s.knobs.sound.turns = Turns::Fresh;
        let v = order(&s);
        assert!(v.windows(2).all(|w| w[0] != w[1]) && (0..3).all(|i| v.contains(&i)), "{v:?}");
        s.knobs.sound.turns = Turns::Bar;
        assert_eq!(order(&s), [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1], "a bar is two seconds here");
        s.knobs.sound.turns = Turns::Pad;
        s.motion.pad[0] = 0.5;
        assert_eq!(order(&s), [1; 12]);
        // One that stops another.
        let s = three(&|i, r| {
            (r.low, r.high, r.cut) = (60.0 + i as f32, 60.0 + i as f32, 1.0);
        });
        let out = run(&s, &tones, &[(0.0, hit(60, 1.0)), (0.3, hit(61, 1.0))], 1.0);
        assert!(at_hz(part(&out, 0.05, 0.28), 300.0) > 0.4 && at_hz(part(&out, 0.35, 0.9), 300.0) < 0.001);
        // As many as sound together share the loudness.
        let s = one(|s| {
            *s = three(&|_, _| {});
            s.knobs.sound.evened = true;
        });
        let l = level(part(&run(&s, &tones, &[(0.0, hit(60, 1.0))], 1.0), 0.1, 0.9));
        assert!(to_db(l / 0.3535).abs() < 0.1, "{l}");
    }

    #[test]
    fn grains_freeze_move_and_change_pitch_alone() {
        let r = rec(|t| if t < 1.0 { tone(300.0)(t) } else { tone(900.0)(t) }, 2.0);
        let s = |f: &dyn Fn(&mut GrainSettings)| {
            one(|s| {
                s.knobs.sound.play = Play::Grains;
                f(&mut s.knobs.grain);
            })
        };
        let go = |s: &SuperSampler, key| run(s, &[r.clone()], &[(0.0, hit(key, 3.0))], 3.0);
        let out = go(&s(&|g| (g.place, g.speed) = (0.7, 0.0)), 60);
        assert!(at_hz(part(&out, 0.2, 2.9), 900.0) > 0.15 && at_hz(part(&out, 0.2, 2.9), 300.0) < 0.02, "it stands still");
        let l = to_db(level(part(&out, 0.2, 2.9)) / 0.3535);
        assert!(l.abs() < 5.0, "{l} dB away from the recording");
        let out = go(&s(&|g| (g.place, g.speed) = (0.7, 0.0)), 72);
        assert!(at_hz(part(&out, 0.2, 2.9), 1800.0) > 0.12);
        let out = go(&s(&|g| (g.speed, g.key_to) = (2.0, KeyTo::Place)), 60);
        assert!(at_hz(part(&out, 0.05, 0.45), 300.0) > 0.12 && at_hz(part(&out, 0.55, 0.9), 900.0) > 0.12, "twice as fast");
        // In step with the song: a sixteenth is an eighth of a second here.
        let out = go(&s(&|g| (g.place, g.speed, g.sync, g.size, g.soft) = (0.2, 0.0, true, 0.03, 0.05)), 60);
        for i in 1..20 {
            let t = i as f64 * 0.125;
            assert!(level(part(&out, t + 0.005, t + 0.025)) > 0.2 && level(part(&out, t + 0.035, t + 0.12)) < 1e-5, "grain {i}");
        }
        let calm = [0.25, 1.0, 4.0, 16.0].map(|d| {
            let out = go(&s(&|g| (g.dense, g.spray) = (d, 0.2)), 60);
            out.iter().fold(0f32, |m, f| m.max(f[0].abs()))
        });
        assert!(calm.iter().all(|v| (0.1..1.0).contains(v)), "{calm:?}");
    }

    #[test]
    fn hands_follow_paths_and_motors_run_down() {
        // The wave itself says where in the recording it is.
        let r = rec(tone(500.0), 2.0);
        let s = one(|s| {
            s.knobs.sound.play = Play::Scratch;
            s.knobs.scratch.smooth = 0.001;
            for (k, v) in [
                ("path1.move", json!("0:0 1:0.5")), ("path1.steps", json!(8.0)), ("path2.move", json!("0:0 1:1")), ("path2.steps", json!(8.0)),
                ("path2.volume", json!("0:1| 0.5:0")), ("path3.move", json!("0:0.5 1:0")), ("path3.steps", json!(8.0)), ("path3.again", json!(true)),
            ] {
                match s.knob(k) {
                    Some((x, _)) => *x = v.as_f64().unwrap() as f32,
                    None => s.put(k, &v).unwrap().unwrap(),
                }
            }
        });
        // Eight steps are a second here.
        let go = |key, secs| run(&s, &[r.clone()], &[(0.0, hit(key, 5.0))], secs);
        let out = go(60, 1.5);
        assert!(cents(hz(part(&out, 0.1, 0.9)), 500.0).abs() < 1.0);
        assert!(level(part(&out, 1.05, 1.5)) < 1e-4, "a path ends");
        let out = go(61, 1.5);
        assert!(cents(hz(part(&out, 0.05, 0.45)), 1000.0).abs() < 1.0 && level(part(&out, 0.51, 1.0)) < 1e-3);
        let out = go(62, 3.0);
        assert!(level(part(&out, 2.1, 2.9)) > 0.3, "and one goes on for as long as the key is held");
        let s = one(|s| {
            s.knobs.sound.play = Play::Scratch;
            let x = &mut s.knobs.scratch;
            (x.by, x.spin_up, x.spin_down) = (Hand::Hand, 0.0, 0.5);
        });
        let out = run(&s, &[rec(tone(500.0), 4.0)], &[(0.0, hit(60, 1.0))], 2.0);
        assert!(cents(hz(part(&out, 0.1, 0.9)), 500.0).abs() < 1.0);
        let late = hz(part(&out, 1.24, 1.26));
        assert!((200.0..300.0).contains(&late), "half way down: {late}");
        assert!(level(part(&out, 1.6, 2.0)) < 1e-4);
    }

    #[test]
    fn envelopes_filters_and_levels_are_exact() {
        let r = rec(tone(100.0), 5.0);
        let dc = rec(|_| 0.5, 5.0);
        let s = one(|s| {
            let d = &mut s.knobs.sound;
            (d.attack, d.sustain, d.release) = (0.2, 1.0, 0.3);
        });
        let out = run(&s, &[dc.clone()], &[(0.0, hit(60, 1.0))], 2.0);
        for (t, want) in [(0.05, 0.125), (0.1, 0.25), (0.15, 0.375), (0.5, 0.5), (0.99, 0.5)] {
            let v = out[(t * RATE as f64) as usize][0];
            assert!((v - want).abs() < 0.003, "{t}: {v}");
        }
        assert!(out[(1.29 * RATE) as usize][0] > 0.0 && out[(1.302 * RATE) as usize][0].abs() < 1e-4);
        for db in [-12.0, -3.0, 6.0] {
            let s = one(|s| s.recs[0].set.level = db);
            let l = to_db(level(part(&run(&s, &[r.clone()], &[(0.0, hit(60, 1.0))], 1.0), 0.1, 0.9)) / 0.35355);
            assert!((l - db).abs() < 0.05, "{db}: {l}");
        }
        // The cutoff of a gentle low-pass is where 3 dB are gone.
        for (cut, wide) in [(300.0, false), (2000.0, true)] {
            let s = one(|s| {
                let f = &mut s.knobs.filter[0];
                (f.on, f.kind, f.cutoff, f.resonance, f.env, f.key) = (true, FilterKind::Low12, cut, 0.0, 0.0, 0.0);
                s.knobs.sound.serial = wide as u8 as f32;
            });
            let gain = |hz: f64| to_db(at_hz(part(&run(&s, &[rec(tone(hz), 1.0)], &[(0.0, hit(60, 0.9))], 0.9), 0.1, 0.8), hz) / 0.5);
            let hz = (1..60).map(|i| cut as f64 * (0.7 + i as f64 * 0.01)).find(|h| gain(*h) < -3.01).unwrap();
            assert!((hz / cut as f64 - 1.0).abs() < 0.02, "{cut}: {hz}");
        }
        let dark = one(|s| s.knobs.sound.brightness = -4.0);
        let l = to_db(at_hz(part(&run(&dark, &[rec(tone(8000.0), 1.0)], &[(0.0, hit(60, 0.9))], 0.9), 0.1, 0.8), 8000.0) / 0.5);
        assert!(l < -20.0, "darker with the filters off: {l}");
        // A wobble of the volume, one step of the song long.
        let s = one(|s| {
            (s.motion.lfo[0].shape, s.motion.lfo[0].sync, s.motion.lfo[0].steps) = (Shape::Square, true, 2.0);
            s.motion.links = vec![Link { from: Source::Lfo1, by: Source::Always, to: "level".into(), amount: 0.1 }];
        });
        let out = run(&s, &[dc], &[(0.0, hit(60, 2.0))], 2.0);
        for i in 0..14 {
            let v = to_db(out[((i as f64 * 0.125 + 0.0625) * RATE as f64) as usize][0] / 0.5);
            assert!((v - if i % 2 == 0 { 6.0 } else { -6.0 }).abs() < 0.1, "{i}: {v}");
        }
    }

    #[test]
    fn characters_differ_but_are_equally_loud() {
        let r = rec(|t| [110.0, 220.0, 331.0, 660.0, 1320.0, 2700.0].iter().map(|h| (t * h * std::f64::consts::TAU).sin()).sum::<f64>() * 0.12, 2.0);
        let mut heard = vec![];
        for c in Character::ALL {
            let s = one(|s| s.knobs.sound.sample_character = *c);
            heard.push(run(&s, &[r.clone()], &[(0.0, hit(60, 1.5))], 1.5));
        }
        let l: Vec<f32> = heard.iter().map(|x| to_db(level(part(x, 0.1, 1.4)))).collect();
        assert!(l.iter().all(|v| (v - l[0]).abs() < 1.0), "{l:?}");
        for i in 0..heard.len() {
            for j in 0..i {
                let far = heard[i].iter().zip(&heard[j]).map(|(a, b)| (a[0] - b[0]).powi(2)).sum::<f32>() / heard[i].len() as f32;
                assert!(to_db(far.sqrt()) - l[0] > -32.0, "{i} and {j} are the same: {}", to_db(far.sqrt()) - l[0]);
            }
        }
    }

    #[test]
    fn everything_at_its_ends_stays_sound() {
        let r = rec(|t| (t * 3000.0).sin() * 0.4 + (t * 77777.0).sin() * 0.3, 1.0);
        let names: Vec<String> = {
            let mut v: Vec<String> = SamplerSound::NAMES.iter().map(|k| k.to_string()).collect();
            v.extend(GrainSettings::NAMES.iter().map(|k| format!("grain.{k}")));
            v.extend(ScratchSettings::NAMES.iter().map(|k| format!("scratch.{k}")));
            v.extend(crate::super_synth::FilterSettings::NAMES.iter().map(|k| format!("filter1.{k}")));
            v.extend(RecSettings::NAMES.iter().map(|k| format!("rec1.{k}")));
            v.extend(SliceSettings::NAMES.iter().map(|k| format!("rec1.slice1.{k}")));
            v
        };
        std::thread::scope(|t| {
            for play in Play::ALL {
                let (r, names) = (&r, &names);
                t.spawn(move || {
                    for time in Fit::ALL {
                        for (i, k) in names.iter().enumerate() {
                            for top in [false, true] {
                                let s = one(|s| {
                                    s.knobs.sound.play = *play;
                                    s.recs[0].cut_at(vec![0.0, 0.4]);
                                    (s.recs[0].set.time, s.recs[0].set.bpm, s.recs[0].set.looped) = (*time, 100.0, Loops::ALL[i % 3]);
                                    s.knobs.scratch.by = Hand::ALL[i % 2];
                                    s.put("path1.move", &json!("0:0 0.5:1~ 1:0")).unwrap().unwrap();
                                    s.knobs.filter[0].on = true;
                                    let (x, r) = s.knob(k).unwrap();
                                    *x = if top { r.hi } else { r.lo };
                                });
                                let out = run(&s, &[r.clone()], &[(0.0, hit(60, 0.1)), (0.03, hit(61, 0.1))], 0.2);
                                let most = out.iter().flatten().fold(0f32, |m, v| if v.is_finite() { m.max(v.abs()) } else { f32::INFINITY });
                                assert!(most < 60.0, "{play:?} {time:?} {k} {top}: {most}");
                            }
                        }
                    }
                });
            }
        });
    }

    #[test]
    fn an_edit_goes_on_and_another_recording_stops() {
        let (a, b) = (rec(tone(300.0), 4.0), rec(tone(700.0), 4.0));
        let s = one(|_| {});
        let mut p = SamplerPlayer::new(&s, RATE);
        let first = run_in(&mut p, &s, &[a.clone()], &[(0.0, hit(60, 3.0))], 0.5, 256);
        let louder = one(|s| s.recs[0].set.level = 6.0);
        let mut n = SamplerPlayer::new(&louder, RATE);
        n.go_on(&mut p);
        let out = run_in(&mut n, &louder, &[a], &[], 0.5, 256);
        assert!((level(&out) / level(part(&first, 0.1, 0.5)) - 1.995).abs() < 0.02);
        assert_eq!(level(&run_in(&mut n, &louder, &[b], &[], 0.5, 256)), 0.0);
        assert_eq!(n.sounding(), 0);
        assert_eq!(level(&run_in(&mut n, &louder, &[], &[(0.0, hit(60, 1.0))], 0.5, 256)), 0.0, "and none at all is silence");
    }
}
