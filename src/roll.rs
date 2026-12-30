//! New sounds by chance. Not every knob anywhere, which is mostly noise, but the choices a person would make:
//! what kind of sound, what it is made of, how it moves, and which effects suit it.

use crate::bass::Character;
use crate::dsp::bass::{Beat, Hit};
use crate::dsp::super_synth::SuperPlayer;
use crate::model::Feel;
use crate::motion::{Link, Source};
use crate::overtones::{Frame, NAMED};
use crate::sounds::{Effect, FxKind, Settings, put_slot};
use crate::super_synth::*;

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as f32) / (1u64 << 31) as f32
    }
    fn from(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
    /// Evenly by ratio, for times and frequencies.
    fn ratio(&mut self, lo: f32, hi: f32) -> f32 {
        lo * (hi / lo).powf(self.next())
    }
    fn chance(&mut self, of: f32) -> bool {
        self.next() < of
    }
    fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[((self.next() * all.len() as f32) as usize).min(all.len() - 1)]
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Lead,
    Pad,
    Keys,
    Pluck,
    Bell,
    Stab,
}

pub fn core(seed: u32) -> Core {
    let mut d = Dice(seed as u64 ^ 0x9E37_79B9_7F4A_7C15);
    for _ in 0..4 {
        d.next();
    }
    loop {
        let mut c = one(&mut d);
        if even_out(&mut c) {
            return c;
        }
    }
}

