//! Throws odd and wrong calls at the tools, and every setting at its ends at the sound.

use crate::model::*;
use crate::sounds::Settings;
use crate::{engine, tools};
use serde_json::{Map, Value, json};

/// The same numbers every time, so a failure can be found again.
struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() >> 20) as usize % n.max(1)
    }
    fn of<T: Clone>(&mut self, l: &[T]) -> T {
        l[self.below(l.len())].clone()
    }
}

/// Something that fits the schema, more or less, and now and then something that doesn't at all.
fn value(d: &mut Dice, schema: &Value, name: &str) -> Value {
    if d.below(80) == 0 {
        return d.of(&[json!(null), json!(""), json!("x"), json!(-1), json!(1e300), json!([]), json!({}), json!(true), json!(4294967296u64), json!([[]])]);
    }
    if let Some(l) = schema["enum"].as_array() {
        return d.of(l);
    }
    let types: Vec<String> = match &schema["type"] {
        Value::Array(l) => l.iter().filter_map(|t| t.as_str()).map(String::from).collect(),
        Value::String(s) => vec![s.clone()],
        _ => vec!["string".into()],
    };
    let (lo, hi) = (schema["minimum"].as_f64(), schema["maximum"].as_f64());
    match d.of(&types).as_str() {
        "integer" => match d.below(6) {
            0 => json!(hi.unwrap_or(255.0) as i64),
            1 => json!(lo.unwrap_or(0.0) as i64),
            _ => json!(d.below(9)),
        },
        "number" => match d.below(7) {
            0 => json!(hi.unwrap_or(1999.0)),
            1 => json!(lo.unwrap_or(0.0)),
            2 => json!(d.below(2000)),
            3 | 4 => json!(d.below(1000) as f64 / 1000.0),
            _ => json!(d.below(64) as f64 / 4.0),
        },
        "boolean" => json!(d.below(2) == 0),
        "array" => (0..d.below(5)).map(|_| value(d, &schema["items"], name)).collect(),
        "object" if schema["properties"].is_object() => object(d, schema),
        "object" => {
            let mut m = Map::new();
            for _ in 0..d.below(4) {
                let k = d.of(&["cutoff", "attack", "reverb_mix", "effects", "EqFilter", "Loudness", "delay_mix", "stack", "osc1.level", "kit", "pad1.tune", "macro1", "comp", "fx1.feedback", "body", "rec1.root", "links", "line.slot", "character"]);
                m.insert(k.into(), d.of(&[json!(0.5), json!(3), json!(true), json!("Warm"), json!({}), json!([{"kind": "EchoRoom"}]), json!({"mix": 0.5})]));
            }
            Value::Object(m)
        }
        _ => match name {
            "key" | "root" | "from" => json!(d.of(&["C5", "F#4", "C4", "G3", "D6", "c", "Z9", "B10"])),
            "chord" => json!(d.of(&["min7", "maj", "nope"])),
            "scale" => json!(d.of(&["Minor", "major", "nope"])),
            "hits" => json!(d.of(&["x...x...", "xxxx", "x-X-4-o.", "", "é", "x.X.9"])),
            "style" => json!(d.of(&["house", "trap", "dark liquid", "nope"])),
            "setting" if d.below(3) > 0 => json!("volume"),
            "setting" => json!(d.of(&["volume", "pan", "tempo", "cutoff", "pitch", "send_1", "send_99", "reverb_mix", "é"])),
            "preset" => json!(d.of(crate::presets::all()).name),
            "kit" => json!(crate::presets::kits()[d.below(5)].name),
            "recipe" | "recipes" | "word" | "words" => json!(d.of(&["darker", "punchy", "wide", "sad", "rainy"])),
            "change" => json!(d.of(&["quantize", "transpose", "legato", "strum", "humanize", "arp_up", "chop", "reverse", "stretch", "ramp"])),
            "action" => json!(d.of(&["add", "rename", "resize", "move", "copy", "remove"])),
            "color" => json!(d.of(&["#ffffff", "#é1234", "red", "#+12345"])),
            "path" | "paths" => json!(std::env::var("WAV").unwrap_or("/nowhere/x.wav".into())),
            _ => json!(d.of(&["Kick", "", "é ü 🥁", "a/b"])),
        },
    }
}
fn object(d: &mut Dice, schema: &Value) -> Value {
    let need: Vec<&str> = schema["required"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
    let mut m = Map::new();
    for (k, s) in schema["properties"].as_object().into_iter().flatten() {
        if if need.contains(&k.as_str()) { d.below(40) > 0 } else { d.below(3) == 0 } {
            m.insert(k.clone(), value(d, s, k));
        }
    }
    Value::Object(m)
}

fn play(p: &Project, pattern: bool) -> Result<(), String> {
    let p = p.clone();
    let r = std::panic::catch_unwind(move || {
        let recs = crate::dsp::super_sampler::load_all(&p).unwrap_or_default();
        let s = engine::Song::compile(&p, vec![None; p.channels.len()], 0).with_recs(recs);
        engine::render_part(s, !pattern, 48000, Some((0.0, 960.0)), true)
    });
    let r = r.map_err(|e| format!("panic: {:?}", e.downcast_ref::<String>()))?;
    let bad = |v: &[[f32; 2]]| v.iter().flatten().any(|x| !x.is_finite());
    if bad(&r.master) || r.taps.inserts.iter().any(|v| bad(v)) { Err("not a number".into()) } else { Ok(()) }
}

fn round_trip(p: &Project) -> Result<(), String> {
    let text = serde_json::to_string(p).map_err(|e| e.to_string())?;
    let mut q: Project = serde_json::from_str(&text).map_err(|e| format!("does not open again: {e}"))?;
    q.sanitize();
    if *p == q {
        return Ok(());
    }
    let (a, b) = (json!(p), json!(q));
    let mut out = vec![];
    diff(&a, &b, String::new(), &mut out);
    Err(format!("changes when saved: {out:?}"))
}
fn diff(a: &Value, b: &Value, at: String, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                diff(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), format!("{at}.{k}"), out);
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            x.iter().zip(y).enumerate().for_each(|(i, (x, y))| diff(x, y, format!("{at}[{i}]"), out));
        }
        _ if a != b && out.len() < 6 => out.push(format!("{at}: {a} -> {b}")),
        _ => {}
    }
}

