//! Movement: replays the last bars along drawn curves, stutters, chops the volume in rhythm, and has chorus,
//! flanger, phaser, a frequency shifter and a pad with twelve effects to play by hand.

use crate::bass::Character;
use crate::motion::Shape;
use crate::moves::{Drawn, Moves};
use crate::parts::{Extra, Parts, large, parts};
use crate::sounds::{Range, Settings, choices, round, settings, tame};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

/// How many volume patterns and how many time patterns there are.
pub const SLOTS: usize = 36;
/// The longest that the sound is remembered, in seconds.
pub const MEMORY: f32 = 16.0;

choices!(
    /// When a change of pattern takes effect.
    Grid { Now "At once", Quarter "Quarter beat", Half "Half beat", Beat "Beat", Two "Two beats", Bar "Bar" }
);
impl Grid {
    /// In steps of the song. Zero is at once.
    pub fn steps(self) -> f64 {
        [0.0, 1.0, 2.0, 4.0, 8.0, 16.0][self as usize]
    }
}
choices!(Then { Repeat "Repeat it", Stay "Stay at its end", Next "Play the next", First "Back to the first" });
choices!(Parted { All "Everything", Lows "Only what is below", Highs "Only what is above" });
choices!(ShiftKind { Up "Up", Down "Down", Apart "Left up, right down", Ring "Ring: both at once" });
choices!(Trick {
    Distort "Distort", LoFi "Lo-fi", Flanger "Flanger", Phaser "Phaser", Filter "Filter", Echo "Echo", Room "Room", Stereo "Place",
    Trance "Trance gate", Grain "Grain", Vowel "Vowel", Ring "Ring",
});
impl Trick {
    /// What the pad does from left to right, and from bottom to top.
    pub fn ways(self) -> [&'static str; 2] {
        match self {
            Trick::Distort => ["Amount", "Tone"],
            Trick::LoFi => ["Roughness", "Takes off highs"],
            Trick::Flanger | Trick::Phaser => ["Depth", "Feedback"],
            Trick::Filter => ["Left takes highs, right takes lows", "Resonance"],
            Trick::Echo => ["Repeats", "Tone of the repeats"],
            Trick::Room => ["Length", "Amount"],
            Trick::Stereo => ["Left or right", "Low or high, on headphones"],
            Trick::Trance => ["How softly each chop ends", "How deep it chops"],
            Trick::Grain => ["Size, inside 'steps'", "Pitch"],
            Trick::Vowel => ["a, e, i, o, u", "Size of the throat"],
            Trick::Ring => ["Pitch of the metal", "Amount"],
        }
    }
}

