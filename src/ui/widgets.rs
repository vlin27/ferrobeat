use crate::auto::{Owner, Target};
pub use crate::notes::{key_name, note_name};
use crate::motion::Source;
use crate::moves::From;
use crate::sounds::Settings;
use eframe::egui::{self, *};
use std::sync::Arc;

// Plum charcoal, with ivory for whatever is on, and solid track colors. FL Studio's look is off limits here:
// no orange highlight, no green lights or meters, no blue-grey surfaces and no Ubuntu type.
/// What shows between the panels.
pub const BASE: Color32 = Color32::from_rgb(27, 24, 29);
/// Wells: pictures, meters and the slots of sliders.
pub const EDGE: Color32 = Color32::from_rgb(23, 20, 24);
/// Grids, lists and fields inside a panel.
pub const BG: Color32 = Color32::from_rgb(35, 31, 36);
pub const PANEL: Color32 = Color32::from_rgb(43, 39, 45);
/// The bar at the top of a panel.
pub const BAR_FILL: Color32 = Color32::from_rgb(53, 48, 56);
pub const RAISED: Color32 = Color32::from_rgb(62, 56, 65);
pub const HOVER: Color32 = Color32::from_rgb(78, 71, 81);
/// The caps of knobs.
pub const CAP: Color32 = Color32::from_rgb(87, 80, 91);
pub const LINE: Color32 = Color32::from_rgb(43, 38, 44);
pub const LINE_BEAT: Color32 = Color32::from_rgb(53, 47, 55);
pub const LINE_BAR: Color32 = Color32::from_rgb(96, 87, 99);
pub const TEXT: Color32 = Color32::from_rgb(243, 237, 228);
pub const DIM: Color32 = Color32::from_rgb(184, 176, 186);
/// Whatever is switched on or picked. Text on it is `INK`.
pub const ACCENT: Color32 = TEXT;
pub const INK: Color32 = Color32::from_rgb(27, 24, 29);
pub const RED: Color32 = Color32::from_rgb(236, 98, 90);
/// Automation curves.
pub const CURVE: Color32 = Color32::from_rgb(125, 170, 229);

/// How round a panel is, and how far apart panels are.
pub const ROUND: f32 = 8.0;
pub const GAP: i8 = 6;

/// Draws a panel with round corners and what is in it.
pub fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let r = ui.max_rect();
    ui.painter().rect_filled(r, ROUND, PANEL);
    ui.set_clip_rect(ui.clip_rect().intersect(r));
    add(ui);
    // What is inside has square corners of its own, so cover those.
    corners(&ui.painter_at(r), r, BASE);
}
/// Covers the corners of `r` so that it looks round.
pub fn corners(p: &Painter, r: Rect, around: Color32) {
    for (corner, turn) in [(r.left_top(), 2.0), (r.right_top(), 3.0), (r.right_bottom(), 0.0), (r.left_bottom(), 1.0)] {
        let quarter = std::f32::consts::FRAC_PI_2;
        let mid = corner - Vec2::angled((turn + 0.5) * quarter) * ROUND * std::f32::consts::SQRT_2;
        let arc: Vec<Pos2> = (0..=8).map(|i| mid + Vec2::angled((turn + i as f32 / 8.0) * quarter) * ROUND).collect();
        // Without soft edges, which would spread along the sides.
        let mut m = Mesh::default();
        m.colored_vertex(corner, around);
        arc.iter().for_each(|q| m.colored_vertex(*q, around));
        (1..=8).for_each(|i| m.add_triangle(0, i, i + 1));
        p.add(Shape::mesh(m));
        p.add(Shape::line(arc, Stroke::new(1.0, around)));
    }
}
/// Buttons that belong together, in one well.
pub fn set(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::new().fill(EDGE).corner_radius(6.0).inner_margin(1.0).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        add(ui);
    });
}
/// Colors the knobs that follow, such as with the color of their track.
pub fn tint(ui: &mut Ui, c: Color32) {
    ui.visuals_mut().hyperlink_color = c;
}

