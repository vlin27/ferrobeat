//! The movement of a large effect on the screen: wobbles, pattern players, the follower, macro knobs, the pad
//! and the links. The effect says which knobs there are.

use super::face::{Form, beside, cards, cells, check, color, title};
use super::shared::{drawing, pad_at, wave};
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
/// Buttons with numbers, to choose one of several alike. `used` marks those that do something.
pub fn numbers(ui: &mut Ui, now: &mut usize, n: usize, used: impl Fn(usize) -> bool) {
    ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
    for i in 0..n {
        let ink = if *now == i { INK } else if used(i) { TEXT } else { LINE_BAR.lerp_to_gamma(DIM, 0.4) };
        let b = Button::new(RichText::new((i + 1).to_string()).color(ink)).min_size(vec2(26.0, 26.0)).corner_radius(5.0);
        if ui.add(b.fill(if *now == i { ACCENT } else { RAISED })).clicked() {
            *now = i;
        }
    }
}

/// Everything that turns knobs by itself, on a tab of its own.
pub fn movement(ui: &mut Ui, owner: Owner, m: &mut Moves, knobs: &[Named], first: &str) {
    let id = ui.scope_id().with("moves");
    let (mut lfo, mut lane) = ui.data(|d| d.get_temp::<(usize, usize)>(id)).unwrap_or_default();
    let turns = |m: &Moves, from: &str, i: usize| m.links.iter().any(|l| format!("{:?}", l.from) == format!("{from}{}", i + 1) || format!("{:?}", l.by) == format!("{from}{}", i + 1));
    cards(ui, &[1.0, 1.1, 1.0], |ui, card| match card {
        0 => {
            title(ui, "Wobbles: movements that repeat");
            ui.horizontal(|ui| numbers(ui, &mut lfo, LFOS, |i| turns(m, "Lfo", i)));
            let n = lfo + 1;
            let l = m.lfo[lfo];
            let wide = ui.available_width();
            beside(ui, wide - 144.0, |ui| drawing(ui, 112.0, |t| {
                let y = wave(l.shape, (t * 2.0 + l.phase).fract(), t);
                if l.up { y * 0.5 + 0.5 } else { y }
            }), |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let l = &mut m.lfo[lfo];
                choose(ui, "shape", &mut l.shape, Shape::ALL, Shape::label);
                check(ui, &mut l.sync, "In time").on_hover_text("Follow the tempo of the song");
                check(ui, &mut l.up, "Only up");
                check(ui, &mut l.hits, "Starts with hits").on_hover_text("Every loud hit in the sound starts the movement again");
            });
            cells(ui, Form::Field, 2, |ui, i| _ = match i {
                0 if m.lfo[lfo].sync => knob(ui, owner, m, &format!("lfo{n}.steps"), "Length", steps),
                0 => knob(ui, owner, m, &format!("lfo{n}.rate"), "Speed", hz2),
                _ => knob(ui, owner, m, &format!("lfo{n}.phase"), "Starts at", pct),
            });
        }
        1 => {
            title(ui, "Pattern players: drawn movements in time");
            let n = lane + 1;
            ui.horizontal(|ui| {
                numbers(ui, &mut lane, LANES, |i| turns(m, "Lane", i));
                let slot = (m.lane[n - 1].slot.round() as usize).clamp(1, PATTERNS) - 1;
                ready_patterns(ui, |d| *m.pattern_mut(slot) = d.clone());
            });
            let wide = ui.available_width();
            let slot = (m.lane[n - 1].slot.round() as usize).clamp(1, PATTERNS) - 1;
            let mut d = m.pattern(slot).cloned().unwrap_or_default();
            let old = d.clone();
            beside(ui, wide - 134.0, |ui| {
                let wide = ui.available_width();
                sketch(ui, &mut d, Drawn::default(), 112.0, wide);
            }, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let l = &mut m.lane[n - 1];
                check(ui, &mut l.hits, "Starts with hits").on_hover_text("Every loud hit in the sound starts the pattern, instead of the song's bars");
                check(ui, &mut l.once, "Once").on_hover_text("Play it once after a hit and stay at its end");
                check(ui, &mut l.wait, "Finish first").on_hover_text("Play a pattern to its end before changing to another");
            });
            if d != old {
                *m.pattern_mut(slot) = d;
            }
            cells(ui, Form::Field, 3, |ui, i| match i {
                0 => {
                    let r = knob(ui, owner, m, &format!("lane{n}.slot"), "Pattern", whole);
                    if r.changed() && !r.dragged() || r.drag_stopped() {
                        m.lane[n - 1].slot = m.lane[n - 1].slot.round();
                    }
                }
                1 => _ = knob(ui, owner, m, &format!("lane{n}.steps"), "Length", steps),
                _ => _ = knob(ui, owner, m, &format!("lane{n}.smooth"), "Smooth", secs),
            });
        }
        _ => {
            title(ui, "Follower: how loud the sound is");
            let f = &m.follow;
            let (from, to) = (f.floor, f.top);
            drawing(ui, 72.0, |t| {
                let db = -90.0 + t * 102.0;
                ((db - from) / (to - from).max(0.1)).clamp(0.0, 1.0) * 2.0 - 1.0
            });
            let all = [
                ("low_cut", "Not below", hz as fn(f32) -> String), ("high_cut", "Not above", hz), ("floor", "Begins at", dbs), ("top", "Full at", dbs),
                ("attack", "Rises in", secs), ("release", "Falls in", secs),
            ];
            cells(ui, Form::Field, all.len(), |ui, i| {
                let (k, label, f) = all[i];
                knob(ui, owner, m, &format!("follow.{k}"), label, f);
            });
        }
    });
    cards(ui, &[2.4, 1.0], |ui, i| {
        if i == 0 {
            title(ui, "Macros: one that turns several");
            cells(ui, Form::Field, MACROS, |ui, i| macro_of(ui, owner, m, i, true));
        } else {
            title(ui, "Pad: two things at once");
            let wide = ui.available_width();
            let both = std::cell::RefCell::new(&mut *m);
            beside(ui, wide - 110.0, |ui| drop(pad_at(ui, 110.0, &mut both.borrow_mut().pad)), |ui| {
                cells(ui, Form::Field, 2, |ui, i| drop(knob(ui, owner, &mut both.borrow_mut(), ["pad.x", "pad.y"][i], ["Across", "Up"][i], pct)));
            });
        }
    });
    cards(ui, &[1.0], |ui, _| {
        title(ui, "Links: what turns which knob");
        links(ui, m, knobs, first);
    });
    ui.data_mut(|d| d.insert_temp(id, (lfo, lane)));
}