settings!(
    #[derive(Copy)]
    Whole {
        ---
        input = 0.0 in -36.0, 24.0, "Volume going in, in dB";
        level = 0.0 in -36.0, 24.0, "Volume coming out, in dB";
        mix = 1.0 in 0.0, 1.0, "How much of the changed sound to use. 0 is only the original";
    }
);
settings!(
    #[derive(Copy)]
    Tape {
        on: bool = false, "Replays the last bars along a drawn time pattern: half speed, stops, rewinds, repeats, scratches";
        start: Grid = Grid::Now, "When another time pattern begins after 'slot' was changed: Now, Quarter, Half, Beat, Two (beats) or Bar";
        again: bool = false, "Begin a new pattern at its start, instead of where the song is in its bar";
        then: Then = Then::Repeat, "At the end of the pattern: Repeat, Stay (hold its last point), Next (play the next slot) or First (back to slot 1). All but Repeat need 'again'";
        hold: bool = false, "While on, repeats the latest 'hold_steps' of the sound over and over, and the pattern waits";
        ---
        slot = 1.0 in 1.0, 36.0, "Which of the 36 time patterns plays. Whole numbers. 1 changes nothing unless it was redrawn";
        steps = 16.0 in 1.0, 128.0 log, "Length of the pattern in steps of the song. 16 is a bar, and what the ready-made ones are made for";
        reach = 32.0 in 1.0, 64.0 log, "How far back the bottom of the drawing is, in steps. 32 is two bars, and what the ready-made ones are made for. The sound is remembered for 16 seconds";
        back = 0.0 in 0.0, 64.0, "How far back it plays on top of that, in steps. Turn or automate it to scratch by hand";
        hold_steps = 16.0 in 0.25, 32.0 log, "Length of what 'hold' repeats, in steps";
        smooth = 0.003 in 0.0, 0.1, "Blends over jumps in time, in seconds. Short is punchy, long is soft. 0 clicks";
        mix = 1.0 in 0.0, 1.0, "How much of the replayed sound to use";
    }
);
settings!(
    #[derive(Copy)]
    Stutter {
        on: bool = false, "Repeats short slices of the sound, in rhythm or when something hits";
        hits: bool = false, "Begin with every loud hit in the sound, instead of every 'every' steps";
        reverse: bool = false, "The repeats run backwards";
        ---
        steps = 1.0 in 0.03125, 16.0 log, "Length of a slice in steps of the song. 1 is a sixteenth note. Below 0.25 it hums";
        every = 16.0 in 0.5, 64.0 log, "A new round begins every so many steps";
        wait = 8.0 in 0.0, 64.0, "The sound passes for this many steps of each round before the slice is taken. Not used with 'hits'";
        repeats = 8.0 in 1.0, 64.0, "How often the slice comes at most. Whole numbers. The round ends it too";
        chance = 1.0 in 0.0, 1.0, "How likely each round is to happen";
        pitch = 0.0 in -24.0, 24.0, "Pitch of the repeats in semitones";
        climb = 0.0 in -12.0, 12.0, "How much higher each repeat is than the one before, in semitones";
        fade = 0.0 in -24.0, 0.0, "How much quieter each repeat is than the one before, in dB";
        length = 1.0 in 0.05, 1.0, "How much of each repeat is heard. Below 1 leaves gaps";
        mix = 1.0 in 0.0, 1.0, "How much of the repeats to use in place of the sound";
    }
);
settings!(
    #[derive(Copy)]
    Chop {
        on: bool = false, "Moves the volume along a drawn pattern: gates, pumping, tremolo";
        start: Grid = Grid::Now, "When another volume pattern begins after 'slot' was changed: Now, Quarter, Half, Beat, Two (beats) or Bar";
        again: bool = false, "Begin a new pattern at its start, instead of where the song is in its bar";
        then: Then = Then::Repeat, "At the end of the pattern: Repeat, Stay, Next or First. All but Repeat need 'again' or 'hits'";
        hits: bool = false, "Begin the pattern with every loud hit in the sound";
        link: bool = false, "The time patterns use this slot number too, so both change together";
        ---
        slot = 1.0 in 1.0, 36.0, "Which of the 36 volume patterns plays. Whole numbers. 1 changes nothing unless it was redrawn";
        steps = 16.0 in 0.5, 128.0 log, "Length of the pattern in steps of the song. 16 is a bar, and what the ready-made ones are made for";
        mix = 1.0 in 0.0, 1.0, "Strength of the pattern. 0 leaves the volume alone";
        attack = 0.002 in 0.0, 0.5, "How softly the volume rises, in seconds";
        release = 0.006 in 0.0, 1.0, "How softly the volume falls, in seconds";
        tension = 0.0 in -1.0, 1.0, "Bends the pattern: above 0 it stays quiet for longer, below 0 loud";
        apart = 0.0 in 0.0, 1.0, "The right side plays the pattern this much later, as a part of its length";
    }
);
settings!(
    #[derive(Copy)]
    Chorus {
        on: bool = false, "Thickens with wavering copies";
        character: Character = Character::Clean, "Clean: exact copies. Warm: rounder copies, as from old delay chips. Vintage: unsteady and duller. Aggressive: driven and wide";
        sync: bool = false, "Time the first wobble by 'steps', in step with the song, instead of by 'rate1'";
        wave1: Shape = Shape::Sine, "Shape of the first wobble: Sine, Triangle, Rise, Fall, Square, Steps or Drift";
        wave2: Shape = Shape::Sine, "Shape of the second wobble";
        wave3: Shape = Shape::Drift, "Shape of the third wobble";
        only: Parted = Parted::All, "All, or only the Lows or Highs of the sound, parted at 'split'. Highs keeps a bass firm";
        ---
        voices = 3.0 in 1.0, 8.0, "How many copies for each side. Whole numbers";
        delay = 0.012 in 0.0, 0.05, "Shortest gap between the sound and its copies, in seconds";
        depth = 0.004 in 0.0, 0.03, "How far the gap wobbles, in seconds. 0 is still";
        rate1 = 0.6 in 0.01, 20.0 log, "Speed of the first wobble in Hz";
        rate2 = 1.7 in 0.01, 20.0 log, "Speed of the second wobble in Hz";
        rate3 = 5.0 in 0.01, 20.0 log, "Speed of the third wobble in Hz";
        amount2 = 0.0 in 0.0, 1.0, "How strong the second wobble is, beside the first";
        amount3 = 0.0 in 0.0, 1.0, "How strong the third wobble is, beside the first";
        steps = 16.0 in 0.25, 128.0 log, "Length of the first wobble in steps of the song, with 'sync'";
        stereo = 90.0 in 0.0, 360.0, "How far the right side's wobble is ahead of the left, in degrees. 180 is the widest";
        width = 0.7 in 0.0, 1.0, "How far the copies are spread between left and right";
        feedback = 0.0 in 0.0, 0.9, "How much of the copies goes round again";
        split = 400.0 in 40.0, 8000.0 log, "Where the lows end and the highs begin, in Hz";
        mix = 0.5 in 0.0, 1.0, "From only the original, 0, to only the copies, 1";
    }
);
settings!(
    #[derive(Copy)]
    Flanger {
        on: bool = false, "A copy that runs very close behind, which sweeps through the sound like a jet";
        character: Character = Character::Clean, "Clean: exact. Warm: rounds the ring off. Vintage: unsteady and duller. Aggressive: sharper and driven";
        sync: bool = false, "Time the sweep by 'steps', in step with the song, instead of by 'rate'";
        ---
        layers = 1.0 in 1.0, 8.0, "How many flangers at once. Whole numbers";
        delay = 0.001 in 0.0, 0.02, "Shortest gap, in seconds";
        depth = 0.004 in 0.0, 0.02, "How far it sweeps, in seconds. 0 is still";
        rate = 0.2 in 0.0, 20.0, "Speed of the sweep in Hz";
        steps = 32.0 in 0.25, 128.0 log, "Length of the sweep in steps of the song, with 'sync'";
        stereo = 60.0 in 0.0, 360.0, "How far the right side's sweep is ahead of the left, in degrees";
        shape = 0.0 in 0.0, 1.0, "From a round sweep, 0, to an even one, 1";
        spread = 0.5 in 0.0, 1.0, "How different the layers are in speed and gap";
        damp = 20000.0 in 500.0, 20000.0 log, "Takes the highs out of the effect above this, in Hz. 20000 is off";
        feedback = 0.4 in -0.97, 0.97, "How much goes round again, for a sharper ring. Below 0 is upside down and hollow";
        dry = 1.0 in -1.0, 1.0, "Volume of the original. Below 0 is upside down";
        wet = 0.7 in -1.0, 1.0, "Volume of the effect. Below 0 is upside down";
        cross = 0.0 in -1.0, 1.0, "Volume of the effect with left and right exchanged. Below 0 is upside down";
    }
);
settings!(
    #[derive(Copy)]
    Phaser {
        on: bool = false, "Notches that wander through the sound, a slow swirl";
        character: Character = Character::Clean, "Clean: exact. Warm: rounds the ring off. Vintage: uneven stages and an uneven sweep, like a pedal with a lamp. Aggressive: driven, with a sharper ring";
        sync: bool = false, "Time the sweep by 'steps', in step with the song, instead of by 'rate'";
        shape: Shape = Shape::Sine, "Shape of the sweep: Sine, Triangle, Rise, Fall, Square, Steps or Drift";
        ---
        stages = 6.0 in 1.0, 24.0, "How many stages, two for each notch. Whole numbers. 4 is thin, 12 is rich";
        low = 250.0 in 20.0, 10000.0 log, "Lowest point of the sweep, in Hz";
        high = 2200.0 in 20.0, 18000.0 log, "Highest point of the sweep, in Hz";
        rate = 0.3 in 0.0, 10.0, "Speed of the sweep in Hz";
        steps = 32.0 in 0.25, 128.0 log, "Length of the sweep in steps of the song, with 'sync'";
        stereo = 60.0 in 0.0, 360.0, "How far the right side's sweep is ahead of the left, in degrees";
        spread = 0.0 in 0.0, 1.0, "How far apart the stages lie, which moves the notches apart";
        feedback = 0.4 in -0.97, 0.97, "How much goes round again, for a sharper ring";
        mix = 0.5 in 0.0, 1.0, "From only the original, 0, to only the effect, 1. The notches are deepest in the middle";
        level = 0.0 in -24.0, 24.0, "Volume of the phaser's result in dB";
    }
);
settings!(
    #[derive(Copy)]
    Shift {
        on: bool = false, "Moves every frequency by the same number of Hz, which takes a sound out of tune with itself: metal, bells, slow barber poles";
        kind: ShiftKind = ShiftKind::Up, "Up, Down, Apart (left up, right down) or Ring (up and down at once, classic ring modulation)";
        character: Character = Character::Clean, "Clean: exact. Warm: rounded. Vintage: the pitch drifts a little. Aggressive: driven";
        ---
        amount = 5.0 in 0.01, 5000.0 log, "By how many Hz. Below 5 it swirls, above 50 it clangs";
        delay = 0.02 in 0.001, 1.0 log, "How late what goes round comes again, in seconds";
        feedback = 0.0 in 0.0, 0.95, "How much goes round again, shifted once more each time. Long spirals";
        low_cut = 20.0 in 20.0, 2000.0 log, "Leaves alone what is below, in Hz. 20 shifts everything";
        mix = 1.0 in 0.0, 1.0, "From only the original, 0, to only the shifted sound, 1";
    }
);
settings!(
    #[derive(Copy)]
    Touch {
        on: bool = false, "Switches the pad's effect on. For playing it by hand or by automation";
        kind: Trick = Trick::Filter, "What the pad does: Distort, LoFi, Flanger, Phaser, Filter, Echo, Room, Stereo, Trance, Grain, Vowel or Ring";
        ---
        x = 0.5 in 0.0, 1.0, "Left to right. Distort: amount. LoFi: roughness. Flanger, Phaser: depth. Filter: below 0.5 takes highs away, above lows. Echo: repeats. Room: length. Stereo: left or right. Trance: how softly each chop ends. Grain: size. Vowel: a, e, i, o, u. Ring: pitch, 20 to 5000 Hz";
        y = 0.5 in 0.0, 1.0, "Bottom to top. Distort: tone. LoFi: takes highs off. Flanger, Phaser: feedback. Filter: resonance. Echo: tone. Room: amount. Stereo: low or high on headphones. Trance: how deep. Grain: pitch, an octave down to an octave up. Vowel: size of the throat. Ring: amount";
        steps = 4.0 in 0.125, 128.0 log, "Speed of what moves by itself, in steps of the song: the sweep, the repeats, the chops, the largest grain";
        smooth = 0.02 in 0.0, 1.0, "How slowly it follows the pad, in seconds";
        mix = 1.0 in 0.0, 1.0, "How much of the effect";
    }
);
parts!(
    /// Every number that can be turned, linked and automated.
    MoveSound {
        whole: Whole;
        one {
            tape: Tape, "Time: replays the last bars along a drawn pattern. It comes first";
            stutter: Stutter, "Repeats slices. Comes after the tape";
            chop: Chop, "Volume along a drawn pattern. Comes after the stutter";
            chorus: Chorus, "Chorus, after the chop";
            flanger: Flanger, "Flanger, after the chorus";
            phaser: Phaser, "Phaser, after the flanger";
            shift: Shift, "Frequency shifter, after the phaser";
            touch: Touch, "The pad with twelve effects, which comes last";
        }
        many {}
    }
);
impl Default for MoveSound {
    fn default() -> Self {
        MoveSound {
            whole: Whole::default(),
            tape: Tape::default(),
            stutter: Stutter::default(),
            chop: Chop::default(),
            chorus: Chorus::default(),
            flanger: Flanger::default(),
            phaser: Phaser::default(),
            shift: Shift::default(),
            touch: Touch::default(),
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Movement {
    pub sound: MoveSound,
    /// Those that were redrawn. The others are the ready-made ones.
    pub volume: Vec<Option<Drawn>>,
    pub time: Vec<Option<Drawn>>,
    pub motion: Moves,
}
pub fn linkable(name: &str) -> bool {
    MoveSound::default().knob(name).is_some()
}

/// A ready-made pattern of a slot.
pub struct Made {
    pub name: String,
    pub about: String,
    pub drawn: Drawn,
}
#[derive(Deserialize)]
struct Written {
    name: String,
    about: String,
    points: String,
}
#[derive(Deserialize)]
struct File {
    volume: Vec<Written>,
    time: Vec<Written>,
}
/// The volume patterns, then the time patterns, 36 of each.
pub fn made() -> &'static [Vec<Made>; 2] {
    static ALL: LazyLock<[Vec<Made>; 2]> = LazyLock::new(|| {
        let f: File = serde_json::from_str(include_str!("movement.json")).expect("movement.json is well formed");
        let read = |l: Vec<Written>| {
            l.into_iter().map(|w| Made { drawn: Drawn::read(&w.points).unwrap_or_else(|e| panic!("{}: {e}", w.name)), name: w.name, about: w.about }).collect()
        };
        [read(f.volume), read(f.time)]
    });
    &ALL
}

/// Which of the two sets of patterns.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Set {
    Volume,
    Time,
}
impl Movement {
    pub fn drawn(&self, set: Set, slot: usize) -> &Drawn {
        let own = if set == Set::Volume { &self.volume } else { &self.time };
        let slot = slot.min(SLOTS - 1);
        own.get(slot).and_then(Option::as_ref).unwrap_or_else(|| &made()[set as usize][slot].drawn)
    }
    /// Puts another pattern into a slot, or with none the ready-made one back.
    pub fn draw(&mut self, set: Set, slot: usize, d: Option<Drawn>) {
        let own = if set == Set::Volume { &mut self.volume } else { &mut self.time };
        let slot = slot.min(SLOTS - 1);
        let d = d.filter(|d| *d != made()[set as usize][slot].drawn);
        if own.len() <= slot {
            own.resize(slot + 1, None);
        }
        own[slot] = d;
        while own.last().is_some_and(Option::is_none) {
            own.pop();
        }
    }
}

/// Which drawing a name such as `volume.3` or `time.12` means.
fn slot(name: &str) -> Option<(Set, usize)> {
    let (head, n) = name.split_once('.')?;
    let set = match head {
        "volume" => Set::Volume,
        "time" => Set::Time,
        _ => return None,
    };
    let n = n.parse::<usize>().ok().filter(|n| (1..=SLOTS).contains(n))?;
    Some((set, n - 1))
}
impl Extra for Movement {
    fn put_own(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        let (set, slot) = slot(name)?;
        let Some(t) = v.as_str() else { return Some(Err(format!("'{name}' is a pattern as text"))) };
        if t.trim().is_empty() {
            self.draw(set, slot, None);
            return Some(Ok(()));
        }
        let ready = made()[set as usize].iter().find(|m| m.name.eq_ignore_ascii_case(t.trim())).map(|m| m.drawn.clone());
        let d = ready.or_else(|| crate::effects::pattern(t).cloned()).map_or_else(|| Drawn::read(t), Ok);
        Some(d.map(|d| self.draw(set, slot, Some(d))))
    }
    fn tame_own(&mut self) {
        for l in [&mut self.volume, &mut self.time] {
            l.truncate(SLOTS);
            l.iter_mut().flatten().for_each(Drawn::tame);
        }
    }
    fn changed_own(&self, m: &mut Map<String, Value>) {
        for (head, l) in [("volume", &self.volume), ("time", &self.time)] {
            for (i, d) in l.iter().enumerate() {
                if let Some(d) = d {
                    m.insert(format!("{head}.{}", i + 1), json!(d.text()));
                }
            }
        }
    }
    fn describe_own(m: &mut Map<String, Value>) {
        for (i, (head, what)) in [
            ("volume", "how loud it is, from silent at 0 to full at 1. For chop.slot"),
            ("time", "where in the past it plays: 1 is now, 0 is tape.reach steps ago. A level line of 1 plays on, a line falling half as fast as the song runs plays at half speed, a flat step lower down is an echo, a falling line that falls as fast as the song runs stops it. For tape.slot"),
        ].into_iter().enumerate() {
            let names: Map<_, _> = made()[i].iter().enumerate().map(|(n, d)| ((n + 1).to_string(), json!(format!("{}: {}", d.name, d.about)))).collect();
            m.insert(format!("{head}.1"), json!({
                "about": format!("Draws one of the {SLOTS} {head} patterns, {head}.1 to {head}.{SLOTS}: {what}. As text, like pattern.1, or the name of a ready-made one. Empty text puts back the ready-made one of that slot"),
                "slots": names
            }));
        }
    }
    fn owns_own(name: &str) -> bool {
        slot(name).is_some()
    }
    fn characters(&mut self) -> Vec<&mut Character> {
        let s = &mut self.sound;
        vec![&mut s.chorus.character, &mut s.flanger.character, &mut s.phaser.character, &mut s.shift.character]
    }
}
large!(Movement, MoveSound, "Sets the character of the chorus, flanger, phaser and shifter together: Clean, Warm, Vintage or Aggressive");
