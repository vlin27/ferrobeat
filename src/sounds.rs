//! Every setting of the built-in instruments and effects, with its range and what it does.
//! The knobs, automation, the AI tools and the checks on opened files all read these lists.

use crate::measured::{Body, Breath};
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
    /// Whether this name alone says that it is one of these settings.
    fn has(name: &str) -> bool {
        Self::describe().get(name).is_some()
    }
    /// What differs from a new one, by the names an assistant uses.
    fn differs(&self) -> Value {
        changed(self, &Self::default())
    }
    /// Changes settings by name. Only for those whose names reach into parts, such as `curve1.freq`.
    fn turn(&mut self, _patch: &serde_json::Map<String, Value>) -> Option<Result<(), String>> {
        None
    }
}
impl<T: Settings> Settings for Box<T> {
    fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        (**self).knob(name)
    }
    fn tame(&mut self) {
        (**self).tame();
    }
    fn describe() -> Value {
        T::describe()
    }
    fn has(name: &str) -> bool {
        T::has(name)
    }
    fn differs(&self) -> Value {
        (**self).differs()
    }
    fn turn(&mut self, patch: &serde_json::Map<String, Value>) -> Option<Result<(), String>> {
        (**self).turn(patch)
    }
}

/// The numbers of a list of settings by their place in it, for links that turn them many times a second.
pub trait Numbered {
    const NAMES: &'static [&'static str];
    fn nth(&mut self, i: usize) -> Option<(&mut f32, Range)>;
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
        impl crate::sounds::Numbered for $t {
            const NAMES: &'static [&'static str] = &[$(stringify!($f)),*];
            #[allow(unused_assignments, unused_mut, unused_variables)]
            fn nth(&mut self, i: usize) -> Option<(&mut f32, Range)> {
                let mut n = 0;
                $(
                    if n == i {
                        return Some((&mut self.$f, Range { lo: $lo, hi: $hi, log: settings!(@log $($log)?) }));
                    }
                    n += 1;
                )*
                None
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
                    "default": crate::sounds::round(d.$f), "from": crate::sounds::round($lo), "to": crate::sounds::round($hi), "about": $doc
                }));)*
                Value::Object(m)
            }
        }
    };
}
pub(crate) use settings;
pub(crate) fn round(v: f32) -> f64 {
    (v as f64 * 1e4).round() / 1e4
}

