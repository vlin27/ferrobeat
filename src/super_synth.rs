//! Synth: six tones that can bend each other, two sets of overtones, two filters, its own movement, note
//! patterns, rhythm gate and effects, and up to three more such synths stacked on top.

use crate::bass::{Character, LineSettings, PATTERNS, Riff, SILENT, Speed};
use crate::motion::Links;
use crate::overtones::Frame;
use crate::sounds::{FxKind, Numbered, Range, Settings, Slot, changed, choices, settings, short, tame};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, json};

pub const TONES: usize = 6;
pub const OVERS: usize = 2;
pub const FILTERS: usize = 2;
/// How many more synths can be stacked on the first.
pub const EXTRA: usize = 3;
pub const MAX_VOICES: usize = 32;
pub const MAX_COPIES: usize = 16;
pub const MAX_CHORD: usize = 8;
pub const MAX_FRAMES: usize = 64;
pub const MAX_PARTIALS: usize = 256;

choices!(
    /// The wave of a tone.
    ToneWave {
        Sine "Sine", Triangle "Triangle", Saw "Saw", Square "Square", Soft "Soft square", Half "Half sine",
        Hump "Humps", White "White noise", Pink "Pink noise", Over1 "Overtones 1", Over2 "Overtones 2",
    }
);
choices!(Tone { Tone1 "Tone 1", Tone2 "Tone 2", Tone3 "Tone 3", Tone4 "Tone 4", Tone5 "Tone 5", Tone6 "Tone 6" });
choices!(
    /// What a filter lets through.
    FilterKind {
        Low12 "Low-pass, gentle", Low24 "Low-pass, steep", Low36 "Low-pass, very steep", Acid "Low-pass, acid",
        High12 "High-pass, gentle", High24 "High-pass, steep", Band12 "Band-pass, wide", Band24 "Band-pass, narrow",
        Notch "Notch", Notches "Two notches", Peak "Peak", Comb "Comb", Vowel "Vowel",
    }
);
choices!(
    /// How a set of overtones moves through its frames.
    Run { Still "Stays put", Once "Once", Loop "Round and round", Sway "Back and forth" }
);
choices!(
    /// What happens when notes overlap.
    Voicing { Poly "Chords", Mono "One note, new start", Legato "One note, flowing" }
);
choices!(
    /// A part of the sound that can be kept while the rest changes.
    Part { Tones "Tones", Filters "Filters", Movement "Movement", Notes "Notes", Gate "Gate", Effects "Effects" }
);

settings!(
    /// One of the six tones.
    #[derive(Copy)]
    ToneSettings {
        on: bool = false, "Whether this tone runs at all";
        wave: ToneWave = ToneWave::Saw, "Sine, Triangle, Saw, Square, Soft (a rounded square), Half (half a sine, hollow), Hump (a row of humps, soft but with all overtones), White or Pink (noise), or Over1 or Over2: the overtones made with over1 and over2";
        fixed: bool = false, "Every key gives the same pitch, the one in 'hz'";
        free: bool = false, "Start anywhere in the wave, as analog synths do, instead of always at 'phase'";
        still: bool = false, "Stays on its note while sweeps and bends of the note move the other tones. For a low layer that holds still";
        invert: bool = false, "Turn the wave upside down, which takes sound away from other tones instead of adding";
        ring_with: Tone = Tone::Tone1, "Which tone 'ring' multiplies it with: Tone1 to Tone6";
        ---
        level = 0.0 in -60.0, 6.0, "Volume in dB. -60 is unheard, but it still bends other tones";
        octave = 0.0 in -4.0, 4.0, "Octaves above or below the note. Whole numbers";
        semi = 0.0 in -24.0, 24.0, "Semitones above or below that";
        fine = 0.0 in -100.0, 100.0, "Cents above or below that. 100 cents are a semitone";
        ratio = 1.0 in 0.125, 32.0 log, "Multiplies the pitch. For tones that bend others: whole numbers sound tuned, others like bells";
        shift = 0.0 in -200.0, 200.0, "Hz added to the pitch, the same for every key, so low and high notes beat equally fast";
        hz = 440.0 in 0.1, 18000.0 log, "The pitch in Hz when 'fixed' is on";
        pan = 0.0 in -1.0, 1.0, "Left or right";
        pulse = 0.5 in 0.02, 0.98, "Width of the square wave. 0.5 is even, further out is thinner";
        phase = 0.0 in 0.0, 1.0, "Where in its wave it starts";
        copies = 1.0 in 1.0, 16.0, "Copies slightly out of tune with each other (unison), for a wide, thick sound. 7 is a supersaw. Whole numbers";
        spread = 18.0 in 0.0, 100.0, "How far the outer copies are out of tune, in cents";
        sides = 1.0 in 0.0, 1.0, "How loud the outer copies are against the middle ones";
        width = 0.7 in 0.0, 1.0, "How far the copies spread left and right";
        to = 0.0 in 0.0, 1.0, "Which filter it goes to: 0 is filter 1, 1 is filter 2, between them both";
        dry = 0.0 in 0.0, 1.0, "How much of it goes past the filters";
        velocity = 0.0 in 0.0, 1.0, "How much softer notes make this tone quieter, and bend others less";
        delay = 0.0 in 0.0, 4.0, "Seconds before this tone comes in";
        attack = 0.001 in 0.001, 8.0 log, "Its own fade-in, in seconds, on top of the volume of the whole";
        decay = 0.5 in 0.005, 12.0 log, "Its own time to fall to 'sustain', in seconds";
        sustain = 1.0 in 0.0, 1.0, "What is left of it while the note is held. 1 is a steady tone";
        lean = 0.0 in -1.0, 1.0, "Bends the wave to one side: a sine becomes more like a saw";
        sync = 1.0 in 1.0, 16.0 log, "Runs the wave this many times faster but starts it over with every cycle of the note (hard sync), for screaming sounds. 1 is off";
        fold = 0.0 in 0.0, 1.0, "Folds the peaks of the wave back, which adds bright overtones";
        drive = 0.0 in 0.0, 36.0, "Distortion of this tone alone, in dB";
        crush = 0.0 in 0.0, 1.0, "Fewer steps of loudness, for the grit of old samplers";
        hold = 0.0 in 0.0, 1.0, "Fewer steps in time, for metallic low-fi noise";
        soften = 0.0 in 0.0, 1.0, "Takes the edge off this tone alone";
        fm1 = 0.0 in 0.0, 12.0, "How strongly tone 1 bends this tone (frequency modulation, FM). More is brighter. A tone's own number is feedback, which makes it rough. Noise and overtones cannot be bent";
        fm2 = 0.0 in 0.0, 12.0, "How strongly tone 2 bends this tone";
        fm3 = 0.0 in 0.0, 12.0, "How strongly tone 3 bends this tone";
        fm4 = 0.0 in 0.0, 12.0, "How strongly tone 4 bends this tone";
        fm5 = 0.0 in 0.0, 12.0, "How strongly tone 5 bends this tone";
        fm6 = 0.0 in 0.0, 12.0, "How strongly tone 6 bends this tone";
        ring = 0.0 in 0.0, 1.0, "Multiplies it with the tone in ring_with (ring modulation), for bells and robots. 1 is all the way";
    }
);
impl ToneSettings {
    pub fn fm(&self) -> [f32; TONES] {
        [self.fm1, self.fm2, self.fm3, self.fm4, self.fm5, self.fm6]
    }
}

