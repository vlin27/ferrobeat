//! Strings, guitar and keys: pianos, guitars, basses, bowed and blown instruments and organs, from measurements or
//! from a modelled string, with the way they are played, their body, an amplifier, movement, patterns and effects.

use crate::bass::{Character, LineSettings, PATTERNS, Riff, fits};
use crate::motion::Links;
use crate::sounds::{FxKind, Held, Numbered, Organ, Range, Settings, Slot, Struck, changed, choices, settings, short, tame};
pub use crate::super_synth::Voicing;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, json};

pub const RESONATORS: usize = 8;
pub const MAX_VOICES: usize = 32;
/// The most strings an instrument can have.
pub const STRINGS: usize = 12;
/// The number of articulations that keys can choose.
pub const SWITCHES: usize = Art::ALL.len();

choices!(
    /// What makes the sound.
    Engine {
        Struck "Struck or plucked, measured", Held "Bowed, blown or sung, measured", Organ "Organ", String "Modelled string",
    }
);
choices!(
    /// What happens to notes that are played together.
    Style { AsPlayed "As written", Strum "Strummed", Guitar "Guitar chords" }
);
choices!(
    /// What one key plays.
    Chord {
        Keys "The key alone", Power "Power chord", Octave "Octave", Major "Major", Minor "Minor", Sus2 "Suspended 2",
        Sus4 "Suspended 4", Seven "Seventh", Major7 "Major seventh", Minor7 "Minor seventh", Add9 "Major with ninth",
        Dim "Diminished", Scale "Major or minor, by the key",
    }
);
impl Chord {
    /// In semitones above the key. `key` is the key that is pressed, and `home` that of the song's scale.
    pub fn notes(self, key: i32, home: i32) -> &'static [i32] {
        match self {
            Chord::Keys => &[0],
            Chord::Power => &[0, 7, 12],
            Chord::Octave => &[0, 12],
            Chord::Major => &[0, 4, 7],
            Chord::Minor => &[0, 3, 7],
            Chord::Sus2 => &[0, 2, 7],
            Chord::Sus4 => &[0, 5, 7],
            Chord::Seven => &[0, 4, 7, 10],
            Chord::Major7 => &[0, 4, 7, 11],
            Chord::Minor7 => &[0, 3, 7, 10],
            Chord::Add9 => &[0, 4, 7, 14],
            Chord::Dim => &[0, 3, 6],
            Chord::Scale => match (key - home).rem_euclid(12) {
                2 | 4 | 9 => &[0, 3, 7],
                11 => &[0, 3, 6],
                _ => &[0, 4, 7],
            },
        }
    }
}
choices!(
    /// The open strings.
    Tuning {
        Guitar "Guitar", DropD "Guitar, low string down to D", HalfDown "Guitar, half a step down", OpenG "Guitar, open G",
        Seven "Seven-string guitar", Baritone "Baritone guitar", Bass "Bass, four strings", Bass5 "Bass, five strings",
        Ukulele "Ukulele", Banjo "Banjo", Mandolin "Mandolin", Sitar "Sitar", Violin "Violin", Cello "Cello",
    }
);
impl Tuning {
    /// The keys of the open strings, from the thickest to the thinnest. 60 is C5.
    pub fn strings(self) -> &'static [u8] {
        match self {
            Tuning::Guitar => &[40, 45, 50, 55, 59, 64],
            Tuning::DropD => &[38, 45, 50, 55, 59, 64],
            Tuning::HalfDown => &[39, 44, 49, 54, 58, 63],
            Tuning::OpenG => &[38, 43, 50, 55, 59, 62],
            Tuning::Seven => &[35, 40, 45, 50, 55, 59, 64],
            Tuning::Baritone => &[35, 40, 45, 50, 54, 59],
            Tuning::Bass => &[28, 33, 38, 43],
            Tuning::Bass5 => &[23, 28, 33, 38, 43],
            Tuning::Ukulele => &[60, 64, 67, 69],
            Tuning::Banjo => &[50, 55, 59, 62, 67],
            Tuning::Mandolin => &[55, 62, 69, 76],
            Tuning::Sitar => &[36, 43, 48, 55, 60, 65],
            Tuning::Violin => &[55, 62, 69, 76],
            Tuning::Cello => &[36, 43, 50, 57],
        }
    }
}
choices!(
    /// Which way the hand goes over the strings.
    Stroke { Down "Down", Up "Up", Alternate "Down and up" }
);
choices!(
    /// A way to play a note.
    Art {
        Plain "Plain", Muted "Muted with the palm", Dead "Dead, no pitch", Harmonic "Harmonic", Slap "Slapped", Tap "Tapped",
        Short "Short", Marked "Marked", Tremolo "Tremolo", Swell "Swell", SlideIn "Slide into it", Fall "Falls off at the end",
    }
);
choices!(
    /// What picks the sound up from the strings.
    Coil { None "None", Single "Single coil, bright", Double "Double coil, round" }
);
choices!(
    /// Whose body or soundboard resonates.
    BodyShape {
        Own "Your own", Large "Large guitar", Small "Small guitar", Classical "Classical guitar", Violin "Violin", Cello "Cello",
        Upright "Double bass", Board "Piano soundboard", Drum "Banjo skin", Gourd "Gourd", Tin "Metal cone",
    }
);
impl BodyShape {
    /// Frequency in Hz, ring in seconds and level in dB of each resonance.
    pub fn peaks(self) -> &'static [[f32; 3]] {
        match self {
            BodyShape::Own => &[],
            BodyShape::Large => &[[98.0, 0.16, 1.0], [195.0, 0.12, 0.0], [285.0, 0.09, -4.0], [390.0, 0.08, -6.0], [560.0, 0.06, -8.0], [880.0, 0.04, -9.0], [1900.0, 0.02, -10.0], [3600.0, 0.012, -11.0]],
            BodyShape::Small => &[[118.0, 0.13, -1.0], [225.0, 0.1, 1.0], [340.0, 0.08, -3.0], [470.0, 0.07, -5.0], [690.0, 0.05, -7.0], [1100.0, 0.035, -8.0], [2300.0, 0.018, -9.0], [4100.0, 0.01, -11.0]],
            BodyShape::Classical => &[[102.0, 0.18, 2.0], [204.0, 0.14, 1.0], [270.0, 0.09, -5.0], [365.0, 0.08, -6.0], [520.0, 0.06, -9.0], [800.0, 0.04, -11.0], [1500.0, 0.025, -13.0], [2900.0, 0.013, -15.0]],
            BodyShape::Violin => &[[275.0, 0.1, 0.0], [460.0, 0.09, 1.0], [550.0, 0.08, 0.0], [720.0, 0.05, -5.0], [1050.0, 0.04, -4.0], [1700.0, 0.025, -5.0], [2500.0, 0.018, 0.0], [3300.0, 0.012, -4.0]],
            BodyShape::Cello => &[[104.0, 0.12, 0.0], [175.0, 0.1, 1.0], [225.0, 0.09, 0.0], [310.0, 0.06, -5.0], [600.0, 0.04, -5.0], [1000.0, 0.03, -6.0], [1700.0, 0.02, -5.0], [2600.0, 0.014, -8.0]],
            BodyShape::Upright => &[[62.0, 0.16, 1.0], [101.0, 0.13, 1.0], [148.0, 0.1, -3.0], [215.0, 0.08, -5.0], [380.0, 0.05, -7.0], [680.0, 0.035, -9.0], [1200.0, 0.02, -11.0], [2100.0, 0.013, -14.0]],
            BodyShape::Board => &[[62.0, 0.22, -3.0], [92.0, 0.2, -2.0], [135.0, 0.17, -3.0], [190.0, 0.15, -4.0], [330.0, 0.11, -6.0], [610.0, 0.08, -8.0], [1200.0, 0.05, -10.0], [2600.0, 0.025, -12.0]],
            BodyShape::Drum => &[[290.0, 0.07, 2.0], [450.0, 0.06, 1.0], [620.0, 0.05, 0.0], [840.0, 0.04, -1.0], [1250.0, 0.03, -2.0], [2100.0, 0.02, -3.0], [3300.0, 0.013, -5.0], [5200.0, 0.008, -8.0]],
            BodyShape::Gourd => &[[165.0, 0.12, 0.0], [310.0, 0.1, 1.0], [520.0, 0.08, -2.0], [900.0, 0.06, -3.0], [1500.0, 0.045, -4.0], [2400.0, 0.03, -4.0], [3800.0, 0.018, -6.0], [5600.0, 0.01, -9.0]],
            BodyShape::Tin => &[[210.0, 0.09, -1.0], [430.0, 0.1, 1.0], [790.0, 0.09, 2.0], [1250.0, 0.07, 1.0], [1900.0, 0.05, 0.0], [2850.0, 0.035, -1.0], [4200.0, 0.022, -4.0], [6100.0, 0.012, -7.0]],
        }
    }
}
choices!(
    /// Which strings ring along.
    Sympathy { Notes "All twelve notes", Open "The open strings of the tuning" }
);
choices!(
    /// The amplifier.
    AmpKind {
        Glass "Glass: clean and sparkling", Tweed "Tweed: warm, breaks up early", Stack "Stack: classic rock", Lead "Lead: singing",
        Modern "Modern: tight and heavy", Bass "Bass amplifier", Solid "Transistor: hard and dry", Fuzz "Fuzz box", Radio "Old radio",
    }
);
choices!(
    /// The loudspeaker box.
    Cabinet {
        Off "None", Tiny "Tiny practice speaker", Open1 "Open box, one speaker", Open2 "Open box, two speakers", Closed4 "Closed box, four speakers",
        Bass8 "Bass box, eight small speakers", Bass15 "Bass box, one large speaker", Horn "Wooden box with a horn",
    }
);