pub fn col(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// The heavier weight, for names and titles.
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn theme(ctx: &Context) {
    let mut f = FontDefinitions::empty();
    for (name, data, family) in [
        ("sans", &include_bytes!("../../assets/fonts/HankenGrotesk-Regular.ttf")[..], FontFamily::Proportional),
        ("semi", &include_bytes!("../../assets/fonts/HankenGrotesk-SemiBold.ttf")[..], FontFamily::Name("bold".into())),
    ] {
        f.font_data.insert(name.into(), Arc::new(FontData::from_static(data)));
        f.families.insert(family, vec![name.into()]);
    }
    // Its figures are all equally wide, so it also serves where they must not jump about.
    f.families.insert(FontFamily::Monospace, vec!["sans".into()]);
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        *v = Visuals::dark();
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.extreme_bg_color = BG;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = Color32::from_rgb(103, 93, 107);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, EDGE);
        v.widgets.inactive.weak_bg_fill = RAISED;
        v.widgets.inactive.bg_fill = RAISED;
        v.widgets.hovered.weak_bg_fill = HOVER;
        v.widgets.hovered.bg_fill = HOVER;
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.active.weak_bg_fill = LINE_BAR;
        v.widgets.active.bg_fill = LINE_BAR;
        v.widgets.active.bg_stroke = Stroke::NONE;
        v.widgets.open.weak_bg_fill = HOVER;
        v.window_stroke = Stroke::new(1.0, EDGE);
        v.window_corner_radius = CornerRadius::same(ROUND as u8);
        v.menu_corner_radius = CornerRadius::same(ROUND as u8);
        let w = &mut v.widgets;
        for w in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            w.corner_radius = CornerRadius::same(4);
            w.expansion = 0.0;
        }
        s.spacing.item_spacing = vec2(6.0, 5.0);
        s.spacing.combo_width = 78.0;
        s.interaction.selectable_labels = false;
    });
}

/// The shape of a control. All of them turn the same way and offer the same menu.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form {
    /// A small knob with its name below, for panels with little room.
    Small,
    /// A knob this wide, with its name above and its value below.
    Dial(f32),
    /// Name, value and a thin bar.
    Field,
    /// An upright fader this tall.
    Fader(f32),
    /// A wide bar lying down.
    Slide,
}

/// A rotary control. Drag up or down to turn, hold Shift for fine moves, double-click to reset. A click
/// on its name, or a right-click, takes a typed value.
pub struct Knob<'a> {
    pub value: &'a mut f32,
    pub range: std::ops::RangeInclusive<f32>,
    pub default: f32,
    pub label: &'a str,
    pub size: f32,
    pub log: bool,
    pub fmt: fn(f32) -> String,
    auto: Option<(Owner, &'a str)>,
    /// Offers what can turn this knob by itself, and says whether something does.
    links: Option<bool>,
    /// The links are those of an effect, which has other sources than an instrument.
    effect: bool,
    /// Fills from the lowest value although there is a zero in the middle, for volumes.
    from_least: bool,
}

impl<'a> Knob<'a> {
    pub fn new(value: &'a mut f32, range: std::ops::RangeInclusive<f32>, default: f32, label: &'a str) -> Self {
        let from_least = *range.start() <= -30.0 && *range.start() < -*range.end();
        Self { value, range, default, label, size: 30.0, log: false, fmt: |v| format!("{v:.2}"), auto: None, links: None, effect: false, from_least }
    }
    pub fn size(mut self, s: f32) -> Self {
        self.size = s;
        self
    }
    /// Lets the knob be linked to an envelope, a wobble and so on.
    pub fn links(mut self, linked: bool) -> Self {
        self.links = Some(linked);
        self
    }
    /// The same for a knob of a large effect.
    pub fn ties(mut self, linked: bool) -> Self {
        (self.links, self.effect) = (Some(linked), true);
        self
    }
    /// Lets the knob be automated.
    pub fn auto(mut self, owner: Owner, setting: &'a str) -> Self {
        self.auto = Some((owner, setting));
        self
    }
    pub fn log(mut self) -> Self {
        self.log = true;
        self
    }
    pub fn fmt(mut self, f: fn(f32) -> String) -> Self {
        self.fmt = f;
        self
    }
}

