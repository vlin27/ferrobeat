//! Sampler: recordings spread over the keys and over how hard you play, played whole, in slices, as a cloud
//! of grains or under a hand like a record, with two filters, its own movement and effects.

use crate::bass::{Character, fits};
use crate::motion::Links;
use crate::sounds::{FxKind, Numbered, Range, Settings, Slot, changed, choices, round, settings, short, tame};
use crate::super_synth::{FilterSettings, Voicing, split, within};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, json};

pub const FILTERS: usize = 2;
pub const MAX_RECS: usize = 256;
pub const MAX_CUTS: usize = 128;
pub const MAX_MARKS: usize = 256;
pub const MAX_PATHS: usize = 32;
pub const MAX_POINTS: usize = 64;
pub const MAX_VOICES: usize = 32;
/// Uncut recordings play as this many equal slices.
pub const EVEN_CUTS: usize = 16;
/// How many grains a note can have at once.
pub const GRAINS: usize = 32;
/// The shortest slice in seconds.
const SHORT: f32 = 0.005;

choices!(
    /// What a key does with a recording.
    Play { Whole "The whole recording", Slices "Slices", Grains "A cloud of grains", Scratch "Under a hand" }
);
choices!(
    /// How the wave is read between its points.
    Read { Fine "Fine", Smooth "Smooth", Raw "Raw" }
);
choices!(
    /// What happens at the end of the loop while a key is held.
    Loops { Off "No loop", Around "Round and round", Bounce "Back and forth" }
);
choices!(
    /// What decides how long a recording takes.
    Fit {
        Tape "Its pitch, like tape", Tempo "Song's tempo, moves pitch", Stretch "Song's tempo, keeps pitch", Free "Its own length",
    }
);
choices!(
    /// Which of the recordings in a group answers a note.
    Turns { Cycle "In turn", Random "By chance", Fresh "By chance, never twice", Pad "By the pad", Bar "A new one each bar" }
);
choices!(
    /// Which keys the slices lie on.
    KeyRow { Every "Every key", White "White keys", Black "Black keys" }
);
choices!(
    /// What the keys do to a cloud of grains.
    KeyTo { Pitch "Its pitch", Place "The place in it", Hit "Which hit" }
);
choices!(
    /// Who moves the record.
    Hand { Hand "The hand", Paths "Drawn paths" }
);
choices!(
    /// The line from one point of a path to the next.
    Line { Straight "Straight", Smooth "Smooth", Jump "Stays, then jumps", Early "Fast, then slow", Late "Slow, then fast" }
);
choices!(
    /// A part of the sound that can stay while the rest changes.
    Part { Recordings "Recordings", Sound "Filters and volume", Movement "Movement", Effects "Effects" }
);

settings!(
    /// One recording, and where on the keys it is.
    RecSettings {
        on: bool = true, "Whether it plays at all";
        stand_in: bool = false, "Only there until a recording of the person's own is loaded, which takes its place";
        path: String = String::new(), "The sound file: WAV, FLAC, MP3 or OGG. A sound made by Ferrobeat is written ferrobeat:Name, see made_recordings in get_sounds";
        name: String = String::new(), "What it is called";
        reverse: bool = false, "Play it backwards";
        whole: bool = false, "Play to the end, even if the note is shorter";
        run_on: bool = false, "Slices: a held key plays on past the next cut, up to the end";
        looped: Loops = Loops::Off, "While the key is held: Off, Around (from loop_to back to loop_from) or Bounce (there and back)";
        leaves: bool = false, "Leave the loop when the note ends and play the rest, instead of looping while it fades";
        time: Fit = Fit::Tape, "What decides how long it takes: Tape (higher keys are also faster), Tempo (fits 'bpm' to the song and moves the pitch, like a record), Stretch (fits 'bpm' or the marks to the song and keeps the pitch) or Free ('length' says how long, and keeps the pitch)";
        row: KeyRow = KeyRow::Every, "Which keys the slices lie on, from 'root' up: Every, White or Black";
        ---
        root = 60.0 in 0.0, 127.0, "The key that plays it at its own pitch. 60 is C5. With slices, the key of the first. Whole numbers";
        low = 0.0 in 0.0, 127.0, "The lowest key it plays. Whole numbers";
        high = 127.0 in 0.0, 127.0, "The highest key it plays. Whole numbers";
        soft = 0.0 in 0.0, 1.0, "Plays only notes at least this hard";
        hard = 1.0 in 0.0, 1.0, "Plays only notes at most this hard";
        fade_keys = 0.0 in 0.0, 24.0, "Keys over which it fades out beyond its lowest and highest, to blend with its neighbours. Whole numbers";
        fade_touch = 0.0 in 0.0, 0.5, "The same for how hard the note is";
        group = 0.0 in 0.0, 99.0, "Of all recordings in the same group that fit a note, only one plays; 'turns' says which. 0 always plays. Whole numbers";
        cut = 0.0 in 0.0, 16.0, "A note of the same cut group stops it, like a closed hi-hat an open one. 0 is none. Whole numbers";
        track = 1.0 in -1.0, 1.0, "How much its pitch follows the keys. 0 is the same on every key";
        level = 0.0 in -60.0, 24.0, "Volume in dB. 0 is the recording as it is";
        pan = 0.0 in -1.0, 1.0, "Left or right";
        semi = 0.0 in -36.0, 36.0, "Semitones above or below";
        fine = 0.0 in -100.0, 100.0, "Cents above or below that. 100 cents are a semitone";
        start = 0.0 in 0.0, 1.0, "Where it starts, as a part of the file";
        end = 1.0 in 0.0, 1.0, "Where it stops, as a part of the file";
        loop_from = 0.0 in 0.0, 1.0, "Where the loop begins, as a part of the file";
        loop_to = 1.0 in 0.0, 1.0, "Where the loop ends, as a part of the file";
        loop_fade = 0.01 in 0.0, 2.0, "Seconds over which the end of the loop blends into its beginning, to hide the seam";
        fade_in = 0.0 in 0.0, 10.0, "Fade-in from where it starts, in seconds of the recording";
        fade_out = 0.0 in 0.0, 10.0, "Fade-out before where it stops, in seconds of the recording";
        bpm = 0.0 in 0.0, 400.0, "The recording's own tempo, for Tempo and Stretch. 0 is not known, so it plays at its own speed";
        length = 1.0 in 0.1, 10.0 log, "Free: how many times as long as the recording";
        cutoff = 0.0 in -8.0, 8.0, "Moves both filters for this recording, in octaves";
    }
);

