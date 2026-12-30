//! Loudness: evens out, tightens and raises a sound. A gate, the starts and tails of hits, bass, middle and
//! treble apart, the whole together, a soft clipper, a loudness to aim for, and a limiter that nothing passes.

use crate::bass::Character;
use crate::model::INSERTS;
use crate::moves::{Drawn, Moves};
use crate::parts::{Extra, Parts, large, parts};
use crate::sounds::{Range, Settings, choices, settings, tame};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

choices!(Look { Off "At once", Short "2 ms early", Long "10 ms early" });
choices!(Heard { On "Heard", Mute "Muted", Solo "Alone" });
choices!(Measure { Peak "Peaks", Average "Average" });
choices!(Rule { Knobs "Knobs", Drawn "Drawn" });
choices!(Grade { S12 "12 dB", S24 "24 dB" });
choices!(Edge { Sharp "Sharp", Medium "Medium", Soft "Soft" });

settings!(
    #[derive(Copy)]
    Whole {
        look: Look = Look::Off, "Lets every compressor act before a peak arrives: Off, Short (2 ms) or Long (10 ms). The sound comes out later by that, which the app evens out";
        fine: bool = false, "Works out the soft clipping at twice the rate, which is cleaner in the treble and takes more computer power";
        even: bool = false, "Keeps the result as loud as the sound that comes in, to judge the tone without being fooled by loudness. It then can go over the ceiling of the limiter, so switch it off for the final song";
        key_from: usize = 0, "The insert that the compressors and the gate with 'key' listen to, for ducking: the number of the kick's insert, for example. 0 is the sound itself";
        ---
        input = 0.0 in -36.0, 36.0, "Volume going in, in dB. More of it reaches the thresholds more often";
        low_cut = 10.0 in 10.0, 200.0 log, "Takes out rumble below this frequency in Hz, 12 dB per octave, because it uses up loudness that nobody hears. 10 is off";
        mix = 1.0 in 0.0, 1.0, "How much of the result to use. Below 1 the original comes along, which keeps its punch: parallel compression. The limiter still holds both";
        level = 0.0 in -36.0, 24.0, "Volume coming out, in dB";
    }
);
settings!(
    #[derive(Copy)]
    Gate {
        on: bool = false, "Turns down what is quiet, such as hiss and bleed between hits";
        key: bool = false, "Listens to the insert 'key_from' instead of the sound itself, so that another track opens it";
        ---
        threshold = -45.0 in -90.0, 0.0, "Below this volume it closes, in dB";
        back = 4.0 in 0.0, 24.0, "It only closes this many dB below where it opens, so that it does not flutter";
        floor = -60.0 in -60.0, 0.0, "How far it turns down when closed, in dB. -60 is silent, 0 is off";
        attack = 0.001 in 0.0001, 0.2 log, "How fast it opens, in seconds";
        hold = 0.03 in 0.0, 1.0, "Stays open this long after the last loud moment, in seconds";
        release = 0.1 in 0.005, 4.0 log, "How fast it closes, in seconds";
        low_cut = 20.0 in 20.0, 5000.0 log, "Does not listen below this frequency in Hz. 20 is off";
        high_cut = 20000.0 in 100.0, 20000.0 log, "Does not listen above this frequency in Hz. 20000 is off";
    }
);
settings!(
    #[derive(Copy)]
    Punch {
        on: bool = false, "Changes the start and the tail of each hit, however loud it is";
        attack_shape: Edge = Edge::Medium, "How long a start is: Sharp (only the click), Medium or Soft (the whole body of the hit)";
        release_shape: Edge = Edge::Medium, "How long a tail is: Sharp (right after the hit), Medium or Soft (long into the room)";
        ---
        attack = 0.0 in -24.0, 24.0, "Up to how many dB the start of each hit gets louder, or quieter below 0";
        release = 0.0 in -24.0, 24.0, "Up to how many dB the tail gets louder, or quieter below 0";
        split = 20.0 in 20.0, 1000.0 log, "Leaves what is below this frequency in Hz alone, such as a sub bass. 20 works on everything";
        low_level = 0.0 in -60.0, 12.0, "Volume of the part that is left alone, in dB";
        high_level = 0.0 in -60.0, 12.0, "Volume of the part that is changed, in dB";
        drive = 0.0 in 0.0, 24.0, "Warm distortion of the changed part, in dB";
    }
);
settings!(
    #[derive(Copy)]
    Split {
        on: bool = false, "Works on bass, middle and treble apart, with 'low', 'middle' and 'high'";
        low_slope: Grade = Grade::S24, "How sharply bass and middle are parted: S12 or S24 dB per octave";
        high_slope: Grade = Grade::S24, "The same for middle and treble";
        linear: bool = false, "Parts them without shifting anything in time, always sharply. For a finished song. The sound comes out 11 ms later, which the app evens out";
        ---
        low = 120.0 in 20.0, 2000.0 log, "Where the bass ends, in Hz";
        high = 2500.0 in 200.0, 16000.0 log, "Where the treble begins, in Hz";
        mix = 1.0 in 0.0, 1.0, "How much of the three parts' work to use, before the rest of the effect";
    }
);
settings!(
    /// A compressor with everything around it.
    #[derive(Copy)]
    Grip {
        on: bool = false, "Switches the compressor on or off. The volume, rounding and width of the part work without it";
        hear: Heard = Heard::On, "On, Mute or Solo, to hear one part alone. Set it back to On afterwards";
        character: Character = Character::Clean, "Clean: exact. Warm: lets go slowly at the end, as a light-controlled machine does, with a round tone. Vintage: grips harder the louder it gets, as valves do. Aggressive: jumps at peaks and roughens them";
        rule: Rule = Rule::Knobs, "Knobs: threshold, ratio and knee. Drawn: the drawn curve decides how loud comes out";
        measure: Measure = Measure::Peak, "Peak looks at the highest moments, Average at how loud it seems";
        smart: bool = false, "Lets go fast after a short peak and slowly after a long loud part, so that it does not pump";
        key: bool = false, "Listens to the insert 'key_from' instead of the sound itself";
        ---
        input = 0.0 in -36.0, 36.0, "Volume going into the part, in dB";
        threshold = -18.0 in -60.0, 0.0, "Above this volume it grips, in dB";
        ratio = 3.0 in 0.4, 30.0 log, "How strongly. 3 lets a third of what is above through, 30 nearly nothing. Below 1 makes loud parts louder still";
        knee = 6.0 in 0.0, 30.0, "How gradually it begins, in dB around the threshold. 0 is sudden";
        attack = 0.01 in 0.0001, 0.4 log, "How fast it grips, in seconds: the time for two thirds of the way";
        attack_curve = 1.0 in 1.0, 8.0, "Shape of that: 1 at once and then slower, 8 begins gently";
        release = 0.12 in 0.001, 4.0 log, "How fast it lets go, in seconds: the time for two thirds of the way";
        release_curve = 1.0 in 1.0, 8.0, "Shape of that: 1 at once and then slower, 8 begins gently";
        release_late = 0.0 in 0.0, 4.0, "Makes the second half of letting go take this long, in seconds. 0 is off";
        sustain = 0.0 in 0.0, 1.0, "Peak: holds on this long after each peak. Average: looks at this much of the past, at least 10 ms. In seconds";
        most = 60.0 in 0.0, 60.0, "Never turns down by more than this, in dB";
        lift = 0.0 in 0.0, 24.0, "Up to how many dB what is quiet gets louder: upward compression, for a dense sound";
        lift_below = -36.0 in -60.0, 0.0, "Below this volume it gets louder, in dB";
        link = 1.0 in 0.0, 1.0, "1 turns both sides down together, so that nothing wanders. 0 treats each by itself";
        low_cut = 20.0 in 20.0, 5000.0 log, "Does not listen below this frequency in Hz, so that the bass does not push the rest down. 20 is off";
        high_cut = 20000.0 in 100.0, 20000.0 log, "Does not listen above this frequency in Hz. 20000 is off";
        gain = 0.0 in -60.0, 30.0, "Volume afterwards, in dB. -60 is off";
        soft = 0.0 in -36.0, 0.0, "From this volume up the wave is rounded off, in dB: gentle distortion. 0 is off";
        top = 0.0 in -36.0, 12.0, "The rounded wave never gets higher than this, in dB. The closer to 'soft', the harsher";
        uneven = 0.0 in 0.0, 1.0, "0 rounds both halves of the wave alike, 1 only the upper, which is warmer";
        width = 1.0 in 0.0, 2.0, "Width of the part: 0 is mono, 1 as it is, 2 twice as wide";
        mix = 1.0 in 0.0, 1.0, "How much of the compression to use";
    }
);
settings!(
    #[derive(Copy)]
    Aim {
        on: bool = false, "Slowly turns the volume so that the song reaches a certain loudness by itself. Needs a few seconds after the start";
        ---
        loud = -14.0 in -36.0, -5.0, "The loudness to reach, in LUFS, the measure of streaming services. -14 is what most of them play, -8 is a loud club song, -20 is calm";
        speed = 4.0 in 0.5, 30.0 log, "How long it takes to get there, in seconds";
        most = 12.0 in 0.0, 24.0, "It never turns up or down by more than this, in dB";
    }
);
settings!(
    #[derive(Copy)]
    Clip {
        on: bool = false, "Rounds off the peaks, which makes room for more loudness. Drums stay punchier than with a limiter";
        character: Character = Character::Clean, "Clean: both halves of the wave alike. Warm: one half sooner. Vintage: gives way more under long loudness. Aggressive: folds the very peaks back";
        ---
        drive = 0.0 in -12.0, 36.0, "Volume before it, in dB";
        threshold = -6.0 in -36.0, 0.0, "From this volume up it rounds, in dB";
        ceiling = 0.0 in -36.0, 0.0, "Nothing gets higher than this, in dB";
        shape = 0.3 in 0.0, 1.0, "How it gets there: 0 soft, 1 straight up and then flat";
        gain = 0.0 in -36.0, 24.0, "Volume afterwards, in dB";
        mix = 1.0 in 0.0, 1.0, "How much of the rounded sound to use";
    }
);
settings!(
    #[derive(Copy)]
    Limit {
        on: bool = false, "The last thing in a loud song: nothing passes the ceiling. The sound comes out 5 ms later, which the app evens out";
        character: Character = Character::Clean, "Clean: exact. Warm: lets go slowly at the end. Vintage: also rounds what comes close to the ceiling. Aggressive: lets go fast, dense and loud";
        between: bool = true, "Also catches peaks between the samples, which players and MP3 files would bring out";
        smart: bool = true, "Lets go fast after a short peak and slowly after a long loud part";
        ---
        gain = 0.0 in -12.0, 36.0, "Volume before the limiter, in dB. This is what makes a song louder";
        ceiling = -1.0 in -36.0, 12.0, "The highest peak that comes out, in dB. -1 is safe for streaming, 12 is off";
        soft = 0.0 in -24.0, 0.0, "From this many dB below the ceiling the wave is rounded off first. 0 is off";
        attack = 0.0015 in 0.0001, 0.0045 log, "How early it begins to turn down before a peak, in seconds. Shorter is louder and rougher";
        attack_curve = 4.0 in 1.0, 8.0, "Shape of that: 1 straight down, 8 begins and ends gently";
        release = 0.08 in 0.001, 2.0 log, "How fast it comes back, in seconds: the time for two thirds of the way";
        release_curve = 1.0 in 1.0, 8.0, "Shape of that: 1 at once and then slower, 8 begins gently";
        sustain = 0.0 in 0.0, 1.0, "Stays down this long after each peak, in seconds. Less distortion of a bass, but less loud";
        link = 1.0 in 0.0, 1.0, "1 turns both sides down together. 0 treats each by itself";
    }
);

