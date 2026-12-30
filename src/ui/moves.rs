//! The movement of a large effect on the screen: wobbles, pattern players, the follower, macro knobs, the pad
//! and the links. The effect says which knobs there are.

use super::widgets::*;
use super::*;
use crate::motion::Shape;
use crate::moves::{Dot, Drawn, From, LANES, LFOS, MACROS, MAX_LINKS, MAX_POINTS, Moves, PATTERNS, Tie};

/// A knob by its whole name, with the name people see.
pub type Named = (String, String);

/// What a link can turn in the movements themselves.
fn own() -> Vec<Named> {
    let mut out = vec![];
    for i in 1..=LFOS {
        out.push((format!("lfo{i}.steps"), format!("Wobble {i}: length")));
        out.push((format!("lfo{i}.rate"), format!("Wobble {i}: speed")));
    }
    for i in 1..=LANES {
        out.push((format!("lane{i}.slot"), format!("Pattern player {i}: pattern")));
        out.push((format!("lane{i}.steps"), format!("Pattern player {i}: length")));
    }
    out
}

fn knob(ui: &mut Ui, owner: Owner, m: &mut Moves, name: &str, label: &str, fmt: fn(f32) -> String) -> Response {
    let start = Moves::default().knob(name).map_or(0.0, |k| *k.0);
    let linked = m.links.iter().any(|l| l.to == name);
    let link = !name.starts_with("macro") && !name.starts_with("pad");
    let Some((v, r)) = m.knob(name) else { return ui.label(name) };
    let k = Knob::new(v, r.lo..=r.hi, start, label).auto(owner, name).fmt(fmt);
    let k = if link { k.ties(linked) } else { k };
    ui.add(if r.log { k.log() } else { k })
}
/// A titled group of knobs, which go on to another row where there is little room.
pub fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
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
/// A column in a row that wraps. It goes to the next line when it does not fit, which `ui.vertical` would not.
pub fn block<R>(ui: &mut Ui, wide: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(vec2(wide, 20.0), Layout::top_down(Align::Min), add).inner
}
/// Buttons with numbers, to choose one of several alike. `used` marks those that do something.
pub fn numbers(ui: &mut Ui, now: &mut usize, n: usize, used: impl Fn(usize) -> bool) {
    ui.spacing_mut().item_spacing.x = 2.0;
    for i in 0..n {
        let ink = if *now == i { INK } else if used(i) { TEXT } else { DIM };
        let b = Button::new(RichText::new((i + 1).to_string()).color(ink)).min_size(vec2(20.0, 20.0));
        if ui.add(b.fill(if *now == i { ACCENT } else { RAISED })).clicked() {
            *now = i;
        }
    }
}

