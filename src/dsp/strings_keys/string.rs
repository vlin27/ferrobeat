//! A string worked out from scratch: two loops of moving air or steel that lose a little each time round, driven
//! by a pluck or by noise.

use super::*;

const LINE: usize = 8192;
const STAGES: usize = 4;
const FIR: usize = 64;
/// A hand never plucks all of a string at the very same moment. This many filters spread the stroke over the first
/// time round, without changing how it sounds, so that it is not one tall click.
const SPREAD: usize = 4;
const SPREAD_LINE: usize = 1024;
/// Volume of a string that is plucked as hard as it gets.
const LEVEL: f32 = 0.2;

/// One of the two strings.
struct Loop {
    line: Vec<f32>,
    /// What each filter in the loop remembers.
    low: f32,
    fir: [f32; FIR],
    /// How many samples lie between what that filter looks at.
    apart: usize,
    all: [[f32; 2]; STAGES],
    top: f32,
    out: f32,
    // Where the settings were at the end of the last stretch.
    back: f32,
    /// How stiff it is, and for what that was worked out.
    bent: f32,
    bent_for: [f32; 2],
}
/// What a loop does during one stretch.
#[derive(Clone, Copy, Default)]
struct Way {
    on: bool,
    back: f32,
    gain: f32,
    pole: f32,
    fir: f32,
    at: usize,
}
impl Loop {
    fn new() -> Loop {
        Loop { line: vec![0.0; LINE], low: 0.0, fir: [0.0; FIR], apart: 0, all: [[0.0; 2]; STAGES], top: 0.0, out: 0.0, back: 0.0, bent: 0.0, bent_for: [f32::NAN; 2] }
    }
    fn clear(&mut self) {
        self.line.fill(0.0);
        (self.low, self.fir, self.apart, self.all, self.top, self.out, self.back, self.bent_for) =
            (0.0, [0.0; FIR], 0, [[0.0; 2]; STAGES], 0.0, 0.0, 0.0, [f32::NAN; 2]);
    }

