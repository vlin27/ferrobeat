//! The frame that the screens of all large plugins share: the head with its ready-made sounds, the tabs, cards in
//! rows, one large colored picture, and the shapes of the controls.

use super::icons::icon;
use super::widgets::*;
pub use super::widgets::Form;
use super::*;
use crate::bass::Character;
use std::any::Any;

/// What tells one plugin from another at a glance: its name, its color and its mark, drawn on a square of 24.
#[derive(Clone, Copy)]
pub struct Face {
    pub name: &'static str,
    pub color: Color32,
    pub mark: &'static str,
}
pub const BASS: Face = Face { name: "Bass", color: Color32::from_rgb(228, 124, 106), mark: "M2 9c2.5-5 4.5-5 7 0s4.5 5 7 0 4-4 6-1M3 17h18" };
pub const SYNTH: Face = Face { name: "Synth", color: Color32::from_rgb(164, 145, 225), mark: "M2 12h3l3-8 4 16 4-12 2 4h4" };
pub const DRUMS: Face = Face { name: "Drums", color: Color32::from_rgb(230, 189, 85), mark: "M4 9c0-6 16-6 16 0s-16 6-16 0v7c0 6 16 6 16 0V9M4 3l7 5" };
pub const EQ: Face = Face { name: "EQ and filters", color: Color32::from_rgb(125, 170, 229), mark: "M2 17c4 0 4-10 8-10s4 6 7 6 3-4 5-4" };
pub const DISTORTION: Face = Face { name: "Distortion", color: Color32::from_rgb(219, 104, 116), mark: "M2 12h3l2-6h4l2 12h4l2-6h3" };
pub const ECHO: Face = Face { name: "Echo and room", color: Color32::from_rgb(103, 185, 179), mark: "M3 4v16M9 7v10M14 9v6M18 10.5v3M21.5 11.5v1" };
pub const MOVEMENT: Face = Face { name: "Movement", color: Color32::from_rgb(215, 137, 175), mark: "M2 12c3-9 5-9 8 0s5 9 8 0 2-6 4-6" };
pub const STEREO: Face = Face { name: "Stereo and volume", color: Color32::from_rgb(174, 178, 110), mark: "M4 5L12 19L20 5M8 5a8 8 0 0 1 8 0" };

pub const LOUDNESS: Face = Face { name: "Loudness", color: Color32::from_rgb(210, 194, 154), mark: "M3 20V10M8 20V4M13 20V8M18 20V8M2 4h20" };
pub const STRINGS: Face = Face { name: "Strings, guitar and keys", color: Color32::from_rgb(184, 146, 122), mark: "M5 3v18M10 3v18M14 3v18M19 3v18M3 8h18M3 16h18" };
pub const SAMPLER: Face = Face { name: "Sampler", color: Color32::from_rgb(147, 196, 214), mark: "M3 12h2M7 8v8M11 4v16M15 7v10M19 10v4M21 12h1" };
pub const VOICE: Face = Face { name: "Voice", color: Color32::from_rgb(201, 138, 208), mark: "M12 3a3 3 0 0 1 3 3v6a3 3 0 0 1-6 0V6a3 3 0 0 1 3-3M5 11a7 7 0 0 0 14 0M12 18v3" };

/// The look inside a plugin. Everything in it asks `tint` for its color.
pub fn dress(ui: &mut Ui, f: Face) {
    tint(ui, f.color);
    let s = ui.spacing_mut();
    s.item_spacing = vec2(8.0, 8.0);
    s.button_padding = vec2(10.0, 4.0);
    s.interact_size.y = 26.0;
    s.combo_width = 132.0;
    s.icon_width = 14.0;
}
pub fn color(ui: &Ui) -> Color32 {
    ui.visuals().hyperlink_color
}

const KIND: &str = "controls";
/// Draws every knob in `add` in this shape.
pub fn shaped<R>(ui: &mut Ui, form: Form, add: impl FnOnce(&mut Ui) -> R) -> R {
    let info = UiStackInfo::default().with_tag_value(KIND, form);
    ui.scope_builder(UiBuilder::new().ui_stack_info(info), add).inner
}
/// The shape that the knobs here have.
pub fn form(ui: &Ui) -> Form {
    ui.stack().iter().find_map(|s| s.tags().get_downcast::<Form>(KIND).copied()).unwrap_or(Form::Small)
}

