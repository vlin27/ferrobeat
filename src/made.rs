//! Recordings that Ferrobeat makes for the Sampler: short loops, chords and notes played by its own
//! instruments, so that nothing recorded has to come with it. They are worked out when first needed and come
//! out the same every time. A sampler names one as `ferrobeat:Name` where the path of a file would be.

use crate::dsp::Sample;
use crate::model::*;
use crate::{engine, presets};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// What the name of a made recording starts with.
pub const HEAD: &str = "ferrobeat:";

pub struct Made {
    pub name: &'static str,
    pub about: &'static str,
    /// Its key, if it has one, and its tempo, if it is a loop.
    pub key: Option<u8>,
    pub bpm: Option<f32>,
    /// A loop is this many bars long; anything else lasts this many seconds.
    long: f32,
    /// A ready-made sound, its volume and pan, and what it plays: `x` hits, `o` soft ones, step by step, or
    /// notes as `step:length:key:velocity`.
    parts: &'static [(&'static str, f32, f32, &'static str)],
}

macro_rules! one {
    ($name:literal, $about:literal, key $key:literal, $long:literal, $parts:expr) => {
        Made { name: $name, about: $about, key: Some($key), bpm: None, long: $long, parts: &$parts }
    };
    ($name:literal, $about:literal, bpm $bpm:literal, $long:literal, $parts:expr) => {
        Made { name: $name, about: $about, key: None, bpm: Some($bpm), long: $long, parts: &$parts }
    };
    ($name:literal, $about:literal, $long:literal, $parts:expr) => {
        Made { name: $name, about: $about, key: None, bpm: None, long: $long, parts: &$parts }
    };
}

