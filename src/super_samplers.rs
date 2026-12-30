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