/// A knob for a setting of an instrument or effect, with the range and default from its list.
pub fn dial<S: Settings>(
    ui: &mut Ui,
    owner: Owner,
    s: &mut S,
    name: &str,
    label: &str,
    fmt: fn(f32) -> String,
) -> Response {
    sized_dial(ui, owner, s, name, label, fmt, 30.0)
}
/// The same, larger, for the knobs that matter most.
pub fn big_dial<S: Settings>(
    ui: &mut Ui,
    owner: Owner,
    s: &mut S,
    name: &str,
    label: &str,
    fmt: fn(f32) -> String,
) -> Response {
    sized_dial(ui, owner, s, name, label, fmt, 36.0)
}
fn sized_dial<S: Settings>(
    ui: &mut Ui,
    owner: Owner,
    s: &mut S,
    name: &str,
    label: &str,
    fmt: fn(f32) -> String,
    size: f32,
) -> Response {
    let start = S::default().knob(name).map_or(0.0, |k| *k.0);
    let Some((v, r)) = s.knob(name) else { return ui.label(name) };
    let k = Knob::new(v, r.lo..=r.hi, start, label).auto(owner, name).fmt(fmt).size(size);
    ui.add(if r.log { k.log() } else { k })
}
/// A titled group of knobs that stays together when the row wraps.
pub fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    // Moves to the next row when it did not fit in this much room the last time.
    let id = ui.scope_id().with(title);
    let last = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or_else(|| {
        // Assume a wide one, because one that sticks out would push the whole panel wider for good.
        ui.ctx().request_discard("size of a section");
        350.0
    });
    if ui.available_size_before_wrap().x < last && ui.cursor().left() > ui.max_rect().left() + 1.0 {
        ui.end_row();
    }
    let r = Frame::new().fill(BG).corner_radius(6.0).inner_margin(5.0).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).size(11.0).color(DIM));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                add(ui);
            });
        });
    });
    ui.data_mut(|d| d.insert_temp(id, r.response.rect.width()));
}
/// A drop-down for one of a few named choices.
pub fn choose<T: Copy + PartialEq>(ui: &mut Ui, id: &str, v: &mut T, all: &[T], name: fn(T) -> &'static str) {
    ComboBox::from_id_salt(id).selected_text(name(*v)).truncate().show_ui(ui, |ui| {
        for x in all {
            ui.selectable_value(v, *x, name(*x));
        }
    });
}

