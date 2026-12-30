//! Movement on the screen, one tab at a time.

use super::large::{header, signed_pct, take_link, turn, window_button};
use super::moves::{Named, block, group, macros, movement, sketch};
use super::widgets::*;
use super::*;
use crate::bass::Character;
use crate::motion::Shape;
use crate::movement::{Grid, Movement, Parted, SLOTS, Set, ShiftKind, Then, Trick, made};
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Swirl,
    Volume,
    Time,
    Touch,
    Movement,
}
type Fmt = fn(f32) -> String;

/// Every knob that a link may turn, by the name people see.
static KNOBS: LazyLock<Vec<Named>> = LazyLock::new(|| {
    let mut out: Vec<Named> = vec![];
    for (head, name, list) in [
        ("", "", &[("input", "Volume in"), ("level", "Volume out"), ("mix", "Mix")][..]),
        ("touch.", "Pad effect: ", &[("x", "across"), ("y", "up"), ("steps", "speed"), ("mix", "mix")]),
        ("tape.", "Time: ", &[("slot", "pattern"), ("steps", "length"), ("reach", "reach"), ("back", "further back"), ("hold_steps", "held part"), ("mix", "mix")]),
        ("chop.", "Volume pattern: ", &[("slot", "which"), ("steps", "length"), ("mix", "strength"), ("attack", "rises in"), ("release", "falls in"), ("tension", "bend"), ("apart", "right side later")]),
        ("stutter.", "Stutter: ", &[
            ("steps", "slice"), ("every", "every"), ("wait", "waits"), ("repeats", "repeats"), ("chance", "chance"), ("pitch", "pitch"), ("climb", "climb"), ("fade", "fade"), ("length", "length"), ("mix", "mix"),
        ]),
        ("chorus.", "Chorus: ", &[
            ("depth", "depth"), ("delay", "gap"), ("voices", "copies"), ("rate1", "speed 1"), ("rate2", "speed 2"), ("rate3", "speed 3"), ("amount2", "wobble 2"), ("amount3", "wobble 3"), ("stereo", "sides apart"),
            ("width", "width"), ("feedback", "feedback"), ("mix", "mix"),
        ]),
        ("flanger.", "Flanger: ", &[("rate", "speed"), ("delay", "gap"), ("depth", "depth"), ("feedback", "feedback"), ("damp", "damp"), ("dry", "original"), ("wet", "effect"), ("cross", "crossed")]),
        ("phaser.", "Phaser: ", &[("rate", "speed"), ("low", "lowest"), ("high", "highest"), ("stages", "stages"), ("spread", "spread"), ("feedback", "feedback"), ("mix", "mix"), ("level", "volume")]),
        ("shift.", "Shifter: ", &[("amount", "by"), ("feedback", "feedback"), ("delay", "delay"), ("low_cut", "not below"), ("mix", "mix")]),
    ] {
        for (k, n) in list {
            out.push((format!("{head}{k}"), format!("{name}{n}")));
        }
    }
    out
});