pub const ALL: [Made; 18] = [
    one!("Cellar break", "Two bars of a dry drum kit at an easy walk, with soft extra snare hits", bpm 92.0, 2.0, [
        ("Jazz kick", 0.9, 0.0, "x-----x---x-------x---x---x-----"),
        ("Studio snare", 0.8, 0.05, "----x--o-o--x-------x--o-o--x-oo"),
        ("Jazz hat", 0.5, 0.25, "x-o-x-o-x-o-x-o-x-o-x-o-x-o---o-"),
        ("Jazz open hat", 0.4, 0.25, "----------------------------x---"),
    ]),
    one!("Runaway break", "Two bars of quick rolling drums, for drum and bass and jungle", bpm 172.0, 2.0, [
        ("Studio kick", 0.9, 0.0, "x-x-------x-----x-x-------x-----"),
        ("Studio snare", 0.8, 0.0, "----x--o-o--x--o----x--o-o----x-"),
        ("Studio ride", 0.4, -0.3, "x-x-x-x-x-x-x-x-x-x-x-x-x-x-x-x-"),
        ("Studio hat", 0.35, 0.3, "-o---o---o---o---o---o---o---o--"),
    ]),
    one!("Night shift beat", "One bar of a steady club beat from drum machines", bpm 126.0, 1.0, [
        ("House kick", 0.9, 0.0, "x---x---x---x---"),
        ("Tight clap", 0.55, 0.0, "----x-------x---"),
        ("House hat", 0.4, 0.2, "o-x-o-x-o-x-o-xo"),
        ("Shaker", 0.3, -0.3, "xoooxoooxoooxooo"),
    ]),
    one!("Hand circle", "Two bars of hand drums and shaker", bpm 104.0, 2.0, [
        ("Open conga", 0.7, -0.2, "x--x----x--x--x-x--x----x-xx--x-"),
        ("Muted conga", 0.6, -0.2, "--o--oo---o--o----o--oo-----oo-o"),
        ("Djembe low", 0.8, 0.1, "x-------x-------x-----x-x-------"),
        ("Djembe slap", 0.5, 0.2, "----x-------x-------x-------x-x-"),
        ("Cabasa", 0.3, 0.4, "x-o-x-o-x-o-x-o-x-o-x-o-x-o-x-o-"),
    ]),
    one!("Late table", "Two bars of electric piano, four soft chords", bpm 84.0, 2.0, [
        ("Suitcase piano", 0.8, 0.0, "0:6:48:.7 0:6:63:.6 0:6:67:.6 0:6:70:.65 0:6:74:.6 7:7:70:.4 8:8:53:.65 8:8:63:.55 8:8:68:.6 8:8:72:.6 14:2:75:.45 16:6:44:.7 16:6:60:.55 16:6:63:.6 16:6:67:.6 16:6:70:.55 23:1:72:.4 24:8:43:.7 24:8:62:.5 24:8:65:.6 24:8:71:.6"),
    ]),
    one!("Four strings down", "Two bars of picked guitar, one note after the other", bpm 96.0, 2.0, [
        ("Nylon guitar", 0.9, 0.0, "0:4:45:.8 2:4:57:.5 4:4:60:.6 6:4:64:.65 8:4:52:.7 10:4:59:.5 12:4:64:.6 14:4:67:.55 16:4:41:.8 18:4:57:.5 20:4:60:.6 22:4:65:.65 24:4:43:.75 26:4:59:.5 28:4:62:.6 30:2:67:.6"),
    ]),
    one!("Felt chord", "A soft piano chord, C minor with an added ninth", key 60, 5.0, [
        ("Soft piano", 0.9, 0.0, "0:30:48:.6 0:30:60:.5 0:30:63:.55 0:30:67:.5 0:30:74:.55"),
    ]),
    one!("Piano note", "One note of a grand piano", key 60, 5.0, [("Grand piano", 1.0, 0.0, "0:32:60:.7")]),
    one!("Open vowel", "Singers holding one note", key 60, 5.0, [("Choir ahs", 0.9, 0.0, "0:32:60:.7")]),
    one!("One voice", "A single high voice holding a note", key 72, 4.0, [("Solo soprano", 0.9, 0.0, "0:24:72:.7")]),
    one!("Bow", "A string section on one note", key 60, 5.0, [("Slow strings", 0.9, 0.0, "0:32:60:.7")]),
    one!("Horn shout", "A short brass chord, C minor", key 60, 0.9, [
        ("Pop horns", 0.9, 0.0, "0:3:48:.9 0:3:60:.9 0:3:63:.85 0:3:67:.9 0:3:72:.9"),
    ]),
    one!("Tine", "One note of a thumb piano", key 72, 1.4, [("Kalimba", 1.0, 0.0, "0:8:72:.8")]),
    one!("Wooden breath", "A flute with a lot of air", key 72, 3.0, [("Breathy flute", 0.9, 0.0, "0:20:72:.7")]),
    one!("Temple bowl", "A singing bowl, struck once", key 60, 7.0, [("Singing bowl", 1.0, 0.0, "0:40:72:.8")]),
    one!("Wide crash", "A cymbal that rings out", 4.0, [("Studio crash", 1.0, 0.0, "x")]),
    one!("Dust", "The crackle of an old record", 6.0, [
        ("Vinyl noise", 1.0, 0.0, "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"),
    ]),
    one!("Hey, ah", "Two short sung sounds, one low and one high, made for scratching", key 60, 1.0, [
        ("Vocal chops", 1.0, 0.0, "0:3:60:.9 4:3:67:.8"),
    ]),
];

fn find(name: &str) -> Option<&'static Made> {
    ALL.iter().find(|m| m.name.eq_ignore_ascii_case(name.trim()))
}
/// The made recording that a path names, if it names any.
pub fn of(path: &str) -> Option<&'static Made> {
    find(path.strip_prefix(HEAD)?)
}

/// The recording for a path that starts with `ferrobeat:`.
pub fn load(path: &str) -> Result<Sample, String> {
    static DONE: OnceLock<Mutex<HashMap<&'static str, Arc<Sample>>>> = OnceLock::new();
    let m = of(path).ok_or_else(|| format!("Ferrobeat makes no recording called {}.", path.trim_start_matches(HEAD)))?;
    let done = DONE.get_or_init(Default::default);
    let get = || done.lock().unwrap_or_else(|e| e.into_inner()).get(m.name).cloned();
    let s = get().unwrap_or_else(|| {
        let s = Arc::new(m.make());
        done.lock().unwrap_or_else(|e| e.into_inner()).insert(m.name, s.clone());
        s
    });
    Ok(Sample { rate: s.rate, frames: s.frames.clone() })
}

pub fn list() -> Value {
    let one = |m: &Made| {
        let mut v = json!({"path": format!("{HEAD}{}", m.name), "about": m.about});
        if let Some(k) = m.key {
            v["root"] = k.into();
        }
        if let Some(b) = m.bpm {
            v["bpm"] = b.into();
            v["bars"] = m.long.into();
        }
        v
    };
    ALL.iter().map(one).collect()
}