/// Controls side by side, equally wide, in as many rows as they need.
pub fn cells(ui: &mut Ui, form: Form, n: usize, mut add: impl FnMut(&mut Ui, usize)) {
    if n == 0 {
        return;
    }
    let (least, gap) = match form {
        Form::Dial(s) => (if s < 50.0 { s + 16.0 } else { (s + 24.0).max(74.0) }, vec2(2.0, 10.0)),
        Form::Field => (74.0, vec2(16.0, 12.0)),
        Form::Fader(_) => (62.0, vec2(4.0, 10.0)),
        Form::Slide => (180.0, vec2(18.0, 12.0)),
        Form::Small => (58.0, vec2(1.0, 4.0)),
    };
    let room = ui.available_size_before_wrap().x.max(least);
    let most = (((room + gap.x) / (least + gap.x)) as usize).clamp(1, n);
    let per = n.div_ceil(n.div_ceil(most));
    let wide = (room - gap.x * (per - 1) as f32) / per as f32;
    let from = ui.cursor().min;
    let layout = Layout::top_down(if matches!(form, Form::Field | Form::Slide) { Align::Min } else { Align::Center });
    let (mut y, mut tall) = (from.y, 0f32);
    for i in 0..n {
        if i > 0 && i % per == 0 {
            (y, tall) = (y + tall + gap.y, 0.0);
        }
        let at = Rect::from_min_size(pos2(from.x + (i % per) as f32 * (wide + gap.x), y), vec2(wide, 10.0));
        let info = UiStackInfo::default().with_tag_value(KIND, form);
        let mut cell = ui.new_child(UiBuilder::new().max_rect(at).layout(layout).id_salt(("cell", i)).ui_stack_info(info));
        cell.spacing_mut().item_spacing.y = 2.0;
        cell.spacing_mut().combo_width = wide.min(170.0);
        add(&mut cell, i);
        tall = tall.max(cell.min_rect().height());
    }
    ui.allocate_rect(Rect::from_min_max(from, pos2(from.x + room, y + tall)), Sense::hover());
}

/// Menus and fields side by side. Each is at least as wide as `least` says, a line is filled by all that stand in it, and
/// what does not fit goes to the next line.
pub fn mix(ui: &mut Ui, least: &[f32], mut add: impl FnMut(&mut Ui, usize)) {
    let gap = vec2(14.0, 10.0);
    let room = ui.available_size_before_wrap().x.max(60.0);
    let from = ui.cursor().min;
    let (mut i, mut y) = (0, from.y);
    let fits = |i: usize| {
        let mut sum = -gap.x;
        least[i..].iter().take_while(|w| (sum += *w + gap.x, sum <= room).1).count().max(1)
    };
    let (mut lines, mut at) = (0, 0);
    while at < least.len() {
        (lines, at) = (lines + 1, at + fits(at));
    }
    while i < least.len() {
        // No line is left with a single straggler where it can be shared out.
        let n = fits(i).min((least.len() - i).div_ceil(lines.max(1)));
        lines = lines.saturating_sub(1);
        let bare = least[i..i + n].iter().sum::<f32>();
        let more = (room - gap.x * (n - 1) as f32) / bare;
        let (mut x, mut tall) = (from.x, 0f32);
        for (j, w) in least.iter().enumerate().skip(i).take(n) {
            let wide = w * more;
            let info = UiStackInfo::default().with_tag_value(KIND, Form::Field);
            let at = Rect::from_min_size(pos2(x, y), vec2(wide, 10.0));
            let mut cell = ui.new_child(UiBuilder::new().max_rect(at).layout(Layout::top_down(Align::Min)).id_salt(("mix", j)).ui_stack_info(info));
            cell.spacing_mut().item_spacing.y = 2.0;
            cell.spacing_mut().combo_width = wide.min(260.0);
            add(&mut cell, j);
            tall = tall.max(cell.min_rect().height());
            x += wide + gap.x;
        }
        (i, y) = (i + n, y + tall + gap.y);
    }
    ui.allocate_rect(Rect::from_min_max(from, pos2(from.x + room, (y - gap.y).max(from.y))), Sense::hover());
}

