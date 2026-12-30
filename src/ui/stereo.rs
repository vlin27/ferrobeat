//! Stereo and volume on the screen.

use super::large::{header, level_db, signed_pct, take_link, turn, window_button};
use super::moves::{Named, block, group, macros, movement};
use super::widgets::*;
use super::*;
use crate::bass::Character;
use crate::engine::{Scope, Shared};
use crate::motion::Shape;
use crate::stereo::*;
use std::sync::LazyLock;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Place,
    Sides,
    Movement,
}
type Fmt = fn(f32) -> String;

/// Every knob that a link may turn, by the name people see.
static KNOBS: LazyLock<Vec<Named>> = LazyLock::new(|| {
    let list = [
        ("pan", "Left or right"), ("level", "Volume"), ("mix", "Mix"), ("wide.width", "Width"), ("wide.middle", "Middle"), ("wide.sides", "Sides"),
        ("wide.centre_below", "Centre below"), ("wide.low", "Width: bass ends"), ("wide.high", "Width: treble from"), ("wide.low_width", "Width of the bass"),
        ("wide.middle_width", "Width of the middle"), ("wide.high_width", "Width of the treble"), ("spread.amount", "Spread"), ("spread.size", "Spread: size"),
        ("spread.from", "Spread: from"), ("swing.amount", "Swing"), ("swing.rate", "Swing: speed"), ("swing.steps", "Swing: length"), ("guard.least", "Guard: how alike"),
        ("cross.right_into_left", "Right into left"), ("cross.left_into_right", "Left into right"), ("cross.left_level", "Left: volume"), ("cross.right_level", "Right: volume"),
        ("cross.left_delay", "Left: delay"), ("cross.right_delay", "Right: delay"), ("cross.left_phase", "Left: phase"), ("cross.right_phase", "Right: phase"),
    ];
    list.iter().map(|(k, n)| (k.to_string(), n.to_string())).collect()
});

fn phase(v: f32) -> String {
    if v >= 22000.0 { "off".into() } else { hz(v) }
}
fn below(v: f32) -> String {
    if v <= 20.0 { "off".into() } else { hz(v) }
}
fn knobs(ui: &mut Ui, owner: Owner, x: &mut Stereo, list: &[(&str, &str, Fmt)]) {
    for (k, label, f) in list {
        turn(ui, owner, x, k, label, *f, true);
    }
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut Stereo) {
    let id = Id::unique("look").with(format!("{owner:?}"));
    let mut tab = ui.data(|d| d.get_temp::<Tab>(id)).unwrap_or_default();
    take_link(ui, owner, &mut x.motion);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
        header(ui, x, id);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            knobs(ui, owner, x, &[("mix", "Mix", pct)]);
            block(ui, 130.0, |ui| {
                ui.label(RichText::new("Listen to").size(11.0).color(DIM));
                choose(ui, "hear", &mut x.sound.whole.hear, Hear::ALL, Hear::label);
            });
            window_button(ui, owner);
            macros(ui, owner, &mut x.motion, false);
        });
        ui.horizontal_wrapped(|ui| {
            for (t, name, tip) in [
                (Tab::Place, "Place and width", "How loud, where between left and right, and how wide"),
                (Tab::Sides, "Left and right", "Mix, delay and turn each side by hand"),
                (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad"),
            ] {
                ui.selectable_value(&mut tab, t, name).on_hover_text(tip);
            }
        });
        match tab {
            Tab::Place => place(ui, owner, x),
            Tab::Sides => sides(ui, owner, x),
            Tab::Movement => movement(ui, owner, &mut x.motion, &KNOBS, "pan"),
        }
    });
    ui.data_mut(|d| d.insert_temp(id, tab));
}