fn macro_of(ui: &mut Ui, owner: Owner, m: &mut Moves, i: usize, rename: bool) {
    let label = if m.names[i].is_empty() { format!("Macro {}", i + 1) } else { m.names[i].clone() };
    knob(ui, owner, m, &format!("macro{}", i + 1), &label, pct);
    if rename {
        let wide = ui.available_width();
        ui.add(TextEdit::singleline(&mut m.names[i]).hint_text("Its name").desired_width(wide - 12.0).char_limit(24).font(FontId::proportional(12.0)));
    }
}
fn in_use(m: &Moves) -> Vec<usize> {
    (0..MACROS).filter(|i| m.links.iter().any(|l| [l.from, l.by].iter().any(|f| *f as usize == From::Macro1 as usize + i))).collect()
}
/// The macro knobs that do something, on a card of their own or bare.
pub fn macros(ui: &mut Ui, owner: Owner, m: &mut Moves, card: bool) {
    let all = in_use(m);
    if !card {
        all.iter().for_each(|i| macro_of(ui, owner, m, *i, false));
    } else if !all.is_empty() {
        cards(ui, &[1.0], |ui, _| {
            title(ui, "Macros of this sound");
            cells(ui, Form::Field, all.len(), |ui, i| macro_of(ui, owner, m, all[i], false));
        });
    }
}

/// The menu of ready-made patterns.
pub fn ready_patterns(ui: &mut Ui, mut use_it: impl FnMut(&Drawn)) {
    ui.menu_button("Ready-made", |ui| {
        ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for x in crate::effects::patterns() {
                if ui.button(&x.name).on_hover_text(&x.about).clicked() {
                    use_it(&x.drawn);
                    ui.close();
                }
            }
        });
    });
}

