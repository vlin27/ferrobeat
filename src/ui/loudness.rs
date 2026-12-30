//! Loudness on the screen.

use super::large::{header, level_db, take_link, turn, window_button};
use super::moves::{Named, block, group, macros, movement, sketch};
use super::widgets::*;
use super::*;
use crate::bass::Character;
use crate::engine::{Scope, Shared};
use crate::loudness::*;
use std::sync::LazyLock;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Whole,
    Parts,
    Hits,
    End,
    Movement,
}
type Fmt = fn(f32) -> String;
/// The settings of a compressor, by name, with how they are shown.
const GRIP: [(&str, &str, Fmt); 22] = [
    ("threshold", "Threshold", dbs),
    ("ratio", "Ratio", to_one),
    ("knee", "Knee", dbs),
    ("attack", "Attack", secs),
    ("release", "Release", secs),
    ("gain", "Volume", level_db),
    ("mix", "Mix", pct),
    ("input", "Volume in", dbs),
    ("most", "At most", dbs),
    ("attack_curve", "Att. curve", plain),
    ("release_curve", "Rel. curve", plain),
    ("release_late", "2nd release", zero_off),
    ("sustain", "Sustain", zero_off),
    ("link", "Sides linked", pct),
    ("low_cut", "Hears from", low_off),
    ("high_cut", "Hears up to", high_off),
    ("lift", "Lift", dbs),
    ("lift_below", "Lift below", dbs),
    ("soft", "Rounds from", full_off),
    ("top", "Highest", dbs),
    ("uneven", "Uneven", pct),
    ("width", "Width", pct),
];
const PARTS: [&str; 4] = ["Bass", "Middle", "Treble", "Compressor"];

/// Every knob that a link may turn, by the name people see.
static KNOBS: LazyLock<Vec<Named>> = LazyLock::new(|| {
    let one = |k: &str, n: &str| (k.to_string(), n.to_string());
    let mut all: Vec<Named> = [
        ("input", "Volume in"), ("level", "Volume out"), ("mix", "Mix"), ("low_cut", "Rumble below"),
    ].iter().map(|(k, n)| one(k, n)).collect();
    for i in [3, 0, 1, 2] {
        all.extend(GRIP.iter().map(|(k, n, _)| (format!("{}.{k}", GRIPS[i]), format!("{}: {}", PARTS[i], n.to_lowercase()))));
    }
    let rest = [
        ("split.low", "Bass ends"), ("split.high", "Treble from"), ("split.mix", "Three parts: mix"), ("punch.attack", "Punch: start"), ("punch.release", "Punch: tail"),
        ("punch.split", "Punch: from"), ("punch.low_level", "Punch: volume below"), ("punch.high_level", "Punch: volume above"), ("punch.drive", "Punch: drive"),
        ("gate.threshold", "Gate: opens at"), ("gate.back", "Gate: slack"), ("gate.floor", "Gate: turns down"), ("gate.attack", "Gate: opens in"), ("gate.hold", "Gate: hold"),
        ("gate.release", "Gate: closes in"), ("gate.low_cut", "Gate: hears from"), ("gate.high_cut", "Gate: hears up to"), ("clip.drive", "Clipper: drive"),
        ("clip.threshold", "Clipper: rounds from"), ("clip.ceiling", "Clipper: highest"), ("clip.shape", "Clipper: hardness"), ("clip.gain", "Clipper: volume"), ("clip.mix", "Clipper: mix"),
        ("aim.loud", "Aim: loudness"), ("aim.speed", "Aim: speed"), ("aim.most", "Aim: at most"), ("limit.gain", "Limiter: gain"), ("limit.ceiling", "Limiter: ceiling"),
        ("limit.soft", "Limiter: rounds from"), ("limit.attack", "Limiter: attack"), ("limit.attack_curve", "Limiter: attack curve"), ("limit.release", "Limiter: release"),
        ("limit.release_curve", "Limiter: release curve"), ("limit.sustain", "Limiter: sustain"), ("limit.link", "Limiter: sides linked"),
    ];
    all.extend(rest.iter().map(|(k, n)| one(k, n)));
    all
});

