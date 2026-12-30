//! Drums: a whole kit in one instrument. Up to 32 pads, each a stack of a generated drum, a modelled skin, a
//! measured real drum and the person's own samples, with step patterns, movement and effects for all of them.

use crate::bass::{BassFilter, Speed};
pub use crate::bass::{Character, SILENT, fits};
use crate::measured::Body;
use crate::motion::{self, Link, Links};
use crate::model::{Note, STEP};
use crate::sounds::{FxKind, Range, Settings, Slot, changed, choices, round, settings, short, tame};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub const PADS: usize = 32;
pub const LAYERS: usize = 8;
pub const PATTERNS: usize = 16;
pub const MAX_STEPS: usize = 64;
/// How many links one pad can have for itself.
pub const PAD_LINKS: usize = 8;
/// The key of the first pad. The others follow, unless they are told otherwise.
pub const FIRST_KEY: u8 = 36;
/// A length at or above this rings for as long as the drum does.
pub const ENDLESS: f32 = 10.0;
/// The low-pass filter does nothing from here on.
pub const OPEN: f32 = 20000.0;

choices!(
    /// Which fader of the kit a pad belongs to.
    Part { Kick "Kick", Snare "Snare", Hat "Hi-hat", Cymbal "Cymbal", Tom "Tom", Other "Percussion" }
);
choices!(ToneWave { Sine "Sine", Triangle "Triangle", Square "Square", Saw "Saw" });
choices!(
    /// Which samples of a pad sound when several fit.
    Pick { Together "All together", InTurn "One after another", Random "Random", Shuffle "Random, never twice" }
);
choices!(DrumMode { Pads "Pads: your notes", Pattern "Step pattern" });

