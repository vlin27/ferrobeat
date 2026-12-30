//! The ready-made sounds, step patterns and gate rhythms of Synth. They are written in `super_synths.json`
//! with the names an assistant uses, so each of them could also be made by hand.

use crate::bass::Riff;
use crate::model::Instrument;
use crate::presets::Preset;
use crate::super_synth::SuperSynth;
use serde::Deserialize;
use serde_json::Value;
use std::sync::LazyLock;

#[derive(Deserialize)]
struct File {
    groups: Vec<Group>,
    patterns: Vec<Written>,
    gates: Vec<Written>,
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
    steps: String,
}
/// A ready-made step pattern or gate rhythm.
pub struct Ready<T> {
    pub name: String,
    pub about: String,
    pub what: T,
}

static FILE: LazyLock<File> =
    LazyLock::new(|| serde_json::from_str(include_str!("super_synths.json")).expect("super_synths.json is well formed"));

pub fn sounds() -> Vec<Preset> {
    let one = |g: &Group, s: &Sound| {
        let mut b = SuperSynth::default();
        crate::tools::turn_synth(&mut b, &s.settings).unwrap_or_else(|e| panic!("{}: {e}", s.name));
        let instrument = Instrument::SuperSynth(Box::new(b));
        Preset { name: s.name.clone(), group: g.name.clone(), about: s.about.clone(), instrument, mono: false, glide: 0.0 }
    };
    FILE.groups.iter().flat_map(|g| g.sounds.iter().map(move |s| one(g, s))).collect()
}