parts!(
    /// Every number that can be turned, linked and automated.
    LoudSound {
        whole: Whole;
        one {
            gate: Gate, "Closes when it is quiet. Comes first";
            punch: Punch, "The start and the tail of each hit";
            split: Split, "Where bass, middle and treble are parted";
            low: Grip, "The bass, if split.on";
            middle: Grip, "The middle, if split.on";
            high: Grip, "The treble, if split.on";
            comp: Grip, "The compressor for the whole sound, after the three parts";
            clip: Clip, "A soft clipper";
            aim: Aim, "A loudness to aim for";
            limit: Limit, "The limiter. Comes last";
        }
        many {}
    }
);
impl Default for LoudSound {
    fn default() -> Self {
        LoudSound {
            whole: Whole::default(),
            gate: Gate::default(),
            punch: Punch::default(),
            split: Split::default(),
            low: Grip::default(),
            middle: Grip::default(),
            high: Grip::default(),
            comp: Grip { on: true, ..Grip::default() },
            clip: Clip::default(),
            aim: Aim::default(),
            limit: Limit::default(),
        }
    }
}

/// The names of the four parts with a compressor, in the order they run.
pub const GRIPS: [&str; 4] = ["low", "middle", "high", "comp"];
/// The drawn curves, for the same four: how loud comes in, from left to right, and how loud goes out, both from
/// -60 to 0 dB.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Curves(pub [Drawn; 4]);
pub fn straight() -> Drawn {
    Drawn::read("0:0 1:1").expect("a straight line")
}
impl Default for Curves {
    fn default() -> Self {
        Curves(std::array::from_fn(|_| straight()))
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Loudness {
    pub sound: LoudSound,
    pub curves: Curves,
    pub motion: Moves,
}
pub fn linkable(name: &str) -> bool {
    LoudSound::default().knob(name).is_some()
}
impl LoudSound {
    pub fn grip(&mut self, i: usize) -> &mut Grip {
        [&mut self.low, &mut self.middle, &mut self.high, &mut self.comp].into_iter().nth(i.min(3)).expect("one of four")
    }
}

impl Loudness {
    /// How many frames late the sound comes out.
    pub fn lateness(&self) -> usize {
        crate::dsp::loudness::lateness(&self.sound)
    }
    /// For inside an instrument: nothing late, and no other track to listen to. The clipper stands in for the
    /// limiter.
    pub fn be_quick(&mut self) {
        let s = &mut self.sound;
        (s.whole.look, s.whole.fine, s.split.linear, s.whole.key_from) = (Look::Off, false, false, 0);
        if s.limit.on {
            let ceiling = s.limit.ceiling.min(0.0);
            if !s.clip.on {
                s.clip = Clip { on: true, threshold: (ceiling - 3.0).max(-36.0), ceiling, drive: s.limit.gain, ..Clip::default() };
            }
            s.limit.on = false;
        }
    }
    /// The insert it listens to besides its own.
    pub fn key(&self) -> Option<usize> {
        let s = &self.sound;
        let bands = s.split.on && [&s.low, &s.middle, &s.high].iter().any(|g| g.on && g.key);
        (s.whole.key_from > 0 && (bands || s.comp.on && s.comp.key || s.gate.on && s.gate.key)).then_some(s.whole.key_from)
    }
}
fn curve_name(name: &str) -> Option<usize> {
    let head = name.strip_suffix(".curve")?;
    GRIPS.iter().position(|g| *g == head)
}
impl Extra for Loudness {
    fn put_own(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        if name == "key_from" {
            return Some(match v.as_u64().filter(|n| *n < INSERTS as u64) {
                Some(n) => {
                    self.sound.whole.key_from = n as usize;
                    Ok(())
                }
                None => Err(format!("'key_from' must be an insert from 0 to {}", INSERTS - 1)),
            });
        }
        let i = curve_name(name)?;
        let text = v.as_str().ok_or_else(|| format!("'{name}' is a curve as text"));
        let read = text.and_then(|t| crate::effects::pattern(t).cloned().map_or_else(|| Drawn::read(t), Ok));
        Some(read.map(|d| self.curves.0[i] = d))
    }
    fn tame_own(&mut self) {
        self.curves.0.iter_mut().for_each(Drawn::tame);
        self.sound.whole.key_from = self.sound.whole.key_from.min(INSERTS - 1);
    }
    fn changed_own(&self, m: &mut Map<String, Value>) {
        for (g, d) in GRIPS.iter().zip(&self.curves.0) {
            if *d != straight() {
                m.insert(format!("{g}.curve"), json!(d.text()));
            }
        }
    }
    fn describe_own(m: &mut Map<String, Value>) {
        m.insert("comp.curve".into(), json!({"about": "The curve that rule Drawn follows, as text: how loud comes in, then ':' and how loud goes out, both 0 for -60 dB to 1 for 0 dB. '0:0 1:1' changes nothing, '0:0 0.7:0.7 1:0.8' presses what is loud, '0:0.3 0.5:0.6 1:0.9' also lifts what is quiet. There are low.curve, middle.curve and high.curve as well"}));
    }
    fn owns_own(name: &str) -> bool {
        curve_name(name).is_some()
    }
    fn characters(&mut self) -> Vec<&mut Character> {
        let s = &mut self.sound;
        vec![&mut s.comp.character, &mut s.low.character, &mut s.middle.character, &mut s.high.character, &mut s.clip.character, &mut s.limit.character]
    }
}
large!(Loudness, LoudSound, "Sets the character of the compressors, the clipper and the limiter together: Clean, Warm, Vintage or Aggressive");
