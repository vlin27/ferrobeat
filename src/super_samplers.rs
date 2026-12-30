//! The ready-made sounds and hand movements of the Sampler. They are written in `super_samplers.json` with the
//! names an assistant uses. Some have no recording: those are ways to play the one that is there.

use crate::model::Instrument;
use crate::presets::Preset;
use crate::super_sampler::{Path, SuperSampler, read_points};
use serde::Deserialize;
use serde_json::Value;
use std::sync::LazyLock;

/// The group of those that keep the recording.
pub const WAYS: &str = "Sampler: ways to play yours";

#[derive(Deserialize)]
struct File {
    groups: Vec<Group>,
    paths: Vec<Written>,
}
#[derive(Deserialize)]
struct Group {
    name: String,
    sounds: Vec<Sound>,
}
#[derive(Deserialize)]
struct Sound {
    name: String,
    about: String,
    settings: Value,
}
#[derive(Deserialize)]
struct Written {
    name: String,
    about: String,
    #[serde(rename = "move")]
    moves: String,
    #[serde(default)]
    volume: Option<String>,
    steps: f32,
    #[serde(default)]
    again: bool,
}
/// A ready-made movement of the hand.
pub struct Ready {
    pub name: String,
    pub about: String,
    pub path: Path,
}

static FILE: LazyLock<File> =
    LazyLock::new(|| serde_json::from_str(include_str!("super_samplers.json")).expect("super_samplers.json is well formed"));

pub fn sounds() -> Vec<Preset> {
    let one = |g: &Group, s: &Sound| {
        let mut b = SuperSampler::default();
        crate::tools::turn_sampler(&mut b, &s.settings).unwrap_or_else(|e| panic!("{}: {e}", s.name));
        let instrument = Instrument::SuperSampler(Box::new(b));
        Preset { name: s.name.clone(), group: g.name.clone(), about: s.about.clone(), instrument, mono: false, glide: 0.0 }
    };
    FILE.groups.iter().flat_map(|g| g.sounds.iter().map(move |s| one(g, s))).collect()
}

