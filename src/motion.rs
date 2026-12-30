//! Movement that the larger instruments share: envelopes, wobbles, macro knobs and a pad, and the links
//! from these to any other knob of the instrument.

use crate::sounds::{Range, Settings, choices, round, settings, tame};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

pub const ENVS: usize = 6;
pub const LFOS: usize = 6;
pub const MACROS: usize = 8;
pub const MAX_LINKS: usize = 32;

choices!(
    /// The movement of a wobble.
    Shape {
        Sine "Sine", Triangle "Triangle", Rise "Rise", Fall "Fall", Square "Square", Steps "Random steps",
        Drift "Random drift",
    }
);
choices!(
    /// What can turn a knob.
    Source {
        Always "Always", Volume "Volume envelope", Filter "Filter envelope",
        Env1 "Envelope 1", Env2 "Envelope 2", Env3 "Envelope 3", Env4 "Envelope 4", Env5 "Envelope 5", Env6 "Envelope 6",
        Lfo1 "Wobble 1", Lfo2 "Wobble 2", Lfo3 "Wobble 3", Lfo4 "Wobble 4", Lfo5 "Wobble 5", Lfo6 "Wobble 6",
        Macro1 "Macro 1", Macro2 "Macro 2", Macro3 "Macro 3", Macro4 "Macro 4",
        Macro5 "Macro 5", Macro6 "Macro 6", Macro7 "Macro 7", Macro8 "Macro 8",
        PadX "Pad, left to right", PadY "Pad, bottom to top",
        Velocity "How hard the note is", Key "How high the note is", Accent "Accent", Random "Random, per note",
        Sweep "Sweep of the note",
    }
);

settings!(
    /// A shape that every note plays once.
    #[derive(Copy)]
    Env {
        again: bool = false, "Start over for as long as the note is held";
        ---
        delay = 0.0 in 0.0, 4.0, "Wait before it begins, in seconds";
        attack = 0.01 in 0.001, 8.0 log, "Time to rise to the top, in seconds";
        hold = 0.0 in 0.0, 4.0, "Time at the top, in seconds";
        decay = 0.3 in 0.005, 8.0 log, "Time to fall to its sustain level, in seconds";
        sustain = 0.0 in 0.0, 1.0, "What is left of it while the note is held";
        release = 0.2 in 0.005, 8.0 log, "Time to fall to nothing after the note, in seconds";
    }
);
settings!(
    /// A movement that repeats.
    #[derive(Copy)]
    Lfo {
        shape: Shape = Shape::Sine, "Sine, Triangle, Rise, Fall, Square, Steps (random steps) or Drift (random, smooth)";
        sync: bool = true, "Time it by 'steps', in step with the song, instead of by 'rate'";
        free: bool = false, "Keep running, instead of starting over with every note";
        up: bool = false, "Only push upwards, instead of up and down";
        ---
        rate = 4.0 in 0.02, 50.0 log, "Speed in Hz";
        steps = 4.0 in 0.25, 128.0 log, "Length in steps of the song. 4 is a beat, 16 a bar";
        phase = 0.0 in 0.0, 1.0, "Where in its movement it starts";
        rise = 0.0 in 0.0, 8.0, "Seconds until it is at full strength";
    }
);

