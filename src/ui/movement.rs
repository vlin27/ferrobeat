//! Movement on the screen, one tab at a time.

use super::face::{self, Form, cards, cells, check, color, named, note, segments};
use super::large::{character, header, look_id, signed_pct, take_link, turn};
use super::moves::{Named, macros, movement, sketch_on};
use super::shared::wave;
use super::widgets::*;
use super::*;
use crate::bass::Character;
use crate::motion::Shape;
use crate::movement::{Grid, Movement, Parted, SLOTS, Set, ShiftKind, Then, Trick, made};
use std::sync::LazyLock;

/// The eight parts, in the order that the sound runs through them, and what moves them.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Tape,
    Stutter,
    Chop,
    Chorus,
    Flanger,
    Phaser,
    Shift,
    Touch,
    Links,
}
const PARTS: [(Tab, &str, &str); 8] = [
    (Tab::Tape, "Time", "Replays the last bars: half speed, stops, rewinds and scratches, along a drawn pattern"),
    (Tab::Stutter, "Stutter", "Repeats short slices"),
    (Tab::Chop, "Volume", "Chops, pumps and gates along a drawn pattern"),
    (Tab::Chorus, "Chorus", "Wavering copies that thicken the sound"),
    (Tab::Flanger, "Flanger", "A copy close behind that sweeps like a jet"),
    (Tab::Phaser, "Phaser", "Hollow spots that wander through the sound"),
    (Tab::Shift, "Shifter", "Moves every frequency by the same amount, out of tune with itself"),
    (Tab::Touch, "Pad", "Twelve effects to play by hand, one at a time"),
];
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
/// Something in a row of controls: a knob, one that only stands on whole numbers, or whatever a function draws.
#[derive(Clone, Copy)]
enum Item {
    Knob(&'static str, &'static str, Fmt),
    Count(&'static str, &'static str),
    Other(&'static str, fn(&mut Ui, &mut Movement)),
}
use Item::{Count, Knob as K, Other};
fn row(ui: &mut Ui, owner: Owner, x: &mut Movement, head: &str, list: &[Item]) {
    ui.push_id(ui.next_auto_id(), |ui| cells(ui, Form::Field, list.len(), |ui, n| match list[n] {
        K(k, label, f) => _ = turn(ui, owner, x, &format!("{head}{k}"), label, f, true),
        Count(k, label) => {
            let name = format!("{head}{k}");
            let r = turn(ui, owner, x, &name, label, whole, true);
            if (r.changed() && !r.dragged() || r.drag_stopped())
                && let Some((v, _)) = crate::sounds::Settings::knob(x, &name)
            {
                *v = v.round();
            }
        }
        Other(label, add) => {
            named(ui, label, |ui| {
                ui.spacing_mut().combo_width = ui.available_width();
                add(ui, x);
            });
        }
    }));
}
fn is_on(x: &mut Movement, t: Tab) -> Option<&mut bool> {
    let s = &mut x.sound;
    Some(match t {
        Tab::Tape => &mut s.tape.on,
        Tab::Stutter => &mut s.stutter.on,
        Tab::Chop => &mut s.chop.on,
        Tab::Chorus => &mut s.chorus.on,
        Tab::Flanger => &mut s.flanger.on,
        Tab::Phaser => &mut s.phaser.on,
        Tab::Shift => &mut s.shift.on,
        Tab::Touch => &mut s.touch.on,
        Tab::Links => return None,
    })
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    let id = look_id(owner);
    take_link(ui, owner, &mut x.motion);
    face::dress(ui, face::MOVEMENT);
    let about = header(ui, owner, x, id, face::MOVEMENT);
    // Another ready-made sound shows the first part that it uses.
    let (from, tab) = ui.data(|d| d.get_temp::<(&'static str, Tab)>(id)).unwrap_or(("-", Tab::Chop));
    let mut tab = if from == about { tab } else { PARTS.iter().map(|p| p.0).find(|t| is_on(x, *t).is_some_and(|o| *o)).unwrap_or(tab) };
    parts(ui, x, &mut tab);
    ui.data_mut(|d| d.insert_temp(id, (about, tab)));
    face::page(ui, tab as u8, matches!(owner, Owner::Inner(..)), |ui| {
        match tab {
            Tab::Tape => tape(ui, owner, x),
            Tab::Stutter => stutter(ui, owner, x),
            Tab::Chop => chop(ui, owner, x),
            Tab::Chorus => chorus(ui, owner, x),
            Tab::Flanger => flanger(ui, owner, x),
            Tab::Phaser => phaser(ui, owner, x),
            Tab::Shift => shift(ui, owner, x),
            Tab::Touch => touch(ui, owner, x),
            Tab::Links => movement(ui, owner, &mut x.motion, &KNOBS, "phaser.low"),
        }
        if tab != Tab::Links {
            macros(ui, owner, &mut x.motion, true);
        }
        cards(ui, &[1.0], |ui, _| {
            ui.horizontal(|ui| {
                let on = tab == Tab::Links;
                let b = Button::new(RichText::new("Links and wobbles").color(if on { INK } else { TEXT })).min_size(vec2(0.0, 30.0));
                if ui.add(if on { b.fill(ACCENT) } else { b }).on_hover_text("What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad").clicked() {
                    let to = if on { PARTS.iter().map(|p| p.0).find(|t| is_on(x, *t).is_some_and(|o| *o)).unwrap_or(Tab::Chop) } else { Tab::Links };
                    ui.data_mut(|d| d.insert_temp(id, (about, to)));
                }
                ui.add_space(8.0);
                let wide = (ui.available_width() - 440.0).clamp(200.0, 420.0);
                ui.allocate_ui(vec2(wide, 34.0), |ui| row(ui, owner, x, "", &[K("input", "Volume in", dbs), K("level", "Volume out", dbs), K("mix", "Mix of everything", pct)]));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| character(ui, x, "Character"));
            });
        });
    });
}

/// The eight parts with their switches and a small picture of what each does.
fn parts(ui: &mut Ui, x: &mut Movement, tab: &mut Tab) {
    let per = if ui.available_width() < 860.0 { 4 } else { 8 };
    let slot = |v: f32| (v.round() as usize).clamp(1, SLOTS) - 1;
    for ((t, name, tip), r) in PARTS.into_iter().zip(face::slots(ui, 8, per, 74.0, 5.0)) {
        let now = *tab == t;
        let c = ui.interact(r, ui.scope_id().with(name), Sense::click()).on_hover_text(tip);
        let mut on = is_on(x, t).is_some_and(|o| *o);
        ui.painter().rect_filled(r, ROUND, if now { ACCENT } else if c.hovered() { BAR_FILL } else { PANEL });
        let ink = if now { INK } else if on { TEXT } else { DIM };
        ui.painter().text(r.min + vec2(12.0, 9.0), Align2::LEFT_TOP, name, bold(13.5), ink);
        let s = Rect::from_min_size(pos2(r.right() - 42.0, r.top() + 8.0), vec2(34.0, 19.0));
        if face::switch(ui, s, ui.scope_id().with((name, "on")), &mut on, "On or off").changed() {
            if let Some(o) = is_on(x, t) {
                *o = on;
            }
            *tab = t;
        }
        if c.clicked() {
            *tab = t;
        }
        let a = Rect::from_min_max(r.min + vec2(12.0, 37.0), r.max - vec2(12.0, 10.0));
        let p = ui.painter_at(r);
        let pen = Stroke::new(2.0, ink);
        let line = |f: &dyn Fn(f32) -> f32| {
            let n = 80;
            _ = p.add(epaint::Shape::line((0..=n).map(|i| {
                let t = i as f32 / n as f32;
                pos2(a.left() + t * a.width(), a.bottom() - f(t.min(0.9999)) * a.height())
            }).collect(), pen));
        };
        match t {
            Tab::Tape => line(&|t| x.drawn(Set::Time, slot(x.sound.tape.slot)).height(t)),
            Tab::Chop => line(&|t| x.drawn(Set::Volume, slot(x.sound.chop.slot)).height(t)),
            Tab::Stutter => (0..7).for_each(|i| _ = p.vline(a.left() + 1.0 + i as f32 * a.width() * 0.11, a.bottom() - a.height() * (1.0 - (i as f32 - 1.0).max(0.0) * 0.11)..=a.bottom(), pen)),
            Tab::Chorus => for (y, d) in [(0.92, 0.0), (0.5, 0.13), (0.12, -0.13)] {
                line(&|t| y + d * (t * std::f32::consts::TAU).sin());
            },
            Tab::Flanger => line(&|t| 0.5 + 0.45 * (t * t * 22.0).cos()),
            Tab::Phaser => line(&|t| 0.92 - 0.85 * ((-((t - 0.3) * 11.0).powi(2)).exp() + (-((t - 0.66) * 11.0).powi(2)).exp())),
            Tab::Shift => (0..5).for_each(|i| _ = p.vline(a.left() + a.width() * (0.08 + 0.2 * i as f32), a.bottom() - a.height() * (1.0 - 0.18 * i as f32)..=a.bottom(), pen)),
            _ => {
                p.hline(a.x_range(), a.center().y, Stroke::new(1.5, ink.gamma_multiply(0.6)));
                p.vline(a.center().x, a.y_range(), Stroke::new(1.5, ink.gamma_multiply(0.6)));
                p.circle_filled(a.center(), 6.0, ink);
            }
        }
        c.widget_info(|| WidgetInfo::selected(Role::Button, true, now, name));
    }
}

/// A few notes and drums to show what happens to them, over one bar.
fn example(t: f32) -> f32 {
    let hits = [(0.0, 1.0), (0.25, 0.85), (0.375, 0.4), (0.4375, 0.75), (0.5, 0.3), (0.625, 0.4), (0.75, 0.85), (0.875, 0.42)];
    let drums = hits.iter().filter(|h| t >= h.0).map(|h| h.1 * (-(t - h.0) * 22.0).exp()).fold(0.0, f32::max);
    drums.max(0.16) * (0.75 + 0.25 * (t * 760.0).sin())
}
fn picture(ui: &mut Ui, cap: &str, tip: &str, draw: impl FnOnce(&Painter, Rect)) {
    let high = face::tall(ui, 170.0);
    let (wide, c) = (ui.available_width(), color(ui));
    let (r, resp, p) = face::stage(ui, wide, high, c);
    face::picture_ends(ui, r.bottom());
    draw(&p, r);
    note(&p, r.min + vec2(14.0, 8.0), Align2::LEFT_TOP, cap);
    face::trim(&p, r);
    resp.on_hover_text(tip);
}
fn beats(p: &Painter, r: Rect) {
    for i in 1..16 {
        p.vline(r.left() + r.width() * i as f32 / 16.0, r.y_range(), Stroke::new(1.0, INK.gamma_multiply(if i % 4 == 0 { 0.4 } else { 0.14 })));
    }
}
/// How strong each part of the sound is, low at the left, after `f` was applied to it. Gives the place of a frequency.
fn spectrum(p: &Painter, r: Rect, f: impl Fn(f32) -> f32) {
    let n = r.width() as usize;
    let line: Vec<Pos2> = (0..=n).map(|i| {
        let t = i as f32 / n as f32;
        let v = 0.5 * (-((t - 0.28) / 0.36).powi(2)).exp() + 0.2 * (-((t - 0.62) / 0.2).powi(2)).exp() + 0.14;
        pos2(r.left() + i as f32, r.bottom() - (v * f(20.0 * 1000f32.powf(t))).clamp(0.0, 0.96) * r.height())
    }).collect();
    face::fill_to(p, &line, |_| r.bottom(), INK);
}

/// The pattern in use, large, to draw on, and the 36 of its set as small pictures.
fn slots(ui: &mut Ui, x: &mut Movement, set: Set, ground: &dyn Fn(&Painter, Rect, &crate::moves::Drawn)) {
    let now = match set {
        Set::Volume => x.sound.chop.slot,
        Set::Time => x.sound.tape.slot,
    };
    let slot = (now.round() as usize).clamp(1, SLOTS) - 1;
    let own = |x: &Movement, i: usize| if set == Set::Volume { &x.volume } else { &x.time }.get(i).is_some_and(Option::is_some);
    let is_own = own(x, slot);
    let m = &made()[set as usize][slot];
    let high = face::tall(ui, 170.0);
    let wide = ui.available_width();
    let top = ui.cursor().min;
    let mut d = x.drawn(set, slot).clone();
    let old = d.clone();
    sketch_on(ui, &mut d, made()[set as usize][0].drawn.clone(), high, wide, Some(ground));
    if d != old {
        x.draw(set, slot, Some(d));
    }
    let r = Rect::from_min_size(top, vec2(wide, high));
    face::picture_ends(ui, r.bottom());
    let p = ui.painter_at(r);
    let t = note(&p, r.min + vec2(14.0, 8.0), Align2::LEFT_TOP, if is_own { format!("{}: drawn by hand", slot + 1) } else { format!("{}: {}", m.name, m.about) });
    face::trim(&p, r);
    if is_own {
        let b = Button::new("Put the ready-made one back");
        if ui.put(Rect::from_min_size(pos2(t.right() + 14.0, r.top() + 5.0), vec2(210.0, 26.0)), b).clicked() {
            x.draw(set, slot, None);
        }
    }
    let per = if wide < 700.0 { 12 } else { 18 };
    for (i, r) in face::slots(ui, SLOTS, per, 38.0, 4.0).into_iter().enumerate() {
        let c = ui.interact(r, ui.scope_id().with(("slot", i)), Sense::click());
        let on = i == slot;
        let p = ui.painter_at(r);
        p.rect_filled(r, 6.0, if on { ACCENT } else if c.hovered() { HOVER } else { PANEL });
        let d = x.drawn(set, i);
        let n = r.width() as usize;
        let line: Vec<Pos2> = (0..=n).map(|i| pos2(r.left() + i as f32, r.bottom() - 2.0 - d.height((i as f32 / n as f32).min(0.9999)) * (r.height() - 5.0))).collect();
        face::fill_to(&p, &line, |_| r.bottom(), if on { INK } else { color(ui) });
        corners(&p, r, BASE);
        let m = &made()[set as usize][i];
        let text = if own(x, i) { format!("{}  drawn by hand", i + 1) } else { format!("{}  {}\n{}", i + 1, m.name, m.about) };
        c.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &text));
        if c.on_hover_text(text).clicked() {
            match set {
                Set::Volume => x.sound.chop.slot = i as f32 + 1.0,
                Set::Time => x.sound.tape.slot = i as f32 + 1.0,
            }
        }
    }
}