/// Random calls never crash, change a song on an error, or make one that differs once saved and opened.
/// FUZZ=500 tries more songs, SEED=100 other ones, and WAV names a sound file to use.
#[test]
fn odd_calls() {
    let seeds: u64 = std::env::var("FUZZ").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let first: u64 = std::env::var("SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let all = tools::list();
    let all: Vec<&Value> = all.as_array().unwrap().iter().filter(|t| {
        let own = tools::edit(&mut Project::demo(), t["name"].as_str().unwrap(), &json!({}), &[]).is_some_and(|r| r.is_err());
        own || ["get_song", "set_song", "set_mixer"].iter().any(|n| t["name"] == *n)
    }).collect();
    let many = std::thread::available_parallelism().map_or(2, |n| n.get()) as u64;
    let found = std::sync::Mutex::new(std::collections::BTreeMap::<String, String>::new());
    let okay = std::sync::Mutex::new(std::collections::BTreeMap::<String, (usize, usize)>::new());
    std::thread::scope(|s| {
        for t in 0..many {
            let (all, found, okay) = (&all, &found, &okay);
            s.spawn(move || {
                for seed in (first..first + seeds).filter(|s| s % many == t) {
                    let mut d = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
                    let mut p = Project::demo();
                    let mut log = vec![];
                    for _ in 0..40 {
                        let t = d.of(all);
                        let (name, a) = (t["name"].as_str().unwrap(), object(&mut d, &t["inputSchema"]));
                        log.push(format!("{name} {a}"));
                        let before = p.clone();
                        let mut q = p.clone();
                        let r = std::panic::catch_unwind(move || {
                            let r = tools::edit(&mut q, name, &a, &[]);
                            let _ = tools::describe(&q);
                            (q, r)
                        });
                        let wrong = match r {
                            Err(e) => Some(format!("panic {:?} {:?}", e.downcast_ref::<String>(), e.downcast_ref::<&str>())),
                            Ok((q, r)) => {
                                p = q;
                                let mut o = okay.lock().unwrap();
                                let o = o.entry(name.to_string()).or_default();
                                o.1 += 1;
                                o.0 += matches!(r, Some(Ok(_))) as usize;
                                if matches!(r, Some(Err(_))) && p != before { Some("an error that changed the song".into()) } else { round_trip(&p).err() }
                            }
                        };
                        if let Some(w) = wrong {
                            let k = format!("{name}: {}", w.chars().take(300).collect::<String>());
                            found.lock().unwrap().entry(k).or_insert(log.last().unwrap().clone());
                            p = before;
                        }
                    }
                    for pattern in [false, true] {
                        if let Err(e) = play(&p, pattern) {
                            found.lock().unwrap().insert(format!("play {seed} {pattern}: {e}"), log.join("\n"));
                        }
                    }
                }
            });
        }
    });
    eprintln!("{:?}", okay.lock().unwrap());
    let f = found.lock().unwrap();
    for (k, v) in f.iter() {
        eprintln!("== {k}\n   {}", v.chars().take(1500).collect::<String>());
    }
    assert!(f.is_empty(), "{} kinds of trouble", f.len());
}

fn names(v: &Value, at: &str, out: &mut Vec<String>) {
    if let Value::Object(m) = v {
        for (k, x) in m {
            let k = if at.is_empty() { k.clone() } else { format!("{at}.{k}") };
            out.push(k.clone());
            names(x, &k, out);
            if k.ends_with(".settings") || k == "settings" {
                names(x, at, out);
            }
        }
    }
}

/// Every number of every effect and instrument at both of its ends, on its own.
#[test]
#[ignore = "takes five minutes"]
fn settings_at_their_ends() {
    let found = std::sync::Mutex::new(vec![]);
    let mut jobs: Vec<Project> = vec![];
    let mut label = vec![];
    let base = {
        let mut p = Project::empty();
        while p.channels.len() > 1 {
            p.remove_channel(0);
        }
        p.channels[0].insert = 1;
        p.patterns[0].notes[0] = vec![Note::new(0, 6 * STEP, 48, 0.9), Note::new(4 * STEP, 2 * STEP, 60, 0.3)];
        p
    };
    for k in FxKind::ALL.iter().copied() {
        let mut all = vec![];
        names(&k.describe(), "", &mut all);
        struct Knob<'a>(&'a str, Option<bool>);
        impl Edit<()> for Knob<'_> {
            fn edit<T: Settings + serde::de::DeserializeOwned>(self, s: &mut T) -> Result<(), ()> {
                let Some((v, r)) = s.knob(self.0) else { return Err(()) };
                if let Some(h) = self.1 {
                    *v = if h { r.hi } else { r.lo };
                }
                Ok(())
            }
        }
        let mut e = Effect::new(k);
        let all: Vec<String> = all.into_iter().filter(|n| e.edit(Knob(n, None)).is_ok()).collect();
        eprintln!("{k:?}: {} numbers", all.len());
        for (n, h) in all.iter().flat_map(|n| [(n, false), (n, true)]) {
            let mut p = base.clone();
            p.channels[0].instrument = Instrument::Synth(Synth::default());
            p.inserts[1].add_effect(k).effect.edit(Knob(n, Some(h))).unwrap();
            jobs.push(p);
            label.push(format!("{k:?} {n} {h}"));
        }
        for h in [false, true] {
            let mut p = base.clone();
            p.channels[0].instrument = Instrument::Synth(Synth::default());
            let s = p.inserts[1].add_effect(k);
            all.iter().for_each(|n| _ = s.effect.edit(Knob(n, Some(h))));
            jobs.push(p);
            label.push(format!("{k:?} ALL {h}"));
        }
    }
    let kinds = ["synth", "bass", "super_synth", "strings_keys", "super_sampler", "drums", "fm", "pluck", "drum", "struck", "held", "organ"];
    for kind in kinds {
        let k = if kind == "drum" { "kick" } else { kind };
        let mut p = base.clone();
        tools::edit(&mut p, "add_channel", &json!({"name": "x", "kind": k, "insert": 1}), &[]).unwrap().unwrap();
        p.remove_channel(0);
        p.patterns[0].notes = base.patterns[0].notes.clone();
        if kind == "super_sampler" {
            crate::presets::all().iter().find(|q| matches!(q.instrument, Instrument::SuperSampler(_))).unwrap().put_on(&mut p.channels[0]);
        }
        let mut all = vec![];
        let about = tools::edit(&mut p, "get_sounds", &json!({"settings": kind}), &[]).unwrap().unwrap();
        names(&about, "", &mut all);
        all.sort();
        all.dedup();
        let target = |n: &str| crate::auto::Owner::Channel(0).target(n);
        let all: Vec<String> = all.into_iter().filter(|n| !["volume", "pan", "pitch"].contains(&n.as_str()) && crate::auto::setting(&mut p, &target(n)).is_some()).collect();
        eprintln!("{kind}: {} numbers", all.len());
        for h in [false, true] {
            for n in &all {
                let mut q = p.clone();
                let s = crate::auto::setting(&mut q, &target(n)).unwrap();
                *s.value = if h { s.range.hi } else { s.range.lo };
                jobs.push(q);
                label.push(format!("{kind} {n} {h}"));
            }
            let mut q = p.clone();
            for n in &all {
                let s = crate::auto::setting(&mut q, &target(n)).unwrap();
                *s.value = if h { s.range.hi } else { s.range.lo };
            }
            jobs.push(q);
            label.push(format!("{kind} ALL {h}"));
        }
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get()) {
            s.spawn(|| {
                while let Some(p) = { jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) } {
                    let at = jobs.iter().position(|q| std::ptr::eq(q, p)).unwrap();
                    let mut p = p.clone();
                    let raw = p.clone();
                    p.sanitize();
                    // A recording that would begin after its end is played whole instead.
                    let e = if p != raw && !label[at].starts_with("super_sampler") { let mut o = vec![]; diff(&json!(raw), &json!(p), String::new(), &mut o); Err(format!("moved {o:?}")) } else { round_trip(&p) };
                    let t = std::time::Instant::now();
                    let e = e.and(play(&p, true));
                    let t = t.elapsed().as_secs_f32();
                    if let Err(e) = e {
                        found.lock().unwrap().push(format!("{}: {e}", label[at]));
                    } else if t > 4.0 {
                        found.lock().unwrap().push(format!("{}: slow {t}", label[at]));
                    }
                }
            });
        }
    });
    eprintln!("{} songs", jobs.len());
    let f = found.lock().unwrap();
    f.iter().for_each(|s| eprintln!("== {s}"));
    assert!(f.is_empty(), "{} of {}", f.len(), jobs.len());
}