settings!(
    /// One slice of a recording.
    SliceSettings {
        name: String = String::new(), "What it is called";
        on: bool = true, "Whether it plays";
        reverse: bool = false, "Play it backwards";
        ---
        level = 0.0 in -60.0, 24.0, "Volume in dB";
        pan = 0.0 in -1.0, 1.0, "Left or right";
        tune = 0.0 in -48.0, 48.0, "Pitch in semitones";
        begin = 0.0 in 0.0, 0.95, "Starts this much later, as a part of the slice";
        length = 1.0 in 0.05, 1.0, "How much of it plays";
        attack = 0.0 in 0.0, 2.0, "Extra fade-in, in seconds";
        fade = 0.0 in 0.0, 4.0, "Dies away over this many seconds. 0 is off";
        cutoff = 0.0 in -8.0, 8.0, "Moves both filters for this slice, in octaves";
        resonance = 0.0 in 0.0, 1.0, "Extra resonance for this slice";
        drive = 0.0 in 0.0, 36.0, "Extra distortion for this slice, in dB";
        cut = 0.0 in 0.0, 16.0, "Its own cut group. 0 uses that of the recording. Whole numbers";
    }
);

settings!(
    /// A cloud of short pieces of the recording.
    #[derive(Copy)]
    GrainSettings {
        key_to: KeyTo = KeyTo::Pitch, "What the keys change: Pitch, Place (each key from the root starts 1/24 further in) or Hit (each key from the root starts at the next hit)";
        keep_hits: bool = false, "Play drum hits and other sudden starts whole, for 'hit_hold', so that they stay sharp";
        loops: bool = true, "Start over at the end. Off, the note ends there";
        sync: bool = false, "Start a grain every 'steps' of the song instead of by 'dense', which stutters in time";
        ---
        place = 0.0 in 0.0, 1.0, "Where in the recording it is, or starts, between its start and end";
        speed = 1.0 in -4.0, 4.0, "How fast it moves through the recording. 1 is as recorded, 0 stands still (freeze), below 0 goes backwards";
        size = 0.08 in 0.005, 1.0 log, "Length of a grain, in seconds";
        dense = 4.0 in 0.25, 16.0 log, "How many grains sound at once";
        steps = 1.0 in 0.125, 16.0 log, "With 'sync': steps of the song from grain to grain";
        soft = 0.5 in 0.01, 0.5, "How much of a grain is its fade-in, and as much its fade-out. 0.5 is all of it, softest";
        pitch = 0.0 in -36.0, 36.0, "Pitch of the grains in semitones, without changing the speed";
        spray = 0.0 in 0.0, 2.0, "Starts each grain up to this many seconds away, by chance";
        spray_pitch = 0.0 in 0.0, 24.0, "Moves the pitch of each grain by up to this many semitones, by chance";
        spray_level = 0.0 in 0.0, 1.0, "Makes some grains quieter, by chance";
        backwards = 0.0 in 0.0, 1.0, "How many of the grains play backwards";
        octaves = 0.0 in 0.0, 1.0, "How many of the grains jump an octave up";
        sides = 0.0 in 0.0, 1.0, "Sends the grains to the left and right by turns";
        spray_side = 0.0 in 0.0, 1.0, "Puts each grain somewhere from left to right, by chance";
        sway = 0.0 in 0.0, 1.0, "How far the distance between grains swings, which bends the sound";
        sway_rate = 0.5 in 0.02, 20.0 log, "Speed of that in Hz";
        hit_hold = 0.09 in 0.01, 0.5 log, "How long a hit is kept whole, in seconds";
    }
);

settings!(
    /// The recording as a record under a hand.
    #[derive(Copy)]
    ScratchSettings {
        by: Hand = Hand::Paths, "Who moves the record: Hand (the 'hand' knob, which a curve can move) or Paths (each key from the root plays one drawn path)";
        ---
        speed = 1.0 in -4.0, 4.0, "Speed of the motor, or of all paths. 1 is normal, below 0 runs backwards";
        hand = 0.0 in -8.0, 8.0, "Where the hand has moved the record, in seconds of the recording";
        grip = 0.0 in 0.0, 1.0, "How much the hand holds the record back. 1 stops the motor's pull";
        smooth = 0.01 in 0.001, 0.5 log, "How heavily the record follows, in seconds";
        spin_up = 0.0 in 0.0, 5.0, "Seconds for the motor to get up to speed";
        spin_down = 0.0 in 0.0, 5.0, "Seconds for it to run down after the note, like switching the power off";
    }
);

settings!(
    /// What holds for the whole sound.
    #[derive(Copy)]
    SamplerSound {
        play: Play = Play::Whole, "What a key does: Whole (the recording at the pitch of the key), Slices (each key one slice), Grains (a cloud of short pieces) or Scratch (like a record under a hand)";
        read: Read = Read::Fine, "How the wave is read between its points: Fine (exact), Smooth (a little duller, lighter work) or Raw (steps, as early samplers did, with metallic edges)";
        voicing: Voicing = Voicing::Poly, "Poly (chords), Mono (one note at a time, each with a new start) or Legato (one at a time, overlapping notes keep the recording going and only change its pitch)";
        turns: Turns = Turns::Cycle, "Which recording of a group plays: Cycle (in turn), Random, Fresh (by chance, never the same twice), Pad (by pad.x) or Bar (the next one with every bar of the song)";
        evened: bool = false, "Turn layers down when several sound at once, so that all notes are equally loud";
        glide_always: bool = false, "Slide between all notes, instead of only between those that overlap";
        sharp_hits: bool = true, "Stretch and Free: keep drum hits sharp and exactly on time";
        sample_character: Character = Character::Clean, "What the recording runs through first: Clean (untouched), Warm (tape), Vintage (an old 12-bit sampler) or Aggressive (clipped hard). 'character' sets all three";
        filter_character: Character = Character::Clean, "How the filters are worked out: Clean, Warm, Vintage or Aggressive";
        drive_character: Character = Character::Clean, "How the distortion is worked out: Clean, Warm, Vintage or Aggressive";
        ---
        level = 0.0 in -36.0, 24.0, "Volume of the whole, in dB. 0 plays recordings as loud as they are";
        tune = 0.0 in -36.0, 36.0, "Pitch of everything, in semitones";
        pan = 0.0 in -1.0, 1.0, "Left or right";
        attack = 0.001 in 0.001, 12.0 log, "Fade-in, in seconds";
        hold = 0.0 in 0.0, 12.0, "Time at full volume after it, in seconds";
        decay = 0.5 in 0.005, 12.0 log, "Time to fall to the sustain level, in seconds";
        sustain = 1.0 in 0.0, 1.0, "Level while the note is held";
        release = 0.03 in 0.001, 12.0 log, "Fade-out after the note, in seconds";
        velocity = 0.7 in 0.0, 1.0, "How much softer notes are also quieter";
        voices = 16.0 in 1.0, 32.0, "How many notes can sound at once. The oldest gives way. Whole numbers";
        glide = 0.0 in 0.0, 10.0, "Time to slide from one note to the next, in seconds";
        glide_by_distance = 0.0 in 0.0, 1.0, "Makes 'glide' the time for an octave: 0 takes the same time for every distance, 1 longer for wider ones";
        length = 1.0 in 0.05, 1.0, "How much of its written length each note sounds";
        later = 0.0 in 0.0, 1.0, "Starts every note this much later in its recording or slice. Link it to velocity or chance for variety";
        piece = 0.04 in 0.01, 0.2 log, "Stretch and Free: length of the pieces the sound is put together from, in seconds. Longer suits held chords, shorter suits drums";
        pitch_start = 0.0 in -48.0, 48.0, "Semitones above the note where it starts, sliding to it";
        pitch_time = 0.08 in 0.005, 8.0 log, "How long that slide takes, in seconds";
        vibrato = 0.0 in 0.0, 200.0, "Wavers the pitch by this many cents";
        vibrato_rate = 5.2 in 0.1, 15.0, "Speed of that in Hz";
        vibrato_delay = 0.3 in 0.0, 4.0, "Seconds until it comes in";
        drift = 0.0 in 0.0, 1.0, "Makes each note a little different in pitch, brightness and loudness. 1 is about 20 cents and 2 dB";
        alternate = 0.0 in 0.0, 1.0, "Puts the notes left and right by turns";
        rate = 48000.0 in 1000.0, 48000.0 log, "Fewer steps in time, as an old sampler: how many a second. 48000 is off";
        bits = 24.0 in 1.0, 24.0, "Fewer steps of loudness: how many bits. 24 is off";
        ring = 0.0 in 0.0, 1.0, "Multiplies the sound with a tone (ring modulation), for bells and robots. 1 is all the way";
        ring_hz = 200.0 in 1.0, 8000.0 log, "The pitch of that tone in Hz";
        drive_before = 0.0 in 0.0, 48.0, "Distortion before the filters, in dB";
        serial = 1.0 in 0.0, 1.0, "How much of filter 1 goes on into filter 2 instead of straight out. 0 is side by side, 1 one after the other";
        brightness = 0.0 in -8.0, 8.0, "Moves the cutoff of both filters, in octaves. With both off it still makes the sound darker below 0 and thinner above";
        drive = 0.0 in 0.0, 48.0, "Distortion after the filters, in dB";
        sweep_filter = 2.0 in 0.0, 6.0, "How far a note's own sweep moves the filters, in octaves. Notes say with 'sweep' which way and how fast";
        sweep_pitch = 0.0 in 0.0, 24.0, "How far a note's own sweep moves the pitch, in semitones";
        sweep_round = 0.0 in 0.0, 2.0, "Makes each sweep open and close, like a wah. 0 is one way only";
    }
);

