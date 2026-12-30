use crate::auto::{Owner, Target};
pub use crate::notes::{key_name, note_name};
use crate::sounds::Settings;
use eframe::egui::{self, *};
use std::sync::Arc;

// Warm charcoal, with ivory for whatever is on. FL Studio's look is off limits here: no orange highlight,
// no green lights or meters, no blue-grey surfaces and no Ubuntu type.
pub const EDGE: Color32 = Color32::from_rgb(22, 20, 17);
pub const BG: Color32 = Color32::from_rgb(33, 31, 28);
pub const PANEL: Color32 = Color32::from_rgb(43, 41, 38);
pub const RAISED: Color32 = Color32::from_rgb(56, 54, 51);
pub const HOVER: Color32 = Color32::from_rgb(72, 70, 66);
pub const LINE: Color32 = Color32::from_rgb(45, 43, 40);
pub const LINE_BEAT: Color32 = Color32::from_rgb(56, 54, 50);
pub const LINE_BAR: Color32 = Color32::from_rgb(88, 85, 80);
pub const TEXT: Color32 = Color32::from_rgb(233, 228, 221);
pub const DIM: Color32 = Color32::from_rgb(172, 168, 162);
/// Whatever is switched on or picked. Text on it is `INK`.
pub const ACCENT: Color32 = Color32::from_rgb(218, 213, 204);
pub const INK: Color32 = Color32::from_rgb(25, 23, 20);
pub const RED: Color32 = Color32::from_rgb(217, 88, 76);
/// Automation curves.
pub const CURVE: Color32 = Color32::from_rgb(134, 183, 208);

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
        ("sans", &include_bytes!("../../assets/fonts/IBMPlexSans-Regular.ttf")[..], FontFamily::Proportional),
        ("semi", &include_bytes!("../../assets/fonts/IBMPlexSans-SemiBold.ttf")[..], FontFamily::Name("bold".into())),
        ("mono", &include_bytes!("../../assets/fonts/IBMPlexMono-Medium.ttf")[..], FontFamily::Monospace),
    ] {
        f.font_data.insert(name.into(), Arc::new(FontData::from_static(data)));
        f.families.insert(family, vec![name.into()]);
    }
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        *v = Visuals::dark();
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.extreme_bg_color = BG;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = Color32::from_rgb(96, 91, 83);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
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
        v.window_corner_radius = CornerRadius::same(2);
        v.menu_corner_radius = CornerRadius::same(2);
        let w = &mut v.widgets;
        for w in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            w.corner_radius = CornerRadius::same(2);
            w.expansion = 0.0;
        }
        s.spacing.item_spacing = vec2(6.0, 5.0);
        s.interaction.selectable_labels = false;
    });
}

/// A rotary control. Drag up or down to turn, hold Shift for fine moves, double-click to reset.
pub struct Knob<'a> {
    pub value: &'a mut f32,
    pub range: std::ops::RangeInclusive<f32>,
    pub default: f32,
    pub label: &'a str,
    pub size: f32,
    pub log: bool,
    pub fmt: fn(f32) -> String,
    auto: Option<(Owner, &'static str)>,
}