pub fn movement(ui: &mut Ui, owner: Owner, m: &mut Moves, knobs: &[Named], first: &str) {
    let id = ui.scope_id().with("moves");
    let (mut lfo, mut lane) = ui.data(|d| d.get_temp::<(usize, usize)>(id)).unwrap_or_default();
    let turns = |m: &Moves, from: &str, i: usize| m.links.iter().any(|l| format!("{:?}", l.from) == format!("{from}{}", i + 1) || format!("{:?}", l.by) == format!("{from}{}", i + 1));
    group(ui, "Links: what turns which knob", |ui| links(ui, m, knobs, first));
    group(ui, "Wobbles: movements that repeat", |ui| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| numbers(ui, &mut lfo, LFOS, |i| turns(m, "Lfo", i)));
            ui.horizontal(|ui| {
                let l = &mut m.lfo[lfo];
                choose(ui, "shape", &mut l.shape, Shape::ALL, Shape::label);
                ui.checkbox(&mut l.sync, "In time").on_hover_text("Follow the tempo of the song");
            });
            ui.horizontal_wrapped(|ui| {
                let l = &mut m.lfo[lfo];
                ui.checkbox(&mut l.up, "Only up");
                ui.checkbox(&mut l.hits, "Starts over with hits").on_hover_text("Every loud hit in the sound starts the movement again");
            });
        });
        let n = lfo + 1;
        if m.lfo[lfo].sync {
            knob(ui, owner, m, &format!("lfo{n}.steps"), "Length", steps);
        } else {
            knob(ui, owner, m, &format!("lfo{n}.rate"), "Speed", hz2);
        }
        knob(ui, owner, m, &format!("lfo{n}.phase"), "Starts at", pct);
    });
    group(ui, "Pattern players: drawn movements in time", |ui| {
        let n = lane + 1;
        ui.vertical(|ui| {
            ui.horizontal(|ui| numbers(ui, &mut lane, LANES, |i| turns(m, "Lane", i)));
            ui.horizontal_wrapped(|ui| {
                let l = &mut m.lane[n - 1];
                ui.checkbox(&mut l.hits, "Starts with hits").on_hover_text("Every loud hit in the sound starts the pattern, instead of the song's bars");
                ui.checkbox(&mut l.once, "Once").on_hover_text("Play it once after a hit and stay at its end");
                ui.checkbox(&mut l.wait, "Finish first").on_hover_text("Play a pattern to its end before changing to another");
            });
        });
        let r = knob(ui, owner, m, &format!("lane{n}.slot"), "Pattern", whole);
        if r.changed() && !r.dragged() || r.drag_stopped() {
            m.lane[n - 1].slot = m.lane[n - 1].slot.round();
        }
        knob(ui, owner, m, &format!("lane{n}.steps"), "Length", steps);
        knob(ui, owner, m, &format!("lane{n}.smooth"), "Smooth", secs);
        drawing(ui, m, n - 1);
    });
    group(ui, "Follower: how loud the sound is", |ui| {
        for (k, label, f) in [
            ("attack", "Rises in", secs as fn(f32) -> String), ("release", "Falls in", secs), ("low_cut", "Not below", hz), ("high_cut", "Not above", hz),
            ("floor", "Begins at", dbs), ("top", "Full at", dbs),
        ] {
            knob(ui, owner, m, &format!("follow.{k}"), label, f);
        }
    });
    group(ui, "Macro knobs: one knob that turns several", |ui| macros(ui, owner, m, true));
    group(ui, "Pad", |ui| pad(ui, owner, m));
    ui.data_mut(|d| d.insert_temp(id, (lfo, lane)));
}

/// The macro knobs. Without `all`, only those that do something.
pub fn macros(ui: &mut Ui, owner: Owner, m: &mut Moves, all: bool) {
    let used = |m: &Moves, i: usize| m.links.iter().any(|l| [l.from, l.by].iter().any(|f| *f as usize == From::Macro1 as usize + i));
    for i in (0..MACROS).filter(|i| all || used(m, *i)).collect::<Vec<_>>() {
        block(ui, 60.0, |ui| {
            let label = if m.names[i].is_empty() { format!("Macro {}", i + 1) } else { m.names[i].clone() };
            knob(ui, owner, m, &format!("macro{}", i + 1), &label, pct);
            if all {
                ui.add(TextEdit::singleline(&mut m.names[i]).hint_text("name").desired_width(48.0).char_limit(24).font(FontId::proportional(11.0)));
            }
        });
    }
}

