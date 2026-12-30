//! Distortion: three stages of dirt with a curve to draw, digital damage, five pedals, an amplifier and its
//! speaker box, overtones that carry a bass to small speakers, and movement for all of it.

use crate::bass::Character;
use crate::moves::{Drawn, Moves};
use crate::parts::{Extra, Parts, large, parts};
use crate::sounds::{Filter, Range, Settings, choices, round, settings, tame};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

pub const STAGES: usize = 3;
pub const PEDALS: usize = 5;
/// The frequencies of the eight sliders, in Hz.
pub const SLIDERS: [f32; 8] = [60.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];

choices!(Quality { Plain "Plain", Twice "Twice", Four "4 times", Eight "8 times" });
choices!(
    /// How a stage bends the wave.
    Dirt {
        Soft "Soft", Hard "Hard", Valve "Valve", Tape "Tape", Diode "Diode", Fuzz "Fuzz", Fold "Fold", Sine "Sine fold", Rectify "Octave up",
        Drawn "Drawn curve",
    }
);
choices!(Way { Row "In a row", Side "Side by side" });
choices!(Heard { All "Everything", Dirt "Only the dirty part", Clean "Only the clean part" });
choices!(Steps { Even "Even steps", Fine "Finer when quiet" });
choices!(Pair { Free "Each its own", Equal "The same", Double "Twice as long", Half "Half as long" });
choices!(Place { Before "Before the damage", After "After the damage" });
choices!(Pedal {
    Overdrive "Overdrive", Tube "Tube drive", Chorus "Chorus", Flanger "Flanger", Phaser "Phaser", Room "Room", Echo "Echo", Gate "Noise gate",
    Tone "Equalizer", Compressor "Compressor", Wobble "Wobble",
});
choices!(AmpKind { Clean "Clean", Crunch "Crunch", Lead "Lead", Bass "Bass" });
choices!(Box_ {
    Small "Small combo", Open "Open back", Closed "Four in a closed box", Bass "Bass box", Radio "Kitchen radio", Horn "Megaphone",
});