settings!(
    /// A sound built from up to 256 single overtones, each a sine wave of its own.
    #[derive(Copy)]
    OverSettings {
        run: Run = Run::Still, "How it moves through its frames: Still (stays at 'place'), Once, Loop (round and round) or Sway (back and forth)";
        scattered: bool = false, "The overtones start anywhere in their waves instead of together, which is softer";
        ---
        place = 0.0 in 0.0, 1.0, "Where in its frames it is, or starts: 0 is the first, 1 the last, in between is a blend";
        time = 2.0 in 0.05, 60.0 log, "Seconds to go through all frames, when 'run' is not Still";
        count = 128.0 in 1.0, 256.0, "How many overtones there are at most. Whole numbers";
        tilt = 0.0 in -24.0, 24.0, "Makes it darker below 0 or brighter above, in dB per octave";
        odd_even = 0.0 in -1.0, 1.0, "Below 0 the even overtones go, which is hollow; above 0 the odd ones do";
        comb_every = 3.0 in 2.0, 16.0, "Which overtones 'comb' takes out: every 3rd, for example. Whole numbers";
        comb = 0.0 in 0.0, 1.0, "How far it takes those out";
        stretch = 0.0 in -0.3, 0.3, "Moves the overtones apart, towards bells, or together, towards gongs";
        scatter = 0.0 in 0.0, 1.0, "Moves every overtone somewhere else by chance, for metal and glass";
        seed = 1.0 in 1.0, 9999.0, "Which chance: every whole number is another metal";
        formant = 0.0 in -24.0, 24.0, "Moves the character of the sound up or down without its pitch, in semitones, like a smaller or larger mouth";
        voice = 0.0 in 0.0, 1.0, "How much the character stays where it is when the note moves, as in voices and real instruments";
        ring_out = 30.0 in 0.02, 30.0 log, "Seconds until the tenth overtone has died away; higher ones go sooner, as on a plucked string. 30 is off";
        rise = 0.0 in 0.0, 8.0, "Seconds for the higher overtones to come in, one after another";
        blur = 0.0 in 0.0, 1.0, "Smooths the differences between neighbouring overtones";
        lag = 0.0 in 0.0, 4.0, "Smooths changes over time, in seconds";
        sides = 0.0 in 0.0, 1.0, "Sends the overtones to the left and right by turns";
        swirl = 0.0 in 0.0, 1.0, "A slow wave of quiet that wanders through the overtones, like a phaser";
        swirl_rate = 0.3 in 0.02, 10.0 log, "Speed of that in Hz";
        swirl_size = 6.0 in 1.0, 64.0 log, "Width of that wave in overtones";
    }
);

settings!(
    /// One of the two filters.
    #[derive(Copy)]
    FilterSettings {
        on: bool = false, "Whether it filters. Off lets everything through";
        kind: FilterKind = FilterKind::Low24, "Low12, Low24 or Low36 (low-pass: takes the highs away, more and more steeply), Acid (the squelching low-pass of acid machines), High12 or High24 (takes the lows away), Band12 or Band24 (keeps a band), Notch or Notches (cuts one or two gaps), Peak (raises a band), Comb (a row of peaks, like a tube) or Vowel (a mouth)";
        ---
        cutoff = 2000.0 in 20.0, 20000.0 log, "Where it filters, in Hz";
        resonance = 0.1 in 0.0, 1.0, "Emphasis at that frequency";
        env = 0.0 in -8.0, 8.0, "How far its envelope opens it, in octaves. Below 0 it closes";
        attack = 0.001 in 0.001, 8.0 log, "The envelope's rise, in seconds";
        decay = 0.3 in 0.005, 12.0 log, "Its fall to 'sustain', in seconds";
        sustain = 0.0 in 0.0, 1.0, "What is left of it while the note is held";
        release = 0.3 in 0.005, 12.0 log, "Its fall after the note, in seconds";
        key = 0.0 in -1.0, 1.0, "How much it follows the note. 1 is exactly";
        velocity = 0.0 in 0.0, 6.0, "How much softer notes close it, in octaves";
        gap = 1.0 in 0.0, 4.0, "Notches: octaves between the two";
        vowel = 0.0 in 0.0, 1.0, "Vowel: from A over E, I and O to U";
        drive = 0.0 in 0.0, 48.0, "Distortion before it, in dB";
        mix = 1.0 in 0.0, 1.0, "How much of the filtered sound against the unfiltered";
        level = 0.0 in -36.0, 12.0, "Volume after it, in dB";
        pan = 0.0 in -1.0, 1.0, "Left or right after it";
    }
);