/// Cards in a row, as wide as their weights say and all equally tall. In a narrow window they stand below each other.
pub fn cards(ui: &mut Ui, weights: &[f32], add: impl FnMut(&mut Ui, usize)) {
    cards_in(ui, weights, 0.0, |_| PANEL, add);
}
/// Cards that are at least `high` and have a color each.
pub fn cards_in(ui: &mut Ui, weights: &[f32], high: f32, fill: impl Fn(usize) -> Color32, add: impl FnMut(&mut Ui, usize)) {
    lay_cards(ui, weights, high, &fill, &mut { add });
}
fn lay_cards(ui: &mut Ui, weights: &[f32], high: f32, fill: &dyn Fn(usize) -> Color32, add: &mut dyn FnMut(&mut Ui, usize)) {
    let room = ui.available_width();
    let gap = 8.0;
    if room < 700.0 && weights.len() > 1 {
        for i in 0..weights.len() {
            ui.push_id(i, |ui| lay_cards(ui, &[1.0], 0.0, &|_| fill(i), &mut |ui, _| add(ui, i)));
        }
        return;
    }
    let share = (room - gap * (weights.len() - 1) as f32) / weights.iter().sum::<f32>();
    let from = ui.cursor().min;
    let (mut x, mut tall, mut backs) = (from.x, high, vec![]);
    for (i, w) in weights.iter().enumerate() {
        let wide = w * share;
        backs.push((ui.painter().add(epaint::Shape::Noop), x, wide));
        let at = Rect::from_min_size(pos2(x + 12.0, from.y + 10.0), vec2(wide - 24.0, 10.0));
        let mut card = ui.new_child(UiBuilder::new().max_rect(at).layout(Layout::top_down(Align::Min)).id_salt(("card", i)));
        add(&mut card, i);
        tall = tall.max(card.min_rect().height() + 22.0);
        x += wide + gap;
    }
    for (n, (i, x, wide)) in backs.into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, from.y), vec2(wide, tall));
        ui.painter().set(i, epaint::RectShape::filled(r, ROUND, fill(n)));
    }
    ui.allocate_rect(Rect::from_min_size(from, vec2(room, tall)), Sense::hover());
}
pub fn title(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text).font(bold(13.0)))
}
/// A title with a switch in front. What is in the card is pale while it is off.
pub fn title_on(ui: &mut Ui, on: &mut bool, text: &str) -> Response {
    let r = mark_box(ui, on, text, true);
    if !*on {
        ui.set_opacity(0.45);
    }
    r
}
/// Things on one line, of which each keeps its size.
pub fn line(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
        add(ui);
    });
}
/// Something narrow at the left and the rest beside it.
pub fn beside(ui: &mut Ui, wide: f32, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let (from, room) = (ui.cursor().min, ui.available_width());
    let part = |ui: &mut Ui, x: f32, w: f32, n: u8, add: Box<dyn FnOnce(&mut Ui) + '_>| {
        let at = Rect::from_min_size(pos2(from.x + x, from.y), vec2(w, 10.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(at).layout(Layout::top_down(Align::Min)).id_salt(("beside", n)));
        add(&mut c);
        c.min_rect().height()
    };
    let a = part(ui, 0.0, wide, 0, Box::new(left));
    let b = part(ui, wide + 14.0, room - wide - 14.0, 1, Box::new(right));
    ui.allocate_rect(Rect::from_min_size(from, vec2(room, a.max(b))), Sense::hover());
}
/// A small name above a menu or another control.
pub fn named<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(name).size(12.0).color(DIM));
        add(ui)
    }).inner
}