fn chop(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    let c = x.sound.chop;
    slots(ui, x, Set::Volume, &|p, r, d| {
        let n = r.width() as usize;
        let both = |f: &dyn Fn(f32) -> f32| (0..=n).map(|i| {
            let v = f(i as f32 / n as f32);
            [-v, v]
        }).collect::<Vec<_>>();
        let mid = r.center().y;
        face::swing(p, r, mid, r.height() * 0.44, &both(&example), INK.gamma_multiply(0.2));
        face::swing(p, r, mid, r.height() * 0.44, &both(&|t| example(t) * (1.0 - c.mix * (1.0 - d.height(t.min(0.9999)).powf(4f32.powf(c.tension))))), INK);
    });
    cards(ui, &[1.0], |ui, _| {
        row(ui, owner, x, "chop.", &[
            K("mix", "Strength", pct), Count("slot", "Pattern"), K("steps", "Length", steps), K("attack", "Rises in", secs), K("release", "Falls in", secs), K("tension", "Bend", signed_pct), K("apart", "Right side later", pct),
        ]);
        let c = &mut x.sound.chop;
        face::line(ui, |ui| {
            ui.spacing_mut().combo_width = 180.0;
            named(ui, "A new pattern begins", |ui| choose(ui, "grid", &mut c.start, Grid::ALL, Grid::label));
            named(ui, "At its end", |ui| ui.add_enabled_ui(c.again || c.hits, |ui| choose(ui, "then", &mut c.then, Then::ALL, Then::label)));
            check(ui, &mut c.again, "Begin at its start").on_hover_text("When another pattern is chosen, instead of going on where the song is in its bar");
            check(ui, &mut c.hits, "Begin with hits").on_hover_text("Every loud hit in the sound starts the pattern");
            check(ui, &mut c.link, "Time follows this pattern").on_hover_text("The time pattern has the same number");
        });
    });
}

