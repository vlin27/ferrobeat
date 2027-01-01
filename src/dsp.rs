//! Voices and effects. Nothing here allocates after construction.

use crate::model::*;
use acoustic::Ring;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

mod acoustic;
pub mod bass;
pub mod strings_keys;
pub mod super_sampler;
pub mod super_synth;
pub mod drums;
#[cfg(test)]
mod check;
pub mod distortion;
pub mod echoroom;
pub mod eqfilter;
pub mod extras;
pub mod movement;
pub mod loudness;
pub mod moves;
pub mod stereo;
mod vocoder;
pub mod voice;
pub mod space;

pub fn db(x: f32) -> f32 {
    10f32.powf(x / 20.0)
}
pub fn key_hz(key: f32) -> f32 {
    440.0 * 2f32.powf((key - 69.0) / 12.0)
}

pub struct Sample {
    pub rate: f32,
    pub frames: Vec<[f32; 2]>,
}

impl Sample {
    /// Loudest point of a stretch, for drawing. Looks at a few dozen frames, so long files stay quick.
    pub fn peak(&self, from: usize, n: usize) -> f32 {
        let part = self.frames.get(from..(from + n).min(self.frames.len())).unwrap_or(&[]);
        part.iter().step_by((n / 32).max(1)).fold(0.0, |m, f| m.max(f[0].abs()).max(f[1].abs()))
    }

    /// The sound between two frames, by Catmull-Rom interpolation. Silent outside the file.
    pub fn at(&self, pos: f64) -> [f32; 2] {
        let i = pos.floor();
        let f = (pos - i) as f32;
        let get =
            |j: i64| usize::try_from(i as i64 + j).ok().and_then(|j| self.frames.get(j)).copied().unwrap_or([0.0; 2]);
        if f == 0.0 {
            return get(0);
        }
        let (a, b, c, d) = (get(-1), get(0), get(1), get(2));
        std::array::from_fn(|n| {
            let c1 = 0.5 * (c[n] - a[n]);
            let c2 = a[n] - 2.5 * b[n] + 2.0 * c[n] - 0.5 * d[n];
            let c3 = 0.5 * (d[n] - a[n]) + 1.5 * (b[n] - c[n]);
            ((c3 * f + c2) * f + c1) * f + b[n]
        })
    }
}

#[derive(Clone, Copy)]
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Smooths the jump in saw and square waves so they do not alias badly.
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}
fn osc(w: Wave, t: f32, dt: f32, pulse: f32) -> f32 {
    match w {
        Wave::Sine => (t * TAU).sin(),
        Wave::Triangle => 1.0 - 4.0 * (t - 0.5).abs(),
        Wave::Saw => 2.0 * t - 1.0 - blep(t, dt),
        Wave::Square => {
            let s = if t < pulse { 1.0 } else { -1.0 };
            s + blep(t, dt) - blep((t + 1.0 - pulse).fract(), dt)
        }
    }
}

/// State variable filter (Zavalishin / Simper form); stays stable while the cutoff moves.
#[derive(Clone, Copy, Default)]
struct Svf {
    a: f32,
    b: f32,
}
impl Svf {
    /// Returns (low, band, high).
    fn run(&mut self, x: f32, g: f32, k: f32) -> (f32, f32, f32) {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let v3 = x - self.b;
        let v1 = a1 * (self.a + g * v3);
        let v2 = self.b + g * v1;
        self.a = 2.0 * v1 - self.a;
        self.b = 2.0 * v2 - self.b;
        (v2, v1, x - k * v1 - v2)
    }
    fn pick(&mut self, kind: Filter, x: f32, g: f32, k: f32) -> f32 {
        let (low, band, high) = self.run(x, g, k);
        match kind {
            Filter::Low => low,
            Filter::Band => band * k,
            Filter::High => high,
            Filter::Notch => low + high,
        }
    }
}
fn svf_g(hz: f32, rate: f32) -> f32 {
    (PI * hz.clamp(20.0, rate * 0.45) / rate).tan()
}

/// One sounding note.
#[derive(Clone)]
pub struct Voice {
    pub active: bool,
    pub channel: usize,
    pub key: u8,
    pub live: bool,
    /// Order of birth, for stealing the oldest.
    pub age: u64,
    vel: f32,
    delay: usize,
    gate: f64, // ticks left until note-off
    released: bool,
    /// The same string, bar or cymbal was hit again, so this hit gives way.
    again: bool,
    /// Nothing has sounded yet.
    fresh: bool,
    time: f32,
    env: f32,
    attacking: bool,
    /// Where the pitch is now, where it slides to, and how far it moves per frame.
    pitch: f32,
    goal: f32,
    slide: f32,
    /// Phases of all the oscillators a voice can have.
    ph: [f32; 16],
    pa: f32,
    lfo: f32,
    last: [f32; 2],
    filt: [Svf; 2],
    filt2: [Svf; 2],
    rng: Rng,
    pos: f64,
    /// The moving string of a plucked note. Made once and kept, so that notes never allocate.
    string: Vec<f32>,
    at: usize,
    /// The moving parts of an acoustic instrument, kept for the same reason.
    ring: Option<Box<Ring>>,
    /// Fades a voice that was cut, so it does not click.
    kill: Option<f32>,
    /// Frames until something cuts it off.
    cut: Option<usize>,
    /// What this note has for itself, and the filter that does its part of it.
    feel: Feel,
    tone: [Svf; 2],
    /// When a sample's note was let go.
    off: Option<f32>,
    /// Which overtone of a struck string alone is left, for harmonics. 0 is the plain string.
    harmonic: f32,
    /// For plugin channels: the note as the plugin knows it, once it has been told.
    pub note: Option<vst3_host::NoteId>,
}

/// What a note needs to know to sound.
pub struct Play<'a> {
    pub ins: &'a Instrument,
    pub sample: Option<&'a Arc<Sample>>,
    pub rate: f32,
    /// Ticks of the song per frame.
    pub ticks: f64,
    /// Semitones added to every note of the channel.
    pub pitch: f32,
}

/// Settings that move are worked out again every so many frames.
const SLICE: usize = 16;
const STRING: usize = 8192;

/// Fade-in, fall and fade-out as steps per frame.
struct Adsr {
    a: f32,
    d: f32,
    s: f32,
    r: f32,
}
impl Adsr {
    fn new(dt: f32, a: f32, d: f32, s: f32, r: f32) -> Self {
        Self { a: dt / a, d: (-dt / (d * 0.35)).exp(), s, r: (-dt / (r * 0.35)).exp() }
    }
}

/// Saturation that leaves a full-scale sound at full scale.
fn saturate(x: f32, drive: f32) -> f32 {
    if drive <= 0.0 {
        return x;
    }
    let g = 1.0 + 11.0 * drive * drive;
    (x * g).tanh() / g.tanh()
}

/// The uneven chord of square waves inside an old drum machine's cymbals.
fn metal(ph: &mut [f32; 16], k: f32) -> f32 {
    const HZ: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];
    let mut y = 0.0;
    for (p, hz) in ph.iter_mut().zip(HZ) {
        *p = (*p + hz * k).fract();
        y += if *p < 0.5 { 0.33 } else { -0.33 };
    }
    y
}

impl Voice {
    pub fn idle() -> Self {
        Voice {
            active: false,
            channel: 0,
            key: 0,
            live: false,
            age: 0,
            vel: 0.0,
            delay: 0,
            gate: 0.0,
            released: false,
            again: false,
            fresh: true,
            time: 0.0,
            env: 0.0,
            attacking: true,
            pitch: 0.0,
            goal: 0.0,
            slide: 0.0,
            ph: [0.0; 16],
            pa: 0.0,
            lfo: 0.0,
            last: [0.0; 2],
            filt: Default::default(),
            filt2: Default::default(),
            rng: Rng(0x1234_5678),
            pos: 0.0,
            string: vec![],
            at: 0,
            ring: None,
            kill: None,
            cut: None,
            feel: Feel::default(),
            tone: Default::default(),
            off: None,
            harmonic: 0.0,
            note: None,
        }
    }
    /// A silent voice that can play any instrument without allocating.
    pub fn ready() -> Self {
        Voice { string: vec![0.0; STRING], ring: Some(Ring::new()), ..Voice::idle() }
    }
    /// `gate` is in ticks; use infinity for live notes.
    pub fn start(&mut self, channel: usize, key: u8, vel: f32, gate: f64, delay: usize, age: u64) {
        let (string, ring) = (std::mem::take(&mut self.string), self.ring.take());
        *self = Voice {
            active: true,
            channel,
            key,
            vel,
            gate,
            delay,
            live: gate.is_infinite(),
            age,
            pitch: key as f32,
            goal: key as f32,
            rng: Rng(0x9E37_79B9 ^ (age as u32).wrapping_mul(2_654_435_761) | 1),
            string,
            ring,
            ..Voice::idle()
        };
    }
    /// Gives the note its own panning, tuning, filter and release. Right after `start`.
    pub fn feel(&mut self, f: Feel) {
        self.feel = f;
        self.goal += f.fine / 100.0;
        self.pitch = self.goal;
    }
    pub fn release(&mut self) {
        self.gate = 0.0;
    }
    pub fn kill(&mut self) {
        self.kill.get_or_insert(1.0);
    }
    /// Something new hits what this voice is ringing on.
    pub fn hit_again(&mut self) {
        self.again = true;
    }
    /// Fades out from `delay` frames into the next chunk.
    pub fn cut_at(&mut self, delay: usize) {
        self.cut.get_or_insert(delay);
    }
    pub fn begins_at(&self, delay: usize) -> bool {
        self.fresh && self.delay == delay
    }
    /// Still held down, and not on its way out.
    pub fn held(&self) -> bool {
        self.active && self.kill.is_none() && self.cut.is_none() && self.gate > 0.0
    }
    pub fn pitch(&self) -> f32 {
        self.pitch
    }
    /// Starts from another pitch and slides to its own.
    pub fn from(&mut self, pitch: f32, frames: f32) {
        self.pitch = pitch;
        self.slide = (self.goal - pitch).abs() / frames.max(1.0);
    }
    pub fn slide_to(&mut self, key: f32, frames: f32) {
        self.goal = key;
        self.slide = (key - self.pitch).abs() / frames.max(1.0);
    }

