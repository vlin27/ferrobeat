//! Voice: puts singing in tune, adds four voices of harmony, turns it into a robot, and moves all of it.

use crate::bass::Character;
use crate::model::{INSERTS, MAX_CHANNELS};
use crate::moves::{Drawn, Moves};
use crate::notes;
use crate::parts::{Extra, Parts, large, parts};
use crate::sounds::{Range, Settings, choices, settings, tame};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// How many voices of harmony there are, and the most bands of the robot.
pub const SINGERS: usize = 4;
pub const BANDS: usize = 128;
pub const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

choices!(
    /// The lowest voice that is understood. Lower takes longer to hear.
    Lowest { High "High voice", Middle "Any voice", Low "Very deep" }
);
choices!(Ears { Both "Both sides", Left "Left", Right "Right" });
choices!(Heard { All "Everything", Lead "Only the voice", Harmony "Only the harmony", Robot "Only the robot", Carrier "Only its synth", Changed "Only what was changed" });
choices!(Root {
    C "C", CSharp "C#", D "D", DSharp "D#", E "E", F "F", FSharp "F#", G "G", GSharp "G#", A "A", ASharp "A#", B "B",
});
choices!(Scale {
    Every "Every note", Major "Major", Minor "Minor", HarmonicMinor "Harmonic minor", MelodicMinor "Melodic minor", Dorian "Dorian",
    Phrygian "Phrygian", PhrygianDominant "Phrygian dominant", Lydian "Lydian", Mixolydian "Mixolydian", Locrian "Locrian",
    MajorPentatonic "Major, 5 notes", MinorPentatonic "Minor, 5 notes", Blues "Blues", Own "Own notes",
});
choices!(Guide { Scale "To the scale", Notes "To played notes" });
choices!(Step { Scale "Scale steps", Halves "Half notes", Notes "Played notes" });
choices!(Carrier { Synth "Its own synth", Track "Another track", Right "The right side" });
choices!(Spacing { Even "Even to the ear", Straight "Even in Hz" });
choices!(Slope { Gentle "Gentle", Steep "Steep", Sharp "Sharp" });
choices!(Player { Voice "The voice", Notes "Played notes", Fixed "One note" });