fn tape(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    let reach = x.sound.tape.reach;
    slots(ui, x, Set::Time, &|p, r, _| {
        p.add(epaint::Shape::dashed_line(&[r.left_top() + vec2(0.0, 4.0), r.right_top() + vec2(0.0, 4.0)], Stroke::new(1.0, INK.gamma_multiply(0.5)), 6.0, 6.0));
        p.text(r.right_top() + vec2(-12.0, 10.0), Align2::RIGHT_TOP, "Now", FontId::proportional(13.0), INK);
        p.text(r.right_bottom() - vec2(12.0, 8.0), Align2::RIGHT_BOTTOM, format!("{} ago", steps(reach)), FontId::proportional(13.0), INK);
    });
    cards(ui, &[1.0], |ui, _| {
        row(ui, owner, x, "tape.", &[Count("slot", "Pattern"), K("steps", "Length", steps), K("reach", "Reaches back", steps), K("back", "Further back, by hand", steps), K("smooth", "Softens jumps", secs), K("mix", "Mix", pct), K("hold_steps", "Length of the hold", steps)]);
        let c = &mut x.sound.tape;
        face::line(ui, |ui| {
            ui.spacing_mut().combo_width = 180.0;
            named(ui, "A new pattern begins", |ui| choose(ui, "grid", &mut c.start, Grid::ALL, Grid::label));
            named(ui, "At its end", |ui| ui.add_enabled_ui(c.again, |ui| choose(ui, "then", &mut c.then, Then::ALL, Then::label)));
            check(ui, &mut c.again, "Begin at its start").on_hover_text("When another pattern is chosen, instead of going on where the song is in its bar");
            check(ui, &mut c.hold, "Hold: repeat the last").on_hover_text("Repeats the latest part over and over");
        });
    });
}

