//! The ready-made drums, kits and beats of the Drums instrument. They are written in `drumkits.json` with the names
//! an assistant uses, so each of them could also be made by hand.

use crate::drums::{Beat, Drums, Pad};
use crate::model::Instrument;
use crate::presets::Preset;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::sync::LazyLock;

#[derive(Deserialize)]
struct File {
    drums: Vec<Group>,
    kits: Vec<Written>,
    beats: Vec<WrittenBeat>,
}
#[derive(Deserialize)]
struct Group {
    name: String,
    sounds: Vec<Written>,
}
#[derive(Deserialize)]
struct Written {
    name: String,
    about: String,
    settings: Map<String, Value>,
}
#[derive(Deserialize)]
struct WrittenBeat {
    name: String,
    about: String,
    rows: Value,
}

/// Something ready-made, with what it is good for.
pub struct Ready<T> {
    pub group: String,
    pub name: String,
    pub about: String,
    pub made: T,
}

static FILE: LazyLock<File> =
    LazyLock::new(|| serde_json::from_str(include_str!("drumkits.json")).expect("drumkits.json is well formed"));

static DRUMS: LazyLock<Vec<Ready<Pad>>> = LazyLock::new(|| {
    let one = |g: &Group, w: &Written| {
        let mut d = Drums::default();
        d.put("pad1", &Value::Object(w.settings.clone())).expect("a pad").unwrap_or_else(|e| panic!("{}: {e}", w.name));
        let mut made = d.pads.swap_remove(0);
        (made.name, made.ready) = (w.name.clone(), w.name.clone());
        Ready { group: g.name.clone(), name: w.name.clone(), about: w.about.clone(), made }
    };
    FILE.drums.iter().flat_map(|g| g.sounds.iter().map(move |w| one(g, w))).collect()
});
static KITS: LazyLock<Vec<Ready<Drums>>> = LazyLock::new(|| {
    let one = |w: &Written| {
        let mut made = Drums::default();
        crate::tools::turn_drums(&mut made, &Value::Object(w.settings.clone())).unwrap_or_else(|e| panic!("{}: {e}", w.name));
        Ready { group: "Drum kits in one".into(), name: w.name.clone(), about: w.about.clone(), made }
    };
    FILE.kits.iter().map(one).collect()
});
static BEATS: LazyLock<Vec<Ready<Beat>>> = LazyLock::new(|| {
    let d = Drums::default();
    let one = |w: &WrittenBeat| {
        let made = d.read_beat(&w.rows).unwrap_or_else(|e| panic!("{}: {e}", w.name));
        Ready { group: String::new(), name: w.name.clone(), about: w.about.clone(), made }
    };
    FILE.beats.iter().map(one).collect()
});

fn find<'a, T>(all: &'a [Ready<T>], name: &str) -> Option<&'a T> {
    all.iter().find(|r| r.name.eq_ignore_ascii_case(name.trim())).map(|r| &r.made)
}
pub fn drums() -> &'static [Ready<Pad>] {
    &DRUMS
}
pub fn kits() -> &'static [Ready<Drums>] {
    &KITS
}
pub fn beats() -> &'static [Ready<Beat>] {
    &BEATS
}
pub fn drum(name: &str) -> Option<&'static Pad> {
    find(&DRUMS, name).or_else(|| find(crate::genre_sounds::drums(), name))
}
pub fn kit(name: &str) -> Option<&'static Drums> {
    find(&KITS, name)
}
pub fn beat(name: &str) -> Option<&'static Beat> {
    find(&BEATS, name)
}