impl Widget for Knob<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        // Tiny ones stay as they are wherever they stand.
        let form = if self.size < 28.0 { Form::Small } else { super::face::form(ui) };
        let named = self.size >= 28.0;
        let room = ui.available_width();
        let size = match form {
            Form::Small => vec2(if named { self.size + 28.0 } else { self.size }, self.size + if named { 14.0 } else { 0.0 }),
            Form::Dial(s) => vec2((s + 24.0).max(72.0), s + 38.0),
            Form::Field => vec2(room.clamp(60.0, 400.0), 43.0),
            Form::Fader(h) => vec2(62.0, h + 40.0),
            Form::Slide => vec2(room.max(80.0), 49.0),
        };
        let (rect, mut r) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let (lo, hi) = (*self.range.start(), *self.range.end());
        let edit = r.id.with("typed");
        let to_t = |v: f32| if self.log { (v / lo).ln() / (hi / lo).ln() } else { (v - lo) / (hi - lo) };
        let mut t = to_t(*self.value).clamp(0.0, 1.0);
        if r.dragged() {
            let d = r.drag_delta();
            let k = if ui.input(|i| i.modifiers.shift) { 0.001 } else { 0.006 };
            let k = match form {
                // These follow the mouse exactly.
                Form::Slide if k > 0.002 => 1.0 / rect.width(),
                Form::Fader(h) if k > 0.002 => 1.0 / h,
                _ => k,
            };
            t = (t + (d.x - d.y) * k).clamp(0.0, 1.0);
            *self.value = if self.log { lo * (hi / lo).powf(t) } else { lo + (hi - lo) * t };
            r.mark_changed();
        }
        if r.double_clicked() {
            *self.value = self.default;
            r.mark_changed();
        }
        // Where its value stands, which a click opens for typing.
        let name_box = match form {
            Form::Small => Rect::from_min_max(pos2(rect.left(), rect.bottom() - 14.0), rect.max),
            Form::Dial(_) => Rect::from_min_max(pos2(rect.left(), rect.bottom() - 18.0), rect.max),
            Form::Field => Rect::from_min_size(rect.min + vec2(0.0, 15.0), vec2(rect.width().min(90.0), 20.0)),
            Form::Fader(_) => Rect::from_min_size(rect.min, vec2(rect.width(), 17.0)),
            Form::Slide => Rect::from_min_max(pos2(rect.right() - 90.0f32.min(rect.width() / 2.0), rect.top()), pos2(rect.right(), rect.top() + 19.0)),
        };
        if named && r.clicked() && r.interact_pointer_pos().is_some_and(|p| name_box.contains(p)) {
            start_typing(ui.ctx(), edit, (self.fmt)(*self.value));
        }
        // While a curve holds the knob, show where the curve has it.
        let curve = self.auto.and_then(|(o, n)| news(ui.ctx()).iter().find(|(t, _)| o.owns(t, n)).map(|x| x.1));
        let mut shown = *self.value;
        if let Some(Some(h)) = curve {
            t = h;
            shown = if self.log { lo * (hi / lo).powf(t) } else { lo + (hi - lo) * t };
        }
        let p = ui.painter().clone();
        let tint = ui.visuals().hyperlink_color;
        let origin = if lo < 0.0 && hi > 0.0 && !self.from_least { to_t(0.0) } else { 0.0 };
        let (from, to) = (origin.min(t), origin.max(t));
        let busy = r.hovered() || r.dragged();
        match form {
            Form::Small | Form::Dial(_) => {
                let (wide, top) = if let Form::Dial(s) = form { (s, 18.0) } else { (self.size, 0.0) };
                let c = pos2(rect.center().x, rect.top() + top + wide / 2.0);
                let w = if top > 0.0 { wide * 0.105 } else { (wide / 11.0).max(2.0) };
                let rad = if top > 0.0 { wide / 2.0 - w / 2.0 } else { wide / 2.0 - 2.0 };
                let arc = |a: f32, b: f32| -> Vec<Pos2> {
                    (0..=32)
                        .map(|i| {
                            let an = (0.75 + 1.5 * (a + (b - a) * i as f32 / 32.0)) * std::f32::consts::PI;
                            c + Vec2::angled(an) * rad
                        })
                        .collect()
                };
                let an = (0.75 + 1.5 * t) * std::f32::consts::PI;
                p.add(Shape::line(arc(0.0, 1.0), Stroke::new(w, EDGE)));
                p.add(Shape::line(arc(from, to), Stroke::new(w, tint)));
                let cap = if top > 0.0 { wide * 0.292 } else { rad - w };
                p.circle_filled(c, cap, if busy { LINE_BAR } else { CAP });
                let (a, b) = if top > 0.0 { (cap * 0.45, cap) } else { (rad * 0.25, cap) };
                p.line_segment([c + Vec2::angled(an) * a, c + Vec2::angled(an) * b], Stroke::new(if top > 0.0 { (wide / 14.0).max(3.0) } else { 1.5 }, TEXT));
            }
            Form::Field => {
                let bar = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 5.0), pos2(rect.right(), rect.bottom() - 1.0));
                let x = |t: f32| bar.left() + t * bar.width();
                p.rect_filled(bar, 2.0, EDGE);
                p.rect_filled(Rect::from_x_y_ranges(x(from)..=x(to).max(x(from) + 2.0).min(bar.right()), bar.y_range()), 2.0, if busy { TEXT } else { tint });
            }
            Form::Fader(h) => {
                let slot = Rect::from_min_size(pos2(rect.center().x - 11.0, rect.top() + 20.0), vec2(22.0, h));
                let y = |t: f32| slot.bottom() - t * h;
                p.rect_filled(slot, 5.0, EDGE);
                p.rect_filled(Rect::from_x_y_ranges(slot.x_range(), y(to)..=y(from)), 5.0, tint);
                let at = y(t).clamp(slot.top() + 2.5, slot.bottom() - 2.5);
                p.rect_filled(Rect::from_x_y_ranges(slot.x_range(), at - 2.5..=at + 2.5), 1.0, TEXT);
            }
            Form::Slide => {
                let slot = Rect::from_min_max(pos2(rect.left(), rect.top() + 22.0), pos2(rect.right(), rect.top() + 47.0));
                let x = |t: f32| slot.left() + t * slot.width();
                p.rect_filled(slot, 6.0, EDGE);
                p.rect_filled(Rect::from_x_y_ranges(x(from)..=x(to), slot.y_range()), 6.0, tint);
                let at = x(t).clamp(slot.left() + 3.0, slot.right() - 3.0);
                p.rect_filled(Rect::from_x_y_ranges(at - 3.0..=at + 3.0, slot.y_range()), 1.0, TEXT);
            }
        }
        if curve.is_some() {
            p.circle_filled(rect.left_top() + vec2(3.0, 3.0), 2.5, CURVE);
        }
        if self.links == Some(true) {
            p.circle_stroke(rect.right_top() + vec2(-3.0, 3.0), 2.5, Stroke::new(1.5, TEXT));
        }
        let text = (self.fmt)(shown);
        let typing = ui.data(|d| d.get_temp::<Typing>(edit)).flatten().is_some();
        if typing {
            let field = Rect::from_min_max(name_box.min - vec2(0.0, if form == Form::Small { 3.0 } else { 0.0 }), name_box.max + vec2(0.0, 2.0));
            if let Some(v) = typed(ui, field, edit, *self.value, lo, hi, self.fmt) {
                *self.value = v;
                r.mark_changed();
            }
        }
        let write = |at: Pos2, align: Align2, s: &str, font: FontId, c: Color32| {
            let mut job = text::LayoutJob::single_section(s.into(), TextFormat::simple(font, c));
            job.wrap = text::TextWrapping::truncate_at_width(rect.width() + if form == Form::Field { 14.0 } else { 0.0 });
            let g = p.layout_job(job);
            p.galley(align.anchor_size(at, g.size()).min, g, c);
        };
        let (name, small) = (self.label, FontId::proportional(12.0));
        match form {
            Form::Small => {
                if named && !typing {
                    p.text(rect.center_bottom(), Align2::CENTER_BOTTOM, if busy { &text } else { name }, FontId::proportional(11.0), DIM);
                }
            }
            Form::Dial(s) => {
                write(rect.center_top(), Align2::CENTER_TOP, name, small.clone(), DIM);
                if !typing {
                    write(rect.center_bottom(), Align2::CENTER_BOTTOM, &text, if s >= 60.0 { bold(14.0) } else { small }, TEXT);
                }
            }
            Form::Field => {
                write(rect.min, Align2::LEFT_TOP, name, small, DIM);
                if !typing {
                    write(rect.min + vec2(0.0, 15.0), Align2::LEFT_TOP, &text, bold(15.0), TEXT);
                }
            }
            Form::Fader(_) => {
                write(rect.center_bottom(), Align2::CENTER_BOTTOM, name, small.clone(), DIM);
                if !typing {
                    write(rect.center_top(), Align2::CENTER_TOP, &text, small, TEXT);
                }
            }
            Form::Slide => {
                p.text(rect.min, Align2::LEFT_TOP, name, bold(13.0), TEXT);
                if !typing {
                    p.text(rect.right_top(), Align2::RIGHT_TOP, &text, bold(13.0), TEXT);
                }
            }
        }
        let mut tip = format!("{}: {text}\nDrag to change, Shift for fine, double-click to reset, click the {} to type one", self.label, if form == Form::Small { "name" } else { "value" });
        if let Some((o, n)) = self.auto {
            let (linkable, effect) = (self.links.is_some(), self.effect);
            r.context_menu(|ui| {
                if ui.button("Type a value").clicked() {
                    start_typing(ui.ctx(), edit, (self.fmt)(*self.value));
                }
                if linkable {
                    ui.menu_button("Let something turn it", |ui| {
                        if effect { tie_menu(ui, o, n) } else { link_menu(ui, n) }
                    });
                }
                if ui.button("Automate").clicked() {
                    ui.ctx().data_mut(|d| d.insert_temp::<Request>(Id::NULL, Some((o.target(n), None))));
                }
                midi_item(ui, "", o.target(n));
            });
            if self.links == Some(true) {
                tip += "\nThe ring means a link turns it, see Movement";
            }
            tip +=
                if curve.is_some() { "\nThe blue dot means a curve controls it" } else { "\nRight-click to automate it or link a MIDI knob" };
            if let Some((_, knob)) = midi_news(ui.ctx()).iter().find(|(t, _)| o.owns(t, n)) {
                tip += &format!("\nMIDI {knob} turns it");
            }
        }
        r.on_hover_text(tip)
    }
}

