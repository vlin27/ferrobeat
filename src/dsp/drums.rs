//! The Drums instrument. One player per channel, with a pool of strikes: each hit of a pad is one, and ends by
//! itself. Nothing here allocates after construction.

use super::bass::{Curve, Halve, Hit, Ladder, Wave1, bend, distort, fall, soft};
use super::*;
use crate::bass::BassFilter;
use crate::drums::*;
use crate::drums::Pad;
use crate::motion::{self, ENVS, LFOS, SOURCES, Source};

pub use super::bass::Beat as Moment;

const STRIKES: usize = 48;
const QUEUE: usize = 256;
const HELD: usize = 16;
const MODES: usize = 24;
/// How long a hit that is cut off takes to fade, in seconds. Shorter would click.
const CUT: f32 = 0.004;

/// How the modes of a round skin sound against its lowest, with their rings and spokes.
const ROUND: [(f32, u8); MODES] = [
    (1.0, 0), (1.5933, 1), (2.1355, 2), (2.2954, 0), (2.6531, 3), (2.9173, 1), (3.1555, 4), (3.5001, 2), (3.5985, 0),
    (3.6475, 5), (4.0589, 3), (4.1317, 6), (4.2304, 1), (4.6010, 4), (4.6103, 7), (4.8319, 2), (4.9033, 0), (5.0840, 8),
    (5.1308, 5), (5.4122, 3), (5.5404, 1), (5.6509, 6), (5.9765, 4), (6.1528, 2),
];
/// The same for a square plate: its two whole numbers.
const PLATE: [(u8, u8); MODES] = [
    (1, 1), (1, 2), (2, 2), (1, 3), (2, 3), (1, 4), (3, 3), (2, 4), (3, 4), (1, 5), (2, 5), (4, 4), (3, 5), (1, 6),
    (2, 6), (4, 5), (3, 6), (1, 7), (5, 5), (2, 7), (4, 6), (3, 7), (5, 6), (1, 8),
];

/// Pads that go to a mixer insert of their own, and copies for a shared effect.
pub struct Out {
    pub insert: usize,
    pub buf: [[f32; 2]; crate::plugins::BLOCK],
}

/// A hit on its way: which pad, and what the note says.
#[derive(Clone, Copy)]
struct Due {
    at: usize,
    pad: usize,
    vel: f32,
    /// Ticks until the note ends. Endless for a live note.
    gate: f64,
    key: u8,
    feel: Feel,
    /// A later strike of the same hit, or a step of a pattern, which nobody lets go of.
    own: bool,
}
#[derive(Clone, Copy)]
struct Held {
    hit: Hit,
    left: f64,
}

/// Doubles the rate for the parts that would fold back as noise otherwise. The mirror of `Halve`.
#[derive(Clone, Copy, Default)]
struct Double {
    buf: [f32; 16],
    i: usize,
}
impl Double {
    fn run(&mut self, x: f32) -> [f32; 2] {
        const H: [f32; 8] =
            [0.31433344, -0.09460322, 0.04605905, -0.02374255, 0.01162484, -0.00503746, 0.00176030, -0.00039440];
        self.buf[self.i] = x;
        self.i = (self.i + 1) % 16;
        let at = |back: usize| self.buf[(self.i + 31 - back) % 16];
        let mut y = 0.0;
        for (n, h) in H.iter().enumerate() {
            y += h * (at(7 - n) + at(8 + n));
        }
        [at(8), y * 2.0]
    }
}

struct Strike {
    active: bool,
    pad: usize,
    born: u64,
    key: u8,
    /// Frames since the hit.
    age: u32,
    vel: f32,
    accent: bool,
    random: f32,
    /// Semitones and loudness that this hit differs by.
    off_tune: f32,
    off_gain: f32,
    feel: Feel,
    gate: f64,
    /// When it began to fade by its own length or the end of the note.
    ended: Option<f32>,
    /// Falls to 0 once something cuts it off.
    fade: f32,
    cut: bool,
    rng: Rng,
    now: [f32; SOURCES],
    env: [Curve; ENVS],
    lfo: [Wave1; LFOS],
    ph: [f32; 2],
    click_at: f32,
    click: [Svf; 2],
    six: [f32; 6],
    low: [[Svf; 2]; 2],
    high: [Svf; 2],
    held_noise: [f32; 2],
    /// Counts towards the next noise of a slow clock.
    clock: f32,
    // The skin, as turning pointers.
    skin: Box<Skin>,
    skin_on: bool,
    real: Voice,
    real_on: bool,
    /// Where each sample is, and whether it plays.
    pos: [f64; LAYERS],
    plays: [bool; LAYERS],
    layer_low: [[Svf; 2]; LAYERS],
    svf: [[Svf; 2]; 2],
    ladder: [Ladder; 2],
    double: [Double; 2],
    halve: [Halve; 2],
    hot: bool,
    crush: (f32, [f32; 2]),
    dc: [f32; 2],
    eq: [Biquad; 4],
    eq_for: [f32; 8],
    boost: Biquad,
    /// Gains at the end of the last slice, to move on from.
    last: Gains,
    quiet: f32,
}
#[derive(Clone, Copy, Default)]
struct Gains {
    tone: f32,
    second: f32,
    noise: f32,
    layers: [f32; LAYERS],
    out: [f32; 2],
    send: f32,
    hz: [f32; 2],
}
#[derive(Clone, Copy)]
struct Skin {
    ratio: [f32; MODES],
    amp: [f32; MODES],
    re: [f32; MODES],
    im: [f32; MODES],
    norm: f32,
}

/// An envelope of a pad: silence, up, hold, down. 1 at the top.
fn hump(t: f32, attack: f32, hold: f32, decay: f32, curve: f32) -> f32 {
    if t < 0.0 {
        return 0.0;
    }
    if t < attack {
        return t / attack;
    }
    down((t - attack - hold).max(0.0) / decay, curve)
}
/// From 1 to exactly 0 as `x` goes from 0 to 1: fast at first, or evenly.
fn down(x: f32, curve: f32) -> f32 {
    let f = fall(x);
    f + ((1.0 - x).max(0.0) - f) * curve
}
/// A Bessel function: how far a ring of a skin with `m` spokes moves at a distance from the middle.
fn bessel(m: u8, x: f32) -> f32 {
    let n = 24;
    let f = |i: usize| {
        let a = PI * (i as f32 + 0.5) / n as f32;
        (m as f32 * a - x * a.sin()).cos()
    };
    (0..n).map(f).sum::<f32>() / n as f32
}

/// How each character bends the generated sound. All leave a quiet sound alone and are about equally loud.
fn color(c: Character, v: f32) -> f32 {
    match c {
        Character::Clean => v,
        Character::Warm => soft(v, 2.2) * 1.06 + 0.09 * v * v,
        Character::Vintage => soft(v * 1.12, 1.35),
        Character::Aggressive => (1.5 * v - 0.42 * v * v * v).clamp(-1.4, 1.4) * 0.8,
    }
}

impl Strike {
    fn new() -> Strike {
        Strike {
            active: false,
            pad: 0,
            born: 0,
            key: 0,
            age: 0,
            vel: 0.0,
            accent: false,
            random: 0.0,
            off_tune: 0.0,
            off_gain: 1.0,
            feel: Feel::default(),
            gate: 0.0,
            ended: None,
            fade: 1.0,
            cut: false,
            rng: Rng(1),
            now: [0.0; SOURCES],
            env: Default::default(),
            lfo: Default::default(),
            ph: [0.0; 2],
            click_at: 0.0,
            click: Default::default(),
            six: [0.0; 6],
            low: Default::default(),
            high: Default::default(),
            held_noise: [0.0; 2],
            clock: 1.0,
            skin: Box::new(Skin { ratio: [1.0; MODES], amp: [0.0; MODES], re: [1.0; MODES], im: [0.0; MODES], norm: 1.0 }),
            skin_on: false,
            real: Voice { ring: Some(Ring::new()), ..Voice::idle() },
            real_on: false,
            pos: [0.0; LAYERS],
            plays: [false; LAYERS],
            layer_low: Default::default(),
            svf: Default::default(),
            ladder: Default::default(),
            double: Default::default(),
            halve: Default::default(),
            hot: false,
            crush: (0.0, [0.0; 2]),
            dc: [0.0; 2],
            eq: Default::default(),
            eq_for: [f32::NAN; 8],
            boost: Biquad::default(),
            last: Gains::default(),
            quiet: 0.0,
        }
    }

    /// The pad's sound with everything that turns its knobs: the pad it morphs to, links, and the kit's own knobs.
    fn turned(&self, d: &Drums) -> PadSound {
        let Some(p) = d.pads.get(self.pad) else { return PadSound::default() };
        let mut s = p.sound;
        let linked = !d.motion.links.is_empty() || !p.links.is_empty();
        if let Some(to) = p.morph_to.and_then(|i| d.pads.get(i)) {
            if linked {
                motion::turn(&d.motion.links, &mut s, &self.now);
                motion::turn(&p.links, &mut s, &self.now);
            }
            let t = s.morph;
            s = p.sound;
            if t > 0.0 {
                morph(&mut s, &to.sound, t);
            }
        }
        if linked {
            motion::turn(&d.motion.links, &mut s, &self.now);
            motion::turn(&p.links, &mut s, &self.now);
        }
        let k = &d.sound;
        if k.decay != 1.0 {
            for v in [&mut s.tone_decay, &mut s.second_decay, &mut s.noise_decay, &mut s.skin_decay, &mut s.real_ring] {
                *v *= k.decay;
            }
            if s.length < ENDLESS {
                s.length *= k.decay;
            }
        }
        s.tune += k.tune;
        s.bass -= k.tone;
        s.treble += k.tone;
        s.drive += k.drive;
        s.level += k.fader(s.part);
        s
    }