settings!(
    /// How long a drawn path takes.
    PathSettings {
        name: String = String::new(), "What it is called";
        sync: bool = true, "Its length is in steps of the song, instead of seconds";
        again: bool = false, "Start over for as long as the key is held";
        ---
        steps = 4.0 in 0.25, 64.0 log, "Its length in steps. 4 is a beat, 16 a bar";
        secs = 0.5 in 0.02, 30.0 log, "Its length in seconds, when 'sync' is off";
    }
);

/// A point of a path: when, from 0 to 1, how high, from 0 to 1, and the line that follows it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Point {
    pub at: f32,
    pub y: f32,
    pub line: Line,
}
/// The height of a row of points at a time from 0 to 1. Runs on the audio thread.
pub fn height(points: &[Point], t: f32) -> f32 {
    let i = points.partition_point(|p| p.at <= t);
    let (Some(a), Some(b)) = (points.get(i.wrapping_sub(1)), points.get(i)) else {
        return points.get(i.min(points.len().wrapping_sub(1))).map_or(0.0, |p| p.y);
    };
    let x = (t - a.at) / (b.at - a.at).max(1e-6);
    let quarter = std::f32::consts::FRAC_PI_2;
    let x = match a.line {
        Line::Straight => x,
        Line::Smooth => 0.5 - 0.5 * (x * std::f32::consts::PI).cos(),
        Line::Jump => 0.0,
        Line::Early => (x * quarter).sin(),
        Line::Late => 1.0 - (x * quarter).cos(),
    };
    a.y + (b.y - a.y) * x
}
/// Reads points such as `0:0 0.5:1~ 1:0`: when and how high, and the line to the next.
pub fn read_points(t: &str) -> Result<Vec<Point>, String> {
    let mut v = vec![];
    for w in t.split_whitespace() {
        let (rest, line) = match w.chars().last() {
            Some('~') => (&w[..w.len() - 1], Line::Smooth),
            Some('|') => (&w[..w.len() - 1], Line::Jump),
            Some('<') => (&w[..w.len() - 1], Line::Early),
            Some('>') => (&w[..w.len() - 1], Line::Late),
            _ => (w, Line::Straight),
        };
        let part = |x: &str| x.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v));
        let p = rest.split_once(':').and_then(|(a, y)| Some(Point { at: part(a)?, y: part(y)?, line }));
        v.push(p.ok_or(format!("'{w}' is not a point. Write when and how high, both 0 to 1, such as 0.5:1, then ~ (smooth), | (jump), < (fast first) or > (slow first) if the line to the next is not straight."))?);
    }
    if v.is_empty() || v.len() > MAX_POINTS {
        return Err(format!("A path has 1 to {MAX_POINTS} points."));
    }
    if v.windows(2).any(|w| w[1].at < w[0].at) {
        return Err("The points of a path must be in order of time.".into());
    }
    Ok(v)
}
pub fn points_text(v: &[Point]) -> String {
    let mark = |l| match l {
        Line::Straight => "",
        Line::Smooth => "~",
        Line::Jump => "|",
        Line::Early => "<",
        Line::Late => ">",
    };
    v.iter().map(|p| format!("{}:{}{}", round(p.at), round(p.y), mark(p.line))).collect::<Vec<_>>().join(" ")
}

/// What the hand does when a key is pressed.
#[derive(Clone, PartialEq, Debug)]
pub struct Path {
    pub set: PathSettings,
    /// Where in the recording the needle is, and how loud.
    pub moves: Vec<Point>,
    pub volume: Vec<Point>,
}
impl Default for Path {
    fn default() -> Self {
        let p = |at, y| Point { at, y, line: Line::Straight };
        Path { set: PathSettings::default(), moves: vec![p(0.0, 0.0), p(1.0, 1.0)], volume: vec![p(0.0, 1.0)] }
    }
}

