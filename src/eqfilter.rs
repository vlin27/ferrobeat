//! EQ and filters: a tone curve with eight bands, a split into bass, middle and treble, curves to draw by
//! hand, eight filters to connect, and movement for all of it.

use crate::bass::Character;
use crate::moves::{Moves, numbered, put_changed, put_field};
use crate::sounds::{Range, Settings, changed, choices, round, settings, short, tame};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

pub const BANDS: usize = 8;
pub const UNITS: usize = 8;
pub const BANKS: usize = 8;
/// A third of an octave each, from 20 Hz to 20 kHz.
pub const POINTS: usize = 31;
/// At or below this many dB something is off.
pub const SILENT: f32 = -60.0;

/// The frequency of a point of a drawn curve. Halves are between two points.
pub fn point_hz(i: f32) -> f32 {
    1000.0 * 10f32.powf((i - 17.0) / 10.0)
}
pub fn point_at(hz: f32) -> f32 {
    17.0 + 10.0 * (hz / 1000.0).log10()
}

choices!(
    /// What one band of the tone curve does.
    CurveKind {
        LowCut "Low cut", LowShelf "Low shelf", Bell "Bell", Band "Only a band", Notch "Notch", HighShelf "High shelf",
        HighCut "High cut", Phase "Phase only",
    }
);
impl CurveKind {
    pub fn has_gain(self) -> bool {
        matches!(self, CurveKind::Bell | CurveKind::LowShelf | CurveKind::HighShelf)
    }
}
choices!(
    /// How steep, in dB per octave.
    Slope { S12 "12 dB", S24 "24 dB", S36 "36 dB", S48 "48 dB" }
);
choices!(
    /// Which part of the stereo sound.
    Side { Both "Both sides", Left "Left", Right "Right", Mid "Middle", Sides "Sides" }
);
choices!(Listen { All "Everything", Low "Only the bass", Middle "Only the middle", High "Only the treble" });
choices!(UnitKind {
    Low "Low-pass", High "High-pass", Band "Band-pass", Notch "Notch", LowShelf "Low shelf", HighShelf "High shelf",
    Bell "Bell", Phase "Phase only", Ladder "Acid low-pass", Mix "Free mix", Comb "Comb", Vowel "Vowel",
});
impl UnitKind {
    pub fn has_level(self) -> bool {
        matches!(self, UnitKind::Bell | UnitKind::LowShelf | UnitKind::HighShelf)
    }
}
choices!(
    /// Where a filter gets its sound.
    Route { Row "In a row", Side "Side by side", Fed "Only from the one before" }
);