settings!(
    /// Everything a pad's sound is made of. All but `samples_level` and the settings after `tune` belong to one layer.
    #[derive(Copy)]
    PadSound {
        part: Part = Part::Other, "Which fader of the kit moves this pad: Kick, Snare, Hat, Cymbal, Tom or Other. A Bass set to dip gets out of the way of the pads marked Kick";
        tone_wave: ToneWave = ToneWave::Sine, "Wave of the two generated tones: Sine, Triangle, Square or Saw";
        noise_same: bool = false, "The same noise on every hit, instead of new noise each time";
        real: Body = Body::new("rock_kick").unwrap(), "Which measured real drum plays in the real layer, such as rock_snare. get_sounds with settings 'struck' lists them under 'body'";
        filter: BassFilter = BassFilter::Gentle, "Filter over the whole pad: Gentle, Steep or Acid low-pass, Band, High or Notch";
        sound_character: Character = Character::Clean, "How the tones and the noise are worked out: Clean, Warm, Vintage or Aggressive. 'character' sets all three together";
        filter_character: Character = Character::Clean, "How the filter is worked out: Clean, Warm, Vintage or Aggressive";
        drive_character: Character = Character::Clean, "How the distortion is worked out: Clean, Warm, Vintage or Aggressive";
        samples: Pick = Pick::Together, "Which samples sound when several fit the hit: Together, InTurn, Random or Shuffle (random, never the same twice in a row)";
        overlap: bool = false, "Let earlier hits of this pad ring on under new ones, instead of cutting them";
        gate: bool = false, "Stop when the note ends, instead of ringing for as long as the drum does";
        ---
        tone_level = 0.0 in -60.0, 12.0, "Tone: volume in dB. -60 is off";
        pitch_start = 200.0 in 10.0, 12000.0 log, "Tone: pitch at the hit, in Hz. It falls (or rises) from here to pitch_end";
        pitch_end = 50.0 in 10.0, 12000.0 log, "Tone: pitch it settles on, in Hz. 45 to 60 for most kicks";
        pitch_time = 0.08 in 0.001, 2.0 log, "Tone: how long the slide between the two takes, in seconds. Short is a click, long a boom or a zap";
        pitch_curve = 0.0 in 0.0, 1.0, "Tone: shape of that slide. 0 is fast at first and then slow, 1 is even";
        tone_attack = 0.0 in 0.0, 0.5, "Tone: fade-in, in seconds";
        tone_hold = 0.0 in 0.0, 1.0, "Tone: time at full volume before it falls, in seconds";
        tone_decay = 0.4 in 0.005, 8.0 log, "Tone: time to fall to nothing, in seconds";
        tone_curve = 0.0 in 0.0, 1.0, "Tone: shape of that fall. 0 is fast at first and then slow, 1 is even";
        tone_phase = 0.0 in 0.0, 1.0, "Tone: where in its wave it starts. 0.25 starts at the top, which adds a click";
        harmonics = 0.0 in -1.0, 1.0, "Tone: adds overtones, so that it is heard on small speakers. Below 0 even ones, which are warm; above 0 odd ones, which are hollow";
        tone_delay = 0.0 in 0.0, 0.2, "Tone: starts this many seconds after the hit";
        second_level = -60.0 in -60.0, 12.0, "Second tone: volume in dB. -60 is off";
        second_ratio = 1.6 in 0.1, 16.0 log, "Second tone: pitch as a multiple of the first tone's pitch_end. 1.6 is a snare or tom skin";
        second_slide = 1.0 in 0.0, 4.0, "Second tone: how far it slides, against the first tone. 0 is not at all, 1 as far";
        second_time = 1.0 in 0.1, 10.0 log, "Second tone: how long that slide takes, against the first tone";
        second_attack = 0.0 in 0.0, 0.5, "Second tone: fade-in, in seconds";
        second_decay = 0.15 in 0.005, 8.0 log, "Second tone: time to fall to nothing, in seconds";
        second_phase = 0.0 in 0.0, 1.0, "Second tone: where in its wave it starts. 0.5 is upside down";
        ring_mod = 0.0 in 0.0, 1.0, "Multiplies the first tone with the second, for bells and metal. The second needs no volume of its own for it";
        click_level = -60.0 in -60.0, 12.0, "Click at the hit: volume in dB. -60 is off";
        click_noise = 0.5 in 0.0, 1.0, "Click: from one clean tick to a tiny burst of noise";
        click_freq = 3000.0 in 100.0, 16000.0 log, "Click: its pitch in Hz";
        click_decay = 0.004 in 0.0005, 0.05 log, "Click: time to fall to nothing, in seconds";
        click_low_cut = 20.0 in 20.0, 10000.0 log, "Click: takes away everything below this many Hz. 20 is off";
        noise_level = -60.0 in -60.0, 12.0, "Noise: volume in dB. -60 is off";
        metal = 0.0 in 0.0, 1.0, "Noise: from plain noise to six clashing square waves, the metal of old drum machine cymbals";
        metal_pitch = 1.6 in 0.25, 8.0 log, "Noise: pitch of that metal. 1 is the lowest wave at 205 Hz";
        noise_low_cut = 1000.0 in 20.0, 18000.0 log, "Noise: takes away everything below this many Hz. 7000 and up for a thin, soft hi-hat";
        noise_low_ring = 0.0 in 0.0, 1.0, "Noise: emphasis at that frequency";
        noise_high_cut = 20000.0 in 100.0, 20000.0 log, "Noise: takes away everything above this many Hz. 20000 is off";
        noise_attack = 0.0 in 0.0, 0.5, "Noise: fade-in, in seconds. 0.003 takes the edge off a hi-hat";
        noise_hold = 0.0 in 0.0, 1.0, "Noise: time at full volume before it falls, in seconds";
        noise_decay = 0.15 in 0.003, 8.0 log, "Noise: time to fall to nothing, in seconds. 0.05 is a closed hi-hat, 0.5 an open one";
        noise_curve = 0.0 in 0.0, 1.0, "Noise: shape of that fall. 0 is fast at first and then slow, 1 is even";
        noise_sweep = 0.0 in -6.0, 6.0, "Noise: octaves above its two cuts at which both start, sliding down to them. Below 0 they slide up";
        noise_sweep_time = 0.1 in 0.005, 4.0 log, "Noise: how long that slide takes, in seconds";
        noise_delay = 0.0 in 0.0, 0.2, "Noise: starts this many seconds after the hit";
        claps = 1.0 in 1.0, 8.0, "Noise: how many hands clap. 1 is a single burst, 3 or 4 a clap. Whole numbers";
        clap_gap = 0.01 in 0.002, 0.05 log, "Noise: seconds between those hands";
        skin_level = -60.0 in -60.0, 12.0, "Modelled drum skin: volume in dB. -60 is off";
        skin_pitch = 110.0 in 20.0, 2000.0 log, "Skin: its lowest pitch in Hz. Large drums are low";
        skin_decay = 0.5 in 0.01, 10.0 log, "Skin: how long its lowest pitch takes to fall to nothing, in seconds";
        tension = 1.0 in 0.0, 24.0, "Skin: semitones that a hard hit pulls it up, before it settles";
        material = 0.4 in 0.0, 1.0, "Skin: from heavy and dull to light and bright. At 1 it rings like metal";
        skin_shape = 0.0 in 0.0, 1.0, "Skin: from a round drum to a square plate";
        hit_spot = 0.3 in 0.0, 1.0, "Skin: where it is hit, from the middle to the rim. The rim is thinner and rings more";
        mallet = 0.5 in 0.0, 1.0, "Skin: what hits it, from a soft beater to a hard stick";
        real_level = -60.0 in -60.0, 24.0, "Measured real drum: volume in dB. -60 is off";
        real_tune = 0.0 in -24.0, 24.0, "Real drum: pitch in semitones";
        real_ring = 1.0 in 0.05, 6.0 log, "Real drum: how long it rings. 1 is the real one, 2 twice as long";
        real_tone = 0.5 in 0.0, 1.0, "Real drum: from dull to bright. 0.5 is the real one";
        real_damp = 0.0 in 0.0, 1.0, "Real drum: takes the ring out of the high overtones first, like a hand or tape on the skin";
        real_knock = 1.0 in 0.0, 4.0, "Real drum: noise of the stick or beater. 1 is the real one";
        samples_level = 0.0 in -60.0, 12.0, "All samples of the pad: volume in dB. -60 is off";
        samples_tune = 0.0 in -24.0, 24.0, "All samples of the pad: pitch in semitones, which also changes their speed";
        samples_delay = 0.0 in 0.0, 0.2, "All samples of the pad: start this many seconds after the hit";
        tune = 0.0 in -24.0, 24.0, "Pitch of the whole pad, in semitones";
        delay = 0.0 in 0.0, 0.2, "The whole pad is late by this many seconds. 0.01 on a snare sounds lazy";
        repeats = 1.0 in 1.0, 16.0, "How many times one hit strikes. 2 is a flam (two hits close together), more a roll. Whole numbers";
        repeat_rate = 20.0 in 2.0, 100.0 log, "How many of those strikes fit in a second";
        repeat_fade = 0.3 in 0.0, 1.0, "How much softer each strike is than the one before";
        cutoff = 20000.0 in 30.0, 20000.0 log, "Filter frequency in Hz. At 20000 the low-passes are off";
        resonance = 0.0 in 0.0, 1.0, "Emphasis at the filter frequency";
        open = 0.0 in -8.0, 8.0, "Octaves above its frequency at which the filter starts, closing to it. Below 0 it opens";
        open_decay = 0.1 in 0.002, 4.0 log, "How long that takes, in seconds";
        vel_open = 0.0 in 0.0, 6.0, "How much softer hits close the filter, in octaves";
        low_cut = 20.0 in 20.0, 5000.0 log, "Takes away everything below this many Hz. 20 is off";
        low_cut_ring = 0.0 in 0.0, 1.0, "Emphasis at that frequency";
        bass = 0.0 in -18.0, 18.0, "Raises or lowers everything below 120 Hz, in dB";
        middle = 0.0 in -18.0, 18.0, "Raises or lowers the range around middle_freq, in dB";
        middle_freq = 500.0 in 80.0, 12000.0 log, "The middle of that range, in Hz";
        middle_width = 1.4 in 0.1, 4.0 log, "How wide that range is, in octaves";
        treble = 0.0 in -18.0, 18.0, "Raises or lowers everything above 6000 Hz, in dB";
        boost = 0.0 in 0.0, 18.0, "Lifts the lowest part of the drum after the distortion, in dB. It follows the first tone down as it falls";
        drive = 0.0 in 0.0, 48.0, "Distortion, in dB";
        bits = 16.0 in 2.0, 16.0, "Low quality on purpose: how finely loudness is stored. 16 is off, 12 an old sampler, 4 very rough";
        sample_rate = 48000.0 in 1000.0, 48000.0 log, "Low quality on purpose: how often a second the sound is measured. 48000 is off";
        attack = 0.0 in 0.0, 2.0, "Fade-in of the whole pad, in seconds";
        length = 10.0 in 0.005, 10.0 log, "The whole pad fades after this many seconds. 10 is off";
        release = 0.05 in 0.002, 4.0 log, "How long that fade takes, and the one after the note when gate is on";
        velocity = 1.0 in 0.0, 1.0, "How much softer hits are quieter. 0 is always equally loud";
        human = 0.1 in 0.0, 1.0, "How much each hit differs a little from the last in loudness and pitch";
        width = 0.0 in 0.0, 1.0, "How far the noise and the real drum spread left and right";
        morph = 0.0 in 0.0, 1.0, "Turns every number of this pad towards those of the pad morph_to names. 1 is that pad";
        level = 0.0 in -60.0, 12.0, "Volume of the pad, in dB";
        pan = 0.0 in -1.0, 1.0, "Left to right";
        send = -60.0 in -60.0, 6.0, "How much also goes to the mixer insert send_to names, in dB. -60 is off";
    }
);