    /// Notes where everything stands that a hit does not move by itself.
    fn look(&mut self, d: &Drums) {
        let m = &d.motion;
        let n = &mut self.now;
        n[Source::Always as usize] = 1.0;
        n[Source::Macro1 as usize..][..m.macros.len()].copy_from_slice(&m.macros);
        n[Source::PadX as usize] = m.pad[0];
        n[Source::PadY as usize] = m.pad[1];
        n[Source::Velocity as usize] = self.vel;
        n[Source::Key as usize] = ((self.key as f32 - 24.0) / 48.0).clamp(0.0, 1.0);
        n[Source::Accent as usize] = self.accent as u8 as f32;
        n[Source::Random as usize] = self.random;
    }
    /// Moves the envelopes and wobbles that links read. Half a slice behind, a sixth of a millisecond.
    fn movement(&mut self, d: &Drums, dt: f32, ticks: f64) {
        self.look(d);
        let since = self.age as f32 * dt;
        let m = &d.motion;
        let (envs, lfos) = m.bent(&self.now);
        if self.ended.is_some() {
            self.env.iter_mut().for_each(Curve::stop);
        }
        for (i, (c, e)) in self.env.iter_mut().zip(&envs).enumerate() {
            self.now[Source::Env1 as usize + i] = c.step(e, dt);
        }
        for (i, (w, l)) in self.lfo.iter_mut().zip(&lfos).enumerate() {
            self.now[Source::Lfo1 as usize + i] = w.step(l, dt, ticks, since, &mut self.rng);
        }
    }

    /// Everything that is settled at the moment of the hit.
    fn begin(&mut self, due: &Due, d: &Drums, born: u64, free: &[Wave1; LFOS], rng: &mut Rng) {
        let Some(p) = d.pads.get(due.pad) else { return };
        let any = |r: &mut Rng| r.next() * 0.5 + 0.5;
        (self.active, self.pad, self.born, self.key, self.age) = (true, due.pad, born, due.key, 0);
        (self.vel, self.accent, self.random) = (due.vel, due.vel > 0.9, any(rng));
        (self.feel, self.gate, self.ended, self.fade, self.cut) = (due.feel, due.gate, None, 1.0, false);
        let human = (p.sound.human + d.sound.human).min(1.0);
        let vintage = if p.sound.sound_character == Character::Vintage { 0.08 } else { 0.0 };
        self.off_tune = rng.next() * (0.35 * human + vintage);
        self.off_gain = db(rng.next() * 3.0 * human);
        let seed = (any(rng) * 4e9) as u32 | 1;
        self.rng = Rng(if p.sound.noise_same { 0x5EED_0001 + due.pad as u32 * 977 } else { seed });
        self.now = [0.0; SOURCES];
        self.env = Default::default();
        self.env.iter_mut().for_each(Curve::start);
        for (i, w) in self.lfo.iter_mut().enumerate() {
            *w = if d.motion.lfo[i].free { free[i] } else { Wave1 { rnd: [rng.next(), rng.next()], ..Wave1::default() } };
        }
        self.look(d);
        let s = self.turned(d);
        self.ph = [s.tone_phase, s.second_phase];
        self.click_at = 0.0;
        (self.click, self.low, self.high, self.layer_low) = Default::default();
        self.six = if s.noise_same { [0.0, 0.17, 0.34, 0.5, 0.67, 0.84] } else { std::array::from_fn(|_| any(rng)) };
        (self.svf, self.ladder, self.double, self.halve) = Default::default();
        (self.held_noise, self.clock, self.hot, self.crush, self.dc) = ([0.0; 2], 1.0, false, (1.0, [0.0; 2]), [0.0; 2]);
        self.eq.iter_mut().for_each(|t| t.z = [[0.0; 2]; 2]);
        self.boost.z = [[0.0; 2]; 2];
        self.eq_for = [f32::NAN; 8];
        self.last = Gains { hz: [f32::NAN; 2], ..Gains::default() };
        self.quiet = 0.0;
        self.skin_on = s.skin_level > SILENT;
        if self.skin_on {
            self.strike_skin(&s);
        }
        self.real_on = s.real_level > SILENT;
        self.real.active = false;
        if self.real_on {
            self.real.start(0, STEP_KEY, due.vel.max(0.05), f64::INFINITY, 0, seed as u64);
        }
        self.plays = [false; LAYERS];
    }
    fn strike_skin(&mut self, s: &PadSound) {
        // Harder hits are brighter, as with a real stick.
        let hard = (s.mallet + (self.vel - 0.8) * 0.35).clamp(0.0, 1.0);
        let top = 220.0 * 70f32.powf(hard);
        let k = &mut *self.skin;
        let spot = s.hit_spot * 0.93;
        let (mut sum, mut square) = (0.0, 0.0);
        for i in 0..MODES {
            let ((r, m), (a, b)) = (ROUND[i], PLATE[i]);
            let plate = ((a * a + b * b) as f32 / 2.0).sqrt();
            k.ratio[i] = r + (plate - r) * s.skin_shape;
            // The zero of the Bessel function for this mode is where the rim is.
            let round = bessel(m, 2.4048 * r * spot) * if m == 0 { 1.0 } else { 1.5 };
            let at = 0.5 + 0.47 * spot;
            let flat = (a as f32 * PI * at).sin() * (b as f32 * PI * (0.5 + 0.31 * spot)).sin();
            let move_ = round + (flat - round) * s.skin_shape;
            let hz = s.skin_pitch * k.ratio[i];
            k.amp[i] = move_ * (-(hz / top).powi(2) * 0.7).exp() / (1.0 + 0.12 * (k.ratio[i] - 1.0));
            (k.re[i], k.im[i]) = (1.0, 0.0);
            sum += k.amp[i].abs();
            square += k.amp[i] * k.amp[i];
        }
        k.norm = 1.0 / (0.45 * sum + 0.55 * square.sqrt()).max(1e-3);
    }