settings!(
    /// What holds for the whole sound.
    #[derive(Copy)]
    SynthSound {
        voicing: Voicing = Voicing::Poly, "Poly (chords), Mono (one note at a time, each with a new start) or Legato (one at a time, overlapping notes flow into each other)";
        glide_always: bool = false, "Slide between all notes, instead of only between those that overlap";
        tone_character: Character = Character::Clean, "How the tones are worked out: Clean, Warm, Vintage or Aggressive. 'character' sets all three";
        filter_character: Character = Character::Clean, "How the filters are worked out: Clean, Warm, Vintage or Aggressive";
        drive_character: Character = Character::Clean, "How the distortion is worked out: Clean, Warm, Vintage or Aggressive";
        ---
        level = 0.0 in -36.0, 12.0, "Volume of the whole, in dB";
        tune = 0.0 in -24.0, 24.0, "Pitch of everything, in semitones";
        attack = 0.003 in 0.001, 12.0 log, "Fade-in, in seconds";
        decay = 0.5 in 0.005, 12.0 log, "Time to fall to the sustain level, in seconds";
        sustain = 1.0 in 0.0, 1.0, "Level while the note is held";
        release = 0.15 in 0.005, 12.0 log, "Fade-out after the note, in seconds";
        velocity = 0.7 in 0.0, 1.0, "How much softer notes are also quieter";
        punch = 0.0 in 0.0, 1.0, "Extra loudness in the first 30 thousandths of a second";
        voices = 16.0 in 1.0, 32.0, "How many notes can sound at once. The oldest gives way. Whole numbers";
        glide = 0.0 in 0.0, 4.0, "Time to slide from one note to the next, in seconds";
        glide_by_distance = 0.0 in 0.0, 1.0, "Makes 'glide' the time for an octave: 0 takes the same time for every distance, 1 longer for wider ones";
        strum = 0.0 in 0.0, 0.2, "Seconds between the notes of 'chord', as when a hand strums";
        length = 1.0 in 0.05, 1.0, "How much of its written length each note sounds";
        pitch_start = 0.0 in -48.0, 48.0, "Semitones above the note where it starts, sliding to it. For zaps and punch";
        pitch_time = 0.08 in 0.005, 8.0 log, "How long that slide takes, in seconds";
        vibrato = 0.0 in 0.0, 100.0, "Wavers the pitch by this many cents";
        vibrato_rate = 5.2 in 0.1, 15.0, "Speed of that in Hz";
        vibrato_delay = 0.3 in 0.0, 4.0, "Seconds until it comes in";
        drift = 0.0 in 0.0, 1.0, "Lets every note wander a little in pitch and brightness, as old machines do. 1 is about 10 cents";
        alternate = 0.0 in 0.0, 1.0, "Puts the notes left and right by turns";
        detune = 1.0 in 0.0, 4.0, "Multiplies the 'spread' and the 'fine' of all tones at once";
        bend_all = 1.0 in 0.0, 4.0, "Multiplies all FM amounts at once";
        serial = 0.0 in 0.0, 1.0, "How much of filter 1 goes on into filter 2 instead of straight out. 0 is side by side, 1 one after the other";
        brightness = 0.0 in -4.0, 4.0, "Moves the cutoff of both filters, in octaves";
        drive = 0.0 in 0.0, 48.0, "Distortion of each note after the filters, in dB";
        sweep_filter = 2.0 in 0.0, 6.0, "How far a note's own sweep moves the filters, in octaves. Notes and steps say with 'sweep' which way and how fast";
        sweep_pitch = 0.0 in 0.0, 24.0, "How far a note's own sweep moves the pitch, in semitones";
        sweep_round = 0.0 in 0.0, 2.0, "Makes each sweep open and close, like a wah. A sweep up then falls back at its end, and a sweep down opens first, over this share of the sweep's own time. 0 is one way only";
        accent = 0.3 in 0.0, 1.0, "How much louder and brighter accented steps are";
    }
);

pub const MAX_GATE: usize = 64;
settings!(
    /// A rhythm that opens and closes the volume.
    #[derive(Copy)]
    GateSettings {
        on: bool = false, "Whether the rhythm gate runs";
        speed: Speed = Speed::S16, "Length of a step: S32, T16, S16, T8, S8, D8, S4, S2 or S1. T is a triplet, D dotted, S1 a bar";
        free: bool = false, "Keep running, instead of starting over with the first note after a pause";
        ---
        depth = 1.0 in 0.0, 1.0, "How far it closes";
        length = 0.6 in 0.05, 1.0, "How much of each step is open";
        smooth = 0.15 in 0.0, 1.0, "From hard cuts to soft swells";
        swing = 0.0 in 0.0, 1.0, "Holds back every second step";
        side = 0.0 in 0.0, 8.0, "How many steps the right side is behind the left";
        wait = 0.0 in 0.0, 8.0, "Seconds after the first note before it begins";
        fade = 0.0 in 0.0, 8.0, "Seconds until it is at full depth";
    }
);

/// All the numbers that a note can turn while it sounds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Knobs {
    pub sound: SynthSound,
    pub osc: [ToneSettings; TONES],
    pub over: [OverSettings; OVERS],
    pub filter: [FilterSettings; FILTERS],
}
impl Default for Knobs {
    fn default() -> Self {
        let mut k = Knobs { sound: Default::default(), osc: Default::default(), over: Default::default(), filter: Default::default() };
        (k.osc[0].on, k.filter[0].on) = (true, true);
        (k.filter[0].cutoff, k.filter[0].env) = (6000.0, 0.0);
        k
    }
}
/// The place of a knob in `Knobs`: which list, and which of its numbers.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot(u8, u8);

