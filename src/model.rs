//! The song document. Plain data: no audio state, no UI state.

use crate::auto::Target;
pub use crate::bass::Bass;
pub use crate::drums::Drums;
pub use crate::sounds::*;
pub use crate::strings_keys::StringsKeys;
pub use crate::super_sampler::SuperSampler;
pub use crate::super_synth::SuperSynth;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::Arc;

pub const PPQ: u32 = 96;
pub const STEP: u32 = PPQ / 4;
/// A bar of 4/4. What a bar of the open song is comes from its `Meter`.
pub const BAR: u32 = PPQ * 4;
pub const INSERTS: usize = 33; // 0 is the master
pub const LANES: usize = 24;
pub const STEP_KEY: u8 = 60;
pub const MAX_CHANNELS: usize = 128;
pub const FORMAT_VERSION: u32 = 15;
pub const MAX_TICK: u32 = BAR * 2000;

/// The time signature: how many notes of which length make a bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Meter {
    beats: u32,
    unit: u32,
}
impl Default for Meter {
    fn default() -> Self {
        Meter { beats: 4, unit: 4 }
    }
}
impl Meter {
    /// The ones to pick from a list. Any other can be typed or asked for.
    pub const USUAL: [(u32, u32); 10] =
        [(4, 4), (3, 4), (6, 8), (2, 4), (5, 4), (7, 4), (5, 8), (7, 8), (9, 8), (12, 8)];
    pub fn new(beats: u32, unit: u32) -> Option<Meter> {
        // A pattern has room for 256 steps, so this leaves four bars of the longest.
        let fits = (1..=32).contains(&beats) && [2, 4, 8, 16].contains(&unit) && beats * 16 / unit <= 64;
        fits.then_some(Meter { beats, unit })
    }
    pub fn beats(self) -> u32 {
        self.beats
    }
    pub fn unit(self) -> u32 {
        self.unit
    }
    /// Ticks in a bar.
    pub fn bar(self) -> u32 {
        self.beats * self.count()
    }
    pub fn steps(self) -> u32 {
        self.bar() / STEP
    }
    /// Ticks in one of the notes that are counted.
    pub fn count(self) -> u32 {
        BAR / self.unit
    }
    /// Ticks in what is felt as a beat. 6/8 is counted in eighths but felt as two groups of three.
    pub fn beat(self) -> u32 {
        if self.unit >= 8 && self.beats > 3 && self.beats.is_multiple_of(3) { self.count() * 3 } else { self.count() }
    }
    /// How many steps a pattern needs so that it holds `ticks` and ends on a bar line, as far as it can grow.
    pub fn whole(self, ticks: u32) -> u32 {
        (ticks.div_ceil(self.bar()).max(1) * self.steps()).min(PATTERN_STEPS)
    }
}
impl std::fmt::Display for Meter {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}/{}", self.beats, self.unit)
    }
}
impl From<Meter> for String {
    fn from(m: Meter) -> String {
        m.to_string()
    }
}
impl TryFrom<String> for Meter {
    type Error = String;
    fn try_from(s: String) -> Result<Meter, String> {
        let parts = s.split_once('/').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
        parts.and_then(|(a, b)| Meter::new(a, b)).ok_or_else(|| {
            format!("'{s}' is not a time signature such as 3/4 or 7/8. The second number is 2, 4, 8 or 16, and a bar has 64 steps at most.")
        })
    }
}

/// The longest pattern.
pub const PATTERN_STEPS: u32 = 256;

/// A plugin's own settings, as the plugin wrote them. Shared, so copies of a project stay cheap.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Blob(pub Arc<Vec<u8>>);
impl Serialize for Blob {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use base64::Engine;
        s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(&*self.0))
    }
}
impl<'de> Deserialize<'de> for Blob {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use base64::Engine;
        let text = String::deserialize(d)?;
        let bytes = base64::engine::general_purpose::STANDARD.decode(text).map_err(serde::de::Error::custom)?;
        Ok(Blob(Arc::new(bytes)))
    }
}