pub fn paths() -> &'static [Ready] {
    static ALL: LazyLock<Vec<Ready>> = LazyLock::new(|| {
        let one = |w: &Written| {
            let read = |t: &str| read_points(t).unwrap_or_else(|e| panic!("{}: {e}", w.name));
            let mut p = Path { moves: read(&w.moves), ..Path::default() };
            if let Some(v) = &w.volume {
                p.volume = read(v);
            }
            (p.set.name, p.set.steps, p.set.again) = (w.name.clone(), w.steps, w.again);
            Ready { name: w.name.clone(), about: w.about.clone(), path: p }
        };
        FILE.paths.iter().map(one).collect()
    });
    &ALL
}
pub fn path(name: &str) -> Option<&'static Path> {
    paths().iter().find(|r| r.name.eq_ignore_ascii_case(name.trim())).map(|r| &r.path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use crate::super_sampler::Play;
    use crate::{engine, listen};

    /// Plays a held note, or a chord where that makes sense, and then short ones.
    fn hear(s: &Preset) -> Vec<[f32; 2]> {
        let mut p = Project::empty();
        p.channels.truncate(1);
        p.patterns[0].notes.truncate(1);
        p.patterns[0].steps = 48;
        s.put_on(&mut p.channels[0]);
        let b = STEP * 4;
        let Instrument::SuperSampler(y) = &s.instrument else { panic!("{} is no Sampler", s.name) };
        let alone = matches!(y.knobs.sound.play, Play::Slices | Play::Scratch) || y.recs[0].set.bpm > 0.0;
        let keys: &[u8] = if alone { &[60] } else { &[57, 60, 64] };
        let n = &mut p.patterns[0].notes[0];
        n.extend(keys.iter().map(|k| Note::new(0, 28 * STEP, *k, 0.8)));
        n.extend([(8, 4, 61, 0.8), (9, 4, 62, 1.0), (10, 6, 64, 0.8)].map(|(at, l, k, v)| Note::new(at * b, l * STEP, k, v)));
        p.sanitize();
        let recs = crate::dsp::super_sampler::load_all(&p).unwrap();
        engine::render_part(engine::Song::compile(&p, vec![None], 0).with_recs(recs), false, 48000, None, true).master
    }
    fn to_db(x: f32) -> f32 {
        20.0 * x.max(1e-6).log10()
    }
    /// How loud its loudest third of a second is, as for Synth.
    fn loud(x: &[[f32; 2]]) -> f32 {
        let one = |w: &[[f32; 2]]| {
            let plain = to_db((w.iter().flatten().map(|v| v * v).sum::<f32>() / w.len() as f32).sqrt());
            (listen::loudness(w, 48000.0).unwrap_or(-70.0) as f32 + plain) / 2.0
        };
        x[..x.len().min(270000)].windows(19200).step_by(4800).map(one).fold(-99.0, f32::max)
    }
    const LOUD: f32 = -21.0;

    #[test]
    fn the_sounds_are_equally_loud_and_clean() {
        let all = sounds();
        assert_eq!(all.len(), 37);
        let heard: Vec<_> = std::thread::scope(|t| {
            let runs: Vec<_> = all.chunks(10).map(|l| t.spawn(move || l.iter().map(|s| { let x = hear(s); (s, loud(&x), x) }).collect::<Vec<_>>())).collect();
            runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
        });
        let top = |x: &[[f32; 2]]| x.iter().flatten().fold(0f32, |a, v| a.max(v.abs()));
        for (s, l, x) in &heard {
            println!("LEVEL {}|{l:.2}|{:.2}", s.name, to_db(top(x)));
        }
        for (s, l, x) in &heard {
            assert!((l - LOUD).abs() < 0.7, "{}: {l}", s.name);
            assert!(top(x) < 0.9, "{} is close to clipping", s.name);
        }
        // No two alike: their loudness over time and tone, in rough strokes.
        let print = |x: &[[f32; 2]]| -> Vec<f32> {
            let mut v = vec![];
            for w in x[..240000].chunks(16000) {
                let mut old = [0.0; 7];
                let mut sum = [1e-7f32; 8];
                for f in w {
                    let mut rest = f[0] + f[1];
                    for (b, o) in old.iter_mut().enumerate() {
                        *o += (rest - *o) * (0.45 / 2f32.powi(b as i32));
                        sum[b] += (rest - *o).powi(2);
                        rest = *o;
                    }
                    sum[7] += rest * rest;
                }
                v.extend(sum.map(|s| 10.0 * (s / w.len() as f32).max(1e-8).log10()));
            }
            v
        };
        let prints: Vec<_> = heard.iter().map(|h| print(&h.2)).collect();
        let mut close = vec![];
        for i in 0..prints.len() {
            for j in 0..i {
                let d = (prints[i].iter().zip(&prints[j]).map(|(a, b)| (a - b).powi(2)).sum::<f32>() / prints[i].len() as f32).sqrt();
                if d <= 3.0 {
                    close.push((d, &heard[i].0.name, &heard[j].0.name));
                }
            }
        }
        assert!(close.is_empty(), "nearly the same: {close:?}");
    }

    #[test]
    fn hand_movements_are_there_and_different() {
        for (i, r) in paths().iter().enumerate() {
            assert!(path(&r.name.to_uppercase()).is_some() && !r.about.is_empty());
            assert!(paths()[..i].iter().all(|o| o.path.moves != r.path.moves || o.path.volume != r.path.volume), "{}", r.name);
        }
        assert_eq!(paths().len(), 12);
    }

    #[test]
    fn a_way_to_play_suits_any_recording() {
        let find = |n: &str| sounds().into_iter().find(|s| s.name == n).unwrap();
        let mut p = Project::empty();
        p.channels[0].instrument = Instrument::Sampler(Sampler { path: "mine.wav".into(), start: 0.25, ..Sampler::default() });
        find("Locked to the song").put_on(&mut p.channels[0]);
        let Instrument::SuperSampler(s) = &p.channels[0].instrument else { panic!() };
        assert_eq!((s.recs.len(), s.recs[0].set.path.as_str(), s.recs[0].set.start, s.recs[0].set.time), (1, "mine.wav", 0.25, crate::super_sampler::Fit::Stretch));
        // One stand-in makes way for the next, and for a recording that is loaded.
        p.channels[0].instrument = Instrument::Synth(Synth::default());
        find("Sixteen pieces").put_on(&mut p.channels[0]);
        find("Frozen moment").put_on(&mut p.channels[0]);
        let Instrument::SuperSampler(s) = &mut p.channels[0].instrument else { panic!() };
        assert_eq!((s.recs.len(), s.recs[0].title().as_str()), (1, "Felt chord"));
        crate::recordings::add(s, &["ferrobeat:Bow".into()], None, 60).unwrap();
        assert_eq!((s.recs.len(), s.recs[0].title().as_str(), s.knobs.sound.play), (1, "Bow", Play::Grains));
    }
}