settings!(
    /// One sound file of a pad.
    Layer {
        path: String = String::new(), "Full path of the sound file";
        on: bool = true, "Whether it sounds";
        reverse: bool = false, "Play it backwards";
        ---
        level = 0.0 in -60.0, 12.0, "Volume in dB. -60 is off";
        pan = 0.0 in -1.0, 1.0, "Left to right";
        tune = 0.0 in -24.0, 24.0, "Pitch in semitones, which also changes its speed";
        start = 0.0 in 0.0, 1.0, "Where in the file it begins, as a part of the whole";
        end = 1.0 in 0.0, 1.0, "Where in the file it ends";
        low_vel = 0.0 in 0.0, 1.0, "Only hits at least this hard play it";
        high_vel = 1.0 in 0.0, 1.0, "Only hits up to this hard play it";
        delay = 0.0 in 0.0, 1.0, "Starts this many seconds after the hit";
        attack = 0.0 in 0.0, 2.0, "Fade-in, in seconds";
        decay = 10.0 in 0.005, 10.0 log, "Time to fall to its sustain level, in seconds. 10 leaves it as it is";
        sustain = 0.0 in 0.0, 1.0, "Level it falls to";
        high_cut = 20000.0 in 100.0, 20000.0 log, "Takes away everything above this many Hz. 20000 is off";
    }
);

settings!(
    /// What belongs to the kit as a whole.
    #[derive(Copy)]
    KitSound {
        limit: bool = false, "Holds back peaks above -1 dB, so that the kit never clips. It has no delay";
        ---
        kicks = 0.0 in -60.0, 12.0, "Fader over all pads marked Kick, in dB";
        snares = 0.0 in -60.0, 12.0, "Fader over all pads marked Snare, in dB";
        hats = 0.0 in -60.0, 12.0, "Fader over all pads marked Hat, in dB";
        cymbals = 0.0 in -60.0, 12.0, "Fader over all pads marked Cymbal, in dB";
        toms = 0.0 in -60.0, 12.0, "Fader over all pads marked Tom, in dB";
        others = 0.0 in -60.0, 12.0, "Fader over all other pads, in dB";
        tune = 0.0 in -12.0, 12.0, "Pitch of the whole kit, in semitones";
        decay = 1.0 in 0.1, 4.0 log, "How long everything rings: 0.5 is half as long, 2 twice as long";
        tone = 0.0 in -12.0, 12.0, "Tilts the whole kit from dark to bright: dB that the treble rises while the bass falls as much";
        drive = 0.0 in 0.0, 24.0, "Distortion added to every pad, in dB";
        human = 0.0 in 0.0, 1.0, "Added to how much every hit differs from the last";
        limit_gain = 0.0 in 0.0, 24.0, "Pushes the kit into the limiter, in dB, for a dense and loud sound";
        limit_release = 0.08 in 0.01, 1.0 log, "How long the limiter takes to let go, in seconds";
        level = 0.0 in -36.0, 12.0, "Volume of the kit, in dB";
    }
);
impl KitSound {
    pub fn fader(&self, p: Part) -> f32 {
        match p {
            Part::Kick => self.kicks,
            Part::Snare => self.snares,
            Part::Hat => self.hats,
            Part::Cymbal => self.cymbals,
            Part::Tom => self.toms,
            Part::Other => self.others,
        }
    }
}

settings!(
    /// How the kit is played.
    #[derive(Copy)]
    BeatSettings {
        mode: DrumMode = DrumMode::Pads, "Pads (each key hits its pad) or Pattern (any held note plays the step pattern)";
        speed: Speed = Speed::S16, "Length of a step: S32, T16, S16, T8, S8, D8, S4, S2 or S1. T is a triplet, D dotted, S1 a bar";
        pick: bool = false, "Pattern: the key chooses the pattern. C3 is pattern 1, the next key pattern 2";
        ---
        slot = 1.0 in 1.0, 16.0, "Which of the 16 patterns plays. Whole numbers";
        swing = 0.0 in 0.0, 1.0, "Holds back every second step";
        own_tempo = 0.0 in 0.0, 240.0, "Tempo of its own in BPM. Below 40 it follows the song";
    }
);

