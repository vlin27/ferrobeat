//! Echo and room: eight echoes that can feed each other, a room that is worked out, and spaces taken from a
//! sound file, with movement for all of it.

use crate::bass::Character;
use crate::effects::Large;
use crate::eqfilter::{POINTS, Side, Slope, read_curve};
use crate::moves::{Drawn, Moves, numbered, put_changed, put_field};
use crate::sounds::{Effect, FxKind, Range, Settings, changed, choices, round, settings, short, tame};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::sync::Arc;

pub const ECHOES: usize = 8;
/// The longest an echo can take, in seconds.
pub const LONGEST: f32 = 8.0;

choices!(
    /// Where the repeats of an echo go.
    Way { Straight "Stays on its side", PingPong "Ping-pong", Swap "Changes sides", Mono "In the middle" }
);
choices!(
    /// What happens to the sound inside an echo when its time changes.
    Change { Keep "Keeps its pitch", Slide "Slides like tape" }
);
choices!(Cut {
    Off "No filter", Low "Low-pass", High "High-pass", Band "Band-pass", Notch "Notch", LowShelf "Low shelf", Bell "Bell", HighShelf "High shelf",
});
impl Cut {
    pub fn has_gain(self) -> bool {
        matches!(self, Cut::LowShelf | Cut::Bell | Cut::HighShelf)
    }
}
choices!(RoomKind { Room "Room", Hall "Hall", Plate "Metal plate", Spring "Springs", Bloom "Bloom" });
choices!(
    /// What a space is made from.
    Source { File "Sound file", Swell "Swell", Burst "Burst", Tube "Tube", Box "Small box", Dust "Dust" }
);