impl Made {
    fn make(&self) -> Sample {
        const RATE: u32 = 48000;
        let mut p = Project::empty();
        p.channels.clear();
        p.patterns[0].notes.clear();
        p.bpm = self.bpm.unwrap_or(120.0);
        // A loop is played twice and the second time counts, so that what still rings at its end is in its start.
        let bars = self.bpm.map(|_| self.long);
        let steps = bars.map_or((self.long * 8.0).ceil() as u32, |b| b as u32 * 16);
        for (sound, volume, pan, what) in self.parts {
            let preset = presets::find(sound, &[]).unwrap_or_else(|| panic!("{} plays {sound}, which is not there", self.name));
            let i = p.add_channel(sound, preset.instrument.clone());
            preset.put_on(&mut p.channels[i]);
            (p.channels[i].volume, p.channels[i].pan, p.channels[i].insert) = (*volume, *pan, 0);
            let mut notes: Vec<Note> = if what.contains(':') {
                let part = |w: &str, i: usize| w.split(':').nth(i).and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.0);
                let one = |w: &str| Note::new(part(w, 0) as u32 * STEP, part(w, 1) as u32 * STEP, part(w, 2) as u8, part(w, 3));
                what.split_whitespace().map(one).collect()
            } else {
                let hit = |(i, c): (usize, char)| match c {
                    'x' => Some(Note::new(i as u32 * STEP, STEP, STEP_KEY, 0.85)),
                    'o' => Some(Note::new(i as u32 * STEP, STEP, STEP_KEY, 0.4)),
                    _ => None,
                };
                what.chars().enumerate().filter_map(hit).collect()
            };
            if bars.is_some() {
                let again: Vec<Note> = notes.iter().map(|n| Note { start: n.start + steps * STEP, ..n.clone() }).collect();
                notes.extend(again);
            }
            p.patterns[0].notes[i] = notes;
        }
        p.patterns[0].steps = steps * if bars.is_some() { 2 } else { 1 };
        p.inserts[0].volume = 1.0;
        let whole = (p.patterns[0].steps * STEP) as f64;
        let part = Some((if bars.is_some() { whole / 2.0 } else { 0.0 }, whole));
        let list = vec![None; p.channels.len()];
        let mut frames = engine::render_part(engine::Song::compile(&p, list, 0), false, RATE, part, false).master;
        if bars.is_none() {
            frames.truncate((self.long * RATE as f32) as usize);
            let fade = (frames.len() / 8).min(RATE as usize / 4).max(1);
            let n = frames.len();
            for (i, f) in frames[n - fade..].iter_mut().enumerate() {
                *f = f.map(|v| v * (1.0 - i as f32 / fade as f32));
            }
        }
        let top = frames.iter().flatten().fold(1e-6f32, |m, v| m.max(v.abs()));
        frames.iter_mut().flatten().for_each(|v| *v *= 0.8 / top);
        Sample { rate: RATE as f32, frames }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn made_recordings_sound_and_stay_the_same() {
        std::thread::scope(|t| {
            for m in &ALL {
                t.spawn(move || {
                    let (a, b) = (m.make(), m.make());
                    assert!(a.frames == b.frames, "{} is different every time", m.name);
                    let secs = a.frames.len() as f32 / a.rate;
                    let want = m.bpm.map_or(m.long, |b| m.long * 240.0 / b);
                    assert!((secs - want).abs() < 0.001, "{}: {secs} instead of {want}", m.name);
                    let part = |f: f32, to: f32| {
                        let n = a.frames.len() as f32;
                        a.frames[(n * f) as usize..(n * to) as usize].iter().flatten().fold(0f32, |m, v| m.max(v.abs()))
                    };
                    assert!(part(0.0, 0.2) > 0.15 && part(0.4, 0.8) > 0.02, "{}: {} {}", m.name, part(0.0, 0.2), part(0.4, 0.8));
                    if let Some(k) = m.key.filter(|_| m.parts[0].3.split(' ').count() == 1) {
                        let heard = crate::sampling::pitch(&a, 0.0, secs * 0.6);
                        println!("KEY {} {k} {heard:?}", m.name);
                    }
                });
            }
        });
        assert!(load("ferrobeat:felt CHORD").is_ok() && load("ferrobeat:nothing").is_err());
    }
}
