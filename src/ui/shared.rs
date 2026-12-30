//! What the larger instruments share on the screen: groups of knobs, movement, step patterns and links.

use super::widgets::*;
use super::*;
use crate::bass::*;
use crate::motion::{ENVS, Env, LFOS, Lfo, Link, Links, MACROS, MAX_LINKS, Shape, Source};

/// Whose settings these are: the channel, and what comes before their names, such as `stack2.`.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    pub ch: usize,
    pub head: &'a str,
}
impl Place<'_> {
    pub fn name(&self, k: &str) -> String {
        format!("{}{k}", self.head)
    }
}
/// What a link can turn in the movements themselves.
pub const MOVES: &[(&str, &str)] = &[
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

/// The list of knobs a link can turn, by the names people see. An empty name becomes that of the first choice for a new
/// link.
pub fn pick_knob(ui: &mut Ui, i: usize, to: &mut String, knobs: &[&[(&str, &str)]]) {
    if to.is_empty() {
        *to = "cutoff".into();
        return;
    }
    let all = || knobs.iter().flat_map(|k| k.iter());
    let name = all().find(|x| x.0 == *to).map_or_else(|| to.replace(['_', '.'], " "), |x| x.1.into());
    ComboBox::from_id_salt(("to", i)).width(150.0).selected_text(name).show_ui(ui, |ui| {
        for (k, n) in all() {
            if ui.selectable_label(to == k, *n).clicked() {
                *to = (*k).into();
            }
        }
    });
}

pub fn level_db(v: f32) -> String {
    if v <= SILENT { "off".into() } else { dbs(v) }
}
pub fn copies(v: f32) -> String {
    format!("{v:.0}x")
}
pub fn signed_pct(v: f32) -> String {
    format!("{:+.0}%", v * 100.0)
}
pub fn cut_hz(v: f32) -> String {
    if v <= 20.0 { "off".into() } else { hz(v) }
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
pub fn character(ui: &mut Ui, id: &str, c: &mut Character) {
    choose(ui, id, c, Character::ALL, Character::label);
}

/// The names of the settings of one envelope or wobble, which automation needs whole.
fn part(ui: &mut Ui, at: Place, m: &mut Links, head: &str, start: f32, name: &str, label: &str, fmt: fn(f32) -> String) {
    let full = format!("{head}.{name}");
    let Some((v, r)) = m.knob(&full) else { return };
    let all = at.name(&full);
    let k = Knob::new(v, r.lo..=r.hi, start, label).auto(Owner::Channel(at.ch), &all).fmt(fmt);
    ui.add(if r.log { k.log() } else { k });
}

/// Draws a movement over its length.
pub fn drawing(ui: &mut Ui, f: impl Fn(f32) -> f32) {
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

/// Wobbles, envelopes, macro knobs, the pad and the links. `first` adds what wobble 1 turns by itself, and `to`
/// lets the person pick a knob for a link, or names the one that a new link starts with. `tip` stands under the links.
pub fn movement(ui: &mut Ui, at: Place, m: &mut Links, tip: &str, first: impl FnOnce(&mut Ui), to: impl Fn(&mut Ui, usize, &mut String)) {
    let id = Id::unique(("moves", at.head.len()));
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
                part(ui, at, m, &head, d.steps, "steps", "Length", super::widgets::steps);
            } else {
                part(ui, at, m, &head, d.rate, "rate", "Speed", hz2);
            }
            part(ui, at, m, &head, 0.0, "phase", "Starts at", pct);
            part(ui, at, m, &head, 0.0, "rise", "Fades in", secs);
            if lfo == 0 {
                first(ui);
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
                part(ui, at, m, &head, start, n, label, f);
            }
        });
        section(ui, "Macro knobs: one knob that turns several", |ui| {
            for i in 0..MACROS {
                ui.vertical(|ui| {
                    let name = at.name(&format!("macro{}", i + 1));
                    let label = if m.names[i].is_empty() { format!("Macro {}", i + 1) } else { m.names[i].clone() };
                    let k = Knob::new(&mut m.macros[i], 0.0..=1.0, 0.0, &label).auto(Owner::Channel(at.ch), &name).fmt(pct);
                    ui.add(k);
                    ui.add(TextEdit::singleline(&mut m.names[i]).hint_text("name").desired_width(48.0).char_limit(24).font(FontId::proportional(11.0)));
                });
            }
        });
        section(ui, "Pad", |ui| pad(ui, at, m));
        section(ui, "Links: what turns which knob", |ui| links(ui, &mut m.links, MAX_LINKS, tip, to));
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

fn pad(ui: &mut Ui, place: Place, m: &mut Links) {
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
                ask(ui.ctx(), Owner::Channel(place.ch).target(&place.name(n)));
            }
        }
    });
    c.on_hover_text("Drag to turn two things at once. Add links from the pad to say what");
    ui.vertical(|ui| {
        for (i, n) in ["pad.x", "pad.y"].into_iter().enumerate() {
            ui.add(Knob::new(&mut m.pad[i], 0.0..=1.0, 0.0, if i == 0 { "Across" } else { "Up" }).auto(Owner::Channel(place.ch), &place.name(n)).fmt(pct));
        }
    });
}