fn to_one(v: f32) -> String {
    format!("{v:.1} : 1")
}
fn zero_off(v: f32) -> String {
    if v <= 0.0 { "off".into() } else { secs(v) }
}
fn full_off(v: f32) -> String {
    if v >= 0.0 { "off".into() } else { dbs(v) }
}
fn low_off(v: f32) -> String {
    if v <= 20.0 { "off".into() } else { hz(v) }
}
fn high_off(v: f32) -> String {
    if v >= 20000.0 { "off".into() } else { hz(v) }
}
fn rumble(v: f32) -> String {
    if v <= 10.0 { "off".into() } else { hz(v) }
}
fn ceiling(v: f32) -> String {
    if v >= 12.0 { "off".into() } else { dbs(v) }
}
fn lufs(v: f32) -> String {
    format!("{v:.1} LUFS")
}
fn knobs(ui: &mut Ui, owner: Owner, x: &mut Loudness, list: &[(&str, &str, Fmt)]) {
    for (k, label, f) in list {
        turn(ui, owner, x, k, label, *f, true);
    }
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut Loudness, names: &[String]) {
    let id = Id::unique("look").with(format!("{owner:?}"));
    let (mut tab, mut part) = ui.data(|d| d.get_temp::<(Tab, usize)>(id)).unwrap_or_default();
    take_link(ui, owner, &mut x.motion);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
        header(ui, x, id);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            knobs(ui, owner, x, &[("input", "Volume in", dbs), ("mix", "Mix", pct), ("level", "Volume out", dbs)]);
            block(ui, 125.0, |ui| {
                ui.checkbox(&mut x.sound.whole.even, "Same loudness").on_hover_text("Keeps the result as loud as the sound that comes in, so that you judge the tone and are not fooled by loudness. Switch it off when you are done");
                window_button(ui, owner);
            });
            macros(ui, owner, &mut x.motion, false);
        });
        history(ui, owner, id);
        ui.horizontal_wrapped(|ui| {
            for (t, name, tip) in [
                (Tab::Whole, "Compressor", "Holds loud parts down, for the whole sound"),
                (Tab::Parts, "Three parts", "Bass, middle and treble, each with a compressor of its own"),
                (Tab::Hits, "Hits", "The start and tail of each hit, and a gate for the quiet between them"),
                (Tab::End, "Loud", "Clipper, loudness to aim for and limiter: what makes a finished song loud"),
                (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad"),
            ] {
                ui.selectable_value(&mut tab, t, name).on_hover_text(tip);
            }
        });
        match tab {
            Tab::Whole => {
                grip(ui, owner, x, 3, names);
                group(ui, "For all compressors", |ui| {
                    block(ui, 130.0, |ui| {
                        choose(ui, "look", &mut x.sound.whole.look, Look::ALL, Look::label);
                        ui.checkbox(&mut x.sound.whole.fine, "Fine").on_hover_text("Rounds the wave off at twice the rate: cleaner treble for more computer power");
                    });
                    knobs(ui, owner, x, &[("low_cut", "Rumble below", rumble)]);
                });
            }
            Tab::Parts => parts(ui, owner, x, &mut part, names),
            Tab::Hits => hits(ui, owner, x, names),
            Tab::End => end(ui, owner, x),
            Tab::Movement => movement(ui, owner, &mut x.motion, &KNOBS, "comp.threshold"),
        }
    });
    ui.data_mut(|d| d.insert_temp(id, (tab, part)));
}