/// The settings that differ from the defaults, which is what an assistant needs to read.
pub fn changed<T: Settings>(s: &T, base: &T) -> Value {
    let (mut a, b) = (json!(s), json!(base));
    if let (Some(a), Some(b)) = (a.as_object_mut(), b.as_object()) {
        a.retain(|k, v| b.get(k) != Some(v));
    }
    short(a)
}
/// Writes 0.1 as 0.1, and not as the 0.10000000149011612 that it is for the computer.
pub(crate) fn short(mut v: Value) -> Value {
    match &mut v {
        Value::Number(n) if n.is_f64() => {
            let near = n.as_f64().and_then(|x| (x as f32).to_string().parse::<f64>().ok());
            if let Some(x) = near.and_then(serde_json::Number::from_f64) {
                *n = x;
            }
        }
        Value::Array(l) => l.iter_mut().for_each(|x| *x = short(x.take())),
        Value::Object(m) => m.values_mut().for_each(|x| *x = short(x.take())),
        _ => {}
    }
    v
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

pub(crate) use choices;

choices!(Wave { Sine "Sine", Triangle "Triangle", Saw "Saw", Square "Square" });
choices!(Filter { Low "Low-pass", Band "Band-pass", High "High-pass", Notch "Notch" });
choices!(DrumKind {
    Kick "Kick", Snare "Snare", Clap "Clap", Hat "Hat", OpenHat "Open hat", Ride "Ride", Crash "Crash", Tom "Tom",
    Conga "Conga", Rim "Rim", Snap "Snap", Cowbell "Cowbell", Shaker "Shaker", Vinyl "Vinyl noise",
});
choices!(
    /// What one band of the full EQ does.
    Band {
        Off "Off", LowCut "Low cut", LowShelf "Low shelf", Bell "Bell", Notch "Notch", HighShelf "High shelf",
        HighCut "High cut",
    }
);

settings!(Synth {
    wave_a: Wave = Wave::Saw, "First oscillator: Sine, Triangle, Saw or Square";
    wave_b: Wave = Wave::Saw, "Second oscillator: Sine, Triangle, Saw or Square";
    filter: Filter = Filter::Low, "Low, Band, High or Notch";
    steep: bool = false, "Filter twice as steeply, 24 dB per octave";
    lfo_wave: Wave = Wave::Sine, "Motion of the slow wobble: Sine, Triangle, Saw or Square";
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

settings!(
    /// Real things that are hit or plucked: pianos, guitars, basses, mallets, bells, drums. Played from measurements.
    #[derive(Copy)]
    Struck {
        body: Body = Body::new("grand").unwrap(), "What is hit or plucked. get_sounds lists them all";
        let_ring: bool = false, "Ring on after the note ends, as drums and bells do";
        ---
        tone = 0.5 in 0.0, 1.0, "From dull to bright. 0.5 is the real instrument";
        ring = 1.0 in 0.05, 6.0 log, "How long it rings. 1 is the real instrument, 2 twice as long";
        damping = 0.0 in 0.0, 1.0, "Takes the ring out of the high overtones first, like a hand or felt on the strings";
        knock = 1.0 in 0.0, 4.0, "Noise of the hammer, pick, stick or finger. 1 is the real instrument";
        position = 0.0 in 0.0, 0.5, "Where it is hit or plucked: near 0 is thin, 0.5 hollow. Exactly 0 is where the real one is";
        velocity = 0.7 in 0.0, 1.0, "How much softer notes are also duller";
        attack = 0.0 in 0.0, 1.0, "Extra fade-in, in seconds, which hides the hit";
        release = 0.18 in 0.01, 6.0 log, "How fast it stops after the note, in seconds";
        tune = 0.0 in -24.0, 24.0, "Pitch in semitones";
        detune = 0.0 in 0.0, 50.0, "Two strings for every note, out of tune by this many cents";
        octave = 0.0 in 0.0, 1.0, "A second string one octave higher, as on a 12-string guitar";
        stretch = 0.0 in -0.3, 0.3, "Moves the overtones apart or together: towards bells and gongs";
        width = 0.5 in 0.0, 1.0, "How far the sound spreads left and right";
        human = 0.3 in 0.0, 1.0, "How much each hit differs a little from the last";
        drive = 0.0 in 0.0, 1.0, "Amplifier distortion";
        amp = 0.0 in 0.0, 1.0, "Sound through a guitar amplifier's speaker, which takes off the harsh top";
        wah = 0.0 in 0.0, 1.0, "A filter that opens with every note, as in funk";
        vibrato = 0.0 in 0.0, 100.0, "Bends the pitch up and down by this many cents";
        vib_rate = 5.0 in 0.5, 12.0, "Speed of the vibrato in Hz";
        trem_depth = 0.0 in 0.0, 1.0, "Swings the sound left and right, as on electric pianos and vibraphones";
        trem_rate = 5.0 in 0.5, 12.0, "Speed of that swing in Hz";
        bend = 0.0 in -24.0, 24.0, "Semitones above the note where it starts, sliding to it. For drums, tabla and sitar";
        bend_time = 0.05 in 0.005, 1.0 log, "How long that slide takes, in seconds";
        roll = 0.0 in 0.0, 30.0, "Hits again this many times a second while the note is held: drum rolls, mandolin tremolo. 0 is off";
        level = 1.0 in 0.0, 8.0, "Volume. Each preset sets it so that all are about equally loud";
    }
);

settings!(
    /// Real things that are bowed, blown or sung: strings, brass, woodwind, pipes, choirs. Played from measurements.
    #[derive(Copy)]
    Held {
        body: Breath = Breath::new("violins").unwrap(), "What is bowed, blown or sung. get_sounds lists them all";
        ---
        dynamics = 0.5 in 0.0, 1.0, "How hard it is played, on top of the velocity: soft and round to loud and bright. For choirs, from oo to ah. Automate it for swells";
        attack = 1.0 in 0.1, 20.0 log, "How slowly the note starts. 1 is the real instrument, 4 four times as slow";
        accent = 0.0 in 0.0, 1.0, "Starts louder and then settles, for short and marked notes";
        swell = 0.0 in 0.0, 8.0, "Seconds to grow from soft to loud while the note is held";
        release = 0.2 in 0.02, 6.0 log, "Fade-out after the note, in seconds";
        tone = 0.5 in 0.0, 1.0, "From dull to bright. 0.5 is the real instrument";
        breath = 1.0 in 0.0, 6.0, "Noise of the breath or the bow. 1 is the real instrument";
        chiff = 1.0 in 0.0, 6.0, "Extra noise at the start of each note";
        vibrato = 12.0 in 0.0, 100.0, "How far the pitch wavers, in cents";
        vib_rate = 5.4 in 0.5, 10.0, "Speed of the vibrato in Hz";
        vib_delay = 0.35 in 0.0, 3.0, "Seconds until the vibrato comes in";
        players = 1.0 in 1.0, 12.0, "How many play together. 1 is a soloist, 8 a section";
        spread = 9.0 in 0.0, 40.0, "How far the players are out of tune with each other, in cents";
        width = 0.7 in 0.0, 1.0, "How far the players sit left and right";
        human = 0.4 in 0.0, 1.0, "How unsteady the pitch and loudness are";
        scoop = 0.0 in -12.0, 12.0, "Semitones below the note where it starts, sliding up to it. Less than 0 slides down";
        scoop_time = 0.08 in 0.01, 1.0 log, "How long that slide takes, in seconds";
        tremolo = 0.0 in 0.0, 1.0, "Quick back and forth of the bow, or flutter of the tongue";
        trem_rate = 11.0 in 1.0, 30.0, "Speed of that in Hz";
        growl = 0.0 in 0.0, 1.0, "Roughness, as when a saxophone player hums along";
        octave = 0.0 in 0.0, 1.0, "The same an octave lower, mixed in";
        tune = 0.0 in -24.0, 24.0, "Pitch in semitones";
        drive = 0.0 in 0.0, 1.0, "Distortion";
        level = 1.0 in 0.0, 8.0, "Volume. Each preset sets it so that all are about equally loud";
    }
);

settings!(
    /// An organ with tone wheels and a turning speaker.
    #[derive(Copy)]
    Organ {
        fast: bool = false, "The speaker turns fast instead of slow";
        third: bool = true, "The percussion plays the third harmonic instead of the second";
        ---
        bar_16 = 8.0 in 0.0, 8.0, "Drawbar 16': one octave below the note";
        bar_5 = 8.0 in 0.0, 8.0, "Drawbar 5 1/3': a fifth above";
        bar_8 = 8.0 in 0.0, 8.0, "Drawbar 8': the note itself";
        bar_4 = 0.0 in 0.0, 8.0, "Drawbar 4': one octave above";
        bar_2_23 = 0.0 in 0.0, 8.0, "Drawbar 2 2/3': an octave and a fifth above";
        bar_2 = 0.0 in 0.0, 8.0, "Drawbar 2': two octaves above";
        bar_1_35 = 0.0 in 0.0, 8.0, "Drawbar 1 3/5': two octaves and a third above";
        bar_1_13 = 0.0 in 0.0, 8.0, "Drawbar 1 1/3': two octaves and a fifth above";
        bar_1 = 0.0 in 0.0, 8.0, "Drawbar 1': three octaves above";
        percussion = 0.0 in 0.0, 1.0, "A short ping at the start of each note";
        perc_decay = 0.35 in 0.05, 2.0 log, "How long the ping lasts, in seconds";
        click = 0.3 in 0.0, 1.0, "Click of the keys";
        rotor = 0.6 in 0.0, 1.0, "How much the turning speaker is heard";
        slow_rate = 0.8 in 0.1, 3.0, "Turns per second when slow";
        fast_rate = 6.6 in 3.0, 10.0, "Turns per second when fast";
        vibrato = 0.0 in 0.0, 1.0, "The organ's own vibrato and chorus";
        attack = 0.005 in 0.001, 1.0 log, "Fade-in, in seconds";
        release = 0.04 in 0.005, 2.0 log, "Fade-out, in seconds";
        tone = 0.7 in 0.0, 1.0, "From dull to bright";
        drive = 0.15 in 0.0, 1.0, "Growl of the overdriven amplifier";
        level = 1.0 in 0.0, 8.0, "Volume. Each preset sets it so that all are about equally loud";
    }
);
impl Organ {
    pub fn bars(&self) -> [f32; 9] {
        [
            self.bar_16,
            self.bar_5,
            self.bar_8,
            self.bar_4,
            self.bar_2_23,
            self.bar_2,
            self.bar_1_35,
            self.bar_1_13,
            self.bar_1,
        ]
    }
}

settings!(Sampler {
    path: String = String::new(), "The sound file";
    root: u8 = 60, "The key that plays the file at its own pitch. With slices, the key of the first slice";
    one_shot: bool = true, "Play to the end even if the note is shorter";
    looped: bool = false, "Repeat the part between start and end while the note is held. Needs one_shot off";
    reverse: bool = false, "Play backwards";
    slices: Vec<f32> = vec![], "Where the file is cut, in seconds. Each key from root upwards plays one slice at its own pitch";
    pads: Vec<Pad> = vec![], "What single slices have for themselves, in the order of the slices. set_slice changes them";
    filter_on: bool = false, "Switch for the filter";
    filter: Filter = Filter::Low, "Low, Band, High or Notch";
    steep: bool = false, "Filter twice as steeply, 24 dB per octave";
    vol_lfo_wave: Wave = Wave::Sine, "Motion of the volume wobble: Sine, Triangle, Saw or Square";
    pan_lfo_wave: Wave = Wave::Sine, "Motion of the panning wobble";
    cut_lfo_wave: Wave = Wave::Sine, "Motion of the filter wobble";
    pitch_lfo_wave: Wave = Wave::Sine, "Motion of the pitch wobble";
    lfo_sync: bool = false, "Count the wobbles' rates in steps per turn, in step with the song, instead of Hz";
    ---
    start = 0.0 in 0.0, 1.0, "Where to start, as a part of the file";
    end = 1.0 in 0.0, 1.0, "Where to stop, as a part of the file";
    loop_from = 0.0 in 0.0, 1.0, "Where the loop goes back to, as a part of the file. At or before start, the whole part repeats";
    loop_fade = 0.01 in 0.0, 2.0, "Seconds over which the end of the loop blends into its beginning. Longer hides the seam of a held sound";
    level = 1.0 in 0.0, 10.0, "Multiplies the loudness of the recording";
    file_bpm = 0.0 in 0.0, 400.0, "The recording's own tempo, to stretch it to the song's without changing its pitch. 0 leaves its speed alone. Cannot be automated";
    shift = 0.0 in -24.0, 24.0, "Pitch in semitones without changing the speed. Cannot be automated";
    tune = 0.0 in -24.0, 24.0, "Pitch in semitones, which also changes the speed";
    cutoff = 2500.0 in 30.0, 18000.0 log, "Filter frequency in Hz";
    resonance = 0.2 in 0.0, 1.0, "Emphasis at the filter frequency";
    key_track = 0.0 in 0.0, 1.0, "How much the filter follows the note";
    vel_cutoff = 0.0 in 0.0, 4.0, "How much softer notes close the filter, in octaves";
    delay = 0.0 in 0.0, 4.0, "Silence before the sound begins, in seconds";
    attack = 0.0 in 0.0, 4.0, "Fade-in, in seconds";
    hold = 0.0 in 0.0, 4.0, "Time at full volume after the fade-in, in seconds";
    decay = 0.3 in 0.01, 8.0 log, "Time to fall to the sustain level, in seconds";
    sustain = 1.0 in 0.0, 1.0, "Level while the note is held. 1 leaves the recording as it is";
    release = 0.05 in 0.001, 4.0 log, "Fade-out after the note, in seconds";
    vol_lfo = 0.0 in 0.0, 1.0, "Wobble of the volume";
    vol_lfo_rate = 5.0 in 0.05, 64.0 log, "Its speed in Hz, or its length in steps with lfo_sync";
    vol_lfo_rise = 0.0 in 0.0, 4.0, "Seconds until the wobble is at full strength";
    pan_env = 0.0 in -1.0, 1.0, "How far the envelope moves the sound to the right at its peak, or to the left below 0";
    pan_delay = 0.0 in 0.0, 4.0, "Seconds before the panning envelope begins";
    pan_attack = 0.0 in 0.0, 4.0, "Time to its peak, in seconds. 0 starts at the peak";
    pan_hold = 0.0 in 0.0, 4.0, "Time at the peak, in seconds";
    pan_decay = 0.3 in 0.01, 8.0 log, "Time to fall to its sustain level, in seconds";
    pan_sustain = 0.0 in 0.0, 1.0, "What is left of it while the note is held";
    pan_release = 0.2 in 0.001, 4.0 log, "Time to fall to nothing after the note, in seconds";
    pan_lfo = 0.0 in 0.0, 1.0, "Wobble of the panning";
    pan_lfo_rate = 5.0 in 0.05, 64.0 log, "Its speed in Hz, or its length in steps with lfo_sync";
    pan_lfo_rise = 0.0 in 0.0, 4.0, "Seconds until the wobble is at full strength";
    cut_env = 0.0 in -8.0, 8.0, "How far the envelope opens the filter at its peak, in octaves. Below 0 it closes it";
    cut_delay = 0.0 in 0.0, 4.0, "Seconds before the filter envelope begins";
    cut_attack = 0.0 in 0.0, 4.0, "Time to its peak, in seconds. 0 starts at the peak";
    cut_hold = 0.0 in 0.0, 4.0, "Time at the peak, in seconds";
    cut_decay = 0.3 in 0.01, 8.0 log, "Time to fall to its sustain level, in seconds";
    cut_sustain = 0.0 in 0.0, 1.0, "What is left of it while the note is held";
    cut_release = 0.2 in 0.001, 4.0 log, "Time to fall to nothing after the note, in seconds";
    cut_lfo = 0.0 in 0.0, 5.0, "Wobble of the filter, in octaves";
    cut_lfo_rate = 5.0 in 0.05, 64.0 log, "Its speed in Hz, or its length in steps with lfo_sync";
    cut_lfo_rise = 0.0 in 0.0, 4.0, "Seconds until the wobble is at full strength";
    pitch_env = 0.0 in -48.0, 48.0, "How far the envelope bends the pitch at its peak, in semitones";
    pitch_delay = 0.0 in 0.0, 4.0, "Seconds before the pitch envelope begins";
    pitch_attack = 0.0 in 0.0, 4.0, "Time to its peak, in seconds. 0 starts at the peak";
    pitch_hold = 0.0 in 0.0, 4.0, "Time at the peak, in seconds";
    pitch_decay = 0.3 in 0.01, 8.0 log, "Time to fall to its sustain level, in seconds";
    pitch_sustain = 0.0 in 0.0, 1.0, "What is left of it while the note is held";
    pitch_release = 0.2 in 0.001, 4.0 log, "Time to fall to nothing after the note, in seconds";
    pitch_lfo = 0.0 in 0.0, 12.0, "Wobble of the pitch, in semitones";
    pitch_lfo_rate = 5.0 in 0.05, 64.0 log, "Its speed in Hz, or its length in steps with lfo_sync";
    pitch_lfo_rise = 0.0 in 0.0, 4.0, "Seconds until the wobble is at full strength";
});

/// The built-in effects: their settings, name and switch in older songs. The order here is the one they
/// run in when nobody chose another. No two effects share the name of a setting, so a name alone says
/// which effect it belongs to.
macro_rules! effects {
    ($($k:ident($t:ident) $label:literal $on:literal $about:literal;)*) => {
        choices!(FxKind { $($k $label),* });
        #[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
        pub enum Effect { $($k($t)),* }
        impl Effect {
            pub fn new(k: FxKind) -> Effect {
                match k { $(FxKind::$k => Effect::$k($t::default())),* }
            }
            pub fn kind(&self) -> FxKind {
                match self { $(Effect::$k(_) => FxKind::$k),* }
            }
            /// Runs on the audio thread, so it must not allocate.
            pub fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
                match self { $(Effect::$k(x) => x.knob(name)),* }
            }
            pub fn tame(&mut self) {
                match self { $(Effect::$k(x) => x.tame()),* }
            }
            pub fn changed(&self) -> Value {
                match self { $(Effect::$k(x) => x.differs()),* }
            }
            /// Changes settings by name, for the large effects.
            pub fn turn(&mut self, patch: &serde_json::Map<String, Value>) -> Result<(), String> {
                match self { $(Effect::$k(x) => x.turn(patch)),* }.unwrap_or_else(|| Err("This effect has no parts.".into()))
            }
            /// Changes the settings the function is given.
            pub fn edit<E>(&mut self, f: impl Edit<E>) -> Result<(), E> {
                match self { $(Effect::$k(x) => f.edit(x)),* }
            }
            /// Reads the settings from an older song, where all effects shared one list.
            pub fn old(k: FxKind, v: &Value) -> Option<Effect> {
                match k { $(FxKind::$k => serde_json::from_value(v.clone()).ok().map(Effect::$k)),* }
            }
        }
        impl FxKind {
            /// The name of its switch in a flat list of settings.
            pub fn switch(self) -> &'static str {
                match self { $(FxKind::$k => $on),* }
            }
            pub fn about(self) -> &'static str {
                match self { $(FxKind::$k => $about),* }
            }
            pub fn describe(self) -> Value {
                match self { $(FxKind::$k => $t::describe()),* }
            }
            fn has(self, name: &str) -> bool {
                match self { $(FxKind::$k => $t::has(name)),* }
            }
        }
    };
}
/// Something to do to the settings of an effect, whichever effect it is.
pub trait Edit<E> {
    fn edit<T: Settings + serde::de::DeserializeOwned>(self, settings: &mut T) -> Result<(), E>;
}