fn stutter(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    let s = x.sound.stutter;
    picture(ui, "The slice and its repeats over one round", "Each block is a slice. Higher is higher in pitch, and a taller block is louder", |p, r| {
        beats(p, r);
        let n = r.width() as usize;
        let wave: Vec<[f32; 2]> = (0..=n).map(|i| example(i as f32 / n as f32)).map(|v| [-v, v]).collect();
        face::swing(p, r, r.center().y, r.height() * 0.44, &wave, INK.gamma_multiply(0.2));
        let one = s.steps / s.every.max(0.01);
        let wait = if s.hits { 0.0 } else { (s.wait / s.every.max(0.01)).min(0.95) };
        for i in 0..(s.repeats.round() as usize).min(64) {
            let from = wait + i as f32 * one;
            if from + one * 0.3 > 1.0 {
                break;
            }
            let high = r.height() * 0.3 * crate::dsp::db(-(i as f32 * s.fade).abs());
            let mid = r.center().y - (s.pitch + i as f32 * s.climb) * r.height() * 0.014;
            let wide = (one.min(1.0 - from) * s.length * r.width() - 3.0).max(2.0);
            let b = Rect::from_min_max(pos2(r.left() + from * r.width() + 1.0, mid - high), pos2(r.left() + from * r.width() + 1.0 + wide, mid + high));
            p.rect_filled(b.intersect(r.shrink2(vec2(0.0, 6.0))), 3.0, INK);
        }
    });
    cards(ui, &[1.0], |ui, _| {
        let mut list = vec![K("steps", "Slice", steps), Count("repeats", "Repeats")];
        if !x.sound.stutter.hits {
            list.extend([K("every", "A round lasts", steps), K("wait", "Waits for", steps)]);
        }
        list.extend([K("chance", "Chance", pct), K("mix", "Mix", pct)]);
        row(ui, owner, x, "stutter.", &list);
        row(ui, owner, x, "stutter.", &[
            K("pitch", "Pitch", semis), K("climb", "Each one higher by", semis), K("fade", "Each one quieter by", dbs), K("length", "Heard of each", pct),
            Other("", |ui, x| _ = check(ui, &mut x.sound.stutter.hits, "Begins with hits").on_hover_text("Begins when something loud hits, instead of in time with the song")),
            Other("", |ui, x| _ = check(ui, &mut x.sound.stutter.reverse, "Backwards")),
        ]);
    });
}