    /// Finds the delay and the losses that give a pitch and two times of decay exactly.
    #[allow(clippy::too_many_arguments)]
    fn aim(&mut self, hz: f32, odd: bool, decay: f32, high: f32, high_from: f32, steep: f32, stiff: f32, at: f32, rate: f32) -> Way {
        // The highest notes do not fit in the loop, so they go down an octave.
        let mut hz = hz.max(rate / (LINE as f32 - 200.0) * 1.05);
        while hz > rate / 7.5 {
            hz *= 0.5;
        }
        let w = TAU * hz / rate;
        let round = rate / hz * if odd { 0.5 } else { 1.0 };
        let secs = round / rate;
        // How much is left after once round, for the lowest overtone and for the high ones.
        let left = |t: f32| (-6.907_755 * secs / t).exp();
        let low = left(decay);
        let wh = (TAU * high_from.max(hz * 1.6) / rate).min(2.6);
        let lost = (left(high.min(decay)) / low).clamp(1e-4, 1.0);
        if self.bent_for[0] != stiff || (self.bent_for[1] - hz).abs() > hz * 0.03 {
            self.bent_for = [stiff, hz];
            self.bent = if stiff > 0.0 { stiffness(w, round, stiff) } else { 0.0 };
        }
        // Far enough apart to work right above `high_from`, as long as the string has room for it.
        if self.apart == 0 || 2.0 * self.apart as f32 > round * 0.5 {
            self.apart = ((2.2 / wh).min(round * 0.2) as usize).clamp(1, FIR / 4 - 1);
        }
        let far = self.apart as f32;
        let many = if self.bent < 0.0 { STAGES as f32 } else { 0.0 };
        let mut back = self.back.max(2.0);
        let mut way = Way { on: true, ..Way::default() };
        // The reading between two samples loses a bit too, which depends on where it is, so twice.
        for _ in 0..2 {
            let part = back.fract();
            let rest = (lost / between(part, wh)).min(1.0);
            let c = 1.0 - (wh * far).cos();
            way.fir = ((1.0 - rest.powf(steep * 0.7)) / (c * c)).clamp(0.0, 0.25);
            let rest = (rest / (1.0 - way.fir * c * c)).min(0.999_999);
            let (r2, cs) = (rest * rest, wh.cos());
            let (p, q) = (1.0 - r2 * cs, 1.0 - r2);
            let solve = |p: f32, q: f32| ((p - (p * p - q * q).max(0.0).sqrt()) / q.max(1e-9)).clamp(0.0, 0.98);
            // Nothing can be added back, so on high notes the high decay gives way and the lowest overtone keeps its time.
            let c0 = 1.0 - (w * far).cos();
            let spare = low / 0.999_99 / between(part, w);
            way.fir = way.fir.min(((1.0 - spare) * 0.5 / (c0 * c0)).max(0.0));
            let spare = (spare / (1.0 - way.fir * c0 * c0)).min(0.999_999);
            let s2 = spare * spare;
            way.pole = solve(p, q).min(solve(1.0 - s2 * w.cos(), 1.0 - s2));
            let a = way.pole;
            let one = (1.0 - a) / (1.0 - 2.0 * a * w.cos() + a * a).sqrt();
            way.gain = (low / (one * (1.0 - way.fir * c0 * c0) * between(part, w))).min(0.999_99);
            let late = (a * w.sin()).atan2(1.0 - a * w.cos()) / w;
            back = (round - late - 2.0 * far - many * slow(self.bent, w)).clamp(2.0, (LINE - 8) as f32);
        }
        if odd {
            way.gain = -way.gain;
        }
        way.back = back;
        way.at = ((round * at * if odd { 2.0 } else { 1.0 }) as usize).clamp(1, (back as usize).saturating_sub(1).max(1));
        way
    }
    /// What comes back from the line, with its losses.
    #[inline(always)]
    fn read(&mut self, w: usize, back: f32, way: &Way, buzz: f32) -> f32 {
        let i = back as usize;
        let d = back - i as f32;
        let get = |b: usize| self.line[(w + LINE - b) % LINE];
        let (p0, p1, p2, p3) = (get(i - 1), get(i), get(i + 1), get(i + 2));
        // The curve through four points.
        let x = -d * (d - 1.0) * (d - 2.0) / 6.0 * p0 + (d + 1.0) * (d - 1.0) * (d - 2.0) * 0.5 * p1 - (d + 1.0) * d * (d - 2.0) * 0.5 * p2
            + (d + 1.0) * d * (d - 1.0) / 6.0 * p3;
        self.low += (x - self.low) * (1.0 - way.pole);
        self.fir[w % FIR] = self.low;
        let f = |i: usize| self.fir[(w + FIR - i * self.apart) % FIR];
        let k = way.fir;
        let mut y = f(2) * (1.0 - 1.5 * k) + (f(1) + f(3)) * k - (f(0) + f(4)) * 0.25 * k;
        if self.bent < 0.0 {
            for s in &mut self.all {
                let o = self.bent * (y - s[1]) + s[0];
                (s[0], s[1]) = (y, o);
                y = o;
            }
        }
        y *= way.gain;
        if buzz > 0.0 {
            // One side of the wave touches something and is held back.
            self.top = (self.top * 0.9998).max(y.abs());
            let top = self.top * (1.0 - 0.6 * buzz);
            if y > top {
                y = top + (y - top) * (1.0 - buzz);
            }
        }
        self.out = y;
        y
    }
}
/// How much the curve through four points lets through at a frequency.
fn between(d: f32, w: f32) -> f32 {
    let h = [
        -d * (d - 1.0) * (d - 2.0) / 6.0,
        (d + 1.0) * (d - 1.0) * (d - 2.0) * 0.5,
        -(d + 1.0) * d * (d - 2.0) * 0.5,
        (d + 1.0) * d * (d - 1.0) / 6.0,
    ];
    let (mut re, mut im) = (0.0, 0.0);
    for (i, h) in h.iter().enumerate() {
        let (s, c) = (w * i as f32).sin_cos();
        re += h * c;
        im += h * s;
    }
    (re * re + im * im).sqrt()
}
/// How many samples one of the filters that make a string stiff holds back a frequency.
fn slow(c: f32, w: f32) -> f32 {
    1.0 - 2.0 * (c * w.sin()).atan2(1.0 + c * w.cos()) / w
}
/// How much those filters have to bend, so that the tenth overtone is so many cents sharp.
fn stiffness(w: f32, round: f32, cents: f32) -> f32 {
    let k = 10f32.min((2.4 / w).floor()).max(2.0);
    let wk = w * k * 2f32.powf(cents * (k * k - 1.0) / 99.0 / 1200.0);
    let want = TAU / w - TAU * k / wk;
    let (mut lo, mut hi) = (-0.99f32, 0.0f32);
    for _ in 0..18 {
        let c = (lo + hi) * 0.5;
        let far = STAGES as f32 * (slow(c, w) - slow(c, wk));
        // More would not leave room for the string itself.
        if far > want || STAGES as f32 * slow(c, w) > round * 0.7 { lo = c } else { hi = c }
    }
    hi
}