/// What was typed so far, and for how many frames the field has been there.
type Typing = Option<(String, u32)>;
fn start_typing(ctx: &Context, id: Id, text: String) {
    ctx.data_mut(|d| d.insert_temp::<Typing>(id, Some((text, 0))));
}
/// The field to type a value into. Gives the value once it is entered.
fn typed(ui: &mut Ui, at: Rect, id: Id, now: f32, lo: f32, hi: f32, fmt: fn(f32) -> String) -> Option<f32> {
    let (mut text, frames) = ui.data(|d| d.get_temp::<Typing>(id)).flatten()?;
    let field = id.with("field");
    let edit = TextEdit::singleline(&mut text).id(field).font(FontId::proportional(11.0)).margin(Margin::symmetric(2, 1));
    let e = ui.put(at, edit.align(Align2::CENTER_CENTER));
    // The click that opened it would take the focus away again at once.
    let new = frames < 3;
    if new {
        e.request_focus();
        ui.ctx().request_repaint();
        // So that typing replaces what is there.
        let mut s = TextEdit::load_state(ui.ctx(), field).unwrap_or_default();
        s.cursor.set_char_range(Some(text::CCursorRange::two(text::CCursor::new(0), text::CCursor::new(text.chars().count()))));
        s.store(ui.ctx(), field);
    }
    let done = !new && !e.has_focus();
    let cancel = ui.input(|i| i.key_pressed(Key::Escape));
    ui.data_mut(|d| d.insert_temp::<Typing>(id, (!done).then(|| (text.clone(), frames + 1))));
    (done && !cancel).then(|| read_value(&text, now, fmt)).flatten().map(|v| v.clamp(lo, hi))
}
/// Reads a value as someone would write it: `1.2k`, `440 Hz`, `35 ms`, `-6 dB`, `50%`. Without a unit it is
/// in the one the knob shows.
pub fn read_value(text: &str, now: f32, fmt: fn(f32) -> String) -> Option<f32> {
    let t = text.trim().to_lowercase().replace(',', ".");
    let t = t.trim_start_matches(['x', '+']);
    if t.starts_with("-inf") {
        return Some(f32::MIN);
    }
    if t.starts_with("cent") && !t.contains(|c: char| c.is_ascii_digit()) {
        return Some(0.0);
    }
    let end = t.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(t.len());
    let v: f32 = t[..end].parse().ok()?;
    let unit = t[end..].trim();
    let shown = fmt(now).to_lowercase();
    let unit = if unit.is_empty() { shown.trim_start_matches(|c: char| !c.is_alphabetic() && c != '%').trim_start_matches('x') } else { unit };
    let v = match unit {
        u if u.starts_with('%') || u == "l" || u == "r" => v / if u.ends_with('l') { -100.0 } else { 100.0 },
        "ms" => v / 1000.0,
        "k" | "khz" => v * 1000.0,
        // A fader shows dB but is not in dB.
        "db" if fmt(1.0) == "+0.0 dB" => 10f32.powf(v / 40.0),
        _ => v,
    };
    v.is_finite().then_some(v)
}
type LinkRequest = Option<(String, Source)>;
fn link_menu(ui: &mut Ui, to: &str) {
    ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for s in Source::ALL.iter().filter(|s| **s != Source::Always) {
            if ui.button(s.label()).clicked() {
                ui.ctx().data_mut(|d| d.insert_temp::<LinkRequest>(Id::unique("link"), Some((to.into(), *s))));
                ui.close();
            }
        }
    });
}
pub fn take_link(ctx: &Context) -> LinkRequest {
    ctx.data_mut(|d| d.remove_temp::<LinkRequest>(Id::unique("link"))).flatten()
}