/// The large effects have tabs, and many more settings. They sit in a box so that the others stay small.
pub type EqFilterFx = Box<crate::eqfilter::EqFilter>;
pub type LoudnessFx = Box<crate::loudness::Loudness>;
pub type DistortionFx = Box<crate::distortion::Distortion>;
pub type MovementFx = Box<crate::movement::Movement>;
pub type StereoFx = Box<crate::stereo::Stereo>;
pub type VoiceFx = Box<crate::voice::Voice>;
pub type EchoRoomFx = Box<crate::echoroom::EchoRoom>;
impl FxKind {
    pub fn large(self) -> bool {
        matches!(self, FxKind::Loudness | FxKind::EqFilter | FxKind::EchoRoom | FxKind::Distortion | FxKind::Movement | FxKind::Stereo | FxKind::Voice)
    }
}

impl Effect {
    /// Switches off what makes the sound late, for inside an instrument, where nothing evens that out.
    pub fn be_quick(&mut self) {
        if let Effect::EqFilter(x) = self {
            (x.sound.whole.linear, x.sound.whole.fine) = (false, false);
        }
        if let Effect::Distortion(x) = self {
            x.sound.whole.quality = crate::distortion::Quality::Plain;
        }
        if let Effect::Loudness(x) = self {
            x.be_quick();
        }
        if let Effect::Voice(x) = self {
            x.sound.whole.lowest = crate::voice::Lowest::High;
        }
        if let Effect::Pitch(x) = self {
            x.shifter_way = ShiftWay::Sharp;
        }
    }
    /// The other insert it listens to, if any.
    pub fn key(&self) -> Option<usize> {
        match self {
            Effect::Duck(d) => Some(d.duck_from),
            Effect::Loudness(x) => x.key(),
            Effect::Voice(v) if v.sound.robot.on && v.sound.robot.carrier == crate::voice::Carrier::Track => Some(v.track),
            _ => None,
        }
    }
    /// Works out what the audio thread has no time for.
    pub fn ready(&mut self, rate: f32) {
        if let Effect::EchoRoom(x) = self {
            x.ready(rate);
        }
    }
}