fn degrees(v: f32) -> String {
    format!("{v:.0}°")
}
fn hz3(v: f32) -> String {
    if v < 100.0 { hz2(v) } else { hz(v) }
}
fn knobs(ui: &mut Ui, owner: Owner, x: &mut Movement, head: &str, list: &[(&str, &str, Fmt)]) {
    for (k, label, f) in list {
        turn(ui, owner, x, &format!("{head}{k}"), label, *f, true);
    }
}
/// A knob that only stands on whole numbers.
fn count(ui: &mut Ui, owner: Owner, x: &mut Movement, name: &str, label: &str) {
    let r = turn(ui, owner, x, name, label, whole, true);
    if (r.changed() && !r.dragged() || r.drag_stopped())
        && let Some((v, _)) = crate::sounds::Settings::knob(x, name)
    {
        *v = v.round();
    }
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    let id = Id::unique("look").with(format!("{owner:?}"));
    let mut tab = ui.data(|d| d.get_temp::<Tab>(id)).unwrap_or_default();
    take_link(ui, owner, &mut x.motion);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
        header(ui, x, id);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            knobs(ui, owner, x, "", &[("input", "Volume in", dbs), ("level", "Volume out", dbs), ("mix", "Mix", pct)]);
            window_button(ui, owner);
            macros(ui, owner, &mut x.motion, false);
        });
        let s = &x.sound;
        let on = [
            s.chorus.on || s.flanger.on || s.phaser.on || s.shift.on, s.chop.on, s.tape.on || s.stutter.on, s.touch.on, !x.motion.links.is_empty(),
        ];
        ui.horizontal_wrapped(|ui| {
            for ((t, name, tip), on) in [
                (Tab::Swirl, "Swirl", "Chorus, flanger, phaser and frequency shifter"),
                (Tab::Volume, "Volume", "Chops, pumps and gates along a drawn pattern"),
                (Tab::Time, "Time", "Replays the last bars: half speed, stops, rewinds, scratches, and a stutter"),
                (Tab::Touch, "Pad", "Twelve effects to play by hand, one at a time"),
                (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad"),
            ].into_iter().zip(on) {
                // A dot marks what is in use.
                ui.selectable_value(&mut tab, t, if on { format!("{name} •") } else { name.into() }).on_hover_text(tip);
            }
        });
        match tab {
            Tab::Swirl => swirl(ui, owner, x),
            Tab::Volume => volume(ui, owner, x),
            Tab::Time => time(ui, owner, x),
            Tab::Touch => touch(ui, owner, x),
            Tab::Movement => movement(ui, owner, &mut x.motion, &KNOBS, "phaser.low"),
        }
    });
    ui.data_mut(|d| d.insert_temp(id, tab));
}