type TieRequest = Option<(Owner, String, From)>;
fn tie_menu(ui: &mut Ui, owner: Owner, to: &str) {
    ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for s in From::ALL.iter().filter(|s| **s != From::Always) {
            if ui.button(s.label()).clicked() {
                ui.ctx().data_mut(|d| d.insert_temp::<TieRequest>(Id::unique("tie"), Some((owner, to.into(), *s))));
                ui.close();
            }
        }
    });
}
/// The knob of this effect that something is to turn from now on.
pub fn take_tie(ctx: &Context, owner: Owner) -> Option<(String, From)> {
    let id = Id::unique("tie");
    let mine = ctx.data(|d| d.get_temp::<TieRequest>(id)).flatten().filter(|t| t.0 == owner)?;
    ctx.data_mut(|d| d.remove_temp::<TieRequest>(id));
    Some((mine.1, mine.2))
}

type News = Arc<Vec<(Target, Option<f32>)>>;

/// Which settings are automated, and how high each curve is while it plays.
pub fn tell_knobs(ctx: &Context, now: Vec<(Target, Option<f32>)>) {
    ctx.data_mut(|d| d.insert_temp::<News>(Id::NULL, Arc::new(now)));
}
fn news(ctx: &Context) -> News {
    ctx.data(|d| d.get_temp(Id::NULL)).unwrap_or_default()
}
type Request = Option<(Target, Option<f32>)>;
/// The right-click menu of anything that can be automated. `what` gives the target and, if known, its height.
pub fn automate_menu(r: &Response, what: impl Fn() -> (Target, Option<f32>)) {
    r.context_menu(|ui| {
        if ui.button("Automate").clicked() {
            ui.ctx().data_mut(|d| d.insert_temp::<Request>(Id::NULL, Some(what())));
        }
        midi_item(ui, "", what().0);
    });
}