pub(super) struct Strings {
    two: [Loop; 2],
    at: usize,
    push: Curve,
    cut: Curve,
    svf: [Svf; 2],
    g: [f32; 2],
    hold: [f32; 2],
    spread: [[f32; SPREAD_LINE]; SPREAD],
    spread_by: [usize; SPREAD],
    /// Seconds since the last stroke, and whether it still has to come.
    since: f32,
    struck: bool,
    quiet: f32,
    gain: f32,
}
impl Strings {
    pub(super) fn new() -> Strings {
        Strings {
            two: [Loop::new(), Loop::new()],
            at: 0,
            push: Curve::default(),
            cut: Curve::default(),
            svf: Default::default(),
            g: [0.0; 2],
            hold: [0.0; 2],
            spread: [[0.0; SPREAD_LINE]; SPREAD],
            spread_by: [1; SPREAD],
            since: 0.0,
            struck: false,
            quiet: 0.0,
            gain: 0.0,
        }
    }
    /// `anew` says that nothing sounded before.
    pub(super) fn begin(&mut self, anew: bool) {
        if anew {
            self.two.iter_mut().for_each(Loop::clear);
            (self.push, self.cut, self.svf, self.g, self.hold, self.gain) = Default::default();
            self.spread.iter_mut().for_each(|l| l.fill(0.0));
        }
        self.push.start();
        self.cut.start();
        (self.since, self.struck, self.quiet) = (0.0, true, 0.0);
    }

    /// Fills `out`. False once there is nothing more to hear.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run(&mut self, out: &mut [[f32; 2]], s: &StringSettings, hz: f32, vel: f32, off: Option<f32>, release: f32, natural: f32, again: f32, rate: f32, rng: &mut Rng) -> bool {
        let n = out.len();
        let dt = n as f32 / rate;
        if again > 0.0 && off.is_none() && self.since > 1.0 / again {
            self.push.start();
            (self.since, self.struck) = (0.0, true);
        }
        if off.is_some() {
            self.push.stop();
            self.cut.stop();
        }
        let env = |a: f32, d: f32, s: f32, r: f32| Env { attack: a, decay: d, sustain: s, release: r, ..Env::default() };
        let was = self.push.now;
        let now = self.push.step(&env(s.push_attack, s.push_decay, s.push_sustain, release), dt);
        let open = self.cut.step(&env(s.high_cut_attack, s.high_cut_decay, s.high_cut_sustain, release), dt);
        let hz = hz * 2f32.powf(s.tension * vel * vel * (-self.since / 0.12).exp() / 1200.0);
        self.since += dt;