fn chorus(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    let c = x.sound.chorus;
    picture(ui, "The sound on top and its wavering copies below", "Each line is a copy. How far it wanders is the depth, and how far down it lies the gap", |p, r| {
        p.hline(r.x_range(), r.top() + r.height() * 0.2, Stroke::new(6.0, INK));
        let n = r.width() as usize / 2;
        let copies = c.voices.round().max(1.0) as usize;
        for k in 0..copies {
            let base = 0.3 + (c.delay / 0.05).min(1.0) * 0.12 + 0.5 * (k as f32 + 0.5) / copies as f32;
            let deep = 0.03 + (c.depth / 0.02).min(1.0) * 0.1;
            let line = (0..=n).map(|i| {
                let t = i as f32 / n as f32;
                let turn = k as f32 / copies as f32;
                let v = wave(c.wave1, (t * 2.0 + turn).fract(), t) + c.amount2 * wave(c.wave2, (t * 3.1 * (c.rate2 / c.rate1.max(0.01)).clamp(0.3, 6.0) + turn).fract(), t);
                pos2(r.left() + i as f32 * 2.0, r.top() + r.height() * (base + deep * v * 0.6))
            });
            p.add(epaint::Shape::line(line.collect(), Stroke::new(4.0, INK.gamma_multiply(0.35 + 0.65 * c.mix.min(1.0)))));
        }
    });
    cards(ui, &[1.0], |ui, _| {
        row(ui, owner, x, "chorus.", &[
            K("mix", "Mix", pct), Count("voices", "Copies"), K("depth", "Depth", secs), K("delay", "Gap", secs), K("width", "Width", pct), K("feedback", "Again", pct), K("stereo", "Left, right apart", degrees),
        ]);
    });
    cards(ui, &[1.0, 1.2, 1.2, 1.2], |ui, i| {
        let shape: fn(&mut Ui, &mut Movement) = match i {
            0 => |ui, x| choose(ui, "w1", &mut x.sound.chorus.wave1, Shape::ALL, Shape::label),
            1 => |ui, x| choose(ui, "w2", &mut x.sound.chorus.wave2, Shape::ALL, Shape::label),
            _ => |ui, x| choose(ui, "w3", &mut x.sound.chorus.wave3, Shape::ALL, Shape::label),
        };
        match i {
            0 => {
                let speed = if x.sound.chorus.sync { K("steps", "Length", steps) } else { K("rate1", "Speed", hz2) };
                row(ui, owner, x, "chorus.", &[Other("Wobble 1", shape), speed]);
                check(ui, &mut x.sound.chorus.sync, "In time").on_hover_text("The first wobble follows the tempo of the song");
            }
            1 => row(ui, owner, x, "chorus.", &[Other("Wobble 2", shape), K("rate2", "Speed", hz2), K("amount2", "Strength", pct)]),
            2 => row(ui, owner, x, "chorus.", &[Other("Wobble 3", shape), K("rate3", "Speed", hz2), K("amount3", "Strength", pct)]),
            _ => {
                let mut list = vec![Other("Which part", |ui, x| choose(ui, "only", &mut x.sound.chorus.only, Parted::ALL, Parted::label))];
                if x.sound.chorus.only != Parted::All {
                    list.push(K("split", "Parted at", hz));
                }
                list.push(Other("Character", |ui, x| choose(ui, "chorus character", &mut x.sound.chorus.character, Character::ALL, Character::label)));
                row(ui, owner, x, "chorus.", &list);
            }
        }
    });
}