impl<'a> Knob<'a> {
    pub fn new(value: &'a mut f32, range: std::ops::RangeInclusive<f32>, default: f32, label: &'a str) -> Self {
        Self { value, range, default, label, size: 30.0, log: false, fmt: |v| format!("{v:.2}"), auto: None }
    }
    pub fn size(mut self, s: f32) -> Self {
        self.size = s;
        self
    }
    /// Lets the knob be automated.
    pub fn auto(mut self, owner: Owner, setting: &'static str) -> Self {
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
    name: &'static str,
    label: &str,
    fmt: fn(f32) -> String,
) -> Response {
    sized_dial(ui, owner, s, name, label, fmt, 30.0)
}
/// The same, larger, for Easy mode.
pub fn big_dial<S: Settings>(
    ui: &mut Ui,
    owner: Owner,
    s: &mut S,
    name: &'static str,
    label: &str,
    fmt: fn(f32) -> String,
) -> Response {
    sized_dial(ui, owner, s, name, label, fmt, 36.0)
}
fn sized_dial<S: Settings>(
    ui: &mut Ui,
    owner: Owner,
    s: &mut S,
    name: &'static str,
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
    let r = Frame::new().fill(BG).corner_radius(4.0).inner_margin(4.0).show(ui, |ui| {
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
    ComboBox::from_id_salt(id).width(78.0).selected_text(name(*v)).show_ui(ui, |ui| {
        for x in all {
            ui.selectable_value(v, *x, name(*x));
        }
    });
}

impl Widget for Knob<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let named = self.size >= 28.0;
        let size = vec2(if named { self.size + 28.0 } else { self.size }, self.size + if named { 14.0 } else { 0.0 });
        let (rect, mut r) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let (lo, hi) = (*self.range.start(), *self.range.end());
        let to_t = |v: f32| if self.log { (v / lo).ln() / (hi / lo).ln() } else { (v - lo) / (hi - lo) };
        let mut t = to_t(*self.value).clamp(0.0, 1.0);
        if r.dragged() {
            let d = r.drag_delta();
            let k = if ui.input(|i| i.modifiers.shift) { 0.001 } else { 0.006 };
            t = (t + (d.x - d.y) * k).clamp(0.0, 1.0);
            *self.value = if self.log { lo * (hi / lo).powf(t) } else { lo + (hi - lo) * t };
            r.mark_changed();
        }
        if r.double_clicked() {
            *self.value = self.default;
            r.mark_changed();
        }
        // While a curve holds the knob, show where the curve has it.
        let curve = self.auto.and_then(|(o, n)| news(ui.ctx()).iter().find(|(t, _)| o.owns(t, n)).map(|x| x.1));
        let mut shown = *self.value;
        if let Some(Some(h)) = curve {
            t = h;
            shown = if self.log { lo * (hi / lo).powf(t) } else { lo + (hi - lo) * t };
        }
        let p = ui.painter();
        let c = pos2(rect.center().x, rect.top() + self.size / 2.0);
        let rad = self.size / 2.0 - 2.0;
        let arc = |a: f32, b: f32| -> Vec<Pos2> {
            (0..=20)
                .map(|i| {
                    let an = (0.75 + 1.5 * (a + (b - a) * i as f32 / 20.0)) * std::f32::consts::PI;
                    c + Vec2::angled(an) * rad
                })
                .collect()
        };
        let w = (self.size / 11.0).max(2.0);
        p.circle_filled(c, rad - w, if r.hovered() || r.dragged() { HOVER } else { RAISED });
        p.add(Shape::line(arc(0.0, 1.0), Stroke::new(w, BG)));
        let origin = if lo < 0.0 { to_t(0.0) } else { 0.0 };
        p.add(Shape::line(arc(origin, t), Stroke::new(w, ACCENT)));
        let an = (0.75 + 1.5 * t) * std::f32::consts::PI;
        p.line_segment([c + Vec2::angled(an) * rad * 0.25, c + Vec2::angled(an) * (rad - w)], Stroke::new(1.5, TEXT));
        if curve.is_some() {
            p.circle_filled(rect.left_top() + vec2(3.0, 3.0), 2.5, CURVE);
        }
        let text = (self.fmt)(shown);
        if named {
            let s = if r.hovered() || r.dragged() { &text } else { self.label };
            p.text(rect.center_bottom(), Align2::CENTER_BOTTOM, s, FontId::proportional(11.0), DIM);
        }
        let mut tip = format!("{}: {text}\nDrag to change, Shift for fine, double-click to reset", self.label);
        if let Some((o, n)) = self.auto {
            automate_menu(&r, || (o.target(n), None));
            tip +=
                if curve.is_some() { "\nThe blue dot means a curve controls it" } else { "\nRight-click to automate" };
        }
        r.on_hover_text(tip)
    }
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
    });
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
    if v < 1.0 { format!("{:.0} ms", v * 1000.0) } else { format!("{v:.2} s") }
}
pub fn hz(v: f32) -> String {
    if v < 1000.0 { format!("{v:.0} Hz") } else { format!("{:.1} kHz", v / 1000.0) }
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
    format!("{v:+.1} dB")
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
    p.rect_filled(r, 0.0, EDGE);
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