/// The list of links: what turns which knob, and how far. No more than `most` of them.
pub fn links(ui: &mut Ui, all: &mut Vec<Link>, most: usize, tip: &str, to: impl Fn(&mut Ui, usize, &mut String)) {
    let pick = |ui: &mut Ui, id: (&str, usize), s: &mut Source, none: &str| {
        let name = |s: Source| if s == Source::Always { none.to_string() } else { s.label().to_string() };
        ComboBox::from_id_salt(id).width(110.0).selected_text(name(*s)).show_ui(ui, |ui| {
            for x in Source::ALL {
                ui.selectable_value(s, *x, name(*x));
            }
        });
    };
    let mut first = String::new();
    to(ui, 0, &mut first);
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
                    to(ui, i, &mut l.to);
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
                all.push(Link { from: Source::Lfo1, by: Source::Always, to: first.clone(), amount: 0.2 });
            }
            ui.label(RichText::new(tip).size(11.0).color(DIM));
        });
    });
}

/// The step patterns and the arpeggiator. `ready` are the ready-made ones: name, what it is, and the steps.
pub fn pattern<'a>(ui: &mut Ui, at: Place, line: &mut LineSettings, patterns: &mut Vec<Riff>, ready: impl Fn() -> Vec<(&'a str, &'a str, &'a Riff)>) {
    let slot = (line.slot.round() as usize).clamp(1, PATTERNS) - 1;
    flow(ui, |ui| {
        section(ui, "What plays", |ui| {
            ui.vertical(|ui| {
                choose(ui, "mode", &mut line.mode, PlayMode::ALL, PlayMode::label);
                if line.mode == PlayMode::Arp {
                    choose(ui, "order", &mut line.order, ArpOrder::ALL, ArpOrder::label);
                }
            });
            choose(ui, "speed", &mut line.speed, Speed::ALL, Speed::label);
            let mut turn = |ui: &mut Ui, name: &str, label: &str, start: f32, f: fn(f32) -> String| {
                let full = format!("line.{name}");
                if let Some((v, r)) = line.knob(name) {
                    ui.add(Knob::new(v, r.lo..=r.hi, start, label).auto(Owner::Channel(at.ch), &at.name(&full)).fmt(f))
                } else {
                    ui.label("")
                }
            };
            turn(ui, "swing", "Swing", 0.0, pct);
            turn(ui, "own_tempo", "Own tempo", 0.0, |v| if v < 40.0 { "song's".into() } else { format!("{v:.1} BPM") });
            let r = turn(ui, "octaves", "Octaves", 1.0, whole);
            round(r, &mut line.octaves);
            ui.checkbox(&mut line.pick, "Keys pick patterns").on_hover_text("C3 plays pattern 1, the next key pattern 2, and so on, instead of moving the pattern to the key");
        });
        section(ui, "Pattern", |ui| {
            for i in 0..PATTERNS {
                let filled = patterns.get(i).is_some_and(|r| *r != Riff::default());
                let t = RichText::new((i + 1).to_string()).color(if slot == i { INK } else if filled { TEXT } else { DIM });
                let fill = if slot == i { ACCENT } else { RAISED };
                if ui.add(Button::new(t).fill(fill).min_size(vec2(20.0, 20.0))).clicked() {
                    line.slot = (i + 1) as f32;
                }
            }
            ui.menu_button("Ready-made", |ui| {
                ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for (name, about, riff) in ready() {
                        if ui.button(name).on_hover_text(about).clicked() {
                            *riff_mut(patterns, slot) = riff.clone();
                            if line.mode == PlayMode::Notes {
                                line.mode = PlayMode::Pattern;
                            }
                            ui.close();
                        }
                    }
                });
            });
            ui.menu_button("...", |ui| {
                let clip = Id::unique("riff clip");
                if ui.button("Clear").clicked() {
                    *riff_mut(patterns, slot) = Riff::default();
                }
                for (t, by) in [("Up an octave", 12), ("Down an octave", -12), ("Up a semitone", 1), ("Down a semitone", -1)] {
                    if ui.button(t).clicked() {
                        riff_mut(patterns, slot).shift(by);
                    }
                }
                if ui.button("Copy").clicked() {
                    let r = riff_mut(patterns, slot).clone();
                    ui.data_mut(|d| d.insert_temp(clip, r));
                }
                if let Some(r) = ui.data(|d| d.get_temp::<Riff>(clip))
                    && ui.button("Paste").clicked()
                {
                    *riff_mut(patterns, slot) = r;
                }
            });
        });
    });
    if line.mode == PlayMode::Notes {
        let t = "The notes you draw play as they are. Pick \"Step pattern\" to let each long note play this line of steps.";
        ui.add(Label::new(RichText::new(t).color(DIM)).wrap());
    }
    grid(ui, slot, patterns);
}