/// One source turning one knob.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Link {
    pub from: Source,
    /// Scales it, so that for example a macro sets how strong a wobble is.
    #[serde(default = "always")]
    pub by: Source,
    /// The name of the knob.
    pub to: String,
    /// How far it turns the knob, as a part of the knob's whole way. Below 0 it turns the knob down.
    pub amount: f32,
}
fn always() -> Source {
    Source::Always
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Links {
    pub env: [Env; ENVS],
    pub lfo: [Lfo; LFOS],
    /// Where the macro knobs stand, 0 to 1, and what they are called.
    pub macros: [f32; MACROS],
    pub names: [String; MACROS],
    /// The pad, left to right and bottom to top, 0 to 1.
    pub pad: [f32; 2],
    pub links: Vec<Link>,
}

const UNIT: Range = Range { lo: 0.0, hi: 1.0, log: false };

/// Splits `lfo3` into `lfo` and 2.
fn numbered(head: &str) -> Option<(&str, usize)> {
    let at = head.find(|c: char| c.is_ascii_digit())?;
    Some((&head[..at], head[at..].parse::<usize>().ok()?.checked_sub(1)?))
}

impl Links {
    /// A number by its name, such as `lfo1.rate`, `env2.attack`, `macro3` or `pad.x`. Runs on the audio
    /// thread, so it must not allocate.
    pub fn knob(&mut self, name: &str) -> Option<(&mut f32, Range)> {
        match name.split_once('.') {
            Some(("pad", "x")) => Some((&mut self.pad[0], UNIT)),
            Some(("pad", "y")) => Some((&mut self.pad[1], UNIT)),
            Some((head, rest)) => match numbered(head)? {
                ("env", i) => self.env.get_mut(i)?.knob(rest),
                ("lfo", i) => self.lfo.get_mut(i)?.knob(rest),
                _ => None,
            },
            None => match numbered(name)? {
                ("macro", i) => Some((self.macros.get_mut(i)?, UNIT)),
                _ => None,
            },
        }
    }
    pub fn tame(&mut self, known: impl Fn(&str) -> bool) {
        self.env.iter_mut().for_each(Settings::tame);
        self.lfo.iter_mut().for_each(Settings::tame);
        self.macros.iter_mut().chain(&mut self.pad).for_each(|v| tame(v, 0.0, 1.0));
        self.links.truncate(MAX_LINKS);
        let own = Links { links: vec![], ..self.clone() };
        self.links.retain(|l| known(&l.to) || own.moves(&l.to));
        self.links.iter_mut().for_each(|l| tame(&mut l.amount, -1.0, 1.0));
    }
    /// Everything that differs from `base`, by the names an assistant uses.
    pub fn changed(&self, base: &Links) -> Map<String, Value> {
        let mut m = Map::new();
        let mut put = |head: String, v: Value| {
            for (k, v) in v.as_object().into_iter().flatten() {
                m.insert(format!("{head}.{k}"), v.clone());
            }
        };
        for i in 0..ENVS {
            put(format!("env{}", i + 1), crate::sounds::changed(&self.env[i], &base.env[i]));
        }
        for i in 0..LFOS {
            put(format!("lfo{}", i + 1), crate::sounds::changed(&self.lfo[i], &base.lfo[i]));
        }
        for i in 0..MACROS {
            if self.macros[i] != base.macros[i] {
                m.insert(format!("macro{}", i + 1), json!(self.macros[i]));
            }
            if self.names[i] != base.names[i] {
                m.insert(format!("macro{}.name", i + 1), json!(self.names[i]));
            }
        }
        for (i, k) in ["pad.x", "pad.y"].into_iter().enumerate() {
            if self.pad[i] != base.pad[i] {
                m.insert(k.into(), json!(self.pad[i]));
            }
        }
        if self.links != base.links {
            m.insert("links".into(), json!(self.links));
        }
        m
    }
    /// Sets one of those that is not a plain number. `None` if the name is not one of these.
    pub fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>> {
        fn part<T: Settings + serde::de::DeserializeOwned>(t: &mut T, k: &str, v: &Value) -> Result<(), String> {
            let mut all = json!(t);
            let m = all.as_object_mut().ok_or("nothing to set")?;
            if m.insert(k.into(), v.clone()).is_none() {
                return Err(format!("There is no setting '{k}'."));
            }
            *t = serde_json::from_value(all).map_err(|e| format!("'{k}' is not valid: {e}"))?;
            Ok(())
        }
        if name == "links" {
            return Some(match serde_json::from_value::<Vec<Link>>(v.clone()) {
                Ok(l) if l.len() > MAX_LINKS => Err(format!("There can be {MAX_LINKS} links at most.")),
                Ok(l) => {
                    self.links = l;
                    Ok(())
                }
                Err(e) => Err(format!("'links' is not valid: {e}")),
            });
        }
        let (head, rest) = name.split_once('.')?;
        Some(match numbered(head)? {
            ("env", i) => part(self.env.get_mut(i)?, rest, v),
            ("lfo", i) => part(self.lfo.get_mut(i)?, rest, v),
            ("macro", i) if rest == "name" => match v.as_str() {
                Some(s) => {
                    *self.names.get_mut(i)? = s.chars().take(24).collect();
                    Ok(())
                }
                None => Err(format!("'{name}' must be text")),
            },
            _ => return None,
        })
    }
    pub fn describe() -> Map<String, Value> {
        let sources: Vec<_> = Source::ALL.iter().map(|s| json!({"name": s, "about": s.label()})).collect();
        let mut m = Map::new();
        m.insert("lfo1".into(), json!({
            "about": "Wobble 1 of 6. Write lfo1.rate and so on, up to lfo6", "settings": Lfo::describe()}));
        m.insert("env1".into(), json!({
            "about": "Envelope 1 of 6, a shape every note plays. Write env1.attack and so on, up to env6", "settings": Env::describe()}));
        m.insert("macro1".into(), json!({
            "about": "Macro knob 1 of 8, up to macro8. It does what its links say. macro1.name names it", "from": 0, "to": 1}));
        m.insert("pad.x".into(), json!({"about": "The pad, left to right. Does what its links say", "from": 0, "to": 1}));
        m.insert("pad.y".into(), json!({"about": "The pad, bottom to top", "from": 0, "to": 1}));
        m.insert("links".into(), json!({
            "about": "A list of at most 32: what turns which knob. {from: source, to: knob of this instrument, or of a wobble or envelope such as lfo1.rate, amount: -1 to 1 as a part of the knob's whole way, by: a second source that scales it, or leave it out}. Replaces the whole list",
            "sources": sources}));
        m
    }
    /// Whether a link may turn this: a setting of one of the envelopes or wobbles.
    pub fn moves(&self, name: &str) -> bool {
        name.split_once('.').is_some_and(|(head, _)| head != "pad") && self.clone().knob(name).is_some()
    }
    /// The envelopes and wobbles with their own knobs turned by the links.
    pub fn bent(&self, now: &[f32; SOURCES]) -> ([Env; ENVS], [Lfo; LFOS]) {
        let (mut env, mut lfo) = (self.env, self.lfo);
        for l in &self.links {
            let by = now[l.from as usize] * now[l.by as usize] * l.amount;
            if by == 0.0 {
                continue;
            }
            let Some((head, rest)) = l.to.split_once('.') else { continue };
            let k = match numbered(head) {
                Some(("env", i)) => env.get_mut(i).and_then(|e| e.knob(rest)),
                Some(("lfo", i)) => lfo.get_mut(i).and_then(|e| e.knob(rest)),
                _ => None,
            };
            if let Some((v, r)) = k {
                *v = r.real(r.height(*v) + by).clamp(r.lo, r.hi);
            }
        }
        (env, lfo)
    }
    /// Turns the knobs of `t` by what the links say, given how far each source is.
    pub fn bend<T: Settings>(&self, t: &mut T, now: &[f32; SOURCES]) {
        turn(&self.links, t, now);
    }
}
/// Turns the knobs of `t` that these links name, given how far each source is.
pub fn turn<T: Settings>(links: &[Link], t: &mut T, now: &[f32; SOURCES]) {
    for l in links {
        let by = now[l.from as usize] * now[l.by as usize] * l.amount;
        if by != 0.0
            && let Some((v, r)) = t.knob(&l.to)
        {
            *v = r.real(r.height(*v) + by).clamp(r.lo, r.hi);
        }
    }
}
pub const SOURCES: usize = Source::ALL.len();