settings!(
    /// What holds for the whole instrument.
    #[derive(Copy)]
    Sound {
        engine: Engine = Engine::Struck, "What makes the sound: Struck (pianos, guitars, basses, harps, mallets, from measurements, see struck.body), Held (bowed, blown and sung, from measurements, see held.body), Organ (see organ.bar_8 and so on) or String (a string worked out from scratch, see string.decay and so on)";
        voicing: Voicing = Voicing::Poly, "Poly (chords), Mono (one note at a time, each with a new start) or Legato (one at a time, overlapping notes flow into each other, as hammer-ons do)";
        glide_always: bool = false, "Slide between all notes, instead of only between those that overlap";
        tone_character: Character = Character::Clean, "How the sound of each note is worked out: Clean, Warm, Vintage or Aggressive. 'character' sets all three";
        filter_character: Character = Character::Clean, "How the pickup and the wah are worked out: Clean, Warm, Vintage or Aggressive";
        drive_character: Character = Character::Clean, "How the amplifier distorts: Clean, Warm, Vintage or Aggressive";
        ---
        level = 0.0 in -36.0, 24.0, "Volume of the whole, in dB, after the amplifier and the effects. What a link adds to it comes before the amplifier and drives it";
        tune = 0.0 in -36.0, 36.0, "Pitch of everything, in semitones. 0.01 is a cent, 12 an octave";
        attack = 0.001 in 0.001, 8.0 log, "Fade-in of each note on top of the instrument's own, in seconds";
        decay = 2.0 in 0.005, 20.0 log, "Time to fall to 'sustain', in seconds";
        sustain = 1.0 in 0.0, 1.0, "What is left while the note is held. 1 leaves the instrument as it is";
        velocity = 1.0 in 0.0, 1.0, "How much softer notes are also quieter. 1 is as on the real instrument, 0 makes all equally loud";
        voices = 24.0 in 1.0, 32.0, "How many notes can sound at once. The oldest gives way. Whole numbers";
        length = 1.0 in 0.05, 1.0, "How much of its written length each note sounds";
        pedal = 0.0 in 0.0, 1.0, "The sustain pedal: from 0.5 on it is down, and notes ring on until it comes up. Automate it";
        glide = 0.0 in 0.0, 4.0, "Time to slide from one note to the next, in seconds";
        glide_by_distance = 0.0 in 0.0, 1.0, "Makes 'glide' the time for an octave: 0 takes the same time for every distance, 1 longer for wider ones";
        glide_touch = 0.0 in 0.0, 1.0, "How much faster hard notes slide than soft ones";
        vibrato = 0.0 in 0.0, 100.0, "Wavers the pitch by this many cents, as a finger on a string does";
        vibrato_rate = 5.2 in 0.1, 15.0, "Speed of that in Hz";
        vibrato_delay = 0.35 in 0.0, 4.0, "Seconds until it comes in";
        sweep_pitch = 0.0 in 0.0, 24.0, "How far a note's own sweep moves the pitch, in semitones. For whammy bar dives";
        sweep_round = 0.0 in 0.0, 2.0, "Makes each sweep go and come back. 0 is one way only";
        accent = 0.3 in 0.0, 1.0, "How much louder accented steps of a pattern are";
        key_spread = 0.0 in 0.0, 1.0, "Puts low keys on the left and high keys on the right, as they sound to a pianist";
        key_stretch = 0.0 in -50.0, 50.0, "Tunes the highest key this many cents higher and the lowest that much lower, as piano tuners do. 0 is exact";
        key_mistune = 0.0 in 0.0, 100.0, "Puts every key out of tune by up to this many cents, always the same for the same key";
        key_even = 0.0 in 0.0, 1.0, "Lets high keys ring as long as low ones. 0 is natural";
        key_soften = 0.0 in 0.0, 1.0, "Makes high keys quieter, so that melodies do not pierce. 1 is 12 dB less four octaves up";
    }
);