fn mark_box(ui: &mut Ui, on: &mut bool, text: &str, heavy: bool) -> Response {
    let font = if heavy { bold(13.0) } else { FontId::proportional(13.0) };
    let words = ui.painter().layout_no_wrap(text.into(), font, TEXT);
    let extra = if text.is_empty() { 0.0 } else { words.size().x + 7.0 };
    let (r, mut c) = ui.allocate_exact_size(vec2(14.0 + extra, 20.0), Sense::click());
    if c.clicked() {
        *on = !*on;
        c.mark_changed();
    }
    c.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *on, text));
    let b = Rect::from_min_size(pos2(r.left(), r.center().y - 7.0), Vec2::splat(14.0));
    let p = ui.painter();
    p.rect(b, 4.0, EDGE, Stroke::new(1.0, if c.hovered() { TEXT } else { LINE_BAR }), StrokeKind::Inside);
    if *on {
        p.rect_filled(b.shrink(3.0), 2.0, color(ui));
    }
    p.galley(pos2(b.right() + 7.0, r.center().y - words.size().y / 2.0), words, TEXT);
    c
}
/// A box to tick.
pub fn check(ui: &mut Ui, on: &mut bool, text: &str) -> Response {
    mark_box(ui, on, text, false)
}
/// A switch that slides.
pub fn switch(ui: &mut Ui, r: Rect, id: Id, on: &mut bool, tip: &str) -> Response {
    let mut c = ui.interact(r, id, Sense::click());
    if c.clicked() {
        *on = !*on;
        c.mark_changed();
    }
    c.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *on, tip));
    let p = ui.painter();
    p.rect_filled(r, r.height() / 2.0, EDGE);
    let x = if *on { r.right() - r.height() / 2.0 } else { r.left() + r.height() / 2.0 };
    p.circle_filled(pos2(x, r.center().y), r.height() / 2.0 - 3.0, if *on { TEXT } else { LINE_BAR });
    c.on_hover_text(tip)
}

/// One of a few choices, all in sight.
pub fn segments<T: Copy + PartialEq>(ui: &mut Ui, now: Option<T>, all: &[T], name: fn(T) -> &'static str) -> Option<T> {
    let mut to = None;
    from_left(ui, |ui| {
        for (i, x) in all.iter().enumerate() {
            let on = now == Some(*x);
            let r = ends(i, all.len());
            let b = Button::new(RichText::new(name(*x)).color(if on { INK } else { TEXT })).min_size(vec2(0.0, 28.0)).corner_radius(r);
            if ui.add(if on { b.fill(ACCENT) } else { b }).clicked() {
                to = Some(*x);
            }
        }
    });
    to
}
/// Parts that touch, from left to right also where a line is filled from the right.
fn from_left(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let id = ui.next_auto_id().with("wide");
    let wide = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    let r = ui.allocate_ui_with_layout(vec2(wide, 28.0), Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        add(ui);
    }).response.rect.width();
    if (r - wide).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, r));
        ui.ctx().request_discard("size of a row");
    }
}
fn ends(i: usize, n: usize) -> CornerRadius {
    let (l, r) = (if i == 0 { 6 } else { 0 }, if i + 1 == n { 6 } else { 0 });
    CornerRadius { nw: l, sw: l, ne: r, se: r }
}

/// The tabs at the left, and what concerns the whole plugin at the right, or below where there is no room for both.
pub fn tabs<T: Copy + PartialEq>(ui: &mut Ui, now: &mut T, all: &[(T, &str, &str)], right: impl FnOnce(&mut Ui)) {
    let id = ui.scope_id().with("beside the tabs");
    let wide = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    let mut right = Some(right);
    let mut end = |ui: &mut Ui| {
        let r = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if let Some(f) = right.take() {
                f(ui);
            }
            ui.min_rect().width()
        }).inner;
        if (r - wide).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(id, r));
            ui.ctx().request_discard("size of a row");
        }
    };
    let mut below = false;
    ui.horizontal(|ui| {
        ui.set_min_height(32.0);
        ui.spacing_mut().item_spacing.x = 4.0;
        for (t, name, tip) in all {
            let on = *now == *t;
            let b = Button::new(RichText::new(*name).font(bold(13.0)).color(if on { TEXT } else { DIM })).min_size(vec2(0.0, 32.0)).corner_radius(6.0);
            if ui.add(b.fill(if on { RAISED } else { Color32::TRANSPARENT })).on_hover_text(*tip).clicked() {
                *now = *t;
            }
        }
        // Words that can be shortened never ask for more than there is.
        below = ui.available_width() < wide.min(560.0) && wide > 300.0;
        if !below {
            end(ui);
        }
    });
    if below {
        ui.horizontal(|ui| {
            ui.set_min_height(32.0);
            end(ui);
        });
    }
}
const CHARACTER: &str = "The kind of maths behind the sound. The knobs stay where they are and it stays about as loud.\nClean is exact, Warm is round like a valve amplifier, Vintage holds loud parts back and drifts like old machines, Aggressive is hard and bright";
/// The character of the whole plugin, for the right end of the tabs. Says which was picked.
pub fn characters(ui: &mut Ui, now: Option<Character>, what: &str) -> Option<Character> {
    let to = segments(ui, now, Character::ALL, Character::label);
    ui.label(RichText::new(what).color(DIM)).on_hover_text(CHARACTER);
    to
}