    /// Plays this note on a plugin for the next `frames` frames instead of rendering it here.
    pub fn drive(&mut self, p: &mut vst3_host::Plugin, frames: usize, ticks: f64) {
        let at = self.delay.min(frames - 1);
        self.delay = 0;
        if self.note.is_none() {
            let vel = (self.vel * 127.0).round().clamp(1.0, 127.0) as u8;
            match p.note_on_at(vst3_host::midi::MidiChannel::Ch1, self.key, vel, at as i32) {
                Ok(id) => self.note = Some(id),
                Err(_) => {
                    self.active = false;
                    return;
                }
            }
        }
        let left = (self.gate / ticks).max(0.0);
        self.gate -= (frames - at) as f64 * ticks;
        if self.gate <= 0.0 || self.kill.is_some() || self.cut.is_some() {
            if let Some(id) = self.note {
                let _ = p.note_off_at(id, (at + left as usize).min(frames - 1) as i32);
            }
            self.active = false;
        }
    }

    /// Adds this voice to `out`.
    pub fn render(&mut self, out: &mut [[f32; 2]], play: &Play) {
        let skip = self.delay.min(out.len());
        self.delay -= skip;
        let mut done = skip;
        let plain = self.feel.pan == 0.0 && self.feel.filter == 0.0;
        for whole in out[skip..].chunks_mut(SLICE) {
            let mut apart = [[0.0f32; 2]; SLICE];
            let part = if plain { &mut *whole } else { &mut apart[..whole.len()] };
            // Close enough: within a third of a millisecond of the new note.
            done += part.len();
            if self.cut.is_some_and(|c| c < done) {
                self.kill();
            }
            let far = self.slide * part.len() as f32;
            self.pitch += (self.goal - self.pitch).clamp(-far, far);
            let key = self.pitch + play.pitch;
            match play.ins {
                Instrument::Synth(s) => self.synth(part, s, key, play),
                // Has a player of its own, see `bass`.
                Instrument::Bass(_) | Instrument::SuperSynth(_) | Instrument::Drums(_) | Instrument::StringsKeys(_) | Instrument::SuperSampler(_) => self.active = false,
                Instrument::Fm(s) => self.fm(part, s, key, play),
                Instrument::Pluck(s) => self.pluck(part, s, key, play),
                Instrument::Drum(s) => self.drum(part, s, key, play),
                Instrument::Struck(s) => self.with_ring(|v, r| v.struck(r, part, s, key, play)),
                Instrument::Held(s) => self.with_ring(|v, r| v.held_note(r, part, s, key, play)),
                Instrument::Organ(s) => self.organ(part, s, key, play),
                Instrument::Sampler(s) => self.sampler(part, s, key, play),
                Instrument::Plugin(_) => self.active = false,
            }
            self.fresh = false;
            if !plain {
                self.color(&apart, whole, play.rate);
            }
            if !self.active {
                return;
            }
        }
        self.cut = self.cut.map(|c| c.saturating_sub(out.len()));
    }

    fn with_ring(&mut self, f: impl FnOnce(&mut Self, &mut Ring)) {
        match self.ring.take() {
            Some(mut r) => {
                f(self, &mut r);
                self.ring = Some(r);
            }
            None => self.active = false,
        }
    }

    /// Adds the note to `out` with its own filter and panning.
    fn color(&mut self, from: &[[f32; 2]], out: &mut [[f32; 2]], rate: f32) {
        let f = self.feel.filter;
        let (kind, hz) = if f < 0.0 {
            (Filter::Low, 18000.0 * 2f32.powf(f * 7.5))
        } else {
            (Filter::High, 20.0 * 2f32.powf(f * 8.5))
        };
        let g = svf_g(hz, rate);
        let side = [1.0 - self.feel.pan.max(0.0), 1.0 + self.feel.pan.min(0.0)];
        for (o, x) in out.iter_mut().zip(from) {
            for c in 0..2 {
                let y = if f == 0.0 { x[c] } else { self.tone[c].pick(kind, x[c], g, 1.2) };
                o[c] += y * side[c];
            }
        }
    }

    fn synth(&mut self, out: &mut [[f32; 2]], s: &Synth, key: f32, play: &Play) {
        let dt = 1.0 / play.rate;
        let adsr = Adsr::new(dt, s.attack, s.decay, s.sustain, s.release * self.feel.release);
        let copies = (s.unison.round() as usize).clamp(1, 8);
        let wide = copies > 1 && s.width > 0.0;
        if self.fresh && copies > 1 {
            // Copies that start together would sound like one loud click.
            for p in &mut self.ph {
                *p = self.rng.next() * 0.5 + 0.5;
            }
        }
        let wobble = osc(s.lfo_wave, self.lfo, 0.0, 0.5);
        let step = if s.lfo_sync { (play.ticks / (s.lfo_steps * STEP as f32) as f64) as f32 } else { s.lfo_rate * dt };
        self.lfo = (self.lfo + step * out.len() as f32).fract();
        let key = key + s.pitch_amount * (-self.time / (s.pitch_decay * 0.5)).exp() + s.lfo_pitch * wobble;
        let da = key_hz(key - s.detune / 200.0) * dt;
        let db_ = key_hz(key + s.semi_b + s.detune / 200.0) * dt;
        let sub = (key_hz(key - 12.0) * dt).min(0.49);
        let mut tune = [1.0f32; 8];
        let mut side = [[1.0f32; 2]; 8];
        if copies > 1 {
            for i in 0..copies {
                let t = i as f32 / (copies - 1) as f32 * 2.0 - 1.0;
                tune[i] = 2f32.powf(t * s.spread / 1200.0);
                let pan = if i % 2 == 0 { t } else { -t } * s.width;
                side[i] = [1.0 - pan.max(0.0), 1.0 + pan.min(0.0)];
            }
        }
        let level = 1.0 / (copies as f32).sqrt();
        let k = 2.0 - 1.9 * s.resonance;
        let open = s.env_amount * (-self.time / (s.env_decay * 0.5)).exp() + s.lfo_cutoff * wobble
            - s.vel_cutoff * (1.0 - self.vel)
            + s.key_track * (key - 60.0) / 12.0;
        let g = svf_g(s.cutoff * 2f32.powf(open), play.rate);
        let tremble = 1.0 - s.lfo_volume * (0.5 - 0.5 * wobble);
        for o in out {
            if !self.envelope(&adsr, play.ticks) {
                return;
            }
            let mut x = [0.0f32; 2];
            for i in 0..copies {
                let (a, b) = ((da * tune[i]).min(0.49), (db_ * tune[i]).min(0.49));
                let y = osc(s.wave_a, self.ph[i], a, s.pulse) * (1.0 - s.mix)
                    + osc(s.wave_b, self.ph[i + 8], b, s.pulse) * s.mix;
                self.ph[i] = (self.ph[i] + a).fract();
                self.ph[i + 8] = (self.ph[i + 8] + b).fract();
                x[0] += y * side[i][0];
                x[1] += y * side[i][1];
            }
            let mut both = self.rng.next() * s.noise;
            if s.sub > 0.0 {
                both += (self.pa * TAU).sin() * s.sub;
                self.pa = (self.pa + sub).fract();
            }
            self.time += dt;
            let mut y = [0.0; 2];
            for c in 0..if wide { 2 } else { 1 } {
                let mut v = self.filt[c].pick(s.filter, x[c] * level + both, g, k);
                if s.steep {
                    v = self.filt2[c].pick(s.filter, v, g, 1.4);
                }
                y[c] = saturate(v * self.env, s.drive) * tremble * self.vel * 0.5;
            }
            if !wide {
                y[1] = y[0];
            }
            if !self.emit(o, y, dt) {
                return;
            }
        }
    }

