//! The movements of an instrument on the screen: wobbles, envelopes, macro knobs, the pad and the links between them and
//! the knobs. Every instrument with `Links` shows the same panel.

use super::widgets::*;
use super::*;
use crate::motion::{ENVS, Env, LFOS, Lfo, Link, Links, MACROS, MAX_LINKS, Shape, Source};

/// What a link can turn in the movements themselves.
const MOVES: &[(&str, &str)] = &[
    ("lfo1.steps", "Wobble 1: length"),
    ("lfo1.rate", "Wobble 1: speed"),
    ("lfo2.steps", "Wobble 2: length"),
    ("lfo2.rate", "Wobble 2: speed"),
    ("lfo3.steps", "Wobble 3: length"),
    ("lfo3.rate", "Wobble 3: speed"),
    ("env1.decay", "Envelope 1: decay"),
    ("env2.decay", "Envelope 2: decay"),
    ("env3.decay", "Envelope 3: decay"),
];
pub fn knob_name(knobs: &[(&str, &str)], k: &str) -> String {
    MOVES.iter().chain(knobs).find(|x| x.0 == k).map_or_else(|| k.replace(['_', '.'], " "), |x| x.1.into())
}

pub fn roomy(ui: &Ui) -> bool {
    ui.max_rect().width() > 700.0
}
/// Groups next to each other if there is room, or below each other.
pub fn flow(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let space = vec2(4.0, 4.0);
    if roomy(ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = space;
            add(ui);
        });
    } else {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = space;
            add(ui);
        });
    }
}
/// A titled group of knobs. Where there is little room its knobs go on to another row.
pub fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    if roomy(ui) {
        return super::widgets::section(ui, title, add);
    }
    let wide = ui.available_width();
    Frame::new().fill(BG).inner_margin(4.0).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_width(wide - 10.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).size(11.0).color(DIM));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(1.0, 4.0);
                add(ui);
            });
        });
    });
}
pub fn round(r: Response, v: &mut f32) {
    if r.changed() || r.drag_stopped() {
        *v = if r.dragged() { *v } else { v.round() };
    }
}
/// The names of the settings of one envelope or wobble, which automation needs whole.
fn part(ui: &mut Ui, ch: usize, m: &mut Links, head: &str, start: f32, name: &str, label: &str, fmt: fn(f32) -> String) {
    let full = format!("{head}.{name}");
    let Some((v, r)) = m.knob(&full) else { return };
    let k = Knob::new(v, r.lo..=r.hi, start, label).auto(Owner::Channel(ch), &full).fmt(fmt);
    ui.add(if r.log { k.log() } else { k });
}