fn read<T>(list: &[Written], how: impl Fn(&str) -> Result<T, String>) -> Vec<Ready<T>> {
    let one = |w: &Written| Ready {
        name: w.name.clone(),
        about: w.about.clone(),
        what: how(&w.steps).unwrap_or_else(|e| panic!("{}: {e}", w.name)),
    };
    list.iter().map(one).collect()
}
fn find<'a, T>(list: &'a [Ready<T>], name: &str) -> Option<&'a T> {
    list.iter().find(|r| r.name.eq_ignore_ascii_case(name.trim())).map(|r| &r.what)
}
pub fn riffs() -> &'static [Ready<Riff>] {
    static ALL: LazyLock<Vec<Ready<Riff>>> = LazyLock::new(|| read(&FILE.patterns, Riff::read));
    &ALL
}
pub fn riff(name: &str) -> Option<&'static Riff> {
    find(riffs(), name)
}
pub fn gates() -> &'static [Ready<Vec<f32>>] {
    static ALL: LazyLock<Vec<Ready<Vec<f32>>>> = LazyLock::new(|| read(&FILE.gates, crate::super_synth::gate_steps));
    &ALL
}
pub fn gate(name: &str) -> Option<&'static Vec<f32>> {
    find(gates(), name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use crate::{engine, listen};

    /// Plays a held chord and then short notes, some of them overlapping, at a tempo of 140. What plays one note
    /// at a time gets one.
    fn hear(s: &Preset) -> Vec<[f32; 2]> {
        let mut p = Project::empty();
        p.channels.truncate(1);
        p.patterns[0].notes.truncate(1);
        p.patterns[0].steps = 48;
        s.put_on(&mut p.channels[0]);
        let b = STEP * 4;
        let Instrument::SuperSynth(y) = &s.instrument else { panic!("{} is no Synth", s.name) };
        let alone = y.core.knobs.sound.voicing != crate::super_synth::Voicing::Poly || !y.core.chord.is_empty();
        let keys: &[u8] = if alone { &[57] } else { &[57, 60, 64] };
        let n = &mut p.patterns[0].notes[0];
        n.extend(keys.iter().map(|k| Note::new(0, 28 * STEP, *k, 0.8)));
        n.extend([(8, 4, 60, 0.8), (9, 2, 60, 1.0), (9, 2, 67, 0.6), (10, 4, 64, 0.8)].map(|(at, l, k, v)| Note::new(at * b, l * STEP, k, v)));
        p.sanitize();
        engine::render_part(engine::Song::compile(&p, vec![None], 0), false, 48000, None, true).master
    }
    fn to_db(x: f32) -> f32 {
        20.0 * x.max(1e-6).log10()
    }
    /// How loud its loudest third of a second is, halfway between the ear's measure and the plain level: the
    /// first hardly hears low notes. Short sounds would come out far too strong if their pauses counted.
    fn loud(x: &[[f32; 2]]) -> f32 {
        let one = |w: &[[f32; 2]]| {
            let plain = to_db((w.iter().flatten().map(|v| v * v).sum::<f32>() / w.len() as f32).sqrt());
            (listen::loudness(w, 48000.0).unwrap_or(-70.0) as f32 + plain) / 2.0
        };
        x[..246000].windows(19200).step_by(4800).map(one).fold(-99.0, f32::max)
    }
    /// Its overtones over time, in dB, whatever the loudness.
    fn print(x: &[[f32; 2]]) -> Vec<f32> {
        let mut v = vec![];
        for part in 0..14 {
            let w = &x[part * 17600..part * 17600 + 6800];
            for n in 0..14 {
                // Thirds of an octave wide steps from 80 Hz up, each the sum of three tones.
                let mut sum = 0.0;
                for k in 0..4 {
                    let hz = 80.0 * 2f32.powf((n as f32 + k as f32 / 4.0) * 0.55);
                    for c in 0..2 {
                        let (mut re, mut im) = (0.0, 0.0);
                        for (i, f) in w.iter().enumerate() {
                            let (s, co) = (i as f32 * hz / 48000.0 * std::f32::consts::TAU).sin_cos();
                            let win = 0.5 - 0.5 * (i as f32 / 6800.0 * std::f32::consts::TAU).cos();
                            re += f[c] * co * win;
                            im += f[c] * s * win;
                        }
                        sum += re * re + im * im;
                    }
                }
                v.push(10.0 * (sum + 1e-3).log10());
            }
        }
        let mid = v.iter().sum::<f32>() / v.len() as f32;
        v.iter().map(|x| x - mid).collect()
    }
    fn all_heard() -> Vec<(Preset, Vec<[f32; 2]>)> {
        let all = sounds();
        std::thread::scope(|t| {
            let runs: Vec<_> = all.chunks(10).map(|l| t.spawn(move || l.iter().map(|s| (s.clone(), hear(s))).collect::<Vec<_>>())).collect();
            runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
        })
    }

    #[test]
    fn the_sounds_are_equally_loud_clean_and_all_different() {
        let all = all_heard();
        assert_eq!(all.len(), 40);
        for (s, x) in &all {
            let (l, top) = (loud(x), x.iter().flatten().fold(0f32, |a, v| a.max(v.abs())));
            println!("LEVEL {}|{l:.2}|{:.2}|{:.2}", s.name, to_db(top), listen::loudness(x, 48000.0).unwrap());
        }
        let prints: Vec<_> = all.iter().map(|(_, x)| print(x)).collect();
        let mut close = vec![];
        for i in 0..all.len() {
            for j in 0..i {
                let d = prints[i].iter().zip(&prints[j]).map(|(a, b)| (a - b).powi(2)).sum::<f32>();
                close.push(((d / prints[i].len() as f32).sqrt(), &all[i].0.name, &all[j].0.name));
            }
        }
        close.sort_by(|a, b| a.0.total_cmp(&b.0));
        for c in &close[..8] {
            println!("CLOSE {c:?}");
        }
        assert!(close[0].0 > 3.0, "{:?} are nearly the same", close[0]);
        for (s, x) in &all {
            assert!((loud(x) - LOUD).abs() < 0.7, "{}: {}", s.name, loud(x));
            assert!(x.iter().flatten().all(|v| v.abs() < 0.9), "{} is close to clipping", s.name);
        }
    }
    const LOUD: f32 = -21.0;

    #[test]
    fn the_patterns_and_gates_are_there_and_different() {
        for (i, r) in riffs().iter().enumerate() {
            assert!(riff(&r.name.to_uppercase()).is_some() && !r.about.is_empty());
            assert!(riffs()[..i].iter().all(|o| o.what != r.what && o.name != r.name), "{}", r.name);
        }
        assert_eq!(riffs().len(), 16);
        for (i, r) in gates().iter().enumerate() {
            assert!(gate(&r.name.to_uppercase()).is_some() && !r.about.is_empty());
            assert!(gates()[..i].iter().all(|o| o.what != r.what && o.name != r.name), "{}", r.name);
        }
        assert_eq!(gates().len(), 12);
    }
}
