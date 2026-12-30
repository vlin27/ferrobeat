//! Automation: curves on the playlist that turn a knob while the song plays.

use crate::model::*;
use serde::{Deserialize, Serialize};

/// The thing a curve controls.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Channel { channel: usize, setting: String },
    Insert { insert: usize, setting: String },
    Plugin { id: u64, param: u32, name: String },
    Tempo,
}

/// Whose knob it is, without the name of the knob.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Owner {
    Channel(usize),
    Insert(usize),
}
impl Owner {
    pub fn target(self, setting: &str) -> Target {
        let setting = setting.into();
        match self {
            Owner::Channel(channel) => Target::Channel { channel, setting },
            Owner::Insert(insert) => Target::Insert { insert, setting },
        }
    }
    pub fn owns(self, t: &Target, name: &str) -> bool {
        match (self, t) {
            (Owner::Channel(a), Target::Channel { channel, setting }) => a == *channel && name == setting,
            (Owner::Insert(a), Target::Insert { insert, setting }) => a == *insert && name == setting,
            _ => false,
        }
    }
}

/// A setting and the range a curve sweeps it over.
pub struct Setting<'a> {
    pub value: &'a mut f32,
    pub lo: f32,
    pub hi: f32,
    log: bool,
}
impl Setting<'_> {
    /// From curve height, 0 to 1, to the setting's own units.
    pub fn real(&self, t: f32) -> f32 {
        if self.log { self.lo * (self.hi / self.lo).powf(t) } else { self.lo + (self.hi - self.lo) * t }
    }
    pub fn height(&self, v: f32) -> f32 {
        let t =
            if self.log { (v / self.lo).ln() / (self.hi / self.lo).ln() } else { (v - self.lo) / (self.hi - self.lo) };
        t.clamp(0.0, 1.0)
    }
}

const BPM: (f32, f32, bool) = (20.0, 400.0, false);
const TIMES: (f32, f32, bool) = (0.01, 4.0, true);

/// Finds the setting a curve controls. Runs on the audio thread, so it must not allocate.
pub fn setting<'a>(p: &'a mut Project, t: &Target) -> Option<Setting<'a>> {
    let (value, (lo, hi, log)) = match t {
        Target::Channel { channel, setting } => {
            let c = p.channels.get_mut(*channel)?;
            match (setting.as_str(), &mut c.instrument) {
                ("volume", _) => (&mut c.volume, (0.0, 1.25, false)),
                ("pan", _) => (&mut c.pan, (-1.0, 1.0, false)),
                (name, Instrument::Synth(s)) => match name {
                    "mix" => (&mut s.mix, (0.0, 1.0, false)),
                    "semi_b" => (&mut s.semi_b, (-24.0, 24.0, false)),
                    "detune" => (&mut s.detune, (0.0, 100.0, false)),
                    "noise" => (&mut s.noise, (0.0, 1.0, false)),
                    "attack" => (&mut s.attack, (0.001, 4.0, true)),
                    "decay" => (&mut s.decay, TIMES),
                    "sustain" => (&mut s.sustain, (0.0, 1.0, false)),
                    "release" => (&mut s.release, (0.005, 6.0, true)),
                    "cutoff" => (&mut s.cutoff, (30.0, 18000.0, true)),
                    "resonance" => (&mut s.resonance, (0.0, 1.0, false)),
                    "env_amount" => (&mut s.env_amount, (0.0, 6.0, false)),
                    "env_decay" => (&mut s.env_decay, TIMES),
                    _ => return None,
                },
                (name, Instrument::Drum(d)) => match name {
                    "tune" => (&mut d.tune, (-24.0, 24.0, false)),
                    "decay" => (&mut d.decay, (0.01, 3.0, true)),
                    "tone" => (&mut d.tone, (0.0, 1.0, false)),
                    _ => return None,
                },
                _ => return None,
            }
        }
        Target::Insert { insert, setting } => {
            let i = p.inserts.get_mut(*insert)?;
            let f = &mut i.fx;
            match setting.as_str() {
                "volume" => (&mut i.volume, (0.0, 1.25, false)),
                "pan" => (&mut i.pan, (-1.0, 1.0, false)),
                "drive" => (&mut f.drive, (0.0, 36.0, false)),
                "low" => (&mut f.low, (-18.0, 18.0, false)),
                "mid" => (&mut f.mid, (-18.0, 18.0, false)),
                "mid_freq" => (&mut f.mid_freq, (100.0, 10000.0, true)),
                "high" => (&mut f.high, (-18.0, 18.0, false)),
                "threshold" => (&mut f.threshold, (-60.0, 0.0, false)),
                "ratio" => (&mut f.ratio, (1.0, 20.0, true)),
                "makeup" => (&mut f.makeup, (0.0, 24.0, false)),
                "delay_steps" => (&mut f.delay_steps, (1.0, 16.0, false)),
                "feedback" => (&mut f.feedback, (0.0, 0.95, false)),
                "delay_mix" => (&mut f.delay_mix, (0.0, 1.0, false)),
                "size" => (&mut f.size, (0.0, 1.0, false)),
                "damp" => (&mut f.damp, (0.0, 1.0, false)),
                "reverb_mix" => (&mut f.reverb_mix, (0.0, 1.0, false)),
                _ => return None,
            }
        }
        Target::Tempo => (&mut p.bpm, BPM),
        Target::Plugin { .. } => return None,
    };
    Some(Setting { value, lo, hi, log })
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Point {
    /// From the start of the clip.
    pub tick: u32,
    /// 0 is the lowest setting and 1 the highest.
    pub value: f32,
    /// Stay at this value until the next point instead of sliding there.
    #[serde(default)]
    pub hold: bool,
}