fn swirl(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    group(ui, "Chorus: wavering copies that thicken the sound", |ui| {
        block(ui, 130.0, |ui| {
            let c = &mut x.sound.chorus;
            ui.horizontal(|ui| {
                ui.checkbox(&mut c.on, "On");
                ui.checkbox(&mut c.sync, "In time").on_hover_text("The first wobble follows the tempo of the song");
            });
            choose(ui, "chorus character", &mut c.character, Character::ALL, Character::label);
            choose(ui, "only", &mut c.only, Parted::ALL, Parted::label);
        });
        count(ui, owner, x, "chorus.voices", "Copies");
        knobs(ui, owner, x, "chorus.", &[("delay", "Gap", secs), ("depth", "Depth", secs), ("stereo", "Sides apart", degrees), ("width", "Width", pct), ("feedback", "Feedback", pct), ("mix", "Mix", pct)]);
        if x.sound.chorus.only != Parted::All {
            knobs(ui, owner, x, "chorus.", &[("split", "Parted at", hz)]);
        }
        ui.end_row();
        for i in 1..=3 {
            block(ui, if i == 1 { 66.0 } else { 122.0 }, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    if i == 1 && x.sound.chorus.sync {
                        knobs(ui, owner, x, "chorus.", &[("steps", "Wobble 1", steps)]);
                    } else {
                        knobs(ui, owner, x, "chorus.", &[(["rate1", "rate2", "rate3"][i - 1], ["Wobble 1", "Wobble 2", "Wobble 3"][i - 1], hz2 as Fmt)]);
                    }
                    if i > 1 {
                        knobs(ui, owner, x, "chorus.", &[(["amount2", "amount3"][i - 2], "Strength", pct as Fmt)]);
                    }
                });
                let c = &mut x.sound.chorus;
                choose(ui, ["w1", "w2", "w3"][i - 1], [&mut c.wave1, &mut c.wave2, &mut c.wave3][i - 1], Shape::ALL, Shape::label);
            });
        }
    });
    group(ui, "Flanger: a copy close behind that sweeps like a jet", |ui| {
        block(ui, 130.0, |ui| {
            let f = &mut x.sound.flanger;
            ui.horizontal(|ui| {
                ui.checkbox(&mut f.on, "On");
                ui.checkbox(&mut f.sync, "In time");
            });
            choose(ui, "flanger character", &mut f.character, Character::ALL, Character::label);
        });
        let speed: (&str, &str, Fmt) = if x.sound.flanger.sync { ("steps", "Length", steps) } else { ("rate", "Speed", hz2) };
        knobs(ui, owner, x, "flanger.", &[speed, ("delay", "Gap", secs), ("depth", "Depth", secs), ("shape", "Evenness", pct), ("feedback", "Feedback", signed_pct), ("damp", "Damp", hz), ("stereo", "Sides apart", degrees)]);
        count(ui, owner, x, "flanger.layers", "Layers");
        knobs(ui, owner, x, "flanger.", &[("spread", "Layers differ", pct), ("dry", "Original", signed_pct), ("wet", "Effect", signed_pct), ("cross", "Crossed", signed_pct)]);
    });
    group(ui, "Phaser: hollow spots that wander through the sound", |ui| {
        block(ui, 130.0, |ui| {
            let f = &mut x.sound.phaser;
            ui.horizontal(|ui| {
                ui.checkbox(&mut f.on, "On");
                ui.checkbox(&mut f.sync, "In time");
            });
            choose(ui, "phaser character", &mut f.character, Character::ALL, Character::label);
            choose(ui, "phaser shape", &mut f.shape, Shape::ALL, Shape::label);
        });
        let speed: (&str, &str, Fmt) = if x.sound.phaser.sync { ("steps", "Length", steps) } else { ("rate", "Speed", hz2) };
        knobs(ui, owner, x, "phaser.", &[speed, ("low", "Lowest", hz), ("high", "Highest", hz), ("feedback", "Feedback", signed_pct)]);
        count(ui, owner, x, "phaser.stages", "Stages");
        knobs(ui, owner, x, "phaser.", &[("spread", "Spread", pct), ("stereo", "Sides apart", degrees), ("mix", "Mix", pct), ("level", "Volume", dbs)]);
    });
    group(ui, "Shifter: moves every frequency by the same amount, out of tune with itself", |ui| {
        block(ui, 130.0, |ui| {
            let f = &mut x.sound.shift;
            ui.checkbox(&mut f.on, "On");
            choose(ui, "shift", &mut f.kind, ShiftKind::ALL, ShiftKind::label);
            choose(ui, "shift character", &mut f.character, Character::ALL, Character::label);
        });
        knobs(ui, owner, x, "shift.", &[("amount", "By", hz3), ("feedback", "Feedback", pct), ("delay", "Comes again", secs), ("low_cut", "Not below", hz), ("mix", "Mix", pct)]);
    });
}