/// Which plugin stands in a window of its own.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Apart {
    Effect(usize, u32),
    /// The instrument that is chosen.
    Instrument,
}
fn apart_id() -> Id {
    Id::unique("apart")
}
pub fn apart(ctx: &Context) -> Option<Apart> {
    ctx.data(|d| d.get_temp::<Option<Apart>>(apart_id())).flatten()
}
pub fn set_apart(ctx: &Context, to: Option<Apart>) {
    ctx.data_mut(|d| d.insert_temp(apart_id(), to));
}
/// Another version of a plugin, and whether it is the first that waits here.
type Other = (bool, Arc<dyn Any + Send + Sync>);
/// Forgets the open plugin and the versions to compare, which belong to the song that was open.
pub fn forget(ctx: &Context) {
    set_apart(ctx, None);
    ctx.data_mut(|d| d.remove_by_type::<Other>());
}
/// Two versions to switch between, to hear which is better.
fn versions<T: Clone + Send + Sync + 'static>(ui: &mut Ui, id: Id, x: &mut T) {
    let id = id.with("ab");
    let kept = ui.data(|d| d.get_temp::<Other>(id)).and_then(|(s, o)| Some((s, o.downcast_ref::<T>()?.clone())));
    let (mut second, mut other) = kept.unwrap_or_else(|| (false, x.clone()));
    let mut touched = false;
    from_left(ui, |ui| {
        for (i, (is, name)) in [(false, "A"), (true, "B")].into_iter().enumerate() {
            let on = second == is;
            let b = Button::new(RichText::new(name).color(if on { INK } else { TEXT })).min_size(vec2(28.0, 28.0)).corner_radius(ends(i, 3));
            let b = ui.add(if on { b.fill(ACCENT) } else { b });
            if b.on_hover_text("Two versions to compare. Change one of them and switch between A and B").clicked() && !on {
                second = is;
                std::mem::swap(x, &mut other);
                touched = true;
            }
        }
        let b = ui.add(Button::new("Copy").min_size(vec2(0.0, 28.0)).corner_radius(ends(2, 3)));
        if b.on_hover_text("Makes the other version the same as this one").clicked() {
            other = x.clone();
            touched = true;
        }
    });
    if touched || ui.data(|d| d.get_temp::<Other>(id)).is_none() {
        ui.data_mut(|d| d.insert_temp::<Other>(id, (second, Arc::new(other))));
    }
}