effects! {
    Filter(FilterFx) "Filter" "filter_on" "Takes away highs, lows or everything but a band";
    Crush(CrushFx) "Crush" "crush_on" "Rough, low-fi digital sound";
    Drive(DriveFx) "Drive" "drive_on" "Distortion";
    Pitch(PitchFx) "Pitch shifter" "shifter_on" "Moves everything up or down in pitch as it plays, whole chords and mixes too, and changes how big the throat or body sounds";
    Sub(SubFx) "Octave below" "sub_on" "Adds a deep tone an octave under a bass or a kick. For overtones that small speakers can play, use lift in Distortion";
    Eq(EqFx) "EQ" "eq_on" "Simple bass, middle and treble";
    Bands(BandsFx) "Full EQ" "bands_on" "Seven free bands with a curve to drag";
    EqFilter(EqFilterFx) "EQ and filters" "eqfilter_on" "Shapes the tone in every way: a curve with eight bands, curves to draw, eight filters to connect, and movement in time with the song";
    Distortion(DistortionFx) "Distortion" "distortion_on" "Adds warmth, grit or destruction: three stages with a curve to draw, digital damage, pedals, an amplifier with a speaker box, and movement in time with the song";
    Movement(MovementFx) "Movement" "movement_on" "Makes a sound move: half speed, stops, rewinds and stutters, a volume that chops in rhythm, chorus, flanger, phaser and a pad with twelve effects";
    Stereo(StereoFx) "Stereo and volume" "stereo_on" "Where a sound is between left and right, how wide and how loud, with width for bass, middle and treble apart";
    Loudness(LoudnessFx) "Loudness" "loudness_on" "Evens out, tightens and raises a sound: a gate, punch, compressors for bass, middle and treble and for the whole, a soft clipper, a loudness to aim for and a limiter";
    Voice(VoiceFx) "Voice" "voice_on" "For singing and speech, or anything that plays one note at a time: puts it in tune, adds up to four voices of harmony, changes the size of the throat, and lets a synth speak the words";
    Comp(CompFx) "Compressor" "comp_on" "Holds loud parts down, so everything is more even";
    Shaper(ShaperFx) "Transient shaper" "shaper_on" "Makes the start of each hit harder or softer, and its tail longer or shorter";
    Chorus(ChorusFx) "Chorus" "chorus_on" "Thickens with wavering copies";
    Phaser(PhaserFx) "Phaser" "phaser_on" "Sweeping, hollow movement";
    Tremolo(TremoloFx) "Tremolo" "trem_on" "Swings the volume or the panning in time";
    Delay(DelayFx) "Delay" "delay_on" "Echoes in time with the song";
    BandDelay(BandDelayFx) "Multiband delay" "banddelay_on" "Echoes with a time of their own for each of eight bands from bass to treble, so a single hit spreads out into a rhythm or a sweep";
    Reverb(ReverbFx) "Reverb" "reverb_on" "Puts the sound in a room";
    EchoRoom(EchoRoomFx) "Echo and room" "echoroom_on" "Every kind of echo and room: eight echoes that can feed each other, a room that is worked out, spaces from sound files, and movement in time with the song";
    Width(WidthFx) "Width" "width_on" "Narrower or wider stereo";
    Duck(DuckFx) "Duck" "duck_on" "Sidechain: another insert, such as the kick, pushes this one down";
    Multi(MultiFx) "Multiband comp" "multi_on" "Compresses bass, middle and treble apart from each other. For finishing a mix, or with multi_lift for the dense sound of modern bass music";
    Clipper(ClipperFx) "Soft clipper" "clipper_on" "Rounds off the peaks, to make drums or a whole mix louder";
    Limiter(LimiterFx) "Limiter" "limiter_on" "Nothing gets past its ceiling. The last effect of a finished song. It looks ahead, so it does not distort hits";
}