/// Something drawn: drag a point, click to add one, right-click for more. `clear` is what it is when it is
/// cleared.
pub fn sketch(ui: &mut Ui, d: &mut Drawn, clear: Drawn, tall: f32, wide: f32) {
    sketch_on(ui, d, clear, tall, wide, None);
}
/// The same on a large picture: `ground` draws what lies under the line.
pub fn sketch_on(ui: &mut Ui, d: &mut Drawn, clear: Drawn, tall: f32, wide: f32, ground: Option<&dyn Fn(&Painter, Rect, &Drawn)>) {
    let (r, c) = ui.allocate_exact_size(vec2(wide, tall), Sense::click_and_drag());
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
        let i = near(d, q).or_else(|| {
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
        let i = c.interact_pointer_pos().and_then(|q| near(d, q));
        ui.data_mut(|x| x.insert_temp(asked, i));
    }
    let at = ui.data(|x| x.get_temp::<Option<usize>>(asked)).flatten().filter(|i| *i < d.dots.len());
    c.context_menu(|ui| {
        if let Some(i) = at {
            check(ui, &mut d.dots[i].hold, "Stay until the next point");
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
            *d = clear;
        }
    });
    let p = ui.painter_at(r);
    let on_picture = ground.is_some();
    p.rect_filled(r, if on_picture { ROUND } else { 6.0 }, if on_picture { color(ui) } else { EDGE });
    for i in 1..16 {
        let line = match (on_picture, i % 4 == 0) {
            (true, main) => INK.gamma_multiply(if main { 0.4 } else { 0.14 }),
            (false, true) => LINE_BAR,
            (false, false) => LINE_BEAT,
        };
        p.vline(r.left() + r.width() * i as f32 / 16.0, r.y_range(), Stroke::new(1.0, line));
    }
    if let Some(draw) = ground {
        draw(&p, r, d);
    }
    let n = r.width() as usize;
    let line = (0..=n).map(|i| place(&Dot { at: i as f32 / n as f32, to: d.height(i as f32 / n as f32), bend: 0.0, hold: false }));
    p.add(epaint::Shape::line(line.collect(), if on_picture { Stroke::new(4.0, TEXT) } else { Stroke::new(2.5, color(ui)) }));
    for q in &d.dots {
        if on_picture {
            p.circle(place(q), 5.0, TEXT, Stroke::new(1.5, INK));
        } else {
            p.circle_filled(place(q), 3.5, TEXT);
        }
    }
    c.on_hover_text("Click to add a point and drag to move it. Shift moves it freely. Right-click a point to bend the line, to let it stay, or to remove it");
}

fn links(ui: &mut Ui, m: &mut Moves, knobs: &[Named], first: &str) {
    let own = own();
    let name = |k: &str| knobs.iter().chain(&own).find(|x| x.0 == k).map_or_else(|| k.to_string(), |x| x.1.clone());
    let pick = |ui: &mut Ui, id: (&str, usize), s: &mut From, none: &str| {
        let label = |s: From| if s == From::Always { none.to_string() } else { s.label().to_string() };
        ComboBox::from_id_salt(id).width(150.0).selected_text(label(*s)).show_ui(ui, |ui| {
            for x in From::ALL {
                ui.selectable_value(s, *x, label(*x));
            }
        });
    };
    ui.vertical(|ui| {
        let mut gone = None;
        for (i, l) in m.links.iter_mut().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                pick(ui, ("from", i), &mut l.from, "Always");
                ui.label(RichText::new("turns").color(DIM));
                ComboBox::from_id_salt(("to", i)).width(230.0).height(420.0).selected_text(name(&l.to)).show_ui(ui, |ui| {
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
                ui.label(RichText::new("scaled by").color(DIM));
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
            if ui.add_enabled(m.links.len() < MAX_LINKS, Button::new("Add a link")).clicked() {
                m.links.push(Tie { from: From::Lfo1, by: From::Always, to: first.into(), amount: 0.2 });
            }
            ui.label(RichText::new("Or right-click any knob and choose what turns it").color(DIM));
        });
    });
}
// SHIM
pub fn group(ui: &mut Ui, t: &str, add: impl FnOnce(&mut Ui)) { let mut a=Some(add); ui.push_id(t,|ui| cards(ui,&[1.0],|ui,_|{title(ui,t); ui.horizontal_wrapped(|ui| if let Some(f)=a.take(){f(ui)});})); }
pub fn block(ui: &mut Ui, w: f32, add: impl FnOnce(&mut Ui)) { ui.allocate_ui(vec2(w,60.0),|ui| ui.vertical(add)); }
pub fn ready_sketch(ui: &mut Ui, d: &mut Drawn, more: impl FnOnce(&mut Ui)) { ready_patterns(ui,|x| *d=x.clone()); more(ui); }