settings!(
    /// How it is played.
    #[derive(Copy)]
    PlaySettings {
        style: Style = Style::AsPlayed, "AsPlayed (notes as they are written), Strum (notes that begin together are strummed) or Guitar (a chord is laid over the strings of 'tuning' as a guitarist holds it, then strummed)";
        chord: Chord = Chord::Keys, "What one key plays: Keys (itself), Power, Octave, Major, Minor, Sus2, Sus4, Seven, Major7, Minor7, Add9, Dim or Scale (major or minor, whichever fits the key of play.home)";
        tuning: Tuning = Tuning::Guitar, "The open strings: Guitar, DropD, HalfDown, OpenG, Seven, Baritone, Bass, Bass5, Ukulele, Banjo, Mandolin, Sitar, Violin or Cello";
        stroke: Stroke = Stroke::Down, "Strum: Down (from the low string), Up, or Alternate. In a pattern, Alternate goes down on even steps and up on odd ones";
        one_per_string: bool = false, "A string sounds one note at a time, so a new note on it stops the last. Style Guitar always works like this";
        articulation: Art = Art::Plain, "How notes are played: Plain, Muted (palm on the strings), Dead (no pitch), Harmonic, Slap, Tap, Short, Marked, Tremolo, Swell, SlideIn or Fall";
        hard_articulation: Art = Art::Plain, "How notes at least as hard as play.hard_from are played instead";
        switches: bool = false, "Keys choose the articulation: the 12 keys from play.switch_key up are Plain, Muted, Dead and so on in this order, and make no sound themselves";
        latch: bool = false, "Notes go on after the keys are let go, until the next ones begin";
        ---
        home = 0.0 in 0.0, 11.0, "Chord Scale: the major key the song is in. 0 is C, 1 C sharp, 2 D and so on. For a minor key take the one 3 semitones above. Whole numbers";
        fret = 0.0 in 0.0, 12.0, "Style Guitar: the lowest fret the hand reaches. 0 is open chords. Whole numbers";
        strum = 0.018 in 0.0, 0.25, "Seconds from one string to the next";
        strum_even = 0.0 in -1.0, 1.0, "Above 0 the strum slows down towards its end, below 0 it speeds up";
        up_softer = 0.25 in 0.0, 1.0, "How much quieter strokes upwards are. They also leave out the two lowest strings of a chord with five or more";
        hard_from = 1.0 in 0.0, 1.0, "From how hard on play.hard_articulation takes over";
        switch_key = 0.0 in 0.0, 115.0, "The first of the keys that choose the articulation. Whole numbers";
        mute = 0.5 in 0.0, 1.0, "Articulation Muted: how firmly the palm lies on the strings";
        harmonic = 2.0 in 2.0, 8.0, "Articulation Harmonic: which one. 2 is at the 12th fret, 3 at the 7th, 4 at the 5th. Whole numbers";
        slide_from = -3.0 in -12.0, 12.0, "Articulation SlideIn: semitones from the note where the slide begins";
        tremolo_rate = 11.0 in 2.0, 25.0, "Articulation Tremolo: strokes per second";
        swell_time = 0.6 in 0.05, 8.0 log, "Articulation Swell: seconds until it is loud";
        fall_by = 7.0 in 0.0, 24.0, "Articulation Fall: how many semitones the note drops after it ends";
        human_time = 0.0 in 0.0, 0.05, "Every note is late by a random part of this many seconds";
        human_pitch = 0.0 in 0.0, 30.0, "Every note is off by up to this many cents";
        human_loud = 0.0 in 0.0, 1.0, "Every note differs in strength. 1 is up to 6 dB";
        pick_noise = -60.0 in -60.0, 0.0, "Extra click of the pick or finger, in dB. -60 is off";
        fret_noise = -60.0 in -60.0, 0.0, "Knock of the string on the frets when a note begins, in dB. -60 is off";
        slide_noise = -60.0 in -60.0, 0.0, "Squeak of the finger while a note slides, in dB. -60 is off";
        release_noise = -60.0 in -60.0, 0.0, "Noise when a note is let go: a finger, a damper or a key, in dB. -60 is off";
        double_level = -60.0 in -60.0, 0.0, "Plays every note a second time, as a second guitarist would, in dB. -60 is off";
        double_time = 0.018 in 0.0, 0.05, "How many seconds the second one is late";
        double_pitch = 6.0 in 0.0, 50.0, "How many cents the second one is out of tune";
        double_width = 1.0 in 0.0, 1.0, "How far the two are apart: 1 is hard left and right";
        harmony = 7.0 in -24.0, 24.0, "Semitones from the note to a second voice that plays along";
        harmony_level = -60.0 in -60.0, 0.0, "Volume of that voice in dB. -60 is off";
    }
);