settings!(FilterFx {
    filter: Filter = Filter::Low, "Low, Band, High or Notch";
    filter_steep: bool = false, "24 dB per octave instead of 12";
    ---
    filter_freq = 1000.0 in 20.0, 18000.0 log, "Filter frequency in Hz";
    filter_res = 0.2 in 0.0, 1.0, "Emphasis at the filter frequency";
});
settings!(CrushFx {
    ---
    crush_bits = 8.0 in 1.0, 16.0, "Bits per sample: fewer is rougher";
    crush_rate = 1.0 in 1.0, 40.0 log, "Samples to hold: more is duller and more metallic";
    crush_mix = 1.0 in 0.0, 1.0, "How much of the crushed sound to use";
});
settings!(DriveFx {
    drive_hard: bool = false, "Clip sharply instead of saturating softly";
    ---
    drive = 6.0 in 0.0, 36.0, "Distortion in dB";
    drive_mix = 1.0 in 0.0, 1.0, "How much of the distorted sound to use";
    drive_low_cut = 20.0 in 20.0, 1000.0 log, "Only distorts what is above this frequency in Hz, which keeps the bass clean. 20 distorts everything";
    drive_tone = 20000.0 in 200.0, 20000.0 log, "Takes the treble above this frequency in Hz out of the distorted sound. 20000 is off";
    drive_level = 0.0 in -24.0, 12.0, "Volume afterwards, in dB";
});
settings!(EqFx {
    ---
    low = 0.0 in -18.0, 18.0, "Bass in dB, below about 150 Hz";
    mid = 0.0 in -18.0, 18.0, "Middle in dB";
    mid_freq = 1000.0 in 100.0, 10000.0 log, "Where the middle band sits, in Hz";
    high = 0.0 in -18.0, 18.0, "Treble in dB, above about 5 kHz";
});
settings!(BandsFx {
    band1: Band = Band::Off, "What band 1 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut";
    band2: Band = Band::LowShelf, "What band 2 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut";
    band3: Band = Band::Bell, "What band 3 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut";
    band4: Band = Band::Bell, "What band 4 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut";
    band5: Band = Band::Bell, "What band 5 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut";
    band6: Band = Band::Bell, "What band 6 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut";
    band7: Band = Band::HighShelf, "What band 7 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut";
    ---
    band1_freq = 30.0 in 20.0, 20000.0 log, "Frequency of band 1 in Hz";
    band1_gain = 0.0 in -24.0, 24.0, "Gain of band 1 in dB. Cuts and notches have none";
    band1_q = 0.8 in 0.1, 12.0 log, "How narrow band 1 is";
    band2_freq = 90.0 in 20.0, 20000.0 log, "Frequency of band 2 in Hz";
    band2_gain = 0.0 in -24.0, 24.0, "Gain of band 2 in dB. Cuts and notches have none";
    band2_q = 0.8 in 0.1, 12.0 log, "How narrow band 2 is";
    band3_freq = 250.0 in 20.0, 20000.0 log, "Frequency of band 3 in Hz";
    band3_gain = 0.0 in -24.0, 24.0, "Gain of band 3 in dB. Cuts and notches have none";
    band3_q = 0.8 in 0.1, 12.0 log, "How narrow band 3 is";
    band4_freq = 700.0 in 20.0, 20000.0 log, "Frequency of band 4 in Hz";
    band4_gain = 0.0 in -24.0, 24.0, "Gain of band 4 in dB. Cuts and notches have none";
    band4_q = 0.8 in 0.1, 12.0 log, "How narrow band 4 is";
    band5_freq = 2000.0 in 20.0, 20000.0 log, "Frequency of band 5 in Hz";
    band5_gain = 0.0 in -24.0, 24.0, "Gain of band 5 in dB. Cuts and notches have none";
    band5_q = 0.8 in 0.1, 12.0 log, "How narrow band 5 is";
    band6_freq = 5000.0 in 20.0, 20000.0 log, "Frequency of band 6 in Hz";
    band6_gain = 0.0 in -24.0, 24.0, "Gain of band 6 in dB. Cuts and notches have none";
    band6_q = 0.8 in 0.1, 12.0 log, "How narrow band 6 is";
    band7_freq = 10000.0 in 20.0, 20000.0 log, "Frequency of band 7 in Hz";
    band7_gain = 0.0 in -24.0, 24.0, "Gain of band 7 in dB. Cuts and notches have none";
    band7_q = 0.8 in 0.1, 12.0 log, "How narrow band 7 is";
});
settings!(CompFx {
    ---
    threshold = -18.0 in -60.0, 0.0, "Level in dB above which the compressor works";
    ratio = 4.0 in 1.0, 20.0 log, "How strongly it holds the level down";
    makeup = 0.0 in 0.0, 24.0, "Gain in dB after the compressor";
    comp_attack = 0.005 in 0.0002, 0.2 log, "How fast the compressor reacts, in seconds. Slower lets hits through. 0.0005 or less acts at once, to hold back peaks";
    comp_release = 0.12 in 0.01, 2.0 log, "How fast it lets go, in seconds";
    comp_mix = 1.0 in 0.0, 1.0, "How much of the compressed sound to use. Around 0.5 keeps the punch and lifts the rest";
});
settings!(ShaperFx {
    ---
    shaper_attack = 0.0 in -1.0, 1.0, "The start of each hit: above 0 is harder, below 0 softer";
    shaper_sustain = 0.0 in -1.0, 1.0, "What comes after the start: above 0 is longer and roomier, below 0 shorter and drier";
    shaper_gain = 0.0 in -12.0, 12.0, "Gain in dB afterwards";
});
settings!(ChorusFx {
    ---
    chorus_rate = 0.8 in 0.05, 8.0 log, "Speed of the chorus in Hz";
    chorus_depth = 0.5 in 0.0, 1.0, "How far it bends the pitch";
    chorus_mix = 0.5 in 0.0, 1.0, "How much chorus to mix in";
});
settings!(PhaserFx {
    ---
    phaser_rate = 0.3 in 0.02, 8.0 log, "Speed of the phaser in Hz";
    phaser_feedback = 0.5 in 0.0, 0.95, "Sharpness of the phaser";
    phaser_mix = 0.5 in 0.0, 1.0, "How much phaser to mix in";
});
settings!(TremoloFx {
    trem_pan: bool = false, "Swing between left and right instead of loud and quiet";
    trem_hard: bool = false, "Jump between the two, like a gate";
    ---
    trem_steps = 2.0 in 0.25, 64.0 log, "Length of one swing in steps";
    trem_depth = 0.5 in 0.0, 1.0, "How deep it swings";
});
settings!(DelayFx {
    ---
    delay_steps = 3.0 in 1.0, 16.0, "Time between echoes in steps";
    feedback = 0.35 in 0.0, 0.95, "How much of each echo repeats";
    delay_mix = 0.25 in 0.0, 1.0, "Level of the echoes";
    delay_tone = 1.0 in 0.0, 1.0, "Echoes get duller each time below 1";
    delay_secs = 0.0 in 0.0, 2.0, "Time between echoes in seconds, whatever the tempo. 0 goes by delay_steps";
    delay_right = 1.0 in 0.25, 2.0, "Time of the right side as a part of the left. 1 is the same, 0.75 a dotted feel";
    delay_stereo = 1.0 in 0.0, 1.0, "1 bounces the echoes between left and right, 0 keeps them where the sound is";
    delay_low_cut = 20.0 in 20.0, 1000.0 log, "Keeps bass below this frequency out of the echoes, in Hz";
});
/// How many bands the multiband delay has.
pub const ECHO_BANDS: usize = 8;
settings!(BandDelayFx {
    banddelay_bounce: bool = false, "Echoes jump between left and right";
    ---
    banddelay_mix = 0.5 in 0.0, 1.0, "Volume of the echoes";
    banddelay_dry = 1.0 in 0.0, 1.0, "How much of the sound itself to keep. 0 leaves only the echoes";
    banddelay_feedback = 1.0 in 0.0, 1.0, "Turns the repeats of all bands down together";
    banddelay_stretch = 1.0 in 0.0, 2.0, "Makes the times of all bands longer or shorter together. Automate it for sweeps";
    banddelay_steps1 = 4.0 in 0.0, 16.0, "Time between the echoes of band 1, the lowest, in steps. A sixteenth note is 1. The bands part at 150, 300, 600, 1200, 2400, 4800 and 9600 Hz. At most 4 seconds";
    banddelay_steps2 = 3.0 in 0.0, 16.0, "The same for band 2";
    banddelay_steps3 = 3.0 in 0.0, 16.0, "The same for band 3";
    banddelay_steps4 = 2.0 in 0.0, 16.0, "The same for band 4";
    banddelay_steps5 = 2.0 in 0.0, 16.0, "The same for band 5";
    banddelay_steps6 = 1.0 in 0.0, 16.0, "The same for band 6";
    banddelay_steps7 = 1.0 in 0.0, 16.0, "The same for band 7";
    banddelay_steps8 = 1.0 in 0.0, 16.0, "The same for band 8";
    banddelay_feedback1 = 0.35 in 0.0, 0.95, "How much of each echo of band 1 repeats";
    banddelay_feedback2 = 0.35 in 0.0, 0.95, "The same for band 2";
    banddelay_feedback3 = 0.35 in 0.0, 0.95, "The same for band 3";
    banddelay_feedback4 = 0.35 in 0.0, 0.95, "The same for band 4";
    banddelay_feedback5 = 0.35 in 0.0, 0.95, "The same for band 5";
    banddelay_feedback6 = 0.35 in 0.0, 0.95, "The same for band 6";
    banddelay_feedback7 = 0.35 in 0.0, 0.95, "The same for band 7";
    banddelay_feedback8 = 0.35 in 0.0, 0.95, "The same for band 8";
    banddelay_level1 = 0.0 in -60.0, 6.0, "Volume of band 1's echoes in dB. -60 is off";
    banddelay_level2 = 0.0 in -60.0, 6.0, "The same for band 2";
    banddelay_level3 = 0.0 in -60.0, 6.0, "The same for band 3";
    banddelay_level4 = 0.0 in -60.0, 6.0, "The same for band 4";
    banddelay_level5 = 0.0 in -60.0, 6.0, "The same for band 5";
    banddelay_level6 = 0.0 in -60.0, 6.0, "The same for band 6";
    banddelay_level7 = 0.0 in -60.0, 6.0, "The same for band 7";
    banddelay_level8 = 0.0 in -60.0, 6.0, "The same for band 8";
    banddelay_pan1 = 0.0 in -1.0, 1.0, "Where band 1's echoes are, from left, -1, to right, 1";
    banddelay_pan2 = 0.0 in -1.0, 1.0, "The same for band 2";
    banddelay_pan3 = 0.0 in -1.0, 1.0, "The same for band 3";
    banddelay_pan4 = 0.0 in -1.0, 1.0, "The same for band 4";
    banddelay_pan5 = 0.0 in -1.0, 1.0, "The same for band 5";
    banddelay_pan6 = 0.0 in -1.0, 1.0, "The same for band 6";
    banddelay_pan7 = 0.0 in -1.0, 1.0, "The same for band 7";
    banddelay_pan8 = 0.0 in -1.0, 1.0, "The same for band 8";
});
/// One band of the multiband delay.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EchoBand {
    pub steps: f32,
    pub feedback: f32,
    pub level: f32,
    pub pan: f32,
}
/// The names of each band's settings: time, feedback, volume and place.
pub const ECHO_NAMES: [[&str; 4]; ECHO_BANDS] = [
    ["banddelay_steps1", "banddelay_feedback1", "banddelay_level1", "banddelay_pan1"],
    ["banddelay_steps2", "banddelay_feedback2", "banddelay_level2", "banddelay_pan2"],
    ["banddelay_steps3", "banddelay_feedback3", "banddelay_level3", "banddelay_pan3"],
    ["banddelay_steps4", "banddelay_feedback4", "banddelay_level4", "banddelay_pan4"],
    ["banddelay_steps5", "banddelay_feedback5", "banddelay_level5", "banddelay_pan5"],
    ["banddelay_steps6", "banddelay_feedback6", "banddelay_level6", "banddelay_pan6"],
    ["banddelay_steps7", "banddelay_feedback7", "banddelay_level7", "banddelay_pan7"],
    ["banddelay_steps8", "banddelay_feedback8", "banddelay_level8", "banddelay_pan8"],
];
impl BandDelayFx {
    pub fn band(&self, i: usize) -> EchoBand {
        let (steps, feedback, level, pan) = match i {
            0 => (self.banddelay_steps1, self.banddelay_feedback1, self.banddelay_level1, self.banddelay_pan1),
            1 => (self.banddelay_steps2, self.banddelay_feedback2, self.banddelay_level2, self.banddelay_pan2),
            2 => (self.banddelay_steps3, self.banddelay_feedback3, self.banddelay_level3, self.banddelay_pan3),
            3 => (self.banddelay_steps4, self.banddelay_feedback4, self.banddelay_level4, self.banddelay_pan4),
            4 => (self.banddelay_steps5, self.banddelay_feedback5, self.banddelay_level5, self.banddelay_pan5),
            5 => (self.banddelay_steps6, self.banddelay_feedback6, self.banddelay_level6, self.banddelay_pan6),
            6 => (self.banddelay_steps7, self.banddelay_feedback7, self.banddelay_level7, self.banddelay_pan7),
            _ => (self.banddelay_steps8, self.banddelay_feedback8, self.banddelay_level8, self.banddelay_pan8),
        };
        EchoBand { steps, feedback, level, pan }
    }
}
choices!(ShiftWay { Smooth "Smooth", Sharp "Sharp" });
settings!(PitchFx {
    shifter_way: ShiftWay = ShiftWay::Smooth, "Smooth: for chords, melodies and whole mixes. It softens hits a little. Sharp: for drums and single notes, and for hearing a microphone live, because it is much less late";
    shifter_keep: bool = false, "Keeps the size of the throat or body, so that a voice moved up does not sound like a cartoon. Smooth only";
    ---
    shifter_semitones = 0.0 in -24.0, 24.0, "How far it moves the pitch, in semitones. 12 is an octave up";
    shifter_cents = 0.0 in -100.0, 100.0, "Fine tuning in hundredths of a semitone";
    shifter_formant = 0.0 in -12.0, 12.0, "Size of the throat or body by itself, in semitones: above 0 is smaller, below 0 bigger. Smooth only";
    shifter_mix = 1.0 in 0.0, 1.0, "How much of the moved sound to use. Around 0.5 both play, as a harmony";
    shifter_level = 0.0 in -24.0, 12.0, "Volume of the moved sound in dB";
});
settings!(SubFx {
    ---
    sub_amount = -6.0 in -60.0, 12.0, "Volume of the octave below against the bass it follows, in dB. -60 is off";
    sub_from = 110.0 in 60.0, 250.0 log, "Follows the lowest tone below this frequency in Hz. Set it just above the highest bass note: 110 is A2";
    sub_drive = 0.0 in 0.0, 24.0, "Warm distortion of the octave below, in dB";
    sub_keep = 0.0 in -24.0, 6.0, "Volume of the bass that was there, in dB. Turn it down to make room";
});
settings!(ReverbFx {
    ---
    size = 0.6 in 0.0, 1.0, "Length of the reverb";
    damp = 0.4 in 0.0, 1.0, "How fast the reverb loses its treble";
    reverb_mix = 0.25 in 0.0, 1.0, "How much reverb to mix in. Use 1 on an insert that only receives sends";
    predelay = 0.0 in 0.0, 0.2, "Seconds before the reverb starts, to keep the sound itself clear";
    reverb_low_cut = 20.0 in 20.0, 1000.0 log, "Keeps bass below this frequency out of the reverb, in Hz";
    reverb_high_cut = 20000.0 in 500.0, 20000.0 log, "Keeps treble above this frequency out of the reverb, in Hz. 20000 is off";
    reverb_early = 0.0 in 0.0, 1.0, "The first few single echoes off the walls, which say how near they are";
    reverb_diffusion = 0.5 in 0.0, 0.7, "How smooth it is: low is grainy, with single echoes to be heard";
    reverb_width = 1.0 in 0.0, 1.0, "How wide the reverb is. 0 is in the middle";
    reverb_repeat = 0.0 in 0.0, 0.9, "Repeats the wait before the reverb, so that it comes in waves. Needs predelay";
    reverb_dry = 1.0 in 0.0, 1.0, "How much of the sound itself to keep. 0 leaves only the reverb";
});
settings!(WidthFx {
    ---
    width = 1.0 in 0.0, 2.0, "0 is mono, 1 unchanged, 2 very wide";
});
settings!(DuckFx {
    duck_from: usize = 1, "The insert that does the pushing. It works even while that insert is muted";
    ---
    duck = 0.7 in 0.0, 1.0, "How far ducking pushes this insert down. 1 is silence";
    duck_release = 0.15 in 0.02, 1.0 log, "How long it takes to come back, in seconds";
});
settings!(MultiFx {
    ---
    multi_low_freq = 150.0 in 40.0, 800.0 log, "Where bass ends and the middle begins, in Hz";
    multi_high_freq = 3000.0 in 1000.0, 12000.0 log, "Where the middle ends and treble begins, in Hz";
    multi_low_threshold = -18.0 in -60.0, 0.0, "Level in dB above which the bass is held down";
    multi_mid_threshold = -20.0 in -60.0, 0.0, "The same for the middle";
    multi_high_threshold = -24.0 in -60.0, 0.0, "The same for the treble";
    multi_low_ratio = 3.0 in 1.0, 20.0 log, "How strongly the bass is held down. 1 is not at all";
    multi_mid_ratio = 2.5 in 1.0, 20.0 log, "The same for the middle";
    multi_high_ratio = 2.5 in 1.0, 20.0 log, "The same for the treble";
    multi_low_gain = 0.0 in -24.0, 24.0, "Bass afterwards, in dB";
    multi_mid_gain = 0.0 in -24.0, 24.0, "Middle afterwards, in dB";
    multi_high_gain = 0.0 in -24.0, 24.0, "Treble afterwards, in dB";
    multi_attack = 0.01 in 0.0005, 0.2 log, "How fast it reacts, in seconds";
    multi_release = 0.12 in 0.01, 2.0 log, "How fast it lets go, in seconds";
    multi_lift = 0.0 in 0.0, 1.0, "Also pulls quiet parts up towards the threshold. High settings give a dense, hyped sound";
    multi_mix = 1.0 in 0.0, 1.0, "How much of the compressed sound to use";
});
settings!(ClipperFx {
    ---
    clipper_gain = 0.0 in 0.0, 24.0, "Gain in dB before the clipper. More pushes more peaks into it";
    clipper_ceiling = -0.3 in -24.0, 0.0, "The loudest a peak can get, in dB";
    clipper_soft = 0.5 in 0.0, 1.0, "0 cuts peaks off flat, 1 bends them over from early on";
});
settings!(LimiterFx {
    ---
    limiter_gain = 0.0 in 0.0, 24.0, "Gain in dB before the limiter. More makes the song louder and flatter";
    limiter_ceiling = -0.3 in -12.0, 0.0, "The loudest the sound can get, in dB. -1 is safe for streaming services";
    limiter_release = 0.1 in 0.01, 1.0 log, "How fast it lets go after a peak, in seconds";
});