/// Splits `osc3.level` into `osc`, 2 and `level`.
pub(crate) fn split(name: &str) -> Option<(&str, usize, &str)> {
    let (head, rest) = name.split_once('.')?;
    let at = head.find(|c: char| c.is_ascii_digit())?;
    Some((&head[..at], head[at..].parse::<usize>().ok()?.checked_sub(1)?, rest))
}

impl Knobs {
    /// Runs on the audio thread, so it must not allocate.
    pub fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        match split(name) {
            None => self.sound.knob(name),
            Some(("osc", i, k)) => self.osc.get_mut(i)?.knob(k),
            Some(("over", i, k)) => self.over.get_mut(i)?.knob(k),
            Some(("filter", i, k)) => self.filter.get_mut(i)?.knob(k),
            _ => None,
        }
    }
    pub fn find(name: &str) -> Option<Spot> {
        let at = |list: &[&str], n: &str| list.iter().position(|x| *x == n).map(|x| x as u8);
        match split(name) {
            None => Some(Spot(0, at(SynthSound::NAMES, name)?)),
            Some(("osc", i, k)) if i < TONES => Some(Spot(1 + i as u8, at(ToneSettings::NAMES, k)?)),
            Some(("over", i, k)) if i < OVERS => Some(Spot(10 + i as u8, at(OverSettings::NAMES, k)?)),
            Some(("filter", i, k)) if i < FILTERS => Some(Spot(20 + i as u8, at(FilterSettings::NAMES, k)?)),
            _ => None,
        }
    }
    pub fn at(&mut self, s: Spot) -> Option<(&mut f32, Range)> {
        let i = s.1 as usize;
        match s.0 {
            0 => self.sound.nth(i),
            n @ 1..10 => self.osc.get_mut(n as usize - 1)?.nth(i),
            n @ 10..20 => self.over.get_mut(n as usize - 10)?.nth(i),
            n => self.filter.get_mut(n as usize - 20)?.nth(i),
        }
    }
    fn tame(&mut self) {
        self.sound.tame();
        self.osc.iter_mut().for_each(Settings::tame);
        self.over.iter_mut().for_each(Settings::tame);
        self.filter.iter_mut().for_each(Settings::tame);
    }
    /// Which tones make or bend sound that is heard, and so have to run.
    pub fn needed(&self) -> [bool; TONES] {
        let mut on: [bool; TONES] = std::array::from_fn(|i| self.osc[i].on && self.osc[i].level > SILENT);
        for _ in 0..TONES {
            for i in 0..TONES {
                if on[i] {
                    let o = &self.osc[i];
                    for (j, fm) in o.fm().into_iter().enumerate() {
                        on[j] |= (fm > 0.0 || o.ring > 0.0 && o.ring_with as usize == j) && self.osc[j].on;
                    }
                }
            }
        }
        on
    }
}

/// One synth of the stack.
#[derive(Clone, PartialEq, Debug)]
pub struct Core {
    pub knobs: Knobs,
    /// What each set of overtones is made of, one frame after another.
    pub frames: [Vec<Frame>; OVERS],
    pub gate: GateSettings,
    /// How open each step of the gate is, 0 to 1.
    pub gate_steps: Vec<f32>,
    pub motion: Links,
    pub line: LineSettings,
    pub patterns: Vec<Riff>,
    /// What every key plays, in semitones from it. Empty is the key alone.
    pub chord: Vec<i8>,
    pub fx: Vec<Slot>,
}
impl Default for Core {
    fn default() -> Self {
        Core {
            knobs: Knobs::default(),
            frames: [vec![Frame::named("saw")], vec![Frame::named("choir_a")]],
            gate: GateSettings::default(),
            gate_steps: vec![1.0; 16],
            motion: Links::default(),
            line: LineSettings::default(),
            patterns: vec![],
            chord: vec![],
            fx: vec![],
        }
    }
}

/// Whether links can turn this. The gate and the effects hear all notes together, so there the newest note counts.
pub fn linkable(name: &str) -> bool {
    Knobs::find(name).is_some() || linked_after(name)
}
/// The knobs that work on all notes together.
pub fn linked_after(name: &str) -> bool {
    match name.split_once('.') {
        Some(("gate", k)) => GateSettings::NAMES.contains(&k),
        _ => crate::auto::in_slot(name).is_some_and(|(_, k)| FxKind::ALL.iter().any(|f| crate::sounds::Effect::new(*f).knob(k).is_some())),
    }
}

fn read<T: serde::de::DeserializeOwned>(k: &str, v: &Value) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|e| format!("'{k}' is not valid: {e}"))
}
/// Sets one of the settings of `t` by its name.
pub(crate) fn within<T: Serialize + serde::de::DeserializeOwned>(t: &mut T, name: &str, k: &str, v: &Value) -> Option<Result<(), String>> {
    let mut all = json!(t);
    all.as_object()?.get(k)?;
    all[k] = v.clone();
    Some(read(name, &all).map(|x| *t = x))
}

impl Core {
    pub fn riff(&self, slot: usize) -> Option<&Riff> {
        self.patterns.get(slot)
    }
    pub fn slot(&self) -> usize {
        (self.line.slot.round() as usize).clamp(1, PATTERNS) - 1
    }
    pub fn set_character(&mut self, c: Character) {
        let s = &mut self.knobs.sound;
        (s.tone_character, s.filter_character, s.drive_character) = (c, c, c);
    }
    pub fn character(&self) -> Option<Character> {
        let s = &self.knobs.sound;
        (s.tone_character == s.filter_character && s.filter_character == s.drive_character).then_some(s.tone_character)
    }