    fn fm(&mut self, out: &mut [[f32; 2]], s: &Fm, key: f32, play: &Play) {
        let dt = 1.0 / play.rate;
        let adsr = Adsr::new(dt, s.attack, s.decay, s.sustain, s.release * self.feel.release);
        let wobble = (self.lfo * TAU).sin();
        self.lfo = (self.lfo + s.lfo_rate * dt * out.len() as f32).fract();
        let copies = if s.detune > 0.0 { 2 } else { 1 };
        let soft = 1.0 - s.velocity * (1.0 - self.vel);
        let fade = |decay: f32, sustain: f32| sustain + (1.0 - sustain) * (-self.time / (decay * 0.35)).exp();
        let (ea, eb) = (fade(s.decay_a, s.sustain_a) * soft, fade(s.decay_b, s.sustain_b) * soft);
        let mut step = [0.0f32; 2];
        for (c, d) in step.iter_mut().enumerate().take(copies) {
            let off = if copies == 1 { 0.0 } else { (c as f32 * 2.0 - 1.0) * s.detune / 200.0 };
            *d = (key_hz(key + off + s.lfo_pitch * wobble) * dt).min(0.45);
        }
        // High notes get less bend, or their overtones would fold back as noise.
        let room = |ratio: f32, amount: f32| amount.min((0.45 / (step[0] * ratio) - 1.0).max(0.0));
        let (ma, mb) = (room(s.ratio_a, s.amount_a) * ea, room(s.ratio_b, s.amount_b) * eb);
        let swing = [1.0, -1.0].map(|d: f32| match copies {
            1 => 1.0 - s.lfo_volume * (0.5 - 0.5 * wobble),
            _ => 1.0 - s.lfo_volume * (0.5 - 0.5 * wobble * d),
        });
        for o in out {
            if !self.envelope(&adsr, play.ticks) {
                return;
            }
            let mut y = [0.0; 2];
            for c in 0..copies {
                let p = &mut self.ph[c * 3..c * 3 + 3];
                let b = (p[2] * TAU + self.last[c] * s.feedback * 1.5).sin();
                self.last[c] = b;
                let b = b * mb;
                let a = (p[1] * TAU + if s.stack { b } else { 0.0 }).sin() * ma;
                y[c] = (p[0] * TAU + a + if s.stack { 0.0 } else { b }).sin();
                for (p, r) in p.iter_mut().zip([1.0, s.ratio_a, s.ratio_b]) {
                    *p = (*p + step[c] * r).fract();
                }
            }
            if copies == 1 {
                y[1] = y[0];
            } else {
                // Not fully left and right, so it holds together in mono.
                y = [y[0] * 0.7 + y[1] * 0.3, y[1] * 0.7 + y[0] * 0.3];
            }
            self.time += dt;
            let amp = self.env * self.vel * 0.45;
            if !self.emit(o, [y[0] * amp * swing[0], y[1] * amp * swing[1]], dt) {
                return;
            }
        }
    }