settings!(
    /// What concerns the whole effect.
    #[derive(Copy)]
    Whole {
        linear: bool = false, "Works out the curve, the split and the drawn curve without shifting the timing of any frequency, for finished mixes. Makes the sound 4096 samples late, about 0.09 seconds, which the app evens out. Narrow bands below 100 Hz come out blurred";
        fine: bool = false, "Works at twice the sample rate: truer shapes above 10 kHz and cleaner distortion. Uses about twice the computer power";
        curve_character: Character = Character::Clean, "How bands that raise something are worked out: Clean is exact, Warm, Vintage and Aggressive colour what they add when it is loud. 'character' sets this and every filter's together";
        ---
        input = 0.0 in -36.0, 24.0, "Volume going in, in dB";
        level = 0.0 in -36.0, 24.0, "Volume coming out, in dB";
        mix = 1.0 in 0.0, 1.0, "How much of the changed sound to use. 0 is only the original";
    }
);
settings!(
    #[derive(Copy)]
    CurveBand {
        on: bool = true, "Switches the band on or off";
        kind: CurveKind = CurveKind::Bell, "LowCut, LowShelf, Bell, Band (only what is around the frequency), Notch, HighShelf, HighCut or Phase (changes the timing, not the loudness)";
        slope: Slope = Slope::S12, "How steep: S12, S24, S36 or S48 dB per octave. A steep bell has a flat top";
        side: Side = Side::Both, "Which part of the stereo sound it changes: Both, Left, Right, Mid or Sides";
        ---
        freq = 1000.0 in 10.0, 20000.0 log, "Frequency in Hz";
        gain = 0.0 in -24.0, 24.0, "How far it raises or lowers, in dB. For Bell and the shelves";
        q = 0.7071 in 0.1, 40.0 log, "How narrow it is. 0.7 is wide, 1.4 is an octave, 4.3 a third of an octave. For cuts and shelves, above 0.71 adds a peak at the edge";
    }
);
settings!(
    #[derive(Copy)]
    Split {
        on: bool = false, "Splits the sound into bass, middle and treble, each with a volume";
        listen: Listen = Listen::All, "All, or only Low, Middle or High, to hear what is there. Set it back to All afterwards";
        ---
        low = 200.0 in 20.0, 2000.0 log, "Where bass ends and the middle begins, in Hz";
        high = 3000.0 in 500.0, 18000.0 log, "Where the middle ends and treble begins, in Hz";
        low_level = 0.0 in -60.0, 12.0, "Volume of the bass in dB. -60 is off";
        middle_level = 0.0 in -60.0, 12.0, "Volume of the middle in dB. -60 is off";
        high_level = 0.0 in -60.0, 12.0, "Volume of the treble in dB. -60 is off";
    }
);
settings!(
    #[derive(Copy)]
    Draw {
        ---
        bank = 1.0 in 1.0, 8.0, "Which of the 8 drawn curves works. Between two whole numbers it is a blend of both, so moving it changes one curve into the next";
        shift = 0.0 in -15.0, 15.0, "Moves the drawn curve up or down in frequency, in thirds of an octave";
        mix = 1.0 in -1.0, 1.0, "Strength of the drawn curve. 0 is flat, below 0 turns it upside down";
        width = 0.0 in 0.0, 1.0, "Rounds the curve off across neighbouring points. 0 meets every point exactly";
        smooth = 0.01 in 0.0, 4.0, "How slowly it moves to another curve, in seconds";
    }
);
settings!(
    #[derive(Copy)]
    Unit {
        on: bool = false, "Switches the filter on or off";
        kind: UnitKind = UnitKind::Low, "Low, High, Band, Notch, LowShelf, HighShelf, Bell, Phase, Ladder (the low-pass of old acid machines), Mix (set by low, band and high), Comb (rings at a pitch) or Vowel (sings a, e, i, o, u)";
        slope: Slope = Slope::S12, "How steep: S12, S24, S36 or S48 dB per octave. Ladder is always 24";
        route: Route = Route::Row, "Row: works on what the filters before it give. Side: works on the sound that comes in, and is added to the others. Fed: hears only what 'next' of the filter before sends";
        character: Character = Character::Clean, "How it is worked out: Clean, Warm, Vintage or Aggressive";
        drive_after: bool = false, "Distort after the filter instead of before";
        ---
        input = 0.0 in -60.0, 24.0, "Volume going in, in dB. -60 is off";
        cutoff = 1000.0 in 20.0, 20000.0 log, "Filter frequency in Hz. For Vowel, 1000 is a natural voice and more is a smaller one";
        resonance = 0.0 in 0.0, 1.0, "Emphasis at the filter frequency. For Band, Notch and Bell: how narrow. For Comb: how long it rings";
        gain = 0.0 in -24.0, 24.0, "Bell and shelves: how far it raises or lowers, in dB";
        low = 1.0 in -1.0, 1.0, "Mix: how much of what is below the frequency. Below 0 is upside down";
        band = 0.0 in -1.0, 1.0, "Mix: how much of what is around the frequency";
        high = 0.0 in -1.0, 1.0, "Mix: how much of what is above the frequency";
        drive = 0.0 in 0.0, 48.0, "Distortion in dB";
        drive_mix = 1.0 in 0.0, 1.0, "How much of the distorted sound to use";
        vowel = 0.0 in 0.0, 4.0, "Vowel: 0 is a, 1 e, 2 i, 3 o, 4 u, with everything in between";
        next = 0.0 in -1.0, 1.0, "How much of its sound also goes into the next filter. Below 0 is upside down";
        pan = 0.0 in -1.0, 1.0, "From left, -1, to right, 1";
        level = 0.0 in -60.0, 12.0, "Volume coming out, in dB. -60 is off";
    }
);

