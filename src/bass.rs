//! Bass: a clean low layer under a body that can be as rough as it likes, with its own patterns, movement
//! and effects. It plays one note at a time.

use crate::measured::Body;
use crate::model::Feel;
use crate::motion::{self, Links};
use crate::sounds::{FxKind, Range, Settings, Slot, changed, choices, round, settings, short, tame};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

choices!(
    /// Which mathematics a section uses. The knobs mean the same in each.
    Character { Clean "Clean", Warm "Warm", Vintage "Vintage", Aggressive "Aggressive" }
);
choices!(SubWave { Sine "Sine", Triangle "Triangle" });
choices!(
    /// What the body is made of.
    BassBody { Tones "Two tones", Acid "Acid", Fm "FM", Guitar "Bass guitar" }
);
choices!(BassFilter {
    Gentle "Low-pass, gentle", Steep "Low-pass, steep", Acid "Low-pass, acid", Band "Band-pass", High "High-pass",
    Notch "Notch",
});
choices!(
    /// Where the notes come from.
    PlayMode { Notes "Your notes", Pattern "Step pattern", Arp "Arpeggiator" }
);
choices!(ArpOrder {
    Up "Up", Down "Down", UpDown "Up and down", DownUp "Down and up", Twice "Up and down, ends twice", Played "As played", Random "Random"
});
choices!(
    /// The length of one step.
    Speed { S32 "1/32", T16 "1/16 triplet", S16 "1/16", T8 "1/8 triplet", S8 "1/8", D8 "1/8 dotted", S4 "1/4", S2 "1/2", S1 "1 bar" }
);
impl Speed {
    /// In ticks of the song.
    pub fn ticks(self) -> f64 {
        let step = crate::model::STEP as f64;
        step * match self {
            Speed::S32 => 0.5,
            Speed::T16 => 2.0 / 3.0,
            Speed::S16 => 1.0,
            Speed::T8 => 4.0 / 3.0,
            Speed::S8 => 2.0,
            Speed::D8 => 3.0,
            Speed::S4 => 4.0,
            Speed::S2 => 8.0,
            Speed::S1 => 16.0,
        }
    }
}

/// At or below this many dB a layer is off.
pub const SILENT: f32 = -60.0;