/// The 36 patterns of a set as small pictures, and the one in use, larger, to draw on.
fn slots(ui: &mut Ui, x: &mut Movement, set: Set) {
    let now = match set {
        Set::Volume => &mut x.sound.chop.slot,
        Set::Time => &mut x.sound.tape.slot,
    };
    let slot = (now.round() as usize).clamp(1, SLOTS) - 1;
    let mut to = slot;
    let wide = ui.available_width().clamp(200.0, 760.0);
    let line = |d: &crate::moves::Drawn, r: Rect| {
        let n = (r.width() / 1.5) as usize;
        (0..=n).map(|i| pos2(r.left() + r.width() * i as f32 / n as f32, r.bottom() - 2.0 - d.height((i as f32 / n as f32).min(0.9999)) * (r.height() - 4.0))).collect::<Vec<_>>()
    };
    block(ui, wide, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            for i in 0..SLOTS {
                let (r, c) = ui.allocate_exact_size(vec2(38.0, 26.0), Sense::click());
                let p = ui.painter_at(r);
                p.rect_filled(r, 0.0, if i == slot { ACCENT } else if c.hovered() { HOVER } else { EDGE });
                p.add(epaint::Shape::line(line(x.drawn(set, i), r.shrink(2.0)), Stroke::new(1.2, if i == slot { INK } else { DIM })));
                let m = &made()[set as usize][i];
                let own = if set == Set::Volume { &x.volume } else { &x.time };
                let text = if own.get(i).is_some_and(Option::is_some) { format!("{}  drawn by hand", i + 1) } else { format!("{}  {}\n{}", i + 1, m.name, m.about) };
                if c.on_hover_text(text).clicked() {
                    to = i;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            let own = if set == Set::Volume { &x.volume } else { &x.time };
            let own = own.get(slot).is_some_and(Option::is_some);
            let m = &made()[set as usize][slot];
            ui.label(RichText::new(format!("{}  {}", slot + 1, if own { "Drawn by hand" } else { &m.name })).strong());
            if own && ui.button("Put the ready-made one back").clicked() {
                x.draw(set, slot, None);
            }
        });
        let mut d = x.drawn(set, slot).clone();
        let old = d.clone();
        sketch(ui, &mut d, made()[set as usize][0].drawn.clone(), 120.0, wide);
        if d != old {
            x.draw(set, slot, Some(d));
        }
    });
    if to != slot {
        match set {
            Set::Volume => x.sound.chop.slot = to as f32 + 1.0,
            Set::Time => x.sound.tape.slot = to as f32 + 1.0,
        }
    }
}

fn volume(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    group(ui, "Volume pattern: up is loud, down is silent", |ui| {
        block(ui, 170.0, |ui| {
            let c = &mut x.sound.chop;
            ui.checkbox(&mut c.on, "On");
            ui.horizontal(|ui| {
                ui.label(RichText::new("Changes at the").size(11.0).color(DIM));
                choose(ui, "grid", &mut c.start, Grid::ALL, Grid::label);
            });
            ui.checkbox(&mut c.hits, "Starts with hits").on_hover_text("Every loud hit in the sound starts the pattern");
            ui.checkbox(&mut c.again, "Starts from its beginning").on_hover_text("When another pattern is chosen, instead of going on where the song is in its bar");
            ui.add_enabled_ui(c.again || c.hits, |ui| choose(ui, "then", &mut c.then, Then::ALL, Then::label));
            ui.checkbox(&mut c.link, "Time pattern has the same number");
        });
        knobs(ui, owner, x, "chop.", &[
            ("mix", "Strength", pct), ("steps", "Length", steps), ("attack", "Rises in", secs), ("release", "Falls in", secs), ("tension", "Bend", signed_pct), ("apart", "Right later", pct),
        ]);
    });
    slots(ui, x, Set::Volume);
}

fn time(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    group(ui, "Time pattern: the top is now, further down is longer ago", |ui| {
        block(ui, 170.0, |ui| {
            let c = &mut x.sound.tape;
            ui.checkbox(&mut c.on, "On");
            ui.horizontal(|ui| {
                ui.label(RichText::new("Changes at the").size(11.0).color(DIM));
                choose(ui, "grid", &mut c.start, Grid::ALL, Grid::label);
            });
            ui.checkbox(&mut c.again, "Starts from its beginning").on_hover_text("When another pattern is chosen, instead of going on where the song is in its bar");
            ui.add_enabled_ui(c.again, |ui| choose(ui, "then", &mut c.then, Then::ALL, Then::label));
            ui.checkbox(&mut c.hold, "Hold").on_hover_text("Repeats the latest part over and over");
        });
        knobs(ui, owner, x, "tape.", &[
            ("mix", "Mix", pct), ("steps", "Length", steps), ("reach", "Bottom is", steps), ("back", "Further back", steps), ("hold_steps", "Held part", steps), ("smooth", "Blends in", secs),
        ]);
    });
    slots(ui, x, Set::Time);
    group(ui, "Stutter: repeats short slices", |ui| {
        block(ui, 130.0, |ui| {
            let c = &mut x.sound.stutter;
            ui.checkbox(&mut c.on, "On");
            ui.checkbox(&mut c.hits, "With every hit").on_hover_text("Begins when something loud hits, instead of in time with the song");
            ui.checkbox(&mut c.reverse, "Backwards");
        });
        knobs(ui, owner, x, "stutter.", &[("steps", "Slice", steps)]);
        if !x.sound.stutter.hits {
            knobs(ui, owner, x, "stutter.", &[("every", "Every", steps), ("wait", "Waits", steps)]);
        }
        count(ui, owner, x, "stutter.repeats", "Repeats");
        knobs(ui, owner, x, "stutter.", &[
            ("chance", "Chance", pct), ("pitch", "Pitch", semis), ("climb", "Climbs by", semis), ("fade", "Fades by", dbs), ("length", "Heard", pct), ("mix", "Mix", pct),
        ]);
    });
}

