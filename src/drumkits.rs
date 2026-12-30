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
    find(&DRUMS, name)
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