settings!(
    #[derive(Copy)]
    Whole {
        quality: Quality = Quality::Twice, "Plain, Twice, Four or Eight: how much finer than the song the distortion is worked out. More is cleaner in the treble and takes more computer power. Twice and more make the sound 31 to 55 samples late, which the app evens out";
        even: bool = true, "Keeps the result as loud as the sound that comes in, whatever is turned, so that only the tone changes. Off gives the raw volume";
        centre: bool = true, "Takes out the constant offset that uneven distortion leaves in the wave";
        ---
        input = 0.0 in -36.0, 36.0, "Volume going in, in dB. More of it is more distortion";
        level = 0.0 in -36.0, 24.0, "Volume coming out, in dB";
        mix = 1.0 in 0.0, 1.0, "How much of the distorted sound to use. 0 is only the original";
    }
);
settings!(
    #[derive(Copy)]
    Lift {
        on: bool = false, "Makes overtones of the low bass, so that small speakers and phones let you hear it";
        ---
        from = 120.0 in 40.0, 400.0 log, "Overtones are made of what is below this frequency, in Hz";
        amount = -6.0 in -60.0, 12.0, "Volume of the overtones in dB. -60 is off";
        colour = 0.4 in 0.0, 1.0, "0 is an octave above, round. 1 is an octave and a fifth above, more nasal";
        top = 1200.0 in 200.0, 8000.0 log, "No overtones above this frequency, in Hz";
        keep = 0.0 in -60.0, 0.0, "What stays of the low bass itself, in dB. -60 takes it out";
    }
);
settings!(
    #[derive(Copy)]
    Before {
        ---
        low_cut = 20.0 in 20.0, 2000.0 log, "Takes out what is below, in Hz, so that bass does not muddy the distortion. 20 is off";
        high_cut = 20000.0 in 200.0, 20000.0 log, "Takes out what is above, in Hz. 20000 is off";
        bass = 0.0 in -36.0, 24.0, "Raises or lowers the bass before the distortion, in dB";
        bass_from = 200.0 in 40.0, 1000.0 log, "Where that begins, in Hz";
        treble = 0.0 in -36.0, 24.0, "Raises or lowers the treble before the distortion, in dB. Less is smoother, more is fizzier";
        treble_from = 2000.0 in 300.0, 12000.0 log, "Where that begins, in Hz";
    }
);
settings!(
    #[derive(Copy)]
    Bands {
        on: bool = false, "Distorts only what lies between two frequencies and leaves the rest clean. Keeps a bass solid under the dirt";
        hear: Heard = Heard::All, "All, or only Dirt or Clean, to find the right place. Set it back to All afterwards";
        ---
        low = 120.0 in 20.0, 2000.0 log, "Clean below this frequency, in Hz";
        high = 9000.0 in 200.0, 20000.0 log, "Clean above this frequency, in Hz";
        low_level = 0.0 in -60.0, 12.0, "Volume of the clean bass in dB. -60 is off";
        high_level = 0.0 in -60.0, 12.0, "Volume of the clean treble in dB. -60 is off";
    }
);
settings!(
    #[derive(Copy)]
    Stage {
        on: bool = false, "Switches the stage on or off";
        kind: Dirt = Dirt::Soft, "Soft (rounds off), Hard (cuts flat), Valve (uneven, as an old amplifier), Tape (rounds off and dulls what is loud), Diode (gives way early, as an overdrive pedal), Fuzz (nearly a square), Fold (peaks turn back down, metallic), Sine (folds round, like glass), Rectify (adds the octave above) or Drawn (the curve that is drawn)";
        character: Character = Character::Clean, "How it is worked out. Clean: only the shape. Warm: with the octave above and a softer top. Vintage: gives way under loud sound and comes back slowly. Aggressive: the treble bites first";
        way: Way = Way::Row, "Row: works on what the stage before gives. Side: works on the sound that comes in, and is added to the others";
        boost: bool = false, "Pushes 40 dB, a hundred times, harder. For a single, thin sound";
        ---
        drive = 0.0 in 0.0, 60.0, "How hard the sound is pushed, in dB. 0 is no distortion, except for Drawn";
        threshold = 0.0 in -48.0, 0.0, "The volume the sound cannot go over, in dB. Distortion begins below it, so lower means more";
        bias = 0.0 in -1.0, 1.0, "Pushes the wave off its middle, so that one half distorts sooner. Adds even overtones";
        tone = 20000.0 in 200.0, 20000.0 log, "Takes out what is above, after this stage, in Hz. 20000 is off";
        mix = 1.0 in 0.0, 1.0, "How much of the distorted sound to use";
        level = 0.0 in -60.0, 24.0, "Volume of the stage in dB. -60 is off";
    }
);
settings!(
    #[derive(Copy)]
    Damage {
        on: bool = false, "Switches digital damage on: the sound of early samplers, phones and broken files";
        steps: Steps = Steps::Even, "Even, or Fine: smaller steps for quiet sound, as in old samplers and telephones, so that tails stay clean";
        punch_link: Pair = Pair::Free, "Ties the length of the held part to the length of the untouched one: Free, Equal, Double or Half";
        ---
        bits = 24.0 in 1.0, 24.0, "How many bits each value has. 24 is untouched, 12 an old sampler, 8 an old game, 4 is rough, 1 only up, down or nothing";
        rate = 48000.0 in 100.0, 48000.0 log, "How many values a second, in Hz. 48000 is untouched, 11025 dull and gritty, 2000 broken";
        jitter = 0.0 in 0.0, 1.0, "How unevenly those values are taken, which adds hiss around each tone";
        errors = 0.0 in 0.0, 1.0, "Broken data: how often a value is wrong. Crackles, then roars";
        punch_keep = 0.05 in 0.0005, 1.0 log, "The sound passes for this many seconds, before a part of it is held";
        punch_hold = 0.05 in 0.0005, 1.0 log, "The sound is held at one value for this many seconds";
        punch = 0.0 in 0.0, 1.0, "How strongly those parts are held. 0 is off";
        mix = 1.0 in 0.0, 1.0, "How much of the damaged sound to use";
    }
);
settings!(
    #[derive(Copy)]
    Tone {
        on: bool = false, "Switches the filter on or off";
        kind: Filter = Filter::Low, "Low, Band, High or Notch";
        steep: bool = false, "Twice as steep, 24 dB per octave";
        place: Place = Place::After, "Before or After the digital damage";
        ---
        cutoff = 2500.0 in 20.0, 20000.0 log, "Filter frequency in Hz";
        resonance = 0.0 in 0.0, 1.0, "Emphasis at the filter frequency";
    }
);
settings!(
    #[derive(Copy)]
    Stomp {
        on: bool = false, "The switch of the pedal";
        kind: Pedal = Pedal::Overdrive, "Overdrive, Tube, Chorus, Flanger, Phaser, Room, Echo, Gate, Tone (an equalizer), Compressor or Wobble. Each uses only some of the settings, named in their descriptions";
        ---
        drive = 18.0 in 0.0, 60.0, "Overdrive, Tube: how hard it is pushed, in dB";
        low_cut = 20.0 in 20.0, 2000.0 log, "Overdrive, Tube, Room, Echo: takes out what is below, in Hz. 20 is off";
        high_cut = 20000.0 in 500.0, 20000.0 log, "Overdrive, Tube, Room, Echo, Flanger: takes out what is above, in Hz. 20000 is off";
        low = 0.0 in -18.0, 18.0, "Tone, Overdrive: below 200 Hz, in dB";
        middle = 0.0 in -18.0, 18.0, "Tone, Overdrive: around 600 Hz, in dB. Below 0 is hollow";
        treble = 0.0 in -18.0, 18.0, "Tone, Overdrive: around 1800 Hz, in dB";
        high = 0.0 in -18.0, 18.0, "Tone, Overdrive: above 5000 Hz, in dB";
        rate = 0.8 in 0.02, 20.0 log, "Chorus, Flanger, Phaser, Wobble: speed in Hz";
        depth = 0.5 in 0.0, 1.0, "Chorus, Flanger, Phaser: how far it moves";
        freq = 700.0 in 50.0, 8000.0 log, "Phaser: the middle of its movement, in Hz";
        feedback = 0.3 in -0.95, 0.95, "Flanger, Phaser, Echo: how much comes round again. For Echo, how many repeats";
        time = 0.3 in 0.01, 1.0 log, "Echo: seconds between the repeats";
        decay = 1.2 in 0.1, 10.0 log, "Room: seconds until it is silent";
        threshold = -40.0 in -80.0, 0.0, "Gate: silent below this volume, in dB. Compressor: holds down what is above";
        ratio = 4.0 in 1.0, 20.0, "Compressor: how strongly. 4 lets a quarter of what is above through";
        attack = 0.005 in 0.0001, 0.5 log, "Gate, Compressor: how fast it opens or grips, in seconds";
        release = 0.12 in 0.005, 4.0 log, "Gate, Compressor: how fast it closes or lets go, in seconds";
        pitch = 0.0 in 0.0, 100.0, "Wobble: of the pitch, in cents. 100 is a semitone";
        shake = 0.0 in 0.0, 1.0, "Wobble: of the volume";
        swing = 0.0 in 0.0, 1.0, "Wobble: from left to right";
        mix = 0.5 in 0.0, 1.0, "Chorus, Flanger, Phaser, Room, Echo: how much of it";
        level = 0.0 in -60.0, 24.0, "Volume of the pedal in dB. -60 is off";
    }
);
settings!(
    #[derive(Copy)]
    Amp {
        on: bool = false, "Switches the amplifier on or off";
        kind: AmpKind = AmpKind::Crunch, "Clean, Crunch (breaks up when played hard), Lead (long, singing distortion) or Bass (firm lows)";
        character: Character = Character::Warm, "How its valves are worked out: Clean, Warm, Vintage or Aggressive";
        ---
        gain = 12.0 in 0.0, 60.0, "How hard the first valves are pushed, in dB";
        bass = 0.0 in -15.0, 15.0, "Bass in dB, around 100 Hz";
        middle = 0.0 in -15.0, 15.0, "Middle in dB, around 650 Hz";
        treble = 0.0 in -15.0, 15.0, "Treble in dB, above 2500 Hz";
        presence = 0.0 in -15.0, 15.0, "The edge around 4500 Hz, after the power valves, in dB";
        power = 0.0 in 0.0, 36.0, "How hard the power valves are pushed, in dB. Thick, and it gives way when hit";
    }
);
settings!(
    #[derive(Copy)]
    Speaker {
        on: bool = false, "Switches the speaker box on or off. It takes the harsh top off distortion";
        kind: Box_ = Box_::Closed, "Small (a small combo), Open (open back, airy), Closed (four in a closed box, heavy), Bass (a large bass box), Radio (a kitchen radio) or Horn (a megaphone). Worked out, not recorded";
        ---
        size = 1.0 in 0.5, 2.0 log, "Size against the real one. 2 is twice as large and deeper";
        edge = 0.3 in 0.0, 1.0, "Where the microphone points: 0 at the middle, bright, 1 at the edge, dark";
        distance = 0.03 in 0.01, 3.0 log, "How far away the microphone stands, in metres. Near is full in the bass, far is thin with the floor in it";
        mix = 1.0 in 0.0, 1.0, "How much goes through the box";
    }
);
settings!(
    #[derive(Copy)]
    Sliders {
        on: bool = false, "Switches the eight sliders on or off";
        ---
        b1 = 0.0 in -18.0, 18.0, "60 Hz, in dB";
        b2 = 0.0 in -18.0, 18.0, "125 Hz, in dB";
        b3 = 0.0 in -18.0, 18.0, "250 Hz, in dB";
        b4 = 0.0 in -18.0, 18.0, "500 Hz, in dB";
        b5 = 0.0 in -18.0, 18.0, "1000 Hz, in dB";
        b6 = 0.0 in -18.0, 18.0, "2000 Hz, in dB";
        b7 = 0.0 in -18.0, 18.0, "4000 Hz, in dB";
        b8 = 0.0 in -18.0, 18.0, "8000 Hz, in dB";
    }
);
impl Sliders {
    pub fn all(&self) -> [f32; 8] {
        [self.b1, self.b2, self.b3, self.b4, self.b5, self.b6, self.b7, self.b8]
    }
}
settings!(
    #[derive(Copy)]
    After {
        ---
        low_cut = 20.0 in 20.0, 2000.0 log, "Takes out what is below, after everything, in Hz. 20 is off";
        high_cut = 20000.0 in 200.0, 20000.0 log, "Takes out what is above, after everything, in Hz. Lower for less harshness. 20000 is off";
    }
);
parts!(
    /// Every number that can be turned, linked and automated.
    DirtSound {
        whole: Whole;
        one {
            lift: Lift, "Overtones of the low bass";
            before: Before, "Tone before the distortion, which decides what distorts most";
            bands: Bands, "Which part of the sound gets distorted";
            digital: Damage, "Digital damage, after the three stages";
            filter: Tone, "A filter before or after the digital damage";
            amp: Amp, "An amplifier, after the pedals";
            cabinet: Speaker, "The speaker box after it";
            sliders: Sliders, "Eight sliders for the tone of the result";
            after: After, "The last tone controls";
        }
        many {
            drive: [Stage; STAGES], "A stage of distortion";
            pedal: [Stomp; PEDALS], "A pedal. They run from 1 to 5, after the digital damage and before the amplifier";
        }
    }
);
impl Default for DirtSound {
    fn default() -> Self {
        let mut drive = [Stage::default(); STAGES];
        drive[0].on = true;
        DirtSound {
            whole: Whole::default(),
            lift: Lift::default(),
            before: Before::default(),
            bands: Bands::default(),
            digital: Damage::default(),
            filter: Tone::default(),
            amp: Amp::default(),
            cabinet: Speaker::default(),
            sliders: Sliders::default(),
            after: After::default(),
            drive,
            pedal: [Stomp::default(); PEDALS],
        }
    }
}