/// Where the sound is, as it plays: up is in the centre, left and right are the sides.
fn picture(ui: &mut Ui, owner: Owner) {
    let (r, c) = ui.allocate_exact_size(vec2(170.0, 118.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, EDGE);
    let foot = pos2(r.center().x, r.bottom() - 14.0);
    let far = r.height() - 22.0;
    for turn in [-0.25f32, 0.0, 0.25] {
        let d = vec2((turn * std::f32::consts::PI).sin(), -(turn * std::f32::consts::PI).cos()) * far;
        p.line_segment([foot, foot + d], Stroke::new(1.0, LINE_BAR));
    }
    let mut alike = 1.0;
    if let Owner::Effect(insert, slot) = owner
        && let Some(shared) = ui.data(|d| d.get_temp::<Arc<Shared>>(Id::unique("shared")))
    {
        let key = Scope::key(insert, slot);
        if shared.scope.at.swap(key, Relaxed) != key {
            shared.scope.ring.iter().flatten().for_each(|v| v.store(0, Relaxed));
        }
        if shared.playing.load(Relaxed) {
            let x = shared.scope.sound();
            let (mut lr, mut ll, mut rr) = (0.0, 0.0, 0.0);
            for v in &x {
                (lr, ll, rr) = (lr + v[0] * v[1], ll + v[0] * v[0], rr + v[1] * v[1]);
            }
            if ll * rr > 1e-9 {
                alike = lr / (ll * rr).sqrt();
            }
            for v in x[x.len() - 3000..].iter().step_by(3) {
                let (mid, side) = ((v[0] + v[1]) * 0.5, (v[1] - v[0]) * 0.5);
                // Quiet sound is shown larger, or nothing would be seen of it.
                let size = mid.hypot(side);
                let grow = if size > 1e-5 { size.powf(0.5) / size } else { 0.0 };
                p.circle_filled(foot + vec2(side * grow, -mid.abs() * grow) * far, 0.8, CURVE);
            }
            ui.ctx().request_repaint();
        }
    }
    // How alike the sides are.
    let bar = Rect::from_min_max(pos2(r.left() + 8.0, r.bottom() - 8.0), pos2(r.right() - 8.0, r.bottom() - 4.0));
    p.rect_filled(bar, 0.0, RAISED);
    let at = bar.left() + bar.width() * (alike * 0.5 + 0.5);
    p.rect_filled(Rect::from_x_y_ranges(at - 2.0..=at + 2.0, bar.y_range()), 0.0, if alike < 0.0 { RED } else { ACCENT });
    c.on_hover_text("Where the sound is while it plays: upwards is the centre, to the left and right are the sides.\nThe mark below shows how alike the sides are. On the left half, in red, they cancel each other out on one speaker, such as a phone");
}

fn place(ui: &mut Ui, owner: Owner, x: &mut Stereo) {
    group(ui, "Place and volume", |ui| {
        picture(ui, owner);
        block(ui, 170.0, |ui| {
            let w = &mut x.sound.whole;
            for (label, id, v) in [("Mute", "mute", &mut w.mute), ("Upside down", "flip", &mut w.flip)] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).size(11.0).color(DIM));
                    choose(ui, id, v, Ear::ALL, Ear::label);
                });
            }
            ui.checkbox(&mut w.swap, "Exchange left and right");
            ui.checkbox(&mut w.centre, "Centre the wave").on_hover_text("Removes a constant shift of the wave. You can't hear it, but it wastes loudness");
            choose(ui, "law", &mut w.law, Law::ALL, Law::label);
        });
        knobs(ui, owner, x, &[("pan", "Left / right", pan), ("level", "Volume", level_db)]);
    });
    group(ui, "Width: how far left and right differ", |ui| {
        knobs(ui, owner, x, &[("wide.width", "Width", pct), ("wide.middle", "Middle", level_db), ("wide.sides", "Sides", level_db), ("wide.centre_below", "Centre below", below)]);
        ui.end_row();
        block(ui, 130.0, |ui| {
            ui.checkbox(&mut x.sound.wide.bands, "Bass, middle, treble").on_hover_text("Each gets a width of its own");
            choose(ui, "wide character", &mut x.sound.wide.character, Character::ALL, Character::label);
        });
        if x.sound.wide.bands {
            knobs(ui, owner, x, &[("wide.low_width", "Bass", pct), ("wide.low", "Bass ends", hz), ("wide.middle_width", "Middle", pct), ("wide.high", "Treble from", hz), ("wide.high_width", "Treble", pct)]);
        }
    });
    group(ui, "Spread: makes a narrow sound wide", |ui| {
        block(ui, 100.0, |ui| {
            ui.checkbox(&mut x.sound.spread.on, "On");
            choose(ui, "spread character", &mut x.sound.spread.character, Character::ALL, Character::label);
        });
        ui.add_enabled_ui(x.sound.spread.on, |ui| knobs(ui, owner, x, &[("spread.amount", "Amount", pct), ("spread.size", "Size", secs), ("spread.from", "From", hz)]));
    });
    group(ui, "Swing: moves by itself", |ui| {
        block(ui, 110.0, |ui| {
            let s = &mut x.sound.swing;
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.on, "On");
                ui.checkbox(&mut s.sync, "In time").on_hover_text("Follow the tempo of the song");
            });
            choose(ui, "to", &mut s.to, Aim::ALL, Aim::label);
            choose(ui, "shape", &mut s.shape, Shape::ALL, Shape::label);
        });
        let long: (&str, &str, Fmt) = if x.sound.swing.sync { ("swing.steps", "Length", steps) } else { ("swing.rate", "Speed", hz2) };
        knobs(ui, owner, x, &[("swing.amount", "Amount", pct), long, ("swing.phase", "Starts at", pct), ("swing.smooth", "Smooth", secs)]);
    });
    group(ui, "Guard: keeps it working on one speaker", |ui| {
        ui.checkbox(&mut x.sound.guard.on, "On").on_hover_text("Narrows the sound at moments where left and right would cancel each other out");
        ui.add_enabled_ui(x.sound.guard.on, |ui| knobs(ui, owner, x, &[("guard.least", "How alike", signed_pct), ("guard.release", "Opens in", secs)]));
    });
}

fn sides(ui: &mut Ui, owner: Owner, x: &mut Stereo) {
    group(ui, "Mixing the sides", |ui| {
        knobs(ui, owner, x, &[
            ("cross.left_level", "Left", level_db), ("cross.right_into_left", "R into L", signed_pct), ("cross.left_into_right", "L into R", signed_pct), ("cross.right_level", "Right", level_db),
        ]);
    });
    group(ui, "Delay and phase of each side", |ui| {
        choose(ui, "when", &mut x.sound.cross.when, When::ALL, When::label);
        knobs(ui, owner, x, &[
            ("cross.left_delay", "Left later", secs), ("cross.right_delay", "Right later", secs), ("cross.left_phase", "Left phase", phase), ("cross.right_phase", "Right phase", phase),
        ]);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::Parts;

    #[test]
    fn every_name_is_a_knob() {
        let mut s = StereoSound::default();
        for (i, (k, n)) in KNOBS.iter().enumerate() {
            assert!(s.knob(k).is_some() && linkable(k), "{k}");
            assert!(KNOBS[..i].iter().all(|o| o.1 != *n), "{n}");
        }
    }
}