        let fade = |t: f32| if off.is_some() { (t * natural).min(release) } else { t * natural };
        let hz2 = hz * s.ratio_2 * 2f32.powf(s.detune_2 / 1200.0);
        let mut ways = [Way::default(); 2];
        if s.mix < 1.0 || s.couple > 0.0 {
            ways[0] = self.two[0].aim(hz, s.odd, fade(s.decay), fade(s.high_decay), s.high_from, s.steep, s.stiff, s.at, rate);
        }
        if s.mix > 0.0 || s.couple > 0.0 {
            ways[1] = self.two[1].aim(hz2, s.odd_2, fade(s.decay_2), fade(s.high_decay_2), s.high_from, s.steep, s.stiff, s.at, rate);
        }
        let mut step = [0.0; 2];
        for i in 0..2 {
            let l = &mut self.two[i];
            if l.back == 0.0 {
                l.back = ways[i].back;
            }
            step[i] = (ways[i].back - l.back) / n as f32;
        }
        // What drives it. The volume is about the same on every key and wherever the treble is cut.
        let high = (s.high_cut * 2f32.powf(s.high_cut_env * open - s.high_cut_velocity * (1.0 - vel))).clamp(20.0, rate * 0.45);
        let to = [svf_g(high, rate), svf_g(s.low_cut, rate)];
        if self.g[0] == 0.0 {
            self.g = to;
        }
        let grow = [(to[0] - self.g[0]) / n as f32, (to[1] - self.g[1]) / n as f32];
        let k = [1.414 * 0.05f32.powf(s.high_cut_ring), 1.414 * 0.05f32.powf(s.low_cut_ring)];
        let bright = (rate * 0.32 / high.max(hz)).max(1.0).sqrt();
        if self.struck {
            let round = rate / hz.max(60.0);
            self.spread_by = [0.071, 0.113, 0.177, 0.271].map(|k| ((round * k) as usize).clamp(1, SPREAD_LINE - 1));
        }
        let pluck = if std::mem::take(&mut self.struck) && s.pluck > SILENT { db(s.pluck) } else { 0.0 };
        let long = 0.1 * s.push_decay + s.push_sustain * s.push_sustain * fade(s.decay) / 13.8;
        let noise = if s.noise > SILENT { db(s.noise) * 1.7 / (1.0 + hz * long).sqrt() } else { 0.0 };
        let drive = db(s.push_drive);
        // The deepest strings would only be one tall click, so below 60 Hz they stop growing.
        let one = (rate / hz.max(60.0)).sqrt();
        let pace = (s.noise_rate / rate).min(1.0);
        let turn = (s.couple * 0.12).sin_cos();
        let gain = db(s.level);
        let from = if self.gain == 0.0 { gain } else { self.gain };
        self.gain = gain;
        let (left, right) = ([1.0, 1.0 - s.apart], [1.0 - s.apart, 1.0]);
        // Two strings that do not beat together are only as loud as one.
        let mix = [(1.0 - s.mix).sqrt(), s.mix.sqrt()];
        let mut loud = 0f32;
        for (i, o) in out.iter_mut().enumerate() {
            let t = (i + 1) as f32 / n as f32;
            // The push: a short click and noise, through both filters.
            let mut e = 0.0;
            if now > 0.0 || was > 0.0 || self.since < 0.3 {
                self.hold[1] += pace;
                if self.hold[1] >= 1.0 {
                    self.hold[1] -= 1.0;
                    self.hold[0] = rng.next();
                }
                let mut click = if i == 0 { pluck * one } else { 0.0 };
                for (l, by) in self.spread.iter_mut().zip(self.spread_by) {
                    let old = l[(self.at + SPREAD_LINE - by) % SPREAD_LINE];
                    let new = click + old * 0.6;
                    l[self.at % SPREAD_LINE] = new;
                    click = old - new * 0.6;
                }
                e = click + self.hold[0] * noise * (was + (now - was) * t);
                (0..2).for_each(|j| self.g[j] += grow[j]);
                e = self.svf[0].run(e, self.g[0], k[0]).0 * bright;
                if s.low_cut > 20.0 || s.low_cut_ring > 0.0 {
                    e = self.svf[1].run(e, self.g[1], k[1]).2;
                }
                if s.push_drive > 0.0 {
                    e = soft(e * drive, 1.0) * (1.0 + 1.0 / drive) * 0.5;
                }
                e *= LEVEL;
            }
            let mut y = [0.0; 2];
            for j in 0..2 {
                if ways[j].on {
                    let l = &mut self.two[j];
                    l.back += step[j];
                    y[j] = l.read(self.at, l.back, &ways[j], s.buzz);
                }
            }
            if s.couple > 0.0 {
                // A turn never adds anything, so the strings can only trade what they have.
                y = [y[0] * turn.1 - y[1] * turn.0, y[0] * turn.0 + y[1] * turn.1];
            }
            for j in 0..2 {
                if ways[j].on {
                    let line = &mut self.two[j].line;
                    line[self.at] = y[j] + e;
                    // The wave that runs the other way comes back turned over.
                    line[(self.at + LINE - ways[j].at) % LINE] -= e;
                }
            }
            self.at = (self.at + 1) % LINE;
            let g = from + (gain - from) * t;
            let y = [y[0] * mix[0] * g, y[1] * mix[1] * g];
            loud = loud.max(y[0].abs()).max(y[1].abs());
            *o = [y[0] * left[0] + y[1] * left[1], y[0] * right[0] + y[1] * right[1]];
        }
        self.quiet = if loud < 1e-5 && now <= 0.0 { self.quiet + dt } else { 0.0 };
        self.quiet < 0.2 && off.is_none_or(|t| t < release * 1.2 + 0.02)
    }
}
