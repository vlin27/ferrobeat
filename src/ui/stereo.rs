//! Stereo and volume on the screen.

use super::face::{self, Form, beside, cards, cells, check, named, note, title, title_on};
use super::large::{character, header, level_db, look_id, signed_pct, take_link, turn, turns};
use super::moves::{Named, macros, movement};
use super::shared::{drawing, wave};
use super::widgets::*;
use super::*;
use crate::dsp::db;
use crate::bass::Character;
use crate::engine::{Scope, Shared};
use crate::motion::Shape;
use crate::stereo::*;
use std::sync::LazyLock;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Main,
    Width,
    Sides,
    Swing,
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
fn bars(ui: &mut Ui, owner: Owner, x: &mut Stereo, list: &[(&str, &str, Fmt)]) {
    turns(ui, Form::Slide, owner, x, "", list);
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut Stereo) {
    let id = look_id(owner);
    let mut tab = ui.data(|d| d.get_temp::<Tab>(id)).unwrap_or_default();
    take_link(ui, owner, &mut x.motion);
    face::dress(ui, face::STEREO);
    let about = header(ui, owner, x, id, face::STEREO);
    face::tabs(ui, &mut tab, &[
        (Tab::Main, "Main", "How loud, where between left and right, and how wide"),
        (Tab::Width, "Width", "A width of its own for bass, middle and treble"),
        (Tab::Sides, "Left and right", "Mix, delay and turn each side by hand"),
        (Tab::Swing, "Swing", "Moves from side to side by itself"),
        (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad"),
    ], |ui| {
        character(ui, x, "Character");
        ui.allocate_ui(vec2(70.0, 32.0), |ui| face::shaped(ui, Form::Field, |ui| turn(ui, owner, x, "mix", "Mix", pct, true)));
        choose(ui, "hear", &mut x.sound.whole.hear, Hear::ALL, Hear::label);
        ui.label(RichText::new("Hear").color(DIM));
    });
    face::page(ui, tab as u8, matches!(owner, Owner::Inner(..)), |ui| match tab {
        Tab::Main => main(ui, owner, x, about),
        Tab::Width => width(ui, owner, x),
        Tab::Sides => sides(ui, owner, x),
        Tab::Swing => swinging(ui, owner, x),
        Tab::Movement => movement(ui, owner, &mut x.motion, &KNOBS, "pan"),
    });
    ui.data_mut(|d| d.insert_temp(id, tab));
}

/// The sound that comes out just now, and how alike its sides are, from -1 to 1. Nothing while it is silent.
fn live(ui: &Ui, owner: Owner) -> Option<(Vec<[f32; 2]>, f32)> {
    let Owner::Effect(insert, slot) = owner else { return None };
    let shared = ui.data(|d| d.get_temp::<Arc<Shared>>(Id::unique("shared")))?;
    let key = Scope::key(insert, slot);
    if shared.scope.at.swap(key, Relaxed) != key {
        shared.scope.ring.iter().flatten().for_each(|v| v.store(0, Relaxed));
    }
    if !shared.playing.load(Relaxed) {
        return None;
    }
    ui.ctx().request_repaint();
    let x = shared.scope.sound();
    let (lr, ll, rr) = x.iter().fold((0.0, 0.0, 0.0), |a, v| (a.0 + v[0] * v[1], a.1 + v[0] * v[0], a.2 + v[1] * v[1]));
    if ll + rr < 1e-8 {
        return None;
    }
    let alike = if ll * rr > 1e-12 { lr / (ll * rr).sqrt() } else { 0.0 };
    Some((x, alike))
}

fn main(ui: &mut Ui, owner: Owner, x: &mut Stereo, about: &str) {
    let high = face::tall(ui, 200.0);
    let c = face::color(ui);
    let at = face::places(ui, high, &[0.0, 186.0]);
    let now = live(ui, owner);
    fan(ui, at[0], x, c, about, now.as_ref().map(|n| &n.0[..]));

    let r = at[1];
    face::picture_ends(ui, r.bottom());
    let p = ui.painter();
    p.rect_filled(r, ROUND, PANEL);
    p.text(r.min + vec2(12.0, 12.0), Align2::LEFT_TOP, "Heard on one speaker", bold(13.0), TEXT);
    let well = Rect::from_min_max(r.min + vec2(12.0, 36.0), r.max - vec2(12.0, 38.0));
    p.rect_filled(well, 6.0, EDGE);
    let alike = now.map(|n| n.1);
    if let Some(a) = alike {
        let y = well.center().y - a * well.height() / 2.0;
        p.rect_filled(Rect::from_x_y_ranges(well.x_range(), y.min(well.center().y - 1.0)..=y.max(well.center().y + 1.0)), 0.0, if a < 0.0 { RED } else { c });
    }
    p.hline(well.x_range(), well.center().y, Stroke::new(1.0, CAP));
    p.text(well.min + vec2(9.0, 7.0), Align2::LEFT_TOP, "All of it", FontId::proportional(12.0), if alike.is_some_and(|a| a > 0.85) { INK } else { DIM });
    p.text(well.left_bottom() + vec2(9.0, -7.0), Align2::LEFT_BOTTOM, "Cancels out", FontId::proportional(12.0), DIM);
    let says = match alike {
        None => "Play to measure",
        Some(a) if a > 0.6 => "Nothing gets lost",
        Some(a) if a > 0.15 => "A little quieter",
        Some(a) if a > -0.15 => "Clearly quieter",
        _ => "Nearly gone",
    };
    p.text(r.left_bottom() + vec2(12.0, -11.0), Align2::LEFT_BOTTOM, says, bold(14.0), if alike.is_none() { DIM } else { TEXT });
    ui.interact(r, ui.scope_id().with("alike"), Sense::hover()).on_hover_text("How alike left and right are while it plays. In the lower half they cancel each other out on one speaker, such as a phone");

    cards(ui, &[1.0], |ui, _| {
        let list: [(&str, &str, Fmt, &str, &str); 4] = [
            ("pan", "Place", pan, "Left", "Right"), ("level", "Volume", level_db, "Off", "Louder"),
            ("wide.width", "Width", pct, "One point", "Twice as wide"), ("wide.centre_below", "Bass to the centre, below", below, "Off", "500 Hz"),
        ];
        let half = |ui: &mut Ui, two: &[(&str, &str, Fmt, &str, &str)], x: &mut Stereo| cells(ui, Form::Slide, 2, |ui, i| {
            let (k, label, f, from, to) = two[i];
            turn(ui, owner, x, k, label, f, true);
            let wide = ui.available_width();
            let (r, _) = ui.allocate_exact_size(vec2(wide, 15.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, from, FontId::proportional(12.0), DIM);
            ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, to, FontId::proportional(12.0), DIM);
        });
        half(ui, &list[..2], x);
        ui.push_id("second", |ui| half(ui, &list[2..], x));
    });
    cards(ui, &[2.0, 1.1], |ui, i| if i == 0 {
        title_on(ui, &mut x.sound.spread.on, "Spread: makes a narrow sound wide");
        bars(ui, owner, x, &[("spread.amount", "Amount", pct), ("spread.size", "Apart in time", secs), ("spread.from", "Not below", hz)]);
        named(ui, "Character", |ui| choose(ui, "spread character", &mut x.sound.spread.character, Character::ALL, Character::label));
    } else {
        title_on(ui, &mut x.sound.guard.on, "Guard for one speaker").on_hover_text("Narrows the sound at moments where left and right would cancel each other out");
        bars(ui, owner, x, &[("guard.least", "Alike at least", signed_pct), ("guard.release", "Opens in", secs)]);
    });
    macros(ui, owner, &mut x.motion, true);
}

/// The sound seen from above, with the listener at the foot: how wide it is, where it points and how loud it is.
fn fan(ui: &mut Ui, r: Rect, x: &mut Stereo, c: Color32, about: &str, now: Option<&[[f32; 2]]>) {
    let (resp, p) = face::plate(ui, r, "fan", c);
    let resp = resp.on_hover_cursor(CursorIcon::Move).on_hover_text("Seen from above, with you at the foot. The dark fan is worked out from the knobs, and the light points are the sound while it plays. Drag sideways for the place, and up or down for the width");
    if resp.dragged() {
        let d = resp.drag_delta();
        x.sound.whole.pan = (x.sound.whole.pan + d.x / 300.0).clamp(-1.0, 1.0);
        x.sound.wide.width = (x.sound.wide.width - d.y / 160.0).clamp(0.0, 2.0);
    }
    let foot = pos2(r.center().x, r.bottom() - 10.0);
    let far = (r.height() - 40.0).min(r.width() * 0.42);
    let at = |turn: f32, d: f32| foot + Vec2::angled(turn - std::f32::consts::FRAC_PI_2) * d * far;
    let faint = Stroke::new(1.5, INK.gamma_multiply(0.22));
    for d in [1.0f32, 0.667, 0.333] {
        p.add(epaint::Shape::line((0..=48).map(|i| at((i as f32 / 24.0 - 1.0) * std::f32::consts::FRAC_PI_2, d)).collect(), faint));
    }
    p.line_segment([foot, at(0.0, 1.03)], faint);
    let (w, s) = (x.sound.whole, x.sound.wide);
    let spread = if x.sound.spread.on { x.sound.spread.amount * 0.42 } else { 0.0 };
    let wide = (s.width * db(s.sides - s.middle.max(-24.0)) * 0.5 + spread).clamp(0.0, 1.15);
    let (turn, half) = (w.pan * 0.95, (wide * 0.95).max(0.025));
    let loud = if w.level <= -60.0 { 0.05 } else { (0.69 + w.level * 0.02).clamp(0.12, 1.0) };
    for (more, ink) in [(1.05, INK.gamma_multiply(0.28)), (1.0, INK)] {
        let half = half + (more - 1.0) * 1.8;
        let mut m = Mesh::default();
        m.colored_vertex(foot, ink);
        for i in 0..=40u32 {
            let t = (turn - half + half * i as f32 / 20.0).clamp(-1.5, 1.5);
            m.colored_vertex(at(t, loud * more * (0.93 + 0.07 * (i as f32 * 2.4).cos() * (i as f32 * 0.7).cos())), ink);
            if i > 0 {
                m.add_triangle(0, i, i + 1);
            }
        }
        p.add(epaint::Shape::mesh(m));
    }
    if let Some(x) = now {
        for v in x[x.len().saturating_sub(3000)..].iter().step_by(3) {
            let (mid, side) = ((v[0] + v[1]) * 0.5, (v[1] - v[0]) * 0.5);
            // Quiet sound is shown larger, or nothing would be seen of it.
            let size = mid.hypot(side);
            let grow = if size > 1e-5 { size.powf(0.5) / size } else { 0.0 };
            p.circle_filled(foot + vec2(side * grow, -mid.abs() * grow) * far, 1.3, TEXT);
        }
    } else {
        for (t, d, size) in [(turn, 0.62, 8.0), (turn - half * 0.7, 0.78, 5.0), (turn + half * 0.7, 0.78, 5.0)] {
            p.circle_filled(at(t, loud * d), size, TEXT);
        }
    }
    p.circle_filled(foot, 11.0, INK);
    for (side, name) in [(-1.0, "Left"), (1.0, "Right")] {
        let q = foot + vec2(side * far * 1.08, -far * 0.78);
        p.rect_filled(Rect::from_center_size(q + vec2(side * 18.0, 0.0), vec2(14.0, 26.0)), 0.0, INK);
        p.add(epaint::Shape::convex_polygon(vec![q + vec2(side * 9.0, 0.0), q + vec2(-side * 14.0, -28.0), q + vec2(-side * 14.0, 28.0)], INK, Stroke::NONE));
        note(&p, q + vec2(side * 6.0, 38.0), Align2::CENTER_TOP, name);
    }
    note(&p, r.min + vec2(14.0, 9.0), Align2::LEFT_TOP, about);
    note(&p, r.left_bottom() + vec2(14.0, -9.0), Align2::LEFT_BOTTOM, "Drag sideways: place. Up and down: width");
    face::trim(&p, r);
}

fn width(ui: &mut Ui, owner: Owner, x: &mut Stereo) {
    let high = face::tall(ui, 200.0);
    let (wide, c) = (ui.available_width(), face::color(ui));
    let (r, resp, p) = face::stage(ui, wide, high, c);
    face::picture_ends(ui, r.bottom());
    let s = x.sound.wide;
    let all = s.width * db(s.sides - s.middle.max(-24.0)) * 0.5;
    let y = |hz: f32| r.bottom() - (hz / 20.0).log(1000.0).clamp(0.0, 1.0) * r.height();
    let (treble, bass, centre) = (y(s.high), y(s.low), y(s.centre_below));
    let half = |y: f32| {
        let part = if !s.bands { 1.0 } else if y < treble { s.high_width } else if y < bass { s.middle_width } else { s.low_width };
        let t = y - r.top();
        if y > centre { 0.004 } else { (all * part * 0.42 * (0.8 + 0.12 * (t * 0.11).sin() + 0.08 * (t * 0.27).sin())).clamp(0.004, 0.5) }
    };
    let mut m = Mesh::default();
    for i in 0..=(r.height() / 2.0) as u32 {
        let y = r.top() + i as f32 * 2.0;
        let h = half(y) * r.width();
        m.colored_vertex(pos2(r.center().x - h, y), INK);
        m.colored_vertex(pos2(r.center().x + h, y), INK);
        if i > 0 {
            let k = i * 2;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(epaint::Shape::mesh(m));
    p.add(epaint::Shape::dashed_line(&[r.center_top(), r.center_bottom()], Stroke::new(1.0, TEXT.gamma_multiply(0.6)), 5.0, 6.0));
    if s.bands {
        for y in [treble, bass] {
            p.hline(r.x_range(), y, Stroke::new(3.0, TEXT));
        }
        note(&p, pos2(r.left() + 14.0, (treble + bass) / 2.0), Align2::LEFT_CENTER, "Middle");
    }
    note(&p, r.min + vec2(14.0, 8.0), Align2::LEFT_TOP, "Treble");
    note(&p, r.left_bottom() + vec2(14.0, -8.0), Align2::LEFT_BOTTOM, "Bass");
    face::trim(&p, r);
    resp.on_hover_text("How wide each part of the sound is, with the treble above and the bass below. A thin line is one point in the middle");
    cards(ui, &[1.0], |ui, _| {
        title_on(ui, &mut x.sound.wide.bands, "A width for each part");
        bars(ui, owner, x, &[("wide.high_width", "Treble", pct), ("wide.middle_width", "Middle", pct), ("wide.low_width", "Bass", pct)]);
        ui.push_id("ends", |ui| bars(ui, owner, x, &[("wide.low", "Bass ends at", hz), ("wide.high", "Treble begins at", hz)]));
    });
    cards(ui, &[1.0], |ui, _| {
        title(ui, "What both sides share, and what differs");
        let both = std::cell::RefCell::new(&mut *x);
        let wide = ui.available_width();
        beside(ui, wide - 164.0, |ui| bars(ui, owner, &mut both.borrow_mut(), &[("wide.middle", "Volume of the middle", level_db), ("wide.sides", "Volume of the sides", level_db)]), |ui| {
            named(ui, "Character", |ui| choose(ui, "wide character", &mut both.borrow_mut().sound.wide.character, Character::ALL, Character::label));
        });
    });
}

fn sides(ui: &mut Ui, owner: Owner, x: &mut Stereo) {
    let high = face::tall(ui, 150.0);
    let (wide, c) = (ui.available_width(), face::color(ui));
    let (r, resp, p) = face::stage(ui, wide, high, c);
    face::picture_ends(ui, r.bottom());
    let (w, k) = (x.sound.whole, x.sound.cross);
    let off = |e: Ear, left: bool| e == Ear::Both || e == if left { Ear::Left } else { Ear::Right };
    // Two hits, a little different on each side.
    let hit = |t: f32, left: bool| if t < 0.0 { 0.0 } else { (-(t * 2.0).fract() * 4.0).exp() * (0.7 + 0.3 * (t * 190.0 + if left { 0.0 } else { 1.0 }).sin().abs()) };
    let n = r.width() as usize / 2;
    for left in [true, false] {
        let (level, take, late) = if left { (k.left_level, k.right_into_left, k.left_delay) } else { (k.right_level, k.left_into_right, k.right_delay) };
        let gain = if off(w.mute, left) { 0.0 } else { db(level) * (1.0 - (w.pan * if left { 1.0 } else { -1.0 }).max(0.0)) };
        let wave: Vec<[f32; 2]> = (0..=n).map(|i| {
            // The picture is half a second long.
            let t = i as f32 / n as f32;
            let v = ((hit(t - late * 2.0, left) + take * hit(t, !left)) * gain).abs().min(1.1);
            [-v, v]
        }).collect();
        face::swing(&p, r, r.top() + r.height() * if left { 0.25 } else { 0.75 }, r.height() * 0.22, &wave, INK);
    }
    p.hline(r.x_range(), r.center().y, Stroke::new(1.0, INK.gamma_multiply(0.3)));
    note(&p, r.min + vec2(14.0, 8.0), Align2::LEFT_TOP, "Left");
    note(&p, r.left_bottom() + vec2(14.0, -8.0), Align2::LEFT_BOTTOM, "Right");
    face::trim(&p, r);
    resp.on_hover_text("Two hits on each side, half a second in all: how loud each side is, and which comes later");
    cards(ui, &[1.0, 1.0], |ui, i| {
        let (name, me, other, from) = [("Left side", "left", "right_into_left", "Takes from the right"), ("Right side", "right", "left_into_right", "Takes from the left")][i];
        title(ui, name);
        turns(ui, Form::Slide, owner, x, "cross.", &[(&format!("{me}_level"), "Volume", level_db), (other, from, signed_pct)]);
        ui.push_id("late", |ui| turns(ui, Form::Slide, owner, x, "cross.", &[(&format!("{me}_delay"), "Later by", secs), (&format!("{me}_phase"), "Hollow, around", phase)]));
    });
    cards(ui, &[1.0], |ui, _| {
        title(ui, "Repairs");
        let w = &mut x.sound.whole;
        face::line(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            named(ui, "Silence", |ui| choose(ui, "mute", &mut w.mute, Ear::ALL, Ear::label));
            named(ui, "Turn upside down", |ui| choose(ui, "flip", &mut w.flip, Ear::ALL, Ear::label));
            named(ui, "Delays come", |ui| choose(ui, "when", &mut x.sound.cross.when, When::ALL, When::label));
            named(ui, "Moving the place", |ui| choose(ui, "law", &mut w.law, Law::ALL, Law::label));
            check(ui, &mut w.swap, "Exchange left and right");
            check(ui, &mut w.centre, "Centre the wave").on_hover_text("Removes a constant shift of the wave. You can't hear it, but it wastes loudness");
        });
    });
}

fn swinging(ui: &mut Ui, owner: Owner, x: &mut Stereo) {
    cards(ui, &[1.0], |ui, _| {
        title_on(ui, &mut x.sound.swing.on, "Swing: moves by itself");
        let s = x.sound.swing;
        let high = face::tall(ui, 160.0);
        let wide = ui.available_width();
        beside(ui, wide - 160.0, |ui| drawing(ui, high, |t| s.amount * wave(s.shape, (t * 2.0 + s.phase).fract(), t)), |ui| {
            let s = &mut x.sound.swing;
            named(ui, "What moves", |ui| choose(ui, "to", &mut s.to, Aim::ALL, Aim::label));
            named(ui, "Shape", |ui| choose(ui, "shape", &mut s.shape, Shape::ALL, Shape::label));
            check(ui, &mut s.sync, "In time").on_hover_text("Follow the tempo of the song");
        });
        face::picture_ends(ui, ui.cursor().top() - 8.0);
        let long: (&str, &str, Fmt) = if x.sound.swing.sync { ("swing.steps", "Length", steps) } else { ("swing.rate", "Speed", hz2) };
        bars(ui, owner, x, &[("swing.amount", "How far", pct), long, ("swing.phase", "Starts at", pct), ("swing.smooth", "Softens jumps", secs)]);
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