/// One automation clip.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Curve {
    pub target: Target,
    pub lane: usize,
    pub start: u32,
    pub len: u32,
    /// In order of time, never empty.
    pub points: Vec<Point>,
}
impl Curve {
    pub fn at(&self, tick: f64) -> f32 {
        let next = self.points.partition_point(|p| p.tick as f64 <= tick);
        let Some(a) = next.checked_sub(1).map(|i| self.points[i]) else {
            return self.points.first().map_or(0.0, |p| p.value);
        };
        match self.points.get(next) {
            Some(b) if !a.hold => {
                let t = (tick - a.tick as f64) / (b.tick - a.tick) as f64;
                a.value + (b.value - a.value) * t as f32
            }
            _ => a.value,
        }
    }
    /// False if there is nothing left to control.
    pub fn sanitize(&mut self) -> bool {
        self.points.retain(|p| p.value.is_finite() && p.tick <= MAX_TICK);
        for p in &mut self.points {
            p.value = p.value.clamp(0.0, 1.0);
        }
        self.points.sort_by_key(|p| p.tick);
        self.len = self.len.clamp(STEP, MAX_TICK);
        !self.points.is_empty() && self.lane < LANES && self.start <= MAX_TICK
    }
}

/// The height of a target's curve at a moment of the song. The clip that started last decides, and its
/// end value lasts until the next one. `None` before the first clip.
pub fn height<'a>(curves: impl Iterator<Item = &'a Curve>, tick: f64) -> Option<f32> {
    let c = curves.filter(|c| c.start as f64 <= tick).max_by_key(|c| c.start)?;
    Some(c.at((tick - c.start as f64).min(c.len as f64)))
}

/// A stretch of the song over which the tempo stays put or changes evenly.
struct Span {
    tick: f64,
    secs: f64,
    bpm: f64,
    /// BPM gained per tick.
    slope: f64,
}
const PER_MIN: f64 = 60.0 / PPQ as f64;
impl Span {
    fn secs(&self, tick: f64) -> f64 {
        let (t, r) = (tick - self.tick, self.slope / self.bpm);
        self.secs + PER_MIN / self.bpm * if self.slope == 0.0 { t } else { (r * t).ln_1p() / r }
    }
    fn tick(&self, secs: f64) -> f64 {
        let (t, r) = ((secs - self.secs) * self.bpm / PER_MIN, self.slope / self.bpm);
        self.tick + if self.slope == 0.0 { t } else { (r * t).exp_m1() / r }
    }
}

/// Where every moment of the song falls in time.
pub struct Tempo(Vec<Span>);
impl Tempo {
    pub fn flat(bpm: f32) -> Tempo {
        Tempo(vec![Span { tick: 0.0, secs: 0.0, bpm: bpm as f64, slope: 0.0 }])
    }
    pub fn new(p: &Project) -> Tempo {
        let curves = || p.curves.iter().filter(|c| c.target == Target::Tempo);
        let mut marks: Vec<u32> = curves()
            .flat_map(|c| {
                let inside = c.points.iter().map(|q| q.tick).filter(|t| *t < c.len);
                inside.chain([0, c.len]).map(|t| c.start + t)
            })
            .chain([0])
            .collect();
        marks.sort();
        marks.dedup();
        let bpm = |tick: f64| match height(curves(), tick) {
            Some(h) => (BPM.0 + (BPM.1 - BPM.0) * h) as f64,
            None => p.bpm as f64,
        };
        let mut out: Vec<Span> = vec![];
        for (i, &m) in marks.iter().enumerate() {
            let tick = m as f64;
            let secs = out.last().map_or(0.0, |s| s.secs(tick));
            let from = bpm(tick);
            // Look just before the next mark, because the tempo may jump there.
            let slope = marks.get(i + 1).map_or(0.0, |&e| {
                let wide = (e - m) as f64;
                (bpm(tick + wide * 0.999) - from) / (wide * 0.999)
            });
            out.push(Span { tick, secs, bpm: from, slope: if slope.abs() < 1e-7 { 0.0 } else { slope } });
        }
        Tempo(out)
    }
    pub fn secs(&self, tick: f64) -> f64 {
        self.0[self.0.partition_point(|s| s.tick <= tick).max(1) - 1].secs(tick)
    }
    pub fn tick(&self, secs: f64) -> f64 {
        self.0[self.0.partition_point(|s| s.secs <= secs).max(1) - 1].tick(secs)
    }
    /// The place `secs` later than `tick`.
    pub fn after(&self, tick: f64, secs: f64) -> f64 {
        self.tick(self.secs(tick) + secs)
    }
    pub fn bpm(&self, tick: f64) -> f64 {
        let s = &self.0[self.0.partition_point(|s| s.tick <= tick).max(1) - 1];
        s.bpm + s.slope * (tick - s.tick)
    }
    pub fn changes(&self) -> bool {
        self.0.len() > 1
    }
}