settings!(
    /// A string worked out from scratch, for engine String.
    #[derive(Copy)]
    StringSettings {
        odd: bool = false, "The first string has only odd overtones, which is hollow, like a clarinet or a closed pipe";
        odd_2: bool = false, "The same for the second string";
        ---
        decay = 4.0 in 0.02, 60.0 log, "Seconds until the first string has faded by 60 dB, on C5. Lower keys ring longer and higher ones shorter unless key_even is up";
        high_decay = 0.7 in 0.01, 30.0 log, "The same for its high overtones, at the frequency of string.high_from. Shorter is duller, like nylon";
        high_from = 4000.0 in 500.0, 12000.0 log, "The frequency in Hz that string.high_decay speaks of";
        steep = 0.0 in 0.0, 1.0, "How abruptly the overtones above that die";
        stiff = 0.0 in 0.0, 200.0, "How many cents sharp the tenth overtone is, because the string is stiff. A piano has about 10 to 40, bells far more";
        ratio_2 = 1.0 in 0.25, 4.0 log, "Pitch of the second string as a multiple of the first. 2 is an octave above";
        detune_2 = 4.0 in -100.0, 100.0, "Cents by which the second string is out of tune, which makes it beat";
        decay_2 = 4.0 in 0.02, 60.0 log, "Decay of the second string, in seconds";
        high_decay_2 = 0.7 in 0.01, 30.0 log, "The same for its high overtones";
        mix = 0.0 in 0.0, 1.0, "0 is only the first string, 1 only the second";
        apart = 0.0 in 0.0, 1.0, "Puts the first string on the left and the second on the right";
        couple = 0.0 in 0.0, 1.0, "How much the two strings shake each other through the bridge";
        pluck = 0.0 in -60.0, 6.0, "Strength of the pluck in dB: a sharp push. -60 is off";
        noise = -60.0 in -60.0, 6.0, "Noise that drives the string in dB: a bow, breath or brush. -60 is off";
        noise_rate = 20000.0 in 50.0, 20000.0 log, "How fast that noise changes, in Hz. Low is a grainy rattle";
        at = 0.18 in 0.01, 0.5, "Where it is plucked, as a part of its length. Near 0 is thin and nasal, 0.5 hollow";
        push_attack = 0.001 in 0.0005, 8.0 log, "Fade-in of the noise, in seconds";
        push_decay = 0.03 in 0.001, 8.0 log, "Its fall to string.push_sustain, in seconds";
        push_sustain = 0.0 in 0.0, 1.0, "What is left of the noise while the note is held. Above 0 the string is bowed or blown";
        high_cut = 4500.0 in 30.0, 20000.0 log, "Takes the treble above this frequency in Hz out of what drives the string: a soft thumb is low, a hard pick high";
        high_cut_ring = 0.0 in 0.0, 1.0, "Emphasis at that frequency";
        high_cut_env = 0.0 in -8.0, 8.0, "How far an envelope moves that frequency, in octaves";
        high_cut_attack = 0.001 in 0.001, 8.0 log, "The rise of that envelope, in seconds";
        high_cut_decay = 0.2 in 0.005, 12.0 log, "Its fall, in seconds";
        high_cut_sustain = 0.0 in 0.0, 1.0, "What is left of it while the note is held";
        high_cut_velocity = 1.5 in 0.0, 6.0, "How much softer notes lower that frequency, in octaves";
        low_cut = 20.0 in 20.0, 8000.0 log, "Takes everything below this frequency in Hz out of what drives the string";
        low_cut_ring = 0.0 in 0.0, 1.0, "Emphasis at that frequency";
        push_drive = 0.0 in 0.0, 36.0, "Distortion of what drives the string, in dB";
        tension = 0.0 in 0.0, 100.0, "How many cents sharp a hard note begins, because the string is stretched";
        buzz = 0.0 in 0.0, 1.0, "The string hits the frets, or a buzzing bridge as on a sitar";
        release = 0.12 in 0.005, 12.0 log, "Seconds until it is silent after the note";
        level = 0.0 in -36.0, 12.0, "Volume of the string, in dB";
    }
);

settings!(
    /// What picks up each note, before all notes come together.
    #[derive(Copy)]
    PickupSettings {
        coil: Coil = Coil::None, "None, Single (bright, as on many country and funk guitars) or Double (round and strong, as in rock)";
        fixed: bool = true, "The pickup stays where it is while the finger shortens the string, as on a real guitar. Off, it moves along and every key has the same colour";
        ---
        position = 0.12 in 0.01, 0.5, "Where it sits, as a part of the open string from the bridge. 0.06 is the bridge pickup, 0.25 the neck pickup";
        mix = 0.0 in -1.0, 1.0, "How much the position is heard. Above 0 it hollows the sound out as pickups do, below 0 it does the opposite";
        feedback = 0.0 in -0.95, 0.95, "Sends it round again, which rings like a tube";
        tone = 1.0 in 0.0, 1.0, "The tone knob of a guitar: down takes the treble away. Needs a coil";
    }
);