/// One band of the full EQ.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EqBand {
    pub kind: Band,
    pub freq: f32,
    pub gain: f32,
    pub q: f32,
}
impl EqBand {
    /// Whether it changes the sound at all.
    pub fn works(&self) -> bool {
        match self.kind {
            Band::Off => false,
            Band::Bell | Band::LowShelf | Band::HighShelf => self.gain.abs() > 0.01,
            Band::LowCut | Band::HighCut | Band::Notch => true,
        }
    }
}
/// The names of each band's settings: kind, frequency, gain and Q.
pub const BANDS: [[&str; 4]; 7] = [
    ["band1", "band1_freq", "band1_gain", "band1_q"],
    ["band2", "band2_freq", "band2_gain", "band2_q"],
    ["band3", "band3_freq", "band3_gain", "band3_q"],
    ["band4", "band4_freq", "band4_gain", "band4_q"],
    ["band5", "band5_freq", "band5_gain", "band5_q"],
    ["band6", "band6_freq", "band6_gain", "band6_q"],
    ["band7", "band7_freq", "band7_gain", "band7_q"],
];
impl BandsFx {
    pub fn band(&self, i: usize) -> EqBand {
        let (kind, freq, gain, q) = match i {
            0 => (self.band1, self.band1_freq, self.band1_gain, self.band1_q),
            1 => (self.band2, self.band2_freq, self.band2_gain, self.band2_q),
            2 => (self.band3, self.band3_freq, self.band3_gain, self.band3_q),
            3 => (self.band4, self.band4_freq, self.band4_gain, self.band4_q),
            4 => (self.band5, self.band5_freq, self.band5_gain, self.band5_q),
            5 => (self.band6, self.band6_freq, self.band6_gain, self.band6_q),
            _ => (self.band7, self.band7_freq, self.band7_gain, self.band7_q),
        };
        EqBand { kind, freq, gain, q }
    }
    pub fn kind_mut(&mut self, i: usize) -> &mut Band {
        match i {
            0 => &mut self.band1,
            1 => &mut self.band2,
            2 => &mut self.band3,
            3 => &mut self.band4,
            4 => &mut self.band5,
            5 => &mut self.band6,
            _ => &mut self.band7,
        }
    }
}