    fn pluck(&mut self, out: &mut [[f32; 2]], s: &Pluck, key: f32, play: &Play) {
        let n = self.string.len();
        if n < 64 {
            self.active = false;
            return;
        }
        let dt = 1.0 / play.rate;
        let hz = key_hz(key);
        let dull = 0.55 - 0.53 * s.bright;
        // The filter in the loop holds the wave back a little, which would make the note flat.
        let len = (play.rate / hz - dull / (1.0 - dull)).clamp(4.0, n as f32 - 8.0);
        if self.fresh {
            self.string.fill(0.0);
            // Fill the string with a burst of noise, softened, and hollowed out where it is plucked.
            let (whole, gap) = (len as usize + 2, (len * s.position) as usize + 1);
            let (mut lp, mut sum, mut top) = (0.0, 0.0, 1e-6f32);
            for i in 0..whole {
                lp += (self.rng.next() - lp) * (0.15 + 0.8 * s.bright * (0.4 + 0.6 * self.vel));
                self.string[i + 4096 - whole.min(4096)] = lp;
                sum += lp;
            }
            let base = 4096 - whole.min(4096);
            let mean = sum / whole as f32;
            for i in (0..whole).rev() {
                let back = if i >= gap { self.string[base + i - gap] } else { mean };
                let v = self.string[base + i] - back;
                self.string[base + i] = v;
                top = top.max(v.abs());
            }
            self.string[base..base + whole].iter_mut().for_each(|v| *v *= 0.8 / top);
            self.at = base + whole;
        }
        let hold = 0.001f32.powf(1.0 / (hz * s.decay));
        let mute = (-dt / (s.release * self.feel.release * 0.35)).exp();
        let (g1, g2) = (svf_g(115.0, play.rate), svf_g(230.0, play.rate));
        let (whole, part) = (len as usize, len.fract());
        if self.fresh {
            self.env = 1.0;
        }
        for o in out {
            self.tick_gate(play.ticks);
            if self.released {
                self.env *= mute;
            }
            let get = |back: usize| self.string[(self.at + n - back) % n];
            // Cubic, because a plain blend would dull high strings.
            let (a, b, c, d) = (get(whole - 1), get(whole), get(whole + 1), get(whole + 2));
            let t = part;
            let y = b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)));
            self.last[0] = y * (1.0 - dull) + self.last[0] * dull;
            self.string[self.at] = self.last[0] * hold;
            self.at = (self.at + 1) % n;
            self.time += dt;
            // How loud the string still is, to know when it has faded.
            self.last[1] = (self.last[1] * 0.9998).max(y.abs() * self.env);
            if self.last[1] < 1e-4 && self.time > 0.05 {
                self.active = false;
                return;
            }
            let mut v = y + self.rng.next() * s.noise * (-self.time / 0.006).exp();
            if s.body > 0.0 {
                v += (self.filt[0].run(y, g1, 0.35).1 + self.filt[1].run(y, g2, 0.4).1) * s.body * 0.5;
            }
            let v = saturate(v * self.env * self.vel, s.drive) * 0.7;
            if !self.emit(o, [v, v], dt) {
                return;
            }
        }
    }

    fn drum(&mut self, out: &mut [[f32; 2]], d: &Drum, key: f32, play: &Play) {
        let (dt, rate) = (1.0 / play.rate, play.rate);
        let tune = 2f32.powf((d.tune + key - STEP_KEY as f32) / 12.0);
        let noise_only = d.kind == DrumKind::Vinyl;
        let end = if noise_only { f32::INFINITY } else { d.decay * 7.0 + 0.05 };
        let g_hi = svf_g(
            match d.kind {
                DrumKind::Hat | DrumKind::OpenHat => (5000.0 + 5000.0 * d.tone) * tune,
                DrumKind::Snare => (1200.0 + 3000.0 * d.tone) * tune,
                DrumKind::Ride => (3500.0 + 4000.0 * d.tone) * tune,
                DrumKind::Crash => (2500.0 + 4000.0 * d.tone) * tune,
                DrumKind::Shaker => (4000.0 + 5000.0 * d.tone) * tune,
                DrumKind::Snap => (1500.0 + 1400.0 * d.tone) * tune,
                DrumKind::Rim => (1400.0 + 1600.0 * d.tone) * tune,
                DrumKind::Cowbell => (1000.0 + 1800.0 * d.tone) * tune,
                DrumKind::Vinyl => (900.0 + 3000.0 * d.tone) * tune,
                _ => (800.0 + 1400.0 * d.tone) * tune,
            },
            rate,
        );
        let ring = tune * dt;
        for o in out {
            let t = self.time;
            self.time += dt;
            if noise_only {
                self.tick_gate(play.ticks);
            }
            if t > end || self.released && noise_only {
                self.kill();
            }
            let e = (-t / d.decay).exp();
            let y = match d.kind {
                DrumKind::Kick => {
                    let hz = (46.0 + 380.0 * d.punch * (-t / 0.028).exp()) * tune;
                    self.pa = (self.pa + hz * dt).fract();
                    let click = self.rng.next() * (-t / 0.003).exp() * d.tone * 0.5;
                    ((self.pa * TAU).sin() * e * 1.6 + click).tanh()
                }
                DrumKind::Snare => {
                    let hz = (175.0 + 180.0 * d.punch * (-t / 0.02).exp()) * tune;
                    self.pa = (self.pa + hz * dt).fract();
                    let body = (self.pa * TAU).sin() * (-t / (d.decay * 0.5)).exp();
                    let n = self.filt[0].run(self.rng.next(), g_hi, 1.2).2;
                    body * 0.6 * (1.2 - d.tone) + n * e * 0.6
                }
                DrumKind::Clap | DrumKind::Snap => {
                    // Quick bursts, then the tail.
                    let (gap, n) = if d.kind == DrumKind::Clap { (0.01, 3.0) } else { (0.007, 2.0) };
                    let burst =
                        if t < gap * n { (-(t % gap) / 0.003).exp() } else { (-(t - gap * n) / (d.decay * 0.6)).exp() };
                    let k = if d.kind == DrumKind::Clap { 0.6 } else { 0.25 };
                    self.filt[0].run(self.rng.next(), g_hi, k).1 * burst * if k < 0.5 { 0.8 } else { 1.3 }
                }
                DrumKind::Hat | DrumKind::OpenHat | DrumKind::Ride | DrumKind::Crash => {
                    let mut x = self.rng.next();
                    if d.metal > 0.0 {
                        x += (metal(&mut self.ph, ring * 1.6) * 2.2 - x) * d.metal;
                    }
                    let n = self.filt[0].run(x, g_hi, 0.9).2;
                    let n = self.filt2[0].run(n, g_hi, 1.2).2;
                    match d.kind {
                        DrumKind::Ride => {
                            // A bell under the wash, and the stick.
                            self.pa = (self.pa + 1180.0 * ring).fract();
                            let bell = (self.pa * TAU).sin() + (self.pa * 2.62 * TAU).sin() * 0.6;
                            let tail = 0.35 * e + 0.65 * (-t / (d.decay * 0.15)).exp();
                            n * tail * 0.6 + bell * 0.07 * e
                        }
                        DrumKind::Crash => n * (0.75 * e + 0.6 * (-t / 0.03).exp()) * 0.75,
                        _ => n * e * 0.7,
                    }
                }
                DrumKind::Tom | DrumKind::Conga => {
                    let (hz, second) = if d.kind == DrumKind::Tom { (95.0, 1.59) } else { (210.0, 1.48) };
                    let drop = 1.0 + 1.6 * d.punch * (-t / 0.03).exp();
                    self.pa = (self.pa + hz * drop * ring).fract();
                    self.ph[0] = (self.ph[0] + hz * second * drop * ring).fract();
                    let over = (self.ph[0] * TAU).sin() * (-t / (d.decay * 0.3)).exp() * d.tone * 0.7;
                    let skin = self.filt[0].run(self.rng.next(), g_hi, 1.0).1 * (-t / 0.008).exp() * d.tone;
                    (self.pa * TAU).sin() * e * 0.9 + over * 0.6 + skin
                }
                DrumKind::Rim => {
                    self.pa = (self.pa + 1720.0 * ring).fract();
                    self.ph[0] = (self.ph[0] + 485.0 * ring).fract();
                    let x = (self.pa * TAU).sin() * 0.6 + (self.ph[0] * TAU).sin() * 0.6;
                    let click = self.filt[0].run(self.rng.next(), g_hi, 0.5).1 * (-t / 0.004).exp();
                    (x * e + click * 0.8) * 0.8
                }
                DrumKind::Cowbell => {
                    self.pa = (self.pa + 540.0 * ring).fract();
                    self.ph[0] = (self.ph[0] + 800.0 * ring).fract();
                    let x = osc(Wave::Square, self.pa, 540.0 * ring, 0.5)
                        + osc(Wave::Square, self.ph[0], 800.0 * ring, 0.5);
                    self.filt[0].run(x, g_hi, 0.7).1 * (0.6 * e + 0.4 * (-t / 0.015).exp()) * 0.6
                }
                DrumKind::Shaker => {
                    // Grains fly up before they land.
                    let rise = (t / 0.018).min(1.0);
                    self.filt[0].run(self.rng.next(), g_hi, 0.8).2
                        * rise
                        * rise
                        * (-(t - 0.018).max(0.0) / d.decay).exp()
                        * 0.5
                }
                DrumKind::Vinyl => {
                    let pop = self.rng.next();
                    let x = if pop > 1.0 - 22.0 * dt { self.rng.next() * 3.5 } else { 0.0 };
                    let hiss = self.rng.next() * 0.03;
                    self.filt[0].run(x, g_hi, 0.8).0 + hiss
                }
            };
            let y = saturate(y, d.drive) * self.vel * 0.8 * (t / 0.0005).min(1.0);
            if !self.emit(o, [y, y], dt) {
                return;
            }
        }
    }

    fn sampler(&mut self, out: &mut [[f32; 2]], s: &Sampler, key: f32, play: &Play) {
        let Some(smp) = play.sample else {
            self.active = false;
            return;
        };
        let dt = 1.0 / play.rate;
        let frames = smp.frames.len() as f64;
        let (mut lo, mut hi) = ((s.start as f64 * frames).floor(), (s.end as f64 * frames).ceil());
        let mut key = key as f64;
        let mut pad = Pad::default();
        if !s.slices.is_empty() {
            let Some(i) = self.key.checked_sub(s.root).map(usize::from).filter(|i| *i < s.slices.len()) else {
                self.active = false;
                return;
            };
            lo = (s.slices[i] as f64 * smp.rate as f64).round();
            let last = if hi > lo { hi } else { frames };
            hi = s.slices.get(i + 1).map_or(last, |t| (*t as f64 * smp.rate as f64).round()).min(frames);
            pad = s.pad(i);
            key += s.root as f64 - self.key as f64 + pad.tune as f64;
        }
        let back = s.reverse != pad.reverse;
        let len = hi - lo;
        if len < 1.0 {
            self.active = false;
            return;
        }
        let rel = (-dt / (s.release * self.feel.release * 0.35)).exp();
        let round = s.looped && !s.one_shot;
        // How much of the part repeats. The loop always goes back to the same place in the file.
        let again = match s.loop_from as f64 * frames {
            p if back => p.min(hi).max(lo + 1.0) - lo,
            p => hi - p.max(lo).min(hi - 1.0),
        };
        let again = if back && s.loop_from as f64 * frames <= lo { len } else { again.max(1.0) };
        // The blend needs sound from before the loop. Without any, it only keeps the seam from clicking.
        let before = len - again + if back { frames - hi } else { lo };
        let blend = (smp.rate as f64 * s.loop_fade as f64).min(before.max(smp.rate as f64 * 0.01)).min(again / 2.0);
        let edge = 0.002 * smp.rate as f64;
        // Everything that moves is worked out where this part begins and where it ends.
        let (t, n) = ((self.time - s.delay).max(0.0), out.len() as f32);
        let mut wobble = [0.0f32; 4];
        for (i, (w, m)) in wobble.iter_mut().zip(Moves::ALL).enumerate() {
            let l = s.motion(m);
            if l.lfo > 0.0 {
                let step = if s.lfo_sync { (play.ticks / (l.rate * STEP as f32) as f64) as f32 } else { l.rate * dt };
                self.ph[i] = (self.ph[i] + step * n).fract();
                let rise = if l.rise > 0.0 { (t / l.rise).min(1.0) } else { 1.0 };
                *w = osc(l.wave, self.ph[i], 0.0, 0.5) * l.lfo * rise;
            }
        }
        let off = self.off;
        let shape = |m: Moves| {
            let e = s.motion(m);
            if e.amount == 0.0 { 0.0 } else { e.amount * e.at(t, off) }
        };
        let bend = shape(Moves::Pitch) + wobble[3];
        let step =
            2f64.powf((key + s.tune as f64 + bend as f64 - s.root as f64) / 12.0) * (smp.rate / play.rate) as f64;
        let open = shape(Moves::Filter) + wobble[2] - s.vel_cutoff * (1.0 - self.vel)
            + s.key_track * (self.pitch + play.pitch - 60.0) / 12.0;
        let (g, k) = (svf_g(s.cutoff * 2f32.powf(open), play.rate), 2.0 - 1.9 * s.resonance);
        let volume = s.motion(Moves::Volume);
        let level = [t, t + n * dt].map(|t| volume.at(t + s.delay, None));
        let shake = 1.0 - 0.5 * s.vol_lfo + 0.5 * wobble[0];
        let pan = (shape(Moves::Pan) + wobble[1] + pad.pan).clamp(-1.0, 1.0);
        let loud = self.vel * s.level * pad.level;
        let side = [shake * (1.0 - pan.max(0.0)), shake * (1.0 + pan.min(0.0))];
        if self.fresh {
            self.env = 1.0;
            self.last = side;
        }
        let was = std::mem::replace(&mut self.last, side);
        for (i, o) in out.iter_mut().enumerate() {
            self.tick_gate(play.ticks);
            if self.released && !s.one_shot {
                self.off.get_or_insert(self.time);
            }
            if self.time < s.delay {
                self.time += dt;
                if self.released && !s.one_shot || !self.emit(o, [0.0; 2], dt) {
                    self.active = false;
                    return;
                }
                continue;
            }
            if self.pos >= len {
                if !round {
                    self.active = false;
                    return;
                }
                self.pos = len - again + (self.pos - len) % again;
            }
            if self.released && !s.one_shot {
                self.env *= rel;
                if self.env < 1e-4 {
                    self.active = false;
                    return;
                }
            }
            let part = i as f32 / n;
            let mut amp = self.env * loud * (level[0] + (level[1] - level[0]) * part);
            let get = |p: f64| smp.at(if back { hi - 1.0 - p } else { lo + p });
            let mut y = get(self.pos);
            let left = len - self.pos;
            if round && left < blend {
                // Blend into the start, so the seam does not click.
                let (t, z) = ((1.0 - left / blend) as f32, get(self.pos - again));
                y = [y[0] + (z[0] - y[0]) * t, y[1] + (z[1] - y[1]) * t];
            } else if !round && (hi < frames || back) {
                amp *= (left / edge).min(1.0) as f32;
            }
            if (lo > 0.0 || back) && self.time - s.delay < 0.001 {
                amp *= (self.time - s.delay) / 0.001;
            }
            if s.filter_on {
                for c in 0..2 {
                    y[c] = self.filt[c].pick(s.filter, y[c], g, k);
                    if s.steep {
                        y[c] = self.filt2[c].pick(s.filter, y[c], g, 1.4);
                    }
                }
            }
            let sway: [f32; 2] = std::array::from_fn(|c| was[c] + (side[c] - was[c]) * part);
            self.pos += step;
            self.time += dt;
            if !self.emit(o, [y[0] * amp * sway[0], y[1] * amp * sway[1]], dt) {
                return;
            }
        }
    }

    fn tick_gate(&mut self, ticks: f64) {
        if self.gate <= 0.0 {
            self.released = true;
        } else {
            self.gate -= ticks;
        }
    }
    /// Moves the volume envelope by one frame. False once the note has faded out.
    fn envelope(&mut self, e: &Adsr, ticks: f64) -> bool {
        self.tick_gate(ticks);
        if self.released {
            self.env *= e.r;
        } else if self.attacking {
            self.env += e.a;
            if self.env >= 1.0 {
                self.env = 1.0;
                self.attacking = false;
            }
        } else {
            self.env = e.s + (self.env - e.s) * e.d;
        }
        if self.env < 1e-4 && !self.attacking || self.released && self.env < 1e-4 {
            self.active = false;
        }
        self.active
    }

    /// Returns false once a killed voice has faded out.
    fn emit(&mut self, o: &mut [f32; 2], y: [f32; 2], dt: f32) -> bool {
        let mut g = 1.0;
        if let Some(k) = &mut self.kill {
            *k -= dt / 0.005;
            if *k <= 0.0 {
                self.active = false;
                return false;
            }
            g = *k;
        }
        o[0] += y[0] * g;
        o[1] += y[1] * g;
        true
    }
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    c: [f32; 5],
    z: [[f32; 2]; 2],
}
impl Biquad {
    /// From the RBJ cookbook.
    fn set(&mut self, kind: Band, hz: f32, gain: f32, q: f32, rate: f32) {
        let a = 10f32.powf(gain / 40.0);
        let w = TAU * hz.min(rate * 0.45) / rate;
        let (sn, cs) = w.sin_cos();
        let al = sn / (2.0 * q);
        let (b0, b1, b2, a0, a1, a2);
        match kind {
            Band::Off => return self.c = [1.0, 0.0, 0.0, 0.0, 0.0],
            Band::Bell => {
                (b0, b1, b2) = (1.0 + al * a, -2.0 * cs, 1.0 - al * a);
                (a0, a1, a2) = (1.0 + al / a, -2.0 * cs, 1.0 - al / a);
            }
            Band::LowShelf | Band::HighShelf => {
                let s = if kind == Band::LowShelf { 1.0 } else { -1.0 };
                let r = 2.0 * a.sqrt() * al;
                b0 = a * ((a + 1.0) - s * (a - 1.0) * cs + r);
                b1 = s * 2.0 * a * ((a - 1.0) - s * (a + 1.0) * cs);
                b2 = a * ((a + 1.0) - s * (a - 1.0) * cs - r);
                a0 = (a + 1.0) + s * (a - 1.0) * cs + r;
                a1 = -s * 2.0 * ((a - 1.0) + s * (a + 1.0) * cs);
                a2 = (a + 1.0) + s * (a - 1.0) * cs - r;
            }
            Band::LowCut | Band::HighCut | Band::Notch => {
                (b0, b1) = match kind {
                    Band::LowCut => ((1.0 + cs) / 2.0, -(1.0 + cs)),
                    Band::HighCut => ((1.0 - cs) / 2.0, 1.0 - cs),
                    _ => (1.0, -2.0 * cs),
                };
                b2 = b0;
                (a0, a1, a2) = (1.0 + al, -2.0 * cs, 1.0 - al);
            }
        }
        self.c = [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0];
    }
    fn run(&mut self, x: f32, ch: usize) -> f32 {
        let [b0, b1, b2, a1, a2] = self.c;
        let z = &mut self.z[ch];
        let y = b0 * x + z[0];
        z[0] = b1 * x - a1 * y + z[1];
        z[1] = b2 * x - a2 * y;
        y
    }
}