settings!(
    /// The body that all notes shake.
    #[derive(Copy)]
    BodySettings {
        shape: BodyShape = BodyShape::Large, "Own (body1 to body8), Large, Small or Classical guitar, Violin, Cello, Upright (double bass), Board (a piano's soundboard), Drum (banjo skin), Gourd or Tin (metal cone)";
        ---
        mix = 0.0 in 0.0, 1.0, "How much of the sound comes from the body. The measured instruments already have theirs, so 0 is right for them";
        size = 1.0 in 0.4, 2.5 log, "Size of the body: 2 is twice as large and an octave deeper";
        ring = 1.0 in 0.1, 8.0 log, "How long the resonances ring. 1 is as given";
    }
);
settings!(
    /// One resonance of the body with the shape Own.
    #[derive(Copy)]
    Peak {
        on: bool = true, "Whether it resonates";
        ---
        hz = 200.0 in 20.0, 12000.0 log, "Its frequency in Hz";
        ring = 0.1 in 0.002, 8.0 log, "Seconds until it has faded by 60 dB. Long ones sing";
        level = 0.0 in -36.0, 12.0, "Its volume in dB";
    }
);
settings!(
    /// Strings that nobody plays and that ring along.
    #[derive(Copy)]
    SympathySettings {
        strings: Sympathy = Sympathy::Notes, "Notes (all twelve, as in a piano with the pedal down) or Open (the open strings of play.tuning)";
        with_pedal: bool = false, "Only while the pedal is down, as in a piano";
        ---
        level = -60.0 in -60.0, 6.0, "How loud they are, in dB. -60 is off";
        decay = 3.0 in 0.1, 20.0 log, "How long they ring, in seconds";
        bright = 0.5 in 0.0, 1.0, "From dull to bright";
    }
);
settings!(
    /// The wah: a peak that a foot, the loudness or a wobble moves.
    #[derive(Copy)]
    WahSettings {
        on: bool = false, "Whether it filters";
        ---
        position = 0.3 in 0.0, 1.0, "Where the foot stands: 0 is 350 Hz, 1 is 2500 Hz. Automate it, or link a wobble to it";
        touch = 0.0 in -1.0, 1.0, "How far loud playing opens it, or below 0 closes it (auto-wah)";
        wave = 0.0 in 0.0, 1.0, "How far a wobble moves it";
        rate = 2.0 in 0.05, 12.0 log, "Speed of that wobble in Hz";
        sharp = 0.5 in 0.0, 1.0, "How narrow the peak is";
        mix = 1.0 in 0.0, 1.0, "How much of the filtered sound against the unfiltered";
    }
);
settings!(
    /// Shapes the sound like a mouth and rings it with a tone.
    #[derive(Copy)]
    TalkSettings {
        on: bool = false, "Whether they work";
        ---
        mouth = 0.0 in 0.0, 1.0, "How much a mouth shapes the sound (talk box)";
        vowel = 0.0 in 0.0, 1.0, "From A over E, I and O to U. Link a wobble or automate it to make it talk";
        ring = 0.0 in 0.0, 1.0, "How much the sound is multiplied with a tone (ring modulation), for bells and robots";
        ring_hz = 440.0 in 1.0, 6000.0 log, "The pitch of that tone in Hz";
    }
);
settings!(
    /// The amplifier that all notes share, so that chords distort as they do on a guitar.
    #[derive(Copy)]
    AmpSettings {
        on: bool = false, "Whether there is an amplifier";
        kind: AmpKind = AmpKind::Glass, "Glass (clean), Tweed (warm), Stack (classic rock), Lead (singing), Modern (tight and heavy), Bass, Solid (transistor), Fuzz or Radio";
        cabinet: Cabinet = Cabinet::Open1, "The loudspeaker box: Off, Tiny, Open1, Open2, Closed4 (rock), Bass8, Bass15 or Horn";
        ---
        gate = -80.0 in -80.0, -20.0, "Mutes everything quieter than this many dB before the distortion (noise gate), for tight stops. -80 is off";
        drive = 12.0 in 0.0, 60.0, "How far the first stage is driven, in dB. The volume stays about the same";
        bass = 0.0 in -18.0, 18.0, "Below 200 Hz, in dB";
        middle = 0.0 in -18.0, 18.0, "Around 1000 Hz, in dB";
        treble = 0.0 in -18.0, 18.0, "Above 2500 Hz, in dB";
        presence = 0.0 in 0.0, 12.0, "More edge around 4000 Hz from the last stage, in dB";
        power = 0.0 in 0.0, 24.0, "How far the last stage is driven too, in dB";
        sag = 0.0 in 0.0, 1.0, "The supply gives way under loud notes, which squeezes them and then lets them bloom";
        microphone = 0.3 in 0.0, 1.0, "Where the microphone stands: 0 is the middle of the speaker, bright, 1 its edge, dark";
        howl = 0.0 in 0.0, 1.0, "Feedback: held notes begin to howl, as when a guitarist stands close to a loud amplifier";
        howl_overtone = 2.0 in 1.0, 8.0, "Which overtone howls. 2 is the octave, 3 a fifth above that. Whole numbers";
        howl_rise = 1.0 in 0.05, 6.0 log, "Seconds until the howl has grown";
        fx_before = 0.0 in 0.0, 8.0, "How many of the effects come before the amplifier. The rest comes after. Whole numbers";
        level = 0.0 in -24.0, 12.0, "Volume after it, in dB";
    }
);
settings!(
    /// A speaker that turns, as organs use.
    #[derive(Copy)]
    RotarySettings {
        on: bool = false, "Whether the sound goes through it";
        fast: bool = false, "Turns fast instead of slowly";
        ---
        speed = 0.0 in 0.0, 1.0, "0 leaves it to rotary.fast, 1 is fast. Above 0.5 counts as fast, so that it can be automated";
        slow_rate = 0.8 in 0.1, 3.0, "Turns per second when slow";
        fast_rate = 6.6 in 3.0, 10.0, "Turns per second when fast";
        ramp = 1.2 in 0.05, 8.0 log, "Seconds it takes to change speed. The low half takes three times as long";
        depth = 0.7 in 0.0, 1.0, "How much the turning is heard";
        split = 800.0 in 200.0, 3000.0 log, "Below this frequency in Hz the sound comes from the slow-moving low half";
        width = 0.8 in 0.0, 1.0, "How far apart the microphones stand";
        mix = 1.0 in 0.0, 1.0, "How much of the turning sound against the plain one";
    }
);