settings!(
    #[derive(Copy)]
    Whole {
        lowest: Lowest = Lowest::Middle, "The lowest note it understands: High down to about 150 Hz, Middle to 75 Hz, Low to 40 Hz. Lower takes longer to hear: 20, 40 or 75 thousandths of a second, which the app evens out";
        listen: Ears = Ears::Both, "Which side it hears the pitch from: Both, Left or Right";
        hear: Heard = Heard::All, "All, or only the Lead (the tuned voice), the Harmony, the Robot, the Carrier (the synth that speaks) or what was Changed, to check what is there. Set it back to All afterwards";
        ---
        low_cut = 20.0 in 20.0, 500.0 log, "Takes rumble out before anything else, below this many Hz. 20 is off";
        soften = 0.0 in 0.0, 1.0, "Holds back sharp 's' and 't' sounds. 0 is off";
        soften_from = 5500.0 in 2000.0, 12000.0 log, "Where those sharp sounds begin, in Hz";
        lead = 0.0 in -60.0, 12.0, "Volume of the voice itself in dB. -60 is off, which leaves the harmony";
        level = 0.0 in -60.0, 24.0, "Volume coming out, in dB";
        mix = 1.0 in 0.0, 1.0, "How much of the changed voice to use. 0 is only the original";
    }
);
settings!(
    #[derive(Copy)]
    Tune {
        on: bool = false, "Puts the voice in tune. For one voice or one instrument that plays single notes, not for chords";
        by: Guide = Guide::Scale, "Scale: to the nearest note of 'key' and 'scale'. Notes: to the notes that the channel in 'notes.from' plays, and as it was sung where none is played";
        key: Root = Root::C, "The key: C, CSharp, D, DSharp, E, F, FSharp, G, GSharp, A, ASharp or B";
        scale: Scale = Scale::Every, "Every (all 12 notes), Major, Minor, HarmonicMinor, MelodicMinor, Dorian, Phrygian, PhrygianDominant, Lydian, Mixolydian, Locrian, MajorPentatonic, MinorPentatonic, Blues or Own (the notes in 'notes.own')";
        exact: bool = false, "With played notes: goes to exactly the height that is played. Off stays in the octave that is sung";
        character: Character = Character::Clean, "How the voice is put together again. Clean: exact. Warm: leaves small errors alone and rounds the sound. Vintage: moves in small steps and is duller, like early machines. Aggressive: buzzing and bright";
        ---
        amount = 1.0 in 0.0, 1.0, "How far it goes to the right note";
        speed = 0.05 in 0.0, 0.5, "How long it takes to be in tune, in seconds. 0 is the hard, jumping effect, 0.05 to 0.15 is hardly noticed";
        natural = 0.5 in 0.0, 1.0, "How much of the voice's own trembling stays. 0 is a flat line, 1 moves only the middle of each note";
        glide = 0.0 in 0.0, 0.5, "How long it slides from one note to the next, in seconds";
        stick = 0.15 in 0.0, 0.5, "How much nearer another note must be before it changes, in half notes. More stops it from fluttering between two";
        transpose = 0.0 in -24.0, 24.0, "Moves the voice by half notes. 12 is an octave";
        fine = 0.0 in -100.0, 100.0, "The same in hundredths of a half note";
        reference = 440.0 in 400.0, 480.0, "The A that everything is tuned to, in Hz";
        throat = 0.0 in -12.0, 12.0, "Size of the throat, in half notes, without changing the note. Below 0 is a larger person, above 0 a smaller one";
        throat_follows = 0.0 in 0.0, 1.0, "How far the throat goes along when the note moves. 0 sounds like the same person, 1 like a tape at another speed";
        sure = 0.6 in 0.2, 0.95, "How clear a note must be to be touched. Lower catches rough voices, higher leaves breath and consonants alone";
    }
);
settings!(
    #[derive(Copy)]
    Shake {
        ---
        depth = 0.0 in 0.0, 200.0, "Adds trembling, called vibrato, in hundredths of a half note. 30 is gentle";
        rate = 5.5 in 0.5, 12.0 log, "Its speed in Hz";
        after = 0.25 in 0.0, 2.0, "Waits this long after a note begins, in seconds";
        grow = 0.3 in 0.0, 2.0, "Takes this long to reach its full depth, in seconds";
    }
);
settings!(
    #[derive(Copy)]
    Harmony {
        ---
        level = 0.0 in -60.0, 12.0, "Volume of all four voices together, in dB";
        spread = 1.0 in 0.0, 1.0, "How far apart the four are, left and right. 0 puts all in the centre";
        breath = 0.4 in 0.0, 1.0, "How much of the consonants and breath they sing along. Less is tidier";
        loose = 0.15 in 0.0, 1.0, "Makes them slightly late and out of tune, each in its own way, as people are";
        glide = 0.03 in 0.0, 0.5, "How long they slide from one note to the next, in seconds";
        velocity = 0.0 in 0.0, 1.0, "How much softly played notes are quieter, with Notes";
    }
);
settings!(
    #[derive(Copy)]
    Singer {
        on: bool = false, "Adds this voice";
        by: Step = Step::Scale, "Scale: 'interval' counts steps of the key and scale in 'tune'. Halves: it counts half notes. Notes: it sings a note that the channel in 'notes.from' plays, the first voice the lowest, and is silent where there is none";
        ---
        interval = 2.0 in -24.0, 24.0, "How far above the voice, or below it if negative. Whole numbers. In steps of the scale 2 is a third, 4 a fifth and 7 an octave; in half notes 12 is an octave";
        level = -6.0 in -60.0, 12.0, "Volume in dB";
        pan = 0.0 in -1.0, 1.0, "Left, -1, to right, 1";
        throat = 0.0 in -12.0, 12.0, "Size of its throat, in half notes. Below 0 is a larger person";
        fine = 0.0 in -100.0, 100.0, "Out of tune by hundredths of a half note";
        late = 0.0 in 0.0, 0.05, "Comes later, in seconds. 0.02 sounds like a second person";
    }
);
settings!(
    #[derive(Copy)]
    Robot {
        on: bool = false, "Lets a synth speak the words, known as a vocoder: the voice is split into bands, and the volume of each shapes the same band of the synth";
        carrier: Carrier = Carrier::Synth, "What speaks: Synth (its own, set up in 'synth'), Track (the insert in 'robot.track') or Right (the voice is on the left side and the synth on the right)";
        spacing: Spacing = Spacing::Even, "Even: each band is as wide to the ear. Straight: each is as many Hz wide, for a thin, technical sound";
        slope: Slope = Slope::Steep, "How sharply the bands are cut apart: Gentle, Steep or Sharp";
        invert: bool = false, "The volume of the low bands shapes the high ones and the other way round";
        freeze: bool = false, "Holds the vowel that is sounding now, for as long as it is on";
        character: Character = Character::Clean, "Clean: exact. Warm: rounded, with soft valves behind the bands. Vintage: quiet bands fall away, like a machine of the 1970s. Aggressive: the synth is distorted first, so that every band is full";
        ---
        amount = 1.0 in 0.0, 1.0, "0 is only the sung voices, 1 only the robot";
        bands = 32.0 in 4.0, 128.0 log, "How many bands. Whole numbers. 8 to 16 is a classic robot, 32 and more is easy to understand";
        low = 90.0 in 20.0, 1000.0 log, "Where the lowest band is, in Hz";
        high = 9000.0 in 1000.0, 18000.0 log, "Where the highest band is, in Hz";
        width = 1.0 in 0.2, 4.0 log, "How wide each band is. Below 1 rings like glass, above 1 the bands run into each other";
        attack = 0.003 in 0.0005, 0.5 log, "How fast the synth follows when the voice gets louder, in seconds";
        release = 0.025 in 0.005, 4.0 log, "How fast it follows when the voice gets quieter, in seconds. Long smears the words into a pad";
        throat = 0.0 in -24.0, 24.0, "Moves the vowels up or down, in half notes, without changing the notes of the synth";
        full = 0.5 in 0.0, 1.0, "Evens out the synth, so that dull sounds can speak too. 0 leaves its tone alone";
        consonants = -6.0 in -60.0, 12.0, "Adds noise where the voice has an 's' or a 't', in dB, so that words stay clear. -60 is off";
        air = -60.0 in -60.0, 12.0, "Lets the voice's own treble through, in dB. -60 is off";
        air_from = 6000.0 in 2000.0, 14000.0 log, "Where that treble begins, in Hz";
        level = 0.0 in -60.0, 12.0, "Volume of the robot in dB. At 0 it is as loud as the voice";
    }
);
settings!(
    #[derive(Copy)]
    Synth {
        play: Player = Player::Voice, "What it plays: Voice (the note that is sung, after tuning), Notes (what the channel in 'notes.from' plays, up to eight at once) or Fixed ('note')";
        ---
        note = 48.0 in 12.0, 96.0, "The note for Fixed, as a key number. 60 is the middle C";
        octave = 0.0 in -3.0, 3.0, "Moves it by whole octaves";
        fine = 0.0 in -100.0, 100.0, "Out of tune by hundredths of a half note";
        saw = 1.0 in 0.0, 1.0, "How much of a saw wave, which is bright and full";
        pulse = 0.0 in 0.0, 1.0, "How much of a pulse wave, which is hollow";
        pulse_width = 0.5 in 0.05, 0.95, "Shape of the pulse. 0.5 is the most hollow";
        sub = 0.0 in 0.0, 1.0, "How much of a round tone an octave below";
        noise = 0.0 in 0.0, 1.0, "How much noise. Alone it whispers";
        copies = 1.0 in 1.0, 7.0, "How many copies of each wave. Whole numbers. More is thicker";
        detune = 15.0 in 0.0, 100.0, "How far apart the copies are, in hundredths of a half note";
        wide = 0.7 in 0.0, 1.0, "How far apart the copies are, left and right";
        glide = 0.0 in 0.0, 1.0, "How long it slides from one note to the next, in seconds";
        release = 0.05 in 0.005, 4.0 log, "How long played notes go on after they end, in seconds";
    }
);
parts!(
    /// Every number that can be turned, linked and automated.
    VoiceSound {
        whole: Whole;
        one {
            tune: Tune, "Puts the voice in tune and changes its size";
            vibrato: Shake, "Trembling that is added to the voice. Needs 'tune.on'";
            harmony: Harmony, "What the four voices of harmony share";
            robot: Robot, "A synth that speaks the words";
            synth: Synth, "The synth of the robot";
        }
        many {
            voice: [Singer; SINGERS], "A voice of harmony";
        }
    }
);
impl Default for VoiceSound {
    fn default() -> Self {
        let voice = [(2.0, -0.5), (4.0, 0.5), (-3.0, -0.8), (7.0, 0.8)].map(|(interval, pan)| Singer { interval, pan, ..Singer::default() });
        VoiceSound {
            whole: Whole::default(),
            tune: Tune::default(),
            vibrato: Shake::default(),
            harmony: Harmony::default(),
            robot: Robot::default(),
            synth: Synth::default(),
            voice,
        }
    }
}
/// A drawing that changes nothing.
fn level_line() -> Drawn {
    Drawn::read("0:0.5 1:0.5").unwrap_or_default()
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    pub sound: VoiceSound,
    pub motion: Moves,
    /// The notes of its own scale, and those that are left as they are sung, one bit each from C.
    pub own: u16,
    pub leave: u16,
    /// The channel whose notes are followed.
    pub from: Option<usize>,
    /// The insert that speaks for the robot.
    pub track: usize,
    /// How loud each band of the robot is, and where between left and right.
    pub levels: Drawn,
    pub places: Drawn,
}
impl Default for Voice {
    fn default() -> Self {
        Voice {
            sound: VoiceSound::default(),
            motion: Moves::default(),
            own: 0b1010_1011_0101,
            leave: 0,
            from: None,
            track: 1,
            levels: level_line(),
            places: level_line(),
        }
    }
}
pub fn linkable(name: &str) -> bool {
    VoiceSound::default().knob(name).is_some()
}
impl Lowest {
    /// How late the sound comes out, in frames: three times the longest wave.
    pub fn late(self) -> usize {
        [960, 1920, 3600][self as usize]
    }
}
impl Voice {
    pub fn lateness(&self) -> usize {
        self.sound.whole.lowest.late()
    }
    /// The notes that are in tune, one bit each from C.
    pub fn allowed(&self) -> u16 {
        let t = &self.sound.tune;
        let steps = match t.scale {
            Scale::Every => return 0xfff,
            Scale::Own => return if self.own & 0xfff == 0 { 0xfff } else { self.own & 0xfff },
            // In the same order.
            s => notes::SCALES[s as usize - 1].1,
        };
        steps.iter().fold(0, |m, s| m | 1 << ((*s as usize + t.key as usize) % 12))
    }
}
fn letters(m: u16) -> String {
    let all: Vec<_> = (0..12).filter(|i| m >> i & 1 == 1).map(|i| NAMES[i]).collect();
    all.join(" ")
}
fn read_letters(t: &str) -> Result<u16, String> {
    let mut m = 0;
    for w in t.split([' ', ',']).filter(|w| !w.is_empty()) {
        let mut c = w.chars();
        let base = c.next().and_then(|c| [('C', 0), ('D', 2), ('E', 4), ('F', 5), ('G', 7), ('A', 9), ('B', 11)].iter().find(|x| x.0 == c.to_ascii_uppercase()));
        let turn = match c.as_str() {
            "" => Some(0),
            "#" | "♯" => Some(1),
            "b" | "♭" => Some(11),
            _ => None,
        };
        let (Some(b), Some(t)) = (base, turn) else { return Err(format!("'{w}' is not a note. Write notes such as C D# F G Bb")) };
        m |= 1 << ((b.1 + t) % 12);
    }
    Ok(m)
}
const OWN: [&str; 6] = ["notes.own", "notes.leave", "notes.from", "robot.track", "robot.levels", "robot.places"];