settings!(
    /// What concerns the whole effect.
    #[derive(Copy)]
    Whole {
        side: Side = Side::Both, "Which part of the stereo sound gets echoes and a room: Both, Left, Right, Mid or Sides. The original always stays whole";
        ---
        input = 0.0 in -60.0, 12.0, "Volume going into the echoes and the room, in dB. -60 is off. What already sounds goes on, so turning it down lets the last echoes ring out";
        dry = 0.0 in -60.0, 12.0, "Volume of the original, in dB. -60 is off, for an insert that others send to";
        wet = 0.0 in -60.0, 12.0, "Volume of the echoes, the room and the space together, in dB. -60 is off";
        level = 0.0 in -36.0, 24.0, "Volume of everything coming out, in dB";
        low_cut = 20.0 in 20.0, 2000.0 log, "Takes what is below this frequency in Hz out of the echoes and the room, 12 dB per octave, which keeps the bass clean. 20 is off";
        high_cut = 20000.0 in 500.0, 20000.0 log, "Takes what is above this frequency in Hz out of them. 20000 is off";
        tone = 0.0 in -12.0, 12.0, "Tips the tone of the echoes and the room around 1000 Hz, in dB from the lowest to the highest: above 0 is brighter, below 0 darker";
        width = 1.0 in 0.0, 2.0, "Width of the echoes and the room. 0 is mono, 1 as they are, 2 twice as wide";
        duck = 0.0 in 0.0, 30.0, "How far the echoes and the room step back while the sound itself plays, in dB, so they fill only the gaps";
        duck_release = 0.25 in 0.02, 2.0 log, "How fast they come back afterwards, in seconds";
        freeze = 0.0 in 0.0, 1.0, "At 1 the echoes and the room take in nothing new and hold what they have without end";
    }
);
settings!(
    #[derive(Copy)]
    Echo {
        on: bool = false, "Switches this echo on or off";
        sync: bool = true, "Time it by 'steps', in step with the song, instead of by 'secs'";
        way: Way = Way::Straight, "Straight: repeats stay where they are. PingPong: they jump from left to right. Swap: left and right change places each time. Mono: all in the middle";
        change: Change = Change::Keep, "When its time changes. Keep: the sound inside keeps its pitch. Slide: it bends, as when a tape speeds up";
        character: Character = Character::Clean, "What each repeat goes through. Clean: nothing at all. Warm: tape, a little duller and rounder each time. Vintage: an old echo pedal, dark and soft. Aggressive: a small overdriven speaker";
        first: bool = true, "The first echo is changed too. If false it is a plain copy and only the repeats after it go through the filter, the distortion and the rest";
        flip: bool = false, "Turns every repeat upside down against the one before, which thins the bass of short echoes";
        flip_out: bool = false, "Turns its whole sound upside down";
        in_kind: Cut = Cut::Off, "A filter for what goes in, once: Off, Low, High, Band, Notch, LowShelf, Bell or HighShelf";
        in_slope: Slope = Slope::S12, "How steep that is: S12, S24, S36 or S48 dB per octave";
        kind: Cut = Cut::Off, "A filter that every repeat goes through again: Off, Low, High, Band, Notch, LowShelf, Bell or HighShelf";
        slope: Slope = Slope::S12, "How steep that is: S12, S24, S36 or S48 dB per octave";
        ---
        steps = 3.0 in 0.0625, 64.0 log, "Time between echoes in steps of the song. 4 is a beat, 3 a dotted eighth, 2.6667 a triplet quarter. At most 8 seconds";
        secs = 0.35 in 0.001, 8.0 log, "Time between echoes in seconds, without sync";
        offset = 0.0 in -0.5, 0.5, "Makes one side later, as a part of the time: above 0 the right, below 0 the left. 0.01 widens, 0.5 gives another rhythm";
        feedback = 0.4 in 0.0, 1.2, "How loud each repeat is against the one before. 0 is a single echo, 1 never fades, above 1 it grows until it is held at 6 dB over full scale";
        input = 0.0 in -60.0, 12.0, "Volume going into this echo, in dB. -60 is off, for an echo that only another one feeds";
        in_pan = 0.0 in -1.0, 1.0, "What goes in: only the left at -1, only the right at 1";
        in_cutoff = 1000.0 in 20.0, 20000.0 log, "Frequency of the filter for what goes in, in Hz";
        in_resonance = 0.0 in 0.0, 1.0, "Emphasis at that frequency. For Band, Notch and Bell: how narrow";
        in_gain = 0.0 in -24.0, 24.0, "Bell and shelves: how far it raises or lowers, in dB";
        cutoff = 2500.0 in 20.0, 20000.0 log, "Frequency of the filter for the repeats, in Hz";
        resonance = 0.0 in 0.0, 1.0, "Emphasis at that frequency. For Band, Notch and Bell: how narrow";
        gain = 0.0 in -24.0, 24.0, "Bell and shelves: how far it raises or lowers, in dB, again with every repeat";
        drive = 0.0 in 0.0, 36.0, "Distortion of the repeats in dB";
        bits = 24.0 in 2.0, 24.0, "Fewer bits make the repeats rough and digital. 24 is off";
        rate = 48000.0 in 500.0, 48000.0 log, "A lower sample rate in Hz makes them dull and metallic. 48000 is off";
        smear = 0.0 in 0.0, 1.0, "Blurs each repeat more than the one before, until echoes turn into a cloud";
        smear_size = 30.0 in 1.0, 100.0 log, "How long the blur is, in milliseconds";
        wow = 0.0 in 0.0, 20.0, "Swings its time by this many milliseconds, which bends the pitch as an old tape does";
        wow_rate = 0.5 in 0.02, 20.0 log, "Speed of that in Hz";
        wow_filter = 0.0 in 0.0, 4.0, "Swings the filter for the repeats along with it, in octaves";
        slide = 0.15 in 0.01, 2.0 log, "Seconds it takes to reach another time, with change Slide";
        pieces = 0.0 in 0.0, 32.0, "Chops each echo into this many pieces. 0 is off. Whole numbers";
        piece_shape = 0.5 in 0.0, 1.0, "Shape of the pieces: 0 swells softly, 1 is hard on and off";
        next = 0.0 in -1.0, 1.0, "How much of its sound also goes into the next echo. Below 0 is upside down";
        width = 1.0 in 0.0, 2.0, "Its width. 0 is mono, 1 as it is, 2 twice as wide";
        pan = 0.0 in -1.0, 1.0, "From left, -1, to right, 1";
        level = -9.0 in -60.0, 12.0, "Volume of this echo, in dB. -60 is off, for one that only feeds the next";
    }
);
settings!(
    /// A room that is worked out.
    #[derive(Copy)]
    Room {
        on: bool = true, "Switches the room on or off";
        kind: RoomKind = RoomKind::Hall, "Room: walls close by. Hall: big and even. Plate: a metal sheet, dense at once, for voices and snares. Spring: the twang of a guitar amplifier. Bloom: swells up slowly behind the sound";
        character: Character = Character::Clean, "Clean: exact. Warm: loud parts are rounded off, as in old echo chambers. Vintage: the grain and dull top of the first digital rooms. Aggressive: driven hard, so the tail stays dense and close";
        sync: bool = false, "Time the gap before the room by 'pre_steps' instead of 'predelay'";
        ---
        predelay = 0.02 in 0.0, 1.0, "Seconds before the room answers. More keeps the sound itself in front";
        pre_steps = 1.0 in 0.0, 16.0, "The same in steps of the song, with sync. At most 2 seconds";
        size = 22.0 in 2.0, 60.0 log, "Length of the room in metres. Small ones sound boxy, large ones wide";
        decay = 2.0 in 0.1, 60.0 log, "Seconds until the room has faded by 60 dB, for the middle of the sound";
        bass = 1.0 in 0.1, 4.0 log, "How long the bass rings against the middle: 2 is twice as long, 0.5 half";
        crossover = 250.0 in 40.0, 2000.0 log, "Below this frequency in Hz counts as bass";
        damp = 6000.0 in 500.0, 20000.0 log, "At this frequency in Hz the room fades twice as fast as in the middle, and faster still above, as with curtains and people. 20000 is off";
        diffusion = 0.8 in 0.0, 1.0, "How quickly single reflections blur into an even tail. Low values rattle";
        early = -6.0 in -60.0, 12.0, "Volume of the first reflections from the walls, in dB. They tell how big and near the room is. -60 is off";
        late = 0.0 in -60.0, 12.0, "Volume of the tail, in dB. -60 is off";
        wow = 0.3 in 0.0, 4.0, "Movement in the tail in milliseconds, against a metallic ring. High values waver in pitch";
        wow_rate = 0.4 in 0.02, 6.0 log, "Speed of that in Hz";
        width = 1.0 in 0.0, 2.0, "Width of the room. 0 is mono, 1 as it is, 2 twice as wide";
        low_cut = 20.0 in 20.0, 2000.0 log, "Keeps what is below this frequency in Hz out of the room. 20 is off";
        high_cut = 20000.0 in 500.0, 20000.0 log, "Keeps what is above this frequency in Hz out of the room. 20000 is off";
        shimmer = 0.0 in 0.0, 0.95, "Sends the tail back in at another pitch, so chords of it build up above or below the sound";
        shimmer_pitch = 12.0 in -24.0, 24.0, "That pitch in semitones. 12 is an octave up";
        gate = 0.0 in 0.0, 2.0, "Cuts the room off this many seconds after the last loud hit, the sound of 1980s drums. 0 is off";
        echoes = 0.7 in 0.0, 1.0, "How much of the echoes also goes into the room";
        level = -12.0 in -60.0, 12.0, "Volume of the room in dB. At 0 it is about as loud as the sound itself. -60 is off";
    }
);
settings!(
    /// A space from a file, as it plays.
    #[derive(Copy)]
    Space {
        on: bool = false, "Switches the space on or off";
        sync: bool = false, "Time the gap before it by 'pre_steps' instead of 'predelay'";
        ---
        predelay = 0.0 in 0.0, 1.0, "Seconds before the space answers";
        pre_steps = 1.0 in 0.0, 16.0, "The same in steps of the song, with sync. At most 2 seconds";
        in_width = 1.0 in 0.0, 2.0, "Width of what goes in. 0 is mono";
        width = 1.0 in 0.0, 2.0, "Width of what comes out. 0 is mono, 2 twice as wide";
        low_cut = 20.0 in 20.0, 2000.0 log, "Takes what is below this frequency in Hz out of it. 20 is off";
        high_cut = 20000.0 in 500.0, 20000.0 log, "Takes what is above this frequency in Hz out of it. 20000 is off";
        echoes = 0.7 in 0.0, 1.0, "How much of the echoes also goes into the space";
        room = 0.0 in 0.0, 1.0, "How much of the room also goes into the space";
        level = -12.0 in -60.0, 12.0, "Volume of the space in dB. -60 is off";
    }
);
settings!(
    /// How the space is made from the file. This happens before the song plays, so it cannot move.
    #[derive(Copy)]
    Make {
        source: Source = Source::Swell, "File: a recording of a real space, or any other sound, whose tone and tail the sound takes on; name it in space.file. Swell: rises, then stops. Burst: dense, then cut off. Tube: a metal pipe. Box: a small speaker box. Dust: scattered specks";
        reverse: bool = false, "Plays it backwards, so that it swells up to each hit";
        even: bool = true, "Makes every file equally loud";
        ---
        start = 0.0 in 0.0, 1.0, "Where in the file it begins, as a part of its length";
        end = 1.0 in 0.0, 1.0, "Where it ends";
        stretch = 1.0 in 0.25, 4.0 log, "Longer and deeper above 1, shorter and brighter below";
        length = 1.2 in 0.02, 8.0 log, "Length in seconds of the ones that are not from a file";
        fall = 0.0 in 0.0, 60.0, "Fades it by this many dB more until its end";
        blur = 0.0 in 0.0, 3.0, "Puts the space inside itself this many times, which makes it longer, softer and duller. Whole numbers";
        tone_mix = 1.0 in -1.0, 1.0, "Strength of space.tone, its drawn tone. Below 0 turns it upside down";
    }
);