    fn changed(&self) -> Map<String, Value> {
        let base = Core::default();
        let mut m = changed(&self.knobs.sound, &base.knobs.sound).as_object().cloned().unwrap_or_default();
        let mut put = |head: String, v: Value| {
            for (k, v) in v.as_object().into_iter().flatten() {
                m.insert(format!("{head}.{k}"), v.clone());
            }
        };
        for (i, (a, b)) in self.knobs.osc.iter().zip(&base.knobs.osc).enumerate() {
            put(format!("osc{}", i + 1), changed(a, b));
        }
        for (i, (a, b)) in self.knobs.over.iter().zip(&base.knobs.over).enumerate() {
            put(format!("over{}", i + 1), changed(a, b));
        }
        for (i, (a, b)) in self.knobs.filter.iter().zip(&base.knobs.filter).enumerate() {
            put(format!("filter{}", i + 1), changed(a, b));
        }
        put("gate".into(), changed(&self.gate, &base.gate));
        put("line".into(), changed(&self.line, &base.line));
        for i in 0..OVERS {
            if self.frames[i] != base.frames[i] {
                m.insert(format!("over{}.frames", i + 1), json!(self.frames[i]));
            }
        }
        if self.gate_steps != base.gate_steps {
            m.insert("gate.steps".into(), gate_text(&self.gate_steps).into());
        }
        m.append(&mut self.motion.changed(&base.motion));
        if !self.patterns.is_empty() {
            m.insert("patterns".into(), self.patterns.iter().map(|r| json!(r.text())).collect());
        }
        if !self.chord.is_empty() {
            m.insert("chord".into(), json!(self.chord));
        }
        if !self.fx.is_empty() {
            let one = |s: &Slot| json!({"slot": s.id, "kind": s.effect.kind(), "on": s.on, "settings": s.effect.changed()});
            m.insert("effects".into(), self.fx.iter().map(one).collect());
        }
        m
    }

    fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        match name {
            "patterns" => Some(read::<Vec<String>>(name, v).and_then(|l| {
                if l.len() > PATTERNS {
                    return Err(format!("There are {PATTERNS} patterns at most."));
                }
                self.patterns = l.iter().map(|t| Riff::read(t)).collect::<Result<_, _>>()?;
                Ok(())
            })),
            "chord" => Some(read::<Vec<i8>>(name, v).and_then(|c| {
                if c.len() > MAX_CHORD || c.iter().any(|x| x.abs() > 36) {
                    return Err(format!("'chord' is a list of at most {MAX_CHORD} semitones from -36 to 36, such as [0, 4, 7]."));
                }
                self.chord = c;
                Ok(())
            })),
            "gate.steps" => Some(v.as_str().map_or_else(|| Err("'gate.steps' is text".into()), gate_read).map(|g| self.gate_steps = g)),
            "character" => Some(read(name, v).map(|c| self.set_character(c))),
            "links" => {
                let mut new = self.motion.clone();
                let r = new.put(name, v)?;
                let stranger = new.links.iter().find(|l| !linkable(&l.to) && !new.moves(&l.to)).map(|l| l.to.clone());
                Some(r.and_then(|_| match stranger {
                    Some(k) => Err(format!("'{k}' is a setting that cannot be linked, or no setting at all.")),
                    None => {
                        self.motion = new;
                        Ok(())
                    }
                }))
            }
            _ => match split(name) {
                Some(("osc", i, k)) => within(self.knobs.osc.get_mut(i)?, name, k, v),
                Some(("over", i, "frames")) => {
                    let to = self.frames.get_mut(i)?;
                    Some(crate::overtones::read_frames(v).map(|f| *to = f))
                }
                Some(("over", i, "from_sound")) => {
                    let to = self.frames.get_mut(i)?;
                    Some(read::<String>(name, v).and_then(|p| crate::overtones::from_file(p.as_ref())).map(|f| *to = f))
                }
                Some(("over", i, "from_picture")) => {
                    let to = self.frames.get_mut(i)?;
                    Some(read::<String>(name, v).and_then(|p| crate::overtones::from_picture(p.as_ref())).map(|f| *to = f))
                }
                Some(("over", i, k)) => within(self.knobs.over.get_mut(i)?, name, k, v),
                Some(("filter", i, k)) => within(self.knobs.filter.get_mut(i)?, name, k, v),
                _ => match name.split_once('.') {
                    Some(("line", k)) => within(&mut self.line, name, k, v),
                    Some(("gate", k)) => within(&mut self.gate, name, k, v),
                    Some(("pattern", k)) => {
                        let i = k.parse::<usize>().ok().filter(|i| (1..=PATTERNS).contains(i))?;
                        let named = |t: &str| crate::super_synths::riff(t).map_or_else(|| Riff::read(t), |r| Ok(r.clone()));
                        let text = v.as_str().map(named).unwrap_or_else(|| Err("A pattern is text".into()));
                        Some(text.map(|r| {
                            if self.patterns.len() < i {
                                self.patterns.resize_with(i, Riff::default);
                            }
                            self.patterns[i - 1] = r;
                        }))
                    }
                    Some(_) => self.motion.put(name, v),
                    None => within(&mut self.knobs.sound, name, name, v),
                },
            },
        }
    }
    fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        if let Some(k) = name.strip_prefix("line.") {
            return self.line.knob(k);
        }
        if let Some(k) = name.strip_prefix("gate.") {
            return self.gate.knob(k);
        }
        if let Some((id, k)) = crate::auto::in_slot(name) {
            return self.fx.iter_mut().find(|s| s.id == id)?.effect.knob(k);
        }
        if name.starts_with("lfo") || name.starts_with("env") || name.starts_with("macro") || name.starts_with("pad.") {
            return self.motion.knob(name);
        }
        self.knobs.knob(name)
    }
    fn tame(&mut self) {
        self.knobs.tame();
        self.gate.tame();
        self.gate_steps.truncate(MAX_GATE);
        self.gate_steps.iter_mut().for_each(|g| tame(g, 0.0, 1.0));
        if self.gate_steps.is_empty() {
            self.gate_steps.push(1.0);
        }
        self.line.tame();
        self.motion.tame(linkable);
        self.patterns.truncate(PATTERNS);
        self.patterns.iter_mut().for_each(Riff::tame);
        self.chord.truncate(MAX_CHORD);
        self.chord.iter_mut().for_each(|c| *c = (*c).clamp(-36, 36));
        for (f, d) in self.frames.iter_mut().zip(Core::default().frames) {
            f.truncate(MAX_FRAMES);
            if f.is_empty() {
                *f = d;
            }
        }
        crate::bass::tame_chain(&mut self.fx);
    }
    /// Takes over the parts that are to stay.
    fn keep(&mut self, old: &Core, parts: &[Part]) {
        let k = &mut self.knobs;
        for p in parts {
            match p {
                Part::Tones => {
                    (k.osc, k.over) = (old.knobs.osc, old.knobs.over);
                    self.frames = old.frames.clone();
                }
                Part::Filters => k.filter = old.knobs.filter,
                Part::Movement => self.motion = old.motion.clone(),
                Part::Notes => {
                    (self.line, self.patterns, self.chord) = (old.line, old.patterns.clone(), old.chord.clone());
                    (k.sound.voicing, k.sound.glide, k.sound.strum) = (old.knobs.sound.voicing, old.knobs.sound.glide, old.knobs.sound.strum);
                }
                Part::Gate => (self.gate, self.gate_steps) = (old.gate, old.gate_steps.clone()),
                Part::Effects => self.fx = old.fx.clone(),
            }
        }
    }
}

