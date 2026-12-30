//! Every setting of the built-in instruments and effects, with its range and what it does.
//! The knobs, automation, the AI tools and the checks on opened files all read these lists.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Range {
    pub lo: f32,
    pub hi: f32,
    /// Turns by ratio instead of by amount.
    pub log: bool,
}

pub trait Settings: Default + Clone + Serialize {
    /// A number and its range. Runs on the audio thread, so it must not allocate.
    fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)>;
    /// Moves every number into its range.
    fn tame(&mut self);
    /// Name, default, range and meaning of every setting.
    fn describe() -> Value;
}

pub fn tame(v: &mut f32, lo: f32, hi: f32) {
    *v = if v.is_finite() { v.clamp(lo, hi) } else { lo };
}

macro_rules! settings {
    (@log) => { false };
    (@log log) => { true };
    ($(#[$m:meta])* $t:ident {
        $($of:ident: $ot:ty = $od:expr, $odoc:literal;)*
        ---
        $($f:ident = $d:literal in $lo:literal, $hi:literal $($log:ident)?, $doc:literal;)*
    }) => {
        $(#[$m])*
        #[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
        #[serde(default)]
        pub struct $t {
            $(#[doc = $odoc] pub $of: $ot,)*
            $(#[doc = $doc] pub $f: f32,)*
        }
        impl Default for $t {
            fn default() -> Self {
                Self { $($of: $od,)* $($f: $d,)* }
            }
        }
        impl Settings for $t {
            fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
                match name {
                    $(stringify!($f) => Some((&mut self.$f, Range { lo: $lo, hi: $hi, log: settings!(@log $($log)?) })),)*
                    _ => None,
                }
            }
            fn tame(&mut self) {
                $(tame(&mut self.$f, $lo, $hi);)*
            }
            fn describe() -> Value {
                let d = Self::default();
                let mut m = serde_json::Map::new();
                $(m.insert(stringify!($of).into(), json!({"default": d.$of, "about": $odoc}));)*
                $(m.insert(stringify!($f).into(), json!({
                    "default": round(d.$f), "from": round($lo), "to": round($hi), "about": $doc
                }));)*
                Value::Object(m)
            }
        }
    };
}
fn round(v: f32) -> f64 {
    (v as f64 * 1e4).round() / 1e4
}

/// The settings that differ from the defaults, which is what an assistant needs to read.
pub fn changed<T: Settings>(s: &T, base: &T) -> Value {
    let (mut a, b) = (json!(s), json!(base));
    if let (Some(a), Some(b)) = (a.as_object_mut(), b.as_object()) {
        a.retain(|k, v| b.get(k) != Some(v));
    }
    a
}

macro_rules! choices {
    ($(#[$m:meta])* $t:ident { $($v:ident $label:literal),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
        pub enum $t { $($v),* }
        impl $t {
            pub const ALL: &'static [$t] = &[$($t::$v),*];
            pub fn label(self) -> &'static str {
                match self { $($t::$v => $label),* }
            }
        }
    };
}

choices!(Wave { Sine "Sine", Triangle "Triangle", Saw "Saw", Square "Square" });
choices!(Filter { Low "Low-pass", Band "Band-pass", High "High-pass", Notch "Notch" });
choices!(DrumKind {
    Kick "Kick", Snare "Snare", Clap "Clap", Hat "Hat", OpenHat "Open hat", Ride "Ride", Crash "Crash", Tom "Tom",
    Conga "Conga", Rim "Rim", Snap "Snap", Cowbell "Cowbell", Shaker "Shaker", Vinyl "Vinyl noise",
});
choices!(
    /// The built-in effects of a mixer insert.
    FxKind {
        Filter "Filter", Crush "Crush", Drive "Drive", Eq "EQ", Comp "Compressor", Chorus "Chorus", Phaser "Phaser",
        Tremolo "Tremolo", Delay "Delay", Reverb "Reverb", Width "Width", Duck "Duck",
    }
);

settings!(Synth {
    wave_a: Wave = Wave::Saw, "First oscillator: Sine, Triangle, Saw or Square";
    wave_b: Wave = Wave::Saw, "Second oscillator: Sine, Triangle, Saw or Square";
    filter: Filter = Filter::Low, "Low, Band, High or Notch";
    steep: bool = false, "Filter twice as steeply, 24 dB per octave";
    lfo_wave: Wave = Wave::Sine, "Shape of the slow wobble: Sine, Triangle, Saw or Square";
    lfo_sync: bool = false, "Time the wobble by lfo_steps, in step with the song, instead of lfo_rate";
    ---
    mix = 0.5 in 0.0, 1.0, "Balance of the oscillators: 0 only the first, 1 only the second";
    semi_b = 0.0 in -24.0, 24.0, "Pitch of the second oscillator against the first, in semitones";
    detune = 9.0 in 0.0, 100.0, "How far the two oscillators are out of tune, in cents";
    noise = 0.0 in 0.0, 1.0, "White noise";
    attack = 0.004 in 0.001, 4.0 log, "Fade-in, in seconds";
    decay = 0.25 in 0.01, 4.0 log, "Time to fall to the sustain level, in seconds";
    sustain = 0.6 in 0.0, 1.0, "Level while the note is held";
    release = 0.15 in 0.005, 6.0 log, "Fade-out after the note, in seconds";
    cutoff = 2500.0 in 30.0, 18000.0 log, "Filter frequency in Hz";
    resonance = 0.2 in 0.0, 1.0, "Emphasis at the filter frequency";
    env_amount = 1.5 in 0.0, 6.0, "How far the filter opens at the start of a note, in octaves";
    env_decay = 0.25 in 0.01, 4.0 log, "How fast the filter closes again, in seconds";
    unison = 1.0 in 1.0, 8.0, "Copies of each oscillator, for a wide, thick sound. 7 is a supersaw";
    spread = 18.0 in 0.0, 100.0, "How far the unison copies are out of tune, in cents";
    width = 0.7 in 0.0, 1.0, "How far the unison copies spread left and right";
    sub = 0.0 in 0.0, 1.0, "Sine wave one octave down";
    pulse = 0.5 in 0.05, 0.95, "Width of the square wave. 0.5 is even, further out is thinner";
    key_track = 0.0 in 0.0, 1.0, "How much the filter follows the note";
    vel_cutoff = 0.0 in 0.0, 4.0, "How much softer notes close the filter, in octaves";
    drive = 0.0 in 0.0, 1.0, "Saturation inside the voice. Makes a sine bass audible on small speakers";
    pitch_amount = 0.0 in -48.0, 48.0, "Semitones above the note where it starts, sliding down to it. For punch and zaps";
    pitch_decay = 0.06 in 0.005, 4.0 log, "How fast that slide is, in seconds";
    lfo_rate = 5.0 in 0.05, 30.0 log, "Speed of the wobble in Hz";
    lfo_steps = 4.0 in 0.5, 64.0 log, "Length of one wobble in steps, when lfo_sync is on";
    lfo_pitch = 0.0 in 0.0, 12.0, "Wobble of the pitch, in semitones. 0.2 is gentle vibrato";
    lfo_cutoff = 0.0 in 0.0, 5.0, "Wobble of the filter, in octaves. 2 to 4 with lfo_sync is a wobble bass";
    lfo_volume = 0.0 in 0.0, 1.0, "Wobble of the volume";
});

settings!(
    /// Frequency modulation: one sine bends another, for bells, electric pianos and metallic basses.
    Fm {
        stack: bool = false, "Let B bend A, which bends the sound. Otherwise A and B both bend the sound directly";
        ---
        ratio_a = 1.0 in 0.25, 16.0, "Pitch of modulator A as a multiple of the note. Whole numbers sound tuned, others like bells";
        amount_a = 1.5 in 0.0, 12.0, "How strongly A bends the sound: more is brighter";
        decay_a = 0.5 in 0.01, 8.0 log, "How fast A fades, in seconds";
        sustain_a = 0.2 in 0.0, 1.0, "What is left of A while the note is held";
        ratio_b = 14.0 in 0.25, 16.0, "Pitch of modulator B as a multiple of the note";
        amount_b = 0.0 in 0.0, 12.0, "How strongly B bends the sound";
        decay_b = 0.08 in 0.01, 8.0 log, "How fast B fades, in seconds";
        sustain_b = 0.0 in 0.0, 1.0, "What is left of B while the note is held";
        feedback = 0.0 in 0.0, 1.0, "B bends itself, towards a saw wave and then noise";
        velocity = 0.6 in 0.0, 1.0, "How much softer notes are also duller";
        attack = 0.002 in 0.001, 4.0 log, "Fade-in, in seconds";
        decay = 1.2 in 0.01, 10.0 log, "Time to fall to the sustain level, in seconds";
        sustain = 0.0 in 0.0, 1.0, "Level while the note is held";
        release = 0.25 in 0.005, 6.0 log, "Fade-out after the note, in seconds";
        detune = 0.0 in 0.0, 50.0, "A second copy out of tune by this many cents, one on each side";
        lfo_rate = 5.0 in 0.05, 30.0 log, "Speed of the wobble in Hz";
        lfo_pitch = 0.0 in 0.0, 2.0, "Vibrato in semitones";
        lfo_volume = 0.0 in 0.0, 1.0, "Tremolo, swinging left and right when detune is used";
    }
);

settings!(
    /// A plucked string: guitars, harps, basses, kotos.
    Pluck {
        ---
        decay = 2.5 in 0.05, 12.0 log, "How long the string rings, in seconds";
        bright = 0.5 in 0.0, 1.0, "From soft nylon to bright steel";
        position = 0.2 in 0.02, 0.5, "Where it is plucked. Near 0 is thin and nasal, 0.5 is hollow";
        release = 0.12 in 0.005, 4.0 log, "How fast it is muted after the note, in seconds";
        body = 0.3 in 0.0, 1.0, "Resonance of a wooden body";
        drive = 0.0 in 0.0, 1.0, "Amplifier distortion";
        noise = 0.0 in 0.0, 1.0, "Sound of the pick or finger";
    }
);

settings!(Drum {
    kind: DrumKind = DrumKind::Kick, "Kick, Snare, Clap, Hat, OpenHat, Ride, Crash, Tom, Conga, Rim, Snap, Cowbell, Shaker or Vinyl";
    ---
    tune = 0.0 in -24.0, 24.0, "Pitch in semitones. Notes above or below C5 change it too";
    decay = 0.35 in 0.01, 3.0 log, "How long it rings, in seconds";
    tone = 0.5 in 0.0, 1.0, "From dull to bright";
    punch = 0.5 in 0.0, 1.0, "Kick, snare and toms: how far the pitch drops at the start. 0 is a round 808, 1 a hard techno kick";
    metal = 0.0 in 0.0, 1.0, "Hats and cymbals: from noise to the ringing metal of an 808";
    drive = 0.0 in 0.0, 1.0, "Distortion, for hard and lo-fi drums";
});

impl Drum {
    pub fn new(kind: DrumKind) -> Self {
        use DrumKind::*;
        let (decay, metal) = match kind {
            Kick => (0.35, 0.0),
            Snare => (0.18, 0.0),
            Clap => (0.2, 0.0),
            Hat => (0.05, 0.0),
            OpenHat => (0.35, 0.4),
            Ride => (0.9, 0.8),
            Crash => (1.4, 0.4),
            Tom => (0.3, 0.0),
            Conga => (0.18, 0.0),
            Rim => (0.03, 0.0),
            Snap => (0.12, 0.0),
            Cowbell => (0.25, 0.0),
            Shaker => (0.06, 0.0),
            Vinyl => (1.0, 0.0),
        };
        Self { kind, decay, metal, ..Default::default() }
    }
}

settings!(Sampler {
    path: String = String::new(), "The sound file";
    root: u8 = 60, "The key that plays the file at its own pitch. With slices, the key of the first slice";
    one_shot: bool = true, "Play to the end even if the note is shorter";
    looped: bool = false, "Repeat the part between start and end while the note is held. Needs one_shot off";
    reverse: bool = false, "Play backwards";
    slices: Vec<f32> = vec![], "Where the file is cut, in seconds. Each key from root upwards plays one slice at its own pitch";
    ---
    attack = 0.0 in 0.0, 2.0, "Fade-in, in seconds";
    release = 0.05 in 0.001, 4.0 log, "Fade-out after the note, in seconds";
    start = 0.0 in 0.0, 1.0, "Where to start, as a part of the file";
    end = 1.0 in 0.0, 1.0, "Where to stop, as a part of the file";
    tune = 0.0 in -24.0, 24.0, "Pitch in semitones, which also changes the speed";
});

settings!(Fx {
    order: Vec<FxKind> = FxKind::ALL.to_vec(), "The order the effects run in";
    filter_on: bool = false, "Switch for the filter";
    filter: Filter = Filter::Low, "Low, Band, High or Notch";
    filter_steep: bool = false, "24 dB per octave instead of 12";
    crush_on: bool = false, "Switch for the bit crusher";
    drive_on: bool = false, "Switch for distortion";
    drive_hard: bool = false, "Clip sharply instead of saturating softly";
    eq_on: bool = false, "Switch for the EQ";
    comp_on: bool = false, "Switch for the compressor";
    chorus_on: bool = false, "Switch for the chorus";
    phaser_on: bool = false, "Switch for the phaser";
    trem_on: bool = false, "Switch for tremolo or auto-pan";
    trem_pan: bool = false, "Swing between left and right instead of loud and quiet";
    trem_hard: bool = false, "Jump between the two, like a gate";
    delay_on: bool = false, "Switch for the echo";
    reverb_on: bool = false, "Switch for the reverb";
    width_on: bool = false, "Switch for stereo width";
    duck_on: bool = false, "Switch for ducking, also called sidechain: another insert, such as the kick, pushes this one down";
    duck_from: usize = 1, "The insert that does the pushing. It works even while that insert is muted";
    ---
    filter_freq = 1000.0 in 20.0, 18000.0 log, "Filter frequency in Hz";
    filter_res = 0.2 in 0.0, 1.0, "Emphasis at the filter frequency";
    crush_bits = 8.0 in 1.0, 16.0, "Bits per sample: fewer is rougher";
    crush_rate = 1.0 in 1.0, 40.0 log, "Samples to hold: more is duller and more metallic";
    drive = 6.0 in 0.0, 36.0, "Distortion in dB";
    drive_mix = 1.0 in 0.0, 1.0, "How much of the distorted sound to use";
    low = 0.0 in -18.0, 18.0, "Bass in dB, below about 150 Hz";
    mid = 0.0 in -18.0, 18.0, "Middle in dB";
    mid_freq = 1000.0 in 100.0, 10000.0 log, "Where the middle band sits, in Hz";
    high = 0.0 in -18.0, 18.0, "Treble in dB, above about 5 kHz";
    threshold = -18.0 in -60.0, 0.0, "Level in dB above which the compressor works";
    ratio = 4.0 in 1.0, 20.0 log, "How strongly it holds the level down";
    makeup = 0.0 in 0.0, 24.0, "Gain in dB after the compressor";
    comp_attack = 0.005 in 0.0002, 0.2 log, "How fast the compressor reacts, in seconds. Slower lets hits through. 0.0005 or less acts at once, to hold back peaks";
    comp_release = 0.12 in 0.01, 2.0 log, "How fast it lets go, in seconds";
    chorus_rate = 0.8 in 0.05, 8.0 log, "Speed of the chorus in Hz";
    chorus_depth = 0.5 in 0.0, 1.0, "How far it bends the pitch";
    chorus_mix = 0.5 in 0.0, 1.0, "How much chorus to mix in";
    phaser_rate = 0.3 in 0.02, 8.0 log, "Speed of the phaser in Hz";
    phaser_feedback = 0.5 in 0.0, 0.95, "Sharpness of the phaser";
    phaser_mix = 0.5 in 0.0, 1.0, "How much phaser to mix in";
    trem_steps = 2.0 in 0.25, 64.0 log, "Length of one swing in steps";
    trem_depth = 0.5 in 0.0, 1.0, "How deep it swings";
    delay_steps = 3.0 in 1.0, 16.0, "Time between echoes in steps";
    feedback = 0.35 in 0.0, 0.95, "How much of each echo repeats";
    delay_mix = 0.25 in 0.0, 1.0, "Level of the echoes";
    delay_tone = 1.0 in 0.0, 1.0, "Echoes get duller each time below 1";
    size = 0.6 in 0.0, 1.0, "Length of the reverb";
    damp = 0.4 in 0.0, 1.0, "How fast the reverb loses its treble";
    reverb_mix = 0.25 in 0.0, 1.0, "How much reverb to mix in. Use 1 on an insert that only receives sends";
    predelay = 0.0 in 0.0, 0.2, "Seconds before the reverb starts, to keep the sound itself clear";
    reverb_low_cut = 20.0 in 20.0, 1000.0 log, "Keeps bass below this frequency out of the reverb, in Hz";
    width = 1.0 in 0.0, 2.0, "0 is mono, 1 unchanged, 2 very wide";
    duck = 0.7 in 0.0, 1.0, "How far ducking pushes this insert down. 1 is silence";
    duck_release = 0.15 in 0.02, 1.0 log, "How long it takes to come back, in seconds";
});

impl Fx {
    pub fn on(&mut self, k: FxKind) -> &mut bool {
        match k {
            FxKind::Filter => &mut self.filter_on,
            FxKind::Crush => &mut self.crush_on,
            FxKind::Drive => &mut self.drive_on,
            FxKind::Eq => &mut self.eq_on,
            FxKind::Comp => &mut self.comp_on,
            FxKind::Chorus => &mut self.chorus_on,
            FxKind::Phaser => &mut self.phaser_on,
            FxKind::Tremolo => &mut self.trem_on,
            FxKind::Delay => &mut self.delay_on,
            FxKind::Reverb => &mut self.reverb_on,
            FxKind::Width => &mut self.width_on,
            FxKind::Duck => &mut self.duck_on,
        }
    }
    /// Every effect exactly once, keeping the order given.
    pub fn fix_order(&mut self) {
        let mut seen = vec![];
        self.order.retain(|k| !seen.contains(k) && (seen.push(*k), true).1);
        self.order.extend(FxKind::ALL.iter().filter(|k| !seen.contains(k)));
    }
}