fn one(d: &mut Dice) -> Core {
    let mut c = Core::default();
    let kind = d.pick(&[Kind::Lead, Kind::Pad, Kind::Keys, Kind::Pluck, Kind::Bell, Kind::Stab]);
    c.set_character(d.pick(Character::ALL));
    let k = &mut c.knobs;
    let long = kind == Kind::Pad;

    // What it is made of.
    let over = d.chance(if matches!(kind, Kind::Pad | Kind::Bell | Kind::Keys) { 0.45 } else { 0.25 });
    let bent = !over && d.chance(if matches!(kind, Kind::Bell | Kind::Keys) { 0.75 } else { 0.3 });
    let [main, second, third, fourth, ..] = &mut k.osc;
    if over {
        main.wave = ToneWave::Over1;
        c.frames[0] = (0..d.pick(&[2, 2, 3, 4])).map(|_| Frame::named(d.pick(NAMED).0)).collect();
        let o = &mut k.over[0];
        o.run = d.pick(&[Run::Still, Run::Once, Run::Sway]);
        (o.place, o.time) = (d.next() * 0.6, d.ratio(0.3, 12.0));
        o.tilt = d.from(-4.0, 1.0);
        o.voice = d.pick(&[0.0, 0.5, 1.0]);
        o.scattered = d.chance(0.5);
        if kind == Kind::Bell {
            (o.stretch, o.scatter, o.seed) = (d.from(0.0, 0.1), d.pick(&[0.0, 0.05, 0.3]), (1.0 + d.next() * 9998.0).round());
        }
        if matches!(kind, Kind::Bell | Kind::Pluck | Kind::Keys) {
            o.ring_out = d.ratio(0.3, 5.0);
        }
        (o.swirl, o.sides) = if long { (d.from(0.0, 0.8), d.next() * 0.7) } else { (0.0, d.next() * 0.3) };
    } else if bent {
        main.wave = ToneWave::Sine;
        main.fm2 = d.ratio(0.6, 5.0);
        let m = second;
        (m.on, m.wave, m.level) = (true, ToneWave::Sine, -60.0);
        m.ratio = if kind == Kind::Bell { d.pick(&[1.4, 2.76, 3.5, 5.4, 7.1]) } else { d.pick(&[0.5, 1.0, 2.0, 3.0, 4.0, 7.0]) };
        (m.decay, m.sustain) = (d.ratio(0.08, 2.5), if long { d.from(0.3, 1.0) } else { d.next() * 0.4 });
        m.velocity = d.next();
        m.fm2 = if d.chance(0.3) { d.from(0.1, 0.8) } else { 0.0 };
    } else {
        main.wave = d.pick(&[ToneWave::Saw, ToneWave::Saw, ToneWave::Square, ToneWave::Soft, ToneWave::Triangle, ToneWave::Hump]);
        main.pulse = d.from(0.15, 0.5);
        if d.chance(0.2) {
            (main.sync, main.fold) = (d.from(1.0, 4.0), d.pick(&[0.0, 0.3]));
        }
    }
    if matches!(kind, Kind::Lead | Kind::Pad | Kind::Stab) && !bent {
        main.copies = d.pick(&[1.0, 3.0, 5.0, 7.0, 7.0]);
        (main.spread, main.width) = (d.ratio(6.0, 45.0), d.from(0.4, 1.0));
    }
    // Something under or over it.
    let more = third;
    if d.chance(0.7) {
        more.on = true;
        more.wave = d.pick(&[ToneWave::Saw, ToneWave::Square, ToneWave::Sine, ToneWave::Triangle, ToneWave::Soft]);
        more.octave = d.pick(&[-1.0, -1.0, 0.0, 1.0]);
        more.semi = d.pick(&[0.0, 0.0, 0.0, 7.0]);
        more.fine = d.from(-9.0, 9.0);
        more.level = d.from(-14.0, -3.0);
        more.free = true;
    }
    if d.chance(0.25) {
        let n = fourth;
        (n.on, n.wave, n.level) = (true, ToneWave::Pink, d.from(-32.0, -18.0));
        (n.decay, n.sustain) = (d.ratio(0.05, 0.6), if long { 1.0 } else { 0.0 });
    }

    // How loud over time.
    let s = &mut k.sound;
    (s.attack, s.decay, s.sustain, s.release) = match kind {
        Kind::Lead => (d.ratio(0.002, 0.03), 0.4, d.from(0.6, 1.0), d.ratio(0.05, 0.4)),
        Kind::Pad => (d.ratio(0.15, 1.2), 2.0, d.from(0.7, 1.0), d.ratio(0.6, 4.0)),
        Kind::Keys => (0.002, d.ratio(0.8, 4.0), d.next() * 0.3, d.ratio(0.1, 0.5)),
        Kind::Pluck => (0.001, d.ratio(0.12, 0.7), 0.0, d.ratio(0.08, 0.4)),
        Kind::Bell => (0.001, d.ratio(1.0, 6.0), 0.0, d.ratio(0.6, 4.0)),
        Kind::Stab => (0.002, d.ratio(0.2, 0.6), d.next() * 0.3, d.ratio(0.05, 0.3)),
    };
    (s.drift, s.velocity) = (d.next() * 0.6, d.from(0.4, 0.8));
    if kind == Kind::Lead && d.chance(0.5) {
        (s.voicing, s.glide) = (Voicing::Legato, d.ratio(0.02, 0.15));
        s.vibrato = d.pick(&[0.0, 12.0, 22.0]);
    }
    if kind == Kind::Stab {
        c.chord = d.pick(&[&[0i8, 3, 7][..], &[0, 4, 7], &[0, 3, 7, 10], &[0, 4, 7, 11], &[0, 7, 12], &[0, 3, 7, 10, 14]]).to_vec();
    }

    // The filter.
    let f = &mut k.filter[0];
    f.kind = d.pick(&[FilterKind::Low24, FilterKind::Low24, FilterKind::Low12, FilterKind::Low36, FilterKind::Acid, FilterKind::Vowel]);
    f.key = d.pick(&[0.0, 0.5, 1.0]);
    f.resonance = d.next().powi(2) * 0.75;
    if matches!(kind, Kind::Pluck | Kind::Stab | Kind::Keys) {
        (f.cutoff, f.env) = (d.ratio(250.0, 2500.0), d.from(1.0, 4.0));
        (f.decay, f.velocity) = (d.ratio(0.06, 0.6), d.next() * 2.0);
    } else {
        (f.cutoff, f.env, f.decay) = (d.ratio(900.0, 9000.0), d.next(), d.ratio(0.2, 3.0));
    }
    if f.kind == FilterKind::Vowel {
        (f.cutoff, f.env, f.key, f.vowel, f.mix) = (2000.0, 0.0, 0.0, d.next(), d.from(0.5, 1.0));
    }

    // Movement.
    if long || d.chance(0.35) {
        let l = &mut c.motion.lfo[0];
        l.steps = d.pick(&[4.0, 8.0, 16.0, 32.0, 64.0]);
        let to = d.pick(if over { &["over1.place", "over1.formant", "filter1.cutoff"][..] } else { &["filter1.cutoff", "osc1.pulse", "filter1.pan"] });
        c.motion.links.push(Link { from: Source::Lfo1, by: Source::Always, to: to.into(), amount: d.from(0.04, 0.2) });
    }
    c.motion.names[0] = "Brighter".into();
    c.motion.links.push(Link { from: Source::Macro1, by: Source::Always, to: "brightness".into(), amount: 0.35 });

    // Effects.
    let mut add = |k: FxKind, turn: &[(&str, f32)]| {
        let at = c.fx.len();
        let e: &mut Effect = &mut put_slot(&mut c.fx, at, k).effect;
        for (n, v) in turn {
            if let Some((x, r)) = e.knob(n) {
                *x = v.clamp(r.lo, r.hi);
            }
        }
    };
    if d.chance(0.35) {
        add(FxKind::Chorus, &[("chorus_mix", d.from(0.15, 0.45))]);
    }
    if d.chance(if kind == Kind::Lead || kind == Kind::Pluck { 0.6 } else { 0.25 }) {
        add(FxKind::Delay, &[("delay_mix", d.from(0.08, 0.25))]);
    }
    if d.chance(0.8) {
        add(FxKind::Reverb, &[("reverb_mix", if long || kind == Kind::Bell { d.from(0.2, 0.4) } else { d.from(0.06, 0.2) })]);
    }
    c
}