/// A recording with its cuts and marks.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Recording {
    pub set: RecSettings,
    /// Where it is cut, in seconds, and what each slice has for itself.
    pub cuts: Vec<f32>,
    pub slices: Vec<SliceSettings>,
    /// Moments of the recording, in seconds, and the beat of the song, from its start, where each belongs.
    pub marks: Vec<[f32; 2]>,
}
impl Recording {
    pub fn new(path: &str) -> Recording {
        Recording { set: RecSettings { path: path.into(), ..RecSettings::default() }, ..Recording::default() }
    }
    /// Its name, or that of its file.
    pub fn title(&self) -> String {
        if !self.set.name.is_empty() {
            return self.set.name.clone();
        }
        let p = self.set.path.strip_prefix(crate::made::HEAD).unwrap_or(&self.set.path);
        std::path::Path::new(p).file_stem().unwrap_or_default().to_string_lossy().into_owned()
    }
    /// Sets new cuts. The slices start without settings of their own.
    pub fn cut_at(&mut self, mut v: Vec<f32>) {
        v.retain(|t| t.is_finite() && *t >= 0.0);
        v.sort_by(f32::total_cmp);
        v.dedup_by(|b, a| *b - *a < SHORT);
        v.truncate(MAX_CUTS);
        self.slices = vec![SliceSettings::default(); v.len()];
        self.cuts = v;
    }
    /// One more cut. The new slice keeps the settings of the one it was part of.
    pub fn cut(&mut self, at: f32) -> Option<usize> {
        if self.cuts.iter().any(|t| (t - at).abs() < SHORT) || at < 0.0 || !at.is_finite() || self.cuts.len() >= MAX_CUTS {
            return None;
        }
        let i = self.cuts.partition_point(|t| *t < at);
        let from = if i > 0 { self.slices[i - 1].clone() } else { SliceSettings::default() };
        self.cuts.insert(i, at);
        self.slices.insert(i, SliceSettings { name: String::new(), ..from });
        Some(i)
    }
    /// Takes a cut away, so its slice joins the one before.
    pub fn join(&mut self, i: usize) {
        if i < self.cuts.len() {
            self.cuts.remove(i);
            self.slices.remove(i);
        }
    }
    /// Moves a cut, but never past its neighbours.
    pub fn move_cut(&mut self, i: usize, to: f32) {
        let lo = if i > 0 { self.cuts[i - 1] + SHORT } else { 0.0 };
        let hi = self.cuts.get(i + 1).map_or(f32::MAX, |t| t - SHORT);
        self.cuts[i] = to.min(hi).max(lo);
    }
    /// Which slice a key plays, if the keys go on for that many.
    pub fn slice_of(&self, key: i32) -> Option<usize> {
        let root = self.set.root.round() as i32;
        let n = if self.cuts.is_empty() { EVEN_CUTS } else { self.cuts.len() };
        let i = match self.set.row {
            KeyRow::Every => key - root,
            row => {
                if black(key) != (row == KeyRow::Black) || key < root {
                    return None;
                }
                (root..key).filter(|k| black(*k) == black(key)).count() as i32
            }
        };
        usize::try_from(i).ok().filter(|i| *i < n)
    }
    /// The key that plays a slice.
    pub fn key_of(&self, slice: usize) -> u8 {
        let root = self.set.root.round() as i32;
        (root..128).find(|k| self.slice_of(*k) == Some(slice)).unwrap_or(127) as u8
    }
    /// The seconds between which a slice plays, without what the slice itself changes.
    pub fn part(&self, slice: usize, secs: f32) -> (f32, f32) {
        let (a, b) = (self.set.start * secs, self.set.end * secs);
        if self.cuts.is_empty() {
            let each = (b - a) / EVEN_CUTS as f32;
            return (a + each * slice as f32, a + each * (slice + 1) as f32);
        }
        let from = self.cuts.get(slice).copied().unwrap_or(0.0).min(secs);
        let end = if b > from { b } else { secs };
        (from, self.cuts.get(slice + 1).copied().unwrap_or(end).min(secs))
    }
    /// The beat, counted from the start of the recording, at which one of its seconds belongs.
    pub fn beat(&self, sec: f64) -> f64 {
        self.across(sec, 0, 1)
    }
    /// The second of the recording that belongs to a beat.
    pub fn second(&self, beat: f64) -> f64 {
        self.across(beat, 1, 0)
    }
    fn across(&self, x: f64, from: usize, to: usize) -> f64 {
        let per = if self.set.bpm > 0.0 { self.set.bpm.max(20.0) as f64 / 60.0 } else { 2.0 };
        // Before the first mark and after the last it goes on at its own tempo.
        let slope = if to == 1 { per } else { 1.0 / per };
        let m = &self.marks;
        let i = m.partition_point(|m| m[from] as f64 <= x);
        match (i.checked_sub(1).and_then(|i| m.get(i)), m.get(i)) {
            (Some(a), Some(b)) => {
                let t = (x - a[from] as f64) / (b[from] - a[from]).max(1e-6) as f64;
                a[to] as f64 + (b[to] - a[to]) as f64 * t
            }
            (Some(a), None) => a[to] as f64 + (x - a[from] as f64) * slope,
            (None, Some(b)) => b[to] as f64 + (x - b[from] as f64) * slope,
            (None, None) => x * slope,
        }
    }
    fn tame(&mut self) {
        self.set.tame();
        let s = &mut self.set;
        if s.end <= s.start {
            (s.start, s.end) = (0.0, 1.0);
        }
        if s.loop_to <= s.loop_from {
            (s.loop_from, s.loop_to) = (0.0, 1.0);
        }
        let slices = std::mem::take(&mut self.slices);
        let mut all: Vec<_> = (self.cuts.iter().copied()).zip(slices.into_iter().chain(std::iter::repeat(SliceSettings::default()))).collect();
        all.retain(|c| c.0.is_finite() && c.0 >= 0.0);
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.truncate(MAX_CUTS);
        (self.cuts, self.slices) = all.into_iter().unzip();
        self.slices.iter_mut().for_each(Settings::tame);
        self.marks.retain(|m| m.iter().all(|v| v.is_finite() && *v >= 0.0));
        self.marks.sort_by(|a, b| a[0].total_cmp(&b[0]));
        // Time cannot run backwards.
        self.marks.dedup_by(|b, a| b[0] - a[0] < 1e-3 || b[1] - a[1] < 1e-3);
        self.marks.truncate(MAX_MARKS);
    }
}
fn black(key: i32) -> bool {
    matches!(key.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

/// All the numbers that a note can turn while it sounds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Knobs {
    pub sound: SamplerSound,
    pub filter: [FilterSettings; FILTERS],
    pub grain: GrainSettings,
    pub scratch: ScratchSettings,
}
impl Default for Knobs {
    fn default() -> Self {
        let mut k = Knobs { sound: Default::default(), filter: Default::default(), grain: Default::default(), scratch: Default::default() };
        k.filter[1].kind = crate::super_synth::FilterKind::High12;
        k.filter[1].cutoff = 120.0;
        k
    }
}
/// The place of a knob in `Knobs`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot(u8, u8);

impl Knobs {
    /// Runs on the audio thread, so it must not allocate.
    pub fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        if let Some(k) = name.strip_prefix("grain.") {
            return self.grain.knob(k);
        }
        if let Some(k) = name.strip_prefix("scratch.") {
            return self.scratch.knob(k);
        }
        match split(name) {
            None => self.sound.knob(name),
            Some(("filter", i, k)) => self.filter.get_mut(i)?.knob(k),
            _ => None,
        }
    }
    pub fn find(name: &str) -> Option<Spot> {
        let at = |list: &[&str], n: &str| list.iter().position(|x| *x == n).map(|x| x as u8);
        if let Some(k) = name.strip_prefix("grain.") {
            return Some(Spot(1, at(GrainSettings::NAMES, k)?));
        }
        if let Some(k) = name.strip_prefix("scratch.") {
            return Some(Spot(2, at(ScratchSettings::NAMES, k)?));
        }
        match split(name) {
            None => Some(Spot(0, at(SamplerSound::NAMES, name)?)),
            Some(("filter", i, k)) if i < FILTERS => Some(Spot(10 + i as u8, at(FilterSettings::NAMES, k)?)),
            _ => None,
        }
    }
    pub fn at(&mut self, s: Spot) -> Option<(&mut f32, Range)> {
        let i = s.1 as usize;
        match s.0 {
            0 => self.sound.nth(i),
            1 => self.grain.nth(i),
            2 => self.scratch.nth(i),
            n => self.filter.get_mut(n as usize - 10)?.nth(i),
        }
    }
    fn tame(&mut self) {
        self.sound.tame();
        self.grain.tame();
        self.scratch.tame();
        self.filter.iter_mut().for_each(Settings::tame);
    }
}