/// A ready-made sound in the menu of the head.
pub struct Pick<'a> {
    pub name: &'a str,
    pub group: &'a str,
    pub about: &'a str,
}
/// The name of the plugin, its ready-made sounds, two versions and the way out. Gives the ready-made sound that was
/// picked. `now` is the one it came from, and `on` names the track. Inside another plugin it has no name of its own.
#[allow(clippy::too_many_arguments)]
pub fn head<T: Clone + Send + Sync + 'static>(ui: &mut Ui, f: Face, on: Option<&str>, id: Id, x: &mut T, all: &[Pick], now: Option<usize>, more: impl FnOnce(&mut Ui, &mut T)) -> Option<usize> {
    let mut to = None;
    ui.horizontal(|ui| {
        ui.set_min_height(if on.is_some() { 44.0 } else { 28.0 });
        if let Some(on) = on {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
            ui.painter().rect_filled(r, 6.0, f.color);
            icon(ui.painter(), r, f.mark, 24.0, 18.0, INK);
            ui.label(RichText::new(f.name).font(bold(16.0)));
            ui.add(Label::new(RichText::new(format!("on {on}")).color(DIM)).truncate());
        } else {
            title(ui, f.name);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if on.is_some() {
                let (r, c) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                ui.painter().rect_filled(r, 6.0, if c.hovered() { HOVER } else { RAISED });
                icon(ui.painter(), r, "M3 3l8 8M11 3l-8 8", 14.0, 14.0, TEXT);
                c.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Close"));
                if c.on_hover_text("Close").clicked() {
                    set_apart(ui.ctx(), None);
                }
            }
            versions(ui, id, x);
            from_left(ui, |ui| {
                let step = |by: isize| now.map_or(0, |i| (i as isize + by).rem_euclid(all.len().max(1) as isize) as usize);
                let side = |ui: &mut Ui, d: &'static str, i: usize, tip: &str| {
                    let c = ui.add(Button::new("").min_size(vec2(28.0, 28.0)).corner_radius(ends(i, 3)));
                    icon(ui.painter(), c.rect, d, 12.0, 12.0, TEXT);
                    c.on_hover_text(tip).clicked()
                };
                if side(ui, "M8 2L4 6l4 4", 0, "The ready-made sound before it") {
                    to = Some(step(-1));
                }
                let name = now.map_or("Your own sound", |i| all[i].name);
                let b = Button::new(RichText::new(name).font(bold(13.0))).min_size(vec2(170.0, 28.0)).corner_radius(0.0);
                let (r, _) = containers::menu::MenuButton::from_button(b).ui(ui, |ui| {
                    ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                        let mut last = "";
                        for (i, p) in all.iter().enumerate() {
                            if p.group != last {
                                last = p.group;
                                ui.label(RichText::new(last).size(12.0).color(DIM));
                            }
                            if ui.selectable_label(now == Some(i), p.name).on_hover_text(p.about).clicked() {
                                to = Some(i);
                                ui.close();
                            }
                        }
                    });
                    ui.separator();
                    more(ui, x);
                });
                r.on_hover_text("Ready-made sounds");
                if side(ui, "M4 2l4 4-4 4", 2, "The next ready-made sound") {
                    to = Some(step(1));
                }
            });
        });
    });
    to.filter(|i| *i < all.len())
}