/// One step of one pad: how hard, 0 for a rest, and how many quick hits share the step.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Tap {
    pub vel: f32,
    pub times: u8,
}
impl Tap {
    pub fn on(vel: f32) -> Tap {
        Tap { vel, times: 1 }
    }
}
/// A step pattern: a row of taps for each pad that plays in it. In a file it is text, as people write it.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(try_from = "Written", into = "Written")]
pub struct Beat {
    pub steps: usize,
    /// By pad, with as many taps as there are steps.
    pub rows: Vec<(usize, Vec<Tap>)>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Written {
    steps: usize,
    rows: BTreeMap<String, String>,
}
impl Default for Beat {
    fn default() -> Self {
        Beat { steps: 16, rows: vec![] }
    }
}
impl From<Beat> for Written {
    fn from(b: Beat) -> Self {
        // Two digits, so that the file lists them in order.
        Written { steps: b.steps, rows: b.rows.iter().map(|(p, r)| (format!("{:02}", p + 1), write_row(r))).collect() }
    }
}
impl TryFrom<Written> for Beat {
    type Error = String;
    fn try_from(w: Written) -> Result<Self, String> {
        let mut b = Beat { steps: w.steps.clamp(1, MAX_STEPS), rows: vec![] };
        for (k, t) in w.rows {
            let pad = k.parse::<usize>().ok().filter(|p| (1..=PADS).contains(p)).ok_or("no such pad in a pattern")?;
            let mut row = read_row(&t)?;
            row.resize(b.steps, Tap::default());
            b.rows.push((pad - 1, row));
        }
        b.rows.sort_by_key(|r| r.0);
        Ok(b)
    }
}
pub fn write_row(r: &[Tap]) -> String {
    let one = |t: &Tap| match (t.vel, t.times) {
        (v, _) if v <= 0.0 => "-".into(),
        (0.8, 1) => "x".into(),
        (1.0, 1) => "X".into(),
        (0.45, 1) => "o".into(),
        (0.7, n) if n > 1 => n.to_string(),
        (v, 1) => format!("[{}]", (v * 100.0).round()),
        (v, n) => format!("[{}*{n}]", (v * 100.0).round()),
    };
    r.iter().map(one).collect()
}
pub fn read_row(text: &str) -> Result<Vec<Tap>, String> {
    let mut out = vec![];
    let mut rest = text.chars().filter(|c| !c.is_whitespace() && *c != '|');
    while let Some(c) = rest.next() {
        out.push(match c {
            '-' | '.' | '_' => Tap::default(),
            'x' => Tap::on(0.8),
            'X' => Tap::on(1.0),
            'o' | 'O' => Tap::on(0.45),
            '2'..='8' => Tap { vel: 0.7, times: c as u8 - b'0' },
            '[' => {
                let inside: String = rest.by_ref().take_while(|c| *c != ']').collect();
                let (v, n) = inside.split_once('*').unwrap_or((&inside, "1"));
                let bad = || format!("'[{inside}]' is not a hit. Write a loudness from 1 to 100, such as [63], or [63*3] for 3 quick hits");
                let v = v.parse::<f32>().ok().filter(|v| (0.0..=100.0).contains(v)).ok_or_else(bad)?;
                let n = n.parse::<u8>().ok().filter(|n| (1..=8).contains(n)).ok_or_else(bad)?;
                Tap { vel: v / 100.0, times: n }
            }
            c => return Err(format!("'{c}' is not a hit. Use x, X, o, - or 2 to 8, or a loudness such as [63]")),
        });
    }
    if out.len() > MAX_STEPS {
        return Err(format!("A pattern has at most {MAX_STEPS} steps."));
    }
    Ok(out)
}
impl Beat {
    pub fn row(&self, pad: usize) -> Option<&[Tap]> {
        self.rows.iter().find(|r| r.0 == pad).map(|r| &r.1[..])
    }
    pub fn row_mut(&mut self, pad: usize) -> &mut Vec<Tap> {
        let at = match self.rows.iter().position(|r| r.0 >= pad) {
            Some(i) if self.rows[i].0 == pad => i,
            at => {
                let i = at.unwrap_or(self.rows.len());
                self.rows.insert(i, (pad, vec![Tap::default(); self.steps]));
                i
            }
        };
        &mut self.rows[at].1
    }
    /// Longer patterns repeat what is there.
    pub fn resize(&mut self, steps: usize) {
        let steps = steps.clamp(1, MAX_STEPS);
        for (_, r) in &mut self.rows {
            let old = r.clone();
            *r = (0..steps).map(|i| old.get(i % self.steps).copied().unwrap_or_default()).collect();
        }
        self.steps = steps;
    }
    fn tame(&mut self) {
        self.steps = self.steps.clamp(1, MAX_STEPS);
        self.rows.retain(|r| r.0 < PADS && r.1.iter().any(|t| t.vel > 0.0));
        for (_, r) in &mut self.rows {
            r.resize(self.steps, Tap::default());
            for t in r {
                crate::sounds::tame(&mut t.vel, 0.0, 1.0);
                t.times = if t.vel > 0.0 { t.times.clamp(1, 8) } else { 0 };
            }
        }
    }
    /// The same hits as notes for the song, as long as `steps`.
    pub fn notes(&self, pads: &[Pad], steps: u32) -> Vec<Note> {
        let hits = |r: &(usize, Vec<Tap>)| {
            let plain = (FIRST_KEY as usize + r.0).min(127) as u8;
            let (key, row) = (pads.get(r.0).map_or(plain, |p| p.key), r.1.clone());
            (0..steps).flat_map(move |s| {
                let t = row[s as usize % row.len()];
                let n = if t.vel > 0.0 { t.times.max(1) as u32 } else { 0 };
                (0..n).map(move |i| Note::new(s * STEP + i * STEP / n, STEP / n, key, t.vel))
            })
        };
        self.rows.iter().filter(|r| !r.1.is_empty()).flat_map(hits).collect()
    }
    pub fn is_empty(&self) -> bool {
        self.rows.iter().all(|r| r.1.iter().all(|t| t.vel <= 0.0))
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Pad {
    #[serde(flatten)]
    pub sound: PadSound,
    pub name: String,
    /// The ready-made drum it started from.
    pub ready: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    pub key: u8,
    pub mute: bool,
    pub solo: bool,
    /// Hitting this pad stops the pads whose `cut_by` has the same number. 0 is none.
    pub cuts: u8,
    pub cut_by: u8,
    /// A mixer insert of its own, past the effects of the kit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub send_to: Option<usize>,
    /// The pad `morph` turns it into.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub morph_to: Option<usize>,
    pub layers: Vec<Layer>,
    pub links: Vec<Link>,
}
impl Default for Pad {
    fn default() -> Self {
        Pad {
            sound: PadSound::default(),
            name: String::new(),
            ready: String::new(),
            color: None,
            key: FIRST_KEY,
            mute: false,
            solo: false,
            cuts: 0,
            cut_by: 0,
            output: None,
            send_to: None,
            morph_to: None,
            layers: vec![],
            links: vec![],
        }
    }
}
impl Pad {
    /// A silent pad for a place in the kit.
    pub fn empty(i: usize) -> Pad {
        let sound = PadSound { tone_level: SILENT, ..PadSound::default() };
        Pad { sound, key: (FIRST_KEY as usize + i).min(127) as u8, ..Pad::default() }
    }
    /// Has anything that could be heard.
    pub fn sounds(&self) -> bool {
        let s = &self.sound;
        [s.tone_level, s.second_level, s.click_level, s.noise_level, s.skin_level, s.real_level].iter().any(|l| *l > SILENT)
            || s.ring_mod > 0.0 && s.tone_level > SILENT
            || self.layers.iter().any(|l| !l.path.is_empty())
    }
    pub fn title(&self, i: usize) -> String {
        if self.name.is_empty() { format!("Pad {}", i + 1) } else { self.name.clone() }
    }
    pub fn set_character(&mut self, c: Character) {
        (self.sound.sound_character, self.sound.filter_character, self.sound.drive_character) = (c, c, c);
    }
    pub fn character(&self) -> Option<Character> {
        let s = &self.sound;
        (s.sound_character == s.filter_character && s.filter_character == s.drive_character).then_some(s.sound_character)
    }
    /// Takes the sound of another, and keeps its own place in the kit.
    pub fn load(&mut self, p: &Pad) {
        let old = std::mem::replace(self, p.clone());
        (self.key, self.output, self.send_to, self.morph_to) = (old.key, old.output, old.send_to, old.morph_to);
        (self.mute, self.solo, self.color, self.cuts, self.cut_by) = (old.mute, old.solo, old.color, old.cuts, old.cut_by);
        self.sound.send = old.sound.send;
    }
    fn tame(&mut self) {
        self.sound.tame();
        self.name = self.name.chars().take(32).collect();
        self.key = self.key.min(127);
        self.layers.truncate(LAYERS);
        self.layers.iter_mut().for_each(Settings::tame);
        self.links.retain(|l| linkable(&l.to));
        self.links.truncate(PAD_LINKS);
        self.links.iter_mut().for_each(|l| crate::sounds::tame(&mut l.amount, -1.0, 1.0));
        for o in [&mut self.output, &mut self.send_to] {
            *o = o.filter(|i| *i < crate::model::INSERTS);
        }
        self.morph_to = self.morph_to.filter(|i| *i < PADS);
    }
    /// Everything that differs from a silent pad in the same place, or from the ready-made drum it names.
    fn changed(&self, i: usize) -> Map<String, Value> {
        // Against the ready-made drum it came from, if it did.
        let mut base = Pad::empty(i);
        if let Some(p) = crate::drumkits::drum(&self.ready) {
            base.load(p);
        }
        let mut m = changed(&self.sound, &base.sound).as_object().cloned().unwrap_or_default();
        let mut put = |k: &str, on: bool, v: Value| {
            if on {
                m.insert(k.into(), v);
            }
        };
        put("name", !self.name.is_empty(), json!(self.name));
        put("sound", !self.ready.is_empty(), json!(self.ready));
        put("color", self.color.is_some(), json!(self.color.map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))));
        put("key", self.key != base.key, json!(self.key));
        put("mute", self.mute, json!(true));
        put("solo", self.solo, json!(true));
        put("cuts", self.cuts > 0, json!(self.cuts));
        put("cut_by", self.cut_by > 0, json!(self.cut_by));
        put("output", self.output.is_some(), json!(self.output));
        put("send_to", self.send_to.is_some(), json!(self.send_to));
        put("morph_to", self.morph_to.is_some(), json!(self.morph_to.map(|m| m + 1)));
        put("layers", self.layers != base.layers, self.layers.iter().map(|l| changed(l, &Layer::default())).collect());
        put("links", self.links != base.links, json!(self.links));
        m
    }
    fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        Some(match name {
            "name" => read(name, v).map(|x: String| self.name = x.chars().take(32).collect()),
            "color" => read::<Option<String>>(name, v).and_then(|t| {
                let hex = |t: String| {
                    let n = t.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok());
                    n.map(|n| [(n >> 16) as u8, (n >> 8) as u8, n as u8]).ok_or(format!("'{t}' is not a color such as #4f9da6"))
                };
                self.color = t.map(hex).transpose()?;
                Ok(())
            }),
            "key" => crate::tools::parse_key(Some(v)).map(|k| self.key = k),
            "mute" => read(name, v).map(|x| self.mute = x),
            "solo" => read(name, v).map(|x| self.solo = x),
            "cuts" => read(name, v).map(|x| self.cuts = x),
            "cut_by" => read(name, v).map(|x| self.cut_by = x),
            "cut_group" => read(name, v).map(|x| (self.cuts, self.cut_by) = (x, x)),
            "output" | "send_to" => read::<Option<usize>>(name, v).and_then(|x| {
                if x.is_some_and(|i| i >= crate::model::INSERTS) {
                    return Err(format!("There is no insert {} for '{name}'.", x.unwrap_or(0)));
                }
                *(if name == "output" { &mut self.output } else { &mut self.send_to }) = x;
                Ok(())
            }),
            "morph_to" => read::<Option<usize>>(name, v).and_then(|x| {
                if x.is_some_and(|i| !(1..=PADS).contains(&i)) {
                    return Err(format!("'morph_to' is a pad from 1 to {PADS}, or null"));
                }
                self.morph_to = x.map(|i| i - 1);
                Ok(())
            }),
            "character" => read(name, v).map(|c| self.set_character(c)),
            "sound" => read::<String>(name, v).and_then(|n| {
                let p = crate::drumkits::drum(&n).ok_or_else(|| format!("There is no ready-made drum '{n}'. get_sounds lists them under 'drums'."))?;
                self.load(p);
                Ok(())
            }),
            "layers" => read::<Vec<Map<String, Value>>>(name, v).and_then(|l| {
                if l.len() > LAYERS {
                    return Err(format!("A pad holds {LAYERS} samples at most."));
                }
                let mut new = vec![];
                for x in l {
                    let mut layer = Layer::default();
                    turn(&mut layer, &x)?;
                    new.push(layer);
                }
                self.layers = new;
                Ok(())
            }),
            "links" => read::<Vec<Link>>(name, v).and_then(|l| {
                if l.len() > PAD_LINKS {
                    return Err(format!("A pad has {PAD_LINKS} links of its own at most. The kit's 'links' reach every pad."));
                }
                if let Some(x) = l.iter().find(|l| !linkable(&l.to)) {
                    return Err(format!("'{}' is not a setting of a pad that can be linked.", x.to));
                }
                self.links = l;
                Ok(())
            }),
            _ => return within(&mut self.sound, name, v),
        })
    }
    /// Sets several at once. A ready-made sound comes first, so that the others can change it.
    fn put_all(&mut self, m: &Map<String, Value>) -> Result<(), String> {
        let mut keys: Vec<_> = m.keys().collect();
        keys.sort_by_key(|k| match k.as_str() {
            "sound" => 0,
            "character" => 1,
            _ => 2,
        });
        for k in keys {
            self.set(k, &m[k])?;
        }
        Ok(())
    }
    /// Sets anything by its name, `layer2.tune` too, and says what is wrong.
    fn set(&mut self, k: &str, v: &Value) -> Result<(), String> {
        if let Some((i, rest)) = numbered(k, "layer") {
            if i >= LAYERS {
                return Err(format!("A pad holds {LAYERS} samples at most."));
            }
            if self.layers.len() <= i {
                self.layers.resize_with(i + 1, Layer::default);
            }
            return turn(&mut self.layers[i], &Map::from_iter([(rest.to_string(), v.clone())]));
        }
        if let Some((x, r)) = self.sound.knob(k) {
            *x = number(k, v, r)?;
            return Ok(());
        }
        self.put(k, v).unwrap_or_else(|| {
            Err(format!("There is no setting '{k}' for a pad. get_sounds lists them with settings 'drums'."))
        })
    }
}

