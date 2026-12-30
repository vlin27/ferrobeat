//! Movement that the larger effects share: wobbles, drawn patterns, a follower that listens to how loud the
//! sound is, macro knobs and a pad, and the links from these to the knobs of the effect. The instruments have
//! their own in `motion`, which starts over with every note. An effect hears no notes.

use crate::motion::Shape;
use crate::sounds::{Range, Settings, changed, choices, round, settings, tame};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

pub const LFOS: usize = 4;
pub const LANES: usize = 4;
pub const PATTERNS: usize = 12;
pub const MACROS: usize = 8;
pub const MAX_LINKS: usize = 32;
pub const MAX_POINTS: usize = 64;

choices!(
    /// What can turn a knob of an effect.
    From {
        Always "Always",
        Lfo1 "Wobble 1", Lfo2 "Wobble 2", Lfo3 "Wobble 3", Lfo4 "Wobble 4",
        Lane1 "Pattern player 1", Lane2 "Pattern player 2", Lane3 "Pattern player 3", Lane4 "Pattern player 4",
        Loud "How loud the sound is",
        Macro1 "Macro 1", Macro2 "Macro 2", Macro3 "Macro 3", Macro4 "Macro 4",
        Macro5 "Macro 5", Macro6 "Macro 6", Macro7 "Macro 7", Macro8 "Macro 8",
        PadX "Pad, left to right", PadY "Pad, bottom to top",
    }
);
pub const SOURCES: usize = From::ALL.len();

settings!(
    /// A movement that repeats.
    #[derive(Copy)]
    Wobble {
        shape: Shape = Shape::Sine, "Sine, Triangle, Rise, Fall, Square, Steps (random steps) or Drift (random, smooth)";
        sync: bool = true, "Time it by 'steps', in step with the song, instead of by 'rate'";
        up: bool = false, "Only push upwards, instead of up and down";
        hits: bool = false, "Start over with every loud hit in the sound";
        ---
        rate = 1.0 in 0.02, 50.0 log, "Speed in Hz";
        steps = 16.0 in 0.25, 128.0 log, "Length in steps of the song. 4 is a beat, 16 a bar";
        phase = 0.0 in 0.0, 1.0, "Where in its movement it starts";
    }
);
settings!(
    /// Plays one of the drawn patterns.
    #[derive(Copy)]
    Lane {
        wait: bool = true, "Finish the pattern before changing to another one, instead of changing at once";
        hits: bool = false, "Start over with every loud hit in the sound, instead of following the song";
        once: bool = false, "Play it once and stay at its end. For use with 'hits'";
        ---
        slot = 1.0 in 1.0, 12.0, "Which of the 12 patterns plays. Whole numbers";
        steps = 16.0 in 0.5, 128.0 log, "Length of the pattern in steps of the song. 16 is a bar";
        smooth = 0.005 in 0.0, 1.0, "Rounds off its jumps, in seconds";
    }
);
settings!(
    /// Listens to how loud the sound is.
    #[derive(Copy)]
    Follow {
        ---
        attack = 0.005 in 0.0005, 1.0 log, "How fast it rises when the sound gets louder, in seconds";
        release = 0.15 in 0.005, 4.0 log, "How fast it falls when the sound gets quieter, in seconds";
        low_cut = 20.0 in 20.0, 5000.0 log, "Does not listen below this frequency in Hz. 20 is off";
        high_cut = 20000.0 in 100.0, 20000.0 log, "Does not listen above this frequency in Hz. 20000 is off";
        floor = -48.0 in -90.0, -1.0, "How loud the sound is, in dB, where it begins to rise";
        top = -6.0 in -60.0, 12.0, "How loud the sound is, in dB, where it is fully up";
    }
);