/// One effect of an insert.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Slot {
    /// Tells the slots of an insert apart, so that automation follows an effect when it moves.
    pub id: u32,
    pub on: bool,
    #[serde(deserialize_with = "read_effect")]
    pub effect: Effect,
}
/// Parts the settings of a large effect into those the app writes, such as `sound` and `motion`, and those by the
/// names of get_sounds, such as `spread.on`.
pub fn split_effect(k: FxKind, all: serde_json::Map<String, Value>) -> (serde_json::Map<String, Value>, serde_json::Map<String, Value>) {
    let mut new = Effect::new(k);
    let own = serde_json::to_value(&new).unwrap_or_default();
    let own = own.as_object().and_then(|m| m.values().next());
    // Echo and room has a number called width, and also a drawing.
    all.into_iter().partition(|(n, v)| own.is_some_and(|m| m.get(n).is_some()) && !(v.is_number() && new.knob(n).is_some()))
}
/// Reads an effect. The app writes the settings of a large one part by part. People and assistants also write
/// them by the names of get_sounds, such as `spread.on`, as the large instruments do.
fn read_effect<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Effect, D::Error> {
    use serde::de::Error;
    let mut v = Value::deserialize(d)?;
    let mut flat = serde_json::Map::new();
    if let Some((k, inside)) = v.as_object_mut().filter(|m| m.len() == 1).and_then(|m| m.iter_mut().next())
        && let Some(kind) = FxKind::ALL.iter().find(|x| x.large() && format!("{x:?}") == *k)
        && let Some(inside) = inside.as_object_mut()
    {
        (*inside, flat) = split_effect(*kind, std::mem::take(inside));
    }
    let mut e: Effect = serde_json::from_value(v).map_err(D::Error::custom)?;
    // `character` sets several at once, so it comes before the single ones. A ready-made sound would undo the rest.
    let first = flat.remove_entry("character");
    flat.remove("preset");
    for (n, x) in first.into_iter().chain(flat) {
        // A wrong one is left out, and `strangers` tells of it.
        let _ = e.turn(&serde_json::Map::from_iter([(n, x)]));
    }
    Ok(e)
}
/// The most effects on one insert.
pub const MAX_SLOTS: usize = 32;

/// Makes the effects of an opened file safe to run, and gives each a number of its own.
pub fn tame_slots(fx: &mut Vec<Slot>) {
    fx.truncate(MAX_SLOTS);
    let mut seen = vec![];
    for s in fx {
        s.effect.tame();
        if let Effect::Duck(d) = &mut s.effect {
            d.duck_from = d.duck_from.min(crate::model::INSERTS - 1);
        }
        if seen.contains(&s.id) || s.id > 1 << 30 {
            s.id = (1..).find(|n| !seen.contains(n)).unwrap_or(0);
        }
        seen.push(s.id);
    }
}

/// What to call an effect: its kind, with a number if there are several of that kind.
pub fn slot_name(fx: &[Slot], at: usize) -> String {
    let k = fx[at].effect.kind();
    let same = |s: &&Slot| s.effect.kind() == k;
    match fx[..at].iter().filter(same).count() {
        0 if fx.iter().filter(same).count() < 2 => k.label().into(),
        n => format!("{} {}", k.label(), n + 1),
    }
}
/// The first effect of a kind. If there is none, puts one where it usually belongs, switched off.
pub fn slot_of(fx: &mut Vec<Slot>, k: FxKind) -> &mut Slot {
    if let Some(i) = fx.iter().position(|s| s.effect.kind() == k) {
        return &mut fx[i];
    }
    let at = fx.iter().position(|s| s.effect.kind() as usize > k as usize).unwrap_or(fx.len());
    let s = put_slot(fx, at, k);
    s.on = false;
    s
}
/// Adds an effect, switched on, with a number of its own.
pub fn put_slot(fx: &mut Vec<Slot>, at: usize, k: FxKind) -> &mut Slot {
    let id = fx.iter().map(|s| s.id).max().unwrap_or(0) + 1;
    fx.insert(at, Slot { id, on: true, effect: Effect::new(k) });
    &mut fx[at]
}

/// The effect that has a setting or switch of this name.
pub fn effect_with(name: &str) -> Option<FxKind> {
    FxKind::ALL.iter().copied().find(|k| k.switch() == name || k.has(name))
}