/// Every number that can be turned, linked and automated. Small enough to copy while the sound runs.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EqSound {
    pub whole: Whole,
    pub curve: [CurveBand; BANDS],
    pub split: Split,
    pub draw: Draw,
    pub filter: [Unit; UNITS],
}
impl Default for EqSound {
    fn default() -> Self {
        use CurveKind::*;
        let kinds = [LowCut, LowShelf, Bell, Bell, Bell, Bell, HighShelf, HighCut];
        let places = [30.0, 100.0, 250.0, 700.0, 2000.0, 5000.0, 10000.0, 18000.0];
        let band = |i: usize| CurveBand { on: (1..7).contains(&i), kind: kinds[i], freq: places[i], ..CurveBand::default() };
        EqSound {
            whole: Whole::default(),
            curve: std::array::from_fn(band),
            split: Split::default(),
            draw: Draw::default(),
            filter: [Unit::default(); UNITS],
        }
    }
}
impl CurveBand {
    /// Whether it changes the sound at all.
    pub fn works(&self) -> bool {
        self.on && (!self.kind.has_gain() || self.gain.abs() > 0.001)
    }
}
impl EqSound {
    /// Runs on the audio thread, so it must not allocate.
    pub fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        match name.split_once('.') {
            None => self.whole.knob(name),
            Some(("split", k)) => self.split.knob(k),
            Some(("draw", k)) => self.draw.knob(k),
            Some((head, k)) => match numbered(head)? {
                ("curve", i) => self.curve.get_mut(i)?.knob(k),
                ("filter", i) => self.filter.get_mut(i)?.knob(k),
                _ => None,
            },
        }
    }
}

/// A curve drawn by hand: the volume and the place between left and right of every third of an octave.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Bank {
    /// In dB.
    pub volume: [f32; POINTS],
    pub pan: [f32; POINTS],
    /// These points stay as they are when the whole curve is changed at once.
    pub lock: [bool; POINTS],
}
impl Default for Bank {
    fn default() -> Self {
        Bank { volume: [0.0; POINTS], pan: [0.0; POINTS], lock: [false; POINTS] }
    }
}
impl Bank {
    fn tame(&mut self) {
        self.volume.iter_mut().for_each(|v| tame(v, -24.0, 24.0));
        self.pan.iter_mut().for_each(|v| tame(v, -1.0, 1.0));
    }
    /// Reads a list of 31 numbers, or some frequencies with a number each and straight lines between them.
    fn read(v: &Value, lo: f32, hi: f32) -> Result<[f32; POINTS], String> {
        let bad = || format!("A drawn curve is a list of {POINTS} numbers from {lo} to {hi}, or frequencies with a number each, such as {{\"100\": 2, \"1000\": -3}}");
        let fine = |v: &Value| v.as_f64().map(|v| v as f32).filter(|v| (lo..=hi).contains(v)).ok_or_else(bad);
        if let Some(l) = v.as_array() {
            let l = l.iter().map(fine).collect::<Result<Vec<_>, _>>()?;
            return l.try_into().map_err(|_| bad());
        }
        let mut at = vec![];
        for (k, v) in v.as_object().ok_or_else(bad)? {
            let hz = k.trim().parse::<f32>().ok().filter(|h| (10.0..=24000.0).contains(h)).ok_or_else(bad)?;
            at.push((point_at(hz), fine(v)?));
        }
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (first, last) = (*at.first().ok_or_else(bad)?, *at.last().ok_or_else(bad)?);
        Ok(std::array::from_fn(|i| {
            let x = i as f32;
            let n = at.partition_point(|p| p.0 <= x);
            match (n.checked_sub(1).map(|n| at[n]), at.get(n)) {
                (None, _) => first.1,
                (_, None) => last.1,
                (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0),
            }
        }))
    }
    /// Changes every point that is not locked.
    pub fn redraw(&mut self, f: impl Fn(usize) -> f32) {
        for i in (0..POINTS).filter(|i| !self.lock[*i]).collect::<Vec<_>>() {
            self.volume[i] = f(i).clamp(-24.0, 24.0);
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EqFilter {
    pub sound: EqSound,
    /// A curve that is always added.
    pub base: Bank,
    /// Up to 8. One that is missing is flat.
    pub banks: Vec<Bank>,
    pub motion: Moves,
}

/// Whether links can turn this knob.
pub fn linkable(name: &str) -> bool {
    EqSound::default().knob(name).is_some()
}

impl EqFilter {
    pub fn bank_mut(&mut self, i: usize) -> &mut Bank {
        let i = i.min(BANKS - 1);
        if self.banks.len() <= i {
            self.banks.resize_with(i + 1, Bank::default);
        }
        &mut self.banks[i]
    }
    pub fn set_character(&mut self, c: Character) {
        self.sound.whole.curve_character = c;
        self.sound.filter.iter_mut().for_each(|u| u.character = c);
    }
    /// The one character of everything that is in use, if they agree.
    pub fn character(&self) -> Option<Character> {
        let c = self.sound.whole.curve_character;
        self.sound.filter.iter().all(|u| u.character == c).then_some(c)
    }
    /// How many frames late the sound comes out.
    pub fn lateness(&self) -> usize {
        let w = &self.sound.whole;
        w.linear as usize * crate::dsp::eqfilter::LINEAR + w.fine as usize * crate::dsp::eqfilter::FINE
    }
    fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        let read = |k: &str| k.strip_prefix("bank").and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=BANKS).contains(n));
        let (head, rest) = name.split_once('.').map_or((name, None), |(a, b)| (a, Some(b)));
        if head == "base" || read(head).is_some() {
            let to = if let Some(n) = read(head) { self.bank_mut(n - 1) } else { &mut self.base };
            return Some(match rest {
                None => Bank::read(v, -24.0, 24.0).map(|x| to.volume = x),
                Some("pan") => Bank::read(v, -1.0, 1.0).map(|x| to.pan = x),
                Some("lock") => {
                    let l: Option<Vec<bool>> = serde_json::from_value(v.clone()).ok();
                    let l = l.and_then(|l| l.try_into().ok());
                    l.map(|l| to.lock = l).ok_or_else(|| format!("'{name}' is a list of {POINTS} times true or false"))
                }
                Some(_) => return None,
            });
        }
        match (head, rest) {
            ("character", None) => {
                Some(serde_json::from_value(v.clone()).map(|c| self.set_character(c)).map_err(|e| format!("'character' is not valid: {e}")))
            }
            ("split", Some(k)) => put_field(&mut self.sound.split, k, v),
            (_, None) if name != "links" => put_field(&mut self.sound.whole, name, v),
            _ => match (numbered(head), rest) {
                (Some(("curve", i)), Some(k)) => put_field(self.sound.curve.get_mut(i)?, k, v),
                (Some(("filter", i)), Some(k)) => put_field(self.sound.filter.get_mut(i)?, k, v),
                _ => self.motion.put(name, v, linkable, |t| crate::effects::pattern(t).cloned()),
            },
        }
    }
}