    /// At most `SLICE` frames. Adds to `out`, and returns what a send gets of it.
    #[allow(clippy::too_many_arguments)]
    fn render(&mut self, y: &mut [[f32; 2]], s: &PadSound, p: &Pad, layers: &[Option<Arc<Sample>>], made: &mut Instrument, play: &Moment) {
        let (n, rate) = (y.len(), play.rate);
        let dt = 1.0 / rate;
        let (t0, t1) = (self.age as f32 * dt, (self.age as usize + n) as f32 * dt);
        let fresh = self.age == 0;
        let per = 1.0 / n as f32;
        let tune = 2f32.powf((s.tune + self.off_tune + play.pitch + self.feel.fine / 100.0) / 12.0);
        let ch = s.sound_character;
        let mut busy = false;
        let last = self.last;
        let mut x = [[0.0f32; 2]; SLICE];
        let x = &mut x[..n];
        let gain = |level: f32| if level > SILENT { db(level) } else { 0.0 };

        // The tones. Their pitch is worked out at both ends of the slice, and moves evenly in between.
        let slide = |t: f32, from: f32, to: f32, time: f32| to * (from / to).powf(down((t / time).max(0.0), s.pitch_curve));
        let ring = s.ring_mod;
        let tone = gain(s.tone_level);
        let second = gain(s.second_level);
        let low_hz = slide(t1 - s.tone_delay, s.pitch_start, s.pitch_end, s.pitch_time) * tune;
        if tone > 0.0 || second > 0.0 || last.tone > 0.0 || last.second > 0.0 {
            let (a0, a1) = (t0 - s.tone_delay, t1 - s.tone_delay);
            let env = |t: f32| hump(t, s.tone_attack, s.tone_hold, s.tone_decay, s.tone_curve);
            let env2 = |t: f32| hump(t, s.second_attack, 0.0, s.second_decay, s.tone_curve);
            let (g0, g1) = (if fresh { env(a0) * tone } else { last.tone }, env(a1) * tone);
            let (h0, h1) = (if fresh { env2(a0) * second } else { last.second }, env2(a1) * second);
            (self.last.tone, self.last.second) = (g1, h1);
            let end = s.pitch_end * s.second_ratio;
            let begin = end * (s.pitch_start / s.pitch_end).powf(s.second_slide);
            let time = s.pitch_time * s.second_time;
            let to = [low_hz, slide(a1, begin, end, time) * tune].map(|f| (f * dt).min(0.45));
            let from = if last.hz[0].is_nan() {
                [slide(a0, s.pitch_start, s.pitch_end, s.pitch_time), slide(a0, begin, end, time)].map(|f| (f * tune * dt).min(0.45))
            } else {
                last.hz
            };
            self.last.hz = to;
            let any = g0 > 1e-5 || g1 > 1e-5 || h0 > 1e-5 || h1 > 1e-5;
            busy |= any || a1 < s.tone_attack.max(s.second_attack) + s.tone_hold;
            if any {
                let grow = 1.0 + 6.0 * s.harmonics.abs();
                let lean = if s.harmonics < 0.0 { 0.9 * s.harmonics.abs() } else { 0.0 };
                let (zero, full) = (lean.tanh(), 1.0 / (grow + lean).tanh().max(0.2));
                let wave = |t: f32, step: f32| match s.tone_wave {
                    ToneWave::Sine => (t * TAU).sin(),
                    ToneWave::Triangle => 1.0 - 4.0 * ((t + 0.25).fract() - 0.5).abs(),
                    ToneWave::Square => osc(Wave::Square, t, step, 0.5) * 0.7,
                    ToneWave::Saw => osc(Wave::Saw, (t + 0.5).fract(), step, 0.5) * 0.8,
                };
                let two = second > 0.0 || h0 > 0.0 || ring > 0.0;
                for (i, f) in x.iter_mut().enumerate() {
                    if a0 + i as f32 * dt < 0.0 {
                        continue;
                    }
                    let k = (i as f32 + 0.5) * per;
                    let mut v = wave(self.ph[0], from[0]);
                    let (da, db_) = (from[0] + (to[0] - from[0]) * k, from[1] + (to[1] - from[1]) * k);
                    self.ph[0] = (self.ph[0] + da).fract();
                    let mut w = 0.0;
                    if two {
                        w = wave(self.ph[1], db_);
                        self.ph[1] = (self.ph[1] + db_).fract();
                        v += (v * w * 1.4 - v) * ring;
                    }
                    if s.harmonics != 0.0 {
                        let bent = ((v * grow + lean).tanh() - zero) * full;
                        v += (bent - v) * (s.harmonics.abs() * 4.0).min(1.0);
                    }
                    let k = i as f32 * per;
                    let out = v * (g0 + (g1 - g0) * k) + w * (h0 + (h1 - h0) * k);
                    f[0] = color(ch, out);
                }
            }
        }

        // The click, short enough to need its envelope frame by frame.
        if s.click_level > SILENT && t0 < s.click_decay {
            busy = true;
            let g = db(s.click_level);
            let step = (s.click_freq * tune * dt).min(0.45);
            let (gb, gl) = (svf_g(s.click_freq * tune, rate), svf_g(s.click_low_cut, rate));
            for (i, f) in x.iter_mut().enumerate() {
                let e = fall((t0 + i as f32 * dt) / s.click_decay);
                let tick = (self.click_at * TAU).cos();
                self.click_at += step;
                let hiss = self.click[0].run(self.rng.next(), gb, 1.2).1 * 2.2;
                let mut v = tick + (hiss - tick) * s.click_noise;
                if s.click_low_cut > 20.0 {
                    v = self.click[1].run(v, gl, 1.41).2;
                }
                f[0] += v * e * g;
            }
        }

        let mut wide = false;
        if self.skin_on {
            busy |= self.play_skin(x, s, tune, rate, t0, gain(s.skin_level));
        }
        x.iter_mut().for_each(|f| f[1] = f[0]);

        // Noise and metal.
        let level = gain(s.noise_level);
        if level > 0.0 || last.noise > 0.0 {
            let hands = (s.claps.round() - 1.0).max(0.0);
            let tail = hands * s.clap_gap;
            let env = |t: f32| {
                let t = t - s.noise_delay;
                if t < 0.0 {
                    0.0
                } else if t < tail {
                    let e = fall((t % s.clap_gap) / (s.clap_gap * 0.9).min(0.012));
                    e * if s.noise_attack > 0.0 { (t / s.noise_attack).min(1.0) } else { 1.0 }
                } else {
                    hump(t - tail, if hands > 0.0 { 0.0 } else { s.noise_attack }, s.noise_hold, s.noise_decay, s.noise_curve)
                }
            };
            let (g0, g1) = (if fresh { env(t0) * level } else { last.noise }, env(t1) * level);
            self.last.noise = g1;
            busy |= t1 < s.noise_delay + tail + s.noise_attack + s.noise_hold + s.noise_decay;
            if g0 > 1e-6 || g1 > 1e-6 {
                let sweep = 2f32.powf(s.noise_sweep * down(((t0 - s.noise_delay) / s.noise_sweep_time).max(0.0), 0.0)) * tune;
                let gl = svf_g((s.noise_low_cut * sweep).max(20.0), rate);
                let top = s.noise_high_cut * sweep;
                let gh = if s.noise_high_cut < 20000.0 && top < rate * 0.44 { Some(svf_g(top, rate)) } else { None };
                let ring = 0.765 * 0.06f32.powf(s.noise_low_ring);
                // The same noise is spread thinner at a higher rate.
                let even = (rate / 48000.0).sqrt() * 1.15;
                let metal = s.metal;
                let sides = if s.width > 0.0 && metal < 1.0 { 2 } else { 1 };
                wide |= sides == 2;
                let steps: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0].map(|hz: f32| (hz * s.metal_pitch * tune * dt).min(0.45));
                let slow = (24000.0 / rate).min(1.0);
                for (i, f) in x.iter_mut().enumerate() {
                    let mut six = 0.0;
                    if metal > 0.0 {
                        for (p, d) in self.six.iter_mut().zip(steps) {
                            six += osc(Wave::Square, *p, d, 0.5);
                            *p = (*p + d).fract();
                        }
                        six *= 0.42;
                    }
                    let g = (g0 + (g1 - g0) * i as f32 * per) * even;
                    let first = self.rng.next();
                    self.clock += slow;
                    let fresh = self.clock >= 1.0;
                    self.clock -= fresh as u8 as f32;
                    for c in 0..sides {
                        let mut r = if c == 0 { first } else { first + (self.rng.next() - first) * s.width };
                        match ch {
                            Character::Clean => {}
                            Character::Warm => r = (r + self.rng.next()) * 0.71,
                            // A machine with a slow clock makes new noise only so often.
                            Character::Vintage => {
                                if fresh {
                                    self.held_noise[c] = r * 1.14;
                                }
                                r = self.held_noise[c];
                            }
                            Character::Aggressive => r = r.signum() * r.abs().sqrt() * 0.82,
                        }
                        let v = r + (six - r) * metal;
                        let v = self.low[c][0].run(v, gl, 1.848).2;
                        let mut v = self.low[c][1].run(v, gl, ring).2;
                        if let Some(gh) = gh {
                            v = self.high[c].run(v, gh, 1.41).0;
                        }
                        f[c] += v * g;
                        if sides == 1 {
                            f[1] += v * g;
                        }
                    }
                }
            }
        }

        if self.real_on && self.real.active {
            wide |= s.width > 0.0;
            if let Instrument::Struck(r) = made {
                (r.body, r.tune, r.ring, r.tone, r.damping, r.knock, r.width) =
                    (s.real, s.real_tune + 12.0 * tune.log2(), s.real_ring.clamp(0.05, 24.0), s.real_tone, s.real_damp, s.real_knock, s.width);
            }
            let mut r = [[0.0f32; 2]; SLICE];
            let at = Play { ins: made, sample: None, rate, ticks: play.ticks, pitch: 0.0 };
            self.real.render(&mut r[..n], &at);
            // The voice is as loud as the hit already, which is this pad's own business.
            let g = gain(s.real_level) * 1.4 / self.vel.max(0.05);
            for (f, r) in x.iter_mut().zip(&r) {
                f[0] += r[0] * g;
                f[1] += r[1] * g;
            }
            busy |= self.real.active;
        }

        let all = gain(s.samples_level);
        for i in 0..LAYERS {
            if !self.plays[i] {
                continue;
            }
            let (Some(l), Some(smp)) = (p.layers.get(i), layers.get(i).and_then(|s| s.as_ref())) else {
                self.plays[i] = false;
                continue;
            };
            let late = s.samples_delay + l.delay;
            if t1 <= late {
                busy = true;
                continue;
            }
            wide = true;
            let frames = smp.frames.len() as f64;
            let (lo, hi) = ((l.start.min(l.end) as f64 * frames).floor(), (l.start.max(l.end) as f64 * frames).ceil());
            let env = |t: f32| {
                let t = t - late;
                let up = if l.attack > 0.0 { (t / l.attack).clamp(0.0, 1.0) } else { 1.0 };
                let fall = if l.decay < ENDLESS { l.sustain + (1.0 - l.sustain) * down((t - l.attack).max(0.0) / l.decay, 0.0) } else { 1.0 };
                up * fall * gain(l.level) * all
            };
            let first = self.pos[i] == 0.0;
            let (g0, g1) = (if first { env(t0.max(late)) } else { last.layers[i] }, env(t1));
            self.last.layers[i] = g1;
            let step = smp.rate as f64 / rate as f64 * 2f64.powf(((l.tune + s.samples_tune) / 12.0) as f64) * tune as f64;
            let side = [1.0 - l.pan.max(0.0), 1.0 + l.pan.min(0.0)];
            let cut = (l.high_cut < 20000.0).then(|| svf_g(l.high_cut, rate));
            let wait = ((late - t0) * rate).ceil().max(0.0) as usize;
            for (j, f) in x.iter_mut().enumerate().skip(wait) {
                let at = if l.reverse { hi - 1.0 - self.pos[i] } else { lo + self.pos[i] };
                if self.pos[i] >= hi - lo {
                    self.plays[i] = false;
                    break;
                }
                // The last moments fade, so that a cut in the middle of a file does not click.
                let end = ((hi - lo - self.pos[i]) / (0.001 * smp.rate as f64)).min(1.0) as f32;
                let mut v = smp.at(at);
                if let Some(g) = cut {
                    v = std::array::from_fn(|c| self.layer_low[i][c].run(v[c], g, 1.41).0);
                }
                let g = (g0 + (g1 - g0) * j as f32 * per) * end;
                f[0] += v[0] * g * side[0];
                f[1] += v[1] * g * side[1];
                self.pos[i] += step;
            }
            busy |= self.plays[i];
        }

        let sides = if wide { 2 } else { 1 };
        self.treat(x, s, sides, t0, low_hz, play);

