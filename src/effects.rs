//! The ready-made settings of the large effects, and the drawn patterns they share. They are written in
//! `effects.json` with the names an assistant uses, so each of them could also be made by hand.

use crate::bass::Character;
use crate::moves::{Drawn, Moves};
use crate::sounds::{Effect, FxKind, Settings, round};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

#[derive(Deserialize)]
struct File {
    effects: Vec<Kind>,
    patterns: Vec<Written>,
}
#[derive(Deserialize)]
struct Kind {
    kind: FxKind,
    groups: Vec<Group>,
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
    settings: Map<String, Value>,
}
#[derive(Deserialize)]
struct Written {
    name: String,
    about: String,
    points: String,
}
/// A ready-made sound of an effect.
pub struct Ready {
    pub name: String,
    pub group: String,
    pub about: String,
    pub effect: Effect,
}
/// A ready-made pattern.
pub struct Movement {
    pub name: String,
    pub about: String,
    pub drawn: Drawn,
}

static FILE: LazyLock<File> =
    LazyLock::new(|| serde_json::from_str(include_str!("effects.json")).expect("effects.json is well formed"));

pub fn of(k: FxKind) -> impl Iterator<Item = &'static Ready> {
    static ALL: LazyLock<Vec<Ready>> = LazyLock::new(|| {
        let mut out = vec![];
        for k in &FILE.effects {
            for g in &k.groups {
                for s in &g.sounds {
                    let mut effect = Effect::new(k.kind);
                    effect.turn(&s.settings).unwrap_or_else(|e| panic!("{}: {e}", s.name));
                    out.push(Ready { name: s.name.clone(), group: g.name.clone(), about: s.about.clone(), effect });
                }
            }
        }
        out
    });
    ALL.iter().filter(move |r| r.effect.kind() == k)
}
pub fn find(k: FxKind, name: &str) -> Option<&'static Ready> {
    of(k).find(|r| r.name.eq_ignore_ascii_case(name.trim()))
}
pub fn patterns() -> &'static [Movement] {
    static ALL: LazyLock<Vec<Movement>> = LazyLock::new(|| {
        let one = |w: &Written| Movement {
            name: w.name.clone(),
            about: w.about.clone(),
            drawn: Drawn::read(&w.points).unwrap_or_else(|e| panic!("{}: {e}", w.name)),
        };
        FILE.patterns.iter().map(one).collect()
    });
    &ALL
}
pub fn pattern(name: &str) -> Option<&'static Drawn> {
    patterns().iter().find(|p| p.name.eq_ignore_ascii_case(name.trim())).map(|p| &p.drawn)
}