pub fn gate_text(g: &[f32]) -> String {
    g.iter().map(|v| crate::sounds::round(*v).to_string()).collect::<Vec<_>>().join(" ")
}
/// A ready-made rhythm by its name, or one that is written out.
fn gate_read(t: &str) -> Result<Vec<f32>, String> {
    crate::super_synths::gate(t).map_or_else(|| gate_steps(t), |g| Ok(g.clone()))
}
pub fn gate_steps(t: &str) -> Result<Vec<f32>, String> {
    let one = |w: &str| match w {
        "x" => Ok(1.0),
        "-" => Ok(0.0),
        w => w.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v)).ok_or(format!("'{w}' is not a step of the gate. Write 0 to 1, x for open or - for closed.")),
    };
    let g = t.split_whitespace().map(one).collect::<Result<Vec<_>, _>>()?;
    if g.is_empty() || g.len() > MAX_GATE { Err(format!("The gate has 1 to {MAX_GATE} steps.")) } else { Ok(g) }
}

settings!(
    /// Where a stacked synth sits.
    #[derive(Copy)]
    LayerSettings {
        on: bool = true, "Whether this layer sounds";
        ---
        volume = 0.0 in -60.0, 6.0, "Volume of this layer in dB";
        pan = 0.0 in -1.0, 1.0, "Left or right";
        shift = 0.0 in -36.0, 36.0, "Semitones above or below the first synth";
        low = 0.0 in 0.0, 127.0, "The lowest key it plays. 60 is C5. Whole numbers";
        high = 127.0 in 0.0, 127.0, "The highest key it plays";
        soft = 0.0 in 0.0, 1.0, "Plays only notes at least this hard";
        hard = 1.0 in 0.0, 1.0, "Plays only notes at most this hard";
    }
);
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Layer {
    pub set: LayerSettings,
    pub core: Core,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct SuperSynth {
    pub core: Core,
    /// Up to three more, `stack2` to `stack4`.
    pub stack: Vec<Layer>,
    /// What stays when a ready-made or random sound is put on.
    pub keep: Vec<Part>,
}

impl SuperSynth {
    /// Everything that differs from a new one, by the names an assistant uses.
    pub fn changed(&self) -> Value {
        let mut m = self.core.changed();
        for (i, l) in self.stack.iter().enumerate() {
            let head = format!("stack{}", i + 2);
            for (k, v) in changed(&l.set, &LayerSettings::default()).as_object().into_iter().flatten() {
                m.insert(format!("{head}.{k}_"), v.clone());
            }
            m.extend(l.core.changed().into_iter().map(|(k, v)| (format!("{head}.{k}"), v)));
        }
        if !self.stack.is_empty() {
            m.insert("stack".into(), (self.stack.len() + 1).into());
        }
        if !self.keep.is_empty() {
            m.insert("keep".into(), json!(self.keep));
        }
        short(Value::Object(m))
    }
    /// The synth and the rest of the name that `stack2.osc1.level` speaks of.
    pub fn layer_mut<'a>(&mut self, name: &'a str) -> Option<(&mut Core, &'a str)> {
        match split(name) {
            Some(("stack", 0, k)) => Some((&mut self.core, k)),
            Some(("stack", i, k)) => Some((&mut self.stack.get_mut(i - 1)?.core, k)),
            _ => Some((&mut self.core, name)),
        }
    }
    /// Goes through the effects of every layer.
    pub fn chains(&mut self, mut f: impl FnMut(&mut Vec<Slot>)) {
        f(&mut self.core.fx);
        self.stack.iter_mut().for_each(|l| f(&mut l.core.fx));
    }
    /// Sets what is not a plain number. Effects are the business of whoever knows them.
    pub fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        match name {
            "stack" => {
                return Some(match v.as_u64() {
                    Some(n @ 1..=4) => {
                        self.stack.resize_with(n as usize - 1, Layer::default);
                        Ok(())
                    }
                    _ => Err(format!("'stack' is how many synths play together, 1 to {}.", EXTRA + 1)),
                });
            }
            "keep" => return Some(read(name, v).map(|k| self.keep = k)),
            "roll" => {
                return Some(match v.as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0) {
                    Some(n) => {
                        self.roll(n);
                        Ok(())
                    }
                    None => Err(format!("'roll' is a whole number from 1 to {}.", u32::MAX)),
                });
            }
            _ => {}
        }
        if let Some(("stack", i, k)) = split(name)
            && i > 0
            && let Some(own) = k.strip_suffix('_')
        {
            return within(&mut self.stack.get_mut(i - 1)?.set, name, own, v);
        }
        let (core, k) = self.layer_mut(name)?;
        core.put(k, v)
    }
    /// Another sound on top of this one, which keeps what is to stay.
    pub fn replace(&mut self, new: &SuperSynth) {
        let old = std::mem::replace(self, new.clone());
        self.core.keep(&old.core, &old.keep);
        // The ready-made sounds that have no notes of their own leave those that are there.
        if self.core.patterns.is_empty() && !old.core.patterns.is_empty() && !old.keep.contains(&Part::Notes) {
            (self.core.patterns, self.core.line) = (old.core.patterns, old.core.line);
        }
        self.keep = old.keep;
    }
    /// A new sound by chance. The same number always gives the same one.
    pub fn roll(&mut self, seed: u32) {
        let new = SuperSynth { core: crate::roll::core(seed), ..SuperSynth::default() };
        let old = std::mem::replace(self, new);
        self.core.keep(&old.core, &old.keep);
        self.keep = old.keep;
    }
}