/// Makes a sound as loud as the others. False if there is hardly anything to hear.
pub fn even_out(c: &mut Core) -> bool {
    const RATE: f32 = 32000.0;
    c.knobs.sound.level = 0.0;
    let mut s = SuperSynth { core: c.clone(), ..SuperSynth::default() };
    s.tame();
    // Without the effects, which are only a small part of it.
    s.core.fx.clear();
    let mut p = SuperPlayer::new(&s, RATE);
    let ticks = 96.0 * 2.0 / RATE as f64;
    let hit = |key| Hit { key, vel: 0.8, gate: 1.2 * RATE as f64 * ticks, slide: false, feel: Feel::default() };
    p.play(hit(60), 0, &s);
    let mut loud = 0.0f32;
    let mut sum = 0.0;
    for i in 0..(RATE as usize * 3 / 2 / 64) {
        let mut out = [[0.0f32; 2]; 64];
        let scene = crate::dsp::Scene { rate: RATE, bpm: 120.0, pos: None, ticks, key: &[] };
        p.render(&mut out, &s, &Beat { rate: RATE, ticks, pitch: 0.0 }, &scene);
        // Roughly as the ear hears: about a tenth of a second at a time.
        sum += (out.iter().flatten().map(|v| v * v).sum::<f32>() / 128.0 - sum) * 0.03;
        if i > 20 {
            loud = loud.max(sum);
        }
    }
    let now = 10.0 * loud.max(1e-12).log10();
    if !now.is_finite() || now < -45.0 {
        return false;
    }
    c.knobs.sound.level = (-19.0 - now).clamp(-36.0, 12.0);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chance_gives_sounds_that_can_be_used() {
        let mut seen: Vec<Core> = vec![];
        for n in (1..=60).chain([u32::MAX]) {
            let c = core(n);
            let mut s = SuperSynth { core: c.clone(), ..SuperSynth::default() };
            s.tame();
            assert_eq!(s.core.motion.links, c.motion.links, "{n}: every link leads somewhere");
            assert!(c.knobs.sound.level > -30.0 && c.knobs.sound.level < 12.0, "{n}: {}", c.knobs.sound.level);
            assert!(!seen.contains(&c));
            assert_eq!(core(n), c);
            seen.push(c);
        }
    }
}