        // Its length, its place and its loudness.
        if self.ended.is_none() && (s.length < ENDLESS && t1 > s.length || s.gate && self.gate <= 0.0) {
            self.ended = Some(if s.gate && self.gate <= 0.0 { t0 } else { s.length });
        }
        let release = s.release * self.feel.release;
        let ends = |t: f32| self.ended.map_or(1.0, |e| fall((t - e).max(0.0) / release));
        let rise = |t: f32| if s.attack > 0.0 { (t / s.attack).min(1.0) } else { 1.0 };
        let loud = (1.0 - s.velocity * (1.0 - self.vel)) * self.off_gain * gain(s.level) * std::f32::consts::FRAC_1_SQRT_2;
        let pan = (s.pan + self.feel.pan).clamp(-1.0, 1.0);
        let side = [1.0 - pan.max(0.0), 1.0 + pan.min(0.0)];
        let fade0 = self.fade;
        if self.cut {
            self.fade = (self.fade - n as f32 * dt / CUT).max(0.0);
        }
        let to = side.map(|g| g * loud * ends(t1) * rise(t1) * self.fade);
        let from = if fresh { side.map(|g| g * loud * rise(0.0) * fade0) } else { last.out };
        self.last.out = to;
        let mut top = 0.0f32;
        for (i, (o, f)) in y.iter_mut().zip(x.iter()).enumerate() {
            let k = i as f32 * per;
            for c in 0..2 {
                o[c] = f[c.min(sides - 1)] * (from[c] + (to[c] - from[c]) * k);
                top = top.max(o[c].abs());
            }
        }
        self.age += n as u32;
        self.gate -= n as f64 * play.ticks;
        // Filters go on ringing for a while.
        self.quiet = if busy || top > 1e-5 { 0.0 } else { self.quiet + n as f32 * dt };
        if self.quiet > 0.02 || self.fade <= 0.0 || self.ended.is_some_and(|e| t1 > e + release) {
            self.active = false;
        }
    }

    fn play_skin(&mut self, x: &mut [[f32; 2]], s: &PadSound, tune: f32, rate: f32, t: f32, gain: f32) -> bool {
        let n = x.len();
        let dt = 1.0 / rate;
        let e = fall(t / (s.skin_decay * 0.6));
        let pull = 2f32.powf(s.tension * self.vel * self.vel * e / 12.0);
        let k = &mut *self.skin;
        let g = gain * k.norm;
        let dull = 3.2 * (1.0 - s.material);
        let (mut co, mut si, mut keep) = ([0.0f32; MODES], [0.0f32; MODES], [0.0f32; MODES]);
        let mut amp = 0.0f32;
        for i in 0..MODES {
            let w = s.skin_pitch * tune * pull * k.ratio[i] * dt;
            // Falls by as much as the other layers do in the same time, e to the fifth.
            keep[i] = (-5.0 * dt / (s.skin_decay * k.ratio[i].powf(-dull))).exp();
            if w > 0.45 {
                keep[i] = 0.0;
            }
            (si[i], co[i]) = (w * TAU).sin_cos();
            (si[i], co[i]) = (si[i] * keep[i], co[i] * keep[i]);
            amp = amp.max((k.re[i].abs() + k.im[i].abs()) * k.amp[i].abs());
        }
        if amp * k.norm < 1e-5 || t > s.skin_decay * 2.5 {
            return false;
        }
        for f in x[..n].iter_mut() {
            let mut y = 0.0;
            for i in 0..MODES {
                y += k.im[i] * k.amp[i];
                let re = k.re[i] * co[i] - k.im[i] * si[i];
                k.im[i] = k.re[i] * si[i] + k.im[i] * co[i];
                k.re[i] = re;
            }
            f[0] += y * g;
        }
        true
    }

    /// Low quality, the filter, distortion and tone.
    fn treat(&mut self, x: &mut [[f32; 2]], s: &PadSound, sides: usize, t: f32, low_hz: f32, play: &Moment) {
        let rate = play.rate;
        if s.bits < 16.0 || s.sample_rate < 48000.0 {
            let step = (s.sample_rate / rate).min(1.0);
            let fine = 2f32.powf(s.bits - 1.0);
            for f in x.iter_mut() {
                self.crush.0 += step;
                if self.crush.0 >= 1.0 {
                    self.crush.0 -= 1.0;
                    self.crush.1 = f.map(|v| if s.bits < 16.0 { (v * fine).round() / fine } else { v });
                }
                *f = self.crush.1;
            }
        }

        let moved = s.open * fall(t / s.open_decay) - s.vel_open * (1.0 - self.vel) + self.feel.filter * 4.0;
        let hz = s.cutoff * 2f32.powf(moved);
        let low = matches!(s.filter, BassFilter::Gentle | BassFilter::Steep | BassFilter::Acid);
        let filter = !(low && s.cutoff >= OPEN && hz >= OPEN);
        let bent = filter && s.filter_character != Character::Clean;
        // Once it runs at twice the rate it stays there for the rest of the hit, since the change would click.
        self.hot |= s.drive > 0.0 || bent;
        if filter || self.hot {
            let rate = if self.hot { rate * 2.0 } else { rate };
            let ladder = s.filter == BassFilter::Acid;
            let hz = hz.clamp(20.0, play.rate * 0.46);
            let hz = if ladder { (hz * (1.0 + 1.299 * (1.0 - s.resonance).powi(2))).min(rate * 0.45) } else { hz };
            let g = (PI * hz / rate).tan();
            const BUTTER: [f32; 2] = [1.847_759, 0.765_367];
            let ring = 0.045f32.powf(s.resonance);
            let feed = s.resonance * if s.filter_character == Character::Aggressive { 4.5 } else { 3.92 };
            let shape = bend(s.filter_character);
            let kind = match s.filter {
                BassFilter::Band => Filter::Band,
                BassFilter::High => Filter::High,
                BassFilter::Notch => Filter::Notch,
                _ => Filter::Low,
            };
            for c in 0..sides {
                let (svf, lad) = (&mut self.svf[c], &mut self.ladder[c]);
                let mut one = |v: f32| {
                    if !filter {
                        v
                    } else if ladder {
                        lad.run(v * (1.0 + feed * 0.35), g, feed, shape)
                    } else if s.filter == BassFilter::Steep {
                        let y = svf[0].pick(kind, shape(v), g, BUTTER[0]);
                        svf[1].pick(kind, y, g, BUTTER[1] * ring)
                    } else {
                        svf[0].pick(kind, shape(v), g, std::f32::consts::SQRT_2 * ring)
                    }
                };
                for f in x.iter_mut() {
                    f[c] = if self.hot {
                        let [a, b] = self.double[c].run(f[c]);
                        let [a, b] = [a, b].map(|v| distort(s.drive_character, one(v), s.drive));
                        self.halve[c].run(a, b)
                    } else {
                        one(f[c])
                    };
                }
            }
        }

        let tones = [s.bass, s.middle, s.middle_freq, s.middle_width, s.treble, s.low_cut, s.low_cut_ring, rate];
        if tones != self.eq_for {
            self.eq_for = tones;
            let wide = 2f32.powf(s.middle_width);
            self.eq[0].set(Band::LowShelf, 120.0, s.bass, 0.707, rate);
            self.eq[1].set(Band::Bell, s.middle_freq, s.middle, wide.sqrt() / (wide - 1.0), rate);
            self.eq[2].set(Band::HighShelf, 6000.0, s.treble, 0.707, rate);
            self.eq[3].set(Band::LowCut, s.low_cut, 0.0, 0.707 + 5.0 * s.low_cut_ring * s.low_cut_ring, rate);
        }
        let on = [s.bass != 0.0, s.middle != 0.0, s.treble != 0.0, s.low_cut > 20.0];
        if s.boost > 0.0 {
            let hz = if s.tone_level > SILENT { low_hz } else { s.skin_pitch };
            self.boost.set(Band::Bell, hz.clamp(20.0, 2000.0), s.boost, 0.8, rate);
        }
        let even = s.harmonics < 0.0 || s.sound_character == Character::Warm || self.hot;
        let slow = 1.0 - (-TAU * 4.0 / rate).exp();
        for c in 0..sides {
            for f in x.iter_mut() {
                let mut v = f[c];
                if even {
                    self.dc[c] += (v - self.dc[c]) * slow;
                    v -= self.dc[c];
                }
                for (t, on) in self.eq.iter_mut().zip(on) {
                    if on {
                        v = t.run(v, c);
                    }
                }
                f[c] = if s.boost > 0.0 { self.boost.run(v, c) } else { v };
            }
        }
    }
}

/// Moves every number of `s` part of the way to another pad's, by ratio where the knob turns by ratio.
fn morph(s: &mut PadSound, to: &PadSound, t: f32) {
    let mut to = *to;
    for name in <PadSound as crate::sounds::Numbered>::NAMES {
        if matches!(*name, "morph" | "level" | "pan" | "send") {
            continue;
        }
        if let (Some((a, r)), Some((b, _))) = (s.knob(name), to.knob(name)) {
            // Loudness moves as loudness, so that a layer that is off does not appear at once.
            *a = if name.ends_with("_level") {
                let mix = db(*a) + (db(*b) - db(*a)) * t;
                (20.0 * mix.log10()).clamp(r.lo, r.hi)
            } else {
                r.real(r.height(*a) + (r.height(*b) - r.height(*a)) * t)
            };
        }
    }
    if t > 0.5 {
        (s.tone_wave, s.real, s.filter) = (to.tone_wave, to.real, to.filter);
    }
}