/// Whether links can turn this.
pub fn linkable(name: &str) -> bool {
    Knobs::find(name).is_some() || linked_after(name)
}
/// The knobs that work on all notes together, where the newest note counts.
pub fn linked_after(name: &str) -> bool {
    crate::auto::in_slot(name).is_some_and(|(_, k)| FxKind::ALL.iter().any(|f| crate::sounds::Effect::new(*f).knob(k).is_some()))
}

fn read<T: serde::de::DeserializeOwned>(k: &str, v: &Value) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|e| format!("'{k}' is not valid: {e}"))
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct SuperSampler {
    pub knobs: Knobs,
    pub recs: Vec<Recording>,
    pub paths: Vec<Path>,
    pub motion: Links,
    pub fx: Vec<Slot>,
    /// What stays when a ready-made sound is put on.
    pub keep: Vec<Part>,
}

impl SuperSampler {
    pub fn of(path: &str) -> SuperSampler {
        SuperSampler { recs: vec![Recording::new(path)], ..Default::default() }
    }
    pub fn set_character(&mut self, c: Character) {
        let s = &mut self.knobs.sound;
        (s.sample_character, s.filter_character, s.drive_character) = (c, c, c);
    }
    pub fn character(&self) -> Option<Character> {
        let s = &self.knobs.sound;
        (s.sample_character == s.filter_character && s.filter_character == s.drive_character).then_some(s.sample_character)
    }
    /// Everything that differs from a new one, by the names an assistant uses.
    pub fn changed(&self) -> Value {
        let base = Knobs::default();
        let mut m = changed(&self.knobs.sound, &base.sound).as_object().cloned().unwrap_or_default();
        let mut put = |head: String, v: Value| {
            for (k, v) in v.as_object().into_iter().flatten() {
                m.insert(format!("{head}.{k}"), v.clone());
            }
        };
        for (i, (a, b)) in self.knobs.filter.iter().zip(&base.filter).enumerate() {
            put(format!("filter{}", i + 1), changed(a, b));
        }
        put("grain".into(), changed(&self.knobs.grain, &base.grain));
        put("scratch".into(), changed(&self.knobs.scratch, &base.scratch));
        for (i, r) in self.recs.iter().enumerate() {
            put(format!("rec{}", i + 1), changed(&r.set, &RecSettings::default()));
            for (n, s) in r.slices.iter().enumerate() {
                put(format!("rec{}.slice{}", i + 1, n + 1), changed(s, &SliceSettings::default()));
            }
        }
        for (i, p) in self.paths.iter().enumerate() {
            put(format!("path{}", i + 1), changed(&p.set, &PathSettings::default()));
        }
        for (i, r) in self.recs.iter().enumerate() {
            if !r.cuts.is_empty() {
                m.insert(format!("rec{}.cuts", i + 1), json!(r.cuts));
            }
            if !r.marks.is_empty() {
                m.insert(format!("rec{}.marks", i + 1), json!(r.marks));
            }
        }
        for (i, p) in self.paths.iter().enumerate() {
            m.insert(format!("path{}.move", i + 1), points_text(&p.moves).into());
            if p.volume != Path::default().volume {
                m.insert(format!("path{}.volume", i + 1), points_text(&p.volume).into());
            }
        }
        if !self.recs.is_empty() {
            m.insert("recs".into(), self.recs.len().into());
        }
        if !self.paths.is_empty() {
            m.insert("paths".into(), self.paths.len().into());
        }
        if !self.keep.is_empty() {
            m.insert("keep".into(), json!(self.keep));
        }
        m.append(&mut self.motion.changed(&Links::default()));
        if !self.fx.is_empty() {
            let one = |s: &Slot| json!({"slot": s.id, "kind": s.effect.kind(), "on": s.on, "settings": s.effect.changed()});
            m.insert("effects".into(), self.fx.iter().map(one).collect());
        }
        short(Value::Object(m))
    }
    /// Sets what is not a plain number. Effects are the business of whoever knows them.
    pub fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        let count = |most: usize| {
            let n = v.as_u64().filter(|n| *n <= most as u64);
            n.map(|n| n as usize).ok_or(format!("'{name}' is how many there are, 0 to {most}."))
        };
        match name {
            "recs" => return Some(count(MAX_RECS).map(|n| self.recs.resize_with(n, Recording::default))),
            "paths" => return Some(count(MAX_PATHS).map(|n| self.paths.resize_with(n, Path::default))),
            "keep" => return Some(read(name, v).map(|k| self.keep = k)),
            "character" => return Some(read(name, v).map(|c| self.set_character(c))),
            "links" => {
                let mut new = self.motion.clone();
                let r = new.put(name, v)?;
                let stranger = new.links.iter().find(|l| !linkable(&l.to) && !new.moves(&l.to)).map(|l| l.to.clone());
                return Some(r.and_then(|_| match stranger {
                    Some(k) => Err(format!("'{k}' is a setting that cannot be linked, or no setting at all.")),
                    None => {
                        self.motion = new;
                        Ok(())
                    }
                }));
            }
            _ => {}
        }
        if let Some(k) = name.strip_prefix("grain.") {
            return within(&mut self.knobs.grain, name, k, v);
        }
        if let Some(k) = name.strip_prefix("scratch.") {
            return within(&mut self.knobs.scratch, name, k, v);
        }
        match split(name) {
            None => within(&mut self.knobs.sound, name, name, v),
            Some(("filter", i, k)) => within(self.knobs.filter.get_mut(i)?, name, k, v),
            Some(("rec", i, k)) => {
                let r = self.recs.get_mut(i)?;
                match k {
                    "cuts" => Some(read::<Vec<f32>>(name, v).and_then(|c| {
                        if c.len() > MAX_CUTS || c.iter().any(|t| *t < 0.0) {
                            return Err(format!("'{name}' is a list of at most {MAX_CUTS} moments in seconds."));
                        }
                        r.cut_at(c);
                        Ok(())
                    })),
                    "marks" => Some(read::<Vec<[f32; 2]>>(name, v).and_then(|c| {
                        let up = c.windows(2).all(|w| w[1][0] - w[0][0] >= 1e-3 && w[1][1] - w[0][1] >= 1e-3);
                        if c.len() > MAX_MARKS || !up || c.iter().flatten().any(|t| *t < 0.0) {
                            return Err(format!("'{name}' is a list of at most {MAX_MARKS} pairs, [second of the recording, beat], in order."));
                        }
                        r.marks = c;
                        Ok(())
                    })),
                    _ => match split(k) {
                        Some(("slice", n, k)) => within(r.slices.get_mut(n)?, name, k, v),
                        _ => within(&mut r.set, name, k, v),
                    },
                }
            }
            Some(("path", i, k)) => {
                if i >= MAX_PATHS {
                    return None;
                }
                let points = || v.as_str().map_or_else(|| Err(format!("'{name}' is text")), read_points);
                if matches!(k, "move" | "ready") && self.paths.len() <= i {
                    self.paths.resize_with(i + 1, Path::default);
                }
                let p = self.paths.get_mut(i)?;
                match k {
                    "move" => Some(points().map(|x| p.moves = x)),
                    "volume" => Some(points().map(|x| p.volume = x)),
                    "ready" => {
                        let found = v.as_str().and_then(crate::super_samplers::path);
                        Some(found.map(|x| *p = x.clone()).ok_or(format!("'{name}' is the name of a ready-made path, from sampler_paths in get_sounds.")))
                    }
                    _ => within(&mut p.set, name, k, v),
                }
            }
            Some(_) => self.motion.put(name, v),
        }
    }
    /// Plays a recording the way another was played: everything but what and where it is.
    pub fn play_like(r: &mut Recording, way: &RecSettings) {
        let what = ["path", "name", "stand_in", "root", "low", "high", "bpm", "level"];
        for (k, v) in changed(way, &RecSettings::default()).as_object().into_iter().flatten().filter(|x| !what.contains(&x.0.as_str())) {
            match (r.set.knob(k), v.as_f64()) {
                (Some((x, _)), Some(new)) => *x = new as f32,
                _ => drop(within(&mut r.set, k, k, v)),
            }
        }
    }
    /// Another sound on top of this one, which keeps what is to stay. Sounds that have no recording, or only one
    /// that stands in for the person's, are ways to play those that are there.
    pub fn replace(&mut self, new: &SuperSampler) {
        if let [r] = &new.recs[..]
            && r.set.stand_in
            && !self.recs.is_empty()
            && !self.keep.contains(&Part::Recordings)
        {
            let mut way = new.clone();
            way.recs.clear();
            // Another stand-in may suit this way better.
            if self.recs.iter().all(|r| r.set.stand_in) {
                self.recs = new.recs.clone();
            }
            self.recs.iter_mut().for_each(|x| Self::play_like(x, &r.set));
            return self.replace(&way);
        }
        let old = std::mem::replace(self, new.clone());
        let stays = |p| old.keep.contains(&p);
        if new.recs.is_empty() || stays(Part::Recordings) {
            self.recs = old.recs;
        }
        if new.paths.is_empty() {
            self.paths = old.paths;
        }
        if stays(Part::Sound) {
            let play = self.knobs.sound.play;
            (self.knobs.sound, self.knobs.filter) = (old.knobs.sound, old.knobs.filter);
            self.knobs.sound.play = play;
        }
        if stays(Part::Movement) {
            self.motion = old.motion;
        }
        if stays(Part::Effects) {
            self.fx = old.fx;
        }
        self.keep = old.keep;
    }
    /// The same sound as the small sampler makes, as near as the two can be.
    pub fn from_old(s: &crate::sounds::Sampler) -> SuperSampler {
        use crate::sounds::{Filter, Moves, Wave};
        use crate::motion::{Link, Shape, Source};
        use crate::super_synth::FilterKind;
        let mut n = SuperSampler::of(&s.path);
        let r = &mut n.recs[0];
        r.set.root = s.root as f32;
        (r.set.start, r.set.end, r.set.reverse, r.set.whole) = (s.start, s.end, s.reverse, s.one_shot);
        if s.looped && !s.one_shot {
            r.set.looped = Loops::Around;
            (r.set.loop_from, r.set.loop_to, r.set.loop_fade) = (s.loop_from.max(s.start), s.end, s.loop_fade);
        }
        r.set.level = 20.0 * s.level.max(1e-3).log10();
        r.set.semi = s.tune.trunc();
        r.set.fine = (s.tune - s.tune.trunc()) * 100.0;
        if let Some(bpm) = s.follows() {
            (r.set.bpm, r.set.time) = (bpm, Fit::Stretch);
        } else if s.shift != 0.0 {
            r.set.time = Fit::Free;
        }
        if s.shift != 0.0 {
            // The small one could move the pitch in two ways at once. Here one amount of semitones is enough.
            r.set.semi = (r.set.semi + s.shift.trunc()).clamp(-36.0, 36.0);
            r.set.fine += (s.shift - s.shift.trunc()) * 100.0;
        }
        let k = &mut n.knobs;
        if !s.slices.is_empty() {
            r.cut_at(s.slices.clone());
            for (i, p) in s.pads.iter().enumerate().take(r.slices.len()) {
                let d = &mut r.slices[i];
                (d.level, d.pan, d.tune, d.reverse) = (20.0 * p.level.max(1e-3).log10(), p.pan, p.tune, p.reverse);
            }
            k.sound.play = Play::Slices;
        }
        let f = &mut k.filter[0];
        f.on = s.filter_on;
        f.kind = match (s.filter, s.steep) {
            (Filter::Low, false) => FilterKind::Low12,
            (Filter::Low, true) => FilterKind::Low24,
            (Filter::High, false) => FilterKind::High12,
            (Filter::High, true) => FilterKind::High24,
            (Filter::Band, false) => FilterKind::Band12,
            (Filter::Band, true) => FilterKind::Band24,
            (Filter::Notch, _) => FilterKind::Notch,
        };
        (f.cutoff, f.resonance, f.key, f.velocity) = (s.cutoff, s.resonance, s.key_track, s.vel_cutoff);
        let d = &mut k.sound;
        (d.attack, d.hold, d.decay, d.sustain, d.release) = (s.attack.max(0.001), s.hold, s.decay, s.sustain, s.release);
        let shape = |w: Wave| match w {
            Wave::Sine => Shape::Sine,
            Wave::Triangle => Shape::Triangle,
            Wave::Saw => Shape::Rise,
            Wave::Square => Shape::Square,
        };
        for (i, (m, to, whole)) in
            [(Moves::Pan, "pan", 2.0), (Moves::Filter, "brightness", 16.0), (Moves::Pitch, "tune", 72.0), (Moves::Volume, "level", 60.0)].into_iter().enumerate()
        {
            let x = s.motion(m);
            if m != Moves::Volume && x.amount != 0.0 {
                n.motion.env[i] = crate::motion::Env {
                    delay: x.delay, attack: x.attack.max(0.001), hold: x.hold, decay: x.decay, sustain: x.sustain, release: x.release.max(0.005), again: false,
                };
                n.motion.links.push(Link { from: Source::ALL[Source::Env1 as usize + i], by: Source::Always, to: to.into(), amount: x.amount / whole });
            }
            if x.lfo != 0.0 {
                let l = &mut n.motion.lfo[i];
                (l.shape, l.sync, l.rise) = (shape(x.wave), s.lfo_sync, x.rise);
                // The volume only goes down from where it is, and here it counts in dB.
                l.up = m == Moves::Volume;
                let far = if l.up { 20.0 * (1.0 - x.lfo).max(1e-3).log10() } else { x.lfo };
                if s.lfo_sync { l.steps = x.rate.max(0.25) } else { l.rate = x.rate }
                n.motion.links.push(Link { from: Source::ALL[Source::Lfo1 as usize + i], by: Source::Always, to: to.into(), amount: far / whole });
            }
        }
        n.tame();
        n
    }
}