settings!(
    /// The sound itself.
    #[derive(Copy)]
    BassSound {
        sub: bool = true, "The low layer: a plain, clean tone in the middle that skips the filter, the distortion and the effects";
        sub_wave: SubWave = SubWave::Sine, "Sine or Triangle";
        body: BassBody = BassBody::Tones, "What the body is made of: Tones (two tones), Acid (one tone), Fm (metallic) or Guitar (a played bass guitar)";
        old_square: bool = false, "The square of an old acid machine, rounder on one side, instead of an even one";
        guitar: Body = Body::new("bass").unwrap(), "Which bass guitar, for body Guitar: bass, pick_bass or upright_bass";
        filter: BassFilter = BassFilter::Steep, "Gentle, Steep or Acid low-pass, Band, High or Notch";
        body_character: Character = Character::Clean, "How the body is worked out: Clean, Warm, Vintage or Aggressive. Set all three characters alike to change the whole sound";
        filter_character: Character = Character::Clean, "How the filter is worked out: Clean, Warm, Vintage or Aggressive";
        drive_character: Character = Character::Clean, "How the distortion is worked out: Clean, Warm, Vintage or Aggressive";
        restart: bool = false, "Start every note afresh, even when it overlaps the last one. Off, overlapping notes flow into each other";
        sweep_low: bool = true, "The low layer follows the pitch of sweeps and bends too. Off, it stays firmly on its note while the body moves";
        glide_always: bool = false, "Slide between all notes, instead of only between those that overlap";
        fx_sub: bool = false, "Send the low layer through the effects too";
        ---
        sub_level = 0.0 in -60.0, 6.0, "Volume of the low layer in dB. -60 is off";
        sub_octave = 0.0 in -2.0, 0.0, "How many octaves the low layer is below the note. Whole numbers";
        warmth = 0.0 in 0.0, 1.0, "Adds overtones to the low layer, so that small speakers show it";
        split = 100.0 in 40.0, 300.0 log, "Below this frequency in Hz only the low layer sounds";
        body_level = 0.0 in -60.0, 6.0, "Volume of the body in dB. -60 is off";
        blend = 0.0 in 0.0, 1.0, "Wave of the body: 0 is a saw, 1 a square";
        mix = 0.5 in 0.0, 1.0, "Balance of the two tones: 0 only the first, 1 only the second";
        semi_b = 0.0 in -24.0, 24.0, "Pitch of the second tone against the first, in semitones";
        detune = 0.0 in 0.0, 100.0, "How far the two tones are out of tune, in cents. 15 to 40 is a Reese bass";
        pulse = 0.5 in 0.05, 0.95, "Width of the square wave. 0.5 is even, further out is thinner";
        copies = 1.0 in 1.0, 8.0, "Copies of the tones, for a wide, thick sound. Whole numbers";
        spread = 15.0 in 0.0, 100.0, "How far the copies are out of tune, in cents";
        width = 0.5 in 0.0, 1.0, "How far the copies spread left and right";
        fm_ratio = 1.0 in 0.25, 16.0 log, "Body Fm: pitch of the hidden tone as a multiple of the note";
        fm_amount = 3.0 in 0.0, 12.0, "Body Fm: how strongly it bends the sound. More is brighter";
        fm_decay = 0.4 in 0.01, 8.0 log, "Body Fm: how fast that fades, in seconds";
        fm_sustain = 0.4 in 0.0, 1.0, "Body Fm: what is left of it while the note is held";
        fm_feedback = 0.0 in 0.0, 1.0, "Body Fm: the hidden tone bends itself, towards roughness";
        guitar_tone = 0.5 in 0.0, 1.0, "Body Guitar: from dull to bright";
        guitar_mute = 0.0 in 0.0, 1.0, "Body Guitar: a hand on the strings";
        guitar_pick = 1.0 in 0.0, 4.0, "Body Guitar: noise of the finger or pick";
        noise = -60.0 in -60.0, 0.0, "White noise in dB. -60 is off";
        tune = 0.0 in -12.0, 12.0, "Pitch of everything, in semitones";
        attack = 0.002 in 0.001, 4.0 log, "Fade-in, in seconds";
        decay = 0.5 in 0.005, 8.0 log, "Time to fall to the sustain level, in seconds";
        sustain = 1.0 in 0.0, 1.0, "Level while the note is held";
        release = 0.06 in 0.005, 6.0 log, "Fade-out after the note, in seconds";
        length = 1.0 in 0.05, 1.0, "How much of its written length each note sounds";
        cutoff = 900.0 in 30.0, 18000.0 log, "Filter frequency in Hz";
        resonance = 0.1 in 0.0, 1.0, "Emphasis at the filter frequency";
        open = 0.0 in 0.0, 6.0, "How far the filter opens at the start of a note, in octaves";
        open_decay = 0.25 in 0.01, 4.0 log, "How fast it closes again, in seconds";
        key_follow = 0.0 in -1.0, 1.0, "How much the filter follows the note. 1 is exactly";
        vel_open = 0.0 in 0.0, 4.0, "How much softer notes close the filter, in octaves";
        drive_before = 0.0 in 0.0, 48.0, "Distortion before the filter, in dB";
        drive = 0.0 in 0.0, 48.0, "Distortion after the filter, in dB";
        bass = 0.0 in -18.0, 18.0, "Raises or lowers the body below 150 Hz, in dB";
        middle = 0.0 in -18.0, 18.0, "Raises or lowers the body around 700 Hz, in dB";
        treble = 0.0 in -18.0, 18.0, "Raises or lowers the body above 3000 Hz, in dB";
        low_cut = 20.0 in 20.0, 500.0 log, "Takes everything below this frequency in Hz out of the body. 20 is off";
        sweep_filter = 2.0 in 0.0, 6.0, "How far a note's own sweep moves the filter, in octaves above the cutoff. Notes and steps say with 'sweep' which way and how fast";
        sweep_pitch = 0.0 in 0.0, 24.0, "How far a note's own sweep moves the pitch, in semitones above the note";
        sweep_round = 0.0 in 0.0, 2.0, "Makes each sweep open and close, like a wah. A sweep up then falls back at its end, and a sweep down opens first, over this share of the sweep's own time. 0 is one way only";
        wobble = 0.0 in 0.0, 6.0, "How far wobble 1 moves the filter up and down, in octaves. Its speed is lfo1.steps";
        glide = 0.06 in 0.0, 2.0, "Time to slide from one note to the next, in seconds";
        accent = 0.0 in 0.0, 1.0, "How much louder and brighter accented notes are: marked steps, and notes harder than 0.9";
        accent_decay = 0.12 in 0.01, 1.0 log, "How fast the filter closes on accented notes, in seconds";
        dip = 0.0 in 0.0, 1.0, "How far the bass gets out of the way when the kick hits";
        dip_release = 0.18 in 0.02, 1.0 log, "How long it takes to come back, in seconds";
        level = 0.0 in -36.0, 12.0, "Volume of the whole, in dB";
    }
);