/// The drawn curve: how loud comes in, from left to right, and how loud goes out, upwards.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Bent {
    /// For the upper half of the wave, or for both.
    pub up: Drawn,
    /// For the lower half, if it has its own.
    pub down: Option<Drawn>,
    /// Rounds its corners off, 0 to 1.
    pub smooth: f32,
}
pub fn straight() -> Drawn {
    Drawn::read("0:0 1:1").expect("a straight line")
}
impl Default for Bent {
    fn default() -> Self {
        Bent { up: straight(), down: None, smooth: 0.0 }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Distortion {
    pub sound: DirtSound,
    pub curve: Bent,
    pub motion: Moves,
}
pub fn linkable(name: &str) -> bool {
    DirtSound::default().knob(name).is_some()
}

impl Distortion {
    /// How many frames late the sound comes out.
    pub fn lateness(&self) -> usize {
        crate::dsp::distortion::LATE[self.sound.whole.quality as usize]
    }
}
impl Extra for Distortion {
    fn put_own(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        let k = name.strip_prefix("curve.")?;
        let read = |t: &str| crate::effects::pattern(t).cloned().map_or_else(|| Drawn::read(t), Ok);
        let text = v.as_str().ok_or_else(|| format!("'{name}' is a curve as text"));
        Some(match k {
            "up" => text.and_then(read).map(|d| self.curve.up = d),
            "down" if v.as_str().is_none_or(|t| t.trim().is_empty()) && !v.is_number() => {
                self.curve.down = None;
                Ok(())
            }
            "down" => text.and_then(read).map(|d| self.curve.down = Some(d)),
            "smooth" => match v.as_f64().filter(|n| (0.0..=1.0).contains(n)) {
                Some(n) => {
                    self.curve.smooth = n as f32;
                    Ok(())
                }
                None => Err("'curve.smooth' must be from 0 to 1".into()),
            },
            _ => return None,
        })
    }
    fn tame_own(&mut self) {
        self.curve.up.tame();
        self.curve.down.iter_mut().for_each(Drawn::tame);
        tame(&mut self.curve.smooth, 0.0, 1.0);
    }
    fn changed_own(&self, m: &mut Map<String, Value>) {
        if self.curve.up != straight() {
            m.insert("curve.up".into(), json!(self.curve.up.text()));
        }
        if let Some(d) = &self.curve.down {
            m.insert("curve.down".into(), json!(d.text()));
        }
        if self.curve.smooth != 0.0 {
            m.insert("curve.smooth".into(), json!(self.curve.smooth));
        }
    }
    fn describe_own(m: &mut Map<String, Value>) {
        let mut put = |k: &str, v: Value| m.insert(k.into(), v);
        put("curve.up", json!({"about": "The curve that a stage of kind Drawn follows, as text: how loud goes in, 0 to 1, then ':' and how loud comes out, 0 to 1. '0:0 1:1' changes nothing, '0:0 0.3:0.8 1:1' lifts what is quiet, '0:0 0.5:0.5 1:0.5' cuts off at half. ~0.5 behind a point bends the line to the next, _ makes a step"}));
        put("curve.down", json!({"about": "The same for the lower half of the wave, so that the halves differ. Empty text or null uses curve.up for both"}));
        put("curve.smooth", json!({"default": 0, "from": 0, "to": 1, "about": "Rounds off the corners of the drawn curve"}));
    }
    fn owns_own(name: &str) -> bool {
        ["curve.up", "curve.down", "curve.smooth"].contains(&name)
    }
    fn characters(&mut self) -> Vec<&mut Character> {
        let s = &mut self.sound;
        s.drive.iter_mut().map(|d| &mut d.character).collect()
    }
}
large!(Distortion, DirtSound, "Sets the character of the three stages together: Clean, Warm, Vintage or Aggressive");
