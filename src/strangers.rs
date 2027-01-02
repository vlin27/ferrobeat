//! Finds the names in a song file that nothing reads. The app never writes any, but people and assistants who
//! write songs by hand misspell them, and then nothing happens.

use crate::auto::{self, Curve, Point, Target};
use crate::model::*;
use crate::sections::Section;
use crate::sounds::split_effect;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// More than this is one mistake made over and over.
const MOST: usize = 40;

/// What a song file says that has no effect, in plain words. `p` is the song as it was read.
pub fn find(file: &Value, p: &Project) -> Vec<String> {
    let mut f = Finder::default();
    f.song(file, p);
    let more = f.out.len().saturating_sub(MOST);
    f.out.truncate(MOST);
    if more > 0 {
        f.out.push(format!("And {more} more."));
    }
    f.out
}

#[derive(Default)]
struct Finder {
    out: Vec<String>,
    /// Names already found to be read, so that ten thousand notes cost no more than one.
    known: HashSet<String>,
}

fn list<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = (usize, &'a Value)> {
    v.get(k).and_then(Value::as_array).into_iter().flatten().enumerate()
}
fn called(what: &str, i: usize, v: &Value) -> String {
    match v.get("name").and_then(Value::as_str) {
        Some(n) if !n.is_empty() => format!("{what} {i} ({n})"),
        _ => format!("{what} {i}"),
    }
}

impl Finder {
    fn say(&mut self, place: &str, text: impl std::fmt::Display) {
        let line = format!("{place}: {text}");
        if !self.out.contains(&line) {
            self.out.push(line);
        }
    }
    fn unknown(&mut self, place: &str, name: &str) {
        // Levels are apart by a line break, since a name can have a dot in it. The place already says which plugin it is.
        let name = name.replace('\n', ".");
        let name =
            name.split_once('.').filter(|(head, _)| head.starts_with(char::is_uppercase)).map_or(&*name, |x| x.1);
        self.say(place, format!("there is no setting '{name}', so it does nothing."));
    }

    fn song(&mut self, file: &Value, p: &Project) {
        self.part::<Project>(
            "The song",
            file,
            &["channels", "patterns", "clips", "curves", "audio", "inserts", "lanes", "sections", "midi_links"],
            json!([]),
        );
        for (i, c) in list(file, "channels") {
            let place = called("Channel", i, c);
            self.part::<Channel>(&place, c, &["instrument"], json!({"Fm": {}}));
            if let Some((kind, v)) = c.get("instrument").and_then(Value::as_object).and_then(|m| m.iter().next()) {
                self.instrument(&format!("{place}, {kind}"), kind, v);
            }
        }
        for (i, x) in list(file, "patterns") {
            let place = called("Pattern", i, x);
            self.part::<Pattern>(&place, x, &["notes"], json!([]));
            for n in list(x, "notes").flat_map(|(_, l)| l.as_array().into_iter().flatten()) {
                self.part::<Note>(&format!("{place}, notes"), n, &[], Value::Null);
            }
        }
        for (i, x) in list(file, "clips") {
            self.part::<Clip>(&format!("Clip {i}"), x, &[], Value::Null);
        }
        for (i, x) in list(file, "audio") {
            self.part::<AudioClip>(&called("Audio clip", i, x), x, &[], Value::Null);
        }
        for (i, x) in list(file, "lanes") {
            self.part::<Lane>(&called("Lane", i, x), x, &[], Value::Null);
        }
        for (i, x) in list(file, "sections") {
            self.part::<Section>(&called("Section", i, x), x, &[], Value::Null);
        }
        for (i, x) in list(file, "inserts") {
            let place = called("Insert", i, x);
            self.part::<Insert>(&place, x, &["fx"], json!([]));
            self.chain(&place, x.get("fx"));
        }
        for (i, x) in list(file, "midi_links") {
            self.part::<crate::controller::Link>(&format!("MIDI link {i}"), x, &[], Value::Null);
        }
        let mut p = p.clone();
        for (i, x) in list(file, "curves") {
            let place = format!("Curve {i}");
            self.part::<Curve>(&place, x, &["points"], json!([]));
            for (_, q) in list(x, "points") {
                self.part::<Point>(&format!("{place}, points"), q, &[], Value::Null);
            }
            let Some(target) = x.get("target").and_then(|t| serde_json::from_value::<Target>(t.clone()).ok()) else {
                continue;
            };
            let (owner, setting) = match &target {
                Target::Channel { channel, setting } => (format!("channel {channel}"), setting),
                Target::Insert { insert, setting } => (format!("insert {insert}"), setting),
                _ => continue,
            };
            // Up to version 6 a curve named the setting alone, and it finds the insert's first effect that has it.
            let old = match &target {
                Target::Insert { insert, setting } => {
                    let kind = crate::sounds::effect_with(setting);
                    kind.is_some()
                        && p.inserts.get(*insert).is_some_and(|i| i.fx.iter().any(|s| Some(s.effect.kind()) == kind))
                }
                _ => false,
            };
            if !old && auto::setting(&mut p, &target).is_none() {
                self.say(
                    &place,
                    format!("'{setting}' of {owner} is no setting that a curve can move, so it does nothing."),
                );
            }
        }
    }