/// Reads the effects of an insert. Songs up to version 6 had every effect once, in one long list of
/// settings; of those, the ones that were on or had been changed become slots.
pub fn read_slots<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Slot>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        New(Vec<Slot>),
        Old(Value),
    }
    let v = match Either::deserialize(d)? {
        Either::New(v) => return Ok(v),
        Either::Old(v) => v,
    };
    let mut order: Vec<FxKind> =
        v.get("order").and_then(|o| serde_json::from_value(o.clone()).ok()).unwrap_or_default();
    order.extend(FxKind::ALL);
    let mut out: Vec<Slot> = vec![];
    for k in order {
        let on = v.get(k.switch()).and_then(Value::as_bool).unwrap_or(false);
        let Some(effect) = Effect::old(k, &v) else { continue };
        if (on || effect != Effect::new(k)) && !out.iter().any(|s| s.effect.kind() == k) {
            out.push(Slot { id: out.len() as u32 + 1, on, effect });
        }
    }
    Ok(out)
}

/// Which part of a sample's sound an envelope and a wobble move.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Moves {
    Volume,
    Pan,
    Filter,
    Pitch,
}
impl Moves {
    pub const ALL: [Moves; 4] = [Moves::Volume, Moves::Pan, Moves::Filter, Moves::Pitch];
}
/// An envelope with its wobble.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Motion {
    pub amount: f32,
    pub delay: f32,
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub lfo: f32,
    pub rate: f32,
    pub rise: f32,
    pub wave: Wave,
}
/// What one slice of a recording has for itself.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pad {
    pub level: f32,
    /// From -1, left, to 1, right.
    pub pan: f32,
    /// Semitones, which also change the speed.
    pub tune: f32,
    pub reverse: bool,
}
impl Default for Pad {
    fn default() -> Self {
        Pad { level: 1.0, pan: 0.0, tune: 0.0, reverse: false }
    }
}
impl Pad {
    pub const LEVEL: Range = Range { lo: 0.0, hi: 4.0, log: false };
    pub const PAN: Range = Range { lo: -1.0, hi: 1.0, log: false };
    pub const TUNE: Range = Range { lo: -24.0, hi: 24.0, log: false };
}

/// A slice needs a key of its own, and the first is on C5.
pub const MAX_SLICES: usize = 68;
/// Seconds. Shorter slices would only click.
pub const SHORTEST: f32 = 0.01;

impl Sampler {
    /// These are worked out before the sound plays, so no curve can move them.
    pub const FIXED: [&'static str; 2] = ["file_bpm", "shift"];

    /// The recording's own tempo, if it follows the song's.
    pub fn follows(&self) -> Option<f32> {
        (self.file_bpm > 0.0).then_some(self.file_bpm.max(20.0))
    }
    pub fn pad(&self, slice: usize) -> Pad {
        self.pads.get(slice).copied().unwrap_or_default()
    }
    pub fn pad_mut(&mut self, slice: usize) -> &mut Pad {
        if self.pads.len() <= slice {
            self.pads.resize(slice + 1, Pad::default());
        }
        &mut self.pads[slice]
    }
    /// Cuts at a second of the file. The new slice keeps the settings of the one it was part of.
    /// None if another cut is too near, or there is no key left for it.
    pub fn cut(&mut self, at: f32) -> Option<usize> {
        let near = self.slices.iter().any(|t| (t - at).abs() < SHORTEST);
        if near || at < 0.0 || !at.is_finite() || self.slices.len() >= MAX_SLICES {
            return None;
        }
        let i = self.slices.partition_point(|t| *t < at);
        self.slices.insert(i, at);
        if i <= self.pads.len() {
            let from = if i > 0 { self.pad(i - 1) } else { Pad::default() };
            self.pads.insert(i, from);
        }
        Some(i)
    }
    /// Before a recording gets its first cut: makes what it plays now one slice, on C5.
    pub fn cut_first(&mut self, x: &crate::dsp::Sample) {
        if self.slices.is_empty() {
            self.slices = vec![self.start * x.frames.len() as f32 / x.rate];
            self.pads.clear();
            (self.root, self.one_shot, self.looped) = (crate::model::STEP_KEY, true, false);
        }
    }
    /// Takes a cut away, so its slice joins the one before.
    pub fn join(&mut self, slice: usize) {
        if slice < self.slices.len() {
            self.slices.remove(slice);
        }
        if slice < self.pads.len() {
            self.pads.remove(slice);
        }
    }
    /// Moves a cut, but never past its neighbours.
    pub fn move_cut(&mut self, slice: usize, to: f32) {
        let lo = if slice > 0 { self.slices[slice - 1] + SHORTEST } else { 0.0 };
        let hi = self.slices.get(slice + 1).map_or(f32::MAX, |t| t - SHORTEST);
        self.slices[slice] = to.min(hi).max(lo);
    }
    /// Puts everything from a file in order.
    pub fn tidy(&mut self) {
        self.root = self.root.min(127);
        self.tame();
        self.slices.retain(|t| t.is_finite() && *t >= 0.0);
        self.slices.sort_by(f32::total_cmp);
        self.slices.truncate(128);
        self.pads.truncate(self.slices.len());
        for p in &mut self.pads {
            for (v, r) in [(&mut p.level, Pad::LEVEL), (&mut p.pan, Pad::PAN), (&mut p.tune, Pad::TUNE)] {
                tame(v, r.lo, r.hi);
            }
        }
    }

    pub fn motion(&self, m: Moves) -> Motion {
        match m {
            Moves::Volume => Motion {
                amount: 1.0,
                delay: self.delay,
                attack: self.attack,
                hold: self.hold,
                decay: self.decay,
                sustain: self.sustain,
                release: self.release,
                lfo: self.vol_lfo,
                rate: self.vol_lfo_rate,
                rise: self.vol_lfo_rise,
                wave: self.vol_lfo_wave,
            },
            Moves::Pan => Motion {
                amount: self.pan_env,
                delay: self.pan_delay,
                attack: self.pan_attack,
                hold: self.pan_hold,
                decay: self.pan_decay,
                sustain: self.pan_sustain,
                release: self.pan_release,
                lfo: self.pan_lfo,
                rate: self.pan_lfo_rate,
                rise: self.pan_lfo_rise,
                wave: self.pan_lfo_wave,
            },
            Moves::Filter => Motion {
                amount: self.cut_env,
                delay: self.cut_delay,
                attack: self.cut_attack,
                hold: self.cut_hold,
                decay: self.cut_decay,
                sustain: self.cut_sustain,
                release: self.cut_release,
                lfo: self.cut_lfo,
                rate: self.cut_lfo_rate,
                rise: self.cut_lfo_rise,
                wave: self.cut_lfo_wave,
            },
            Moves::Pitch => Motion {
                amount: self.pitch_env,
                delay: self.pitch_delay,
                attack: self.pitch_attack,
                hold: self.pitch_hold,
                decay: self.pitch_decay,
                sustain: self.pitch_sustain,
                release: self.pitch_release,
                lfo: self.pitch_lfo,
                rate: self.pitch_lfo_rate,
                rise: self.pitch_lfo_rise,
                wave: self.pitch_lfo_wave,
            },
        }
    }
}
impl Motion {
    /// How far along the envelope is, `t` seconds into a note that was let go at `off`.
    pub fn at(&self, t: f32, off: Option<f32>) -> f32 {
        if let Some(off) = off.filter(|o| *o < t) {
            return self.at(off, None) * (-(t - off) / (self.release * 0.35)).exp();
        }
        let t = t - self.delay;
        if t < 0.0 {
            0.0
        } else if t < self.attack {
            t / self.attack
        } else {
            let t = (t - self.attack - self.hold).max(0.0);
            self.sustain + (1.0 - self.sustain) * (-t / (self.decay * 0.35)).exp()
        }
    }
}