/// What a menu asks about the knobs of MIDI controllers.
#[derive(Clone)]
pub enum MidiRequest {
    Link(Target),
    Unlink(Target),
}
type MidiNews = Arc<Vec<(Target, String)>>;
/// Which settings a MIDI knob turns, and the name of the knob.
pub fn tell_midi(ctx: &Context, now: Vec<(Target, String)>) {
    ctx.data_mut(|d| d.insert_temp::<MidiNews>(Id::unique("midi"), Arc::new(now)));
}
fn midi_news(ctx: &Context) -> MidiNews {
    ctx.data(|d| d.get_temp(Id::unique("midi"))).unwrap_or_default()
}
pub fn take_midi(ctx: &Context) -> Option<MidiRequest> {
    ctx.data_mut(|d| d.remove_temp::<Option<MidiRequest>>(Id::unique("midi"))).flatten()
}
/// The lines of a right-click menu that link a setting to a MIDI knob. `way` tells two settings in one menu apart.
pub fn midi_item(ui: &mut Ui, way: &str, t: Target) {
    let ask = |ctx: &Context, r| ctx.data_mut(|d| d.insert_temp::<Option<MidiRequest>>(Id::unique("midi"), Some(r)));
    let all = midi_news(ui.ctx());
    let knob = all.iter().find(|x| x.0 == t).map(|x| &x.1);
    if ui.button(format!("Link {way}to {} MIDI knob", if knob.is_some() { "another" } else { "a" })).clicked() {
        ask(ui.ctx(), MidiRequest::Link(t.clone()));
    }
    if let Some(k) = knob
        && ui.button(format!("Unlink {way}from MIDI {k}")).clicked()
    {
        ask(ui.ctx(), MidiRequest::Unlink(t));
    }
}
pub fn ask(ctx: &Context, t: Target) {
    ctx.data_mut(|d| d.insert_temp::<Request>(Id::NULL, Some((t, None))));
}
pub fn take_request(ctx: &Context) -> Request {
    ctx.data_mut(|d| d.remove_temp::<Request>(Id::NULL)).flatten()
}

pub fn pct(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}
pub fn pan(v: f32) -> String {
    match (v * 100.0).round() as i32 {
        0 => "Centre".into(),
        p if p < 0 => format!("{}% L", -p),
        p => format!("{p}% R"),
    }
}
pub fn secs(v: f32) -> String {
    match v {
        v if v < 0.0995 => format!("{:.1} ms", v * 1000.0),
        v if v < 0.9995 => format!("{:.0} ms", v * 1000.0),
        v => format!("{v:.2} s"),
    }
}
pub fn hz(v: f32) -> String {
    if v < 1000.0 { format!("{v:.0} Hz") } else { format!("{:.2} kHz", v / 1000.0) }
}
pub fn semis(v: f32) -> String {
    format!("{v:+.1} st")
}
pub fn cents(v: f32) -> String {
    format!("{v:.0} ct")
}
pub fn octaves(v: f32) -> String {
    format!("{v:.1} oct")
}
pub fn whole(v: f32) -> String {
    format!("{v:.0}")
}
pub fn steps(v: f32) -> String {
    format!("{v:.2} steps")
}
pub fn times(v: f32) -> String {
    format!("x{v:.2}")
}
pub fn plain(v: f32) -> String {
    format!("{v:.1}")
}
pub fn hz2(v: f32) -> String {
    format!("{v:.2} Hz")
}
pub fn dbs(v: f32) -> String {
    if v.abs() < 0.05 { "0.0 dB".into() } else { format!("{v:+.1} dB") }
}
/// Faders use a squared taper, so 1.0 is unity gain.
pub fn fader_db(v: f32) -> String {
    if v < 0.01 { "-inf dB".into() } else { format!("{:+.1} dB", 40.0 * v.log10()) }
}