/// The loudness of the last seconds: before, after, and how far each part turns down.
fn history(ui: &mut Ui, owner: Owner, id: Id) {
    const STEP: usize = 512;
    /// Where it has read up to, what is not a whole step yet, and the highest of each step.
    type Past = (usize, [f32; 3], Vec<[f32; 2]>);
    let (r, c) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, EDGE);
    let wide = r.width() > 420.0;
    let step = if wide { 28.0 } else { 16.0 };
    let bars = step * 7.0 + 6.0;
    let left = r.with_max_x(r.right() - bars);
    let y = |v: f32| r.bottom() - (1.0 + (20.0 * v.max(1e-6).log10() - 6.0) / 54.0).clamp(0.0, 1.0) * r.height();
    for db in [0.0f32, -12.0, -24.0, -36.0] {
        let at = y(10f32.powf(db / 20.0));
        p.hline(left.x_range(), at, Stroke::new(1.0, if db == 0.0 { LINE_BAR } else { LINE_BEAT }));
        p.text(pos2(left.left() + 2.0, at), Align2::LEFT_TOP, format!("{db:.0}"), FontId::proportional(9.0), DIM);
    }
    let mut meters = [0.0f32; 7];
    if let Owner::Effect(insert, slot) = owner
        && let Some(shared) = ui.data(|d| d.get_temp::<Arc<Shared>>(Id::unique("shared")))
    {
        let key = Scope::key(insert, slot);
        if shared.scope.at.swap(key, Relaxed) != key {
            shared.scope.ring.iter().flatten().for_each(|v| v.store(0, Relaxed));
        }
        let kept = id.with("past");
        let (mut at, mut part, mut past) = ui.data_mut(|d| d.remove_temp::<Past>(kept)).unwrap_or_default();
        let now = shared.scope.i.load(Relaxed);
        if shared.playing.load(Relaxed) {
            while at != now {
                let v = shared.scope.ring[at].each_ref().map(|v| f32::from_bits(v.load(Relaxed)).abs() * 0.5);
                part = [part[0].max(v[0]), part[1].max(v[1]), part[2] + 1.0];
                if part[2] as usize >= STEP {
                    past.push([part[0], part[1]]);
                    part = [0.0; 3];
                }
                at = (at + 1) % Scope::LEN;
            }
            meters = shared.scope.meters.each_ref().map(|m| f32::from_bits(m.load(Relaxed)));
            ui.ctx().request_repaint();
        }
        let n = (left.width() / 2.0) as usize;
        if past.len() > n {
            past.drain(..past.len() - n);
        }
        for (i, [before, after]) in past.iter().enumerate() {
            let x = left.right() - (past.len() - i) as f32 * 2.0;
            p.rect_filled(Rect::from_x_y_ranges(x..=x + 1.5, y(*before)..=r.bottom()), 0.0, RAISED);
            p.rect_filled(Rect::from_x_y_ranges(x..=x + 1.5, y(*after)..=r.bottom()), 0.0, CURVE.gamma_multiply(0.55));
        }
        ui.data_mut(|d| d.insert_temp::<Past>(kept, (at, part, past)));
    }
    // How far each part turns down, from the top, 24 dB at most.
    for (i, name) in ["Gate", "Bass", "Mid", "High", "Comp", "Aim", "Limit"].iter().enumerate() {
        let x = left.right() + 4.0 + i as f32 * step;
        let bar = Rect::from_min_size(pos2(x, r.top() + 3.0), vec2(step - 4.0, r.height() - 17.0));
        p.rect_filled(bar, 0.0, BG);
        let d = (meters[i].abs() / 24.0).min(1.0) * bar.height();
        p.rect_filled(if meters[i] <= 0.0 { bar.with_max_y(bar.top() + d) } else { bar.with_min_y(bar.bottom() - d) }, 0.0, ACCENT);
        p.text(pos2(bar.center().x, r.bottom() - 1.0), Align2::CENTER_BOTTOM, if wide { name } else { &name[..1] }, FontId::proportional(9.0), DIM);
    }
    c.on_hover_text("The last seconds: grey is the sound before, blue after.\nThe bars show how far each part turns the sound down at the moment, up to 24 dB: Gate, Bass, Middle, High, Compressor, Aim, Limiter. A bar from below means louder");
}

/// How loud comes in, from left to right, and how loud goes out.
fn picture(ui: &mut Ui, x: &mut Loudness, i: usize) {
    let size = 104.0;
    if x.sound.grip(i).rule == Rule::Drawn {
        block(ui, size, |ui| sketch(ui, &mut x.curves.0[i], straight(), size, size));
        return;
    }
    let (r, c) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, EDGE);
    let at = |a: f32, b: f32| pos2(r.left() + (a / 60.0 + 1.0) * r.width(), r.bottom() - (b / 60.0 + 1.0) * r.height());
    p.line_segment([at(-60.0, -60.0), at(0.0, 0.0)], Stroke::new(1.0, LINE_BAR));
    let g = *x.sound.grip(i);
    let line = (0..=60).map(|n| {
        let v = n as f32 - 60.0;
        at(v, v + if g.on { crate::dsp::loudness::turned(&g, v as f64) as f32 } else { 0.0 })
    });
    p.add(epaint::Shape::line(line.collect(), Stroke::new(1.5, ACCENT)));
    c.on_hover_text("How loud comes in, from left to right, and how loud goes out, upwards. From -60 to 0 dB. The straight line is no change");
}