/// The kits as sounds for a channel.
pub fn sounds() -> Vec<Preset> {
    let one = |k: &Ready<Drums>| Preset {
        name: k.name.clone(),
        group: k.group.clone(),
        about: k.about.clone(),
        instrument: Instrument::Drums(Box::new(k.made.clone())),
        mono: false,
        glide: 0.0,
    };
    kits().iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drums::Pad;
    use crate::model::*;
    use crate::{engine, listen};

    /// How loud a hit of each kind is against a kick. Hats and cymbals stay well behind.
    fn target(name: &str, group: &str) -> f32 {
        TOP + match (name, group) {
            ("Rim spark" | "Brush snare", _) => -8.0,
            ("Thin ride" | "Dark ride", _) => -17.0,
            (_, "Kicks") => 0.0,
            (_, "Snares") => -3.0,
            (_, "Claps") => -4.0,
            (_, "Hi-hats") => -13.0,
            (_, "Cymbals") => -14.0,
            (_, "Toms") => -4.0,
            _ => -7.0,
        }
    }
    const TOP: f32 = -33.0;

    fn hear(d: &Drums, notes: Vec<Note>, steps: u32) -> Vec<[f32; 2]> {
        let mut p = Project::empty();
        p.channels.truncate(1);
        p.patterns[0].notes.truncate(1);
        p.patterns[0].steps = steps;
        let c = &mut p.channels[0];
        (c.instrument, c.volume) = (Instrument::Drums(Box::new(d.clone())), 0.75);
        p.patterns[0].notes[0] = notes;
        p.sanitize();
        engine::render_part(engine::Song::compile(&p, vec![None], 0), false, 48000, None, true).master
    }
    fn hit(p: &Pad, vel: f32) -> Vec<[f32; 2]> {
        let mut d = Drums::default();
        d.pads = vec![p.clone()];
        d.pads[0].key = 36;
        d.pads[0].sound.human = 0.0;
        hear(&d, vec![Note::new(0, STEP, 36, vel)], 16)
    }
    fn to_db(x: f32) -> f32 {
        20.0 * x.max(1e-6).log10()
    }
    fn top(x: &[[f32; 2]]) -> f32 {
        x.iter().flatten().fold(0f32, |a, v| a.max(v.abs()))
    }
    /// How loud the first tenth of a second is, which is what the ear takes a hit by, halfway between the ear's measure and the plain level, as for the basses.
    fn loud(x: &[[f32; 2]]) -> f32 {
        let mut w = x[..19300].to_vec();
        w[4800..].fill([0.0; 2]);
        let plain = to_db((w.iter().flatten().map(|v| v * v).sum::<f32>() / w.len() as f32).sqrt());
        (listen::loudness(&w, 48000.0).unwrap_or(-70.0) as f32 + plain) / 2.0
    }
    /// The strength of thirds of octaves in the first moments and after them, whatever the loudness.
    fn print(x: &[[f32; 2]]) -> Vec<f32> {
        let (mut v, all) = (vec![], 0.7 / top(x));
        for (from, n) in [(0, 1200), (1200, 2400), (3600, 6000), (9600, 9600)] {
            for b in 0..15 {
                let mut sum = 0.0;
                for k in 0..3 {
                    let hz = 45.0 * 2f32.powf((b as f32 + k as f32 / 3.0) * 0.58);
                    let (mut re, mut im) = (0.0, 0.0);
                    for (i, f) in x[from..from + n].iter().enumerate() {
                        let (s, c) = (i as f32 * hz / 48000.0 * std::f32::consts::TAU).sin_cos();
                        (re, im) = (re + (f[0] + f[1]) * c, im + (f[0] + f[1]) * s);
                    }
                    sum += all * all * (re * re + im * im) / n as f32;
                }
                v.push(10.0 * (sum + 1e-3).log10());
            }
        }
        let mid = v.iter().sum::<f32>() / v.len() as f32;
        v.iter().map(|x| x - mid).collect()
    }

    #[test]
    fn the_drums_are_balanced_clean_and_all_different() {
        let all: Vec<_> = std::thread::scope(|t| {
            let one = |r: &'static Ready<Pad>| (r, hit(&r.made, 0.8), hit(&r.made, 1.0));
            let runs: Vec<_> = drums().chunks(11).map(|c| t.spawn(move || c.iter().map(one).collect::<Vec<_>>())).collect();
            runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
        });
        assert!(all.len() >= 40);
        let mut wrong = vec![];
        for (r, x, hard) in &all {
            let (l, want) = (loud(x), target(&r.name, &r.group));
            println!("LEVEL {}|{l:.2}|{want}|{:.2}", r.name, to_db(top(hard)));
            if (l - want).abs() > 0.5 || top(hard) > FULL {
                wrong.push(&r.name);
            }
        }
        let prints: Vec<_> = all.iter().map(|(_, x, _)| print(x)).collect();
        let mut close = vec![];
        for i in 0..all.len() {
            for j in 0..i {
                let d = prints[i].iter().zip(&prints[j]).map(|(a, b)| (a - b).powi(2)).sum::<f32>();
                close.push(((d / prints[i].len() as f32).sqrt(), &all[i].0.name, &all[j].0.name));
            }
        }
        close.sort_by(|a, b| a.0.total_cmp(&b.0));
        for c in &close[..10] {
            println!("CLOSE {c:?}");
        }
        assert!(wrong.is_empty(), "too loud or too soft: {wrong:?}");
        // Two hats differ in grain, which this hardly sees, so they come out closest.
        assert!(close[0].0 > 1.8, "{:?} are nearly the same", close[0]);
    }

    /// Every hat is soft and short, "ts" and not "tsu": nothing rings on below it.
    #[test]
    fn closed_hats_have_no_low_tail() {
        for r in drums().iter().filter(|r| r.group == "Hi-hats" && !r.name.starts_with("Open")) {
            let x = hit(&r.made, 0.8);
            let part = |from: usize, low: bool| {
                let w = &x[from..from + 2400];
                let mut sum = 0.0;
                for k in 0..60 {
                    let hz = if low { 100.0 + k as f32 * 40.0 } else { 5000.0 + k as f32 * 200.0 };
                    let (mut re, mut im) = (0.0, 0.0);
                    for (i, f) in w.iter().enumerate() {
                        let (s, c) = (i as f32 * hz / 48000.0 * std::f32::consts::TAU).sin_cos();
                        (re, im) = (re + f[0] * c, im + f[0] * s);
                    }
                    sum += re * re + im * im;
                }
                10.0 * (sum + 1e-9).log10()
            };
            let (start, tail) = (part(0, true) - part(0, false), part(3600, true) - part(0, false));
            println!("HAT {}: under 2500 Hz {start:.1} dB at the hit, {tail:.1} dB after 75 ms", r.name);
            assert!(start < -12.0 && tail < -30.0, "{} rings below", r.name);
        }
    }

    #[test]
    fn the_kits_are_equally_loud_with_a_beat_and_never_clip() {
        assert_eq!((kits().len(), beats().len()), (12, 25));
        let b = beat("Straight line").unwrap();
        let few = ["Broken stairs", "Slow money", "Loading dock", "Chrome sunset"].map(|n| beat(n).unwrap());
        let one = |k: &Ready<Drums>| {
            let x = hear(&k.made, b.notes(&k.made.pads, 16), 16);
            let loudest = few.iter().map(|b| top(&hear(&k.made, b.notes(&k.made.pads, b.steps as u32), b.steps as u32)));
            (listen::loudness(&x, 48000.0).unwrap() as f32, loudest.fold(0f32, f32::max))
        };
        let found: Vec<_> = std::thread::scope(|t| {
            let runs: Vec<_> = kits().chunks(3).map(|c| t.spawn(move || c.iter().map(one).collect::<Vec<_>>())).collect();
            runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
        });
        let mut wrong = vec![];
        for (k, (l, loudest)) in kits().iter().zip(found) {
            println!("KIT {}|{l:.2}|{:.2}", k.name, to_db(loudest));
            if (l - KIT).abs() > 0.7 || loudest > FULL * 1.8 {
                wrong.push(&k.name);
            }
            assert!(k.made.has_kick() && k.made.pads.len() == 16, "{}", k.name);
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }
    const KIT: f32 = -31.0;
    /// What a channel makes of a full 0 dB when its faders stand where they start.
    const FULL: f32 = 0.2305;
}