/// The pattern of a player: drag a point, click to add one, right-click for more.
fn drawing(ui: &mut Ui, m: &mut Moves, lane: usize) {
    let slot = (m.lane[lane].slot.round() as usize).clamp(1, PATTERNS) - 1;
    let mut d = m.pattern(slot).cloned().unwrap_or_default();
    let old = d.clone();
    sketch(ui, &mut d, |_| {});
    if d != old {
        *m.pattern_mut(slot) = d;
    }
}
/// A line to draw, with whatever `more` puts beside the button for ready-made ones.
pub fn sketch(ui: &mut Ui, now: &mut Drawn, more: impl FnOnce(&mut Ui)) {
    let mut d = now.clone();
    let wide = ui.max_rect().width().clamp(180.0, 420.0);
    block(ui, wide, |ui| {
        let (r, c) = ui.allocate_exact_size(vec2(wide, 84.0), Sense::click_and_drag());
        let held = c.id.with("dot");
        let place = |q: &Dot| pos2(r.left() + q.at * r.width(), r.bottom() - 4.0 - q.to * (r.height() - 8.0));
        let value = |q: Pos2| (((q.x - r.left()) / r.width()).clamp(0.0, 1.0), ((r.bottom() - 4.0 - q.y) / (r.height() - 8.0)).clamp(0.0, 1.0));
        let near = |d: &Drawn, q: Pos2| (0..d.dots.len()).min_by(|a, b| place(&d.dots[*a]).distance(q).total_cmp(&place(&d.dots[*b]).distance(q))).filter(|i| place(&d.dots[*i]).distance(q) < 10.0);
        let fine = ui.input(|i| i.modifiers.shift);
        // Along the pattern, points stick to a 32nd of it, unless Shift is held.
        let stick = |x: f32| if fine { x } else { (x * 32.0).round() / 32.0 };
        if ui.input(|i| i.pointer.primary_pressed())
            && c.contains_pointer()
            && let Some(q) = c.interact_pointer_pos()
        {
            let i = near(&d, q).or_else(|| {
                let (at, to) = value(q);
                (d.dots.len() < MAX_POINTS).then(|| {
                    let i = d.dots.partition_point(|p| p.at <= stick(at));
                    let hold = i > 0 && d.dots[i - 1].hold;
                    d.dots.insert(i, Dot { at: stick(at), to, bend: 0.0, hold });
                    i
                })
            });
            ui.data_mut(|x| x.insert_temp(held, i));
        }
        if c.dragged_by(PointerButton::Primary)
            && let (Some(q), Some(Some(i))) = (c.interact_pointer_pos(), ui.data(|x| x.get_temp::<Option<usize>>(held)))
            && i < d.dots.len()
        {
            let (at, to) = value(q);
            let lo = if i > 0 { d.dots[i - 1].at } else { 0.0 };
            let hi = d.dots.get(i + 1).map_or(1.0, |p| p.at);
            (d.dots[i].at, d.dots[i].to) = (stick(at).clamp(lo, hi), to);
        }
        let asked = c.id.with("asked");
        if c.secondary_clicked() {
            let i = c.interact_pointer_pos().and_then(|q| near(&d, q));
            ui.data_mut(|x| x.insert_temp(asked, i));
        }
        let at = ui.data(|x| x.get_temp::<Option<usize>>(asked)).flatten().filter(|i| *i < d.dots.len());
        c.context_menu(|ui| {
            if let Some(i) = at {
                ui.checkbox(&mut d.dots[i].hold, "Stay until the next point");
                ui.add_enabled(!d.dots[i].hold, Slider::new(&mut d.dots[i].bend, -1.0..=1.0).text("bend"));
                if d.dots.len() > 1 && ui.button("Remove the point").clicked() {
                    d.dots.remove(i);
                    ui.close();
                }
                ui.separator();
            }
            if ui.button("Turn upside down").clicked() {
                d.dots.iter_mut().for_each(|p| p.to = 1.0 - p.to);
            }
            if ui.button("Clear").clicked() {
                d = Drawn::default();
            }
        });
        let p = ui.painter_at(r);
        p.rect_filled(r, 0.0, EDGE);
        for i in 0..=16 {
            let line = if i % 4 == 0 { LINE_BAR } else { LINE_BEAT };
            p.vline(r.left() + r.width() * i as f32 / 16.0, r.y_range(), Stroke::new(1.0, line));
        }
        let n = r.width() as usize;
        let line = (0..=n).map(|i| place(&Dot { at: i as f32 / n as f32, to: d.height(i as f32 / n as f32), bend: 0.0, hold: false }));
        p.add(epaint::Shape::line(line.collect(), Stroke::new(1.5, ACCENT)));
        for q in &d.dots {
            p.circle_filled(place(q), 3.5, TEXT);
        }
        c.on_hover_text("Click to add a point and drag to move it. Shift moves it freely. Right-click a point to bend the line, to let it stay, or to remove it");
        ui.horizontal(|ui| {
            ui.menu_button("Ready-made pattern", |ui| {
                ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for x in crate::effects::patterns() {
                        if ui.button(&x.name).on_hover_text(&x.about).clicked() {
                            d = x.drawn.clone();
                            ui.close();
                        }
                    }
                });
            });
            more(ui);
        });
    });
    *now = d;
}

