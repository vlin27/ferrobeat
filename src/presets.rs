//! Ready-made sounds and drum kits, all made by the built-in instruments, so no sample files are needed.

use crate::model::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub group: String,
    #[serde(default)]
    pub about: String,
    pub instrument: Instrument,
    #[serde(default)]
    pub mono: bool,
    #[serde(default)]
    pub glide: f32,
}
impl Preset {
    pub fn put_on(&self, c: &mut Channel) {
        (c.instrument, c.mono, c.glide) = (self.instrument.clone(), self.mono, self.glide);
    }
}

/// One drum of a kit: name, sound, volume, pan and the group that cuts it off.
pub struct Part(pub &'static str, pub Instrument, pub f32, pub f32, pub u8);
pub struct Kit {
    pub name: &'static str,
    pub about: &'static str,
    pub parts: Vec<Part>,
}

fn synth(f: impl Fn(&mut Synth)) -> Instrument {
    let mut s = Synth::default();
    f(&mut s);
    Instrument::Synth(s)
}
/// Ratio, amount, decay and sustain of A, then of B, then attack, decay, sustain and release.
fn fm(a: [f32; 4], b: [f32; 4], env: [f32; 4], f: impl Fn(&mut Fm)) -> Instrument {
    let mut s = Fm {
        ratio_a: a[0],
        amount_a: a[1],
        decay_a: a[2],
        sustain_a: a[3],
        ratio_b: b[0],
        amount_b: b[1],
        decay_b: b[2],
        sustain_b: b[3],
        attack: env[0],
        decay: env[1],
        sustain: env[2],
        release: env[3],
        ..Fm::default()
    };
    f(&mut s);
    Instrument::Fm(s)
}
fn pluck(f: impl Fn(&mut Pluck)) -> Instrument {
    let mut s = Pluck::default();
    f(&mut s);
    Instrument::Pluck(s)
}
/// Tune, decay, tone, punch, metal and drive.
fn drum(kind: DrumKind, v: [f32; 6]) -> Instrument {
    let [tune, decay, tone, punch, metal, drive] = v;
    Instrument::Drum(Drum { kind, tune, decay, tone, punch, metal, drive })
}

pub fn all() -> Vec<Preset> {
    use Wave::*;
    let mut v = vec![];
    let mut add = |group: &str, name: &str, about: &str, glide: Option<f32>, instrument: Instrument| {
        v.push(Preset {
            name: name.into(),
            group: group.into(),
            about: about.into(),
            instrument,
            mono: glide.is_some(),
            glide: glide.unwrap_or(0.0),
        });
    };
    let sine = |s: &mut Synth| {
        (s.wave_a, s.wave_b, s.mix, s.detune) = (Sine, Sine, 0.0, 0.0);
        (s.cutoff, s.env_amount, s.resonance) = (18000.0, 0.0, 0.0);
    };

    let g = "Bass";
    add(
        g,
        "808",
        "Long round trap bass. Use slide notes to bend it",
        Some(0.0),
        synth(|s| {
            sine(s);
            (s.attack, s.decay, s.sustain, s.release) = (0.002, 3.2, 0.0, 0.12);
            (s.pitch_amount, s.pitch_decay, s.drive) = (14.0, 0.05, 0.28);
        }),
    );
    add(
        g,
        "808 distorted",
        "Loud, gritty 808 for drill, phonk and rage",
        Some(0.0),
        synth(|s| {
            sine(s);
            (s.attack, s.decay, s.sustain, s.release) = (0.001, 3.0, 0.0, 0.1);
            (s.pitch_amount, s.pitch_decay, s.drive) = (18.0, 0.045, 0.72);
        }),
    );
    add(
        g,
        "808 short",
        "Punchy short 808 for bouncy patterns",
        Some(0.0),
        synth(|s| {
            sine(s);
            (s.attack, s.decay, s.sustain, s.release) = (0.001, 0.9, 0.0, 0.08);
            (s.pitch_amount, s.pitch_decay, s.drive) = (16.0, 0.05, 0.4);
        }),
    );
    add(
        g,
        "Sub bass",
        "Plain deep sine that holds as long as the note",
        Some(0.03),
        synth(|s| {
            sine(s);
            (s.attack, s.decay, s.sustain, s.release, s.drive) = (0.006, 0.4, 0.9, 0.08, 0.12);
        }),
    );
    add(
        g,
        "Reese bass",
        "Wide, moving drum and bass and jungle bass",
        Some(0.04),
        synth(|s| {
            (s.detune, s.unison, s.spread, s.width, s.sub) = (28.0, 3.0, 22.0, 0.5, 0.7);
            (s.cutoff, s.env_amount, s.resonance, s.steep) = (420.0, 0.6, 0.1, true);
            (s.decay, s.sustain, s.release) = (0.5, 0.9, 0.1);
            (s.lfo_rate, s.lfo_cutoff, s.drive) = (0.25, 0.7, 0.3);
        }),
    );
    add(
        g,
        "Wobble bass",
        "Dubstep bass that opens and closes in time. lfo_steps sets the speed",
        Some(0.02),
        synth(|s| {
            (s.wave_b, s.semi_b, s.mix, s.sub) = (Square, -12.0, 0.4, 0.6);
            (s.unison, s.spread, s.width) = (4.0, 20.0, 0.5);
            (s.cutoff, s.env_amount, s.resonance, s.steep) = (380.0, 0.0, 0.45, true);
            (s.sustain, s.release, s.drive) = (1.0, 0.08, 0.5);
            (s.lfo_sync, s.lfo_steps, s.lfo_cutoff, s.lfo_wave) = (true, 4.0, 2.8, Sine);
        }),
    );
    add(
        g,
        "Growl bass",
        "Talking, metallic dubstep and midtempo bass",
        Some(0.02),
        fm([1.0, 4.5, 0.6, 0.6], [2.0, 2.5, 0.4, 0.5], [0.004, 0.6, 0.9, 0.07], |s| {
            (s.stack, s.feedback, s.lfo_rate, s.velocity) = (true, 0.55, 5.0, 0.3)
        }),
    );
    add(
        g,
        "Acid bass",
        "Squelchy 303 line. Glides between notes",
        Some(0.05),
        synth(|s| {
            (s.mix, s.detune, s.steep) = (0.0, 0.0, true);
            (s.cutoff, s.resonance, s.env_amount, s.env_decay) = (260.0, 0.86, 3.2, 0.2);
            (s.decay, s.sustain, s.release, s.drive, s.vel_cutoff) = (0.4, 0.3, 0.05, 0.45, 1.5);
        }),
    );
    add(
        g,
        "House bass",
        "Short, round and bouncy",
        Some(0.0),
        synth(|s| {
            (s.wave_a, s.wave_b, s.semi_b, s.mix, s.detune, s.sub) = (Square, Saw, -12.0, 0.4, 4.0, 0.5);
            (s.cutoff, s.env_amount, s.env_decay, s.resonance) = (320.0, 2.0, 0.14, 0.15);
            (s.decay, s.sustain, s.release, s.drive) = (0.22, 0.25, 0.06, 0.2);
        }),
    );
    add(
        g,
        "Techno rumble",
        "Dark, low and rolling. Duck it to the kick",
        Some(0.0),
        synth(|s| {
            (s.wave_b, s.semi_b, s.sub) = (Triangle, -12.0, 0.8);
            (s.cutoff, s.env_amount, s.resonance, s.steep) = (130.0, 0.5, 0.1, true);
            (s.sustain, s.release, s.drive) = (0.9, 0.15, 0.4);
        }),
    );
    add(
        g,
        "Synthwave bass",
        "Eighties analog bass",
        Some(0.0),
        synth(|s| {
            (s.detune, s.sub, s.steep) = (12.0, 0.5, true);
            (s.cutoff, s.env_amount, s.env_decay, s.resonance) = (400.0, 2.2, 0.22, 0.25);
            (s.decay, s.sustain, s.release) = (0.3, 0.4, 0.07);
        }),
    );
    add(
        g,
        "Funk bass",
        "Eighties FM bass with a hard front",
        Some(0.0),
        fm([1.0, 2.6, 0.25, 0.15], [3.0, 1.6, 0.06, 0.0], [0.001, 0.9, 0.35, 0.06], |s| s.feedback = 0.2),
    );
    add(
        g,
        "Finger bass",
        "Played electric bass guitar",
        Some(0.0),
        pluck(|s| {
            (s.decay, s.bright, s.position, s.body, s.release) = (3.0, 0.2, 0.28, 0.3, 0.06);
            (s.drive, s.noise) = (0.4, 0.2);
        }),
    );
    add(
        g,
        "Log drum",
        "Amapiano's knocking bass. Bend it with slide notes",
        Some(0.0),
        fm([1.0, 1.3, 0.09, 0.0], [2.0, 1.4, 0.03, 0.0], [0.001, 0.75, 0.0, 0.08], |s| s.velocity = 0.4),
    );

    let g = "Lead";
    add(
        g,
        "Supersaw",
        "Huge detuned saws for trance, EDM and future bass",
        None,
        synth(|s| {
            (s.unison, s.spread, s.width, s.detune) = (7.0, 32.0, 1.0, 6.0);
            (s.cutoff, s.env_amount, s.resonance) = (7000.0, 1.0, 0.1);
            (s.attack, s.decay, s.sustain, s.release) = (0.006, 0.6, 0.8, 0.25);
        }),
    );
    add(
        g,
        "Saw lead",
        "Bright single lead with vibrato",
        Some(0.05),
        synth(|s| {
            (s.unison, s.spread, s.width) = (2.0, 10.0, 0.4);
            (s.cutoff, s.env_amount, s.sustain, s.release) = (5000.0, 0.8, 0.85, 0.15);
            (s.lfo_rate, s.lfo_pitch) = (5.5, 0.15);
        }),
    );
    add(
        g,
        "Square lead",
        "Clean game-console lead",
        None,
        synth(|s| {
            (s.wave_a, s.mix, s.detune, s.cutoff, s.env_amount) = (Square, 0.0, 0.0, 14000.0, 0.0);
            (s.attack, s.decay, s.sustain, s.release) = (0.001, 0.1, 0.7, 0.03);
        }),
    );
    add(
        g,
        "Thin pulse lead",
        "Narrow chiptune pulse for harmonies and arpeggios",
        None,
        synth(|s| {
            (s.wave_a, s.mix, s.detune, s.pulse, s.cutoff, s.env_amount) = (Square, 0.0, 0.0, 0.2, 16000.0, 0.0);
            (s.attack, s.decay, s.sustain, s.release) = (0.001, 0.2, 0.4, 0.03);
        }),
    );
    add(
        g,
        "G-funk whistle",
        "High gliding west coast lead",
        Some(0.09),
        synth(|s| {
            (s.wave_a, s.wave_b, s.mix, s.detune) = (Sine, Saw, 0.18, 0.0);
            (s.cutoff, s.env_amount, s.sustain, s.release) = (6000.0, 0.0, 1.0, 0.08);
            (s.lfo_rate, s.lfo_pitch) = (5.2, 0.22);
        }),
    );
    add(
        g,
        "Hoover",
        "Rave and hardcore lead that dives into the note",
        Some(0.03),
        synth(|s| {
            (s.wave_b, s.semi_b, s.unison, s.spread, s.width) = (Square, -12.0, 6.0, 45.0, 0.9);
            (s.cutoff, s.env_amount, s.sustain, s.release) = (5000.0, 0.5, 0.9, 0.12);
            (s.pitch_amount, s.pitch_decay, s.lfo_rate, s.lfo_pitch) = (-7.0, 0.12, 6.0, 0.25);
        }),
    );
    add(
        g,
        "Flute",
        "Breathy soft lead for trap and lo-fi melodies",
        Some(0.03),
        synth(|s| {
            (s.wave_a, s.wave_b, s.mix, s.detune, s.noise) = (Triangle, Sine, 0.4, 2.0, 0.05);
            (s.cutoff, s.env_amount, s.key_track, s.resonance) = (2600.0, 0.3, 0.6, 0.1);
            (s.attack, s.decay, s.sustain, s.release) = (0.05, 0.3, 0.85, 0.14);
            (s.lfo_rate, s.lfo_pitch, s.lfo_volume) = (5.0, 0.14, 0.12);
        }),
    );
    add(
        g,
        "Dark lead",
        "Hollow, detuned lead for phonk and dark trap",
        None,
        synth(|s| {
            (s.wave_a, s.wave_b, s.semi_b, s.detune) = (Square, Triangle, 12.0, 18.0);
            (s.cutoff, s.env_amount, s.resonance) = (1900.0, 1.0, 0.25);
            (s.decay, s.sustain, s.release) = (0.5, 0.3, 0.25);
        }),
    );

    let g = "Keys";
    add(
        g,
        "Electric piano",
        "Warm Rhodes-like keys for lo-fi, R&B and house",
        None,
        fm([1.0, 1.1, 0.9, 0.15], [14.0, 0.35, 0.09, 0.0], [0.002, 2.2, 0.0, 0.2], |s| {
            (s.detune, s.velocity) = (4.0, 0.85)
        }),
    );
    add(
        g,
        "Glassy electric piano",
        "Bright eighties ballad keys",
        None,
        fm([1.0, 1.6, 1.4, 0.25], [14.0, 0.9, 0.25, 0.05], [0.001, 2.8, 0.0, 0.3], |s| s.detune = 7.0),
    );
    add(
        g,
        "Soft piano",
        "A rounded piano-like sound, not a sampled piano",
        None,
        fm([1.0, 1.5, 0.35, 0.1], [3.0, 0.8, 0.12, 0.0], [0.001, 1.7, 0.0, 0.18], |s| {
            (s.detune, s.velocity) = (2.5, 0.9)
        }),
    );
    add(
        g,
        "House piano",
        "Hard, bright chords for house and rave",
        None,
        fm([1.0, 2.6, 0.5, 0.2], [4.0, 1.8, 0.2, 0.05], [0.001, 1.3, 0.0, 0.12], |s| {
            (s.detune, s.velocity) = (5.0, 0.6)
        }),
    );
    add(
        g,
        "Lo-fi keys",
        "Dusty, slightly out of tune keys",
        None,
        fm([1.0, 0.9, 0.6, 0.1], [2.0, 0.3, 0.2, 0.0], [0.004, 1.5, 0.0, 0.2], |s| {
            (s.detune, s.lfo_rate, s.lfo_pitch) = (9.0, 0.9, 0.1)
        }),
    );
    add(
        g,
        "Organ",
        "Drawbar organ for gospel, soul and reggae",
        None,
        fm([2.0, 0.9, 1.0, 1.0], [6.0, 0.35, 1.0, 1.0], [0.004, 1.0, 1.0, 0.05], |s| {
            (s.detune, s.lfo_rate, s.lfo_volume, s.velocity) = (3.0, 6.2, 0.25, 0.0)
        }),
    );
    add(
        g,
        "House organ",
        "Short nineties organ bass and chords",
        None,
        fm([2.0, 1.4, 0.2, 0.4], [1.0, 0.6, 0.2, 0.3], [0.001, 0.4, 0.5, 0.05], |s| s.velocity = 0.2),
    );
    add(
        g,
        "Clavinet",
        "Funky and percussive",
        None,
        pluck(|s| {
            (s.decay, s.bright, s.position, s.body, s.release, s.noise) = (1.4, 0.85, 0.08, 0.05, 0.03, 0.15);
        }),
    );

    let g = "Bells";
    add(
        g,
        "Bell",
        "Dark ringing trap bell",
        None,
        fm([3.4, 2.2, 1.2, 0.1], [7.1, 0.6, 0.3, 0.0], [0.001, 2.6, 0.0, 0.6], |s| s.detune = 5.0),
    );
    add(
        g,
        "Music box",
        "Small, bright and sweet",
        None,
        fm([4.0, 0.9, 0.3, 0.05], [9.0, 0.4, 0.06, 0.0], [0.001, 1.3, 0.0, 0.5], |s| s.velocity = 0.5),
    );
    add(
        g,
        "Kalimba",
        "Thumb piano for afrobeats and lo-fi",
        None,
        fm([5.4, 0.7, 0.07, 0.0], [1.0, 0.3, 0.3, 0.0], [0.001, 0.8, 0.0, 0.25], |_| ()),
    );
    add(
        g,
        "Marimba",
        "Short wooden notes",
        None,
        fm([4.0, 0.9, 0.05, 0.0], [10.0, 0.35, 0.02, 0.0], [0.001, 0.55, 0.0, 0.2], |_| ()),
    );
    add(
        g,
        "Vibraphone",
        "Soft metal bars with a slow tremble",
        None,
        fm([4.0, 0.6, 0.4, 0.05], [1.0, 0.0, 0.1, 0.0], [0.002, 3.0, 0.0, 0.5], |s| {
            (s.lfo_rate, s.lfo_volume, s.detune) = (4.5, 0.4, 2.0)
        }),
    );
    add(
        g,
        "Steel drum",
        "Caribbean pan for dancehall and tropical house",
        None,
        fm([2.0, 1.5, 0.25, 0.2], [3.0, 0.8, 0.12, 0.1], [0.002, 0.9, 0.0, 0.25], |s| s.detune = 6.0),
    );

    let g = "Plucks";
    add(
        g,
        "Synth pluck",
        "Short and clean for house and pop",
        None,
        synth(|s| {
            (s.wave_b, s.unison, s.spread) = (Square, 3.0, 12.0);
            (s.cutoff, s.env_amount, s.env_decay, s.resonance) = (700.0, 3.2, 0.14, 0.15);
            (s.decay, s.sustain, s.release) = (0.3, 0.0, 0.2);
        }),
    );
    add(
        g,
        "Trance pluck",
        "Wide and bright, for fast arpeggios",
        None,
        synth(|s| {
            (s.unison, s.spread, s.width) = (6.0, 26.0, 1.0);
            (s.cutoff, s.env_amount, s.env_decay, s.resonance) = (900.0, 3.6, 0.16, 0.1);
            (s.decay, s.sustain, s.release) = (0.35, 0.05, 0.3);
        }),
    );
    add(
        g,
        "Nylon guitar",
        "Soft acoustic guitar for trap, latin and lo-fi",
        None,
        pluck(|s| {
            (s.decay, s.bright, s.position, s.body, s.noise) = (2.4, 0.38, 0.26, 0.55, 0.08);
        }),
    );
    add(
        g,
        "Steel guitar",
        "Bright acoustic guitar",
        None,
        pluck(|s| {
            (s.decay, s.bright, s.position, s.body, s.noise) = (4.0, 0.78, 0.17, 0.4, 0.12);
        }),
    );
    add(
        g,
        "Muted guitar",
        "Palm-muted rhythm for funk and afrobeats",
        None,
        pluck(|s| {
            (s.decay, s.bright, s.position, s.body, s.release) = (0.28, 0.5, 0.15, 0.25, 0.04);
        }),
    );
    add(
        g,
        "Distorted guitar",
        "Power chords for rock and metal beats",
        None,
        pluck(|s| {
            (s.decay, s.bright, s.position, s.body, s.drive, s.release) = (7.0, 0.55, 0.14, 0.1, 0.9, 0.05);
        }),
    );
    add(
        g,
        "Harp",
        "Clear and long",
        None,
        pluck(|s| {
            (s.decay, s.bright, s.position, s.body, s.release) = (4.5, 0.48, 0.45, 0.35, 1.2);
        }),
    );
    add(
        g,
        "Koto",
        "Sharp Japanese string",
        None,
        pluck(|s| {
            (s.decay, s.bright, s.position, s.body, s.noise, s.release) = (1.8, 0.72, 0.07, 0.3, 0.2, 0.4);
        }),
    );

    let g = "Pads and strings";
    add(
        g,
        "Warm pad",
        "Slow, soft background chords",
        None,
        synth(|s| {
            (s.unison, s.spread, s.width, s.detune) = (4.0, 16.0, 1.0, 10.0);
            (s.cutoff, s.env_amount, s.resonance) = (1100.0, 0.4, 0.05);
            (s.attack, s.decay, s.sustain, s.release) = (0.5, 1.0, 0.85, 1.4);
            (s.lfo_rate, s.lfo_cutoff) = (0.15, 0.5);
        }),
    );
    add(
        g,
        "Dark pad",
        "Low and moody for drill, ambient and techno",
        None,
        synth(|s| {
            (s.wave_b, s.semi_b, s.unison, s.spread, s.width) = (Triangle, -12.0, 4.0, 20.0, 0.9);
            (s.cutoff, s.env_amount, s.steep) = (480.0, 0.3, true);
            (s.attack, s.decay, s.sustain, s.release) = (0.7, 1.0, 0.9, 1.8);
            (s.lfo_rate, s.lfo_cutoff) = (0.1, 0.8);
        }),
    );
    add(
        g,
        "Strings",
        "Synthetic string section",
        None,
        synth(|s| {
            (s.unison, s.spread, s.width, s.detune) = (6.0, 20.0, 0.9, 8.0);
            (s.cutoff, s.env_amount, s.resonance, s.key_track) = (2800.0, 0.2, 0.0, 0.3);
            (s.attack, s.decay, s.sustain, s.release) = (0.13, 0.6, 0.9, 0.45);
            (s.lfo_rate, s.lfo_pitch, s.vel_cutoff) = (5.0, 0.06, 1.2);
        }),
    );
    add(
        g,
        "Staccato strings",
        "Short orchestral stabs for drill and hip-hop",
        None,
        synth(|s| {
            (s.unison, s.spread, s.width) = (6.0, 18.0, 0.8);
            (s.cutoff, s.env_amount, s.env_decay, s.vel_cutoff) = (2200.0, 1.2, 0.12, 1.5);
            (s.attack, s.decay, s.sustain, s.release, s.noise) = (0.012, 0.22, 0.1, 0.12, 0.03);
        }),
    );
    add(
        g,
        "Choir pad",
        "Airy, voice-like pad without words",
        None,
        synth(|s| {
            (s.wave_a, s.wave_b, s.pulse, s.noise) = (Square, Saw, 0.3, 0.05);
            (s.unison, s.spread, s.width) = (5.0, 24.0, 1.0);
            (s.filter, s.cutoff, s.resonance, s.env_amount, s.key_track) = (Filter::Band, 900.0, 0.35, 0.2, 0.3);
            (s.attack, s.decay, s.sustain, s.release) = (0.35, 0.8, 0.9, 0.9);
            (s.lfo_rate, s.lfo_pitch) = (4.6, 0.1);
        }),
    );
    add(
        g,
        "Glass pad",
        "Shimmering and wide",
        None,
        fm([2.0, 0.8, 3.0, 0.5], [5.0, 0.4, 2.0, 0.3], [0.4, 3.0, 0.7, 1.6], |s| {
            (s.detune, s.lfo_rate, s.lfo_volume) = (9.0, 0.4, 0.3)
        }),
    );
    add(
        g,
        "Supersaw chords",
        "Big festival and future bass chords",
        None,
        synth(|s| {
            (s.unison, s.spread, s.width, s.sub) = (8.0, 38.0, 1.0, 0.25);
            (s.cutoff, s.env_amount, s.resonance) = (9000.0, 0.6, 0.05);
            (s.attack, s.decay, s.sustain, s.release) = (0.01, 0.8, 0.85, 0.3);
        }),
    );
    add(
        g,
        "Brass",
        "Synth brass stabs",
        None,
        synth(|s| {
            (s.unison, s.spread, s.width, s.detune) = (3.0, 12.0, 0.6, 7.0);
            (s.cutoff, s.env_amount, s.env_decay, s.vel_cutoff) = (900.0, 2.4, 0.4, 1.0);
            (s.attack, s.decay, s.sustain, s.release) = (0.03, 0.4, 0.7, 0.12);
            (s.pitch_amount, s.pitch_decay) = (-0.6, 0.08);
        }),
    );

    let g = "Effects";
    add(
        g,
        "Riser",
        "Noise for build-ups. Hold a long note and automate cutoff upwards",
        None,
        synth(|s| {
            (s.wave_a, s.mix, s.noise, s.unison) = (Saw, 0.0, 1.0, 3.0);
            (s.filter, s.cutoff, s.resonance, s.env_amount) = (Filter::Band, 800.0, 0.5, 0.0);
            (s.attack, s.sustain, s.release) = (2.0, 1.0, 0.1);
        }),
    );
    add(
        g,
        "Impact",
        "Low boom with a long tail, for the first beat of a section",
        None,
        synth(|s| {
            sine(s);
            (s.noise, s.cutoff, s.env_amount, s.env_decay) = (0.35, 500.0, 4.0, 0.3);
            (s.attack, s.decay, s.sustain, s.release) = (0.001, 3.5, 0.0, 1.5);
            (s.pitch_amount, s.pitch_decay, s.drive) = (24.0, 0.3, 0.4);
        }),
    );
    add(
        g,
        "Laser",
        "Falling zap",
        None,
        synth(|s| {
            (s.wave_a, s.mix, s.detune, s.cutoff, s.env_amount) = (Square, 0.0, 0.0, 9000.0, 0.0);
            (s.attack, s.decay, s.sustain, s.release) = (0.001, 0.4, 0.0, 0.1);
            (s.pitch_amount, s.pitch_decay) = (36.0, 0.25);
        }),
    );
    add(
        g,
        "Siren",
        "Dub and jungle siren",
        None,
        synth(|s| {
            (s.wave_a, s.mix, s.cutoff, s.env_amount) = (Square, 0.0, 3000.0, 0.0);
            (s.sustain, s.release, s.lfo_wave, s.lfo_rate, s.lfo_pitch) = (1.0, 0.1, Triangle, 1.2, 6.0);
        }),
    );

    use DrumKind::*;
    let g = "Drums";
    for (name, about, i) in [
        ("Punchy kick", "Tight kick for most styles", drum(Kick, [0.0, 0.28, 0.5, 0.6, 0.0, 0.1])),
        ("Trap kick", "Short and hard, leaves room for the 808", drum(Kick, [2.0, 0.16, 0.7, 0.7, 0.0, 0.35])),
        ("House kick", "Four on the floor", drum(Kick, [1.0, 0.3, 0.45, 0.75, 0.0, 0.15])),
        ("Techno kick", "Hard and long", drum(Kick, [-1.0, 0.42, 0.6, 0.95, 0.0, 0.5])),
        ("Hardstyle kick", "Distorted, tonal tail", drum(Kick, [2.0, 0.6, 0.8, 1.0, 0.0, 1.0])),
        ("808 kick", "Round and deep", drum(Kick, [0.0, 0.7, 0.25, 0.25, 0.0, 0.05])),
        ("Dusty kick", "Soft and dull for lo-fi", drum(Kick, [1.0, 0.2, 0.12, 0.35, 0.0, 0.3])),
        ("Crisp snare", "Bright, for trap and pop", drum(Snare, [2.0, 0.15, 0.75, 0.5, 0.0, 0.15])),
        ("Fat snare", "Low and heavy, for boom bap and rock", drum(Snare, [-2.0, 0.24, 0.35, 0.7, 0.0, 0.35])),
        ("Break snare", "Tight and high, for drum and bass and jungle", drum(Snare, [4.0, 0.13, 0.55, 0.9, 0.0, 0.4])),
        ("Dusty snare", "Dull and crunchy for lo-fi", drum(Snare, [-1.0, 0.16, 0.2, 0.4, 0.0, 0.5])),
        ("Wide clap", "Classic drum machine clap", drum(Clap, [0.0, 0.22, 0.5, 0.5, 0.0, 0.1])),
        ("Tight clap", "Short, for house and reggaeton", drum(Clap, [2.0, 0.1, 0.7, 0.5, 0.0, 0.2])),
        ("Finger snap", "R&B and pop snap", drum(Snap, [0.0, 0.1, 0.5, 0.5, 0.0, 0.0])),
        ("Trap hat", "Thin metal tick, for fast rolls", drum(Hat, [2.0, 0.035, 0.7, 0.5, 0.55, 0.0])),
        ("House hat", "Crisp closed hat", drum(Hat, [0.0, 0.05, 0.5, 0.5, 0.25, 0.0])),
        ("Dusty hat", "Soft hat for lo-fi", drum(Hat, [-5.0, 0.05, 0.15, 0.5, 0.2, 0.3])),
        ("Open hat", "Offbeat open hat", drum(OpenHat, [0.0, 0.26, 0.5, 0.5, 0.35, 0.0])),
        ("Ride cymbal", "Bell and wash", drum(Ride, [0.0, 0.9, 0.5, 0.5, 0.8, 0.0])),
        ("Crash cymbal", "For the start of a section", drum(Crash, [0.0, 1.5, 0.5, 0.5, 0.35, 0.0])),
        ("Tom", "Pitch it with notes for fills", drum(Tom, [0.0, 0.3, 0.5, 0.5, 0.0, 0.1])),
        ("Conga", "Hand drum for latin and afro", drum(Conga, [0.0, 0.16, 0.5, 0.3, 0.0, 0.0])),
        ("Rimshot", "Sharp stick click", drum(Rim, [0.0, 0.03, 0.5, 0.5, 0.0, 0.1])),
        ("Cowbell", "Pitch it with notes for phonk melodies", drum(Cowbell, [0.0, 0.28, 0.5, 0.5, 0.0, 0.25])),
        ("Shaker", "Steady sixteenths", drum(Shaker, [0.0, 0.05, 0.5, 0.5, 0.0, 0.0])),
        (
            "Vinyl noise",
            "Crackle under a lo-fi beat. Hold one note as long as the pattern",
            drum(Vinyl, [0.0, 1.0, 0.4, 0.5, 0.0, 0.0]),
        ),
    ] {
        add(g, name, about, None, i);
    }
    v
}

pub fn find(name: &str, own: &[Preset]) -> Option<Preset> {
    let same = |p: &&Preset| p.name.eq_ignore_ascii_case(name);
    own.iter().find(same).cloned().or_else(|| all().iter().find(same).cloned())
}

pub fn kits() -> Vec<Kit> {
    use DrumKind::*;
    let p = |n: &'static str, preset: &str, vol: f32, pan: f32, cut: u8| {
        Part(n, find(preset, &[]).expect("a built-in sound").instrument, vol, pan, cut)
    };
    let kit = |name, about, parts| Kit { name, about, parts };
    vec![
        kit(
            "Trap",
            "Trap, rage and modern hip-hop, with an 808",
            vec![
                p("Kick", "Trap kick", 0.85, 0.0, 0),
                p("Snare", "Crisp snare", 0.72, 0.0, 0),
                p("Clap", "Wide clap", 0.62, 0.0, 0),
                p("Hat", "Trap hat", 0.68, 0.12, 1),
                p("Open hat", "Open hat", 0.6, 0.12, 1),
                p("Perc", "Rimshot", 0.62, -0.3, 0),
                p("808", "808", 0.8, 0.0, 0),
            ],
        ),
        kit(
            "Drill",
            "UK and New York drill, with a sliding 808",
            vec![
                p("Kick", "Trap kick", 0.82, 0.0, 0),
                p("Snare", "Crisp snare", 0.7, 0.0, 0),
                p("Rim", "Rimshot", 0.6, -0.2, 0),
                p("Hat", "Trap hat", 0.66, 0.15, 1),
                p("Open hat", "Open hat", 0.55, 0.15, 1),
                p("Perc", "Conga", 0.5, 0.3, 0),
                p("808", "808 distorted", 0.68, 0.0, 0),
            ],
        ),
        kit(
            "Boom bap",
            "Nineties hip-hop",
            vec![
                p("Kick", "Dusty kick", 0.92, 0.0, 0),
                p("Snare", "Fat snare", 0.75, 0.0, 0),
                p("Hat", "Dusty hat", 0.62, 0.1, 1),
                p("Open hat", "Open hat", 0.42, 0.1, 1),
                p("Ride", "Ride cymbal", 0.42, -0.2, 0),
            ],
        ),
        kit(
            "Lo-fi",
            "Soft, dusty drums with vinyl noise",
            vec![
                p("Kick", "Dusty kick", 0.88, 0.0, 0),
                p("Snare", "Dusty snare", 0.66, 0.0, 0),
                p("Rim", "Rimshot", 0.5, -0.2, 0),
                p("Hat", "Dusty hat", 0.6, 0.12, 1),
                p("Shaker", "Shaker", 0.42, -0.25, 0),
                p("Vinyl", "Vinyl noise", 0.5, 0.0, 0),
            ],
        ),
        kit(
            "House",
            "House, garage and disco",
            vec![
                p("Kick", "House kick", 0.88, 0.0, 0),
                p("Clap", "Wide clap", 0.66, 0.0, 0),
                p("Hat", "House hat", 0.58, 0.1, 1),
                p("Open hat", "Open hat", 0.6, 0.1, 1),
                p("Shaker", "Shaker", 0.5, -0.2, 0),
                p("Conga", "Conga", 0.5, 0.25, 0),
            ],
        ),
        kit(
            "Techno",
            "Techno and hard techno",
            vec![
                p("Kick", "Techno kick", 0.85, 0.0, 0),
                p("Clap", "Tight clap", 0.58, 0.0, 0),
                p("Hat", "House hat", 0.58, 0.1, 1),
                p("Open hat", "Open hat", 0.6, 0.0, 1),
                p("Ride", "Ride cymbal", 0.45, -0.15, 0),
                p("Rim", "Rimshot", 0.5, 0.3, 0),
            ],
        ),
        kit(
            "Drum and bass",
            "Drum and bass, jungle and breakbeat",
            vec![
                p("Kick", "Punchy kick", 0.88, 0.0, 0),
                p("Snare", "Break snare", 0.8, 0.0, 0),
                Part("Ghost snare", drum(Snare, [3.0, 0.07, 0.4, 0.6, 0.0, 0.3]), 0.5, 0.0, 0),
                p("Hat", "House hat", 0.62, 0.12, 1),
                p("Open hat", "Open hat", 0.52, 0.12, 1),
                p("Ride", "Ride cymbal", 0.52, -0.2, 0),
                p("Crash", "Crash cymbal", 0.5, 0.0, 0),
            ],
        ),
        kit(
            "Reggaeton",
            "Dembow, dancehall and latin pop",
            vec![
                p("Kick", "Punchy kick", 0.88, 0.0, 0),
                p("Snare", "Tight clap", 0.62, 0.0, 0),
                p("Timbale", "Rimshot", 0.62, 0.15, 0),
                p("Hat", "House hat", 0.54, 0.1, 1),
                p("Shaker", "Shaker", 0.5, -0.2, 0),
                p("Conga", "Conga", 0.52, -0.3, 0),
            ],
        ),
        kit(
            "Afro",
            "Afrobeats and amapiano, with a log drum",
            vec![
                p("Kick", "House kick", 0.8, 0.0, 0),
                p("Rim", "Rimshot", 0.6, 0.1, 0),
                p("Clap", "Tight clap", 0.5, 0.0, 0),
                p("Shaker", "Shaker", 0.6, -0.2, 0),
                p("Conga", "Conga", 0.55, 0.3, 0),
                p("Hat", "House hat", 0.5, 0.15, 1),
                p("Log drum", "Log drum", 0.75, 0.0, 0),
            ],
        ),
        kit(
            "Phonk",
            "Drift phonk and Memphis, with a cowbell",
            vec![
                p("Kick", "Techno kick", 0.8, 0.0, 0),
                p("Clap", "Wide clap", 0.65, 0.0, 0),
                p("Hat", "Trap hat", 0.64, 0.1, 1),
                p("Open hat", "Open hat", 0.58, 0.1, 1),
                p("Cowbell", "Cowbell", 0.6, 0.0, 0),
                p("808", "808 distorted", 0.68, 0.0, 0),
            ],
        ),
        kit(
            "Electro 808",
            "The classic drum machine, for electro, bass and R&B",
            vec![
                p("Kick", "808 kick", 0.88, 0.0, 0),
                p("Snare", "Crisp snare", 0.62, 0.0, 0),
                p("Clap", "Wide clap", 0.6, 0.0, 0),
                p("Snap", "Finger snap", 0.6, 0.0, 0),
                p("Hat", "Trap hat", 0.52, 0.1, 1),
                p("Open hat", "Open hat", 0.46, 0.1, 1),
                p("Cowbell", "Cowbell", 0.45, -0.25, 0),
                p("Tom", "Tom", 0.6, 0.2, 0),
            ],
        ),
        kit(
            "Rock",
            "Rock, pop and synthwave",
            vec![
                p("Kick", "Punchy kick", 0.85, 0.0, 0),
                p("Snare", "Fat snare", 0.76, 0.0, 0),
                p("Hat", "House hat", 0.48, 0.2, 1),
                p("Open hat", "Open hat", 0.44, 0.2, 1),
                p("Tom", "Tom", 0.62, -0.2, 0),
                p("Ride", "Ride cymbal", 0.42, -0.25, 0),
                p("Crash", "Crash cymbal", 0.48, 0.1, 0),
            ],
        ),
    ]
}