pub struct Player {
    due: [Due; QUEUE],
    waiting: usize,
    strikes: Vec<Strike>,
    held: [Held; HELD],
    holding: usize,
    running: bool,
    step: usize,
    step_left: f64,
    born: u64,
    rng: Rng,
    /// The wobbles that keep running between hits.
    free: [Wave1; LFOS],
    /// For each pad, which sample came last.
    turn: [u8; PADS],
    made: Instrument,
    /// The loudest recent peak, which the limiter holds down.
    peak: f32,
    level: f32,
}

impl Player {
    pub fn new() -> Player {
        let hit = Hit { key: 0, vel: 0.0, gate: 0.0, slide: false, feel: Feel::default() };
        let due = Due { at: 0, pad: 0, vel: 0.0, gate: 0.0, key: 0, feel: Feel::default(), own: false };
        Player {
            due: [due; QUEUE],
            waiting: 0,
            strikes: (0..STRIKES).map(|_| Strike::new()).collect(),
            held: [Held { hit, left: 0.0 }; HELD],
            holding: 0,
            running: false,
            step: 0,
            step_left: 0.0,
            born: 0,
            rng: Rng(0x5EED_D125),
            free: Default::default(),
            turn: [u8::MAX; PADS],
            made: Instrument::Struck(Struck { let_ring: true, velocity: 0.6, ..Struck::default() }),
            peak: 0.0,
            level: f32::NAN,
        }
    }

    pub fn sounding(&self) -> usize {
        self.strikes.iter().filter(|s| s.active).count()
    }
    pub fn busy(&self) -> bool {
        self.waiting > 0 || self.holding > 0 || self.sounding() > 0
    }
    /// Plays a note, `delay` frames into the next stretch. Slides mean nothing to drums.
    pub fn play(&mut self, hit: Hit, delay: usize, d: &Drums, rate: f32) {
        if hit.slide {
            return;
        }
        if d.line.mode == DrumMode::Pattern {
            if self.holding == HELD {
                self.held.copy_within(1.., 0);
                self.holding -= 1;
            }
            // Found again by its place in the queue: a note that begins a pattern starts with a strike of no pad.
            self.push(Due { at: delay, pad: PADS, vel: hit.vel, gate: hit.gate, key: hit.key, feel: hit.feel, own: false });
            return;
        }
        for i in 0..d.pads.len() {
            if d.pads[i].key == hit.key {
                self.hit_pad(i, hit.vel, delay, hit.gate, Some(&hit), d, rate);
            }
        }
    }
    /// Hits a pad by itself, whatever its key.
    #[allow(clippy::too_many_arguments)]
    fn hit_pad(&mut self, pad: usize, vel: f32, at: usize, gate: f64, hit: Option<&Hit>, d: &Drums, rate: f32) {
        let Some(p) = d.pads.get(pad) else { return };
        let solo = d.pads.iter().any(|p| p.solo);
        if p.mute || solo && !p.solo {
            return;
        }
        let s = &p.sound;
        let feel = hit.map_or(Feel::default(), |h| h.feel);
        let at = at + (s.delay * rate).round() as usize;
        let mut v = vel;
        for i in 0..(s.repeats.round() as usize).clamp(1, 16) {
            let more = (i as f32 * rate / s.repeat_rate).round() as usize;
            let own = i > 0 || hit.is_none();
            self.push(Due { at: at + more, pad, vel: v, gate, key: hit.map_or(p.key, |h| h.key), feel, own });
            v *= 1.0 - s.repeat_fade;
        }
    }
    fn push(&mut self, d: Due) {
        if self.waiting == QUEUE {
            return;
        }
        // In order of time, and those at the same time as they came.
        let i = self.due[..self.waiting].iter().position(|o| o.at > d.at).unwrap_or(self.waiting);
        self.due.copy_within(i..self.waiting, i + 1);
        self.due[i] = d;
        self.waiting += 1;
    }
    /// Lets go of a live key.
    pub fn let_go(&mut self, key: u8) {
        for h in &mut self.held[..self.holding] {
            if h.hit.key == key && h.left.is_infinite() {
                h.left = 0.0;
            }
        }
        for s in self.strikes.iter_mut().filter(|s| s.active && s.key == key && s.gate.is_infinite()) {
            s.gate = 0.0;
        }
        for d in self.due[..self.waiting].iter_mut().filter(|d| d.key == key && d.gate.is_infinite()) {
            d.gate = 1e-6;
        }
    }
    pub fn let_go_all(&mut self) {
        self.held[..self.holding].iter_mut().for_each(|h| h.left = 0.0);
        self.strikes.iter_mut().for_each(|s| s.gate = 0.0);
        self.waiting = 0;
    }
    /// Fades out at once.
    pub fn silence(&mut self) {
        self.let_go_all();
        self.strikes.iter_mut().for_each(|s| s.cut = true);
    }

    fn start(&mut self, due: Due, d: &Drums, layers: &[Option<Arc<Sample>>]) {
        if due.pad == PADS {
            // A note for the step pattern.
            let fresh = self.holding == 0;
            self.held[self.holding.min(HELD - 1)] = Held {
                hit: Hit { key: due.key, vel: due.vel, gate: due.gate, slide: false, feel: due.feel },
                left: due.gate,
            };
            self.holding = (self.holding + 1).min(HELD);
            if fresh || !self.running {
                (self.running, self.step, self.step_left) = (true, 0, 0.0);
            }
            return;
        }
        let Some(p) = d.pads.get(due.pad) else { return };
        for s in self.strikes.iter_mut().filter(|s| s.active) {
            let same = s.pad == due.pad && !p.sound.overlap;
            let group = p.cuts > 0 && s.pad != due.pad && d.pads.get(s.pad).is_some_and(|o| o.cut_by == p.cuts);
            // Two pads hit at once belong together.
            if (same || group) && s.age > 0 {
                s.cut = true;
            }
        }
        if p.cuts > 0 {
            // A roll of a pad that was cut is over too.
            let mut keep = 0;
            for i in 0..self.waiting {
                let o = self.due[i];
                let ends = o.own && o.pad != due.pad && o.at > due.at && d.pads.get(o.pad).is_some_and(|q| q.cut_by == p.cuts && q.sound.repeats >= 1.5);
                if !ends {
                    self.due[keep] = o;
                    keep += 1;
                }
            }
            self.waiting = keep;
        }
        self.born += 1;
        let at = self.strikes.iter().position(|s| !s.active);
        let at = at.unwrap_or_else(|| (0..STRIKES).min_by_key(|i| (!self.strikes[*i].cut, self.strikes[*i].born)).unwrap_or(0));
        let picked = self.pick(due.pad, due.vel, p, layers);
        let s = &mut self.strikes[at];
        s.begin(&due, d, self.born, &self.free, &mut self.rng);
        for i in 0..LAYERS {
            s.plays[i] = picked & (1 << i) != 0;
            s.pos[i] = 0.0;
        }
    }
    /// Which samples answer a hit, as bits.
    fn pick(&mut self, pad: usize, vel: f32, p: &Pad, layers: &[Option<Arc<Sample>>]) -> u8 {
        let fits = |i: usize| {
            let l = &p.layers[i];
            l.on && layers.get(i).is_some_and(|s| s.is_some()) && vel >= l.low_vel - 1e-4 && vel <= l.high_vel + 1e-4
        };
        let all = (0..p.layers.len().min(LAYERS)).filter(|i| fits(*i)).fold(0u8, |m, i| m | 1 << i);
        let n = all.count_ones() as usize;
        if n < 2 || p.sound.samples == Pick::Together {
            return all;
        }
        let nth = |mut k: usize| {
            (0..8u8).find(|i| {
                let on = all & (1 << i) != 0;
                k = k.wrapping_sub(on as usize);
                on && k == usize::MAX
            })
        };
        let last = self.turn[pad];
        let chance = ((self.rng.next() * 0.5 + 0.5) * 0.9999) as f64;
        let one = match p.sound.samples {
            Pick::InTurn => (0..8u8).find(|i| all & (1 << i) != 0 && last != u8::MAX && *i > last).or_else(|| nth(0)),
            Pick::Random => nth((chance * n as f64) as usize),
            _ => {
                let there = last < 8 && all & (1 << last) != 0;
                let i = nth((chance * (n - there as usize) as f64) as usize);
                // Count past the last one.
                if there && i.is_some_and(|i| i >= last) { (i.unwrap_or(0) + 1..8).find(|i| all & (1 << i) != 0) } else { i }
            }
        };
        self.turn[pad] = one.unwrap_or(0);
        1 << one.unwrap_or(0)
    }

    /// Hits what the next step of the pattern says. Returns its length in ticks.
    fn next_step(&mut self, d: &Drums, at: usize, step_ticks: f64, ticks: f64, rate: f32) -> f64 {
        let top = self.held[self.holding.max(1) - 1].hit;
        let slot = if d.line.pick { (top.key as usize).saturating_sub(FIRST_KEY as usize).min(PATTERNS - 1) } else { d.slot() };
        let full = d.line.speed.ticks();
        let late = d.line.swing as f64 * full * 0.5;
        let long = if self.step % 2 == 0 { full + late } else { full - late };
        if let Some(b) = d.beat(slot) {
            let i = self.step % b.steps.max(1);
            for (pad, row) in &b.rows {
                let Some(t) = row.get(i).filter(|t| t.vel > 0.0) else { continue };
                let vel = (t.vel * top.vel / 0.8).min(1.0);
                for k in 0..t.times.max(1) as usize {
                    let more = k as f64 * long / t.times.max(1) as f64 / step_ticks;
                    self.hit_pad(*pad, vel, at + more.round() as usize, long / step_ticks * ticks, None, d, rate);
                }
            }
        }
        self.step += 1;
        long
    }