/// How much a band of the full EQ raises a frequency, in dB, for drawing its curve.
pub fn band_db(b: &EqBand, hz: f32) -> f32 {
    if !b.works() {
        return 0.0;
    }
    const RATE: f32 = 96000.0;
    let mut f = Biquad::default();
    f.set(b.kind, b.freq, b.gain, b.q, RATE);
    let [b0, b1, b2, a1, a2] = f.c.map(|v| v as f64);
    let w = std::f64::consts::TAU * (hz / RATE) as f64;
    // The square of the length of a + b/z + c/z².
    let size = |a: f64, b: f64, c: f64| {
        let (re, im) = (a + b * w.cos() + c * (2.0 * w).cos(), b * w.sin() + c * (2.0 * w).sin());
        re * re + im * im
    };
    (10.0 * (size(b0, b1, b2) / size(1.0, a1, a2)).max(1e-9).log10()) as f32
}

struct Comb {
    buf: Vec<f32>,
    i: usize,
    lp: f32,
}
impl Comb {
    fn run(&mut self, x: f32, fb: f32, damp: f32) -> f32 {
        let y = self.buf[self.i];
        // The tiny offset keeps the decaying tail out of slow denormal numbers.
        self.lp = y * (1.0 - damp) + self.lp * damp + 1e-20;
        self.buf[self.i] = x + self.lp * fb;
        self.i = (self.i + 1) % self.buf.len();
        y
    }
    fn allpass(&mut self, x: f32, by: f32) -> f32 {
        let y = self.buf[self.i];
        self.buf[self.i] = x + y * by + 1e-20;
        self.i = (self.i + 1) % self.buf.len();
        y - x
    }
}

/// A round buffer of stereo frames that can be read between frames.
struct Tape {
    buf: Vec<[f32; 2]>,
    i: usize,
}
impl Tape {
    fn new(frames: usize) -> Self {
        Self { buf: vec![[0.0; 2]; frames.max(4)], i: 0 }
    }
    fn back(&self, by: f32) -> [f32; 2] {
        let n = self.buf.len();
        let by = by.clamp(1.0, (n - 2) as f32);
        let (whole, t) = (by as usize, by.fract());
        let (a, b) = (self.buf[(self.i + n - whole) % n], self.buf[(self.i + n - whole - 1) % n]);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }
    fn push(&mut self, f: [f32; 2]) {
        self.buf[self.i] = f;
        self.i = (self.i + 1) % self.buf.len();
    }
}

/// How many frames ahead the limiter looks. The rest of the mix waits for it.
pub const AHEAD: usize = 256;

/// The inner workings of the limiter.
struct Ahead {
    wait: Vec<[f32; 2]>,
    /// The gains that are the lowest from their place on, with their places.
    low: std::collections::VecDeque<(u64, f32)>,
    now: u64,
    held: f32,
    /// The last gains, to even them out.
    gains: Vec<f32>,
    sum: f64,
}
impl Ahead {
    fn new() -> Self {
        Self {
            wait: vec![[0.0; 2]; AHEAD],
            low: std::collections::VecDeque::with_capacity(AHEAD + 2),
            now: 0,
            held: 1.0,
            gains: vec![1.0; AHEAD + 1],
            sum: (AHEAD + 1) as f64,
        }
    }
    fn clear(&mut self) {
        self.wait.fill([0.0; 2]);
        self.gains.fill(1.0);
        self.low.clear();
        (self.held, self.sum) = (1.0, (AHEAD + 1) as f64);
    }
    /// Takes the gain the newest frame needs. Returns the gain for the frame from `AHEAD` ago.
    fn gain(&mut self, want: f32, up: f32) -> f32 {
        while self.low.back().is_some_and(|l| l.1 >= want) {
            self.low.pop_back();
        }
        self.low.push_back((self.now, want));
        if self.low.front().is_some_and(|l| l.0 + AHEAD as u64 <= self.now.saturating_sub(1)) {
            self.low.pop_front();
        }
        let least = self.low.front().map_or(1.0, |l| l.1);
        self.held = if least < self.held { least } else { self.held + (least - self.held) * up };
        let at = (self.now % (AHEAD as u64 + 1)) as usize;
        self.sum += (self.held - std::mem::replace(&mut self.gains[at], self.held)) as f64;
        self.now += 1;
        (self.sum / (AHEAD + 1) as f64) as f32
    }
}

/// What an effect remembers from one moment to the next. Made away from the audio thread.
pub struct FxState {
    /// The slot it belongs to.
    pub id: u32,
    pub kind: FxKind,
    filt: [[Svf; 2]; 2],
    held: [f32; 2],
    hold: f32,
    eq: [Biquad; 7],
    env: f32,
    chorus: Tape,
    chorus_at: f32,
    phaser: [[f32; 6]; 2],
    phaser_last: [f32; 2],
    phaser_at: f32,
    trem_at: f64,
    trem_gain: f32,
    delay: Tape,
    dlen: f32,
    tone: [f32; 2],
    combs: [Vec<Comb>; 2],
    aps: [Vec<Comb>; 2],
    pre: Tape,
    low_cut: [f32; 2],
    high_cut: [f32; 2],
    duck: f32,
    duck_peak: f32,
    split: [[Svf; 7]; 2],
    levels: [f32; 3],
    ahead: Option<Ahead>,
    eq_filter: Option<Box<eqfilter::Player>>,
    distortion: Option<Box<distortion::Player>>,
    movement: Option<Box<movement::Player>>,
    stereo: Option<Box<stereo::Player>>,
    voice: Option<Box<voice::Player>>,
    echo_room: Option<Box<echoroom::Player>>,
    loudness: Option<Box<loudness::Player>>,
    many: Option<Box<extras::Many>>,
    shifter: Option<Box<extras::Shifter>>,
    below: extras::Below,
    /// Something may still be sounding inside.
    used: bool,
}