    /// Checks every name in something that is read as a `T`. The fields in `apart` are checked elsewhere, and
    /// `instead` stands in for them.
    fn part<T: DeserializeOwned>(&mut self, place: &str, v: &Value, apart: &[&str], instead: Value) {
        let mut v = v.clone();
        let Some(m) = v.as_object_mut() else { return };
        for k in apart {
            self.known.insert(format!("{} {k}", std::any::type_name::<T>()));
            if let Some(x) = m.get_mut(*k) {
                *x = instead.clone();
            }
        }
        let mut whole = v.clone();
        self.names::<T>(place, std::any::type_name::<T>(), &mut whole, &v, "", "");
    }

    /// Goes through the names below `at`. A name is read if a value that cannot be right there is refused.
    fn names<T: DeserializeOwned>(
        &mut self,
        place: &str,
        kind: &str,
        whole: &mut Value,
        v: &Value,
        at: &str,
        path: &str,
    ) {
        if let Some(l) = v.as_array() {
            for (i, x) in l.iter().enumerate() {
                // All items of a list are of one kind.
                self.names::<T>(place, kind, whole, x, &format!("{at}/{i}"), path);
            }
        }
        for (k, x) in v.as_object().into_iter().flatten() {
            let here = format!("{at}/{}", k.replace('~', "~0").replace('/', "~1"));
            let name = if path.is_empty() { k.clone() } else { format!("{path}\n{k}") };
            let id = format!("{kind} {name}");
            if !self.known.contains(&id) {
                let refused = [json!(true), json!({"\0": 0})].into_iter().any(|wrong| {
                    let Some(spot) = whole.pointer_mut(&here) else { return true };
                    let right = std::mem::replace(spot, wrong);
                    let r = T::deserialize(&*whole).is_err();
                    if let Some(spot) = whole.pointer_mut(&here) {
                        *spot = right;
                    }
                    r
                });
                if !refused {
                    self.unknown(place, &name);
                    continue;
                }
                self.known.insert(id);
            }
            self.names::<T>(place, kind, whole, x, &here, &name);
        }
    }

    fn instrument(&mut self, place: &str, kind: &str, v: &Value) {
        let one = |v: &Value| serde_json::from_value::<Instrument>(json!({kind: v})).ok();
        match one(v) {
            Some(Instrument::SuperSynth(s)) => self.flat(place, v, *s, SuperSynth::put),
            Some(Instrument::StringsKeys(s)) => self.flat(place, v, *s, StringsKeys::put),
            Some(Instrument::SuperSampler(s)) => self.flat(place, v, *s, SuperSampler::put),
            Some(_) => {
                let mut rest = v.clone();
                if let Some(fx) = rest.get_mut("fx") {
                    *fx = json!([]);
                }
                self.part::<Instrument>(place, &json!({kind: rest}), &[], Value::Null);
                self.chain(place, v.get("fx"));
            }
            None => {}
        }
    }

    /// The instruments whose names are all in one list, such as `osc1.level`.
    fn flat<T: Settings>(
        &mut self,
        place: &str,
        v: &Value,
        mut s: T,
        put: impl Fn(&mut T, &str, &Value) -> Option<Result<(), String>>,
    ) {
        for (k, x) in v.as_object().into_iter().flatten() {
            if k == "effects" || k.ends_with(".effects") {
                self.chain(place, Some(x));
            } else if s.knob(k).is_some() {
                if !x.is_number() {
                    self.say(place, format!("'{k}' must be a number, so it was left out."));
                }
            } else {
                match put(&mut s, k, x) {
                    None => self.unknown(place, k),
                    Some(Err(e)) => self.say(place, format!("'{k}' was left out. {e}")),
                    Some(Ok(())) => {}
                }
            }
        }
    }

