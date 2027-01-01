//! The ready-made sounds of every genre: its own drums, a kit made of them, basses, chords, leads, pads and effects.
//! They are written in `genre_sounds.json` with the names an assistant uses, so each of them could also be made by hand.

use crate::bass::Bass;
use crate::drumkits::Ready;
use crate::drums::{Drums, Pad};
use crate::model::Instrument;
use crate::presets::Preset;
use crate::strings_keys::StringsKeys;
use crate::super_synth::SuperSynth;
use crate::tools;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

#[derive(Deserialize)]
struct Genre {
    /// As the style is called in `styles.json`.
    name: String,
    drums: Vec<Written>,
    /// Settings of the kit that is made of these drums.
    kit: Value,
    sounds: Vec<Written>,
}
#[derive(Deserialize)]
struct Written {
    name: String,
    about: String,
    /// What it is for: kick, snare, bass, chords, lead and so on.
    role: String,
    /// Which instrument plays it: drums, bass, super_synth or strings_keys.
    kind: String,
    settings: Value,
}

static FILE: LazyLock<Vec<Genre>> = LazyLock::new(|| {
    // The checks read it from the disk, so that a new level does not need a new build.
    #[cfg(test)]
    let text = std::fs::read_to_string("src/genre_sounds.json").expect("genre_sounds.json is there");
    #[cfg(not(test))]
    let text = include_str!("genre_sounds.json");
    serde_json::from_str(text.as_ref()).expect("genre_sounds.json is well formed")
});

/// The name of a genre's family in the list of sounds.
fn family(genre: &str) -> String {
    format!("Genre: {genre}")
}

/// Every drum of every genre, to put on a pad.
pub fn drums() -> &'static [Ready<Pad>] {
    static ALL: LazyLock<Vec<Ready<Pad>>> = LazyLock::new(|| {
        let one = |g: &Genre, w: &Written| {
            let mut d = Drums::default();
            d.put("pad1", &w.settings).expect("a pad").unwrap_or_else(|e| panic!("{}: {e}", w.name));
            let mut made = d.pads.swap_remove(0);
            (made.name, made.ready) = (w.name.clone(), w.name.clone());
            Ready { group: family(&g.name), name: w.name.clone(), about: w.about.clone(), made }
        };
        FILE.iter().flat_map(|g| g.drums.iter().map(move |w| one(g, w))).collect()
    });
    &ALL
}

/// The sounds for a channel, genre by genre: the kit, the same drums one by one, and then everything with a melody.
pub fn sounds() -> Vec<Preset> {
    let mut all = vec![];
    for g in FILE.iter() {
        let mut add = |name: &str, about: &str, instrument| {
            let (name, about) = (name.to_string(), about.to_string());
            all.push(Preset { name, group: family(&g.name), about, instrument, mono: false, glide: 0.0 });
        };
        let kit = |settings: &Value, name: &str| {
            let mut d = Drums::default();
            tools::turn_drums(&mut d, settings).unwrap_or_else(|e| panic!("{name}: {e}"));
            Instrument::Drums(Box::new(d))
        };
        let name = format!("{} kit", g.name);
        add(&name, "All the drums of this genre in one, a pad for each", kit(&g.kit, &name));
        for w in &g.drums {
            // On the key that a new step plays.
            add(&w.name, &w.about, kit(&json!({"pad1": {"sound": w.name, "key": 60}}), &w.name));
        }
        for w in &g.sounds {
            let wrong = |e: String| panic!("{}: {e}", w.name);
            let instrument = match w.kind.as_str() {
                "bass" => {
                    let mut b = Bass::default();
                    tools::turn_bass(&mut b, &w.settings, 0).unwrap_or_else(wrong);
                    Instrument::Bass(Box::new(b))
                }
                "super_synth" => {
                    let mut s = SuperSynth::default();
                    tools::turn_synth(&mut s, &w.settings).unwrap_or_else(wrong);
                    Instrument::SuperSynth(Box::new(s))
                }
                "strings_keys" => {
                    let mut s = StringsKeys::default();
                    tools::turn_strings(&mut s, &w.settings).unwrap_or_else(wrong);
                    Instrument::StringsKeys(Box::new(s))
                }
                k => panic!("{}: no instrument is called {k}", w.name),
            };
            add(&w.name, &w.about, instrument);
        }
    }
    all
}