pub fn led(ui: &mut Ui, on: bool, color: Color32, tip: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(16.0, 20.0), Sense::click());
    ui.painter().circle_filled(r.center(), 5.0, if on { color } else { BG });
    ui.painter().circle_stroke(r.center(), 5.0, Stroke::new(1.0, if resp.hovered() { TEXT } else { LINE_BAR }));
    resp.on_hover_text(tip)
}

pub fn toggle(ui: &mut Ui, on: &mut bool, text: &str, color: Color32, tip: &str) -> Response {
    let label = RichText::new(text).color(if *on { INK } else { TEXT });
    let mut b = Button::new(label).min_size(vec2(22.0, 22.0));
    if *on {
        b = b.fill(color);
    }
    let r = ui.add(b).on_hover_text(tip);
    if r.clicked() {
        *on = !*on;
    }
    r
}

/// A level lying down, in one tint that turns bright near the top.
pub fn level(p: &Painter, r: Rect, level: f32) {
    p.rect_filled(r, 1.0, EDGE);
    let at = |db: f32| ((db + 54.0) / 54.0).clamp(0.0, 1.0) * r.width();
    let w = at(20.0 * level.max(1e-6).log10());
    let part = |a: f32, b: f32, c: Color32| {
        if b > a {
            p.rect_filled(Rect::from_x_y_ranges(r.left() + a..=r.left() + b, r.y_range()), 0.0, c);
        }
    };
    part(0.0, w.min(at(-6.0)), DIM);
    part(at(-6.0), w, if level > 0.97 { RED } else { TEXT });
}

/// Shared pan and zoom for the two timeline editors.
pub struct View {
    pub x: f32,  // ticks at the left edge
    pub y: f32,  // pixels scrolled down
    pub zx: f32, // pixels per tick
}
impl View {
    pub fn scroll(&mut self, ui: &Ui, r: &Response, left: f32, max_ticks: f32, max_y: f32, zoom: (f32, f32)) {
        if r.contains_pointer() {
            let (d, z, p, mid) = ui.input(|i| {
                let mid = i.pointer.middle_down().then(|| i.pointer.delta()).unwrap_or_default();
                (i.smooth_scroll_delta(), i.zoom_delta(), i.pointer.hover_pos(), mid)
            });
            if z != 1.0
                && let Some(p) = p
            {
                let t = self.x + (p.x - left) / self.zx;
                self.zx = (self.zx * z).clamp(zoom.0, zoom.1);
                self.x = t - (p.x - left) / self.zx;
            }
            self.x -= (d.x + mid.x) / self.zx;
            self.y -= d.y + mid.y;
        }
        self.x = self.x.clamp(0.0, max_ticks.max(0.0));
        self.y = self.y.clamp(0.0, max_y.max(0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_values_are_read_in_their_unit() {
        let near = |a: Option<f32>, b: f32| assert!((a.unwrap() - b).abs() < b.abs() * 1e-4 + 1e-6, "{a:?} {b}");
        near(read_value("1.25k", 300.0, hz), 1250.0);
        near(read_value("440", 300.0, hz), 440.0);
        near(read_value("2", 1500.0, hz), 2000.0);
        near(read_value("880 Hz", 1500.0, hz), 880.0);
        near(read_value("35", 0.1, secs), 0.035);
        near(read_value("1.5 s", 0.1, secs), 1.5);
        near(read_value("0,5", 2.0, secs), 0.5);
        near(read_value("50", 0.1, pct), 0.5);
        near(read_value("-6", 0.0, dbs), -6.0);
        near(read_value("-6 dB", 0.8, fader_db), 0.707_945_8);
        near(read_value("30% L", 0.0, pan), -0.3);
        near(read_value("+7 st", 0.0, semis), 7.0);
        near(read_value("x1.5", 1.0, times), 1.5);
        assert!(read_value("loud", 0.0, dbs).is_none());
    }
}