impl Settings for SuperSampler {
    fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        if let Some((id, k)) = crate::auto::in_slot(name) {
            return self.fx.iter_mut().find(|s| s.id == id)?.effect.knob(k);
        }
        if name.starts_with("lfo") || name.starts_with("env") || name.starts_with("macro") || name.starts_with("pad.") {
            return self.motion.knob(name);
        }
        match split(name) {
            Some(("rec", i, k)) => {
                let r = self.recs.get_mut(i)?;
                match split(k) {
                    Some(("slice", n, k)) => r.slices.get_mut(n)?.knob(k),
                    _ => r.set.knob(k),
                }
            }
            Some(("path", i, k)) => self.paths.get_mut(i)?.set.knob(k),
            _ => self.knobs.knob(name),
        }
    }
    fn tame(&mut self) {
        self.knobs.tame();
        self.recs.truncate(MAX_RECS);
        self.recs.iter_mut().for_each(Recording::tame);
        self.paths.truncate(MAX_PATHS);
        for p in &mut self.paths {
            p.set.tame();
            for v in [&mut p.moves, &mut p.volume] {
                v.truncate(MAX_POINTS);
                for x in v.iter_mut() {
                    tame(&mut x.at, 0.0, 1.0);
                    tame(&mut x.y, 0.0, 1.0);
                }
                v.sort_by(|a, b| a.at.total_cmp(&b.at));
                if v.is_empty() {
                    v.push(Point { at: 0.0, y: 1.0, line: Line::Straight });
                }
            }
        }
        self.motion.tame(linkable);
        self.fx.retain(|s| fits(s.effect.kind()));
        crate::sounds::tame_slots(&mut self.fx);
        self.keep.truncate(Part::ALL.len());
    }
    fn describe() -> Value {
        let mut m = SamplerSound::describe().as_object().cloned().unwrap_or_default();
        let mut more = |k: &str, v: Value| m.insert(k.into(), v);
        more("recs", json!({"about": "How many recordings it has, 0 to 256. load_recording adds them from files, SoundFonts (.sf2) and SFZ instruments. Set rec1.path to change one by hand"}));
        more("rec1", json!({"about": "Recording 1. Write rec1.root and so on, up to rec256. To have several react to how hard a key is hit, give each its own 'soft' and 'hard'; to have them take turns, the same 'group'", "settings": RecSettings::describe()}));
        more("rec1.cuts", json!({"about": "Where it is cut into slices, in seconds, as a list: [0, 0.35, 0.71]. slice_sample finds them. An uncut recording plays as 16 equal slices. Setting it takes the settings of the slices away"}));
        more("rec1.slice1", json!({"about": "Slice 1 of recording 1. Write rec1.slice1.tune and so on. Only slices made by cuts have settings", "settings": SliceSettings::describe()}));
        more("rec1.marks", json!({"about": "With time Stretch: moves moments of the recording to the beat they belong on, as pairs [second, beat], such as [[0, 0], [0.52, 1], [1.01, 2]]. Between them it is stretched. time_recording finds them. [] uses 'bpm' alone"}));
        more("filter1", json!({"about": "Filter 1 of 2. Write filter1.cutoff and so on. Both are off at first; filter 2 starts as a gentle high-pass", "settings": FilterSettings::describe()}));
        more("grain", json!({"about": "The cloud of grains, for play Grains. Write grain.size and so on", "settings": GrainSettings::describe()}));
        more("scratch", json!({"about": "The record under a hand, for play Scratch. Write scratch.speed and so on", "settings": ScratchSettings::describe()}));
        more("path1", json!({"about": "Path 1 of up to 32, for play Scratch by Paths: what the hand does when a key is pressed. The key 'root' of the recording plays path 1, the next key path 2. Write path1.steps and so on", "settings": PathSettings::describe()}));
        let mut about = |k: &str, about: &str| more(k, json!({"about": about}));
        about("path1.move", "Where in the recording the needle is over the path's time, as points 'when:where', both 0 to 1: '0:0 0.5:1 1:0' goes there and back. After a point ~ makes the line to the next smooth, | stays and then jumps, < is fast first and > slow first. At most 64 points. Setting it makes the path");
        about("path1.volume", "How loud it is over the path's time, the same way: '0:1| 0.4:0| 0.6:1' closes for a moment, as a DJ does with the crossfader");
        about("path1.ready", "Puts a ready-made path there by its name, from sampler_paths in get_sounds");
        about("paths", "How many paths there are, 0 to 32");
        about("character", "Sets sample_character, filter_character and drive_character together: Clean (exact), Warm (tape and valves), Vintage (an old 12-bit sampler) or Aggressive (hard and bright)");
        about("effects", "The effects, in order, as for set_insert: [{kind, on, settings}], with 'slot' to keep one that is there. All kinds but Limiter and Duck. Replaces the whole chain");
        about("keep", "Which parts stay when a ready-made sound is put on: a list of Recordings, Sound, Movement and Effects. The ready-made sounds under 'Sampler: ways to play yours' never bring a recording");
        m.append(&mut Links::describe());
        Value::Object(m)
    }
}