pub const PATTERNS: usize = 16;
pub const MAX_STEPS: usize = 64;

settings!(
    /// How the notes are played.
    #[derive(Copy)]
    LineSettings {
        mode: PlayMode = PlayMode::Notes, "Notes (your notes), Pattern (a held note plays the step pattern, moved to its pitch) or Arp (the held notes one after another, in the rhythm of the pattern)";
        speed: Speed = Speed::S16, "Length of a step: S32, T16, S16, T8, S8, D8, S4, S2 or S1. T is a triplet, D dotted, S1 a bar";
        order: ArpOrder = ArpOrder::Up, "Arp: Up, Down, UpDown, DownUp, Twice (up and down, with the ends twice), Played or Random";
        pick: bool = false, "Pattern: the key chooses the pattern instead of its pitch. C3 is pattern 1, the next key pattern 2";
        ---
        slot = 1.0 in 1.0, 16.0, "Which of the 16 patterns plays. Whole numbers";
        swing = 0.0 in 0.0, 1.0, "Holds back every second step";
        own_tempo = 0.0 in 0.0, 240.0, "Tempo of its own in BPM. Below 40 it follows the song";
        octaves = 1.0 in 1.0, 4.0, "Arp: over how many octaves it runs. Whole numbers";
    }
);

/// One step of a pattern.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    /// Semitones above or below the held note.
    pub pitch: i8,
    /// How much of the step sounds, 0.05 to 1.
    pub length: f32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rest: bool,
    /// Flows into the next step without a new start.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub slide: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub accent: bool,
    /// How many steps of the song it takes to sweep up, or below 0 down.
    #[serde(skip_serializing_if = "no_sweep")]
    pub sweep: f32,
    /// How many semitones it bends away from its pitch by its end.
    #[serde(skip_serializing_if = "no_sweep")]
    pub bend: f32,
    /// How loud it is, 0.05 to 1.
    #[serde(skip_serializing_if = "full")]
    pub loud: f32,
}
fn full(v: &f32) -> bool {
    *v == 1.0
}
fn no_sweep(v: &f32) -> bool {
    *v == 0.0
}
impl Default for Step {
    fn default() -> Self {
        Step { pitch: 0, length: 0.5, rest: false, slide: false, accent: false, sweep: 0.0, bend: 0.0, loud: 1.0 }
    }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Riff {
    pub steps: Vec<Step>,
}
impl Default for Riff {
    fn default() -> Self {
        Riff { steps: vec![Step::default(); 16] }
    }
}
impl Riff {
    pub fn tame(&mut self) {
        self.steps.truncate(MAX_STEPS);
        if self.steps.is_empty() {
            self.steps.push(Step::default());
        }
        for s in &mut self.steps {
            s.pitch = s.pitch.clamp(-36, 36);
            tame(&mut s.length, 0.05, 1.0);
            tame(&mut s.loud, 0.05, 1.0);
            tame(&mut s.sweep, Feel::SWEEP.lo, Feel::SWEEP.hi);
            tame(&mut s.bend, Feel::BEND.lo, Feel::BEND.hi);
        }
    }
    /// Moves every note by this many semitones, keeping those that would leave the range where they are.
    pub fn shift(&mut self, by: i8) {
        for s in &mut self.steps {
            s.pitch = Some(s.pitch + by).filter(|p| p.abs() <= 36).unwrap_or(s.pitch);
        }
    }
    /// As text: a step per word, a number of semitones or `-` for a rest, then `~` for a slide and `!` for
    /// an accent. `^2` sweeps up over two steps and `v0.5` down over half a step.
    /// `/-1` bends down a semitone by the end of the step. A length other than a half follows a colon, and a loudness below 1 an @.
    pub fn text(&self) -> String {
        let one = |s: &Step| {
            let mut t = if s.rest { "-".to_string() } else { s.pitch.to_string() };
            t.extend([(s.slide, '~'), (s.accent, '!')].iter().filter(|x| x.0).map(|x| x.1));
            if s.sweep != 0.0 && !s.rest {
                t += &format!("{}{}", if s.sweep > 0.0 { '^' } else { 'v' }, round(s.sweep.abs()));
            }
            if s.bend != 0.0 && !s.rest {
                t += &format!("/{}", round(s.bend));
            }
            if s.length != 0.5 && !s.rest {
                t += &format!(":{}", round(s.length));
            }
            if s.loud != 1.0 && !s.rest {
                t += &format!("@{}", round(s.loud));
            }
            t
        };
        self.steps.iter().map(one).collect::<Vec<_>>().join(" ")
    }
    pub fn read(text: &str) -> Result<Riff, String> {
        let one = |w: &str| {
            let bad = || format!("'{w}' is not a step. Write semitones or -, then ~ to slide, ! for an accent, ^2 or v2 to sweep up or down over 2 steps, /-1 to bend by semitones, :0.25 for its length, @0.5 for its loudness");
            let (w1, loud) = match w.split_once('@') {
                Some((a, b)) => (a, b.parse().map_err(|_| bad())?),
                None => (w, 1.0),
            };
            let (w0, length) = match w1.split_once(':') {
                Some((a, b)) => (a, b.parse().map_err(|_| bad())?),
                None => (w1, 0.5),
            };
            let (w0, bend) = match w0.split_once('/') {
                Some((a, b)) => (a, b.parse::<f32>().ok().filter(|x| x.abs() <= Feel::BEND.hi).ok_or_else(bad)?),
                None => (w0, 0.0),
            };
            let (w0, sweep) = match w0.split_once(['^', 'v']) {
                Some((a, b)) => {
                    let far = b.parse::<f32>().ok().filter(|x| *x > 0.0 && *x <= Feel::SWEEP.hi).ok_or_else(bad)?;
                    (a, if w0.contains('^') { far } else { -far })
                }
                None => (w0, 0.0),
            };
            let note = w0.trim_end_matches(['~', '!']);
            let marks = &w0[note.len()..];
            let (slide, accent) = (marks.contains('~'), marks.contains('!'));
            let rest = note == "-";
            let pitch = if rest { 0 } else { note.parse().ok().filter(|p: &i8| p.abs() <= 36).ok_or_else(bad)? };
            Ok::<_, String>(Step { pitch, length, rest, slide, accent, sweep, bend, loud })
        };
        let steps = text.split_whitespace().filter(|w| *w != "|").map(one).collect::<Result<Vec<_>, _>>()?;
        if steps.is_empty() || steps.len() > MAX_STEPS {
            return Err(format!("A pattern has 1 to {MAX_STEPS} steps."));
        }
        let mut r = Riff { steps };
        r.tame();
        Ok(r)
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bass {
    #[serde(flatten)]
    pub sound: BassSound,
    pub motion: Links,
    pub line: LineSettings,
    /// Up to 16. A slot without one plays plain notes.
    pub patterns: Vec<Riff>,
    /// Effects on the body, and on the low layer if `fx_sub` is on.
    pub fx: Vec<Slot>,
    /// The channel whose hits push the bass down. Without one it is the first kick drum.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dip_from: Option<usize>,
}

/// These need the rest of the mix, so they stay in the mixer.
pub fn fits(k: FxKind) -> bool {
    !matches!(k, FxKind::Limiter | FxKind::Duck)
}

/// Keeps a chain of effects inside an instrument to what works there.
pub fn tame_chain(fx: &mut Vec<crate::sounds::Slot>) {
    fx.retain(|s| fits(s.effect.kind()));
    crate::sounds::tame_slots(fx);
    fx.iter_mut().for_each(|s| s.effect.be_quick());
}

/// Whether links can turn this knob of the sound. The dip belongs to the mix, not to a note.
pub fn linkable(name: &str) -> bool {
    !name.starts_with("dip") && BassSound::default().knob(name).is_some()
}

impl Bass {
    pub fn riff(&self, slot: usize) -> Option<&Riff> {
        self.patterns.get(slot)
    }
    /// The pattern of a slot, made if it was not there.
    pub fn riff_mut(&mut self, slot: usize) -> &mut Riff {
        let slot = slot.min(PATTERNS - 1);
        if self.patterns.len() <= slot {
            self.patterns.resize_with(slot + 1, Riff::default);
        }
        &mut self.patterns[slot]
    }
    pub fn slot(&self) -> usize {
        (self.line.slot.round() as usize).clamp(1, PATTERNS) - 1
    }
    pub fn set_character(&mut self, c: Character) {
        (self.sound.body_character, self.sound.filter_character, self.sound.drive_character) = (c, c, c);
    }
    /// The one character of all three sections, if they agree.
    pub fn character(&self) -> Option<Character> {
        let s = &self.sound;
        (s.body_character == s.filter_character && s.filter_character == s.drive_character).then_some(s.body_character)
    }

    /// Everything that differs from a new one, by the names an assistant uses.
    pub fn changed(&self) -> Value {
        let base = Bass::default();
        let mut m = changed(&self.sound, &base.sound).as_object().cloned().unwrap_or_default();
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
        if self.dip_from.is_some() {
            m.insert("dip_from".into(), json!(self.dip_from));
        }
        short(Value::Object(m))
    }
    /// Sets what is not a plain number of the sound. Effects are the business of whoever knows them.
    pub fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        fn read<T: serde::de::DeserializeOwned>(k: &str, v: &Value) -> Result<T, String> {
            serde_json::from_value(v.clone()).map_err(|e| format!("'{k}' is not valid: {e}"))
        }
        fn within<T: Serialize + serde::de::DeserializeOwned>(t: &mut T, k: &str, v: &Value) -> Option<Result<(), String>> {
            let mut all = json!(t);
            all.as_object()?.get(k)?;
            all[k] = v.clone();
            Some(read(k, &all).map(|x| *t = x))
        }
        match name {
            "patterns" => Some(read::<Vec<String>>(name, v).and_then(|l| {
                if l.len() > PATTERNS {
                    return Err(format!("There are {PATTERNS} patterns at most."));
                }
                self.patterns = l.iter().map(|t| Riff::read(t)).collect::<Result<_, _>>()?;
                Ok(())
            })),
            "dip_from" => Some(read(name, v).map(|x| self.dip_from = x)),
            "character" => Some(read(name, v).map(|c| self.set_character(c))),
            _ => match name.split_once('.') {
                Some(("line", k)) => within(&mut self.line, k, v),
                Some(("pattern", k)) => {
                    let i = k.parse::<usize>().ok().filter(|i| (1..=PATTERNS).contains(i))?;
                    let named = |t: &str| crate::basses::riff(t).map_or_else(|| Riff::read(t), |r| Ok(r.clone()));
                    let text = v.as_str().map(named).unwrap_or_else(|| Err("A pattern is text".into()));
                    Some(text.map(|r| *self.riff_mut(i - 1) = r))
                }
                Some(_) => self.motion.put(name, v),
                None if name == "links" => {
                    let r = self.motion.put(name, v)?;
                    let stranger = self.motion.links.iter().find(|l| !linkable(&l.to) && !self.motion.moves(&l.to));
                    Some(r.and_then(|_| {
                        stranger.map_or(Ok(()), |l| Err(format!("'{}' is a setting that cannot be linked, or no setting at all.", l.to)))
                    }))
                }
                None => within(&mut self.sound, name, v),
            },
        }
    }
}

impl Settings for Bass {
    fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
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
        self.patterns.truncate(PATTERNS);
        self.patterns.iter_mut().for_each(Riff::tame);
        tame_chain(&mut self.fx);
    }
    fn describe() -> Value {
        let mut m = BassSound::describe().as_object().cloned().unwrap_or_default();
        for (k, v) in LineSettings::describe().as_object().into_iter().flatten() {
            m.insert(format!("line.{k}"), v.clone());
        }
        m.append(&mut motion::Links::describe());
        let mut more = |k: &str, about: &str| m.insert(k.into(), json!({"about": about}));
        more("character", "Sets body_character, filter_character and drive_character together: Clean, Warm, Vintage or Aggressive");
        more("pattern.1", "One of the 16 step patterns, pattern.1 to pattern.16, as text with 1 to 64 steps, such as '0! - 12~ 0:0.25'. A step is semitones from the held note or - for a rest; then ~ slides into the next step, ! is an accent, ^2 sweeps up over 2 steps of the song and v0.5 down over half a step (how far is sweep_filter and sweep_pitch), /-1 bends down a semitone by the end of the step, :0.25 how much of the step sounds (0.5 otherwise), @0.5 how loud it is. Or the name of a ready-made one, from bass_patterns in get_sounds. Plays when line.mode is Pattern or Arp");
        more("patterns", "All patterns as a list of such texts. Replaces them all");
        more("effects", "The effects on the body, in order, as for set_insert: [{kind, on, settings}], with 'slot' to keep one that is there. All kinds but Limiter and Duck. Replaces the whole chain");
        more("dip_from", "The channel whose hits push the bass down by 'dip', or null for the first kick drum");
        let _: &Map<String, Value> = &m;
        Value::Object(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sounds::put_slot;

    #[test]
    fn riffs_read_what_they_write() {
        let t = "0! - 12~ -5~!:0.25 7:1 0~^3:1 5v0.5/-0.5 0/7:1 3:0.25@0.4 5^1@0.7";
        let r = Riff::read(t).unwrap();
        assert_eq!(r.text(), t);
        assert!(r.steps[3].slide && r.steps[3].accent && r.steps[3].pitch == -5 && r.steps[3].length == 0.25);
        assert!(Riff::read("99").is_err() && Riff::read("x").is_err() && Riff::read("0^").is_err() && Riff::read("0v99").is_err() && Riff::read("").is_err());
    }

    #[test]
    fn everything_has_a_name_and_survives_saving() {
        let mut b = Bass::default();
        for (k, v) in [("lfo2.rate", 3.5), ("env6.attack", 0.5), ("macro8", 0.7), ("pad.y", 0.2), ("cutoff", 440.0), ("line.swing", 0.3)] {
            let (x, r) = b.knob(k).unwrap();
            assert!(v >= r.lo && v <= r.hi);
            *x = v;
        }
        b.put("lfo1.shape", &json!("Square")).unwrap().unwrap();
        b.put("filter", &json!("Acid")).unwrap().unwrap();
        b.put("line.mode", &json!("Pattern")).unwrap().unwrap();
        b.put("character", &json!("Warm")).unwrap().unwrap();
        b.put("pattern.3", &json!("0 7 12")).unwrap().unwrap();
        b.put("links", &json!([{"from": "Macro1", "to": "cutoff", "amount": 0.5}])).unwrap().unwrap();
        assert!(b.put("links", &json!([{"from": "Macro1", "to": "nothing", "amount": 0.5}])).unwrap().is_err());
        b.put("links", &json!([{"from": "Macro1", "to": "cutoff", "amount": 0.5}])).unwrap().unwrap();
        assert!(b.put("nothing", &json!(1)).is_none());
        put_slot(&mut b.fx, 0, FxKind::Reverb);
        assert!(b.knob("fx1.reverb_mix").is_some());
        let text = serde_json::to_string(&b).unwrap();
        assert_eq!(serde_json::from_str::<Bass>(&text).unwrap(), b);
        let mut c = b.clone();
        c.tame();
        assert_eq!(b, c);
        assert_eq!(b.patterns.len(), 3);
        // What an assistant reads is enough to make it again.
        let mut again = Bass::default();
        for (k, v) in b.changed().as_object().unwrap() {
            if k != "effects" {
                again.put(k, v).or_else(|| again.knob(k).map(|(x, _)| Ok(*x = v.as_f64().unwrap() as f32))).unwrap().unwrap();
            }
        }
        again.fx = b.fx.clone();
        assert_eq!(again, b);
    }
}