/// What every large effect has, so that they can share their screen and how an assistant sets them.
pub trait Large: Settings + 'static {
    const KIND: FxKind;
    /// Itself, if the effect is one.
    fn of(e: &Effect) -> Option<&Self>;
    fn whole(&self) -> Effect;
    fn motion(&mut self) -> &mut Moves;
    /// The one character of all its parts, if they agree.
    fn character(&self) -> Option<Character>;
    fn set_character(&mut self, c: Character);
    /// Sets what is not a number. `None` if there is no such setting.
    fn put(&mut self, name: &str, v: &Value) -> Option<Result<(), String>>;
    /// What stays when a ready-made sound takes the place of `old`, such as which channel it follows.
    fn keep(&mut self, _old: &Self) {}
    /// Names that change several things at once. They come first, so that the rest can change them again.
    const EARLY: &[&str] = &["character"];
}
/// Changes the settings of a large effect by name, beginning with a ready-made sound if one is named.
pub fn turn<T: Large>(x: &mut T, patch: &Map<String, Value>) -> Result<(), String> {
    let kind = T::KIND;
    let rank = |k: &str| if k == "preset" { 0 } else { T::EARLY.iter().position(|e| *e == k).unwrap_or(T::EARLY.len()) + 1 };
    let mut keys: Vec<_> = patch.keys().collect();
    keys.sort_by_key(|k| rank(k));
    for k in keys {
        let v = &patch[k];
        if k == "preset" {
            let name = v.as_str().unwrap_or("");
            let found = find(kind, name).and_then(|r| T::of(&r.effect));
            let mut new = found.ok_or_else(|| format!("There is no ready-made '{name}'. get_sounds lists them with settings '{kind:?}'."))?.clone();
            new.keep(x);
            *x = new;
        } else if let Some((to, r)) = x.knob(k) {
            let n = v.as_f64().ok_or_else(|| format!("'{k}' must be a number"))?;
            if !(r.lo as f64 - 1e-6..=r.hi as f64 + 1e-6).contains(&n) {
                return Err(format!("'{k}' must be from {} to {}", round(r.lo), round(r.hi)));
            }
            *to = n as f32;
        } else {
            x.put(k, v).unwrap_or_else(|| Err(format!("There is no setting '{k}'. get_sounds lists them with settings '{kind:?}'.")))?;
        }
    }
    Ok(())
}
/// Adds the ready-made sounds and patterns to what an assistant reads about an effect.
pub fn describe_ready(m: &mut Map<String, Value>, kind: FxKind) {
    let ready: Map<_, _> = of(kind).map(|r| (r.name.clone(), json!(format!("{}: {}", r.group, r.about)))).collect();
    m.insert("preset".into(), json!({"about": "Starts from a ready-made sound. What else is given in the same call changes it", "names": ready}));
    m.insert("ready_patterns".into(), patterns().iter().map(|p| (p.name.clone(), json!(p.about))).collect::<Map<_, _>>().into());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use crate::{engine, listen};

    /// A beat with bass, chords and hats, as an example of what an effect works on.
    fn song() -> Project {
        let mut p = Project::demo();
        p.sanitize();
        // Everything through one insert, with no other effects on the way.
        for (i, c) in p.channels.iter_mut().enumerate() {
            c.insert = 1;
            c.pan = if c.name == "Bass" { 0.0 } else { [-0.6, 0.6][i % 2] };
        }
        p.inserts.iter_mut().for_each(|i| i.fx.clear());
        p.inserts[1] = Insert { volume: 0.7, ..p.inserts[1].clone() };
        p
    }
    /// Something like a voice with a melody, and a muted channel with chords.
    fn singer() -> Project {
        let mut p = song();
        p.channels.clear();
        p.patterns.truncate(1);
        p.patterns[0].notes.clear();
        let sing = Synth { cutoff: 900.0, resonance: 0.45, attack: 0.03, sustain: 0.9, release: 0.1, ..Synth::default() };
        p.add_channel("Voice", Instrument::Synth(sing.clone()));
        p.add_channel("Chords", Instrument::Synth(sing));
        p.channels[1].mute = true;
        p.channels.iter_mut().for_each(|c| c.insert = 1);
        let tune = [(0, 57, 4), (4, 60, 2), (6, 62, 2), (8, 64, 6), (16, 62, 3), (20, 60, 4), (24, 55, 6)];
        p.patterns[0].notes[0] = tune.iter().map(|(at, k, l)| Note { feel: Feel { fine: [18.0, -22.0][*at as usize / 4 % 2], ..Feel::default() }, ..Note::new(at * STEP, l * STEP, *k, 0.8) }).collect();
        let chord = |at: u32, k: [u8; 4]| k.map(|k| Note::new(at * STEP, 15 * STEP, k, 0.8));
        p.patterns[0].notes[1] = [chord(0, [45, 52, 60, 64]), chord(16, [43, 50, 59, 62])].concat();
        p.patterns[0].steps = 32;
        p.clips = vec![Clip::new(0, 0, 0, 4 * BAR)];
        p.audio.clear();
        p.curves.clear();
        p
    }
    fn hear(p: &Project) -> Vec<[f32; 2]> {
        let part = Some((0.0, 4.0 * BAR as f64));
        engine::render_part(engine::Song::compile(p, vec![None; p.channels.len()], 0), true, 48000, part, true).taps.inserts[1].clone()
    }
    fn print(x: &[[f32; 2]]) -> Vec<f32> {
        let mut out = vec![];
        for part in x.chunks(x.len() / 16 + 1) {
            for side in 0..2 {
                // The middle, and what differs between the sides.
                let one: Vec<_> = part.iter().map(|f| [(f[0] + [1.0, -1.0][side] * f[1]) * 0.5; 2]).collect();
                out.extend(listen::thirds(&one, 48000.0).iter().skip(3).map(|v| v.unwrap_or(-30.0).max(-30.0)));
            }
        }
        let mid = out.iter().sum::<f32>() / out.len() as f32;
        out.iter().map(|v| v - mid).collect()
    }

    /// With each of them the example is as loud as without, and no two sound alike. Those that
    /// take the bass out are only not louder: making up for it would blast a sound without bass. Those
    /// for a finished song go to a loudness of their own.
    #[test]
    fn ready_made_ones_are_equally_loud_and_all_different() {
        let mut wrong = vec![];
        for k in FxKind::ALL.iter().copied().filter(|k| k.large()) {
            // One voice that sings, and chords to follow, for the effect that is made for that.
            let song = if k == FxKind::Voice { singer } else { song };
            let plain = hear(&song());
            let goal = listen::loudness(&plain, 48000.0).unwrap();
            let all: Vec<_> = of(k).collect();
            let heard: Vec<_> = std::thread::scope(|t| {
                let runs: Vec<_> = all.chunks(all.len().div_ceil(4)).map(|l| t.spawn(move || {
                    l.iter().map(|r| {
                        let mut p = song();
                        let mut effect = r.effect.clone();
                        if let Effect::Voice(v) = &mut effect {
                            v.from = Some(1);
                        }
                        p.inserts[1].fx = vec![crate::sounds::Slot { id: 1, on: true, effect }];
                        hear(&p)
                    }).collect::<Vec<_>>()
                })).collect();
                runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
            });
            let mut off = vec![];
            for (r, x) in all.iter().zip(&heard) {
                let l = listen::loudness(x, 48000.0).unwrap_or(-99.0) - goal;
                let top = x.iter().flatten().fold(0f32, |a, v| a.max(v.abs()));
                println!("LEVEL {}|{l:.2}|{top:.2}", r.name);
                let thin = r.group == "Clean up" || r.name == "Lift off";
                if top > 1.0 {
                    wrong.push(format!("{} has a peak of {top:.2}", r.name));
                }
                // These are there to change the loudness, and hold their own peaks.
                let song = r.group == "Finished song" && top < 0.99;
                if !song && (l > 1.0 || l < if thin { -7.0 } else { -1.0 }) {
                    off.push((&r.name, l));
                }
            }
            // Two for a finished song may differ in loudness alone, which is not looked at here.
            let mut prints: Vec<_> = all.iter().zip(&heard).filter(|(r, _)| r.group != "Finished song").map(|(r, x)| (r.name.as_str(), print(x))).collect();
            prints.push(("nothing", print(&plain)));
            let mut close = vec![];
            for i in 0..prints.len() {
                for j in 0..i {
                    let d = prints[i].1.iter().zip(&prints[j].1).map(|(a, b)| (a - b).powi(2)).sum::<f32>();
                    close.push(((d / prints[i].1.len() as f32).sqrt(), prints[i].0, prints[j].0));
                }
            }
            close.sort_by(|a, b| a.0.total_cmp(&b.0));
            close.iter().take(6).for_each(|c| println!("CLOSE {c:?}"));
            wrong.extend(off.iter().map(|(n, l)| format!("{n} is {l:+.1} dB off")));
            wrong.extend(close.iter().filter(|c| c.0 < 0.8).map(|c| format!("{} and {} are nearly the same", c.1, c.2)));
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn names_are_unique_and_an_assistant_can_make_each_again() {
        for (i, p) in patterns().iter().enumerate() {
            assert!(patterns()[..i].iter().all(|o| o.name != p.name && o.drawn != p.drawn), "{}", p.name);
        }
        for k in FxKind::ALL.iter().copied().filter(|k| k.large()) {
            let all: Vec<_> = of(k).collect();
            for (i, r) in all.iter().enumerate() {
                assert!(!r.about.is_empty() && all[..i].iter().all(|o| o.name != r.name), "{}", r.name);
                let mut again = Effect::new(k);
                again.turn(r.effect.changed().as_object().unwrap()).unwrap();
                assert!(again.changed() == r.effect.changed(), "{}", r.name);
                let mut tame = r.effect.clone();
                tame.tame();
                assert!(tame == r.effect, "{} is out of range somewhere", r.name);
                let text = serde_json::to_string(&r.effect).unwrap();
                assert!(serde_json::from_str::<Effect>(&text).unwrap() == r.effect);
            }
        }
    }
}