// In a song only what differs from a new sampler is written, by the same names.
impl Serialize for SuperSampler {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.changed().serialize(s)
    }
}
impl<'de> Deserialize<'de> for SuperSampler {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let m = Map::<String, Value>::deserialize(d)?;
        let mut s = SuperSampler::default();
        // What makes room for others comes first.
        let first = |k: &str| matches!(k, "recs" | "paths");
        for (k, v) in m.iter().filter(|x| first(x.0)).chain(m.iter().filter(|x| x.0.ends_with(".cuts"))) {
            let _ = s.put(k, v);
        }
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
            } else if !first(k) && !k.ends_with(".cuts") {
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
        let mut s = SuperSampler::default();
        assert_eq!(s.changed(), json!({}), "a new one has nothing to tell");
        s.put("recs", &json!(12)).unwrap().unwrap();
        s.put("rec12.cuts", &json!([0.0, 0.5, 1.25])).unwrap().unwrap();
        s.put("path2.move", &json!("0:0~ 0.5:1| 0.7:0.25< 0.8:0.5> 1:0")).unwrap().unwrap();
        s.put("path2.volume", &json!("0:1 1:0")).unwrap().unwrap();
        assert_eq!(s.paths.len(), 2);
        let mut all: Vec<String> = SamplerSound::NAMES.iter().map(|k| k.to_string()).collect();
        all.extend(GrainSettings::NAMES.iter().map(|k| format!("grain.{k}")));
        all.extend(ScratchSettings::NAMES.iter().map(|k| format!("scratch.{k}")));
        all.extend((1..=2).flat_map(|i| FilterSettings::NAMES.iter().map(move |k| format!("filter{i}.{k}"))));
        for k in &all {
            assert_eq!(s.knobs.at(Knobs::find(k).unwrap()).unwrap().1, s.knobs.knob(k).unwrap().1, "{k}");
            assert!(linkable(k));
        }
        all.extend(SliceSettings::NAMES.iter().map(|k| format!("rec12.slice3.{k}")));
        all.extend(PathSettings::NAMES.iter().map(|k| format!("path2.{k}")));
        all.extend(["rec12.root", "rec12.level", "rec12.length", "lfo2.rate", "env6.attack", "macro8", "pad.y"].map(String::from));
        let mut n = 0.013;
        for k in &all {
            let (x, r) = s.knob(k).unwrap_or_else(|| panic!("{k}"));
            n = (n * 1.7f32 + 0.031).fract();
            *x = r.lo + (r.hi - r.lo) * n;
        }
        for (k, v) in [
            ("rec1.path", json!("a b.wav")), ("rec12.looped", json!("Bounce")), ("rec12.time", json!("Stretch")), ("rec12.slice2.reverse", json!(true)),
            ("rec12.marks", json!([[0.0, 0.0], [0.6, 1.0]])), ("play", json!("Grains")), ("character", json!("Vintage")), ("filter2.on", json!(true)),
            ("grain.key_to", json!("Hit")), ("scratch.by", json!("Hand")), ("path1.again", json!(true)), ("keep", json!(["Effects"])),
            ("links", json!([{"from": "Macro1", "to": "grain.place", "amount": 0.5}, {"from": "Lfo1", "to": "fx1.reverb_mix", "amount": 0.5}])),
        ] {
            s.put(k, &v).unwrap_or_else(|| panic!("{k}")).unwrap();
        }
        for (k, v) in [
            ("links", json!([{"from": "Macro1", "to": "nothing", "amount": 0.5}])), ("rec1.marks", json!([[1.0, 1.0], [0.5, 2.0]])),
            ("path1.move", json!("0:0 2:1")), ("path1.move", json!("0.5:0 0:1")), ("recs", json!(999)), ("path1.ready", json!("no such path")),
        ] {
            assert!(s.put(k, &v).unwrap().is_err(), "{k}");
        }
        assert!(s.put("nothing", &json!(1)).is_none() && s.put("rec13.on", &json!(true)).is_none() && s.put("rec12.slice4.on", &json!(true)).is_none());
        put_slot(&mut s.fx, 0, FxKind::Reverb);
        *s.knob("fx1.reverb_mix").unwrap().0 = 0.7;
        s.tame();
        let text = serde_json::to_string(&s).unwrap();
        let again = serde_json::from_str::<SuperSampler>(&text).unwrap();
        assert_eq!(again.changed(), s.changed());
        assert_eq!(again, s);
    }

    #[test]
    fn slices_lie_on_the_keys_they_should() {
        let mut r = Recording::new("x");
        r.cut_at(vec![0.0, 1.0, 2.0, 3.0]);
        assert_eq!((r.slice_of(59), r.slice_of(60), r.slice_of(63), r.slice_of(64)), (None, Some(0), Some(3), None));
        r.set.row = KeyRow::White;
        assert_eq!([60, 61, 62, 64, 65, 67].map(|k| r.slice_of(k)), [Some(0), None, Some(1), Some(2), Some(3), None]);
        r.set.row = KeyRow::Black;
        assert_eq!([60, 61, 62, 63, 66].map(|k| r.slice_of(k)), [None, Some(0), None, Some(1), Some(2)]);
        assert_eq!(r.key_of(2), 66);
        assert_eq!(r.part(1, 4.0), (1.0, 2.0));
        assert_eq!(r.part(3, 3.5), (3.0, 3.5));
        r.slices[1].tune = 5.0;
        assert_eq!(r.cut(1.5), Some(2));
        assert!(r.slices[2].tune == 5.0 && r.cut(1.501).is_none());
        r.join(2);
        assert_eq!(r.cuts, [0.0, 1.0, 2.0, 3.0]);
    }

    #[test]
    fn marks_put_moments_on_beats() {
        let mut r = Recording::new("x");
        r.set.bpm = 120.0;
        assert_eq!((r.beat(1.0), r.second(4.0)), (2.0, 2.0));
        r.marks = vec![[0.1, 0.0], [0.7, 1.0], [1.1, 2.0]];
        for (s, b) in [(0.1, 0.0), (0.4, 0.5), (0.7, 1.0), (1.1, 2.0), (2.1, 4.0), (0.0, -0.2)] {
            assert!((r.beat(s) - b).abs() < 1e-5 && (r.second(b) - s).abs() < 1e-5, "{s} {b}");
        }
    }

    #[test]
    fn a_way_to_play_leaves_the_recordings() {
        let mut s = SuperSampler::of("mine.wav");
        s.recs[0].cut_at(vec![0.0, 0.5]);
        let mut way = SuperSampler::default();
        way.knobs.sound.play = Play::Grains;
        s.replace(&way);
        assert!(s.recs[0].cuts.len() == 2 && s.knobs.sound.play == Play::Grains);
        s.replace(&SuperSampler::of("other.wav"));
        assert_eq!(s.recs[0].set.path, "other.wav");
        s.keep = vec![Part::Recordings];
        s.replace(&SuperSampler::of("third.wav"));
        assert_eq!(s.recs[0].set.path, "other.wav");
    }
}