fn read<T: DeserializeOwned>(k: &str, v: &Value) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|e| format!("'{k}' is not valid: {e}"))
}
fn within<T: Serialize + DeserializeOwned>(t: &mut T, k: &str, v: &Value) -> Option<Result<(), String>> {
    let mut all = json!(t);
    all.as_object()?.get(k)?;
    all[k] = v.clone();
    Some(read(k, &all).map(|x| *t = x))
}
fn number(k: &str, v: &Value, r: Range) -> Result<f32, String> {
    let new = v.as_f64().ok_or_else(|| format!("'{k}' must be a number"))?;
    if !(r.lo as f64 - 1e-6..=r.hi as f64 + 1e-6).contains(&new) {
        return Err(format!("'{k}' must be from {} to {}", round(r.lo), round(r.hi)));
    }
    Ok(new as f32)
}
/// Sets the named settings, and refuses what does not exist or is out of range.
fn turn<T: Settings + DeserializeOwned>(t: &mut T, m: &Map<String, Value>) -> Result<(), String> {
    for (k, v) in m {
        if let Some((x, r)) = t.knob(k) {
            *x = number(k, v, r)?;
        } else {
            within(t, k, v).unwrap_or_else(|| Err(format!("There is no setting '{k}'.")))?;
        }
    }
    Ok(())
}
/// Splits `pad3.tune` into 2 and `tune`. Runs on the audio thread, so it must not allocate.
fn numbered<'a>(name: &'a str, head: &str) -> Option<(usize, &'a str)> {
    let (n, rest) = name.strip_prefix(head)?.split_once('.')?;
    Some((n.parse::<usize>().ok()?.checked_sub(1)?, rest))
}