/// Makes a list of sections whose settings are reached as `section.setting`.
macro_rules! sections {
    ($(#[$m:meta])* $t:ident { $($f:ident: $s:ident = $at:literal $name:literal;)* }) => {
        $(#[$m])*
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub struct $t { $(pub $f: $s,)* }
        impl $t {
            /// Runs on the audio thread, so it must not allocate.
            pub fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
                let (head, k) = name.split_once('.').unwrap_or(("", name));
                match head { $($name => self.$f.knob(k),)* _ => None }
            }
            pub fn find(name: &str) -> Option<Spot> {
                let (head, k) = name.split_once('.').unwrap_or(("", name));
                match head {
                    $($name => $s::NAMES.iter().position(|x| *x == k).map(|i| Spot($at, i as u8)),)*
                    _ => None,
                }
            }
            pub fn at(&mut self, s: Spot) -> Option<(&mut f32, Range)> {
                match s.0 { $($at => self.$f.nth(s.1 as usize),)* _ => None }
            }
            fn tame(&mut self) { $(self.$f.tame();)* }
            /// Every number, by its full name.
            pub fn names() -> Vec<String> {
                let mut v = vec![];
                $(v.extend($s::NAMES.iter().map(|k| full($name, k)));)*
                v
            }
            fn changed(&self, base: &$t, m: &mut Map<String, Value>) {
                $(for (k, v) in changed(&self.$f, &base.$f).as_object().into_iter().flatten() {
                    m.insert(full($name, k), v.clone());
                })*
            }
            fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
                let (head, k) = name.split_once('.').unwrap_or(("", name));
                match head { $($name => within(&mut self.$f, name, k, v),)* _ => None }
            }
        }
    };
}
fn full(head: &str, k: &str) -> String {
    if head.is_empty() { k.into() } else { format!("{head}.{k}") }
}
/// The place of a number: which section, and which of its numbers.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot(u8, u8);

sections!(
    /// What every note can have for itself.
    #[derive(Default)]
    Knobs {
        sound: Sound = 0 "";
        play: PlaySettings = 1 "play";
        struck: Struck = 2 "struck";
        held: Held = 3 "held";
        organ: Organ = 4 "organ";
        string: StringSettings = 5 "string";
        pickup: PickupSettings = 6 "pickup";
    }
);
sections!(
    /// What works on all notes together.
    Shared {
        body: BodySettings = 0 "body";
        body1: Peak = 1 "body1";
        body2: Peak = 2 "body2";
        body3: Peak = 3 "body3";
        body4: Peak = 4 "body4";
        body5: Peak = 5 "body5";
        body6: Peak = 6 "body6";
        body7: Peak = 7 "body7";
        body8: Peak = 8 "body8";
        sympathy: SympathySettings = 9 "sympathy";
        wah: WahSettings = 10 "wah";
        talk: TalkSettings = 11 "talk";
        amp: AmpSettings = 12 "amp";
        rotary: RotarySettings = 13 "rotary";
    }
);
impl Default for Shared {
    fn default() -> Self {
        let p = |i: usize| {
            let [hz, ring, level] = BodyShape::Large.peaks()[i];
            Peak { on: true, hz, ring, level }
        };
        Shared {
            body: Default::default(),
            body1: p(0),
            body2: p(1),
            body3: p(2),
            body4: p(3),
            body5: p(4),
            body6: p(5),
            body7: p(6),
            body8: p(7),
            sympathy: Default::default(),
            wah: Default::default(),
            talk: Default::default(),
            amp: Default::default(),
            rotary: Default::default(),
        }
    }
}
impl Shared {
    pub fn own(&self) -> [Peak; RESONATORS] {
        [self.body1, self.body2, self.body3, self.body4, self.body5, self.body6, self.body7, self.body8]
    }
    pub fn own_mut(&mut self) -> [&mut Peak; RESONATORS] {
        [&mut self.body1, &mut self.body2, &mut self.body3, &mut self.body4, &mut self.body5, &mut self.body6, &mut self.body7, &mut self.body8]
    }
    /// The resonances that sound: those of the shape, or your own.
    pub fn peaks(&self) -> [Peak; RESONATORS] {
        match self.body.shape {
            BodyShape::Own => self.own(),
            s => {
                let p = s.peaks();
                std::array::from_fn(|i| Peak { on: true, hz: p[i][0], ring: p[i][1], level: p[i][2] })
            }
        }
    }
    /// Makes the resonances of a shape your own, to go on from there.
    pub fn take_shape(&mut self, s: BodyShape) {
        for (p, [hz, ring, level]) in self.own_mut().into_iter().zip(s.peaks()) {
            *p = Peak { on: true, hz: *hz, ring: *ring, level: *level };
        }
        self.body.shape = BodyShape::Own;
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct StringsKeys {
    pub knobs: Knobs,
    pub shared: Shared,
    pub motion: Links,
    pub line: LineSettings,
    pub patterns: Vec<Riff>,
    pub fx: Vec<Slot>,
}

/// Whether links can turn this. What all notes share follows the newest note.
pub fn linkable(name: &str) -> bool {
    Knobs::find(name).is_some() || linked_after(name)
}
/// The knobs that work on all notes together.
pub fn linked_after(name: &str) -> bool {
    Shared::find(name).is_some()
        || crate::auto::in_slot(name).is_some_and(|(_, k)| FxKind::ALL.iter().any(|f| crate::sounds::Effect::new(*f).knob(k).is_some()))
}

fn read<T: serde::de::DeserializeOwned>(k: &str, v: &Value) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|e| format!("'{k}' is not valid: {e}"))
}
/// Sets one of the settings of `t` by its name.
fn within<T: Serialize + serde::de::DeserializeOwned>(t: &mut T, name: &str, k: &str, v: &Value) -> Option<Result<(), String>> {
    let mut all = json!(t);
    all.as_object()?.get(k)?;
    all[k] = v.clone();
    Some(read(name, &all).map(|x| *t = x))
}