impl Settings for EqFilter {
    fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        let head = name.split('.').next().unwrap_or("");
        let moves = ["lfo", "lane", "follow", "macro", "pad"].iter().any(|m| head.starts_with(m));
        if moves { self.motion.knob(name) } else { self.sound.knob(name) }
    }
    fn tame(&mut self) {
        let s = &mut self.sound;
        s.whole.tame();
        s.curve.iter_mut().for_each(Settings::tame);
        s.split.tame();
        s.draw.tame();
        s.filter.iter_mut().for_each(Settings::tame);
        self.base.tame();
        self.banks.truncate(BANKS);
        self.banks.iter_mut().for_each(Bank::tame);
        self.motion.tame(linkable);
    }
    /// Only names that belong to nothing else, because an insert's volume is also called level.
    fn has(name: &str) -> bool {
        let head = name.split('.').next().unwrap_or("");
        let bank = head == "base" || head.starts_with("bank");
        let part = name.contains('.') && (head == "split" || head == "draw" || matches!(numbered(head), Some(("curve" | "filter", _))));
        (bank || part) && head.len() < 9
    }
    fn differs(&self) -> Value {
        let base = EqSound::default();
        let (s, mut m) = (&self.sound, Map::new());
        for (k, v) in changed(&s.whole, &base.whole).as_object().into_iter().flatten() {
            m.insert(k.clone(), v.clone());
        }
        for i in 0..BANDS {
            put_changed(&mut m, &format!("curve{}", i + 1), &s.curve[i], &base.curve[i]);
        }
        put_changed(&mut m, "split", &s.split, &base.split);
        put_changed(&mut m, "draw", &s.draw, &base.draw);
        for i in 0..UNITS {
            put_changed(&mut m, &format!("filter{}", i + 1), &s.filter[i], &base.filter[i]);
        }
        let banks = self.banks.iter().enumerate().map(|(i, b)| (format!("bank{}", i + 1), b));
        for (k, b) in banks.chain([("base".to_string(), &self.base)]) {
            let flat = Bank::default();
            if b.volume != flat.volume {
                m.insert(k.clone(), json!(b.volume));
            }
            if b.pan != flat.pan {
                m.insert(format!("{k}.pan"), json!(b.pan));
            }
            if b.lock != flat.lock {
                m.insert(format!("{k}.lock"), json!(b.lock));
            }
        }
        m.append(&mut self.motion.changed());
        short(Value::Object(m))
    }
    fn turn(&mut self, patch: &Map<String, Value>) -> Option<Result<(), String>> {
        // A ready-made sound comes first and the character before a single filter's, so that the rest can
        // change them.
        let rank = |k: &str| match k {
            "preset" => 0,
            "character" => 1,
            _ => 2,
        };
        let mut keys: Vec<_> = patch.keys().collect();
        keys.sort_by_key(|k| rank(k));
        for k in keys {
            let v = &patch[k];
            let done = if k == "preset" {
                let name = v.as_str().unwrap_or("");
                let found = crate::effects::find(crate::sounds::FxKind::EqFilter, name);
                match found.map(|r| &r.effect) {
                    Some(crate::sounds::Effect::EqFilter(x)) => {
                        *self = (**x).clone();
                        Ok(())
                    }
                    _ => Err(format!("There is no ready-made '{name}'. get_sounds lists them with settings 'EqFilter'.")),
                }
            } else if let Some((x, r)) = self.knob(k) {
                match v.as_f64() {
                    Some(n) if (r.lo as f64 - 1e-6..=r.hi as f64 + 1e-6).contains(&n) => {
                        *x = n as f32;
                        Ok(())
                    }
                    Some(_) => Err(format!("'{k}' must be from {} to {}", round(r.lo), round(r.hi))),
                    None => Err(format!("'{k}' must be a number")),
                }
            } else {
                self.put(k, v).unwrap_or_else(|| Err(format!("There is no setting '{k}'. get_sounds lists them with settings 'EqFilter'.")))
            };
            if done.is_err() {
                return Some(done);
            }
        }
        Some(Ok(()))
    }
    fn describe() -> Value {
        let mut m = Whole::describe().as_object().cloned().unwrap_or_default();
        let mut part = |k: &str, about: String, settings: Value| m.insert(k.into(), json!({"about": about, "settings": settings}));
        part("curve1", format!("Band 1 of {BANDS} of the tone curve. Write curve1.freq and so on, up to curve{BANDS}. At first 1 is a low cut that is off, 2 a low shelf, 3 to 6 bells, 7 a high shelf and 8 a high cut that is off, none of them changing anything"), CurveBand::describe());
        part("split", "Bass, middle and treble apart from each other. Write split.low and so on".into(), Split::describe());
        part("draw", "How the drawn curves work. Write draw.bank and so on".into(), Draw::describe());
        part("filter1", format!("Filter 1 of {UNITS}. Write filter1.cutoff and so on, up to filter{UNITS}"), Unit::describe());
        let mut more = |k: &str, about: String| m.insert(k.into(), json!({"about": about}));
        more("character", "Sets curve_character and the character of every filter together: Clean, Warm, Vintage or Aggressive".into());
        more("bank1", format!("Drawn curve 1 of {BANKS}, up to bank{BANKS}: a volume in dB, -24 to 24, for each third of an octave from 20 Hz to 20 kHz, as a list of {POINTS} numbers, or as some frequencies in Hz with a number each, such as {{\"100\": 2, \"1000\": -3}}, with straight lines between them"));
        more("bank1.pan", "The same for left, -1, to right, 1".into());
        more("bank1.lock", format!("{POINTS} times true or false: points that stay when the curve is changed as a whole"));
        more("base", "A drawn curve that is always added to the bank in use, also with base.pan and base.lock".into());
        m.append(&mut Moves::describe());
        let ready: Map<_, _> = crate::effects::of(crate::sounds::FxKind::EqFilter).map(|r| (r.name.clone(), json!(format!("{}: {}", r.group, r.about)))).collect();
        m.insert("preset".into(), json!({"about": "Starts from a ready-made sound. What else is given in the same call changes it", "names": ready}));
        m.insert("ready_patterns".into(), crate::effects::patterns().iter().map(|p| (p.name.clone(), json!(p.about))).collect::<Map<_, _>>().into());
        Value::Object(m)
    }
}
