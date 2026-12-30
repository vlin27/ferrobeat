//! The ready-made settings of the large effects, and the drawn patterns they share. They are written in
//! `effects.json` with the names an assistant uses, so each of them could also be made by hand.

use crate::moves::Drawn;
use crate::sounds::{Effect, FxKind};
use serde::Deserialize;
use serde_json::{Map, Value};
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
    /// take the bass out are only not louder: making up for it would blast a sound without bass.
    #[test]
    fn ready_made_ones_are_equally_loud_and_all_different() {
        for k in FxKind::ALL.iter().copied().filter(|k| k.large()) {
            let plain = hear(&song());
            let goal = listen::loudness(&plain, 48000.0).unwrap();
            let all: Vec<_> = of(k).collect();
            let heard: Vec<_> = std::thread::scope(|t| {
                let runs: Vec<_> = all.chunks(all.len().div_ceil(4)).map(|l| t.spawn(move || {
                    l.iter().map(|r| {
                        let mut p = song();
                        p.inserts[1].fx = vec![crate::sounds::Slot { id: 1, on: true, effect: r.effect.clone() }];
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
                if l > 1.0 || l < if thin { -7.0 } else { -1.0 } {
                    off.push((&r.name, l));
                }
            }
            let mut prints: Vec<_> = all.iter().zip(&heard).map(|(r, x)| (r.name.as_str(), print(x))).collect();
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
            assert!(close[0].0 > 0.8, "{:?} are nearly the same", close[0]);
            assert!(off.is_empty(), "{off:?}");
        }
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