fn flanger(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    let f = x.sound.flanger;
    picture(ui, "The hollows that sweep through the sound, low on the left", "What the copy takes from the sound and adds to it, at one moment of the sweep", |p, r| {
        let gap = f.delay + f.depth * 0.35;
        spectrum(p, r, |hz| {
            let a = std::f32::consts::TAU * hz * gap;
            let ring = f.feedback * 0.8;
            let near = 1.0 / (1.0 - ring * a.cos()).hypot(ring * a.sin()).max(0.12);
            // Hollows that lie closer than the picture can show melt together.
            let seen = 1.0 / (1.0 + (hz * gap * 0.012).powi(2));
            0.62 * (f.dry + f.wet * near * a.cos() * seen).hypot(f.wet * near * a.sin() * seen)
        });
    });
    cards(ui, &[1.0], |ui, _| {
        row(ui, owner, x, "flanger.", &[K("wet", "Effect", signed_pct), K("dry", "Original", signed_pct), K("cross", "Sides exchanged", signed_pct), K("feedback", "Ring", signed_pct), K("delay", "Gap", secs), K("depth", "Depth", secs)]);
        let speed = if x.sound.flanger.sync { K("steps", "Length", steps) } else { K("rate", "Speed", hz2) };
        row(ui, owner, x, "flanger.", &[speed, K("shape", "Round, even", pct), Count("layers", "Layers"), K("spread", "Layers apart", pct), K("damp", "High cut", hz), K("stereo", "Left, right apart", degrees)]);
        let f = &mut x.sound.flanger;
        face::line(ui, |ui| {
            named(ui, "Character", |ui| choose(ui, "flanger character", &mut f.character, Character::ALL, Character::label));
            check(ui, &mut f.sync, "In time").on_hover_text("Follow the tempo of the song");
        });
    });
}