/// Where the picture of a page ended, and how much came below it.
#[derive(Clone, Copy, Default)]
struct Below {
    view: f32,
    top: f32,
    picture: Option<f32>,
    below: f32,
}
fn below_id() -> Id {
    Id::unique("below the picture")
}
/// The room under the tabs. A picture in it takes what the rest leaves over. Inside another plugin, `inside`, the
/// page does not scroll by itself.
pub fn page(ui: &mut Ui, key: impl std::hash::Hash + Copy + std::fmt::Debug, inside: bool, add: impl FnOnce(&mut Ui)) {
    let id = ui.scope_id().with(("page", key));
    let before = ui.data(|d| d.get_temp::<Below>(below_id()));
    let below = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or_else(|| {
        ui.ctx().request_discard("size of a page");
        ui.data_mut(|d| d.insert_temp(id, 200.0f32));
        200.0
    });
    let view = if inside { 0.0 } else { ui.available_height() };
    let show = |ui: &mut Ui, add: Box<dyn FnOnce(&mut Ui) + '_>| {
        ui.data_mut(|d| d.insert_temp(below_id(), Below { view, top: ui.cursor().top(), picture: None, below }));
        ui.push_id(key, add);
        let b = ui.data(|d| d.get_temp::<Below>(below_id())).unwrap_or_default();
        {
            let now = b.picture.map_or(0.0, |p| ui.min_rect().bottom() - p);
            if (now - below).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(id, now));
                ui.ctx().request_repaint();
            }
        }
    };
    if inside {
        show(ui, Box::new(add));
    } else {
        ScrollArea::vertical().id_salt(("page", key)).auto_shrink([false, false]).show(ui, |ui| show(ui, Box::new(add)));
    }
    ui.data_mut(|d| match before {
        Some(b) => _ = d.insert_temp(below_id(), b),
        None => _ = d.remove_temp::<Below>(below_id()),
    });
}
/// How tall the picture can be.
pub fn tall(ui: &Ui, least: f32) -> f32 {
    let b = ui.data(|d| d.get_temp::<Below>(below_id())).unwrap_or_default();
    if b.view <= 0.0 {
        return least.max(220.0);
    }
    (b.view - (ui.cursor().top() - b.top) - b.below - 2.0).max(least)
}
/// Says that what comes from here on has a fixed size.
pub fn picture_ends(ui: &Ui, at: f32) {
    ui.data_mut(|d| {
        if let Some(mut b) = d.get_temp::<Below>(below_id()) {
            b.picture = Some(at);
            d.insert_temp(below_id(), b);
        }
    });
}
/// The large picture, in the color of the plugin. Draw on it in `INK` and ivory.
pub fn stage(ui: &mut Ui, wide: f32, high: f32, fill: Color32) -> (Rect, Response, Painter) {
    let (r, c) = ui.allocate_exact_size(vec2(wide, high), Sense::click_and_drag());
    ui.painter().rect_filled(r, ROUND, fill);
    let p = ui.painter_at(r);
    (r, c, p)
}
/// Places for several pictures side by side. A width of 0 takes what is left.
pub fn places(ui: &mut Ui, high: f32, widths: &[f32]) -> Vec<Rect> {
    let room = ui.available_width();
    let gap = 8.0;
    let left = room - widths.iter().sum::<f32>() - gap * (widths.len() - 1) as f32;
    let share = left / widths.iter().filter(|w| **w == 0.0).count().max(1) as f32;
    let (all, _) = ui.allocate_exact_size(vec2(room, high), Sense::hover());
    let mut x = all.left();
    widths.iter().map(|w| {
        let w = if *w == 0.0 { share.max(20.0) } else { *w };
        let r = Rect::from_min_size(pos2(x, all.top()), vec2(w, high));
        x += w + gap;
        r
    }).collect()
}
/// A picture at such a place.
pub fn plate(ui: &mut Ui, r: Rect, id: &str, fill: Color32) -> (Response, Painter) {
    ui.painter().rect_filled(r, ROUND, fill);
    (ui.interact(r, ui.scope_id().with(id), Sense::click_and_drag()), ui.painter_at(r))
}
/// A dark shade of the plugin's color, for what is switched on.
pub fn deep(ui: &Ui) -> Color32 {
    color(ui).lerp_to_gamma(BASE, 0.42)
}
/// Rounds off the corners again after something was drawn right up to them.
pub fn trim(p: &Painter, r: Rect) {
    corners(p, r, BASE);
}
/// Words on the picture.
pub fn note(p: &Painter, at: Pos2, align: Align2, text: impl ToString) -> Rect {
    p.text(at, align, text, bold(13.0), INK)
}
/// Words in an ivory label.
pub fn tag(p: &Painter, at: Pos2, align: Align2, text: impl ToString) {
    let g = p.layout_no_wrap(text.to_string(), bold(12.0), INK);
    let r = align.anchor_size(at, g.size() + vec2(14.0, 4.0));
    p.rect_filled(r, 4.0, TEXT);
    p.galley(r.min + vec2(7.0, 2.0), g, INK);
}
/// Fills from a line down to `foot`, column by column, which any shape allows.
pub fn fill_to(p: &Painter, line: &[Pos2], foot: impl Fn(usize) -> f32, c: Color32) {
    let mut m = Mesh::default();
    for (i, q) in line.iter().enumerate() {
        m.colored_vertex(*q, c);
        m.colored_vertex(pos2(q.x, foot(i)), c);
        if i > 0 {
            let k = i as u32 * 2;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(epaint::Shape::mesh(m));
}
/// A wave as it swings around `mid`: for each point across, how far up and how far down it reaches.
pub fn swing(p: &Painter, r: Rect, mid: f32, high: f32, wave: &[[f32; 2]], c: Color32) {
    let n = (wave.len().max(2) - 1) as f32;
    let x = |i: usize| r.left() + r.width() * i as f32 / n;
    let top: Vec<Pos2> = wave.iter().enumerate().map(|(i, v)| pos2(x(i), mid - (v[1] * high).max(0.4))).collect();
    fill_to(p, &top, |i| mid - (wave[i][0] * high).min(-0.4), c);
}
/// The lowest and highest point of each of `n` stretches of a sound.
pub fn reach(x: &[f32], n: usize) -> Vec<[f32; 2]> {
    (0..n).map(|i| {
        let (a, b) = (i * x.len() / n, ((i + 1) * x.len() / n).min(x.len()));
        x[a..b].iter().fold([0.0f32; 2], |m, v| [m[0].min(*v), m[1].max(*v)])
    }).collect()
}
/// Something worked out from settings, kept until they change.
pub fn kept<K: PartialEq + Clone + Send + Sync + 'static, V: Clone + Send + Sync + 'static>(ui: &Ui, id: Id, key: &K, make: impl FnOnce() -> V) -> Arc<V> {
    if let Some((k, v)) = ui.data(|d| d.get_temp::<(Arc<K>, Arc<V>)>(id))
        && *k == *key
    {
        return v;
    }
    let v = Arc::new(make());
    ui.data_mut(|d| d.insert_temp(id, (Arc::new(key.clone()), v.clone())));
    v
}
/// A card that is a button: a name, a line below it, and a small drawing.
pub fn tile(ui: &mut Ui, r: Rect, id: Id, on: bool) -> (Response, Color32) {
    let c = ui.interact(r, id, Sense::click());
    ui.painter().rect_filled(r, ROUND, if on { ACCENT } else if c.hovered() { BAR_FILL } else { PANEL });
    (c, if on { INK } else { TEXT })
}
/// Places in a row, all equally wide. Gives the rectangle of each.
pub fn slots(ui: &mut Ui, n: usize, per: usize, high: f32, gap: f32) -> Vec<Rect> {
    let room = ui.available_width();
    let wide = (room - gap * (per - 1) as f32) / per as f32;
    let rows = n.div_ceil(per);
    let (all, _) = ui.allocate_exact_size(vec2(room, rows as f32 * (high + gap) - gap), Sense::hover());
    (0..n).map(|i| Rect::from_min_size(all.min + vec2((i % per) as f32 * (wide + gap), (i / per) as f32 * (high + gap)), vec2(wide, high))).collect()
}

/// The size of a new window for a plugin, and the frame of it.
pub fn window(ctx: &Context, id: Id, add: impl FnOnce(&mut Ui)) {
    let room = ctx.content_rect().size() - vec2(24.0, 24.0);
    let size = vec2(room.x.min(1280.0), room.y.min(820.0));
    let frame = Frame::new().fill(BASE).corner_radius(10.0).inner_margin(Margin { left: 10, right: 10, top: 2, bottom: 10 });
    let frame = frame.stroke(Stroke::new(1.0, LINE_BAR)).shadow(epaint::Shadow { offset: [0, 12], blur: 32, spread: 0, color: Color32::from_black_alpha(140) });
    Window::new("plugin").id(id).title_bar(false).frame(frame).default_size(size).default_pos(((ctx.content_rect().size() - size) / 2.0).to_pos2()).min_size(vec2(room.x.min(860.0), room.y.min(460.0))).max_size(room).show(ctx, |ui| {
        // What is in it never pushes the window wider.
        let (r, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        add(&mut ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::top_down(Align::Min))));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swing_reaches_as_far_as_the_sound() {
        let x: Vec<f32> = (0..1000).map(|i| (i as f32 * 0.1).sin()).collect();
        let all = reach(&x, 10);
        assert_eq!(all.len(), 10);
        assert!(all.iter().all(|v| v[0] < -0.99 && v[1] > 0.99));
        assert!(reach(&[], 4).iter().all(|v| *v == [0.0; 2]));
    }
}