/// Whether links can turn this knob of a pad.
pub fn linkable(name: &str) -> bool {
    !matches!(name, "repeats" | "repeat_rate" | "delay") && PadSound::default().knob(name).is_some()
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Drums {
    pub sound: KitSound,
    pub pads: Vec<Pad>,
    /// Wobbles, envelopes, macro knobs and the pad. Its links turn a knob of every pad at once.
    pub motion: Links,
    pub line: BeatSettings,
    pub patterns: Vec<Beat>,
    pub fx: Vec<Slot>,
}
impl Default for Drums {
    fn default() -> Self {
        Drums {
            sound: KitSound::default(),
            pads: (0..16).map(Pad::empty).collect(),
            motion: Links::default(),
            line: BeatSettings::default(),
            patterns: vec![],
            fx: vec![],
        }
    }
}

impl Drums {
    pub fn beat(&self, slot: usize) -> Option<&Beat> {
        self.patterns.get(slot)
    }
    pub fn beat_mut(&mut self, slot: usize) -> &mut Beat {
        let slot = slot.min(PATTERNS - 1);
        if self.patterns.len() <= slot {
            self.patterns.resize_with(slot + 1, Beat::default);
        }
        &mut self.patterns[slot]
    }
    pub fn slot(&self) -> usize {
        (self.line.slot.round() as usize).clamp(1, PATTERNS) - 1
    }
    pub fn pad_mut(&mut self, i: usize) -> &mut Pad {
        let i = i.min(PADS - 1);
        while self.pads.len() <= i {
            self.pads.push(Pad::empty(self.pads.len()));
        }
        &mut self.pads[i]
    }
    /// A pad by its number from 1 or its name.
    pub fn find(&self, name: &str) -> Option<usize> {
        let name = name.trim();
        let named = self.pads.iter().position(|p| p.name.eq_ignore_ascii_case(name) && !name.is_empty());
        named.or_else(|| name.trim_start_matches("pad").parse::<usize>().ok().filter(|n| (1..=PADS).contains(n)).map(|n| n - 1))
    }
    pub fn set_character(&mut self, c: Character) {
        self.pads.iter_mut().for_each(|p| p.set_character(c));
    }
    /// The one character of all pads, if they agree.
    pub fn character(&self) -> Option<Character> {
        let mut all = self.pads.iter().filter(|p| p.sounds()).map(Pad::character);
        let first = all.next().unwrap_or(Some(Character::Clean));
        if all.all(|c| c == first) { first } else { None }
    }
    pub fn has_kick(&self) -> bool {
        self.pads.iter().any(|p| p.sound.part == Part::Kick && p.sounds())
    }
    /// Whether a link of the kit can turn this: a knob of the pads, or of a movement.
    pub fn reaches(&self, to: &str) -> bool {
        linkable(to) || self.motion.moves(to)
    }

    /// Everything that differs from a new one, by the names an assistant uses.
    pub fn changed(&self) -> Value {
        let base = Drums::default();
        let mut m = changed(&self.sound, &base.sound).as_object().cloned().unwrap_or_default();
        for (k, v) in changed(&self.line, &base.line).as_object().into_iter().flatten() {
            m.insert(format!("line.{k}"), v.clone());
        }
        m.append(&mut self.motion.changed(&base.motion));
        for (i, p) in self.pads.iter().enumerate() {
            let c = p.changed(i);
            if !c.is_empty() {
                m.insert(format!("pad{}", i + 1), Value::Object(c));
            }
        }
        for (i, b) in self.patterns.iter().enumerate().filter(|(_, b)| **b != Beat::default()) {
            m.insert(format!("pattern.{}", i + 1), self.write_beat(b));
        }
        if !self.fx.is_empty() {
            let one = |s: &Slot| json!({"slot": s.id, "kind": s.effect.kind(), "on": s.on, "settings": s.effect.changed()});
            m.insert("effects".into(), self.fx.iter().map(one).collect());
        }
        short(Value::Object(m))
    }
    fn write_beat(&self, b: &Beat) -> Value {
        let mut m: Map<String, Value> = Map::new();
        for (p, r) in &b.rows {
            // By number when a name is missing or not the only one.
            let name = self.pads.get(*p).map_or("", |x| &x.name);
            let k = if self.find(name) == Some(*p) { name.to_string() } else { (p + 1).to_string() };
            m.insert(k, json!(write_row(r)));
        }
        m.insert("steps".into(), json!(b.steps));
        Value::Object(m)
    }
    /// Reads rows by pad: `{"Kick": "x---", "3": "--x-"}`. Short rows repeat.
    pub fn read_beat(&self, v: &Value) -> Result<Beat, String> {
        if let Some(name) = v.as_str() {
            let b = crate::drumkits::beat(name).ok_or_else(|| format!("There is no ready-made beat '{name}'. get_sounds lists them under 'beats'."))?;
            return Ok(b.clone());
        }
        let m = v.as_object().ok_or("A pattern is an object of rows, such as {\"Kick\": \"x---x---\"}, or the name of a ready-made one")?;
        let mut rows = vec![];
        for (k, v) in m.iter().filter(|(k, _)| *k != "steps") {
            let pad = self.find(k).ok_or_else(|| format!("There is no pad '{k}'. Use its number or its name"))?;
            let row = read_row(v.as_str().ok_or_else(|| format!("The row of '{k}' must be text"))?)?;
            if row.is_empty() {
                continue;
            }
            if rows.iter().any(|(p, _): &(usize, _)| *p == pad) {
                return Err(format!("Pad {} is there twice.", pad + 1));
            }
            rows.push((pad, row));
        }
        let most = rows.iter().map(|r| r.1.len()).max().unwrap_or(16);
        let steps = match m.get("steps") {
            Some(v) => v.as_u64().filter(|n| (1..=MAX_STEPS as u64).contains(n)).ok_or(format!("'steps' must be from 1 to {MAX_STEPS}"))? as usize,
            None => most,
        };
        for (_, r) in &mut rows {
            *r = (0..steps).map(|i| r[i % r.len()]).collect();
        }
        rows.sort_by_key(|r| r.0);
        let mut b = Beat { steps, rows };
        b.tame();
        Ok(b)
    }

    /// Sets anything but the effects by its name. `None` if there is no such thing.
    pub fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        match name {
            "character" => return Some(read(name, v).map(|c| self.set_character(c))),
            "kit" => {
                return Some(read::<String>(name, v).and_then(|n| {
                    let k = crate::drumkits::kit(&n).ok_or_else(|| format!("There is no kit '{n}' for Drums."))?;
                    (self.pads, self.sound, self.fx, self.motion) = (k.pads.clone(), k.sound, k.fx.clone(), k.motion.clone());
                    Ok(())
                }));
            }
            "links" => {
                let old = self.motion.links.clone();
                let r = self.motion.put(name, v)?;
                let stranger = self.motion.links.iter().find(|l| !self.reaches(&l.to)).map(|l| l.to.clone());
                return Some(r.and_then(|_| stranger.map_or(Ok(()), |s| {
                    self.motion.links = old;
                    Err(format!("'{s}' cannot be linked. The kit's links turn a knob of every pad, such as noise_decay, or of a movement, such as lfo1.rate."))
                })));
            }
            _ => {}
        }
        if let Some(k) = name.strip_prefix("line.") {
            return within(&mut self.line, k, v);
        }
        if let Some(k) = name.strip_prefix("pattern.") {
            let i = k.parse::<usize>().ok().filter(|i| (1..=PATTERNS).contains(i))?;
            return Some(self.read_beat(v).map(|b| *self.beat_mut(i - 1) = b));
        }
        let pad = numbered(name, "pad").or_else(|| Some((name.strip_prefix("pad")?.parse::<usize>().ok()?.checked_sub(1)?, "")));
        if let Some((i, rest)) = pad {
            if i >= PADS {
                return Some(Err(format!("There are {PADS} pads.")));
            }
            // All or nothing.
            let mut p = self.pads.get(i).cloned().unwrap_or_else(|| Pad::empty(i));
            let r = if !rest.is_empty() {
                p.set(rest, v)
            } else if v.is_null() {
                p = Pad::empty(i);
                Ok(())
            } else {
                match v.as_object() {
                    Some(m) => p.put_all(m),
                    None => Err(format!("'{name}' must be an object of settings, or null to empty the pad")),
                }
            };
            return Some(r.map_err(|e| format!("{name}: {e}")).map(|_| *self.pad_mut(i) = p));
        }
        if name.contains('.') {
            return self.motion.put(name, v);
        }
        within(&mut self.sound, name, v)
    }
}