fn touch(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    group(ui, "Pad: hold and drag to play it", |ui| {
        let wide = ui.available_width().clamp(200.0, 560.0);
        let t = &mut x.sound.touch;
        let ways = t.kind.ways();
        block(ui, wide, |ui| {
            let (r, c) = ui.allocate_exact_size(vec2(wide, 190.0), Sense::click_and_drag());
            // Plays while the mouse is held, unless it was switched on to stay.
            let stay = c.id.with("held");
            let mut held = ui.data(|d| d.get_temp::<bool>(stay)).unwrap_or(false);
            if c.is_pointer_button_down_on() {
                if let Some(q) = c.interact_pointer_pos() {
                    (t.x, t.y) = (((q.x - r.left()) / r.width()).clamp(0.0, 1.0), ((r.bottom() - q.y) / r.height()).clamp(0.0, 1.0));
                }
                if !t.on {
                    (t.on, held) = (true, true);
                }
            } else if std::mem::take(&mut held) {
                t.on = false;
            }
            ui.data_mut(|d| d.insert_temp(stay, held));
            let p = ui.painter_at(r);
            p.rect_filled(r, 0.0, EDGE);
            for i in 1..4 {
                let f = i as f32 / 4.0;
                p.vline(r.left() + r.width() * f, r.y_range(), Stroke::new(1.0, LINE_BEAT));
                p.hline(r.x_range(), r.top() + r.height() * f, Stroke::new(1.0, LINE_BEAT));
            }
            let q = pos2(r.left() + t.x * r.width(), r.bottom() - t.y * r.height());
            p.circle(q, 8.0, if t.on { ACCENT } else { RAISED }, Stroke::new(1.0, LINE_BAR));
            p.text(r.left_bottom() + vec2(6.0, -4.0), Align2::LEFT_BOTTOM, format!("Across: {}", ways[0].to_lowercase()), FontId::proportional(11.0), DIM);
            p.text(r.left_top() + vec2(6.0, 4.0), Align2::LEFT_TOP, format!("Up: {}", ways[1].to_lowercase()), FontId::proportional(11.0), DIM);
        });
        ui.end_row();
        block(ui, 120.0, |ui| {
            ui.checkbox(&mut t.on, "Stays on").on_hover_text("Otherwise it sounds only while you hold the pad");
            choose(ui, "trick", &mut t.kind, Trick::ALL, Trick::label);
        });
        knobs(ui, owner, x, "touch.", &[("x", "Across", pct), ("y", "Up", pct), ("steps", "Speed", steps), ("smooth", "Follows in", secs), ("mix", "Mix", pct)]);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movement::{MoveSound, linkable};
    use crate::parts::Parts;

    #[test]
    fn every_name_is_a_knob() {
        let mut s = MoveSound::default();
        for (i, (k, n)) in KNOBS.iter().enumerate() {
            assert!(s.knob(k).is_some() && linkable(k), "{k}");
            assert!(KNOBS[..i].iter().all(|o| o.1 != *n), "{n}");
        }
    }
}