/// A point of a drawn pattern.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Dot {
    /// Along the pattern, 0 to 1.
    pub at: f32,
    /// How high, 0 to 1.
    pub to: f32,
    /// Bends the line to the next point: above 0 it moves late, below 0 early.
    #[serde(default, skip_serializing_if = "zero")]
    pub bend: f32,
    /// Stays there until the next point.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hold: bool,
}
fn zero(v: &f32) -> bool {
    *v == 0.0
}
/// A drawn movement.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Drawn {
    pub dots: Vec<Dot>,
}
impl Default for Drawn {
    /// Falls once, as after a hit.
    fn default() -> Self {
        let dot = |at, to| Dot { at, to, bend: 0.0, hold: false };
        Drawn { dots: vec![dot(0.0, 1.0), dot(1.0, 0.0)] }
    }
}
impl Drawn {
    /// How high it is at `t`, 0 to 1.
    pub fn height(&self, t: f32) -> f32 {
        let next = self.dots.partition_point(|d| d.at <= t);
        let Some(a) = next.checked_sub(1).map(|i| self.dots[i]) else {
            return self.dots.first().map_or(0.0, |d| d.to);
        };
        match self.dots.get(next) {
            Some(b) if !a.hold => {
                let x = (t - a.at) / (b.at - a.at);
                a.to + (b.to - a.to) * if a.bend == 0.0 { x } else { x.powf(4f32.powf(a.bend)) }
            }
            _ => a.to,
        }
    }
    pub fn tame(&mut self) {
        self.dots.truncate(MAX_POINTS);
        for d in &mut self.dots {
            tame(&mut d.at, 0.0, 1.0);
            tame(&mut d.to, 0.0, 1.0);
            tame(&mut d.bend, -1.0, 1.0);
        }
        self.dots.sort_by(|a, b| a.at.total_cmp(&b.at));
        if self.dots.is_empty() {
            *self = Drawn::default();
        }
    }
    /// As text: `place:height` for each point, then `_` to stay there until the next one or `~0.5` to bend
    /// the line to it.
    pub fn text(&self) -> String {
        let one = |d: &Dot| {
            let end = if d.hold { "_".into() } else if d.bend != 0.0 { format!("~{}", round(d.bend)) } else { String::new() };
            format!("{}:{}{end}", round(d.at), round(d.to))
        };
        self.dots.iter().map(one).collect::<Vec<_>>().join(" ")
    }
    /// Reads that, or `steps` and a height for each of any number of equal steps.
    pub fn read(text: &str) -> Result<Drawn, String> {
        let bad = |w: &str| format!("'{w}' is not a point. Write place:height, both from 0 to 1, such as '0:1 0.5:0.2_ 0.75:1', or 'steps 1 0 0.5 0'");
        let number = |w: &str, all: &str, lo: f32| w.parse::<f32>().ok().filter(|v| (lo..=1.0).contains(v)).ok_or_else(|| bad(all));
        let words: Vec<&str> = text.split_whitespace().collect();
        let dots = if words.first() == Some(&"steps") {
            let n = words.len() - 1;
            let one = |(i, w): (usize, &&str)| Ok(Dot { at: i as f32 / n as f32, to: number(w, w, 0.0)?, bend: 0.0, hold: true });
            words[1..].iter().enumerate().map(one).collect::<Result<Vec<_>, String>>()?
        } else {
            let one = |w: &&str| {
                let (at, rest) = w.split_once(':').ok_or_else(|| bad(w))?;
                let hold = rest.ends_with('_');
                let (to, bend) = rest.trim_end_matches('_').split_once('~').unwrap_or((rest.trim_end_matches('_'), "0"));
                Ok(Dot { at: number(at, w, 0.0)?, to: number(to, w, 0.0)?, bend: number(bend, w, -1.0)?, hold })
            };
            words.iter().map(one).collect::<Result<Vec<_>, String>>()?
        };
        if dots.is_empty() || dots.len() > MAX_POINTS {
            return Err(format!("A pattern has 1 to {MAX_POINTS} points."));
        }
        let mut d = Drawn { dots };
        d.tame();
        Ok(d)
    }
}