/// How many frames late the sound comes out of an effect.
pub fn lateness(e: &Effect) -> usize {
    match e {
        Effect::Limiter(_) => AHEAD,
        Effect::EqFilter(x) => x.lateness(),
        Effect::Distortion(x) => x.lateness(),
        Effect::Loudness(x) => x.lateness(),
        Effect::Voice(x) => x.lateness(),
        Effect::Pitch(x) if x.shifter_way == ShiftWay::Smooth => extras::SMOOTH_LATE,
        Effect::Pitch(_) => extras::SHARP_LATE,
        _ => 0,
    }
}

/// What effects need to know about the moment.
pub struct Scene<'a> {
    pub rate: f32,
    pub bpm: f32,
    /// The place in the song, if it is playing, and ticks per frame.
    pub pos: Option<f64>,
    pub ticks: f64,
    /// The sound that pushes this insert down.
    pub key: &'a [[f32; 2]],
}

impl FxState {
    pub fn new(id: u32, kind: FxKind, rate: f32) -> Self {
        let mk = |lens: &[usize], spread: usize| -> Vec<Comb> {
            lens.iter()
                .map(|l| Comb { buf: vec![0.0; ((l + spread) as f32 * rate / 44100.0) as usize + 1], i: 0, lp: 0.0 })
                .collect()
        };
        const C: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
        const A: [usize; 4] = [556, 441, 341, 225];
        // Only the effects that need long buffers get them.
        let tape = |k: FxKind, secs: f32| Tape::new(if k == kind { (rate * secs) as usize } else { 0 });
        let room = |c: &[usize], spread: usize| if kind == FxKind::Reverb { mk(c, spread) } else { vec![] };
        Self {
            id,
            kind,
            filt: Default::default(),
            held: [0.0; 2],
            hold: 0.0,
            eq: Default::default(),
            env: 0.0,
            // A reverb keeps the first echoes there.
            chorus: Tape::new(if matches!(kind, FxKind::Chorus | FxKind::Reverb) { (rate * 0.06) as usize } else { 0 }),
            chorus_at: 0.0,
            phaser: [[0.0; 6]; 2],
            phaser_last: [0.0; 2],
            phaser_at: 0.0,
            trem_at: 0.0,
            trem_gain: 0.0,
            delay: tape(FxKind::Delay, 4.0),
            dlen: 0.0,
            tone: [0.0; 2],
            combs: [room(&C, 0), room(&C, 23)],
            aps: [room(&A, 0), room(&A, 23)],
            pre: tape(FxKind::Reverb, 0.21),
            low_cut: [0.0; 2],
            high_cut: [0.0; 2],
            duck: 0.0,
            duck_peak: 0.0,
            split: Default::default(),
            levels: [0.0; 3],
            ahead: (kind == FxKind::Limiter).then(Ahead::new),
            eq_filter: (kind == FxKind::EqFilter).then(|| Box::new(eqfilter::Player::new(rate))),
            distortion: (kind == FxKind::Distortion).then(|| Box::new(distortion::Player::new(rate))),
            movement: (kind == FxKind::Movement).then(|| Box::new(movement::Player::new(rate))),
            stereo: (kind == FxKind::Stereo).then(|| Box::new(stereo::Player::new(rate))),
            voice: (kind == FxKind::Voice).then(|| Box::new(voice::Player::new(rate))),
            echo_room: (kind == FxKind::EchoRoom).then(|| Box::new(echoroom::Player::new(rate))),
            loudness: (kind == FxKind::Loudness).then(|| Box::new(loudness::Player::new(rate))),
            many: (kind == FxKind::BandDelay).then(|| Box::new(extras::Many::new(rate))),
            shifter: (kind == FxKind::Pitch).then(|| Box::new(extras::Shifter::new())),
            below: Default::default(),
            used: false,
        }
    }

    /// It has run, so an echo may still be on its way.
    pub fn rings(&self) -> bool {
        self.used
    }
    /// How far the parts of Loudness turn the sound down at the moment, in dB.
    pub fn meters(&self) -> Option<&[f32; loudness::METERS]> {
        self.loudness.as_ref().map(|p| &p.meters)
    }
    pub fn clear(&mut self) {
        // Untouched memory costs nothing, so leave the effects that never ran alone.
        if !std::mem::take(&mut self.used) {
            return;
        }
        for t in [&mut self.delay, &mut self.chorus, &mut self.pre] {
            t.buf.fill([0.0; 2]);
        }
        for c in self.combs.iter_mut().chain(&mut self.aps).flatten() {
            c.buf.fill(0.0);
            c.lp = 0.0;
        }
        for e in &mut self.eq {
            e.z = [[0.0; 2]; 2];
        }
        self.filt = Default::default();
        self.phaser = [[0.0; 6]; 2];
        (self.phaser_last, self.tone, self.low_cut) = ([0.0; 2], [0.0; 2], [0.0; 2]);
        self.high_cut = [0.0; 2];
        (self.env, self.duck, self.duck_peak) = (0.0, 0.0, 0.0);
        (self.split, self.levels) = (Default::default(), [0.0; 3]);
        if let Some(a) = &mut self.ahead {
            a.clear();
        }
        if let Some(p) = &mut self.eq_filter {
            p.clear();
        }
        if let Some(p) = &mut self.distortion {
            p.clear();
        }
        if let Some(p) = &mut self.movement {
            p.clear();
        }
        if let Some(p) = &mut self.stereo {
            p.clear();
        }
        if let Some(p) = &mut self.loudness {
            p.clear();
        }
        if let Some(p) = &mut self.voice {
            p.clear();
        }
        if let Some(p) = &mut self.echo_room {
            p.clear();
        }
        if let Some(p) = &mut self.many {
            p.clear();
        }
        if let Some(p) = &mut self.shifter {
            p.clear();
        }
        self.below = Default::default();
    }

    /// The notes that are down during the sound that comes next, for the effect that follows them.
    pub fn hear(&mut self, notes: impl Iterator<Item = voice::Down>) {
        if let Some(p) = &mut self.voice {
            p.hear(notes);
        }
    }

    /// The note that is sung now and the one that comes out.
    pub fn notes(&self) -> [f32; 2] {
        self.voice.as_ref().map_or([f32::NAN; 2], |p| p.notes())
    }

    pub fn run(&mut self, buf: &mut [[f32; 2]], effect: &Effect, s: &Scene) {
        self.used |= match effect {
            Effect::Filter(x) => self.filter(buf, x, s.rate),
            Effect::Crush(x) => self.crush(buf, x),
            Effect::Drive(x) => self.drive(buf, x, s.rate),
            Effect::Eq(x) => self.eq(buf, x, s.rate),
            Effect::Bands(x) => self.bands(buf, x, s.rate),
            Effect::Loudness(x) => self.loudness.as_mut().is_some_and(|p| p.run(buf, x, s)),
            Effect::EqFilter(x) => self.eq_filter.as_mut().is_some_and(|p| p.run(buf, x, s)),
            Effect::Distortion(x) => self.distortion.as_mut().is_some_and(|p| p.run(buf, x, s)),
            Effect::Movement(x) => self.movement.as_mut().is_some_and(|p| p.run(buf, x, s)),
            Effect::Stereo(x) => self.stereo.as_mut().is_some_and(|p| p.run(buf, x, s)),
            Effect::Voice(x) => self.voice.as_mut().is_some_and(|p| p.run(buf, x, s)),
            Effect::Comp(x) => self.comp(buf, x, s.rate),
            Effect::Shaper(x) => self.shaper(buf, x, s.rate),
            Effect::Chorus(x) => self.chorus(buf, x, s.rate),
            Effect::Phaser(x) => self.phaser(buf, x, s.rate),
            Effect::Tremolo(x) => self.tremolo(buf, x, s),
            Effect::Delay(x) => self.echo(buf, x, s),
            Effect::Reverb(x) => self.reverb(buf, x, s.rate),
            Effect::EchoRoom(x) => self.echo_room.as_mut().is_some_and(|p| p.run(buf, x, s)),
            Effect::BandDelay(x) => self.many.as_mut().is_some_and(|p| p.run(buf, x, s)),
            Effect::Pitch(x) => self.shifter.as_mut().is_some_and(|p| p.run(buf, x, s.rate)),
            Effect::Sub(x) => self.below.run(buf, x, s.rate),
            Effect::Width(x) => width(buf, x.width),
            Effect::Duck(x) => self.duck(buf, x, s),
            Effect::Multi(x) => self.multi(buf, x, s.rate),
            Effect::Clipper(x) => clipper(buf, x),
            Effect::Limiter(x) => self.limiter(buf, x, s.rate),
        };
    }

    fn filter(&mut self, buf: &mut [[f32; 2]], fx: &FilterFx, rate: f32) -> bool {
        let (g, k) = (svf_g(fx.filter_freq, rate), 2.0 - 1.9 * fx.filter_res);
        for f in buf {
            for (c, v) in f.iter_mut().enumerate() {
                *v = self.filt[0][c].pick(fx.filter, *v, g, k);
                if fx.filter_steep {
                    *v = self.filt[1][c].pick(fx.filter, *v, g, 1.4);
                }
            }
        }
        true
    }