fn pad(ui: &mut Ui, owner: Owner, m: &mut Moves) {
    let (r, c) = ui.allocate_exact_size(vec2(110.0, 78.0), Sense::click_and_drag());
    if let Some(q) = c.interact_pointer_pos().filter(|_| c.dragged() || c.clicked()) {
        m.pad = [((q.x - r.left()) / r.width()).clamp(0.0, 1.0), ((r.bottom() - q.y) / r.height()).clamp(0.0, 1.0)];
    }
    let p = ui.painter();
    p.rect_filled(r, 0.0, EDGE);
    let q = pos2(r.left() + m.pad[0] * r.width(), r.bottom() - m.pad[1] * r.height());
    p.hline(r.x_range(), q.y, Stroke::new(1.0, LINE_BEAT));
    p.vline(q.x, r.y_range(), Stroke::new(1.0, LINE_BEAT));
    p.circle_filled(q, 5.0, ACCENT);
    c.on_hover_text("Drag to turn two things at once. Add links from the pad to say what");
    knob(ui, owner, m, "pad.x", "Across", pct);
    knob(ui, owner, m, "pad.y", "Up", pct);
}

fn links(ui: &mut Ui, m: &mut Moves, knobs: &[Named], first: &str) {
    let own = own();
    let name = |k: &str| knobs.iter().chain(&own).find(|x| x.0 == k).map_or_else(|| k.to_string(), |x| x.1.clone());
    let pick = |ui: &mut Ui, id: (&str, usize), s: &mut From, none: &str| {
        let label = |s: From| if s == From::Always { none.to_string() } else { s.label().to_string() };
        ComboBox::from_id_salt(id).width(104.0).selected_text(label(*s)).show_ui(ui, |ui| {
            for x in From::ALL {
                ui.selectable_value(s, *x, label(*x));
            }
        });
    };
    ui.vertical(|ui| {
        let mut gone = None;
        for (i, l) in m.links.iter_mut().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                pick(ui, ("from", i), &mut l.from, "Always");
                ui.label(RichText::new("turns").size(11.0).color(DIM));
                ComboBox::from_id_salt(("to", i)).width(140.0).selected_text(name(&l.to)).show_ui(ui, |ui| {
                    for (k, n) in knobs.iter().chain(&own) {
                        if ui.selectable_label(l.to == *k, n).clicked() {
                            l.to = k.clone();
                        }
                    }
                });
                let mut v = l.amount * 100.0;
                let d = DragValue::new(&mut v).range(-100.0..=100.0).speed(0.2).max_decimals(1).prefix("by ").suffix("%");
                if ui.add(d).on_hover_text("How far, as a part of the knob's whole way. Below 0 turns it down").changed() {
                    l.amount = v / 100.0;
                }
                ui.label(RichText::new("scaled by").size(11.0).color(DIM));
                pick(ui, ("by", i), &mut l.by, "nothing");
                if ui.small_button("Remove").clicked() {
                    gone = Some(i);
                }
            });
        }
        if let Some(i) = gone {
            m.links.remove(i);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(m.links.len() < MAX_LINKS, Button::new("+ Link")).clicked() {
                m.links.push(Tie { from: From::Lfo1, by: From::Always, to: first.into(), amount: 0.2 });
            }
            ui.label(RichText::new("Or right-click any knob and choose what turns it").size(11.0).color(DIM));
        });
    });
}