impl StringsKeys {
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
    /// The one character of all three sections, if they agree.
    pub fn character(&self) -> Option<Character> {
        let s = &self.knobs.sound;
        (s.tone_character == s.filter_character && s.filter_character == s.drive_character).then_some(s.tone_character)
    }
    /// The keys on which the measured instrument sounds like the real one.
    pub fn range(&self) -> Option<(u8, u8)> {
        let k = &self.knobs;
        let ((lo, hi), tune) = match k.sound.engine {
            Engine::Struck => (k.struck.body.range()?, k.struck.tune),
            Engine::Held => (k.held.body.range(), k.held.tune),
            _ => return None,
        };
        let by = (tune + k.sound.tune).round() as i32;
        Some(((lo as i32 - by).clamp(0, 127) as u8, (hi as i32 - by).clamp(0, 127) as u8))
    }
    /// Makes ready what the audio thread has no time for.
    pub fn prepare(&self) {
        if self.knobs.sound.engine == Engine::Held {
            self.knobs.held.body.prepare();
        }
    }

    /// Everything that differs from a new one, by the names an assistant uses.
    pub fn changed(&self) -> Value {
        let base = StringsKeys::default();
        let mut m = Map::new();
        self.knobs.changed(&base.knobs, &mut m);
        self.shared.changed(&base.shared, &mut m);
        for (k, v) in changed(&self.line, &base.line).as_object().into_iter().flatten() {
            m.insert(format!("line.{k}"), v.clone());
        }
        m.append(&mut self.motion.changed(&base.motion));
        if !self.patterns.is_empty() {
            m.insert("patterns".into(), self.patterns.iter().map(|r| json!(r.text())).collect());
        }
        if !self.fx.is_empty() {
            let one = |s: &Slot| json!({"slot": s.id, "kind": s.effect.kind(), "on": s.on, "settings": s.effect.changed()});
            m.insert("effects".into(), self.fx.iter().map(one).collect());
        }
        short(Value::Object(m))
    }

    /// Sets what is not a plain number. Effects are the business of whoever knows them.
    pub fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        match name {
            "patterns" => Some(read::<Vec<String>>(name, v).and_then(|l| {
                if l.len() > PATTERNS {
                    return Err(format!("There are {PATTERNS} patterns at most."));
                }
                self.patterns = l.iter().map(|t| Riff::read(t)).collect::<Result<_, _>>()?;
                Ok(())
            })),
            "character" => Some(read(name, v).map(|c| self.set_character(c))),
            "body.copy" => Some(read(name, v).and_then(|s| match s {
                BodyShape::Own => Err("'body.copy' takes the name of a ready-made shape, such as Violin.".into()),
                s => {
                    self.shared.take_shape(s);
                    Ok(())
                }
            })),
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
            _ => match name.split_once('.') {
                Some(("line", k)) => within(&mut self.line, name, k, v),
                Some(("pattern", k)) => {
                    let i = k.parse::<usize>().ok().filter(|i| (1..=PATTERNS).contains(i))?;
                    let named = |t: &str| crate::strings_keys_presets::riff(t).map_or_else(|| Riff::read(t), |r| Ok(r.clone()));
                    let text = v.as_str().map(named).unwrap_or_else(|| Err("A pattern is text".into()));
                    Some(text.map(|r| {
                        if self.patterns.len() < i {
                            self.patterns.resize_with(i, Riff::default);
                        }
                        self.patterns[i - 1] = r;
                    }))
                }
                _ => self.knobs.put(name, v).or_else(|| self.shared.put(name, v)).or_else(|| self.motion.put(name, v)),
            },
        }
    }
}

impl Settings for StringsKeys {
    fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        if let Some(k) = name.strip_prefix("line.") {
            return self.line.knob(k);
        }
        if let Some((id, k)) = crate::auto::in_slot(name) {
            return self.fx.iter_mut().find(|s| s.id == id)?.effect.knob(k);
        }
        if name.starts_with("lfo") || name.starts_with("env") || name.starts_with("macro") || name.starts_with("pad.") {
            return self.motion.knob(name);
        }
        // Not `or_else`: the borrow checker does not see that the first one is over.
        if Knobs::find(name).is_some() { self.knobs.knob(name) } else { self.shared.knob(name) }
    }
    fn tame(&mut self) {
        self.knobs.tame();
        self.shared.tame();
        self.line.tame();
        self.motion.tame(linkable);
        self.patterns.truncate(PATTERNS);
        self.patterns.iter_mut().for_each(Riff::tame);
        self.fx.retain(|s| fits(s.effect.kind()));
        crate::sounds::tame_slots(&mut self.fx);
    }
    fn describe() -> Value {
        let mut m = Sound::describe().as_object().cloned().unwrap_or_default();
        let mut more = |k: &str, about: &str, settings: Value| m.insert(k.into(), json!({"about": about, "settings": settings}));
        more("play", "How it is played: strumming, chords, tuning, articulations, the noises of the hands, a second player. Write play.style and so on", PlaySettings::describe());
        more("struck", "Engine Struck: the measured instruments that are hit or plucked. Write struck.body and so on", Struck::describe());
        more("held", "Engine Held: the measured instruments that are bowed, blown or sung. Write held.body and so on", Held::describe());
        more("organ", "Engine Organ. Write organ.bar_8 and so on", Organ::describe());
        more("string", "Engine String: two strings worked out from scratch. Write string.decay and so on", StringSettings::describe());
        more("pickup", "The pickup of an electric instrument, for every engine. Write pickup.coil and so on", PickupSettings::describe());
        more("body", "The wooden or metal body that all notes shake. Write body.shape and so on", BodySettings::describe());
        more("body1", "Resonance 1 of 8, up to body8, for body.shape Own. Write body1.hz and so on. At first they are those of Large", Peak::describe());
        more("sympathy", "Strings that ring along. Write sympathy.level and so on", SympathySettings::describe());
        more("wah", "The wah pedal, before the amplifier. Write wah.on and so on", WahSettings::describe());
        more("talk", "A talk box and a ring modulator, before the amplifier. Write talk.on and so on", TalkSettings::describe());
        more("amp", "The amplifier and its loudspeaker. Write amp.on and so on", AmpSettings::describe());
        more("rotary", "A turning speaker, after the amplifier. Write rotary.on and so on", RotarySettings::describe());
        for (k, v) in LineSettings::describe().as_object().into_iter().flatten() {
            m.insert(format!("line.{k}"), v.clone());
        }
        let mut about = |k: &str, about: &str| m.insert(k.into(), json!({"about": about}));
        about("character", "Sets tone_character, filter_character and drive_character together: Clean (exact), Warm (round, like valves), Vintage (sags, like old gear) or Aggressive (hard and bright)");
        about("body.copy", "Makes the eight resonances of a ready-made shape your own and sets body.shape to Own, to go on from there: Large, Small, Classical, Violin, Cello, Upright, Board, Drum, Gourd or Tin");
        about("pattern.1", "One of the 16 step patterns, pattern.1 to pattern.16, as text with 1 to 64 steps, such as '0! - 0:0.25@0.6 12~'. A step is semitones from the held notes or - for a rest; then ~ slides into the next step, ! is an accent, ^2 sweeps up over 2 steps of the song and v0.5 down over half a step, /-1 bends down a semitone by its end, :0.25 how much of the step sounds (0.5 otherwise), @0.5 how loud it is. Or the name of a ready-made one, from strings_keys_patterns in get_sounds. With line.mode Pattern held chords are strummed in its rhythm; with Arp the notes are picked one after another, and with play.style Guitar that is every string of the chord");
        about("patterns", "All patterns as a list of such texts. Replaces them all");
        about("effects", "The effects, in order, as for set_insert: [{kind, on, settings}], with 'slot' to keep one that is there. All kinds but Limiter and Duck. The first amp.fx_before of them come before the amplifier. Replaces the whole chain");
        m.append(&mut Links::describe());
        Value::Object(m)
    }
}