/// Whether a family of sounds belongs to a genre, so that long lists can leave it out.
pub fn is_genre(group: &str) -> bool {
    group.starts_with("Genre: ")
}

/// The genres that have sounds of their own.
pub fn genres() -> Vec<&'static str> {
    FILE.iter().map(|g| g.name.as_str()).collect()
}

/// The sounds of one genre for an assistant, by what they are for.
pub fn of(genre: &str) -> Option<Value> {
    let g = FILE.iter().find(|g| g.name.eq_ignore_ascii_case(genre.trim()))?;
    let mut roles = Map::new();
    for w in g.drums.iter().chain(&g.sounds) {
        roles.entry(w.role.clone()).or_insert_with(|| json!({}))[&w.name] = json!(format!("{}. {}", w.kind, w.about));
    }
    Some(json!({"genre": g.name, "kit": format!("{} kit", g.name), "sounds": roles}))
}

/// Only their names, by what they are for.
pub fn names(genre: &str) -> Option<Value> {
    let g = FILE.iter().find(|g| g.name.eq_ignore_ascii_case(genre.trim()))?;
    let mut roles = Map::new();
    for w in g.drums.iter().chain(&g.sounds) {
        let list = roles.entry(w.role.clone()).or_insert_with(|| json!([]));
        list.as_array_mut().expect("a list").push(json!(w.name));
    }
    Some(roles.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use crate::{engine, listen};

    const LOUD: f32 = -21.0;
    /// What a channel makes of a full 0 dB when its faders stand where they start.
    const FULL: f32 = 0.2305;

    fn play(ins: &Instrument, notes: Vec<Note>, steps: u32) -> Vec<[f32; 2]> {
        let mut p = Project::empty();
        p.channels.truncate(1);
        p.patterns[0].notes.truncate(1);
        p.patterns[0].steps = steps;
        p.channels[0].instrument = ins.clone();
        if matches!(ins, Instrument::Drums(_)) {
            p.channels[0].volume = 0.75;
        }
        p.patterns[0].notes[0] = notes;
        p.sanitize();
        engine::render_part(engine::Song::compile(&p, vec![None], 0), false, 48000, None, true).master
    }
    /// Basses play low, risers and the like hold one long note, and everything else plays a note, a chord or both.
    fn hear(w: &Written, ins: &Instrument) -> Vec<[f32; 2]> {
        let n = |at: u32, len: u32, key: u8, vel: f32| Note::new(at * STEP, len * STEP, key, vel);
        match w.role.as_str() {
            _ if w.kind == "drums" => play(ins, vec![n(0, 1, 60, 1.0)], 16),
            "bass" => play(ins, vec![n(0, 8, 33, 0.8), n(8, 4, 36, 0.8), n(12, 2, 36, 1.0), n(14, 2, 31, 0.6)], 16),
            "chords" | "pad" | "arp" => play(
                ins,
                vec![n(0, 14, 57, 0.8), n(0, 14, 60, 0.8), n(0, 14, 64, 0.8), n(16, 3, 60, 1.0), n(20, 3, 64, 0.6)],
                24,
            ),
            "fx" => play(ins, vec![n(0, 28, 60, 0.9)], 32),
            _ => play(ins, vec![n(0, 10, 69, 0.8), n(12, 2, 72, 1.0), n(14, 2, 67, 0.6), n(16, 6, 64, 0.8)], 24),
        }
    }
    fn to_db(x: f32) -> f32 {
        20.0 * x.max(1e-6).log10()
    }
    fn top(x: &[[f32; 2]]) -> f32 {
        x.iter().flatten().fold(0f32, |a, v| a.max(v.abs()))
    }
    /// Its loudest third of a second, halfway between the ear's measure and the plain level, as for the other sounds.
    fn loud(x: &[[f32; 2]]) -> f32 {
        let one = |w: &[[f32; 2]]| {
            let plain = to_db((w.iter().flatten().map(|v| v * v).sum::<f32>() / w.len() as f32).sqrt());
            (listen::loudness(w, 48000.0).unwrap_or(-70.0) as f32 + plain) / 2.0
        };
        x.windows(19200).step_by(4800).map(one).fold(-99.0, f32::max)
    }
    /// The first tenth of a second, which is what the ear takes a hit by.
    fn hit(x: &[[f32; 2]]) -> f32 {
        let mut w = x[..19300].to_vec();
        w[4800..].fill([0.0; 2]);
        let plain = to_db((w.iter().flatten().map(|v| v * v).sum::<f32>() / w.len() as f32).sqrt());
        (listen::loudness(&w, 48000.0).unwrap_or(-70.0) as f32 + plain) / 2.0
    }
    /// How loud each kind of drum is at full strength. Hats and cymbals stay well behind.
    fn target(role: &str) -> f32 {
        match role {
            "kick" => -31.0,
            "snare" => -34.0,
            "clap" => -35.5,
            "hat" => -44.0,
            "open" => -45.0,
            _ => -38.0,
        }
    }
    /// The strength of thirds of octaves over time, whatever the loudness.
    fn print(x: &[[f32; 2]], drum: bool) -> Vec<f32> {
        let parts: Vec<(usize, usize)> = if drum {
            vec![(0, 1200), (1200, 2400), (3600, 4800), (9600, 4800)]
        } else {
            (0..6).map(|i| (i * 13000 + 600, 4800)).collect()
        };
        let (mut v, all) = (vec![], 0.7 / top(x).max(1e-5));
        for (from, n) in parts {
            for b in 0..15 {
                let mut sum = 0.0;
                for k in 0..3 {
                    let hz = 50.0 * 2f32.powf((b as f32 + k as f32 / 3.0) * 0.56);
                    // A turning pointer instead of a sine for each sample, since there are so many sounds.
                    let (s, c) = (hz / 48000.0 * std::f32::consts::TAU).sin_cos();
                    let (mut a, mut b, mut re, mut im) = (1f32, 0f32, 0f32, 0f32);
                    for f in &x[from.min(x.len())..(from + n).min(x.len())] {
                        (re, im) = (re + (f[0] + f[1]) * a, im + (f[0] + f[1]) * b);
                        (a, b) = (a * c - b * s, a * s + b * c);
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
    fn every_genre_has_a_wide_range_of_sounds() {
        let styles = crate::styles::names();
        for g in FILE.iter() {
            assert!(styles.contains(&g.name.as_str()), "{}", g.name);
            for (role, n) in [("bass", 3), ("chords", 3), ("lead", 3), ("pad", 1)] {
                assert!(g.sounds.iter().filter(|w| w.role == role).count() >= n, "{} {role}", g.name);
            }
            assert!(g.drums.len() >= 6 && g.sounds.len() >= 14, "{}", g.name);
        }
        for s in styles {
            assert!(names(s).is_some(), "{s} has no sounds");
        }
        let mut all: Vec<_> = crate::presets::all().iter().map(|p| p.name.to_lowercase()).collect();
        all.sort();
        let twice: Vec<_> = all.windows(2).filter(|w| w[0] == w[1]).map(|w| &w[0]).collect();
        assert!(twice.is_empty(), "two sounds share a name: {twice:?}");
    }

    #[test]
    fn the_sounds_are_equally_loud_clean_and_all_different() {
        let made = sounds();
        let all: Vec<(&Genre, &Written)> =
            FILE.iter().flat_map(|g| g.drums.iter().chain(&g.sounds).map(move |w| (g, w))).collect();
        let one = |(g, w): &(&'static Genre, &'static Written)| {
            let p = made.iter().find(|p| p.name == w.name).unwrap();
            let x = hear(w, &p.instrument);
            let drum = w.kind == "drums";
            let (l, want) = if drum { (hit(&x), target(&w.role)) } else { (loud(&x), LOUD) };
            (*g, *w, l, want, top(&x), print(&x, drum))
        };
        let next = std::sync::atomic::AtomicUsize::new(0);
        let heard = std::thread::scope(|t| {
            let work = || {
                let mut done = vec![];
                while let Some(x) = all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    done.push(one(x));
                }
                done
            };
            let runs: Vec<_> =
                (0..std::thread::available_parallelism().map_or(2, |n| n.get())).map(|_| t.spawn(work)).collect();
            runs.into_iter().flat_map(|r| r.join().unwrap()).collect::<Vec<_>>()
        });
        let (mut wrong, mut close) = (vec![], vec![]);
        for (i, (_, w, l, want, top, p)) in heard.iter().enumerate() {
            println!("LEVEL {}|{l:.2}|{want}|{:.2}", w.name, to_db(*top));
            let full = if w.kind == "drums" { FULL * 1.5 } else { 0.9 };
            if (l - want).abs() > 1.5 || *top > full {
                wrong.push(&w.name);
            }
            for (_, o, .., q) in heard[..i].iter().filter(|h| (h.1.kind == "drums") == (w.kind == "drums")) {
                let d = (p.iter().zip(q).map(|(a, b)| (a - b).powi(2)).sum::<f32>() / p.len() as f32).sqrt();
                let near = if w.role == "hat" { 0.7 } else { 1.0 };
                if d < near {
                    println!("CLOSE {}|{}|{d:.2}", w.name, o.name);
                    close.push((&w.name, &o.name));
                }
            }
        }
        assert!(wrong.is_empty(), "too loud, too soft or clipping: {wrong:?}");
        assert!(close.is_empty(), "nearly the same: {close:?}");
    }

    #[test]
    fn the_kits_play_a_beat_without_clipping() {
        let b = crate::drumkits::beat("Straight line").unwrap();
        for p in sounds().iter().filter(|p| p.name.ends_with(" kit")) {
            let Instrument::Drums(d) = &p.instrument else { panic!("{}", p.name) };
            assert!(d.has_kick() && d.pads.len() >= 6, "{}", p.name);
            let x = play(&p.instrument, b.notes(&d.pads, 16), 16);
            println!("KIT {}|{:.2}|{:.2}", p.name, listen::loudness(&x, 48000.0).unwrap_or(-70.0), to_db(top(&x)));
            assert!(top(&x) > 0.01 && top(&x) < FULL * 2.5, "{}: {}", p.name, top(&x));
        }
    }

    /// `GENRES="Techno;Jazz" OUT=folder cargo test --release genre_sounds -- --ignored` writes them one after another.
    #[test]
    #[ignore = "writes files to listen to"]
    fn write_samples() {
        let (want, out) = (std::env::var("GENRES").unwrap(), std::env::var("OUT").unwrap());
        let made = sounds();
        for g in FILE.iter().filter(|g| want.split(';').any(|w| w == g.name)) {
            let kit = made.iter().find(|p| p.name == format!("{} kit", g.name)).unwrap();
            let Instrument::Drums(d) = &kit.instrument else { unreachable!() };
            let beat = crate::drumkits::beat("Straight line").unwrap();
            let mut x = play(&kit.instrument, beat.notes(&d.pads, 32), 32);
            for w in g.drums.iter().chain(&g.sounds) {
                let all = hear(w, &made.iter().find(|p| p.name == w.name).unwrap().instrument);
                let n = all.len().min(if w.kind == "drums" { 20000 } else { 120000 });
                x.extend(all[..n].iter().enumerate().map(|(i, f)| f.map(|v| v * ((n - i) as f32 / 4800.0).min(1.0))));
            }
            let up = 0.9 / top(&x);
            x.iter_mut().flatten().for_each(|v| *v *= up);
            let file = format!("{out}/{}.wav", g.name);
            crate::files::write_wav(std::path::Path::new(&file), &x, 48000).unwrap();
        }
    }
}