impl Project {
    /// Adds every drum of a kit as a channel of its own. Returns the first and how many.
    pub fn add_kit(&mut self, kit: Kit) -> std::ops::Range<usize> {
        let from = self.channels.len();
        for Part(name, instrument, volume, pan, cut) in kit.parts {
            if self.channels.len() >= MAX_CHANNELS {
                break;
            }
            let i = self.add_channel(name, instrument);
            let c = &mut self.channels[i];
            (c.volume, c.pan, c.cut) = (volume, pan, cut);
            c.mono = matches!(c.instrument, Instrument::Synth(_) | Instrument::Fm(_));
        }
        from..self.channels.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine, listen};

    /// Renders one long note of a preset.
    fn hear(s: &Preset, key: u8) -> (Project, engine::Rendered) {
        let mut p = Project::empty();
        p.channels.truncate(1);
        p.patterns[0].notes.truncate(1);
        s.put_on(&mut p.channels[0]);
        p.patterns[0].notes[0] = vec![Note::new(0, BAR, key, 0.8)];
        p.sanitize();
        let r = engine::render_part(engine::Song::compile(&p, vec![None], 0), false, 48000, None, true);
        (p, r)
    }

    #[test]
    fn every_preset_sounds_and_stays_in_bounds() {
        let mut names = std::collections::HashSet::new();
        for s in all() {
            assert!(names.insert(s.name.to_lowercase()), "{} is listed twice", s.name);
            let (_, r) = hear(&s, 48);
            let top = r.master.iter().flatten().fold(0f32, |a, v| a.max(v.abs()));
            assert!(r.master.iter().flatten().all(|v| v.is_finite()), "{}", s.name);
            assert!((0.02..=1.0).contains(&top), "{}: {top}", s.name);
            let end = r.master.last().unwrap()[0].abs();
            assert!(end < 0.02, "{} does not end: {end}", s.name);
        }
    }

    /// Prints level and pitch of each preset, for balancing them by hand.
    #[test]
    #[ignore]
    fn table() {
        for s in all() {
            let (p, r) = hear(&s, 48);
            let v = listen::report(&p, &r, 48000, &[0, 96000], 0);
            println!("{:<22} {:<10} {}", s.name, s.group, v);
        }
    }
}