    fn chain(&mut self, place: &str, fx: Option<&Value>) {
        // Up to version 6 it was one long list of settings, and not a list of effects.
        let Some(l) = fx.and_then(Value::as_array) else { return };
        for (i, x) in l.iter().enumerate() {
            let short = x.get("kind").and_then(Value::as_str).map(|k| (k, x.get("settings")));
            let long = x
                .get("effect")
                .and_then(Value::as_object)
                .and_then(|m| m.iter().next())
                .map(|(k, v)| (k.as_str(), Some(v)));
            let Some((kind, Some(v))) = long.or(short) else {
                self.say(place, format!("effect {i} cannot be read, and may take the whole chain with it."));
                continue;
            };
            let place = format!("{place}, effect {i} ({kind})");
            let Ok(k) = serde_json::from_value::<FxKind>(json!(kind)) else {
                self.say(&place, "there is no such effect.");
                continue;
            };
            let empty = Map::new();
            let all = v.as_object().unwrap_or(&empty);
            // Names such as spread.on, which are read one by one.
            let (nested, flat) = if k.large() { split_effect(k, all.clone()) } else { (all.clone(), Map::new()) };
            for (n, x) in flat {
                if n == "preset" {
                    self.unknown(&place, &n);
                } else if let Err(e) = Effect::new(k).turn(&Map::from_iter([(n.clone(), x)])) {
                    self.say(&place, format!("'{n}' was left out. {e}"));
                }
            }
            let nested = json!({kind: nested});
            match serde_json::from_value::<Effect>(nested.clone()) {
                Ok(_) => self.part::<Effect>(&place, &nested, &[], Value::Null),
                Err(e) => self.say(&place, format!("it cannot be read, and takes the whole chain with it: {e}.")),
            }
            if x.get("effect").is_some() {
                self.part::<Slot>(&place, x, &["effect"], json!({"Eq": {}}));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine;

    fn read(v: &Value) -> Project {
        serde_json::from_value(v.clone()).unwrap()
    }
    /// A song with everything in it: all effects, all instruments, and effects inside them.
    fn full() -> Project {
        let mut p = Project::demo();
        for (i, k) in FxKind::ALL.iter().enumerate() {
            p.inserts[1 + i % 8].add_effect(*k);
        }
        let mut s = SuperSynth::default();
        crate::tools::turn_synth(&mut s, &json!({"stack": 2, "stack2.osc1.wave": "Square", "links": [{"from": "Lfo1", "to": "osc1.level", "amount": 0.5}]})).unwrap();
        let mut all = vec![
            Instrument::SuperSynth(Box::new(s)),
            Instrument::Bass(Box::default()),
            Instrument::Drums(Box::default()),
            Instrument::StringsKeys(Box::default()),
            Instrument::SuperSampler(Box::default()),
        ];
        for i in &mut all {
            i.chains(|fx| {
                crate::sounds::put_slot(fx, 0, FxKind::Chorus);
                crate::sounds::put_slot(fx, 1, FxKind::Stereo);
            });
        }
        for (i, x) in all.into_iter().enumerate() {
            p.channels[i].instrument = x;
        }
        p.add_curve(auto::Owner::Channel(0).target("osc1.level"), 0.5);
        let target = auto::Owner::Channel(0).target("osc1.level");
        p.link_knob(crate::controller::Link { control: 21, channel: 0, turn: Default::default(), target });
        p
    }

    #[test]
    fn the_app_writes_nothing_strange() {
        for p in [full(), Project::demo(), Project::empty()] {
            let v = serde_json::to_value(&p).unwrap();
            assert_eq!(find(&v, &p), Vec::<String>::new());
            assert!(read(&v) == p);
        }
    }

    #[test]
    fn misspelled_names_are_told_of() {
        let good = serde_json::to_value(full()).unwrap();
        let fx = |k: &str| {
            let at = |i: usize, l: &Value| {
                l["fx"].as_array().unwrap().iter().position(|s| s["effect"].get(k).is_some()).map(|n| (i, n))
            };
            good["inserts"].as_array().unwrap().iter().enumerate().find_map(|(i, l)| at(i, l)).unwrap()
        };
        let ((ci, cn), (si, sn)) = (fx("Comp"), fx("Stereo"));
        for (at, name) in [
            ("".to_string(), "tempoo"),
            ("/channels/0".into(), "volum"),
            ("/channels/0/instrument/SuperSynth".into(), "osc1.levl"),
            ("/channels/1/instrument/Bass".into(), "cutof"),
            ("/channels/1/instrument/Bass".into(), "line.mode"),
            ("/channels/1/instrument/Bass/fx/0/effect/Chorus".into(), "chorus_mixx"),
            ("/channels/3/instrument/StringsKeys".into(), "amp.driv"),
            ("/channels/4/instrument/SuperSampler".into(), "nothing"),
            (format!("/inserts/{ci}/fx/{cn}/effect/Comp"), "threshhold"),
            (format!("/inserts/{ci}/fx/{cn}"), "off"),
            (format!("/inserts/{si}/fx/{sn}/effect/Stereo"), "spread.onn"),
            (format!("/inserts/{si}/fx/{sn}/effect/Stereo"), "spread"),
            (format!("/inserts/{si}/fx/{sn}/effect/Stereo/sound/spread"), "amont"),
            ("/clips/0".into(), "ofset"),
        ] {
            let mut v = good.clone();
            v.pointer_mut(&at).unwrap()[name] = json!(1);
            let p = read(&v);
            assert!(p == full(), "{at} {name} changes nothing");
            let told = find(&v, &p);
            assert!(told.len() == 1 && told[0].contains(name), "{at} {name}: {told:?}");
        }
        let mut v = good.clone();
        v["curves"][0]["target"]["channel"]["setting"] = json!("osc1.levl");
        assert!(find(&v, &read(&v))[0].contains("osc1.levl"));
        v["curves"][0]["target"] = json!({"insert": {"insert": ci, "setting": "threshold"}});
        assert_eq!(find(&v, &read(&v)), Vec::<String>::new(), "as old songs name it");
        let mut v = good.clone();
        v["inserts"][si]["fx"][sn]["effect"]["Stereo"]["spread.amount"] = json!(9);
        assert!(find(&v, &read(&v))[0].contains("must be from"));
    }

    #[test]
    fn large_effects_read_both_forms() {
        for k in FxKind::ALL.iter().filter(|k| k.large()) {
            // Every number and switch away from where it starts, by the names of get_sounds.
            let mut e = Effect::new(*k);
            for (head, about) in k.describe().as_object().unwrap() {
                let inside = about.get("settings").and_then(Value::as_object);
                let names = inside.map_or(vec![(head.clone(), about.clone())], |m| {
                    m.iter().map(|(n, a)| (format!("{head}.{n}"), a.clone())).collect()
                });
                for (n, a) in names {
                    let new = match (a["from"].as_f64(), a["to"].as_f64(), a["default"].as_bool()) {
                        (Some(lo), Some(hi), _) => json!(lo + (hi - lo) * 0.3),
                        (_, _, Some(b)) => json!(!b),
                        _ => continue,
                    };
                    e.turn(&Map::from_iter([(n.clone(), new)])).unwrap_or_else(|x| panic!("{k:?} {n}: {x}"));
                }
            }
            let flat = e.changed();
            assert!(flat.as_object().unwrap().len() > 10, "{k:?}");
            let slot = |inside: Value| json!({"id": 1, "on": true, "effect": {format!("{k:?}"): inside}});
            let a: Slot = serde_json::from_value(slot(flat.clone())).unwrap_or_else(|x| panic!("{k:?}: {x} {flat}"));
            let b: Slot =
                serde_json::from_value(serde_json::to_value(Slot { id: 1, on: true, effect: e }).unwrap()).unwrap();
            assert_eq!(a.effect.changed(), b.effect.changed(), "{k:?}");
        }
        // Both at once, and it is heard.
        let mut p = Project::demo();
        let dry = engine::render(engine::Song::compile(&p, vec![None; p.channels.len()], 0), true, 16000);
        let text = json!({"id": 1, "on": true, "effect": {"Stereo": {"sound": {"spread": {"amount": 0.8}}, "spread.on": true}}});
        p.inserts[0].fx = vec![serde_json::from_value(text).unwrap()];
        assert!(engine::render(engine::Song::compile(&p, vec![None; p.channels.len()], 0), true, 16000) != dry);
    }
}