/// Draws a movement over its length.
fn drawing(ui: &mut Ui, f: impl Fn(f32) -> f32) {
    let (r, _) = ui.allocate_exact_size(vec2(112.0, 44.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 0.0, EDGE);
    p.hline(r.x_range(), r.center().y, Stroke::new(1.0, LINE_BEAT));
    let n = 112;
    let line = (0..=n).map(|i| {
        let t = i as f32 / n as f32;
        pos2(r.left() + t * r.width(), r.center().y - f(t) * (r.height() / 2.0 - 3.0))
    });
    p.add(epaint::Shape::line(line.collect(), Stroke::new(1.5, ACCENT)));
}

/// All movements of an instrument. `names` are the knobs that links reach, by the names people see. `extra` stands
/// beside the first wobble.
pub fn movement(ui: &mut Ui, ch: usize, m: &mut Links, names: &[(&str, &str)], tip: &str, mut extra: impl FnMut(&mut Ui)) {
    let id = ui.scope_id().with("moves");
    let (mut lfo, mut env) = ui.data(|d| d.get_temp::<(usize, usize)>(id)).unwrap_or_default();
    flow(ui, |ui| {
        section(ui, "Wobbles: movements that repeat", |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| (0..LFOS).for_each(|i| drop(ui.selectable_value(&mut lfo, i, (i + 1).to_string()))));
                let l = &m.lfo[lfo];
                let (shape, up, phase) = (l.shape, l.up, l.phase);
                drawing(ui, |t| {
                    let y = wave(shape, (t * 2.0 + phase).fract(), t);
                    if up { y * 0.5 + 0.5 } else { y }
                });
            });
            ui.vertical(|ui| {
                let l = &mut m.lfo[lfo];
                choose(ui, "shape", &mut l.shape, Shape::ALL, Shape::label);
                ui.checkbox(&mut l.sync, "In time").on_hover_text("Follow the tempo of the song");
                ui.checkbox(&mut l.free, "Keeps running").on_hover_text("Do not start over with every note");
                ui.checkbox(&mut l.up, "Only up");
            });
            let head = format!("lfo{}", lfo + 1);
            let d = Lfo::default();
            if m.lfo[lfo].sync {
                part(ui, ch, m, &head, d.steps, "steps", "Length", super::widgets::steps);
            } else {
                part(ui, ch, m, &head, d.rate, "rate", "Speed", hz2);
            }
            part(ui, ch, m, &head, 0.0, "phase", "Starts at", pct);
            part(ui, ch, m, &head, 0.0, "rise", "Fades in", secs);
            if lfo == 0 {
                extra(ui);
            }
        });
        section(ui, "Envelopes: shapes that every note plays", |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| (0..ENVS).for_each(|i| drop(ui.selectable_value(&mut env, i, (i + 1).to_string()))));
                let e = m.env[env].clone();
                let held = e.delay + e.attack + e.hold + e.decay;
                let all = held * 1.3 + e.release;
                drawing(ui, |t| shape_of(&e, t * all, held * 1.3) * 2.0 - 1.0);
                ui.checkbox(&mut m.env[env].again, "Repeats").on_hover_text("Start over for as long as the note is held");
            });
            let head = format!("env{}", env + 1);
            let d = Env::default();
            for (n, label, start, f) in [
                ("delay", "Delay", d.delay, secs as fn(f32) -> String),
                ("attack", "Attack", d.attack, secs),
                ("hold", "Hold", d.hold, secs),
                ("decay", "Decay", d.decay, secs),
                ("sustain", "Sustain", d.sustain, pct),
                ("release", "Release", d.release, secs),
            ] {
                part(ui, ch, m, &head, start, n, label, f);
            }
        });
        section(ui, "Macro knobs: one knob that turns several", |ui| {
            for i in 0..MACROS {
                ui.vertical(|ui| {
                    let name = format!("macro{}", i + 1);
                    let label = if m.names[i].is_empty() { format!("Macro {}", i + 1) } else { m.names[i].clone() };
                    let k = Knob::new(&mut m.macros[i], 0.0..=1.0, 0.0, &label).auto(Owner::Channel(ch), &name).fmt(pct);
                    ui.add(k);
                    ui.add(TextEdit::singleline(&mut m.names[i]).hint_text("name").desired_width(48.0).char_limit(24).font(FontId::proportional(11.0)));
                });
            }
        });
        section(ui, "Pad", |ui| pad(ui, ch, m));
        section(ui, "Links: what turns which knob", |ui| links(ui, &mut m.links, names, MOVES, MAX_LINKS, tip));
    });
    ui.data_mut(|d| d.insert_temp(id, (lfo, env)));
}

fn wave(s: Shape, t: f32, at: f32) -> f32 {
    let rnd = |i: i32| ((i as f32 * 12.9898).sin() * 43758.547).fract();
    match s {
        Shape::Sine => (t * std::f32::consts::TAU).sin(),
        Shape::Triangle => 1.0 - 4.0 * ((t + 0.25).fract() - 0.5).abs(),
        Shape::Rise => 2.0 * t - 1.0,
        Shape::Fall => 1.0 - 2.0 * t,
        Shape::Square => if t < 0.5 { 1.0 } else { -1.0 },
        Shape::Steps => rnd((at * 8.0) as i32),
        Shape::Drift => {
            let (i, f) = ((at * 6.0) as i32, (at * 6.0).fract());
            rnd(i) + (rnd(i + 1) - rnd(i)) * (0.5 - 0.5 * (f * std::f32::consts::PI).cos())
        }
    }
}
fn shape_of(e: &Env, t: f32, off: f32) -> f32 {
    let fall = |x: f32| if x >= 1.0 { 0.0 } else { (-5.0 * x).exp() };
    if t >= off {
        return shape_of(e, off - 1e-4, off) * fall((t - off) / e.release);
    }
    match t - e.delay {
        t if t < 0.0 => 0.0,
        t if t < e.attack => t / e.attack,
        t => e.sustain + (1.0 - e.sustain) * fall((t - e.attack - e.hold).max(0.0) / e.decay),
    }
}

