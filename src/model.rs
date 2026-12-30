//! The song document. Plain data: no audio state, no UI state.

use crate::auto::Target;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::Arc;

pub const PPQ: u32 = 96;
pub const STEP: u32 = PPQ / 4;
pub const BAR: u32 = PPQ * 4;
pub const INSERTS: usize = 9; // 0 is the master
pub const LANES: usize = 12;
pub const STEP_KEY: u8 = 60;
pub const MAX_CHANNELS: usize = 128;
pub const FORMAT_VERSION: u32 = 5;
pub const MAX_TICK: u32 = BAR * 2000;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Wave {
    Sine,
    Triangle,
    Saw,
    Square,
}
impl Wave {
    pub const ALL: [Wave; 4] = [Wave::Sine, Wave::Triangle, Wave::Saw, Wave::Square];
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Synth {
    pub wave_a: Wave,
    pub wave_b: Wave,
    pub mix: f32,
    pub semi_b: f32,
    pub detune: f32, // cents
    pub noise: f32,
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub cutoff: f32,
    pub resonance: f32,
    pub env_amount: f32, // octaves
    pub env_decay: f32,
}
impl Default for Synth {
    fn default() -> Self {
        Self {
            wave_a: Wave::Saw,
            wave_b: Wave::Saw,
            mix: 0.5,
            semi_b: 0.0,
            detune: 9.0,
            noise: 0.0,
            attack: 0.004,
            decay: 0.25,
            sustain: 0.6,
            release: 0.15,
            cutoff: 2500.0,
            resonance: 0.2,
            env_amount: 1.5,
            env_decay: 0.25,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum DrumKind {
    Kick,
    Snare,
    Clap,
    Hat,
}
impl DrumKind {
    pub const ALL: [DrumKind; 4] = [DrumKind::Kick, DrumKind::Snare, DrumKind::Clap, DrumKind::Hat];
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Drum {
    pub kind: DrumKind,
    /// Semitones.
    pub tune: f32,
    pub decay: f32,
    pub tone: f32,
}
impl Drum {
    pub fn new(kind: DrumKind) -> Self {
        let decay = match kind {
            DrumKind::Kick => 0.35,
            DrumKind::Snare => 0.18,
            DrumKind::Clap => 0.2,
            DrumKind::Hat => 0.05,
        };
        Self { kind, tune: 0.0, decay, tone: 0.5 }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Sampler {
    pub path: String,
    pub root: u8,
    /// Play the whole sample even if the note is shorter.
    pub one_shot: bool,
    pub attack: f32,
    pub release: f32,
}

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
    Drum(Drum),
    Sampler(Sampler),
    Plugin(PluginRef),
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Channel {
    pub name: String,
    pub color: [u8; 3],
    pub instrument: Instrument,
    pub volume: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub insert: usize,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Note {
    pub start: u32,
    pub len: u32,
    pub key: u8,
    pub vel: f32,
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
    notes.iter().all(|n| n.key == STEP_KEY && n.start % STEP == 0 && n.len == STEP)
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Clip {
    pub pattern: usize,
    pub lane: usize,
    pub start: u32,
    pub len: u32,
}

/// A sound file placed on the playlist.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct AudioClip {
    pub path: String,
    pub name: String,
    pub lane: usize,
    pub start: u32,
    pub len: u32,
    /// Seconds of the file to skip.
    pub offset: f32,
    pub volume: f32,
    pub insert: usize,
    /// The recording's own tempo, to stretch it to the song's. Zero plays it at its own speed.
    #[serde(default)]
    pub bpm: f32,
}
impl AudioClip {
    /// The second of the file that belongs `ticks` after the start of a stretched clip.
    pub fn file_secs(&self, ticks: f64) -> f64 {
        self.offset as f64 + ticks / PPQ as f64 * 60.0 / self.bpm as f64
    }
    /// Changes the recording's own tempo and keeps the same part of the file in the clip.
    pub fn fit(&mut self, bpm: f32, tempo: &crate::auto::Tempo) {
        let (start, end) = (self.start as f64, (self.start + self.len) as f64);
        let secs = if self.bpm > 0.0 {
            self.file_secs(self.len as f64) - self.offset as f64
        } else {
            tempo.secs(end) - tempo.secs(start)
        };
        self.bpm = bpm;
        let len = if bpm > 0.0 { secs * bpm as f64 / 60.0 * PPQ as f64 } else { tempo.after(start, secs) - start };
        self.len = (len.round() as u32).clamp(STEP, MAX_TICK);
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Fx {
    pub drive_on: bool,
    pub drive: f32,
    pub eq_on: bool,
    pub low: f32,
    pub mid: f32,
    pub mid_freq: f32,
    pub high: f32,
    pub comp_on: bool,
    pub threshold: f32,
    pub ratio: f32,
    pub makeup: f32,
    pub delay_on: bool,
    pub delay_steps: f32,
    pub feedback: f32,
    pub delay_mix: f32,
    pub reverb_on: bool,
    pub size: f32,
    pub damp: f32,
    pub reverb_mix: f32,
}
impl Default for Fx {
    fn default() -> Self {
        Self {
            drive_on: false,
            drive: 6.0,
            eq_on: false,
            low: 0.0,
            mid: 0.0,
            mid_freq: 1000.0,
            high: 0.0,
            comp_on: false,
            threshold: -18.0,
            ratio: 4.0,
            makeup: 0.0,
            delay_on: false,
            delay_steps: 3.0,
            feedback: 0.35,
            delay_mix: 0.25,
            reverb_on: false,
            size: 0.6,
            damp: 0.4,
            reverb_mix: 0.25,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Insert {
    pub name: String,
    pub volume: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub fx: Fx,
    /// Effect plugins, run in order after the built-in effects.
    #[serde(default)]
    pub plugins: Vec<PluginSlot>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    pub bpm: f32,
    pub swing: f32,
    pub channels: Vec<Channel>,
    pub patterns: Vec<Pattern>,
    pub clips: Vec<Clip>,
    #[serde(default)]
    pub curves: Vec<crate::auto::Curve>,
    #[serde(default)]
    pub audio: Vec<AudioClip>,
    pub inserts: Vec<Insert>,
}

pub const PALETTE: [[u8; 3]; 8] = [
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
        let inserts = (0..INSERTS)
            .map(|i| Insert {
                name: if i == 0 { "Master".into() } else { format!("Insert {i}") },
                volume: 0.8,
                pan: 0.0,
                mute: false,
                solo: false,
                fx: Fx::default(),
                plugins: vec![],
            })
            .collect();
        let mut p = Self {
            version: FORMAT_VERSION,
            bpm: 120.0,
            swing: 0.0,
            channels: vec![],
            patterns: vec![Pattern::new("Pattern 1".into(), 0)],
            clips: vec![],
            curves: vec![],
            audio: vec![],
            inserts,
        };
        for k in DrumKind::ALL {
            p.add_channel(&format!("{k:?}"), Instrument::Drum(Drum::new(k)));
        }
        p
    }

    pub fn add_channel(&mut self, name: &str, instrument: Instrument) -> usize {
        let i = self.channels.len();
        self.channels.push(Channel {
            name: name.into(),
            color: PALETTE[i % PALETTE.len()],
            instrument,
            volume: 0.75,
            pan: 0.0,
            mute: false,
            solo: false,
            insert: (i + 1).min(INSERTS - 1),
        });
        for p in &mut self.patterns {
            p.notes.push(vec![]);
        }
        i
    }

    pub fn remove_channel(&mut self, i: usize) {
        self.channels.remove(i);
        for p in &mut self.patterns {
            p.notes.remove(i);
        }
        self.curves.retain_mut(|c| match &mut c.target {
            Target::Channel { channel, .. } if *channel == i => false,
            Target::Channel { channel, .. } => {
                *channel -= (*channel > i) as usize;
                true
            }
            _ => true,
        });
    }

    pub fn add_pattern(&mut self) -> usize {
        let n = self.patterns.len();
        self.patterns.push(Pattern::new(format!("Pattern {}", n + 1), self.channels.len()));
        n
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
        end.div_ceil(BAR).max(1) * BAR
    }

    /// Makes a project loaded from disk safe to play: every index in range, every number finite.
    pub fn sanitize(&mut self) {
        fn fix(v: &mut f32, lo: f32, hi: f32) {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { lo };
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
            let f = &mut i.fx;
            fix(&mut f.drive, 0.0, 36.0);
            for g in [&mut f.low, &mut f.mid, &mut f.high] {
                fix(g, -18.0, 18.0);
            }
            fix(&mut f.mid_freq, 100.0, 10000.0);
            fix(&mut f.threshold, -60.0, 0.0);
            fix(&mut f.ratio, 1.0, 20.0);
            fix(&mut f.makeup, 0.0, 24.0);
            fix(&mut f.delay_steps, 1.0, 16.0);
            fix(&mut f.feedback, 0.0, 0.95);
            for v in [&mut f.delay_mix, &mut f.size, &mut f.damp, &mut f.reverb_mix] {
                fix(v, 0.0, 1.0);
            }
        }
        self.channels.truncate(MAX_CHANNELS);
        for c in &mut self.channels {
            c.insert = c.insert.min(INSERTS - 1);
            fix(&mut c.volume, 0.0, 1.25);
            fix(&mut c.pan, -1.0, 1.0);
            match &mut c.instrument {
                Instrument::Synth(s) => {
                    fix(&mut s.mix, 0.0, 1.0);
                    fix(&mut s.semi_b, -24.0, 24.0);
                    fix(&mut s.detune, 0.0, 100.0);
                    fix(&mut s.noise, 0.0, 1.0);
                    fix(&mut s.sustain, 0.0, 1.0);
                    fix(&mut s.resonance, 0.0, 1.0);
                    fix(&mut s.cutoff, 30.0, 18000.0);
                    fix(&mut s.env_amount, 0.0, 6.0);
                    for t in [&mut s.attack, &mut s.decay, &mut s.release, &mut s.env_decay] {
                        fix(t, 0.001, 8.0);
                    }
                }
                Instrument::Drum(d) => {
                    fix(&mut d.tune, -24.0, 24.0);
                    fix(&mut d.decay, 0.01, 3.0);
                    fix(&mut d.tone, 0.0, 1.0);
                }
                Instrument::Sampler(s) => {
                    s.root = s.root.min(127);
                    fix(&mut s.attack, 0.0, 8.0);
                    fix(&mut s.release, 0.001, 8.0);
                }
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
            p.steps = p.steps.clamp(1, 256);
            p.notes.resize(self.channels.len(), vec![]);
            for n in p.notes.iter_mut().flatten() {
                n.start = n.start.min(MAX_TICK);
                n.len = n.len.clamp(1, MAX_TICK);
                n.key = n.key.min(127);
                fix(&mut n.vel, 0.0, 1.0);
            }
        }
        let np = self.patterns.len();
        self.clips.retain(|c| c.pattern < np && c.lane < LANES && c.start <= MAX_TICK);
        for c in &mut self.clips {
            c.len = c.len.clamp(STEP, MAX_TICK);
        }
        self.audio.retain(|c| c.lane < LANES && c.start <= MAX_TICK);
        for c in &mut self.audio {
            c.len = c.len.clamp(STEP, MAX_TICK);
            c.insert = c.insert.min(INSERTS - 1);
            fix(&mut c.offset, 0.0, 36000.0);
            fix(&mut c.volume, 0.0, 1.25);
            if c.bpm != 0.0 {
                fix(&mut c.bpm, 20.0, 400.0);
            }
        }
        let mut curves = std::mem::take(&mut self.curves);
        curves.retain_mut(|c| {
            let real = match &c.target {
                Target::Plugin { id, .. } => self.plugins().any(|p| p.id == *id),
                t => crate::auto::setting(self, t).is_some(),
            };
            real && c.sanitize()
        });
        self.curves = curves;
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
        p.inserts[keys + 1].fx.reverb_on = true;
        p.inserts[lead + 1].fx.delay_on = true;
        p.inserts[lead + 1].fx.reverb_on = true;

        p.patterns[0].name = "Beat".into();
        for (ch, steps) in [(0, vec![0, 6, 8, 14]), (2, vec![4, 12]), (3, vec![0, 2, 4, 6, 8, 10, 12, 14, 15])] {
            for s in steps {
                let vel = if ch == 3 && s % 4 == 0 { 0.55 } else { 0.8 };
                p.patterns[0].notes[ch].push(Note { start: s * STEP, len: STEP, key: STEP_KEY, vel });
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
                p.patterns[m].notes[bass].push(Note { start: at + s * STEP, len: STEP * 2, key: root + up, vel: 0.8 });
            }
            for key in chord {
                p.patterns[m].notes[keys].push(Note { start: at, len: BAR - STEP * 2, key, vel: 0.7 });
            }
            for (j, s) in [0u32, 3, 6, 10, 12].into_iter().enumerate() {
                let key = chord[[2, 1, 2, 0, 1][j]] + 12;
                p.patterns[l].notes[lead].push(Note { start: at + s * STEP, len: STEP * 2, key, vel: 0.75 });
            }
        }
        for bar in 0..12 {
            p.clips.push(Clip { pattern: 0, lane: 0, start: bar * BAR, len: BAR });
        }
        p.clips.push(Clip { pattern: m, lane: 1, start: 4 * BAR, len: 4 * BAR });
        p.clips.push(Clip { pattern: m, lane: 1, start: 8 * BAR, len: 4 * BAR });
        p.clips.push(Clip { pattern: l, lane: 2, start: 8 * BAR, len: 4 * BAR });
        p
    }
}