impl Extra for Voice {
    fn put_own(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        let text = || v.as_str().ok_or_else(|| format!("'{name}' must be text"));
        let drawn = |t: &str| crate::effects::pattern(t).cloned().map_or_else(|| Drawn::read(t), Ok);
        let below = |most: usize| v.as_u64().filter(|n| (*n as usize) < most).map(|n| n as usize);
        Some(match name {
            "notes.own" => text().and_then(read_letters).map(|m| self.own = m),
            "notes.leave" if v.is_null() => {
                self.leave = 0;
                Ok(())
            }
            "notes.leave" => text().and_then(read_letters).map(|m| self.leave = m),
            "notes.from" if v.is_null() => {
                self.from = None;
                Ok(())
            }
            "notes.from" => below(MAX_CHANNELS).map(|c| self.from = Some(c)).ok_or_else(|| "'notes.from' must be the number of a channel, or null".into()),
            "robot.track" => below(INSERTS).map(|i| self.track = i).ok_or_else(|| format!("'robot.track' must be an insert from 0 to {}", INSERTS - 1)),
            "robot.levels" => text().and_then(drawn).map(|d| self.levels = d),
            "robot.places" => text().and_then(drawn).map(|d| self.places = d),
            _ => return None,
        })
    }
    fn tame_own(&mut self) {
        (self.own, self.leave) = (self.own & 0xfff, self.leave & 0xfff);
        self.track = self.track.min(INSERTS - 1);
        self.from = self.from.filter(|c| *c < MAX_CHANNELS);
        self.levels.tame();
        self.places.tame();
    }
    fn changed_own(&self, m: &mut Map<String, Value>) {
        let new = Voice::default();
        let mut put = |differs: bool, k: &str, v: Value| {
            if differs {
                m.insert(k.into(), v);
            }
        };
        put(self.own != new.own, "notes.own", json!(letters(self.own)));
        put(self.leave != new.leave, "notes.leave", json!(letters(self.leave)));
        put(self.from != new.from, "notes.from", json!(self.from));
        put(self.track != new.track, "robot.track", json!(self.track));
        put(self.levels != new.levels, "robot.levels", json!(self.levels.text()));
        put(self.places != new.places, "robot.places", json!(self.places.text()));
    }
    fn describe_own(m: &mut Map<String, Value>) {
        let mut put = |k: &str, v: &str| m.insert(k.into(), json!({"about": v}));
        put("notes.own", "The notes that are in tune with tune.scale Own, as text: 'C D# F G A#'");
        put("notes.leave", "Notes that are never corrected, as text. Empty is none");
        put("notes.from", "The channel whose notes are followed where something is set to Notes, or null. The channel can be muted: its notes still count. They may be drawn in the piano roll or played live");
        put("robot.track", "The insert that speaks with robot.carrier Track, 1 to begin with. It works even while that insert is muted. Use a full, bright sound that lasts");
        put("robot.levels", "How loud each band of the robot is, as text: from the lowest band, 0, to the highest, 1, then ':' and 0 silent, 0.5 unchanged, 1 four times as strong. '0:0.5 1:0.5' changes nothing");
        put("robot.places", "Where each band is, written the same way: 0 left, 0.5 centre, 1 right");
    }
    fn owns_own(name: &str) -> bool {
        OWN.contains(&name)
    }
    /// Who plays and in which key belongs to the song, not to the sound.
    fn keep_own(&mut self, old: &Self) {
        (self.from, self.track, self.leave, self.own) = (old.from, old.track, old.leave, old.own);
        let (new, old) = (&mut self.sound, &old.sound);
        new.whole.lowest = old.whole.lowest;
        if old.tune.scale != Scale::Every || old.tune.key != Root::C {
            new.tune.key = old.tune.key;
            if old.tune.scale != Scale::Every && new.tune.scale != Scale::MinorPentatonic {
                new.tune.scale = old.tune.scale;
            }
        }
    }
    fn characters(&mut self) -> Vec<&mut Character> {
        vec![&mut self.sound.tune.character, &mut self.sound.robot.character]
    }
}
large!(Voice, VoiceSound, "Sets tune.character and robot.character together: Clean, Warm, Vintage or Aggressive");