fn phaser(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    let f = x.sound.phaser;
    picture(ui, "The hollows and how far they wander, low on the left", "The hollows in the middle of their way, and the lines between which they wander", |p, r| {
        let (mid, n) = ((f.low * f.high).sqrt(), f.stages.round() as i32);
        spectrum(p, r, |hz| {
            let a: f32 = (0..n).map(|i| -2.0 * (hz / (mid * 2f32.powf((i as f32 - (n - 1) as f32 / 2.0) * f.spread * 0.8))).atan()).sum();
            (1.0 - f.mix + f.mix * a.cos()).hypot(f.mix * a.sin()) * (1.0 + f.feedback * 0.5 * a.cos())
        });
        for (hz, name) in [(f.low, "Lowest"), (f.high, "Highest")] {
            let at = r.left() + (hz / 20.0).log(1000.0) * r.width();
            p.vline(at, r.y_range(), Stroke::new(3.0, TEXT));
            face::tag(p, pos2(at + 7.0, r.bottom() - 9.0), Align2::LEFT_BOTTOM, name);
        }
    });
    cards(ui, &[1.0], |ui, _| {
        row(ui, owner, x, "phaser.", &[K("mix", "Mix", pct), Count("stages", "Stages"), K("low", "Lowest", hz), K("high", "Highest", hz), K("feedback", "Ring", signed_pct), K("spread", "Spread", pct)]);
        let speed = if x.sound.phaser.sync { K("steps", "Length", steps) } else { K("rate", "Speed", hz2) };
        row(ui, owner, x, "phaser.", &[
            Other("Shape of the sweep", |ui, x| choose(ui, "phaser shape", &mut x.sound.phaser.shape, Shape::ALL, Shape::label)), speed, K("stereo", "Left, right apart", degrees), K("level", "Volume", dbs),
            Other("Character", |ui, x| choose(ui, "phaser character", &mut x.sound.phaser.character, Character::ALL, Character::label)),
            Other("", |ui, x| _ = check(ui, &mut x.sound.phaser.sync, "In time").on_hover_text("Follow the tempo of the song")),
        ]);
    });
}