impl Project {
    /// Adds a flat curve over the whole song, at the setting's present value.
    pub fn add_curve(&mut self, target: Target, value: f32) -> usize {
        let len = self.song_len();
        let lane = self.free_lane(0, len);
        let points = vec![Point { tick: 0, value, hold: false }, Point { tick: len, value, hold: false }];
        self.curves.push(Curve { target, lane, start: 0, len, points });
        self.curves.len() - 1
    }

    pub fn target_name(&self, t: &Target) -> String {
        match t {
            Target::Tempo => "Tempo".into(),
            Target::Channel { channel, setting } => {
                let c = self.channels.get(*channel).map_or("?", |c| &c.name);
                format!("{c}: {}", setting.replace('_', " "))
            }
            Target::Insert { insert, setting } => {
                let i = self.inserts.get(*insert).map_or("?", |c| &c.name);
                format!("{i} (mixer): {}", setting.replace('_', " "))
            }
            Target::Plugin { id, name, .. } => {
                let p = self.plugins().find(|p| p.id == *id).map_or("?", |p| &p.name);
                format!("{p}: {name}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(start: u32, points: &[(u32, f32, bool)]) -> Curve {
        let points = points.iter().map(|&(tick, value, hold)| Point { tick, value, hold }).collect();
        Curve { target: Owner::Channel(0).target("volume"), lane: 0, start, len: 100, points }
    }

    #[test]
    fn curves_slide_hold_and_hand_over() {
        let a = curve(100, &[(0, 0.0, false), (50, 1.0, true), (80, 0.5, false)]);
        let b = curve(400, &[(10, 0.2, false)]);
        let h = |t: f64| height([&b, &a].into_iter(), t);
        assert_eq!(h(99.0), None);
        assert_eq!(h(125.0), Some(0.5));
        assert_eq!(h(170.0), Some(1.0));
        assert_eq!(h(300.0), Some(0.5));
        assert_eq!(h(400.0), Some(0.2));
    }

    #[test]
    fn tempo_changes_add_up() {
        let mut p = Project::empty();
        p.bpm = 120.0;
        // Two beats at 120, then an even climb to 240 over four beats, a jump to 60, and on at 60.
        let h = |bpm: f32| (bpm - 20.0) / 380.0;
        let mut c = curve(PPQ * 2, &[(0, h(120.0), false), (PPQ * 4, h(240.0), true), (PPQ * 6, h(60.0), false)]);
        (c.target, c.len) = (Target::Tempo, PPQ * 8);
        p.curves.push(c);
        let t = Tempo::new(&p);
        let at = |beat: f64| t.secs(beat * PPQ as f64);
        assert!((at(2.0) - 1.0).abs() < 1e-6);
        // The climb takes 4 beats * 60 * ln(2) / 120 seconds.
        assert!((at(6.0) - 1.0 - 2.0 * 2f64.ln()).abs() < 1e-3, "{}", at(6.0));
        assert!((at(8.0) - at(6.0) - 0.5).abs() < 1e-3);
        assert!((at(30.0) - at(8.0) - 22.0).abs() < 1e-3);
        for beat in [0.0, 1.5, 3.3, 5.99, 7.0, 25.0] {
            assert!((t.tick(at(beat)) / PPQ as f64 - beat).abs() < 1e-6);
        }
        assert!((t.bpm(PPQ as f64 * 4.0) - 180.0).abs() < 1e-3);
    }

    #[test]
    fn heights_convert_both_ways() {
        let mut p = Project::demo();
        let s = setting(&mut p, &Owner::Channel(4).target("cutoff")).unwrap();
        for hz in [30.0, 440.0, 18000.0] {
            assert!((s.real(s.height(hz)) / hz - 1.0).abs() < 1e-3);
        }
        assert!(setting(&mut p, &Owner::Channel(0).target("cutoff")).is_none());
        assert!(setting(&mut p, &Owner::Channel(99).target("volume")).is_none());
    }

    #[test]
    fn removing_a_channel_keeps_curves_on_the_right_one() {
        let mut p = Project::demo();
        p.add_curve(Owner::Channel(1).target("volume"), 0.5);
        p.add_curve(Owner::Channel(4).target("cutoff"), 0.5);
        p.remove_channel(1);
        assert_eq!(p.curves.len(), 1);
        assert_eq!(p.curves[0].target, Owner::Channel(3).target("cutoff"));
    }
}