impl Settings for Drums {
    fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        if let Some((i, k)) = numbered(name, "pad") {
            let p = self.pads.get_mut(i)?;
            return match numbered(k, "layer") {
                Some((l, k)) => p.layers.get_mut(l)?.knob(k),
                None => p.sound.knob(k),
            };
        }
        if let Some(k) = name.strip_prefix("line.") {
            return self.line.knob(k);
        }
        if let Some((id, k)) = crate::auto::in_slot(name) {
            return self.fx.iter_mut().find(|s| s.id == id)?.effect.knob(k);
        }
        if name.contains('.') || name.starts_with("macro") {
            return self.motion.knob(name);
        }
        self.sound.knob(name)
    }
    fn tame(&mut self) {
        self.sound.tame();
        self.line.tame();
        self.motion.tame(linkable);
        self.pads.truncate(PADS);
        self.pads.iter_mut().for_each(Pad::tame);
        self.patterns.truncate(PATTERNS);
        self.patterns.iter_mut().for_each(Beat::tame);
        self.fx.retain(|s| fits(s.effect.kind()));
        crate::sounds::tame_slots(&mut self.fx);
    }
    fn describe() -> Value {
        let mut m = KitSound::describe().as_object().cloned().unwrap_or_default();
        for (k, v) in BeatSettings::describe().as_object().into_iter().flatten() {
            m.insert(format!("line.{k}"), v.clone());
        }
        m.append(&mut motion::Links::describe());
        let mut pad = PadSound::describe().as_object().cloned().unwrap_or_default();
        // The list is long, and the same as for the measured instruments.
        let mut more = |k: &str, about: &str| pad.insert(k.into(), json!({"about": about}));
        more("name", "What the pad is called, such as Snare. Patterns and write_notes find it by this name");
        more("sound", "Load a ready-made drum by its name from get_sounds, under 'drums'. Other settings in the same call change it");
        more("character", "Sets sound_character, filter_character and drive_character of the pad together");
        more("key", "The note that hits it, 0 to 127 or a name such as C3. Pad 1 is C3 (36), pad 2 the next key, and so on. Pads with the same key sound together");
        more("mute", "Silence it");
        more("solo", "Hear only the pads with this on");
        more("cuts", "Hitting it stops the pads whose cut_by has this number, 1 to 255. 0 is none");
        more("cut_by", "It is stopped by the pads whose cuts has this number");
        more("cut_group", "Sets both, so that pads with the same number stop each other, as an open and a closed hi-hat do");
        more("output", "A mixer insert for this pad alone, past the kit's effects and limiter, or null for the kit's");
        more("send_to", "A mixer insert that gets a copy, as loud as 'send' says, such as one with a reverb. Or null");
        more("morph_to", "The pad, 1 to 32, that 'morph' turns this one into, or null");
        more("color", "Its color on the screen, such as #4f9da6, or null");
        more("layers", "Its samples, at most 8, as a list of {path, level, ...}. Replaces them all. Change one with layer1.tune and so on");
        more("links", "At most 8 links that turn knobs of this pad only: {from, to, amount, by}, as for the kit's 'links'. For how hard it is hit: {from: Velocity, to: cutoff, amount: 0.3}");
        pad.insert("layer1".into(), json!({"about": "Sample 1 of 8. Write pad1.layer1.path and so on", "settings": Layer::describe()}));
        m.insert("pad1".into(), json!({
            "about": "Pad 1 of 32. Set one thing with pad1.tune, or several with pad1: {tune: 2, noise_decay: 0.1}. null empties it", "settings": pad}));
        let mut more = |k: &str, about: &str| m.insert(k.into(), json!({"about": about}));
        more("character", "Sets the three characters of every pad: Clean, Warm, Vintage or Aggressive");
        more("kit", "Load all pads and the sound of a ready-made kit by its name, and keep the patterns");
        more("pattern.1", "One of the 16 step patterns, pattern.1 to pattern.16: rows by pad number or name, such as {\"Kick\": \"x---x---\", \"Hat\": \"x-o-\", \"steps\": 16}. x is a hit, X a hard one, o a soft one, - a rest, 2 to 8 that many quick hits, [63] a loudness of 63%, [63*3] three quick ones. Short rows repeat. Or the name of a ready-made one, from 'beats' in get_sounds. Plays while a note is held when line.mode is Pattern");
        more("effects", "The effects on the whole kit, in order, as for set_insert: [{kind, on, settings}], with 'slot' to keep one that is there. All kinds but Limiter and Duck. Replaces the whole chain");
        if let Some(l) = m.get_mut("links") {
            l["about"] = json!("A list of at most 32: what turns which knob on every pad at once, such as {from: Macro1, to: noise_decay, amount: 0.3}, or of a wobble or envelope such as lfo1.rate. amount is -1 to 1, as a part of the knob's whole way; 'by' is a second source that scales it, or leave it out. A pad's own links are in pad1.links. Replaces the whole list");
        }
        Value::Object(m)
    }
}