    fn drive(&mut self, buf: &mut [[f32; 2]], fx: &DriveFx, rate: f32) -> bool {
        if fx.drive_low_cut <= 20.0 && fx.drive_tone >= 20000.0 && fx.drive_level == 0.0 {
            return plain_drive(buf, fx);
        }
        let low = 1.0 - (-TAU * fx.drive_low_cut / rate).exp();
        let top = 1.0 - (-TAU * fx.drive_tone / rate).exp();
        let level = db(fx.drive_level);
        for f in buf {
            for (c, v) in f.iter_mut().enumerate() {
                let mut under = 0.0;
                if fx.drive_low_cut > 20.0 {
                    self.low_cut[c] += (*v - self.low_cut[c]) * low;
                    under = self.low_cut[c];
                }
                let x = *v - under;
                let mut y = [[x, 0.0]];
                plain_drive(&mut y, &DriveFx { drive_mix: 1.0, ..fx.clone() });
                let mut y = y[0][0];
                if fx.drive_tone < 20000.0 {
                    self.high_cut[c] += (y - self.high_cut[c]) * top;
                    y = self.high_cut[c];
                }
                *v = (x + (y - x) * fx.drive_mix + under) * level;
            }
        }
        true
    }

    fn crush(&mut self, buf: &mut [[f32; 2]], fx: &CrushFx) -> bool {
        let steps = 2f32.powf(fx.crush_bits - 1.0);
        for f in buf {
            self.hold += 1.0;
            if self.hold >= fx.crush_rate {
                self.hold = (self.hold - fx.crush_rate).min(1.0);
                self.held = f.map(|v| (v * steps).round() / steps);
            }
            for c in 0..2 {
                f[c] = f[c] * (1.0 - fx.crush_mix) + self.held[c] * fx.crush_mix;
            }
        }
        true
    }

    fn eq(&mut self, buf: &mut [[f32; 2]], fx: &EqFx, rate: f32) -> bool {
        self.eq[0].set(Band::LowShelf, 150.0, fx.low, 0.707, rate);
        self.eq[1].set(Band::Bell, fx.mid_freq, fx.mid, 0.9, rate);
        self.eq[2].set(Band::HighShelf, 5000.0, fx.high, 0.707, rate);
        for f in buf {
            for (c, v) in f.iter_mut().enumerate() {
                for e in &mut self.eq[..3] {
                    *v = e.run(*v, c);
                }
            }
        }
        true
    }

    fn bands(&mut self, buf: &mut [[f32; 2]], fx: &BandsFx, rate: f32) -> bool {
        for (i, e) in self.eq.iter_mut().enumerate() {
            let b = fx.band(i);
            if !b.works() {
                e.z = [[0.0; 2]; 2];
                continue;
            }
            e.set(b.kind, b.freq, b.gain, b.q, rate);
            for f in buf.iter_mut() {
                for (c, v) in f.iter_mut().enumerate() {
                    *v = e.run(*v, c);
                }
            }
        }
        true
    }

    fn shaper(&mut self, buf: &mut [[f32; 2]], fx: &ShaperFx, rate: f32) -> bool {
        let slow = |secs: f32| (-1.0 / (secs * rate)).exp();
        let (fall, quick, late, long) = (slow(0.03), slow(0.0004), slow(0.015), slow(0.4));
        // Very quiet parts are left alone, or their noise would come up.
        const FLOOR: f32 = 0.001;
        let gain = db(fx.shaper_gain);
        for f in buf {
            let p = f[0].abs().max(f[1].abs());
            self.env = p.max(self.env * fall);
            let [now, before, after] = &mut self.levels;
            *now = self.env + (*now - self.env) * quick;
            *before = self.env + (*before - self.env) * late;
            *after = self.env.max(*after * long);
            let start = ((*now + FLOOR) / (*before + FLOOR)).max(1.0);
            let tail = ((*after + FLOOR) / (self.env + FLOOR)).max(1.0);
            let g = start.powf(fx.shaper_attack * 1.2) * tail.powf(fx.shaper_sustain * 0.8);
            let g = g.clamp(0.1, 6.0) * gain;
            f[0] *= g;
            f[1] *= g;
        }
        true
    }

    fn multi(&mut self, buf: &mut [[f32; 2]], fx: &MultiFx, rate: f32) -> bool {
        const K: f32 = std::f32::consts::SQRT_2;
        let (g1, g2) = (svf_g(fx.multi_low_freq, rate), svf_g(fx.multi_high_freq, rate));
        let (atk, rel) = ((-1.0 / (fx.multi_attack * rate)).exp(), (-1.0 / (fx.multi_release * rate)).exp());
        let thr = [fx.multi_low_threshold, fx.multi_mid_threshold, fx.multi_high_threshold].map(db);
        let slope = [fx.multi_low_ratio, fx.multi_mid_ratio, fx.multi_high_ratio].map(|r| 1.0 / r - 1.0);
        let gain = [fx.multi_low_gain, fx.multi_mid_gain, fx.multi_high_gain].map(db);
        let most = db(24.0 * fx.multi_lift);
        for f in buf {
            let mut band = [[0.0f32; 2]; 3];
            for c in 0..2 {
                // Steep filters that add up to a flat sound again.
                let s = &mut self.split[c];
                let (low, _, high) = s[0].run(f[c], g1, K);
                let (low, rest) = (s[1].run(low, g1, K).0, s[2].run(high, g1, K).2);
                let (mid, _, high) = s[3].run(rest, g2, K);
                band[1][c] = s[4].run(mid, g2, K).0;
                band[2][c] = s[5].run(high, g2, K).2;
                // The bass turns as much as the other two did at the second split.
                band[0][c] = low - 2.0 * K * s[6].run(low, g2, K).1;
            }
            let mut y = [0.0; 2];
            for (i, b) in band.iter().enumerate() {
                let p = b[0].abs().max(b[1].abs());
                let e = &mut self.levels[i];
                *e = p + (*e - p) * if p > *e { atk } else { rel };
                let g = if *e > thr[i] {
                    (*e / thr[i]).powf(slope[i])
                } else if fx.multi_lift > 0.0 {
                    let up = (thr[i] / e.max(1e-6)).powf(fx.multi_lift * 0.7).min(most);
                    // Silence stays silent.
                    1.0 + (up - 1.0) * (*e / 0.001).min(1.0)
                } else {
                    1.0
                };
                let g = 1.0 - fx.multi_mix + g * gain[i] * fx.multi_mix;
                y[0] += b[0] * g;
                y[1] += b[1] * g;
            }
            *f = y;
        }
        true
    }

    fn limiter(&mut self, buf: &mut [[f32; 2]], fx: &LimiterFx, rate: f32) -> bool {
        let Some(a) = &mut self.ahead else { return false };
        let (gain, top) = (db(fx.limiter_gain), db(fx.limiter_ceiling));
        let up = 1.0 - (-1.0 / (fx.limiter_release * 0.4 * rate)).exp();
        for f in buf {
            let x = f.map(|v| v * gain);
            let p = x[0].abs().max(x[1].abs());
            let at = (a.now % AHEAD as u64) as usize;
            let g = a.gain(if p > top { top / p } else { 1.0 }, up);
            let old = std::mem::replace(&mut a.wait[at], x);
            *f = old.map(|v| (v * g).clamp(-top, top));
        }
        true
    }

    fn comp(&mut self, buf: &mut [[f32; 2]], fx: &CompFx, rate: f32) -> bool {
        // The shortest setting acts at once, or the very start of a plucked note would slip through.
        let atk = if fx.comp_attack <= 0.0005 { 0.0 } else { (-1.0 / (fx.comp_attack * rate)).exp() };
        let rel = (-1.0 / (fx.comp_release * rate)).exp();
        let thr = db(fx.threshold);
        let slope = 1.0 / fx.ratio - 1.0;
        let makeup = db(fx.makeup);
        for f in buf {
            let p = f[0].abs().max(f[1].abs());
            let c = if p > self.env { atk } else { rel };
            self.env = p + (self.env - p) * c;
            let g = if self.env > thr { (self.env / thr).powf(slope) } else { 1.0 } * makeup;
            let g = 1.0 - fx.comp_mix + g * fx.comp_mix;
            f[0] *= g;
            f[1] *= g;
        }
        true
    }

    fn chorus(&mut self, buf: &mut [[f32; 2]], fx: &ChorusFx, rate: f32) -> bool {
        let step = fx.chorus_rate / rate;
        for f in buf {
            self.chorus.push(*f);
            self.chorus_at = (self.chorus_at + step).fract();
            let mut wet = [0.0; 2];
            // Two taps per side, a quarter turn apart.
            for (n, tap) in [0.0, 0.5].into_iter().enumerate() {
                for (c, w) in wet.iter_mut().enumerate() {
                    let turn = ((self.chorus_at + tap + c as f32 * 0.25) * TAU).sin();
                    let ms = 12.0 + 6.0 * n as f32 + 5.0 * fx.chorus_depth * turn;
                    *w += self.chorus.back(ms * 0.001 * rate)[c] * 0.6;
                }
            }
            for c in 0..2 {
                f[c] = f[c] * (1.0 - fx.chorus_mix * 0.4) + wet[c] * fx.chorus_mix;
            }
        }
        true
    }