/// Every number that can be turned, linked and automated. Small enough to copy while the sound runs.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EchoSound {
    pub whole: Whole,
    pub echo: [Echo; ECHOES],
    pub room: Room,
    pub space: Space,
}
impl Default for EchoSound {
    fn default() -> Self {
        let steps = [3.0, 4.0, 6.0, 8.0, 2.0, 1.0, 5.0, 12.0];
        EchoSound {
            whole: Whole::default(),
            echo: std::array::from_fn(|i| Echo { on: i == 0, steps: steps[i], ..Echo::default() }),
            room: Room::default(),
            space: Space::default(),
        }
    }
}
impl EchoSound {
    /// Runs on the audio thread, so it must not allocate.
    pub fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        match name.split_once('.') {
            None => self.whole.knob(name),
            Some(("room", k)) => self.room.knob(k),
            Some(("space", k)) => self.space.knob(k),
            Some((head, k)) => match numbered(head)? {
                ("echo", i) => self.echo.get_mut(i)?.knob(k),
                _ => None,
            },
        }
    }
}

/// The space, ready for the audio thread. Not a setting: it follows from them.
#[derive(Clone, Default)]
pub struct Made(pub Option<Arc<crate::dsp::space::Impulse>>);
impl PartialEq for Made {
    fn eq(&self, _: &Made) -> bool {
        true
    }
}
impl std::fmt::Debug for Made {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "made" } else { "not made" })
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EchoRoom {
    pub sound: EchoSound,
    pub make: Make,
    /// The sound file of the space.
    pub file: String,
    /// Drawn over the length of the space: how loud, where between left and right, and how wide.
    pub volume: Option<Drawn>,
    pub pan: Option<Drawn>,
    pub width: Option<Drawn>,
    /// The drawn tone of the space, in dB for each third of an octave. Empty is flat.
    pub tone: Vec<f32>,
    pub motion: Moves,
    #[serde(skip)]
    pub made: Made,
}