// In a song only what differs from a new one is written, by the same names, so that songs stay small and new
// settings can join later.
impl Serialize for StringsKeys {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.changed().serialize(s)
    }
}
impl<'de> Deserialize<'de> for StringsKeys {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let m = Map::<String, Value>::deserialize(d)?;
        let mut s = StringsKeys::default();
        for (k, v) in &m {
            // Anything a newer version wrote and this one does not know is left out.
            if k == "effects" {
                #[derive(Deserialize)]
                struct Written {
                    slot: u32,
                    kind: FxKind,
                    on: bool,
                    settings: Value,
                }
                let list = serde_json::from_value::<Vec<Written>>(v.clone()).map_err(serde::de::Error::custom)?;
                let one = |w: Written| Some(Slot { id: w.slot, on: w.on, effect: crate::sounds::Effect::old(w.kind, &w.settings)? });
                s.fx = list.into_iter().filter_map(one).collect();
            } else if k != "body.copy" {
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
    use crate::sounds::put_slot;

    #[test]
    fn everything_has_a_name_and_survives_saving() {
        let mut s = StringsKeys::default();
        assert_eq!(s.changed(), json!({}), "a new one has nothing to tell");
        let mut all = Knobs::names();
        for k in &all {
            assert_eq!(s.knobs.at(Knobs::find(k).unwrap()).unwrap().1, s.knobs.knob(k).unwrap().1, "{k}");
        }
        for k in Shared::names() {
            assert_eq!(s.shared.at(Shared::find(&k).unwrap()).unwrap().1, s.shared.knob(&k).unwrap().1, "{k}");
            all.push(k);
        }
        assert!(all.iter().all(|k| linkable(k)));
        all.extend(["lfo2.rate", "env6.attack", "macro8", "pad.y", "line.swing"].map(String::from));
        let mut n = 0.013;
        for k in &all {
            let (x, r) = s.knob(k).unwrap_or_else(|| panic!("{k}"));
            n = (n * 1.7f32 + 0.031).fract();
            *x = r.lo + (r.hi - r.lo) * n;
        }
        for (k, v) in [
            ("engine", json!("String")), ("struck.body", json!("nylon")), ("held.body", json!("cellos")), ("organ.fast", json!(true)), ("string.odd", json!(true)),
            ("play.style", json!("Guitar")), ("play.tuning", json!("DropD")), ("pickup.coil", json!("Double")), ("body.shape", json!("Violin")), ("body3.on", json!(false)),
            ("amp.kind", json!("Lead")), ("amp.cabinet", json!("Closed4")), ("rotary.on", json!(true)), ("character", json!("Warm")), ("pattern.3", json!("0 7@0.5 12")),
            ("line.mode", json!("Arp")), ("voicing", json!("Legato")), ("lfo1.shape", json!("Square")),
            ("links", json!([{"from": "Macro1", "to": "string.decay", "amount": 0.5}, {"from": "Lfo1", "to": "wah.position", "amount": 0.5}, {"from": "Lfo1", "to": "fx1.reverb_mix", "amount": 0.5}])),
        ] {
            s.put(k, &v).unwrap_or_else(|| panic!("{k}")).unwrap();
        }
        assert!(s.put("links", &json!([{"from": "Macro1", "to": "nothing", "amount": 0.5}])).unwrap().is_err());
        assert_eq!(s.motion.links.len(), 3, "a wrong list changes nothing");
        assert!(s.put("nothing", &json!(1)).is_none() && s.put("body9.on", &json!(true)).is_none() && s.put("struck.body", &json!("nothing")).unwrap().is_err());
        put_slot(&mut s.fx, 0, FxKind::Reverb);
        *s.knob("fx1.reverb_mix").unwrap().0 = 0.7;
        s.tame();
        let text = serde_json::to_string(&s).unwrap();
        let again = serde_json::from_str::<StringsKeys>(&text).unwrap();
        assert_eq!(again.changed(), s.changed());
        assert_eq!(again, s);
        s.put("body.copy", &json!("Cello")).unwrap().unwrap();
        assert!(s.shared.body.shape == BodyShape::Own && s.shared.body2.hz == 175.0);
    }
}