fn pad(ui: &mut Ui, ch: usize, m: &mut Links) {
    let (r, c) = ui.allocate_exact_size(vec2(110.0, 78.0), Sense::click_and_drag());
    let at = &mut m.pad;
    if let Some(q) = c.interact_pointer_pos().filter(|_| c.dragged() || c.clicked()) {
        *at = [((q.x - r.left()) / r.width()).clamp(0.0, 1.0), ((r.bottom() - q.y) / r.height()).clamp(0.0, 1.0)];
    }
    let p = ui.painter();
    p.rect_filled(r, 0.0, EDGE);
    let q = pos2(r.left() + at[0] * r.width(), r.bottom() - at[1] * r.height());
    p.hline(r.x_range(), q.y, Stroke::new(1.0, LINE_BEAT));
    p.vline(q.x, r.y_range(), Stroke::new(1.0, LINE_BEAT));
    p.circle_filled(q, 5.0, ACCENT);
    c.context_menu(|ui| {
        for (n, name) in [("pad.x", "Automate left to right"), ("pad.y", "Automate bottom to top")] {
            if ui.button(name).clicked() {
                ask(ui.ctx(), Owner::Channel(ch).target(n));
            }
        }
    });
    c.on_hover_text("Drag to turn two things at once. Add links from the pad to say what");
    ui.vertical(|ui| {
        for (i, n) in ["pad.x", "pad.y"].into_iter().enumerate() {
            ui.add(Knob::new(&mut m.pad[i], 0.0..=1.0, 0.0, if i == 0 { "Across" } else { "Up" }).auto(Owner::Channel(ch), n).fmt(pct));
        }
    });
}

/// The list of links: what turns which knob, and how far.
pub fn links(ui: &mut Ui, all: &mut Vec<Link>, knobs: &[(&str, &str)], moves: &[(&str, &str)], most: usize, tip: &str) {
    let pick = |ui: &mut Ui, id: (&str, usize), s: &mut Source, none: &str| {
        let name = |s: Source| if s == Source::Always { none.to_string() } else { s.label().to_string() };
        ComboBox::from_id_salt(id).width(110.0).selected_text(name(*s)).show_ui(ui, |ui| {
            for x in Source::ALL {
                ui.selectable_value(s, *x, name(*x));
            }
        });
    };
    ui.vertical(|ui| {
        let mut gone = None;
        if !all.is_empty() {
            Grid::new("links").num_columns(5).spacing(vec2(6.0, 3.0)).show(ui, |ui| {
                for t in ["This", "turns this", "by", "scaled by", ""] {
                    ui.label(RichText::new(t).size(11.0).color(DIM));
                }
                ui.end_row();
                for (i, l) in all.iter_mut().enumerate() {
                    pick(ui, ("from", i), &mut l.from, "Always");
                    ComboBox::from_id_salt(("to", i)).width(150.0).selected_text(knob_name(knobs, &l.to)).show_ui(ui, |ui| {
                        for (k, n) in knobs.iter().chain(moves) {
                            if ui.selectable_label(l.to == *k, *n).clicked() {
                                l.to = (*k).into();
                            }
                        }
                    });
                    let mut v = l.amount * 100.0;
                    if ui.add(DragValue::new(&mut v).range(-100.0..=100.0).speed(0.2).max_decimals(1).suffix("%")).on_hover_text("How far, as a part of the knob's whole way. Below 0 turns it down").changed() {
                        l.amount = v / 100.0;
                    }
                    pick(ui, ("by", i), &mut l.by, "nothing");
                    if ui.small_button("Remove").clicked() {
                        gone = Some(i);
                    }
                    ui.end_row();
                }
            });
        }
        if let Some(i) = gone {
            all.remove(i);
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(all.len() < most, Button::new("+ Link")).clicked() {
                all.push(Link { from: Source::Lfo1, by: Source::Always, to: "cutoff".into(), amount: 0.2 });
            }
            ui.label(RichText::new(tip).size(11.0).color(DIM));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_is_a_knob() {
        for (k, _) in MOVES {
            assert!(Links::default().moves(k), "{k}");
        }
    }
}