/// Whether links can turn this knob.
pub fn linkable(name: &str) -> bool {
    EchoSound::default().knob(name).is_some()
}

impl EchoRoom {
    /// Works out the space if it is in use. Takes a moment, so never on the audio thread.
    pub fn ready(&mut self, rate: f32) {
        self.made.0 = if self.sound.space.on { crate::dsp::space::made(self, rate).ok() } else { None };
    }
}

impl Large for EchoRoom {
    const KIND: FxKind = FxKind::EchoRoom;
    // The file sets the source, so it comes before a source that is named.
    const EARLY: &[&str] = &["character", "space.file"];
    fn of(e: &Effect) -> Option<&Self> {
        if let Effect::EchoRoom(x) = e { Some(x) } else { None }
    }
    fn whole(&self) -> Effect {
        Effect::EchoRoom(Box::new(self.clone()))
    }
    fn motion(&mut self) -> &mut Moves {
        &mut self.motion
    }
    fn set_character(&mut self, c: Character) {
        self.sound.echo.iter_mut().for_each(|e| e.character = c);
        self.sound.room.character = c;
    }
    fn character(&self) -> Option<Character> {
        let c = self.sound.room.character;
        self.sound.echo.iter().all(|e| e.character == c).then_some(c)
    }
    fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        let drawn = |to: &mut Option<Drawn>| {
            if v.is_null() {
                *to = None;
                return Ok(());
            }
            let t = v.as_str().ok_or_else(|| format!("'{name}' is a pattern as text, or null for none"))?;
            *to = Some(crate::effects::pattern(t).cloned().map_or_else(|| Drawn::read(t), Ok)?);
            Ok(())
        };
        match name.split_once('.') {
            None if name == "character" => {
                Some(serde_json::from_value(v.clone()).map(|c| self.set_character(c)).map_err(|e| format!("'character' is not valid: {e}")))
            }
            None if name != "links" => put_field(&mut self.sound.whole, name, v),
            Some(("room", k)) => put_field(&mut self.sound.room, k, v),
            Some(("space", k)) => Some(match k {
                "file" => match v.as_str() {
                    // Read at once, so that a wrong name is noticed here and not as silence.
                    Some(f) if !f.is_empty() => crate::files::load_audio(std::path::Path::new(f)).map(|_| {
                        self.file = f.into();
                        self.make.source = Source::File;
                    }),
                    Some(_) => {
                        self.file.clear();
                        Ok(())
                    }
                    None => Err("'space.file' is the full path of a sound file".into()),
                },
                "volume" => drawn(&mut self.volume),
                "pan" => drawn(&mut self.pan),
                "width_curve" => drawn(&mut self.width),
                "tone" => read_curve(v, -24.0, 24.0).map(|t| self.tone = if t == [0.0; POINTS] { vec![] } else { t.to_vec() }),
                _ => match self.make.knob(k).map(|(_, r)| r) {
                    Some(r) if v.as_f64().is_some_and(|n| !(r.lo as f64 - 1e-6..=r.hi as f64 + 1e-6).contains(&n)) => {
                        Err(format!("'{name}' must be from {} to {}", round(r.lo), round(r.hi)))
                    }
                    _ => return put_field(&mut self.make, k, v).or_else(|| put_field(&mut self.sound.space, k, v)),
                },
            }),
            Some((head, k)) if head.starts_with("echo") => match numbered(head)? {
                ("echo", i) => put_field(self.sound.echo.get_mut(i)?, k, v),
                _ => None,
            },
            _ => self.motion.put(name, v, linkable, |t| crate::effects::pattern(t).cloned()),
        }
    }
}