impl Settings for SuperSynth {
    fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        if let Some(("stack", i, k)) = split(name)
            && i > 0
            && let Some(own) = k.strip_suffix('_')
        {
            return self.stack.get_mut(i - 1)?.set.knob(own);
        }
        let (core, k) = self.layer_mut(name)?;
        core.knob(k)
    }
    fn tame(&mut self) {
        self.core.tame();
        self.stack.truncate(EXTRA);
        for l in &mut self.stack {
            l.set.tame();
            l.core.tame();
        }
        self.keep.truncate(Part::ALL.len());
    }
    fn describe() -> Value {
        let mut m = SynthSound::describe().as_object().cloned().unwrap_or_default();
        let mut more = |k: &str, v: Value| m.insert(k.into(), v);
        let d = Knobs::default();
        more("osc1", json!({"about": "Tone 1 of 6. Write osc1.wave and so on, up to osc6. Only osc1 is on at first", "settings": ToneSettings::describe()}));
        more("over1", json!({"about": "Overtones 1 of 2, a sound built from single overtones. Heard when a tone has the wave Over1. Write over1.tilt and so on", "settings": OverSettings::describe()}));
        let frames: Map<_, _> = crate::overtones::NAMED.iter().map(|n| (n.0.to_string(), json!(n.1))).collect();
        more("over1.frames", json!({"about": "What it is made of: a list of 1 to 64 frames that over1.place and over1.run move through. A frame is a ready-made name, or how loud each overtone is, as '1 0.5 0.33 0 0.2'. Give two or more to blend between them", "ready_made": frames}));
        more("over1.from_sound", json!({"about": "Makes the frames from a recording of one note: the path of a sound file"}));
        more("over1.from_picture", json!({"about": "Makes the frames from a PNG picture: left to right is time, bottom to top the overtones, bright is loud. The path of the file"}));
        more("filter1", json!({"about": format!("Filter 1 of 2. Write filter1.cutoff and so on. Filter 1 is on at first with its cutoff at {} Hz, filter 2 is off", d.filter[0].cutoff), "settings": FilterSettings::describe()}));
        more("gate", json!({"about": "A rhythm that opens and closes the volume (trance gate). Write gate.on and so on", "settings": GateSettings::describe()}));
        more("gate.steps", json!({"about": "Its rhythm as text, 1 to 64 steps: x is open, - closed, 0 to 1 in between. Or the name of a ready-made one, from synth_gates in get_sounds"}));
        for (k, v) in LineSettings::describe().as_object().into_iter().flatten() {
            more(&format!("line.{k}"), v.clone());
        }
        let mut about = |k: &str, about: &str| more(k, json!({"about": about}));
        about("character", "Sets tone_character, filter_character and drive_character together: Clean (exact), Warm (round, like a valve amplifier), Vintage (sags and drifts, like an old synth) or Aggressive (hard and bright)");
        about("chord", "What every key plays, in semitones from it: [0, 4, 7] is a major chord. [] is the key alone. At most 8");
        about("pattern.1", "One of the 16 step patterns, pattern.1 to pattern.16, as text with 1 to 64 steps, such as '0! - 12~ 0:0.25@0.5'. A step is semitones from the held notes or - for a rest; then ~ slides into the next step, ! is an accent, ^2 sweeps up over 2 steps of the song and v0.5 down over half a step, /-1 bends down a semitone by its end, :0.25 how much of the step sounds (0.5 otherwise), @0.5 how loud it is. Or the name of a ready-made one, from synth_patterns in get_sounds. With line.mode Pattern a held chord plays it as a chord; with Arp it gives the rhythm");
        about("patterns", "All patterns as a list of such texts. Replaces them all");
        about("effects", "The effects, in order, as for set_insert: [{kind, on, settings}], with 'slot' to keep one that is there. All kinds but Limiter and Duck. Replaces the whole chain");
        about("stack", "How many synths play together, 1 to 4. The others are written with stack2., stack3. and stack4. in front of any setting here: stack2.osc1.wave. A new one is a plain saw");
        more("stack2.volume_", json!({"about": "Where a stacked synth sits. These end with an underscore, so that they are not taken for the settings of its sound: stack2.volume_ and so on", "settings": LayerSettings::describe()}));
        let mut about = |k: &str, about: &str| more(k, json!({"about": about}));
        about("keep", "Which parts stay when a ready-made or random sound is put on: a list of Tones, Filters, Movement, Notes, Gate and Effects");
        about("roll", "Makes a new sound by chance from a whole number, 1 to 4294967295. The same number always gives the same sound");
        m.append(&mut Links::describe());
        Value::Object(m)
    }
}