fn grip(ui: &mut Ui, owner: Owner, x: &mut Loudness, i: usize, names: &[String]) {
    let head = GRIPS[i];
    let row = |ui: &mut Ui, x: &mut Loudness, from: std::ops::Range<usize>, used: bool| {
        for (k, label, f) in &GRIP[from] {
            turn(ui, owner, x, &format!("{head}.{k}"), label, *f, used);
        }
    };
    group(ui, PARTS[i], |ui| {
        picture(ui, x, i);
        block(ui, 128.0, |ui| {
            let g = x.sound.grip(i);
            ui.checkbox(&mut g.on, "On");
            choose(ui, "character", &mut g.character, Character::ALL, Character::label);
            choose(ui, "rule", &mut g.rule, Rule::ALL, Rule::label);
            choose(ui, "hear", &mut g.hear, Heard::ALL, Heard::label);
        });
        let (on, knobs) = (x.sound.grip(i).on, x.sound.grip(i).rule == Rule::Knobs);
        row(ui, x, 0..3, on && knobs);
        row(ui, x, 3..5, on);
        row(ui, x, 5..6, true);
        row(ui, x, 6..7, on);
    });
    group(ui, "How it listens and lets go", |ui| {
        block(ui, 128.0, |ui| {
            let g = x.sound.grip(i);
            choose(ui, "measure", &mut g.measure, Measure::ALL, Measure::label);
            ui.checkbox(&mut g.smart, "Smart release").on_hover_text("Lets go fast after a short peak and slowly after a long loud part, so that it does not pump");
        });
        let on = x.sound.grip(i).on;
        row(ui, x, 7..8, true);
        row(ui, x, 8..16, on);
    });
    group(ui, "Lift: makes quiet parts louder", |ui| {
        let on = x.sound.grip(i).on;
        row(ui, x, 16..18, on);
    });
    group(ui, "Rounds the wave, and width", |ui| row(ui, x, 18..22, true));
    group(ui, "Listens to", |ui| {
        block(ui, 170.0, |ui| {
            ui.checkbox(&mut x.sound.grip(i).key, "Another track").on_hover_text("Turns down when another track plays, such as the kick: ducking, or sidechain");
            key(ui, x, names);
        });
    });
}
fn key(ui: &mut Ui, x: &mut Loudness, names: &[String]) {
    let k = &mut x.sound.whole.key_from;
    let name = |i: usize| if i == 0 { "Itself" } else { names.get(i).map_or("?", |n| n.as_str()) };
    ComboBox::from_id_salt("key").width(110.0).selected_text(name(*k)).show_ui(ui, |ui| {
        for i in 0..names.len() {
            ui.selectable_value(k, i, name(i));
        }
    });
}

fn parts(ui: &mut Ui, owner: Owner, x: &mut Loudness, part: &mut usize, names: &[String]) {
    group(ui, "Three parts", |ui| {
        block(ui, 128.0, |ui| {
            let s = &mut x.sound.split;
            ui.checkbox(&mut s.on, "On").on_hover_text("Works on bass, middle and treble apart");
            ui.checkbox(&mut s.linear, "No shift in time").on_hover_text("Parts them without shifting anything in time. Adds a delay of 11 ms, which is evened out");
        });
        block(ui, 90.0, |ui| {
            let s = &mut x.sound.split;
            ui.add_enabled_ui(!s.linear, |ui| {
                choose(ui, "low slope", &mut s.low_slope, Grade::ALL, Grade::label);
                choose(ui, "high slope", &mut s.high_slope, Grade::ALL, Grade::label);
            });
        });
        knobs(ui, owner, x, &[("split.low", "Bass ends", hz), ("split.high", "Treble from", hz), ("split.mix", "Mix", pct)]);
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (i, name) in PARTS[..3].iter().enumerate() {
            ui.selectable_value(part, i, *name);
        }
    });
    let i = (*part).min(2);
    ui.add_enabled_ui(x.sound.split.on, |ui| ui.push_id(i, |ui| grip(ui, owner, x, i, names)));
}

