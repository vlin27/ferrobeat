//! Keeps the movement of a large effect going. Nothing here allocates.

use super::bass::Wave1;
use super::*;
use crate::motion::Lfo;
use crate::moves::{Follow, From, LANES, LFOS, MACROS, Moves, PATTERNS, SOURCES, nudge, part_knob};

#[derive(Clone, Copy, Default)]
struct Playing {
    /// How far along the pattern it is, 0 to 1.
    t: f64,
    /// Which pattern it plays, if it has begun.
    slot: Option<usize>,
    out: f32,
    done: bool,
}

pub struct Mover {
    /// How far each source is.
    pub now: [f32; SOURCES],
    /// Whether something hit just now.
    pub hit: bool,
    lfo: [Wave1; LFOS],
    lane: [Playing; LANES],
    /// The follower: its two filters for each side, and how loud it finds the sound.
    low: [f32; 2],
    high: [f32; 2],
    loud: f32,
    /// The same twice more, to notice hits.
    quick: f32,
    slow: f32,
    since: f32,
    rng: Rng,
}
impl Mover {
    pub fn new() -> Mover {
        Mover {
            now: [0.0; SOURCES],
            hit: false,
            lfo: Default::default(),
            lane: Default::default(),
            low: [0.0; 2],
            high: [0.0; 2],
            loud: 0.0,
            quick: 0.0,
            slow: 0.0,
            since: 1.0,
            rng: Rng(0x3a7f_19c5),
        }
    }

    /// Moves everything on by the length of `x`, the sound that goes in. `pos` is the place in the song at
    /// its start, if it plays, and `ticks` how much of it passes per frame.
    pub fn step(&mut self, m: &Moves, x: &[[f32; 2]], rate: f32, pos: Option<f64>, ticks: f64) {
        let dt = x.len() as f32 / rate;
        let far = ticks * x.len() as f64;
        self.now[From::Always as usize] = 1.0;
        self.now[From::Macro1 as usize..][..MACROS].copy_from_slice(&m.macros);
        self.now[From::PadX as usize] = m.pad[0];
        self.now[From::PadY as usize] = m.pad[1];
        // What turns the movements themselves is a moment old, at most a third of a millisecond.
        let mut parts = (m.lfo, m.lane, m.follow);
        m.bend(&self.now, |to, by| {
            if let Some(k) = part_knob(&mut parts.0, &mut parts.1, &mut parts.2, to) {
                nudge(k, by);
            }
        });
        let (lfos, lanes, follow) = &parts;

        let hit = self.listen(follow, x, rate, dt);
        self.hit = hit;
        self.now[From::Loud as usize] = {
            let db = 20.0 * self.loud.max(1e-6).log10();
            ((db - follow.floor) / (follow.top - follow.floor).max(1.0)).clamp(0.0, 1.0)
        };
        for (i, (w, l)) in self.lfo.iter_mut().zip(lfos).enumerate() {
            if l.hits && hit {
                w.at = 0.0;
            } else if let (Some(p), true, false) = (pos, l.sync, l.hits) {
                w.at = p / (l.steps as f64 * STEP as f64);
            }
            let l = Lfo { shape: l.shape, sync: l.sync, up: l.up, rate: l.rate, steps: l.steps, phase: l.phase, ..Lfo::default() };
            self.now[From::Lfo1 as usize + i] = w.step(&l, dt, far, 1.0, &mut self.rng);
        }
        for (i, (p, l)) in self.lane.iter_mut().zip(lanes).enumerate() {
            let long = l.steps as f64 * STEP as f64;
            let want = (l.slot.round() as usize).clamp(1, PATTERNS) - 1;
            let before = p.t;
            match pos {
                _ if l.hits && hit => (p.t, p.done) = (0.0, false),
                Some(at) if !l.hits => p.t = (at / long).fract(),
                _ => {
                    let t = p.t + far / long;
                    p.done = l.once && (p.done || t >= 1.0);
                    p.t = if p.done { 1.0 } else { t.fract() };
                }
            }
            if p.slot.is_none() || !l.wait || p.t < before || p.done {
                p.slot = Some(want);
            }
            let to = match p.slot.and_then(|s| m.pattern(s)) {
                Some(d) => d.height(p.t as f32),
                None => 1.0 - p.t as f32,
            };
            p.out += (to - p.out) * if l.smooth > 0.0 { 1.0 - (-dt / (l.smooth * 0.4)).exp() } else { 1.0 };
            self.now[From::Lane1 as usize + i] = p.out;
        }
    }

    /// Follows the loudness, and says whether something hit just now.
    fn listen(&mut self, f: &Follow, x: &[[f32; 2]], rate: f32, dt: f32) -> bool {
        let one = |hz: f32| 1.0 - (-TAU * hz / rate).exp();
        let (under, over) = (one(f.low_cut), one(f.high_cut));
        let (cut, dull) = (f.low_cut > 20.0, f.high_cut < 20000.0);
        let mut top = 0.0f32;
        for v in x {
            for c in 0..2 {
                let mut y = v[c];
                if dull {
                    self.high[c] += (y - self.high[c]) * over;
                    y = self.high[c];
                }
                if cut {
                    self.low[c] += (y - self.low[c]) * under;
                    y -= self.low[c];
                }
                top = top.max(y.abs());
            }
        }
        let go = |from: f32, up: f32, down: f32| from + (top - from) * (1.0 - (-dt / if top > from { up } else { down }).exp());
        self.loud = go(self.loud, f.attack, f.release);
        self.quick = go(self.quick, 0.0005, 0.03);
        self.slow = go(self.slow, 0.03, 0.15);
        self.since += dt;
        let hit = self.quick > 0.01 && self.quick > self.slow * 1.8 && self.since > 0.06;
        if hit {
            (self.since, self.slow) = (0.0, self.quick);
        }
        hit
    }
}