    fn phaser(&mut self, buf: &mut [[f32; 2]], fx: &PhaserFx, rate: f32) -> bool {
        for part in buf.chunks_mut(SLICE) {
            self.phaser_at = (self.phaser_at + fx.phaser_rate * part.len() as f32 / rate).fract();
            let a = [0.0, 0.25].map(|side| {
                let turn = ((self.phaser_at + side) * TAU).sin();
                let g = (PI * 800.0 * 2f32.powf(turn * 1.8) / rate).tan();
                (g - 1.0) / (g + 1.0)
            });
            for f in part {
                for c in 0..2 {
                    let mut y = f[c] + self.phaser_last[c] * fx.phaser_feedback;
                    for z in &mut self.phaser[c] {
                        let v = a[c] * y + *z;
                        *z = y - a[c] * v + 1e-20;
                        y = v;
                    }
                    self.phaser_last[c] = y;
                    f[c] = f[c] * (1.0 - fx.phaser_mix * 0.5) + y * fx.phaser_mix * 0.7;
                }
            }
        }
        true
    }

    fn tremolo(&mut self, buf: &mut [[f32; 2]], fx: &TremoloFx, s: &Scene) -> bool {
        let long = (fx.trem_steps * STEP as f32) as f64;
        if let Some(p) = s.pos {
            self.trem_at = p / long;
        }
        let ease = 1.0 - (-1.0 / (0.002 * s.rate)).exp();
        for f in buf {
            let t = self.trem_at.fract() as f32;
            self.trem_at += s.ticks / long;
            let want = if fx.trem_hard { if t < 0.5 { 1.0 } else { -1.0 } } else { (t * TAU).cos() };
            self.trem_gain += (want - self.trem_gain) * if fx.trem_hard { ease } else { 1.0 };
            let v = self.trem_gain;
            if fx.trem_pan {
                f[0] *= 1.0 - fx.trem_depth * v.max(0.0);
                f[1] *= 1.0 + fx.trem_depth * v.min(0.0);
            } else {
                let g = 1.0 - fx.trem_depth * (0.5 - 0.5 * v);
                f[0] *= g;
                f[1] *= g;
            }
        }
        true
    }

    fn echo(&mut self, buf: &mut [[f32; 2]], fx: &DelayFx, s: &Scene) -> bool {
        let want = (if fx.delay_secs > 0.0 { fx.delay_secs } else { fx.delay_steps * 15.0 / s.bpm } * s.rate).clamp(1.0, (self.delay.buf.len() - 2) as f32);
        if self.dlen == 0.0 {
            self.dlen = want;
        }
        let dull = (1.0 - fx.delay_tone) * 0.93;
        let cut = 1.0 - (-TAU * fx.delay_low_cut / s.rate).exp();
        let (cross, stay) = (fx.delay_stereo, 1.0 - fx.delay_stereo);
        for f in buf {
            self.dlen += (want - self.dlen) * 0.0005;
            let mut y = self.delay.back(self.dlen);
            if fx.delay_right != 1.0 {
                y[1] = self.delay.back(self.dlen * fx.delay_right)[1];
            }
            for c in 0..2 {
                self.tone[c] = y[c] + (self.tone[c] - y[c]) * dull;
                y[c] = self.tone[c];
            }
            // Crossed feedback bounces the echoes between left and right.
            let mut x = *f;
            if fx.delay_low_cut > 20.0 {
                for c in 0..2 {
                    self.low_cut[c] += (x[c] - self.low_cut[c]) * cut;
                    x[c] -= self.low_cut[c];
                }
            }
            let back = [y[1] * cross + y[0] * stay, y[0] * cross + y[1] * stay];
            self.delay.push([
                x[0] * (1.2 * cross + stay) + back[0] * fx.feedback + 1e-20,
                x[1] * (0.4 * cross + stay) + back[1] * fx.feedback + 1e-20,
            ]);
            f[0] += y[0] * fx.delay_mix;
            f[1] += y[1] * fx.delay_mix;
        }
        true
    }

    fn reverb(&mut self, buf: &mut [[f32; 2]], fx: &ReverbFx, rate: f32) -> bool {
        let fb = 0.7 + 0.28 * fx.size;
        let damp = fx.damp * 0.6;
        let cut = 1.0 - (-TAU * fx.reverb_low_cut / rate).exp();
        let top = 1.0 - (-TAU * fx.reverb_high_cut / rate).exp();
        let dry = if fx.reverb_mix > 0.5 { 1.5 - 1.5 * fx.reverb_mix } else { 1.0 - fx.reverb_mix * 0.5 } * fx.reverb_dry;
        for f in buf {
            let mut x = (f[0] + f[1]) * 0.03;
            if fx.predelay > 0.0 {
                let old = self.pre.back(fx.predelay * rate)[0];
                self.pre.push([x + old * fx.reverb_repeat; 2]);
                x = self.pre.back(fx.predelay * rate)[0];
            }
            if fx.reverb_low_cut > 20.0 {
                self.low_cut[0] += (x - self.low_cut[0]) * cut;
                x -= self.low_cut[0];
            }
            if fx.reverb_high_cut < 20000.0 {
                self.high_cut[0] += (x - self.high_cut[0]) * top;
                x = self.high_cut[0];
            }
            let mut wet = [0.0; 2];
            for (ch, v) in wet.iter_mut().enumerate() {
                let mut y = 0.0;
                for c in &mut self.combs[ch] {
                    y += c.run(x, fb, damp);
                }
                for a in &mut self.aps[ch] {
                    y = a.allpass(y, fx.reverb_diffusion);
                }
                *v = y;
            }
            if fx.reverb_early > 0.0 {
                self.chorus.push([x; 2]);
                // Six walls, some nearer to the left ear and some to the right.
                const WALLS: [(f32, f32, f32); 6] =
                    [(0.0071, 7.0, 3.0), (0.0113, 3.0, 6.0), (0.0179, 5.0, 2.0), (0.0233, 2.0, 5.0), (0.0317, 3.5, 1.5), (0.0397, 1.5, 3.0)];
                for (t, l, r) in WALLS {
                    let y = self.chorus.back(t * rate)[0] * fx.reverb_early * 1.6;
                    (wet[0], wet[1]) = (wet[0] + y * l, wet[1] + y * r);
                }
            }
            if fx.reverb_width < 1.0 {
                let (m, s) = ((wet[0] + wet[1]) * 0.5, (wet[0] - wet[1]) * 0.5 * fx.reverb_width);
                wet = [m + s, m - s];
            }
            for (v, y) in f.iter_mut().zip(wet) {
                *v = *v * dry + y * fx.reverb_mix;
            }
        }
        true
    }

    pub fn duck(&mut self, buf: &mut [[f32; 2]], fx: &DuckFx, s: &Scene) -> bool {
        let up = 1.0 - (-1.0 / (0.0015 * s.rate)).exp();
        let down = (-1.0 / (fx.duck_release * 0.4 * s.rate)).exp();
        let forget = (-1.0 / (2.0 * s.rate)).exp();
        for (f, k) in buf.iter_mut().zip(s.key) {
            // Measure against the loudest recent hit, so the depth does not depend on the kick's volume.
            let p = k[0].abs().max(k[1].abs());
            self.duck_peak = (self.duck_peak * forget).max(p).max(0.01);
            let want = p / self.duck_peak;
            self.duck = if want > self.duck { self.duck + (want - self.duck) * up } else { self.duck * down };
            let g = 1.0 - fx.duck * self.duck.min(1.0);
            f[0] *= g;
            f[1] *= g;
        }
        true
    }
}

fn plain_drive(buf: &mut [[f32; 2]], fx: &DriveFx) -> bool {
    let g = db(fx.drive);
    let norm = 1.0 / g.powf(0.6);
    for s in buf.iter_mut().flatten() {
        let y = if fx.drive_hard { (*s * g).clamp(-1.0, 1.0) } else { (*s * g).tanh() } * norm;
        *s += (y - *s) * fx.drive_mix;
    }
    false
}

/// Straight up to the knee, then a curve that levels off at the ceiling.
fn clipper(buf: &mut [[f32; 2]], fx: &ClipperFx) -> bool {
    let (gain, top) = (db(fx.clipper_gain), db(fx.clipper_ceiling));
    let bend = top * fx.clipper_soft;
    let knee = top - bend;
    for s in buf.iter_mut().flatten() {
        let x = (*s * gain).abs();
        let y = if x <= knee {
            x
        } else if x >= knee + 2.0 * bend {
            top
        } else {
            x - (x - knee) * (x - knee) / (4.0 * bend)
        };
        *s = y.copysign(*s);
    }
    false
}

fn width(buf: &mut [[f32; 2]], w: f32) -> bool {
    for f in buf {
        let (m, s) = ((f[0] + f[1]) * 0.5, (f[0] - f[1]) * 0.5 * w);
        *f = [m + s, m - s];
    }
    false
}

/// Keeps the master below 0 dBFS: instant attack, smooth recovery.
pub struct Limiter {
    g: f32,
    /// The lowest gain so far.
    pub least: f32,
}
impl Limiter {
    pub fn new() -> Self {
        Self { g: 1.0, least: 1.0 }
    }
    pub fn run(&mut self, buf: &mut [[f32; 2]], rate: f32) {
        let up = 1.0 - (-1.0 / (0.15 * rate)).exp();
        for f in buf {
            self.g += (1.0 - self.g) * up;
            let p = f[0].abs().max(f[1].abs());
            if p * self.g > 0.98 {
                self.g = 0.98 / p;
                self.least = self.least.min(self.g);
            }
            for s in f {
                *s = if s.is_finite() { (*s * self.g).clamp(-1.0, 1.0) } else { 0.0 };
            }
        }
    }
}