impl Settings for EchoRoom {
    fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        if Moves::owns(name) { self.motion.knob(name) } else { self.sound.knob(name) }
    }
    fn tame(&mut self) {
        let s = &mut self.sound;
        s.whole.tame();
        s.echo.iter_mut().for_each(Settings::tame);
        s.room.tame();
        s.space.tame();
        self.make.tame();
        if self.tone.len() != POINTS {
            self.tone.clear();
        }
        self.tone.iter_mut().for_each(|v| tame(v, -24.0, 24.0));
        [&mut self.volume, &mut self.pan, &mut self.width].into_iter().flatten().for_each(Drawn::tame);
        self.motion.tame(linkable);
    }
    fn has(name: &str) -> bool {
        let Some((head, _)) = name.split_once('.') else { return false };
        head == "room" || head == "space" || (head.len() == 5 && matches!(numbered(head), Some(("echo", i)) if i < ECHOES))
    }
    fn differs(&self) -> Value {
        let base = EchoSound::default();
        let (s, mut m) = (&self.sound, Map::new());
        for (k, v) in changed(&s.whole, &base.whole).as_object().into_iter().flatten() {
            m.insert(k.clone(), v.clone());
        }
        for i in 0..ECHOES {
            put_changed(&mut m, &format!("echo{}", i + 1), &s.echo[i], &base.echo[i]);
        }
        put_changed(&mut m, "room", &s.room, &base.room);
        put_changed(&mut m, "space", &s.space, &base.space);
        if !self.file.is_empty() {
            m.insert("space.file".into(), json!(self.file));
        }
        put_changed(&mut m, "space", &self.make, &Make::default());
        for (k, d) in [("volume", &self.volume), ("pan", &self.pan), ("width_curve", &self.width)] {
            if let Some(d) = d {
                m.insert(format!("space.{k}"), json!(d.text()));
            }
        }
        if !self.tone.is_empty() {
            m.insert("space.tone".into(), json!(self.tone));
        }
        m.append(&mut self.motion.changed());
        short(Value::Object(m))
    }
    fn turn(&mut self, patch: &Map<String, Value>) -> Option<Result<(), String>> {
        Some(crate::effects::turn(self, patch))
    }
    fn describe() -> Value {
        let mut m = Whole::describe().as_object().cloned().unwrap_or_default();
        let mut part = |k: &str, about: String, settings: Value| m.insert(k.into(), json!({"about": about, "settings": settings}));
        part("echo1", format!("Echo 1 of {ECHOES}. Write echo1.steps and so on, up to echo{ECHOES}. At first only the first is on"), Echo::describe());
        part("room", "A room that is worked out. Write room.decay and so on. It is on at first".into(), Room::describe());
        let mut both = Space::describe().as_object().cloned().unwrap_or_default();
        both.extend(Make::describe().as_object().cloned().unwrap_or_default());
        part("space", "A space made from a sound file, or one of a few that are made here. Write space.level and so on. The settings from 'source' on shape it before it plays, so links and automation cannot turn them".into(), Value::Object(both));
        let mut more = |k: &str, about: String| m.insert(k.into(), json!({"about": about}));
        more("character", "Sets the character of every echo and of the room together: Clean, Warm, Vintage or Aggressive".into());
        more("space.file", "Full path of a sound file to take the space from, at most 10 seconds of it: a recording of a clap in a real room, or anything else. Sets space.source to File".into());
        more("space.volume", "How loud the space is over its length, drawn as text like pattern.1 or the name of a ready-made pattern, on top of what it has. null for none".into());
        more("space.pan", "The same for left, 0, to right, 1. 0.5 is the middle".into());
        more("space.width_curve", "The same for its width: 0 is mono, 0.5 as it is, 1 twice as wide".into());
        more("space.tone", format!("Drawn tone of the space: a volume in dB, -24 to 24, for each third of an octave from 20 Hz to 20 kHz, as a list of {POINTS} numbers, or as some frequencies in Hz with a number each, such as {{\"100\": 2, \"1000\": -3}}"));
        m.append(&mut Moves::describe());
        crate::effects::describe_ready(&mut m, FxKind::EchoRoom);
        Value::Object(m)
    }
}