    /// Adds the next stretch to `main`, or to `outs` for pads that go elsewhere. `key` gets the kick drums alone, for
    /// others to make room for.
    #[allow(clippy::too_many_arguments)]
    pub fn render(&mut self, main: &mut [[f32; 2]], outs: &mut [Out], key: &mut [[f32; 2]], d: &Drums, layers: &[Option<Arc<Sample>>], play: &Moment) {
        let n = main.len();
        let rate = play.rate;
        let ticks = play.ticks.max(1e-9);
        let own = d.line.own_tempo >= 40.0;
        let step_ticks = if own { d.line.own_tempo as f64 * PPQ as f64 / 60.0 / rate as f64 } else { ticks };
        let moving = !d.motion.links.is_empty();
        let mut at = 0;
        let mut sounds = [None::<PadSound>; STRIKES];
        while at < n {
            let mut keep = 0;
            for i in 0..self.holding {
                if self.held[i].left > 1e-6 {
                    self.held[keep] = self.held[i];
                    keep += 1;
                }
            }
            self.holding = keep;
            while self.waiting > 0 && self.due[0].at <= at {
                let due = self.due[0];
                self.due.copy_within(1..self.waiting, 0);
                self.waiting -= 1;
                self.start(due, d, layers);
                sounds = [None; STRIKES];
            }
            if self.holding == 0 || d.line.mode == DrumMode::Pads {
                self.running = false;
            }
            if self.running && self.step_left <= 1e-6 {
                self.step_left += self.next_step(d, at, step_ticks, ticks, rate);
                continue;
            }
            // Up to the next thing that happens, so that everything is on time to the frame.
            let mut seg = SLICE.min(n - at);
            if self.waiting > 0 {
                seg = seg.min(self.due[0].at - at);
            }
            let frames = |left: f64, per: f64| (left / per).ceil().clamp(1.0, 1e6) as usize;
            for h in &self.held[..self.holding] {
                seg = seg.min(frames(h.left, ticks));
            }
            if self.running {
                seg = seg.min(frames(self.step_left, step_ticks));
                self.step_left -= seg as f64 * step_ticks;
            }
            self.held[..self.holding].iter_mut().for_each(|h| h.left -= seg as f64 * ticks);
            let (dt, far) = (seg as f32 / rate, seg as f64 * ticks);
            if moving || d.pads.iter().any(|p| !p.links.is_empty()) {
                for (w, l) in self.free.iter_mut().zip(&d.motion.lfo) {
                    w.step(l, dt, far, 1e6, &mut self.rng);
                }
            }
            for i in 0..STRIKES {
                let s = &mut self.strikes[i];
                let Some(p) = d.pads.get(s.pad).filter(|_| s.active) else {
                    s.active = false;
                    continue;
                };
                let links = moving || !p.links.is_empty();
                if links {
                    s.movement(d, dt, far);
                }
                // Without links the knobs stand still for the whole stretch.
                let snd = match sounds[i] {
                    Some(x) if !links => x,
                    _ => *sounds[i].insert(s.turned(d)),
                };
                let mut y = [[0.0f32; 2]; SLICE];
                let mine = layers.get(s.pad * LAYERS..(s.pad + 1) * LAYERS).unwrap_or(&[]);
                s.render(&mut y[..seg], &snd, p, mine, &mut self.made, play);
                let add = |to: &mut [[f32; 2]], from: f32, step: f32| {
                    for (j, (t, f)) in to.iter_mut().zip(&y[..seg]).enumerate() {
                        let g = from + step * j as f32;
                        (t[0], t[1]) = (t[0] + f[0] * g, t[1] + f[1] * g);
                    }
                };
                if let Some(to) = p.send_to {
                    let g = if snd.send > SILENT { db(snd.send) } else { 0.0 };
                    let from = if s.age as usize <= seg { g } else { s.last.send };
                    s.last.send = g;
                    if let Some(o) = outs.iter_mut().find(|o| o.insert == to).filter(|_| g > 0.0 || from > 0.0) {
                        add(&mut o.buf[at..at + seg], from, (g - from) / seg as f32);
                    }
                }
                if snd.part == Part::Kick {
                    add(&mut key[at..at + seg], 1.0, 0.0);
                }
                match p.output.and_then(|to| outs.iter_mut().find(|o| o.insert == to)) {
                    Some(o) => add(&mut o.buf[at..at + seg], 1.0, 0.0),
                    None => add(&mut main[at..at + seg], 1.0, 0.0),
                }
            }
            at += seg;
        }
        for q in &mut self.due[..self.waiting] {
            q.at = q.at.saturating_sub(n);
        }
    }

    /// The limiter and the volume of the whole kit, after its effects.
    pub fn finish(&mut self, main: &mut [[f32; 2]], outs: &mut [Out], d: &Drums, rate: f32) {
        let k = &d.sound;
        let n = main.len();
        let to = db(k.level);
        let from = if self.level.is_nan() { to } else { self.level };
        self.level = to;
        let step = (to - from) / n as f32;
        const TOP: f32 = 0.891; // -1 dB
        let (push, let_go) = (db(k.limit_gain), (-1.0 / (k.limit_release * 0.3 * rate)).exp());
        for (i, f) in main.iter_mut().enumerate() {
            let mut g = from + step * i as f32;
            if k.limit {
                g *= push;
                let loud = f[0].abs().max(f[1].abs()) * g;
                self.peak = loud.max(self.peak * let_go);
                g *= (TOP / self.peak.max(1e-6)).min(1.0);
            }
            (f[0], f[1]) = (f[0] * g, f[1] * g);
        }
        for o in outs {
            for (i, f) in o.buf[..n].iter_mut().enumerate() {
                let g = from + step * i as f32;
                (f[0], f[1]) = (f[0] * g, f[1] * g);
            }
        }
    }
}