/// The pattern of a slot, made if it was not there.
fn riff_mut(patterns: &mut Vec<Riff>, slot: usize) -> &mut Riff {
    if patterns.len() <= slot {
        patterns.resize_with(slot + 1, Riff::default);
    }
    &mut patterns[slot]
}

/// The steps of the pattern, 16 in a row where there is room: drag the bar for the pitch, the thin line for the length, and
/// click the three boxes.
fn grid(ui: &mut Ui, slot: usize, patterns: &mut Vec<Riff>) {
    let mut riff = patterns.get(slot).cloned().unwrap_or_default();
    let old = riff.clone();
    let mut n = riff.steps.len();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Steps").color(DIM));
        if ui.add(DragValue::new(&mut n).range(1..=MAX_STEPS).speed(0.1)).changed() {
            riff.steps.resize(n.clamp(1, MAX_STEPS), Step::default());
        }
        ui.label(RichText::new("Drag up or down for the pitch. Double-click for a rest").size(11.0).color(DIM));
    });
    let across = if ui.available_width() < 420.0 { 8 } else { 16 };
    let wide = ((ui.available_width() - 62.0) / across as f32).clamp(20.0, 44.0);
    for (row, steps) in riff.steps.chunks_mut(across).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let (names, _) = ui.allocate_exact_size(vec2(54.0, 156.0), Sense::hover());
            for (y, t) in [(36.0, "Pitch"), (81.0, "Length"), (97.0, "Slide"), (113.0, "Accent"), (131.0, "Sweep"), (149.0, "Step")] {
                ui.painter().text(pos2(names.left(), names.top() + y), Align2::LEFT_CENTER, t, FontId::proportional(11.0), DIM);
            }
            for (i, s) in steps.iter_mut().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(wide - 2.0, 156.0), Sense::hover());
                let id = ui.scope_id().with(("step", row, i));
                let part = |top: f32, high: f32| Rect::from_min_size(r.min + vec2(0.0, top), vec2(r.width(), high));
                let (pitch, length) = (part(0.0, 72.0), part(75.0, 12.0));
                let c = ui.interact(pitch, id.with("p"), Sense::click_and_drag());
                if c.dragged()
                    && let Some(q) = c.interact_pointer_pos()
                {
                    let v = (pitch.center().y - q.y) / (pitch.height() / 2.0 - 4.0) * 12.0;
                    (s.pitch, s.rest) = ((v.round() as i32).clamp(-24, 24) as i8, false);
                }
                if c.double_clicked() {
                    s.rest = !s.rest;
                }
                let p = ui.painter();
                p.rect_filled(pitch, 0.0, if i % 4 == 0 { RAISED } else { EDGE });
                p.hline(pitch.x_range(), pitch.center().y, Stroke::new(1.0, LINE_BAR));
                if !s.rest {
                    let y = pitch.center().y - (s.pitch as f32 / 12.0).clamp(-1.0, 1.0) * (pitch.height() / 2.0 - 4.0);
                    let bar = Rect::from_center_size(pos2(r.center().x, y), vec2(r.width() - 4.0, 7.0));
                    p.rect_filled(bar, 1.0, ACCENT);
                    let above = s.pitch <= 0;
                    let ty = if above { y - 11.0 } else { y + 11.0 };
                    p.text(pos2(r.center().x, ty), Align2::CENTER_CENTER, format!("{:+}", s.pitch), FontId::proportional(10.0), DIM);
                }
                let tip = if s.rest { "A rest".to_string() } else { if s.bend != 0.0 { format!("{:+} semitones, bends by {:+.2}", s.pitch, s.bend) } else { format!("{:+} semitones", s.pitch) } };
                c.context_menu(|ui| {
                    ui.horizontal(|ui| {
                        ui.label("Semitones");
                        ui.add(DragValue::new(&mut s.pitch).range(-36..=36));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Length");
                        let mut v = s.length * 100.0;
                        if ui.add(DragValue::new(&mut v).range(5.0..=100.0).suffix("%")).changed() {
                            s.length = v / 100.0;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Bend by its end");
                        ui.add(DragValue::new(&mut s.bend).range(-12.0..=12.0).speed(0.05).max_decimals(2).suffix(" st"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Sweep, in steps");
                        ui.add(DragValue::new(&mut s.sweep).range(-16.0..=16.0).speed(0.05).max_decimals(2));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Loudness");
                        let mut v = s.loud * 100.0;
                        if ui.add(DragValue::new(&mut v).range(5.0..=100.0).suffix("%")).changed() {
                            s.loud = v / 100.0;
                        }
                    });
                    ui.checkbox(&mut s.rest, "Rest");
                });
                c.on_hover_text(tip);
                let c = ui.interact(length, id.with("l"), Sense::click_and_drag());
                if let Some(q) = c.interact_pointer_pos().filter(|_| c.dragged() || c.clicked()) {
                    s.length = ((q.x - length.left()) / length.width()).clamp(0.05, 1.0);
                }
                let p = ui.painter();
                p.rect_filled(length, 0.0, EDGE);
                if !s.rest {
                    let end = if s.slide { 1.0 } else { s.length };
                    p.rect_filled(Rect::from_min_size(length.min, vec2(length.width() * end, length.height())), 0.0, if s.slide { DIM } else { ACCENT });
                }
                c.on_hover_text(if s.slide { "Slides into the next step".to_string() } else { format!("Sounds for {} of the step", pct(s.length)) });
                for (top, on, name) in [(91.0, &mut s.slide, "Slide: flow into the next step"), (107.0, &mut s.accent, "Accent: louder and brighter")] {
                    let b = part(top, 12.0);
                    let c = ui.interact(b, id.with(name), Sense::click());
                    if c.clicked() {
                        *on = !*on;
                    }
                    ui.painter().rect_filled(b, 0.0, if *on { ACCENT } else { RAISED });
                    c.on_hover_text(name);
                }
                let area = part(123.0, 16.0);
                let c = ui.interact(area, id.with("s"), Sense::click_and_drag());
                if c.dragged() {
                    let v = s.sweep - c.drag_delta().y * 0.05;
                    s.sweep = v.clamp(-16.0, 16.0);
                }
                if c.drag_stopped() {
                    s.sweep = (s.sweep * 4.0).round() / 4.0;
                }
                if c.double_clicked() {
                    s.sweep = 0.0;
                }
                let p = ui.painter();
                p.rect_filled(area, 0.0, EDGE);
                if s.sweep != 0.0 && !s.rest {
                    let w = (s.sweep.abs() / 4.0).sqrt().clamp(0.25, 1.0) * (area.width() - 6.0);
                    let (low, high) = (area.bottom() - 3.0, area.top() + 3.0);
                    let (a, z) = if s.sweep > 0.0 { (low, high) } else { (high, low) };
                    p.line_segment([pos2(area.left() + 3.0, a), pos2(area.left() + 3.0 + w, z)], Stroke::new(2.0, ACCENT));
                }
                let way = if s.sweep == 0.0 { "No sweep".to_string() } else { format!("Sweeps {} over {} steps", if s.sweep > 0.0 { "up" } else { "down" }, (s.sweep.abs() * 100.0).round() / 100.0) };
                c.on_hover_text(format!("{way}. Drag up or down, double-click for none. The Sweep knobs on the Sound tab say how far"));
                let at = part(143.0, 12.0).center();
                ui.painter().text(at, Align2::CENTER_CENTER, (row * across + i + 1).to_string(), FontId::proportional(10.0), DIM);
            }
        });
    }
    if riff != old {
        *riff_mut(patterns, slot) = riff;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_movement_is_a_knob() {
        for (k, _) in MOVES {
            assert!(Links::default().moves(k), "{k}");
        }
    }
}