/// The names of all effects a kit can have, for messages.
#[allow(dead_code)]
pub fn effects() -> impl Iterator<Item = FxKind> {
    FxKind::ALL.iter().copied().filter(|k| fits(*k))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sounds::put_slot;

    #[test]
    fn rows_read_what_they_write() {
        let t = "x-Xo3[63][20*5]-";
        let r = read_row(t).unwrap();
        assert_eq!(write_row(&r), t);
        assert_eq!((r[5], r[6]), (Tap::on(0.63), Tap { vel: 0.2, times: 5 }));
        for bad in ["y", "[x]", "[200]", "[50*9]", "9"] {
            assert!(read_row(bad).is_err(), "{bad}");
        }
        // Every loudness in whole percent comes back as it was.
        for v in 1..=100 {
            let r = [Tap::on(v as f32 / 100.0)];
            assert_eq!(read_row(&write_row(&r)).unwrap(), r);
        }
    }

    #[test]
    fn everything_has_a_name_and_survives_saving() {
        let mut d = Drums::default();
        let set = |d: &mut Drums, k: &str, v: Value| d.put(k, &v).unwrap_or_else(|| panic!("{k}")).unwrap();
        set(&mut d, "pad2", json!({"name": "Hat", "noise_level": -6, "noise_low_cut": 8000, "cut_group": 1, "key": "F#3", "part": "Hat"}));
        set(&mut d, "pad2.layer3.path", json!("/tmp/a.wav"));
        set(&mut d, "pad2.layer3.low_vel", json!(0.5));
        set(&mut d, "pad2.links", json!([{"from": "Velocity", "to": "noise_decay", "amount": 0.2}]));
        set(&mut d, "pad20", json!({"tone_level": 0, "output": 3, "morph_to": 2, "color": "#102030"}));
        set(&mut d, "links", json!([{"from": "Macro1", "to": "drive", "amount": 0.5}, {"from": "Lfo1", "to": "lfo2.rate", "amount": 0.5}]));
        set(&mut d, "pattern.2", json!({"Hat": "x-", "20": "X---[33]---", "steps": 16}));
        set(&mut d, "line.mode", json!("Pattern"));
        set(&mut d, "character", json!("Warm"));
        for (k, v) in [("pad2.tune", 1.5), ("pad20.pitch_end", 61.0), ("line.swing", 0.3), ("cymbals", -4.0), ("macro2", 0.3), ("lfo3.rate", 2.0), ("pad2.layer3.tune", -3.0)] {
            let (x, r) = d.knob(k).unwrap_or_else(|| panic!("{k}"));
            assert!(v >= r.lo && v <= r.hi);
            *x = v;
        }
        assert_eq!((d.pads.len(), d.pads[1].key, d.pads[1].cuts, d.pads[1].layers.len()), (20, 42, 1, 3));
        assert_eq!(d.patterns[1].row(1).unwrap().iter().filter(|t| t.vel > 0.0).count(), 8);
        put_slot(&mut d.fx, 0, FxKind::Reverb);
        assert!(d.knob("fx1.reverb_mix").is_some());
        let text = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<Drums>(&text).unwrap(), d);
        let mut c = d.clone();
        c.tame();
        assert_eq!(c, d);
        // What an assistant reads is enough to make it again.
        let mut again = Drums::default();
        let all = d.changed();
        for (k, v) in all.as_object().unwrap() {
            if k != "effects" {
                again.put(k, v).or_else(|| again.knob(k).map(|(x, _)| Ok(*x = v.as_f64().unwrap() as f32))).unwrap_or_else(|| panic!("{k}")).unwrap_or_else(|e| panic!("{k}: {e}"));
            }
        }
        again.fx = d.fx.clone();
        assert_eq!(again, d);
        // Wrong things stay out, and leave nothing half done.
        let before = d.clone();
        for (k, v) in [
            ("pad1", json!({"tune": 1, "nothing": 2})), ("pad1.tune", json!(99)), ("pad33", json!({})), ("pad1.links", json!([{"from": "Velocity", "to": "delay", "amount": 1}])),
            ("pattern.1", json!({"Nobody": "x"})), ("pad1.morph_to", json!(40)), ("pad1.sound", json!("No such drum")), ("pad1.output", json!(99)),
        ] {
            assert!(d.put(k, &v).unwrap().is_err(), "{k}");
        }
        assert_eq!(before, d);
    }
}