/// The rate of the sounds for drawing.
pub const DRAWN: f32 = 24000.0;
/// One hit of a pad as it really sounds, for drawing, up to where it is as good as gone. `layers` are its samples.
pub fn sketch(p: &Pad, layers: &[Option<Arc<Sample>>]) -> Vec<f32> {
    let mut d = Drums::default();
    let mut p = p.clone();
    (p.key, p.output, p.send_to, p.morph_to, p.mute, p.solo) = (60, None, None, None, false, false);
    (p.sound.human, p.sound.gate) = (0.0, false);
    p.links.clear();
    d.pads = vec![p];
    let ticks = 120.0 * PPQ as f64 / 60.0 / DRAWN as f64;
    let mut player = Player::new();
    player.play(Hit { key: 60, vel: 0.9, gate: 1e9, slide: false, feel: Feel::default() }, 0, &d, DRAWN);
    let mut all = vec![];
    while all.len() < (DRAWN * 2.0) as usize && (player.busy() || all.is_empty()) {
        let (mut x, mut key) = ([[0.0f32; 2]; 64], [[0.0f32; 2]; 64]);
        player.render(&mut x, &mut [], &mut key, &d, layers, &Moment { rate: DRAWN, ticks, pitch: 0.0 });
        all.extend(x.map(|f| (f[0] + f[1]) * 0.5));
    }
    let top = all.iter().fold(1e-6f32, |m, v| m.max(v.abs()));
    let end = all.iter().rposition(|v| v.abs() > top * 0.012).unwrap_or(0);
    all.truncate((end + 1).max((DRAWN * 0.05) as usize).min(all.len()));
    all
}
/// The pitch of the tone of a pad at a time after the hit, for drawing.
pub fn pitch_at(s: &PadSound, t: f32) -> f32 {
    let far = down(((t - s.tone_delay) / s.pitch_time.max(1e-4)).max(0.0), s.pitch_curve);
    s.pitch_end * (s.pitch_start / s.pitch_end).powf(far) * 2f32.powf(s.tune / 12.0)
}
/// The first bar or so of the pattern of a kit, through its limiter or past it, for drawing.
pub fn sketch_beat(d: &Drums, layers: &[Option<Arc<Sample>>], bpm: f32, limit: bool) -> Vec<f32> {
    let mut d = d.clone();
    d.pads.iter_mut().for_each(|p| (p.output, p.send_to) = (None, None));
    (d.line.mode, d.line.pick, d.sound.limit) = (DrumMode::Pattern, false, limit);
    let ticks = bpm as f64 * PPQ as f64 / 60.0 / DRAWN as f64;
    let mut player = Player::new();
    player.play(Hit { key: FIRST_KEY, vel: 1.0, gate: 1e9, slide: false, feel: Feel::default() }, 0, &d, DRAWN);
    let n = (DRAWN * 240.0 / bpm.max(40.0)) as usize;
    let mut all = vec![[0.0f32; 2]; n];
    for x in all.chunks_mut(64) {
        let mut key = [[0.0f32; 2]; 64];
        let n = x.len();
        player.render(x, &mut [], &mut key[..n], &d, layers, &Moment { rate: DRAWN, ticks, pitch: 0.0 });
        player.finish(x, &mut [], &d, DRAWN);
    }
    all.iter().map(|f| if f[0].abs() > f[1].abs() { f[0] } else { f[1] }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sounds::Settings;

    const RATE: f32 = 48000.0;
    const TICKS: f64 = 0.004;

    fn hit(pad: usize, vel: f32) -> Hit {
        Hit { key: FIRST_KEY + pad as u8, vel, gate: 960.0, slide: false, feel: Feel::default() }
    }
    fn play_at(d: &Drums, hits: &[(f64, Hit)], secs: f64, rate: f32) -> Vec<[f32; 2]> {
        let n = (secs * rate as f64) as usize;
        let (mut out, mut key) = (vec![[0.0; 2]; n], vec![[0.0; 2]; n]);
        let mut p = Player::new();
        let m = Moment { rate, ticks: TICKS * 48000.0 / rate as f64, pitch: 0.0 };
        for at in (0..n).step_by(64) {
            let end = (at + 64).min(n);
            for (t, h) in hits {
                let f = (t * rate as f64).round() as usize;
                if (at..end).contains(&f) {
                    p.play(*h, f - at, d, rate);
                }
            }
            p.render(&mut out[at..end], &mut [], &mut key[at..end], d, &[], &m);
            p.finish(&mut out[at..end], &mut [], d, rate);
        }
        out
    }
    fn mono(d: &Drums, secs: f64) -> Vec<f32> {
        play_at(d, &[(0.0, hit(0, 1.0))], secs, RATE).iter().map(|f| f[0]).collect()
    }
    /// One pad and nothing in it, to put one layer in.
    fn pad(f: impl Fn(&mut PadSound)) -> Drums {
        let mut d = Drums::default();
        d.pads.truncate(1);
        let mut s = PadSound { tone_level: SILENT, human: 0.0, ..PadSound::default() };
        f(&mut s);
        (d.pads[0].sound, d.pads[0].layers) = (s, vec![]);
        d
    }
    fn tone(f: impl Fn(&mut PadSound)) -> Drums {
        pad(|s| {
            (s.tone_level, s.tone_hold, s.tone_decay) = (0.0, 1.0, 8.0);
            f(s);
        })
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
    /// The gain of a filter at some frequencies: the same noise with and without it.
    fn gains(with: &Drums, without: &Drums, hz: &[f64]) -> Vec<f32> {
        let (a, b) = (mono(with, 1.0), mono(without, 1.0));
        hz.iter()
            .map(|f| {
                // Several close together, weighed by how strong they are.
                let near = |x: &[f32]| (-6..=6).map(|i| at_hz(&x[4800..], f + i as f64 * 1.3).powi(2)).sum::<f32>().sqrt();
                to_db(near(&a)) - to_db(near(&b))
            })
            .collect()
    }

    #[test]
    fn every_layer_is_in_tune() {
        for hz in [43.6f32, 55.0, 220.0, 1760.0] {
            let steady = |s: &mut PadSound| (s.pitch_start, s.pitch_end) = (hz, hz);
            let second = tone(|s| {
                steady(s);
                (s.second_level, s.second_decay, s.second_ratio, s.tone_level) = (0.0, 8.0, 1.5, SILENT);
            });
            let skin = pad(|s| (s.skin_level, s.skin_pitch, s.skin_decay, s.tension) = (0.0, hz, 8.0, 0.0));
            for (name, d, real) in [
                ("tone", tone(steady), hz as f64),
                ("tuned", tone(|s| (steady(s), s.tune = 7.0).0), hz as f64 * 2f64.powf(7.0 / 12.0)),
                ("second", second, hz as f64 * 1.5),
                ("skin", skin, hz as f64),
            ] {
                let off = cents(pitch(&mono(&d, 1.6)[4800..], real), real);
                assert!(off.abs() < 1.0, "{name} {hz}: {off} cents");
            }
        }
    }

    #[test]
    fn the_pitch_slides_as_the_knobs_say() {
        // Even in octaves: halfway in time it is halfway in pitch.
        let d = tone(|s| (s.pitch_start, s.pitch_end, s.pitch_time, s.pitch_curve) = (1600.0, 100.0, 0.4, 1.0));
        let x = mono(&d, 1.0);
        let crossings: Vec<f64> = (x.windows(2).enumerate())
            .filter(|(_, w)| w[0] <= 0.0 && w[1] > 0.0)
            .map(|(i, w)| (i as f64 + (w[0] / (w[0] - w[1])) as f64) / RATE as f64)
            .collect();
        for (at, hz) in [(0.1, 800.0), (0.2, 400.0), (0.3, 200.0), (0.45, 100.0), (0.8, 100.0)] {
            let i = crossings.iter().position(|t| *t > at).unwrap();
            let (mid, found) = ((crossings[i] + crossings[i - 1]) / 2.0, 1.0 / (crossings[i] - crossings[i - 1]));
            // What it should be at the middle of that very wave.
            let real = if at > 0.4 { hz } else { 1600.0 * 0.0625f64.powf(mid / 0.4) };
            assert!(cents(found, real).abs() < 5.0, "{at}: {found} and not {real}");
        }
    }

    #[test]
    fn times_and_levels_are_what_the_knobs_say() {
        // Falls to exactly nothing, and evenly when asked.
        let d = tone(|s| {
            (s.pitch_start, s.pitch_end, s.tone_hold) = (1000.0, 1000.0, 0.1);
            (s.tone_decay, s.tone_curve) = (0.4, 1.0);
        });
        let x = mono(&d, 0.8);
        let at = |t: f64| rms(&x[(t * 48000.0) as usize - 240..][..480]) * 2.0;
        for (t, want) in [(0.05, 1.0), (0.2, 0.75), (0.3, 0.5), (0.4, 0.25), (0.55, 0.0)] {
            assert!((at(t) - want).abs() < 0.01, "{t}: {} and not {want}", at(t));
        }
        // Every layer's fader moves it by just as much.
        let layers: [(&str, fn(&mut PadSound, f32)); 5] = [
            ("tone", |s, v| s.tone_level = v),
            ("noise", |s, v| (s.noise_level, s.noise_same) = (v, true)),
            ("skin", |s, v| s.skin_level = v),
            ("real", |s, v| s.real_level = v),
            ("click", |s, v| (s.click_level, s.noise_same) = (v, true)),
        ];
        for (name, f) in layers {
            let of = |v: f32| to_db(rms(&mono(&pad(|s| (f(s, v), s.noise_same = true).0), 0.3)));
            let (a, b) = (of(0.0), of(-12.0));
            assert!((a - b - 12.0).abs() < 0.3, "{name}: {}", a - b);
            assert!((-45.0..0.0).contains(&a), "{name} is at {a} dB");
        }
        // The whole pad: the volume, the kit's fader, the kit's level.
        let level = |f: &dyn Fn(&mut Drums)| {
            let mut d = tone(|s| s.part = Part::Hat);
            f(&mut d);
            to_db(rms(&mono(&d, 0.5)))
        };
        let plain = level(&|_| {});
        for (name, v) in [
            ("level", level(&|d| d.pads[0].sound.level = -7.0)),
            ("hats", level(&|d| d.sound.hats = -7.0)),
            ("kit", level(&|d| d.sound.level = -7.0)),
        ] {
            assert!((plain - v - 7.0).abs() < 0.05, "{name}: {}", plain - v);
        }
        // Velocity in full is loudness itself.
        let soft = play_at(&tone(|s| s.velocity = 1.0), &[(0.0, hit(0, 0.5))], 0.5, RATE);
        let soft: Vec<f32> = soft.iter().map(|f| f[0]).collect();
        assert!((plain - to_db(rms(&soft)) - 6.02).abs() < 0.05);
    }

    #[test]
    fn the_cuts_are_where_the_knobs_say() {
        let noise = |f: &dyn Fn(&mut PadSound)| {
            pad(|s| {
                (s.noise_level, s.noise_same, s.noise_hold, s.noise_decay, s.noise_low_cut) = (-40.0, true, 1.0, 8.0, 20.0);
                (s.velocity, s.human) = (0.0, 0.0);
                f(s);
            })
        };
        let open = noise(&|_| {});
        // Half of the power at the knob's own frequency. 2% off would be 0.2 dB or more for the steep ones.
        for hz in [500.0f32, 3000.0, 9000.0] {
            let near = [hz as f64];
            let check = |name: &str, d: &Drums, most: f32| {
                let g = gains(d, &open, &near)[0];
                assert!((g + 3.01).abs() < most, "{name} {hz}: {g} dB");
            };
            check("low cut of the noise", &noise(&|s| s.noise_low_cut = hz), 0.3);
            check("high cut of the noise", &noise(&|s| s.noise_high_cut = hz), 0.4);
            check("low cut", &noise(&|s| s.low_cut = hz.min(2000.0)), if hz > 2000.0 { 9.0 } else { 0.3 });
            for c in Character::ALL {
                for f in [BassFilter::Gentle, BassFilter::Steep] {
                    check(&format!("{f:?} {c:?}"), &noise(&|s| (s.cutoff, s.filter, s.filter_character) = (hz, f, *c)), 0.45);
                }
            }
        }
        // The tone knobs raise by what they say.
        for (name, hz, d) in [
            ("bass", 40.0, noise(&|s| s.bass = 6.0)),
            ("middle", 900.0, noise(&|s| (s.middle, s.middle_freq) = (6.0, 900.0))),
            ("treble", 15000.0, noise(&|s| s.treble = 6.0)),
        ] {
            let g = gains(&d, &open, &[hz])[0];
            assert!((g - 6.0).abs() < 0.5, "{name}: {g}");
        }
    }

    /// The first frame that is not silent after `from`.
    fn onset(x: &[f32], from: usize) -> usize {
        from + x[from..].iter().position(|v| v.abs() > 1e-5).unwrap()
    }

    #[test]
    fn hits_repeats_and_steps_are_on_time_to_the_frame() {
        // A tick that is over within a millisecond.
        let tick = |f: &dyn Fn(&mut PadSound)| {
            pad(|s| {
                (s.tone_level, s.tone_phase, s.tone_decay, s.pitch_start, s.pitch_end) = (0.0, 0.25, 0.005, 3000.0, 3000.0);
                f(s);
            })
        };
        let starts = |x: &[f32], gap: usize| {
            let (mut v, mut at) = (vec![], 0);
            while x[at..].iter().any(|v| v.abs() > 1e-5) {
                v.push(onset(x, at));
                at = (v[v.len() - 1] + gap).min(x.len());
            }
            v
        };
        let x = play_at(&tick(&|_| {}), &[(0.1234, hit(0, 1.0))], 0.4, RATE);
        assert_eq!(onset(&x.iter().map(|f| f[0]).collect::<Vec<_>>(), 0), (0.1234 * 48000.0f64).round() as usize);
        let x = mono(&tick(&|s| (s.delay, s.repeats, s.repeat_rate, s.repeat_fade) = (0.02, 4.0, 20.0, 0.25)), 0.5);
        assert_eq!(starts(&x, 1000), [960, 3360, 5760, 8160]);
        // A pattern at 4 / 1000 of a tick per frame: a step of 24 ticks is 6000 frames, and swing moves every second one.
        let mut d = tick(&|_| {});
        d.line.mode = DrumMode::Pattern;
        *d.beat_mut(0) = d.read_beat(&serde_json::json!({"1": "x-xx2"})).unwrap();
        let long = |d: &Drums, h| {
            let x = play_at(d, &[(0.0, h)], 0.9, RATE);
            starts(&x.iter().map(|f| f[0]).collect::<Vec<_>>(), 1000)
        };
        let whole = Hit { gate: 150.0, key: 60, ..hit(0, 0.8) };
        let s = STEP as usize * 250;
        let all: Vec<usize> = [0, 2 * s, 3 * s, 4 * s, 4 * s + s / 2, 5 * s].into_iter().filter(|x| *x < 37500).collect();
        assert_eq!(long(&d, whole), all);
        d.line.swing = 0.5;
        assert_eq!(long(&d, whole)[2], 3 * s + s / 4);
        // The first beat of a kit stops when the note does.
        d.line.swing = 0.0;
        assert_eq!(long(&d, Hit { gate: 10.0, ..whole }), [0]);
    }

    #[test]
    fn pads_cut_each_other_and_themselves() {
        let mut d = tone(|s| (s.pitch_start, s.pitch_end) = (100.0, 100.0));
        d.pad_mut(1).sound = PadSound { tone_level: SILENT, click_level: 0.0, ..PadSound::default() };
        let after = |d: &Drums, second: usize| {
            let x = play_at(d, &[(0.0, hit(0, 1.0)), (0.2, hit(second, 1.0))], 0.5, RATE);
            at_hz(&x[12000..].iter().map(|f| f[0]).collect::<Vec<_>>(), 100.0)
        };
        let alone = after(&d, 1);
        assert!(alone > 0.3);
        (d.pads[1].cuts, d.pads[0].cut_by) = (3, 3);
        assert!(after(&d, 1) < 0.001);
        // Its own next hit takes over, or adds to it.
        assert!((after(&d, 0) / alone - 1.0).abs() < 0.05);
        d.pads[0].sound.overlap = true;
        assert!(after(&d, 0) > alone * 1.8);
        // Mute and solo.
        d.pads[1].solo = true;
        assert!(after(&d, 1) < 0.001);
        // The end of the note stops it only if asked.
        d.pads[1].solo = false;
        (d.pads[0].sound.gate, d.pads[0].sound.release) = (true, 0.02);
        let short = Hit { gate: 0.1 * 48000.0 * TICKS, ..hit(0, 1.0) };
        let x = play_at(&d, &[(0.0, short)], 0.3, RATE);
        assert!(x[4000][0].abs() + x[4100][0].abs() > 0.01 && x[6000..].iter().all(|f| f[0].abs() < 1e-4));
    }

    #[test]
    fn characters_change_the_sound_and_hardly_the_loudness() {
        let make = |k: usize, c: Character| {
            let mut d = match k {
                0 => tone(|s| (s.tone_hold, s.tone_decay, s.cutoff, s.drive) = (0.0, 0.4, 6000.0, 4.0)),
                1 => pad(|s| (s.noise_level, s.noise_low_cut, s.noise_same) = (0.0, 6000.0, true)),
                _ => tone(|s| (s.pitch_start, s.noise_level, s.drive, s.noise_same) = (300.0, -6.0, 12.0, true)),
            };
            d.set_character(c);
            mono(&d, 0.3)
        };
        let mut wrong = false;
        for k in 0..3 {
            let clean = make(k, Character::Clean);
            for c in &Character::ALL[1..] {
                let x = make(k, *c);
                let by = to_db(rms(&x)) - to_db(rms(&clean));
                let differ = to_db(rms(&x.iter().zip(&clean).map(|(a, b)| a - b).collect::<Vec<_>>()) / rms(&clean));
                println!("{k} {c:?}: {by:.2} dB louder, {differ:.1} dB apart");
                wrong |= by.abs() > 1.0 || differ < -26.0;
            }
        }
        assert!(!wrong, "louder or softer than 1 dB, or too close to Clean");
    }

    #[test]
    fn it_sounds_the_same_at_every_rate() {
        for (name, d) in [
            ("tone", tone(|s| (s.pitch_start, s.tone_hold, s.tone_decay) = (300.0, 0.0, 0.4))),
            ("noise", pad(|s| (s.noise_level, s.noise_decay, s.noise_low_cut, s.noise_high_cut) = (0.0, 0.8, 3000.0, 9000.0))),
            ("skin", pad(|s| s.skin_level = 0.0)),
            ("real", pad(|s| s.real_level = 0.0)),
            ("driven", tone(|s| (s.drive, s.cutoff, s.drive_character) = (12.0, 2000.0, Character::Aggressive))),
        ] {
            let of = |rate: f32| {
                let x = play_at(&d, &[(0.0, hit(0, 1.0))], 0.8, rate);
                to_db((x.iter().map(|f| f[0] * f[0]).sum::<f32>() / x.len() as f32).sqrt())
            };
            let at = of(48000.0);
            // The model of the real drums, which older songs use too, has softer noise at higher rates.
            let most = if name == "real" { 1.3 } else { 0.5 };
            for rate in [44100.0, 96000.0] {
                assert!((of(rate) - at).abs() < most, "{name} at {rate}: {} dB", of(rate) - at);
            }
        }
    }

    #[test]
    fn links_and_morphing_reach_the_sound() {
        let mut d = tone(|s| (s.pitch_start, s.pitch_end) = (100.0, 100.0));
        d.pads[0].links = vec![motion::Link { from: Source::Velocity, by: Source::Always, to: "tune".into(), amount: 0.5 }];
        let r = PadSound::default().knob("tune").unwrap().1;
        let up = 0.5 * (r.hi - r.lo);
        let x = play_at(&d, &[(0.0, hit(0, 1.0))], 0.9, RATE);
        let x: Vec<f32> = x.iter().map(|f| f[0]).collect();
        let real = 100.0 * 2f64.powf(up.min(r.hi) as f64 / 12.0);
        assert!(cents(pitch(&x[4800..], real), real).abs() < 2.0);
        // Halfway to a pad four octaves higher is two octaves higher.
        let mut d = tone(|s| (s.pitch_start, s.pitch_end, s.morph) = (100.0, 100.0, 0.5));
        let mut other = d.pads[0].clone();
        (other.sound.pitch_start, other.sound.pitch_end) = (1600.0, 1600.0);
        *d.pad_mut(1) = other;
        d.pads[0].morph_to = Some(1);
        let x = mono(&d, 0.9);
        assert!(cents(pitch(&x[4800..], 400.0), 400.0).abs() < 2.0);
    }

    #[test]
    fn nothing_a_knob_does_makes_it_burst() {
        let mut rng = Rng(77);
        for round in 0..160 {
            let mut d = Drums::default();
            for p in &mut d.pads {
                let s = &mut p.sound;
                for name in <PadSound as crate::sounds::Numbered>::NAMES {
                    let v = rng.next() * 0.5 + 0.5;
                    let (x, r) = s.knob(name).unwrap();
                    *x = r.real(if v < 0.1 { 0.0 } else if v > 0.9 { 1.0 } else { v });
                }
                let any = |r: &mut Rng, n: usize| ((r.next() * 0.5 + 0.5) * n as f32) as usize % n;
                s.filter = BassFilter::ALL[any(&mut rng, BassFilter::ALL.len())];
                (s.sound_character, s.filter_character) = (Character::ALL[round % 4], Character::ALL[round / 4 % 4]);
                s.drive_character = Character::ALL[round / 16 % 4];
                (s.level, s.delay) = (0.0, 0.0);
            }
            d.sound.limit = round % 2 == 0;
            let hits: Vec<_> = (0..16).map(|i| (i as f64 * 0.01, hit(i, 0.2 + i as f32 / 20.0))).collect();
            let x = play_at(&d, &hits, 0.35, if round % 3 == 0 { 96000.0 } else { 44100.0 });
            let top = x.iter().flatten().fold(0f32, |a, v| if v.is_finite() { a.max(v.abs()) } else { f32::INFINITY });
            assert!(top < 200.0, "round {round}: {top}");
            assert!(!d.sound.limit || top < 0.9, "the limiter let {top} through");
        }
    }
}