/// One source turning one knob.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tie {
    pub from: From,
    /// Scales it, so that for example a macro sets how strong a wobble is.
    #[serde(default = "always")]
    pub by: From,
    /// The name of the knob.
    pub to: String,
    /// How far it turns the knob, as a part of the knob's whole way. Below 0 it turns the knob down.
    pub amount: f32,
}
fn always() -> From {
    From::Always
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Moves {
    pub lfo: [Wobble; LFOS],
    pub lane: [Lane; LANES],
    /// Up to 12. A slot without one falls once.
    pub patterns: Vec<Drawn>,
    pub follow: Follow,
    /// Where the macro knobs stand, 0 to 1, and what they are called.
    pub macros: [f32; MACROS],
    pub names: [String; MACROS],
    /// The pad, left to right and bottom to top, 0 to 1.
    pub pad: [f32; 2],
    pub links: Vec<Tie>,
}

const UNIT: Range = Range { lo: 0.0, hi: 1.0, log: false };

/// Splits `lfo3` into `lfo` and 2.
pub fn numbered(head: &str) -> Option<(&str, usize)> {
    let at = head.find(|c: char| c.is_ascii_digit())?;
    Some((&head[..at], head[at..].parse::<usize>().ok()?.checked_sub(1)?))
}
/// Sets one field of a small list of settings, whatever kind of value it holds.
pub fn put_field<T: Serialize + DeserializeOwned>(t: &mut T, k: &str, v: &Value) -> Option<Result<(), String>> {
    let mut all = json!(t);
    all.as_object()?.get(k)?;
    all[k] = v.clone();
    Some(serde_json::from_value(all).map(|x| *t = x).map_err(|e| format!("'{k}' is not valid: {e}")))
}
/// Adds what differs from a new one to a flat list, under `head.`.
pub fn put_changed<T: Settings>(m: &mut Map<String, Value>, head: &str, t: &T, base: &T) {
    for (k, v) in changed(t, base).as_object().into_iter().flatten() {
        m.insert(format!("{head}.{k}"), v.clone());
    }
}

impl Moves {
    /// Whether a name belongs to a movement, and not to the effect itself.
    pub fn owns(name: &str) -> bool {
        let head = name.split('.').next().unwrap_or("");
        ["lfo", "lane", "follow", "macro", "pad"].iter().any(|m| head.starts_with(m))
    }
    /// A number by its name, such as `lfo1.rate`, `lane2.steps`, `follow.attack`, `macro3` or `pad.x`. Runs on
    /// the audio thread, so it must not allocate.
    pub fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        match name.split_once('.') {
            Some(("pad", "x")) => Some((&mut self.pad[0], UNIT)),
            Some(("pad", "y")) => Some((&mut self.pad[1], UNIT)),
            Some(_) => part_knob(&mut self.lfo, &mut self.lane, &mut self.follow, name),
            None => match numbered(name)? {
                ("macro", i) => Some((self.macros.get_mut(i)?, UNIT)),
                _ => None,
            },
        }
    }
    /// Whether a link may turn this: a setting of a wobble, a pattern player or the follower.
    pub fn moves(&self, name: &str) -> bool {
        name.split_once('.').is_some_and(|(head, _)| head != "pad") && self.clone().knob(name).is_some()
    }
    pub fn pattern(&self, slot: usize) -> Option<&Drawn> {
        self.patterns.get(slot)
    }
    /// The pattern of a slot, made if it was not there.
    pub fn pattern_mut(&mut self, slot: usize) -> &mut Drawn {
        let slot = slot.min(PATTERNS - 1);
        if self.patterns.len() <= slot {
            self.patterns.resize_with(slot + 1, Drawn::default);
        }
        &mut self.patterns[slot]
    }
    pub fn tame(&mut self, known: impl Fn(&str) -> bool) {
        self.lfo.iter_mut().for_each(Settings::tame);
        self.lane.iter_mut().for_each(Settings::tame);
        self.follow.tame();
        self.patterns.truncate(PATTERNS);
        self.patterns.iter_mut().for_each(Drawn::tame);
        self.macros.iter_mut().chain(&mut self.pad).for_each(|v| tame(v, 0.0, 1.0));
        self.links.truncate(MAX_LINKS);
        let own = Moves { links: vec![], ..self.clone() };
        self.links.retain(|l| known(&l.to) || own.moves(&l.to));
        self.links.iter_mut().for_each(|l| tame(&mut l.amount, -1.0, 1.0));
    }
    /// Everything that differs from a new one, by the names an assistant uses.
    pub fn changed(&self) -> Map<String, Value> {
        let base = Moves::default();
        let mut m = Map::new();
        for i in 0..LFOS {
            put_changed(&mut m, &format!("lfo{}", i + 1), &self.lfo[i], &base.lfo[i]);
        }
        for i in 0..LANES {
            put_changed(&mut m, &format!("lane{}", i + 1), &self.lane[i], &base.lane[i]);
        }
        put_changed(&mut m, "follow", &self.follow, &base.follow);
        for i in 0..MACROS {
            if self.macros[i] != 0.0 {
                m.insert(format!("macro{}", i + 1), json!(self.macros[i]));
            }
            if !self.names[i].is_empty() {
                m.insert(format!("macro{}.name", i + 1), json!(self.names[i]));
            }
        }
        for (i, k) in ["pad.x", "pad.y"].into_iter().enumerate() {
            if self.pad[i] != 0.0 {
                m.insert(k.into(), json!(self.pad[i]));
            }
        }
        for (i, d) in self.patterns.iter().enumerate().filter(|(_, d)| **d != Drawn::default()) {
            m.insert(format!("pattern.{}", i + 1), json!(d.text()));
        }
        if !self.links.is_empty() {
            m.insert("links".into(), json!(self.links));
        }
        m
    }
    /// Sets one of those that is not a plain number. `None` if the name is not one of these. `known` says
    /// which knobs of the effect can be linked, `named` finds a ready-made pattern.
    pub fn put(&mut self, name: &str, v: &Value, known: impl Fn(&str) -> bool, named: impl Fn(&str) -> Option<Drawn>) -> Option<Result<(), String>> {
        if name == "links" {
            return Some(match serde_json::from_value::<Vec<Tie>>(v.clone()) {
                Ok(l) if l.len() > MAX_LINKS => Err(format!("There can be {MAX_LINKS} links at most.")),
                Ok(l) => match l.iter().find(|l| !known(&l.to) && !self.moves(&l.to)) {
                    Some(l) => Err(format!("'{}' is a setting that cannot be linked, or no setting at all.", l.to)),
                    None if l.iter().any(|l| !(-1.0..=1.0).contains(&l.amount)) => Err("The amount of a link must be from -1 to 1.".into()),
                    None => {
                        self.links = l;
                        Ok(())
                    }
                },
                Err(e) => Err(format!("'links' is not valid: {e}")),
            });
        }
        let (head, k) = name.split_once('.')?;
        match (head, k) {
            ("pattern", k) => {
                let i = k.parse::<usize>().ok().filter(|i| (1..=PATTERNS).contains(i))?;
                let text = v.as_str().ok_or_else(|| "A pattern is text".to_string());
                Some(text.and_then(|t| named(t).map_or_else(|| Drawn::read(t), Ok)).map(|d| *self.pattern_mut(i - 1) = d))
            }
            ("follow", k) => put_field(&mut self.follow, k, v),
            (_, "name") => {
                let ("macro", i) = numbered(head)? else { return None };
                let at = self.names.get_mut(i)?;
                Some(v.as_str().map(|s| *at = s.chars().take(24).collect()).ok_or_else(|| format!("'{name}' must be text")))
            }
            _ => match numbered(head)? {
                ("lfo", i) => put_field(self.lfo.get_mut(i)?, k, v),
                ("lane", i) => put_field(self.lane.get_mut(i)?, k, v),
                _ => None,
            },
        }
    }
    pub fn describe() -> Map<String, Value> {
        let sources: Vec<_> = From::ALL.iter().map(|s| json!({"name": s, "about": s.label()})).collect();
        let mut m = Map::new();
        let mut put = |k: &str, v: Value| m.insert(k.into(), v);
        put("lfo1", json!({"about": format!("Wobble 1 of {LFOS}, a movement that repeats. Write lfo1.rate and so on, up to lfo{LFOS}"), "settings": Wobble::describe()}));
        put("lane1", json!({"about": format!("Pattern player 1 of {LANES}: plays a drawn pattern in time with the song. Write lane1.slot and so on, up to lane{LANES}"), "settings": Lane::describe()}));
        put("pattern.1", json!({"about": format!("One of the {PATTERNS} drawn patterns, pattern.1 to pattern.{PATTERNS}, as text. Either points, 'place:height' from 0 to 1 each, then _ to stay there until the next point or ~0.5 to bend the line to it, such as '0:1 0.5:0.2_ 0.75:1'. Or equal steps: 'steps 1 0 0.5 0'. Or the name of a ready-made one")}));
        put("follow", json!({"about": "Listens to how loud the sound is, 0 to 1, for the source Loud. Write follow.attack and so on", "settings": Follow::describe()}));
        put("macro1", json!({"about": format!("Macro knob 1 of {MACROS}, up to macro{MACROS}. It does what its links say. macro1.name names it"), "from": 0, "to": 1}));
        put("pad.x", json!({"about": "The pad, left to right. Does what its links say", "from": 0, "to": 1}));
        put("pad.y", json!({"about": "The pad, bottom to top", "from": 0, "to": 1}));
        put("links", json!({"about": format!("A list of at most {MAX_LINKS}: what turns which knob. {{from: source, to: a knob of this effect with a range, or of a movement such as lfo1.rate, amount: -1 to 1 as a part of the knob's whole way, by: a second source that scales it, or leave it out}}. Replaces the whole list"), "sources": sources}));
        m
    }
    /// Turns the knobs of `t` by what the links say, given how far each source is.
    pub fn bend(&self, now: &[f32; SOURCES], mut knob: impl FnMut(&str, f32)) {
        for l in &self.links {
            let by = now[l.from as usize] * now[l.by as usize] * l.amount;
            if by != 0.0 {
                knob(&l.to, by);
            }
        }
    }
}
/// A setting of the movements themselves.
pub fn part_knob<'a>(lfo: &'a mut [Wobble; LFOS], lane: &'a mut [Lane; LANES], follow: &'a mut Follow, name: &str) -> Option<(&'a mut f32, Range)> {
    match name.split_once('.')? {
        ("follow", k) => follow.knob(k),
        (head, k) => match numbered(head)? {
            ("lfo", i) => lfo.get_mut(i)?.knob(k),
            ("lane", i) => lane.get_mut(i)?.knob(k),
            _ => None,
        },
    }
}
/// Moves a knob by a part of its way.
pub fn nudge((v, r): (&mut f32, Range), by: f32) {
    *v = r.real(r.height(*v) + by).clamp(r.lo, r.hi);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_read_what_they_write() {
        let t = "0:1 0.25:0.5_ 0.5:0~-0.5 1:1";
        let d = Drawn::read(t).unwrap();
        assert_eq!(d.text(), t);
        assert_eq!(d.height(0.125), 0.75);
        assert_eq!(d.height(0.4), 0.5);
        assert!(d.height(0.75) > 0.6, "bent to move early");
        let s = Drawn::read("steps 1 0 0.5 0").unwrap();
        assert_eq!([0.1, 0.3, 0.6, 0.9].map(|t| s.height(t)), [1.0, 0.0, 0.5, 0.0]);
        for bad in ["", "steps", "1", "0:2", "x:1", "0:1~9"] {
            assert!(Drawn::read(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn every_name_works() {
        let mut m = Moves::default();
        let known = |k: &str| k == "cutoff";
        let none = |_: &str| None;
        for (k, v) in [("lfo4.rate", 3.5), ("lane4.steps", 8.0), ("follow.release", 0.5), ("macro8", 0.7), ("pad.y", 0.2)] {
            let (x, r) = m.knob(k).unwrap();
            assert!(v >= r.lo && v <= r.hi);
            *x = v;
        }
        for (k, v) in [
            ("lfo1.shape", json!("Square")), ("lane2.hits", json!(true)), ("pattern.12", json!("steps 1 0")), ("macro2.name", json!("Open")),
            ("links", json!([{"from": "Lane1", "to": "cutoff", "amount": 0.5}, {"from": "Loud", "to": "lfo1.rate", "amount": -0.5}])),
        ] {
            m.put(k, &v, known, none).unwrap().unwrap();
        }
        for (k, v) in [("links", json!([{"from": "Lane1", "to": "nothing", "amount": 0.5}])), ("pattern.1", json!("up")), ("lfo1.shape", json!("Round"))] {
            assert!(m.put(k, &v, known, none).unwrap().is_err(), "{k}");
        }
        for k in ["lfo5.rate", "lane1.nothing", "pattern.13", "nothing", "macro9.name"] {
            assert!(m.put(k, &json!(1), known, none).is_none() && m.knob(k).is_none(), "{k}");
        }
        // What an assistant reads is enough to make it again.
        let mut again = Moves::default();
        for (k, v) in m.changed() {
            again.put(&k, &v, known, none).or_else(|| again.knob(&k).map(|(x, _)| Ok(*x = v.as_f64().unwrap() as f32))).unwrap().unwrap();
        }
        assert_eq!(again, m);
        let mut t = m.clone();
        t.tame(known);
        assert_eq!(t, m);
        assert_eq!(serde_json::from_str::<Moves>(&serde_json::to_string(&m).unwrap()).unwrap(), m);
    }
}