fn shift(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    let f = x.sound.shift;
    picture(ui, "The tones of the sound before, pale, and after, dark", "A note is a row of evenly spaced tones. Moved by the same amount they no longer fit together, which sounds like metal or a bell", |p, r| {
        // As if the note were at 220 Hz.
        let by = (f.amount / 220.0).clamp(-6.0, 6.0);
        let bars = |to: f32, w: f32, c: Color32, much: f32| for n in 1..=12 {
            let at = r.left() + r.width() * (n as f32 + to) / 13.0;
            if at > r.left() && at < r.right() {
                p.vline(at, r.bottom() - r.height() * 0.76 * much / (n as f32).powf(0.55)..=r.bottom(), Stroke::new(w, c));
            }
        };
        bars(0.0, 5.0, INK.gamma_multiply(0.3), 1.0);
        let ways: &[f32] = match f.kind {
            ShiftKind::Up => &[1.0],
            ShiftKind::Down => &[-1.0],
            ShiftKind::Apart | ShiftKind::Ring => &[1.0, -1.0],
        };
        for w in ways {
            bars(by * w, 7.0, INK, f.mix * if ways.len() > 1 { 0.8 } else { 1.0 });
        }
    });
    cards(ui, &[1.0], |ui, _| {
        row(ui, owner, x, "shift.", &[K("amount", "Moves by", hz3), K("mix", "Mix", pct), K("feedback", "Again", pct), K("delay", "Later by", secs), K("low_cut", "Not below", hz)]);
        let f = &mut x.sound.shift;
        face::line(ui, |ui| {
            named(ui, "Direction", |ui| if let Some(k) = segments(ui, Some(f.kind), ShiftKind::ALL, ShiftKind::label) {
                f.kind = k;
            });
            named(ui, "Character", |ui| choose(ui, "shift character", &mut f.character, Character::ALL, Character::label));
        });
    });
}

fn touch(ui: &mut Ui, owner: Owner, x: &mut Movement) {
    let high = face::tall(ui, 230.0);
    let at = face::places(ui, high, &[0.0, 248.0]);
    face::picture_ends(ui, at[0].bottom());
    let r = at[0];
    let t = &mut x.sound.touch;
    let ways = t.kind.ways();
    let fill = color(ui);
    let (c, p) = face::plate(ui, r, "pad", fill);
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
    let q = pos2(r.left() + t.x * r.width(), r.bottom() - t.y * r.height());
    p.vline(q.x, r.y_range(), Stroke::new(2.0, INK.gamma_multiply(0.4)));
    p.hline(r.x_range(), q.y, Stroke::new(2.0, INK.gamma_multiply(0.4)));
    p.circle_filled(q, 26.0, if t.on { INK } else { INK.gamma_multiply(0.6) });
    note(&p, r.min + vec2(14.0, 8.0), Align2::LEFT_TOP, format!("Up: {}", ways[1].to_lowercase()));
    note(&p, r.max - vec2(14.0, 8.0), Align2::RIGHT_BOTTOM, format!("Across: {}", ways[0].to_lowercase()));
    face::trim(&p, r);
    c.on_hover_text("Hold and drag to play it. It sounds only while you hold, unless the switch of the pad is on");
    let r = at[1];
    let (w, h) = ((r.width() - 5.0) / 2.0, (r.height() - 25.0) / 6.0);
    for (i, k) in Trick::ALL.iter().enumerate() {
        let b = Rect::from_min_size(r.min + vec2((i % 2) as f32 * (w + 5.0), (i / 2) as f32 * (h + 5.0)), vec2(w, h));
        let (c, ink) = face::tile(ui, b, ui.scope_id().with(("trick", i)), t.kind == *k);
        ui.painter().text(b.center(), Align2::CENTER_CENTER, k.label(), bold(13.0), ink);
        c.widget_info(|| WidgetInfo::selected(Role::Button, true, t.kind == *k, k.label()));
        if c.clicked() {
            t.kind = *k;
        }
    }
    cards(ui, &[1.0], |ui, _| {
        row(ui, owner, x, "touch.", &[K("x", "Across", pct), K("y", "Up", pct), K("steps", "Speed", steps), K("smooth", "Follows in", secs), K("mix", "Mix", pct)]);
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