/// One loaded copy of a VST3 plugin.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct PluginRef {
    /// Tells copies apart. Unique within a project.
    pub id: u64,
    pub name: String,
    pub path: String,
    pub class_id: String,
    #[serde(default)]
    pub state: Blob,
    /// Counts changes an assistant made, so that undo knows when to load older settings.
    #[serde(skip)]
    pub edits: u32,
}
pub fn new_id() -> u64 {
    getrandom::u64().unwrap_or_else(|_| {
        use std::hash::{BuildHasher, Hasher};
        std::hash::RandomState::new().build_hasher().finish()
    })
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct PluginSlot {
    pub plugin: PluginRef,
    pub on: bool,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Instrument {
    Synth(Synth),
    Bass(Box<Bass>),
    SuperSynth(Box<SuperSynth>),
    StringsKeys(Box<StringsKeys>),
    SuperSampler(Box<SuperSampler>),
    Drums(Box<Drums>),
    Fm(Fm),
    Pluck(Pluck),
    Drum(Drum),
    Struck(Struck),
    Held(Held),
    Organ(Organ),
    Sampler(Sampler),
    Plugin(PluginRef),
}

impl Instrument {
    pub fn is_drums(&self) -> bool {
        matches!(self, Instrument::Drums(_))
    }
    /// Goes through the effects that an instrument has inside it, if any.
    pub fn chains(&mut self, mut f: impl FnMut(&mut Vec<Slot>)) {
        match self {
            Instrument::Bass(b) => f(&mut b.fx),
            Instrument::Drums(d) => f(&mut d.fx),
            Instrument::StringsKeys(s) => f(&mut s.fx),
            Instrument::SuperSynth(s) => s.chains(f),
            Instrument::SuperSampler(s) => f(&mut s.fx),
            _ => {}
        }
    }
    /// Plays its notes itself, with effects and pages of its own.
    pub fn is_large(&self) -> bool {
        matches!(self, Instrument::Bass(_) | Instrument::SuperSynth(_) | Instrument::Drums(_) | Instrument::StringsKeys(_) | Instrument::SuperSampler(_))
    }
    /// The sound file of every sample of every pad, `LAYERS` for each pad, empty where there is none.
    pub fn pad_files(&self) -> impl Iterator<Item = &str> {
        let pads = if let Instrument::Drums(d) = self { &d.pads[..] } else { &[] };
        pads.iter().flat_map(|p| (0..crate::drums::LAYERS).map(|i| p.layers.get(i).map_or("", |l| &l.path)))
    }
    pub fn is_sampler(&self) -> bool {
        matches!(self, Instrument::Sampler(_))
    }
    /// The keys on which a measured instrument sounds like the real one. None for the rest, and for drums.
    pub fn range(&self) -> Option<(u8, u8)> {
        let (r, tune) = match self {
            Instrument::Struck(s) => (s.body.range()?, s.tune),
            Instrument::Held(s) => (s.body.range(), s.tune),
            Instrument::StringsKeys(s) => return s.range(),
            _ => return None,
        };
        let at = |k: u8| (k as f32 - tune).round().clamp(0.0, 127.0) as u8;
        Some((at(r.0), at(r.1)))
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Channel {
    pub name: String,
    pub color: [u8; 3],
    pub instrument: Instrument,
    /// The ready-made sound it started from.
    #[serde(default)]
    pub sound: String,
    pub volume: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub insert: usize,
    /// Semitones added to every note.
    #[serde(default)]
    pub pitch: f32,
    /// One note at a time: a new note cuts the last one off.
    #[serde(default)]
    pub mono: bool,
    /// Seconds to slide from the last note, for a channel that is mono.
    #[serde(default)]
    pub glide: f32,
    /// Channels with the same number cut each other off, such as open and closed hats. 0 is none.
    #[serde(default)]
    pub cut: u8,
    /// How much of the song's swing this channel follows.
    #[serde(default = "one")]
    pub swing: f32,
}
fn one() -> f32 {
    1.0
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Note {
    pub start: u32,
    pub len: u32,
    pub key: u8,
    pub vel: f32,
    /// Makes no sound of its own: it bends the notes already sounding to its key, over its length.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slide: bool,
    /// How this note differs from the others of its channel.
    #[serde(default, skip_serializing_if = "Feel::is_plain")]
    pub feel: Feel,
}
impl Note {
    pub fn new(start: u32, len: u32, key: u8, vel: f32) -> Note {
        Note { start, len, key, vel, slide: false, feel: Feel::default() }
    }
}

/// What one note can have for itself.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Feel {
    /// From -1, left, to 1, right.
    pub pan: f32,
    /// Cents above or below the key.
    pub fine: f32,
    /// Below 0 it is darker, above 0 thinner.
    pub filter: f32,
    /// Multiplies the fade-out after the note.
    pub release: f32,
    /// Bass, Synth and StringsKeys only: how many steps it takes to sweep up, or below 0 down. 0 is no sweep.
    #[serde(skip_serializing_if = "is_still")]
    pub sweep: f32,
    /// Bass, Synth and StringsKeys only: how many semitones it bends away from its key by its end.
    #[serde(skip_serializing_if = "is_still")]
    pub bend: f32,
}
fn is_still(v: &f32) -> bool {
    *v == 0.0
}
impl Default for Feel {
    fn default() -> Self {
        Feel { pan: 0.0, fine: 0.0, filter: 0.0, release: 1.0, sweep: 0.0, bend: 0.0 }
    }
}
impl Feel {
    pub const PAN: Range = Range { lo: -1.0, hi: 1.0, log: false };
    pub const FINE: Range = Range { lo: -100.0, hi: 100.0, log: false };
    pub const FILTER: Range = Range { lo: -1.0, hi: 1.0, log: false };
    pub const RELEASE: Range = Range { lo: 0.1, hi: 10.0, log: true };
    pub const SWEEP: Range = Range { lo: -16.0, hi: 16.0, log: false };
    pub const BEND: Range = Range { lo: -12.0, hi: 12.0, log: false };
    pub fn is_plain(&self) -> bool {
        *self == Feel::default()
    }
    fn tame(&mut self) {
        for (v, r) in [
            (&mut self.pan, Self::PAN),
            (&mut self.fine, Self::FINE),
            (&mut self.filter, Self::FILTER),
            (&mut self.release, Self::RELEASE),
            (&mut self.sweep, Self::SWEEP),
            (&mut self.bend, Self::BEND),
        ] {
            crate::sounds::tame(v, r.lo, r.hi);
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Pattern {
    pub name: String,
    pub steps: u32,
    /// One note list per channel, in channel order.
    pub notes: Vec<Vec<Note>>,
}
impl Pattern {
    pub fn new(name: String, channels: usize) -> Self {
        Self { name, steps: 16, notes: vec![vec![]; channels] }
    }
    pub fn len(&self) -> u32 {
        self.steps * STEP
    }
}

/// A lane of simple hits is shown as step buttons; anything else as a note preview.
pub fn is_steps(notes: &[Note]) -> bool {
    notes.iter().all(|n| n.key == STEP_KEY && !n.slide && n.start % STEP == 0 && n.len == STEP)
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Clip {
    pub pattern: usize,
    pub lane: usize,
    pub start: u32,
    pub len: u32,
    /// How far into the pattern it begins, after its front was cut off.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offset: u32,
}
impl Clip {
    pub fn new(pattern: usize, lane: usize, start: u32, len: u32) -> Clip {
        Clip { pattern, lane, start, len, offset: 0 }
    }
}
fn is_usual(m: &Meter) -> bool {
    *m == Meter::default()
}
fn is_zero(v: &u32) -> bool {
    *v == 0
}

/// A playlist track. Tracks that are not in the project's list are plain ones.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Lane {
    /// Empty when it is called after what it plays, as with the icon and the color.
    pub name: String,
    pub mute: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// Left out of the track list. It still plays.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// How tall it is drawn, or 0 for the usual size.
    #[serde(skip_serializing_if = "is_zero")]
    pub height: u32,
    /// The channel it was made for, which matters while it has no notes to go by.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<usize>,
}

/// A sound file placed on the playlist.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct AudioClip {
    pub path: String,
    pub name: String,
    pub lane: usize,
    pub start: u32,
    pub len: u32,
    /// Seconds of the file to skip. When it plays backwards, they are counted from its end.
    pub offset: f32,
    pub volume: f32,
    pub insert: usize,
    /// The recording's own tempo, to stretch it to the song's. Zero plays it at its own speed.
    #[serde(default)]
    pub bpm: f32,
    /// Semitones up or down.
    #[serde(default)]
    pub pitch: f32,
    /// The pitch also changes the speed, as on a tape machine. Not for a clip that follows the tempo.
    #[serde(default)]
    pub tape: bool,
    #[serde(default)]
    pub reverse: bool,
    /// Seconds.
    #[serde(default)]
    pub fade_in: f32,
    #[serde(default)]
    pub fade_out: f32,
}
impl AudioClip {
    pub fn new(path: String, name: String, lane: usize, start: u32, len: u32) -> AudioClip {
        AudioClip {
            path,
            name,
            lane,
            start,
            len,
            offset: 0.0,
            volume: 1.0,
            insert: 0,
            bpm: 0.0,
            pitch: 0.0,
            tape: false,
            reverse: false,
            fade_in: 0.0,
            fade_out: 0.0,
        }
    }
    /// How fast the file runs, where only its pitch changes that.
    pub fn speed(&self) -> f64 {
        if self.tape && self.bpm <= 0.0 { 2f64.powf(self.pitch as f64 / 12.0) } else { 1.0 }
    }
    /// Whether its sound has to be worked out ahead, because it cannot simply be read from the file.
    pub fn is_made(&self) -> bool {
        self.bpm > 0.0 || self.pitch != 0.0 && !self.tape
    }
    /// How many seconds into the file, in the direction it plays, the clip is `ticks` after its start.
    pub fn file_secs(&self, ticks: f64, tempo: &crate::auto::Tempo) -> f64 {
        let start = self.start as f64;
        let since = if self.bpm > 0.0 {
            ticks / PPQ as f64 * 60.0 / self.bpm as f64
        } else {
            (tempo.secs(start + ticks) - tempo.secs(start)) * self.speed()
        };
        self.offset as f64 + since
    }
    /// Turns the clip around, so that the part of the file it plays stays the same.
    pub fn turn(&mut self, secs: f64, tempo: &crate::auto::Tempo) {
        self.reverse = !self.reverse;
        self.offset = (secs - self.file_secs(self.len as f64, tempo)).max(0.0) as f32;
    }
    /// Changes something about the clip's speed and makes it as long as it takes to play the same part.
    pub fn keep_part(&mut self, tempo: &crate::auto::Tempo, change: impl FnOnce(&mut Self)) {
        let secs = self.file_secs(self.len as f64, tempo) - self.offset as f64;
        change(self);
        let start = self.start as f64;
        let len = if self.bpm > 0.0 {
            secs * self.bpm as f64 / 60.0 * PPQ as f64
        } else {
            tempo.after(start, secs / self.speed()) - start
        };
        self.len = (len.round() as u32).clamp(STEP, MAX_TICK);
    }
    /// Changes the recording's own tempo and keeps the same part of the file in the clip.
    pub fn fit(&mut self, bpm: f32, tempo: &crate::auto::Tempo) {
        self.keep_part(tempo, |c| c.bpm = bpm);
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Insert {
    pub name: String,
    pub volume: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    /// The built-in effects, in the order they run.
    #[serde(default, deserialize_with = "read_slots")]
    pub fx: Vec<Slot>,
    /// Effect plugins, run in order after the built-in effects.
    #[serde(default)]
    pub plugins: Vec<PluginSlot>,
    /// Where the sound goes: the master, or another insert to group them.
    #[serde(default)]
    pub output: usize,
    /// Copies of the sound for other inserts, such as one shared reverb.
    #[serde(default)]
    pub sends: Vec<Feed>,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Feed {
    pub to: usize,
    pub amount: f32,
}
impl Insert {
    pub fn new(i: usize) -> Insert {
        Insert {
            name: if i == 0 { "Master".into() } else { format!("Insert {i}") },
            volume: 0.8,
            pan: 0.0,
            mute: false,
            solo: false,
            fx: vec![],
            plugins: vec![],
            output: 0,
            sends: vec![],
        }
    }
    /// Puts an effect at the end of the chain, switched on. The caller sees to the limit.
    pub fn add_effect(&mut self, k: FxKind) -> &mut Slot {
        self.put_effect(self.fx.len(), k)
    }
    fn put_effect(&mut self, at: usize, k: FxKind) -> &mut Slot {
        put_slot(&mut self.fx, at, k)
    }
    /// What to call an effect: its kind, with a number if there are several of that kind.
    pub fn slot_name(&self, at: usize) -> String {
        slot_name(&self.fx, at)
    }
    /// The first effect of a kind. If there is none, puts one where it usually belongs, switched off.
    pub fn effect(&mut self, k: FxKind) -> &mut Slot {
        slot_of(&mut self.fx, k)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    pub bpm: f32,
    pub swing: f32,
    #[serde(default, skip_serializing_if = "is_usual")]
    pub meter: Meter,
    pub channels: Vec<Channel>,
    pub patterns: Vec<Pattern>,
    pub clips: Vec<Clip>,
    #[serde(default)]
    pub curves: Vec<crate::auto::Curve>,
    #[serde(default)]
    pub audio: Vec<AudioClip>,
    pub inserts: Vec<Insert>,
    #[serde(default)]
    pub lanes: Vec<Lane>,
    /// From the start of the song, end to end. Empty until someone sets them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<crate::sections::Section>,
    /// Which knob of a MIDI controller turns what.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub midi_links: Vec<crate::controller::Link>,
}

pub const PALETTE: [[u8; 3]; 12] = [
    [228, 124, 106],
    [103, 185, 179],
    [230, 189, 85],
    [125, 170, 229],
    [215, 137, 175],
    [200, 184, 142],
    [208, 98, 112],
    [164, 145, 225],
    [150, 197, 219],
    [190, 142, 110],
    [180, 173, 184],
    [174, 178, 110],
];
/// The same colors as songs up to 0.9 have them.
const DULL_PALETTE: [[u8; 3]; 12] = [
    [201, 105, 92],
    [78, 156, 163],
    [205, 177, 78],
    [108, 143, 203],
    [185, 117, 149],
    [168, 156, 124],
    [184, 80, 90],
    [142, 128, 194],
    [134, 183, 208],
    [156, 114, 86],
    [141, 149, 158],
    [165, 165, 87],
];
/// The colors that channels were given before that, in the order of their replacements.
const OLD_PALETTE: [[u8; 3]; 8] = [
    [240, 138, 75],
    [94, 184, 172],
    [231, 196, 84],
    [122, 162, 247],
    [208, 118, 176],
    [140, 196, 104],
    [222, 98, 98],
    [160, 140, 220],
];

impl Project {
    pub fn empty() -> Self {
        let inserts = (0..INSERTS).map(Insert::new).collect();
        let mut p = Self {
            version: FORMAT_VERSION,
            bpm: 120.0,
            swing: 0.0,
            meter: Meter::default(),
            channels: vec![],
            patterns: vec![Pattern::new("Pattern 1".into(), 0)],
            clips: vec![],
            curves: vec![],
            midi_links: vec![],
            lanes: vec![],
            sections: vec![],
            audio: vec![],
            inserts,
        };
        for &k in &DrumKind::ALL[..4] {
            p.add_channel(&format!("{k:?}"), Instrument::Drum(Drum::new(k)));
        }
        p
    }

    pub fn lane_mute(&self, i: usize) -> bool {
        self.lanes.get(i).is_some_and(|l| l.mute)
    }
    pub fn lane_mut(&mut self, i: usize) -> &mut Lane {
        if self.lanes.len() <= i {
            self.lanes.resize(i + 1, Lane::default());
        }
        &mut self.lanes[i]
    }

    /// Whether anything plays into an insert.
    fn in_use(&self, n: usize) -> bool {
        self.channels.iter().any(|c| c.insert == n)
            || self.audio.iter().any(|c| c.insert == n)
            || self.inserts.iter().any(|i| i.output == n || i.sends.iter().any(|s| s.to == n))
    }

    pub fn add_channel(&mut self, name: &str, instrument: Instrument) -> usize {
        let i = self.channels.len();
        // A clean insert of its own, named after it, for as long as there are any.
        let clean = |n: &usize| self.inserts.get(*n).is_some_and(|x| *x == Insert::new(*n));
        let taken = |n: &usize| self.in_use(*n);
        let insert = match (1..INSERTS).find(|n| clean(n) && !taken(n)) {
            Some(n) => {
                self.inserts[n].name = name.into();
                n
            }
            None => INSERTS - 1,
        };
        self.channels.push(Channel {
            name: name.into(),
            color: PALETTE[i % PALETTE.len()],
            instrument,
            sound: String::new(),
            volume: 0.75,
            pan: 0.0,
            mute: false,
            solo: false,
            insert,
            pitch: 0.0,
            mono: false,
            glide: 0.0,
            cut: 0,
            swing: 1.0,
        });
        for p in &mut self.patterns {
            p.notes.push(vec![]);
        }
        i
    }

    pub fn remove_channel(&mut self, i: usize) {
        let n = self.channels.remove(i).insert;
        // Its insert is free again, unless someone set it up.
        let plain = Insert { name: self.inserts[n].name.clone(), ..Insert::new(n) };
        if n > 0 && !self.in_use(n) && self.inserts[n] == plain {
            self.inserts[n] = Insert::new(n);
        }
        for p in &mut self.patterns {
            p.notes.remove(i);
        }
        for l in &mut self.lanes {
            l.channel = l.channel.filter(|c| *c != i).map(|c| c - (c > i) as usize);
        }
        for c in &mut self.channels {
            if let Instrument::Bass(b) = &mut c.instrument {
                b.dip_from = b.dip_from.filter(|c| *c != i).map(|c| c - (c > i) as usize);
            }
        }
        let moved = |fx: &mut Vec<Slot>| {
            for s in fx {
                if let Effect::Voice(v) = &mut s.effect {
                    v.from = v.from.filter(|c| *c != i).map(|c| c - (c > i) as usize);
                }
            }
        };
        self.inserts.iter_mut().for_each(|x| moved(&mut x.fx));
        self.channels.iter_mut().for_each(|c| c.instrument.chains(moved));
        let stays = |t: &mut Target| match t {
            Target::Channel { channel, .. } if *channel == i => false,
            Target::Channel { channel, .. } => {
                *channel -= (*channel > i) as usize;
                true
            }
            _ => true,
        };
        self.curves.retain_mut(|c| stays(&mut c.target));
        self.midi_links.retain_mut(|l| stays(&mut l.target));
    }

    /// The first channel that plays a kick drum.
    pub fn kick(&self) -> Option<usize> {
        let named = |c: &Channel| c.name.to_lowercase().contains("kick") || c.sound.to_lowercase().contains("kick");
        let made = |c: &Channel| matches!(&c.instrument, Instrument::Drum(d) if d.kind == DrumKind::Kick);
        let pad = |c: &Channel| matches!(&c.instrument, Instrument::Drums(d) if d.has_kick());
        self.channels.iter().position(|c| made(c) || named(c) || pad(c))
    }

    pub fn add_pattern(&mut self) -> usize {
        let n = self.patterns.len();
        let new = Pattern::new(format!("Pattern {}", n + 1), self.channels.len());
        self.patterns.push(Pattern { steps: self.meter.steps(), ..new });
        n
    }

    /// Counts the song in other bars. Every note stays at its time; only the bar lines move. Sections
    /// begin and end at the bar lines nearest to where they did, and empty patterns keep their number of bars.
    pub fn set_meter(&mut self, new: Meter) {
        let old = std::mem::replace(&mut self.meter, new);
        if old == new {
            return;
        }
        let near = |bars: u32| ((bars * old.bar()) as f64 / new.bar() as f64).round() as u32;
        let (mut from, mut at) = (0, 0);
        for s in &mut self.sections {
            from += s.bars;
            s.bars = near(from).saturating_sub(at).max(1);
            at += s.bars;
        }
        self.tame_sections();
        let placed: std::collections::HashSet<usize> = self.clips.iter().map(|c| c.pattern).collect();
        for (i, p) in self.patterns.iter_mut().enumerate() {
            if !placed.contains(&i) && p.notes.iter().all(|n| n.is_empty()) && p.steps.is_multiple_of(old.steps()) {
                p.steps = (p.steps / old.steps() * new.steps()).min(PATTERN_STEPS);
            }
        }
    }

    pub fn remove_pattern(&mut self, i: usize) {
        if self.patterns.len() < 2 {
            return;
        }
        self.patterns.remove(i);
        self.clips.retain(|c| c.pattern != i);
        for c in &mut self.clips {
            if c.pattern > i {
                c.pattern -= 1;
            }
        }
    }

    pub fn plugins(&self) -> impl Iterator<Item = &PluginRef> {
        let ch = self.channels.iter().filter_map(|c| match &c.instrument {
            Instrument::Plugin(p) => Some(p),
            _ => None,
        });
        ch.chain(self.inserts.iter().flat_map(|i| i.plugins.iter().map(|s| &s.plugin)))
    }
    pub fn plugins_mut(&mut self) -> impl Iterator<Item = &mut PluginRef> {
        let ch = self.channels.iter_mut().filter_map(|c| match &mut c.instrument {
            Instrument::Plugin(p) => Some(p),
            _ => None,
        });
        ch.chain(self.inserts.iter_mut().flat_map(|i| i.plugins.iter_mut().map(|s| &mut s.plugin)))
    }

    /// The first lane with nothing in the way, or the last lane if all are busy.
    pub fn free_lane(&self, start: u32, len: u32) -> usize {
        let clips = self.clips.iter().map(|c| (c.lane, c.start, c.len));
        let curves = self.curves.iter().map(|c| (c.lane, c.start, c.len));
        let audio = self.audio.iter().map(|c| (c.lane, c.start, c.len));
        let busy: Vec<_> =
            clips.chain(curves).chain(audio).filter(|c| c.1 < start + len && start < c.1 + c.2).collect();
        (0..LANES).find(|l| busy.iter().all(|c| c.0 != *l)).unwrap_or(LANES - 1)
    }

    pub fn song_len(&self) -> u32 {
        let audio = self.audio.iter().map(|c| c.start + c.len);
        let end = self.clips.iter().map(|c| c.start + c.len).chain(audio).max().unwrap_or(0);
        let bar = self.meter.bar();
        end.div_ceil(bar).max(1) * bar
    }

    /// Makes a project loaded from disk safe to play: every index in range, every number finite.
    pub fn sanitize(&mut self) {
        use crate::sounds::tame as fix;
        let own = self.lanes.iter_mut().filter_map(|l| l.color.as_mut());
        let own = own.chain(self.sections.iter_mut().filter_map(|s| s.color.as_mut()));
        for c in self.channels.iter_mut().map(|c| &mut c.color).chain(own) {
            let old = OLD_PALETTE.iter().position(|o| o == c).or(DULL_PALETTE.iter().position(|o| o == c));
            if let Some(i) = old {
                *c = PALETTE[i];
            }
        }
        fix(&mut self.bpm, 20.0, 400.0);
        fix(&mut self.swing, 0.0, 1.0);
        let base = Project::empty().inserts;
        let have = self.inserts.len().min(INSERTS);
        self.inserts.truncate(INSERTS);
        self.inserts.extend_from_slice(&base[have..]);
        for i in &mut self.inserts {
            fix(&mut i.volume, 0.0, 1.25);
            fix(&mut i.pan, -1.0, 1.0);
            tame_slots(&mut i.fx);
            i.sends.iter_mut().for_each(|s| fix(&mut s.amount, 0.0, 1.25));
        }
        self.fix_routes();
        self.channels.truncate(MAX_CHANNELS);
        for c in &mut self.channels {
            c.insert = c.insert.min(INSERTS - 1);
            fix(&mut c.volume, 0.0, 1.25);
            fix(&mut c.pan, -1.0, 1.0);
            fix(&mut c.pitch, -24.0, 24.0);
            fix(&mut c.glide, 0.0, 2.0);
            fix(&mut c.swing, 0.0, 1.0);
            match &mut c.instrument {
                Instrument::Synth(s) => s.tame(),
                Instrument::Bass(s) => s.tame(),
                Instrument::SuperSynth(s) => s.tame(),
                Instrument::StringsKeys(s) => s.tame(),
                Instrument::SuperSampler(s) => s.tame(),
                Instrument::Drums(s) => s.tame(),
                Instrument::Fm(s) => s.tame(),
                Instrument::Pluck(s) => s.tame(),
                Instrument::Drum(s) => s.tame(),
                Instrument::Struck(s) => s.tame(),
                Instrument::Held(s) => s.tame(),
                Instrument::Organ(s) => s.tame(),
                Instrument::Sampler(s) => s.tidy(),
                Instrument::Plugin(_) => {}
            }
        }
        let mut seen = std::collections::HashSet::new();
        for p in self.plugins_mut() {
            while !seen.insert(p.id) {
                p.id = new_id();
            }
        }
        if self.patterns.is_empty() {
            self.add_pattern();
        }
        for p in &mut self.patterns {
            p.steps = p.steps.clamp(1, PATTERN_STEPS);
            p.notes.resize(self.channels.len(), vec![]);
            for n in p.notes.iter_mut().flatten() {
                n.start = n.start.min(MAX_TICK);
                n.len = n.len.clamp(1, MAX_TICK);
                n.key = n.key.min(127);
                fix(&mut n.vel, 0.0, 1.0);
                n.feel.tame();
            }
        }
        let np = self.patterns.len();
        self.clips.retain(|c| c.pattern < np && c.lane < LANES && c.start <= MAX_TICK);
        for c in &mut self.clips {
            c.len = c.len.clamp(STEP, MAX_TICK);
            c.offset %= self.patterns[c.pattern].len();
        }
        self.lanes.truncate(LANES);
        let channels = self.channels.len();
        for l in &mut self.lanes {
            l.channel = l.channel.filter(|c| *c < channels);
            l.height = l.height.min(400);
        }
        self.tame_sections();
        self.audio.retain(|c| c.lane < LANES && c.start <= MAX_TICK);
        for c in &mut self.audio {
            c.len = c.len.clamp(STEP, MAX_TICK);
            c.insert = c.insert.min(INSERTS - 1);
            fix(&mut c.offset, 0.0, 36000.0);
            fix(&mut c.volume, 0.0, 1.25);
            if c.bpm != 0.0 {
                fix(&mut c.bpm, 20.0, 400.0);
            }
            fix(&mut c.pitch, -24.0, 24.0);
            fix(&mut c.fade_in, 0.0, 600.0);
            fix(&mut c.fade_out, 0.0, 600.0);
        }
        let mut curves = std::mem::take(&mut self.curves);
        let mut links = std::mem::take(&mut self.midi_links);
        for c in &mut curves {
            // Older songs name only the setting, because every effect was there once.
            if let Target::Insert { insert, setting } = &mut c.target
                && let Some(k) = effect_with(setting)
                && let Some(i) = self.inserts.get_mut(*insert)
            {
                *setting = format!("fx{}.{setting}", i.effect(k).id);
            }
        }
        let mut real = |t: &Target| match t {
            Target::Plugin { id, .. } => self.plugins().any(|p| p.id == *id),
            t => crate::auto::setting(self, t).is_some(),
        };
        curves.retain_mut(|c| real(&c.target) && c.sanitize());
        links.retain(|l| {
            l.channel < 16 && l.control < crate::controller::CONTROLS && l.control != crate::controller::PEDAL && real(&l.target)
        });
        (self.curves, self.midi_links) = (curves, links);
    }

    /// Sound may not go round in circles, so takes out any connection that would close a loop.
    fn fix_routes(&mut self) {
        let mut next: Vec<Vec<usize>> = vec![vec![]; INSERTS];
        fn reaches(next: &[Vec<usize>], from: usize, to: usize) -> bool {
            from == to || next[from].iter().any(|n| reaches(next, *n, to))
        }
        for i in 1..INSERTS {
            let ins = &mut self.inserts[i];
            if ins.output >= INSERTS || reaches(&next, ins.output, i) {
                ins.output = 0;
            }
            next[i].push(ins.output);
            let out = ins.output;
            ins.sends.retain(|s| {
                let fine = s.to < INSERTS && s.to != out && !next[i].contains(&s.to) && !reaches(&next, s.to, i);
                if fine {
                    next[i].push(s.to);
                }
                fine
            });
        }
        self.inserts[0].output = 0;
        self.inserts[0].sends.clear();
    }

    pub fn demo() -> Self {
        let mut p = Project::empty();
        p.bpm = 112.0;
        p.swing = 0.12;
        let bass = p.add_channel(
            "Bass",
            Instrument::Synth(Synth {
                wave_b: Wave::Square,
                semi_b: -12.0,
                detune: 4.0,
                cutoff: 320.0,
                resonance: 0.35,
                env_amount: 2.4,
                env_decay: 0.18,
                sustain: 0.5,
                ..Synth::default()
            }),
        );
        let keys = p.add_channel(
            "Chords",
            Instrument::Synth(Synth {
                detune: 14.0,
                attack: 0.03,
                decay: 0.6,
                release: 0.5,
                cutoff: 1500.0,
                env_amount: 0.8,
                ..Synth::default()
            }),
        );
        let lead = p.add_channel(
            "Pluck",
            Instrument::Synth(Synth {
                wave_a: Wave::Triangle,
                wave_b: Wave::Square,
                mix: 0.3,
                semi_b: 12.0,
                decay: 0.2,
                sustain: 0.0,
                release: 0.2,
                cutoff: 3000.0,
                ..Synth::default()
            }),
        );
        p.channels[keys].volume = 0.42;
        p.channels[lead].volume = 0.5;
        p.channels[3].volume = 0.45;
        for (ch, name) in ["Kick", "Snare", "Clap", "Hat", "Bass", "Chords", "Pluck"].iter().enumerate() {
            p.inserts[ch + 1].name = name.to_string();
        }
        p.inserts[keys + 1].add_effect(FxKind::Reverb);
        p.inserts[lead + 1].add_effect(FxKind::Delay);
        p.inserts[lead + 1].add_effect(FxKind::Reverb);

        p.patterns[0].name = "Beat".into();
        for (ch, steps) in [(0, vec![0, 6, 8, 14]), (2, vec![4, 12]), (3, vec![0, 2, 4, 6, 8, 10, 12, 14, 15])] {
            for s in steps {
                let vel = if ch == 3 && s % 4 == 0 { 0.55 } else { 0.8 };
                p.patterns[0].notes[ch].push(Note::new(s * STEP, STEP, STEP_KEY, vel));
            }
        }
        let m = p.add_pattern();
        p.patterns[m].name = "Bass and chords".into();
        p.patterns[m].steps = 64;
        let l = p.add_pattern();
        p.patterns[l].name = "Melody".into();
        p.patterns[l].steps = 64;
        let bars: [(u8, [u8; 3]); 4] = [(33, [57, 60, 64]), (29, [57, 60, 65]), (36, [55, 60, 64]), (31, [55, 59, 62])];
        for (i, (root, chord)) in bars.into_iter().enumerate() {
            let at = i as u32 * BAR;
            for (s, up) in [(0, 0), (3, 0), (6, 12), (8, 0), (11, 0), (14, 7)] {
                p.patterns[m].notes[bass].push(Note::new(at + s * STEP, STEP * 2, root + up, 0.8));
            }
            for key in chord {
                p.patterns[m].notes[keys].push(Note::new(at, BAR - STEP * 2, key, 0.7));
            }
            for (j, s) in [0u32, 3, 6, 10, 12].into_iter().enumerate() {
                let key = chord[[2, 1, 2, 0, 1][j]] + 12;
                p.patterns[l].notes[lead].push(Note::new(at + s * STEP, STEP * 2, key, 0.75));
            }
        }
        for bar in 0..12 {
            p.clips.push(Clip::new(0, 0, bar * BAR, BAR));
        }
        p.clips.push(Clip::new(m, 1, 4 * BAR, 4 * BAR));
        p.clips.push(Clip::new(m, 1, 8 * BAR, 4 * BAR));
        p.clips.push(Clip::new(l, 2, 8 * BAR, 4 * BAR));
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_follow_the_time_signature() {
        let m = |s: &str| Meter::try_from(s.to_string());
        for (s, bar, beat) in [("4/4", 16, 4), ("3/4", 12, 4), ("6/8", 12, 6), ("7/8", 14, 2), ("12/8", 24, 6), ("2/2", 16, 8), ("5/16", 5, 1)] {
            let x = m(s).unwrap();
            assert_eq!((x.steps(), x.beat() / STEP, x.to_string().as_str()), (bar, beat, s));
        }
        assert_eq!(m(" 7 / 8 ").unwrap(), m("7/8").unwrap());
        for bad in ["", "3", "0/4", "3/0", "3/5", "-3/4", "33/16", "32/4", "3/4/4", "99999999999/4"] {
            assert!(m(bad).is_err(), "{bad}");
        }
        assert!(Meter::USUAL.iter().all(|m| Meter::new(m.0, m.1).is_some()));
    }

    #[test]
    fn older_songs_are_in_four_four_and_stay_as_they_were_written() {
        let p = Project::demo();
        let text = serde_json::to_string(&p).unwrap();
        assert!(!text.contains("meter"));
        assert_eq!(serde_json::from_str::<Project>(&text).unwrap().meter, Meter::default());
        let mut p = p;
        p.set_meter(Meter::new(7, 8).unwrap());
        let text = serde_json::to_string(&p).unwrap();
        assert!(text.contains(r#""meter":"7/8""#));
        assert_eq!(serde_json::from_str::<Project>(&text).unwrap(), p);
        assert!(serde_json::from_str::<Project>(&text.replace("7/8", "7/0")).is_err());
    }

    #[test]
    fn a_new_time_signature_moves_bar_lines_and_no_notes() {
        let mut p = Project::demo();
        let empty = p.add_pattern();
        p.patterns[empty].steps = 32;
        let named = |n: &str, b| crate::sections::Section::new(n, b);
        p.sections = vec![named("A", 4), named("B", 4), named("C", 4)];
        let was = p.clone();
        p.set_meter(Meter::new(3, 4).unwrap());
        assert_eq!((&p.clips, &p.patterns[..empty]), (&was.clips, &was.patterns[..empty]));
        // Two bars of 16 steps become two of 12.
        assert_eq!(p.patterns[empty].steps, 24);
        // 12 bars of 4 beats are 16 bars of 3, and the sections still begin near beats 16 and 32.
        assert_eq!((p.song_len(), p.sections.iter().map(|s| s.bars).collect::<Vec<_>>()), (was.song_len(), vec![5, 6, 5]));
        let n = p.add_pattern();
        assert_eq!(p.patterns[n].steps, 12);
        p.set_meter(Meter::default());
        assert_eq!(p.sections, was.sections);
        // A song ends at the end of a bar.
        p.set_meter(Meter::new(7, 8).unwrap());
        assert_eq!(p.song_len() % (14 * STEP), 0);
        assert!(p.song_len() >= was.song_len());
    }

    #[test]
    fn colors_of_older_songs_become_the_new_ones() {
        let mut p = Project::demo();
        p.channels[0].color = OLD_PALETTE[2];
        p.channels[1].color = DULL_PALETTE[7];
        p.channels[2].color = [1, 2, 3];
        p.lane_mut(0).color = Some(DULL_PALETTE[4]);
        p.sections = vec![crate::sections::Section::new("Intro", 4)];
        p.sections[0].color = Some(DULL_PALETTE[11]);
        for _ in 0..2 {
            p.sanitize();
            assert_eq!([0, 1, 2].map(|i| p.channels[i].color), [PALETTE[2], PALETTE[7], [1, 2, 3]]);
            assert_eq!(p.lanes[0].color, Some(PALETTE[4]));
            assert_eq!(p.sections[0].color, Some(PALETTE[11]));
        }
    }
}