// In a song only what differs from a new synth is written, by the same names, so that four synths of 300
// settings stay small and new settings can join later.
impl Serialize for SuperSynth {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut v = self.changed();
        // Assistants read effects in short. A song keeps them whole, as the mixer does.
        for (i, core) in std::iter::once(&self.core).chain(self.stack.iter().map(|l| &l.core)).enumerate() {
            if !core.fx.is_empty() {
                let name = if i == 0 { "effects".into() } else { format!("stack{}.effects", i + 1) };
                v[name] = serde_json::to_value(&core.fx).map_err(serde::ser::Error::custom)?;
            }
        }
        v.serialize(s)
    }
}
impl<'de> Deserialize<'de> for SuperSynth {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let m = Map::<String, Value>::deserialize(d)?;
        let mut s = SuperSynth::default();
        if let Some(n) = m.get("stack") {
            s.put("stack", n);
        }
        for (k, v) in &m {
            // Anything a newer version wrote and this one does not know is left out.
            if k == "effects" || k.ends_with(".effects") {
                #[derive(Deserialize)]
                struct Written {
                    slot: u32,
                    kind: FxKind,
                    on: bool,
                    settings: Value,
                }
                // The short form is in the sounds that come with the app.
                let short = |w: Written| {
                    let mut effect = crate::sounds::Effect::old(w.kind, &w.settings)?;
                    if w.kind.large() {
                        effect.turn(w.settings.as_object()?).ok()?;
                    }
                    Some(Slot { id: w.slot, on: w.on, effect })
                };
                let list = match serde_json::from_value::<Vec<Slot>>(v.clone()) {
                    Ok(l) => l,
                    Err(_) => serde_json::from_value::<Vec<Written>>(v.clone()).map_err(serde::de::Error::custom)?.into_iter().filter_map(short).collect(),
                };
                if let Some((core, _)) = s.layer_mut(k) {
                    core.fx = list;
                }
            } else if !matches!(k.as_str(), "stack" | "roll") {
                match (s.knob(k), v.as_f64()) {
                    (Some((x, _)), Some(new)) => *x = new as f32,
                    _ => drop(s.put(k, v)),
                }
            }
        }
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::{Link, Source};
    use crate::sounds::put_slot;

    #[test]
    fn everything_has_a_name_and_survives_saving() {
        let mut s = SuperSynth::default();
        assert_eq!(s.changed(), json!({}), "a new one has nothing to tell");
        s.put("stack", &json!(3)).unwrap().unwrap();
        let mut n = 0.013;
        let mut all: Vec<String> = SynthSound::NAMES.iter().map(|k| k.to_string()).collect();
        for (h, count, names) in [("osc", 6, ToneSettings::NAMES), ("over", 2, OverSettings::NAMES), ("filter", 2, FilterSettings::NAMES)] {
            all.extend((1..=count).flat_map(|i| names.iter().map(move |k| format!("{h}{i}.{k}"))));
        }
        for k in &all {
            assert_eq!(s.core.knobs.at(Knobs::find(k).unwrap()).unwrap().1, s.core.knobs.knob(k).unwrap().1, "{k}");
            assert!(linkable(k));
        }
        all.extend(GateSettings::NAMES.iter().map(|k| format!("gate.{k}")));
        all.extend(["lfo2.rate", "env6.attack", "macro8", "pad.y", "line.swing"].map(String::from));
        let more: Vec<_> = all.iter().map(|k| format!("stack3.{k}")).collect();
        all.extend(more);
        all.extend(LayerSettings::NAMES.iter().map(|k| format!("stack2.{k}_")));
        for k in &all {
            let (x, r) = s.knob(k).unwrap_or_else(|| panic!("{k}"));
            n = (n * 1.7f32 + 0.031).fract();
            *x = r.lo + (r.hi - r.lo) * n;
        }
        for (k, v) in [
            ("osc2.wave", json!("Over1")), ("osc2.on", json!(true)), ("osc3.ring_with", json!("Tone5")), ("filter2.kind", json!("Vowel")),
            ("gate.on", json!(true)), ("gate.steps", json!("x - 0.5 x")), ("over1.frames", json!(["saw", "1 0 0.5"])), ("character", json!("Warm")),
            ("chord", json!([0, 3, 7])), ("pattern.3", json!("0 7@0.5 12")), ("line.mode", json!("Arp")), ("voicing", json!("Legato")), ("lfo1.shape", json!("Square")),
            ("links", json!([{"from": "Macro1", "to": "osc1.level", "amount": 0.5}, {"from": "Lfo1", "to": "fx1.reverb_mix", "amount": 0.5}])),
            ("stack2.on_", json!(false)), ("stack3.osc4.wave", json!("Sine")), ("keep", json!(["Effects"])),
        ] {
            s.put(k, &v).unwrap_or_else(|| panic!("{k}")).unwrap();
        }
        assert!(s.put("links", &json!([{"from": "Macro1", "to": "nothing", "amount": 0.5}])).unwrap().is_err());
        assert_eq!(s.core.motion.links.len(), 2, "a wrong list changes nothing");
        assert!(s.put("nothing", &json!(1)).is_none() && s.put("stack4.osc1.on", &json!(true)).is_none() && s.put("stack", &json!(9)).unwrap().is_err());
        put_slot(&mut s.core.fx, 0, FxKind::Reverb);
        *s.knob("fx1.reverb_mix").unwrap().0 = 0.7;
        put_slot(&mut s.stack[1].core.fx, 0, FxKind::Chorus);
        s.tame();
        let text = serde_json::to_string(&s).unwrap();
        let again = serde_json::from_str::<SuperSynth>(&text).unwrap();
        assert_eq!(again.changed(), s.changed());
        assert_eq!(again, s);
    }

    #[test]
    fn a_new_sound_leaves_what_is_kept() {
        let mut s = SuperSynth::default();
        s.core.chord = vec![0, 7];
        put_slot(&mut s.core.fx, 0, FxKind::Delay);
        s.core.motion.links.push(Link { from: Source::Lfo1, by: Source::Always, to: "tune".into(), amount: 0.1 });
        s.keep = vec![Part::Effects, Part::Notes];
        let old = s.clone();
        s.roll(7);
        assert!(s.core.fx == old.core.fx && s.core.chord == old.core.chord && s.keep == old.keep);
        assert!(s.core.knobs.osc != old.core.knobs.osc && s.core.motion != old.core.motion);
        let first = s.clone();
        s.roll(8);
        assert!(s != first);
        s.roll(7);
        assert_eq!(s, first, "the same number gives the same sound");
    }
}