fn hits(ui: &mut Ui, owner: Owner, x: &mut Loudness, names: &[String]) {
    group(ui, "Punch: the start and tail of each hit", |ui| {
        block(ui, 170.0, |ui| {
            let p = &mut x.sound.punch;
            ui.checkbox(&mut p.on, "On");
            for (label, id, v) in [("Start", "start", &mut p.attack_shape), ("Tail", "tail", &mut p.release_shape)] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).size(11.0).color(DIM));
                    choose(ui, id, v, Edge::ALL, Edge::label);
                });
            }
        });
        knobs(ui, owner, x, &[
            ("punch.attack", "Start", dbs), ("punch.release", "Tail", dbs), ("punch.drive", "Drive", dbs), ("punch.split", "Works from", low_off),
            ("punch.low_level", "Below that", level_db), ("punch.high_level", "Above that", level_db),
        ]);
    });
    group(ui, "Gate: turns down what is quiet", |ui| {
        block(ui, 170.0, |ui| {
            ui.checkbox(&mut x.sound.gate.on, "On");
            ui.checkbox(&mut x.sound.gate.key, "Opened by another track");
            if x.sound.gate.key {
                key(ui, x, names);
            }
        });
        knobs(ui, owner, x, &[
            ("gate.threshold", "Opens at", dbs), ("gate.back", "Slack", dbs), ("gate.floor", "Turns down", level_db), ("gate.attack", "Opens in", secs), ("gate.hold", "Hold", secs),
            ("gate.release", "Closes in", secs), ("gate.low_cut", "Hears from", low_off), ("gate.high_cut", "Hears up to", high_off),
        ]);
    });
}

fn end(ui: &mut Ui, owner: Owner, x: &mut Loudness) {
    group(ui, "Clipper: rounds off the peaks", |ui| {
        block(ui, 100.0, |ui| {
            ui.checkbox(&mut x.sound.clip.on, "On");
            choose(ui, "clip character", &mut x.sound.clip.character, Character::ALL, Character::label);
        });
        knobs(ui, owner, x, &[
            ("clip.drive", "Drive", dbs), ("clip.threshold", "Rounds from", dbs), ("clip.ceiling", "Highest", dbs), ("clip.shape", "Hardness", pct), ("clip.gain", "Volume", dbs), ("clip.mix", "Mix", pct),
        ]);
    });
    group(ui, "Aim: reaches a loudness by itself", |ui| {
        ui.checkbox(&mut x.sound.aim.on, "On");
        knobs(ui, owner, x, &[("aim.loud", "Loudness", lufs), ("aim.speed", "Speed", secs), ("aim.most", "At most", dbs)]);
    });
    group(ui, "Limiter: nothing passes the ceiling", |ui| {
        block(ui, 140.0, |ui| {
            let l = &mut x.sound.limit;
            ui.checkbox(&mut l.on, "On");
            choose(ui, "limit character", &mut l.character, Character::ALL, Character::label);
            ui.checkbox(&mut l.smart, "Smart release");
            ui.checkbox(&mut l.between, "Between samples").on_hover_text("Also catches peaks between the samples, which players and MP3 files would bring out");
        });
        knobs(ui, owner, x, &[
            ("limit.gain", "Gain", dbs), ("limit.ceiling", "Ceiling", ceiling), ("limit.soft", "Rounds from", full_off), ("limit.attack", "Attack", secs), ("limit.attack_curve", "Att. curve", plain),
            ("limit.release", "Release", secs), ("limit.release_curve", "Rel. curve", plain), ("limit.sustain", "Sustain", zero_off), ("limit.link", "Sides linked", pct),
        ]);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::Parts;

    #[test]
    fn every_name_is_a_knob() {
        let mut s = LoudSound::default();
        for (i, (k, n)) in KNOBS.iter().enumerate() {
            assert!(s.knob(k).is_some() && linkable(k), "{k}");
            assert!(KNOBS[..i].iter().all(|o| o.1 != *n), "{n}");
        }
    }
}
