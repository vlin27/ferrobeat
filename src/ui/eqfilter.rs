//! EQ and filters on the screen, one tab at a time.

use super::moves::{Named, block, group, macros, movement, numbers};
use super::widgets::*;
use super::*;
use crate::bass::Character;
use crate::dsp::eqfilter::{band_gain, drawn, unit_gain};
use crate::engine::{Scope, Shared};
use crate::eqfilter::{
    BANDS, BANKS, Bank, CurveBand, CurveKind, EqFilter, EqSound, Listen, POINTS, Route, SILENT, Side, Slope, UNITS, UnitKind, point_hz,
};
use crate::moves::{From, MAX_LINKS, Tie};
use std::sync::LazyLock;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Curve,
    Draw,
    Filters,
    Movement,
}
#[derive(Clone, Copy, PartialEq, Default)]
enum Pen {
    #[default]
    Volume,
    Pan,
    Lock,
}
/// What the screen remembers of one effect.
#[derive(Clone, Copy, Default)]
struct Look {
    tab: Tab,
    band: usize,
    unit: usize,
    /// Which curve is drawn on. Zero is the one that is always added.
    bank: usize,
    pen: Pen,
    line: bool,
    from: Option<(usize, f32)>,
}

/// Every knob that a link may turn, by the name people see.
static KNOBS: LazyLock<Vec<Named>> = LazyLock::new(|| {
    let mut out: Vec<Named> = vec![];
    let mut put = |k: String, n: String| out.push((k, n));
    for i in 1..=UNITS {
        for (k, n) in [
            ("cutoff", "cutoff"), ("resonance", "resonance"), ("level", "volume"), ("input", "volume in"), ("gain", "gain"), ("drive", "distortion"),
            ("drive_mix", "distortion mix"), ("vowel", "vowel"), ("pan", "left or right"), ("next", "into the next"), ("low", "below"), ("band", "around"), ("high", "above"),
        ] {
            put(format!("filter{i}.{k}"), format!("Filter {i}: {n}"));
        }
    }
    for i in 1..=BANDS {
        for (k, n) in [("freq", "frequency"), ("gain", "gain"), ("q", "narrowness")] {
            put(format!("curve{i}.{k}"), format!("Band {i}: {n}"));
        }
    }
    for (k, n) in [("bank", "which curve"), ("shift", "shift"), ("mix", "strength"), ("width", "roundness")] {
        put(format!("draw.{k}"), format!("Drawn curve: {n}"));
    }
    for (k, n) in [("low", "bass ends"), ("high", "treble begins"), ("low_level", "bass"), ("middle_level", "middle"), ("high_level", "treble")] {
        put(format!("split.{k}"), format!("Split: {n}"));
    }
    for (k, n) in [("input", "Volume in"), ("level", "Volume out"), ("mix", "Mix")] {
        put(k.into(), n.into());
    }
    out
});

fn level_db(v: f32) -> String {
    if v <= SILENT { "off".into() } else { dbs(v) }
}
fn thirds(v: f32) -> String {
    format!("{:+.1} oct", v / 3.0)
}
fn signed_pct(v: f32) -> String {
    format!("{:+.0}%", v * 100.0)
}
fn narrow(v: f32) -> String {
    format!("Q {v:.2}")
}
fn vowel(v: f32) -> String {
    let i = v.round() as usize;
    let name = ["a", "e", "i", "o", "u"][i.min(4)];
    if (v - i as f32).abs() < 0.05 { name.into() } else { format!("{v:.2}, near {name}") }
}

fn knob(ui: &mut Ui, owner: Owner, x: &mut EqFilter, name: &str, label: &str, fmt: fn(f32) -> String) -> Response {
    // Cuts and notches have no gain.
    let used = name.strip_prefix("curve").and_then(|n| n.strip_suffix(".gain")?.parse::<usize>().ok()).is_none_or(|n| x.sound.curve[n - 1].kind.has_gain());
    let start = EqSound::default().knob(name).map_or(0.0, |k| *k.0);
    let linked = x.motion.links.iter().any(|l| l.to == name);
    let Some((v, r)) = x.sound.knob(name) else { return ui.label(name) };
    let k = Knob::new(v, r.lo..=r.hi, start, label).auto(owner, name).fmt(fmt).ties(linked);
    ui.add_enabled(used, if r.log { k.log() } else { k })
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut EqFilter) {
    // By its place in the song, so that the panel and its own window show the same.
    let id = Id::unique("look").with(format!("{owner:?}"));
    let mut look = ui.data(|d| d.get_temp::<Look>(id)).unwrap_or(Look { band: 2, bank: 1, ..Look::default() });
    if let Some((to, from)) = take_tie(ui.ctx(), owner)
        && x.motion.links.len() < MAX_LINKS
    {
        x.motion.links.push(Tie { from, by: From::Always, to, amount: 0.2 });
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
        top(ui, owner, x, id);
        ui.horizontal_wrapped(|ui| {
            for (t, name, tip) in [
                (Tab::Curve, "Curve", "Eight bands to raise or lower parts of the sound exactly, and a split into bass, middle and treble"),
                (Tab::Draw, "Draw", "Draw the tone by hand, and blend from one drawing to another"),
                (Tab::Filters, "Filters", "Eight filters with resonance, distortion, a comb and a vowel, in a row or side by side"),
                (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad"),
            ] {
                ui.selectable_value(&mut look.tab, t, name).on_hover_text(tip);
            }
        });
        let sound = scope(ui, owner);
        match look.tab {
            Tab::Curve => {
                curve(ui, owner, x, &mut look, &sound);
                split(ui, owner, x);
            }
            Tab::Draw => draw(ui, owner, x, &mut look, &sound),
            Tab::Filters => filters(ui, owner, x, &mut look, &sound),
            Tab::Movement => movement(ui, owner, &mut x.motion, &KNOBS, "filter1.cutoff"),
        }
    });
    ui.data_mut(|d| d.insert_temp(id, look));
}

/// The large effect that has a window of its own, by insert and slot.
pub fn apart(ctx: &Context) -> Option<(usize, u32)> {
    ctx.data(|d| d.get_temp(Id::unique("apart")))
}
pub fn set_apart(ctx: &Context, to: Option<(usize, u32)>) {
    ctx.data_mut(|d| match to {
        Some(v) => _ = d.insert_temp(Id::unique("apart"), v),
        None => _ = d.remove_temp::<(usize, u32)>(Id::unique("apart")),
    });
}
/// Forgets the versions to compare, which belong to the song that was open.
pub fn forget(ctx: &Context) {
    set_apart(ctx, None);
    ctx.data_mut(|d| d.remove_by_type::<(bool, EqFilter)>());
}

/// What concerns the whole effect.
fn top(ui: &mut Ui, owner: Owner, x: &mut EqFilter, id: Id) {
    ui.horizontal_wrapped(|ui| {
        ui.menu_button("Ready-made", |ui| {
            ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                let mut last = "";
                for r in crate::effects::of(FxKind::EqFilter) {
                    if r.group != last {
                        last = &r.group;
                        ui.label(RichText::new(last).size(11.0).color(DIM));
                    }
                    if ui.button(&r.name).on_hover_text(&r.about).clicked() {
                        if let Effect::EqFilter(e) = &r.effect {
                            *x = (**e).clone();
                        }
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("Start again, changing nothing").clicked() {
                    *x = EqFilter::default();
                    ui.close();
                }
            });
        });
        let now = x.character();
        ComboBox::from_id_salt("character").width(84.0).selected_text(now.map_or("Mixed", Character::label)).show_ui(ui, |ui| {
            for c in Character::ALL {
                if ui.selectable_label(now == Some(*c), c.label()).clicked() {
                    x.set_character(*c);
                }
            }
        }).response.on_hover_text("Character: the kind of maths behind the sound. The knobs stay where they are and it stays as loud.\nClean is exact, Warm is round like a valve amplifier, Vintage holds loud parts back like old machines, Aggressive is hard and bright");
        // Two versions to switch between, to hear which is better.
        let mut other = ui.data(|d| d.get_temp::<(bool, EqFilter)>(id.with("ab"))).unwrap_or_else(|| (false, x.clone()));
        let (mut second, before) = (other.0, other.0);
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.selectable_value(&mut second, false, "A").on_hover_text("Two versions to compare. Change one of them and switch between A and B");
        ui.selectable_value(&mut second, true, "B").on_hover_text("Two versions to compare. Change one of them and switch between A and B");
        if second != before {
            std::mem::swap(&mut other.1, x);
        }
        if ui.button("Copy").on_hover_text("Makes the other version the same as this one").clicked() {
            other.1 = x.clone();
        }
        other.0 = second;
        ui.data_mut(|d| d.insert_temp(id.with("ab"), other));
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        knob(ui, owner, x, "input", "Volume in", dbs);
        knob(ui, owner, x, "level", "Volume out", dbs);
        knob(ui, owner, x, "mix", "Mix", pct);
        // Inside an instrument nothing evens out the wait that these two cause.
        if !matches!(owner, Owner::Inner(..)) {
            block(ui, 66.0, |ui| {
                ui.checkbox(&mut x.sound.whole.fine, "Fine").on_hover_text("Works at twice the sample rate. More exact above 10 kHz and cleaner distortion, for about twice the computer power");
                ui.checkbox(&mut x.sound.whole.linear, "Linear").on_hover_text("Shifts no frequency in time, for a finished mix. The sound comes about 0.09 seconds later, which the app evens out while the song plays. Leave it off while you play live");
            });
        }
        if let Owner::Effect(insert, slot) = owner
            && apart(ui.ctx()) != Some((insert, slot))
            && ui.button("Window").on_hover_text("Opens it in a larger window of its own").clicked()
        {
            set_apart(ui.ctx(), Some((insert, slot)));
        }
        macros(ui, owner, &mut x.motion, false);
    });
}

const RATE: f32 = 48000.0;
/// The scale from left to right and up and down.
struct Graph {
    r: Rect,
    top: f32,
}
impl Graph {
    fn x(&self, hz: f32) -> f32 {
        self.r.left() + (hz / 20.0).ln() / 1000f32.ln() * self.r.width()
    }
    fn hz(&self, x: f32) -> f32 {
        20.0 * 1000f32.powf(((x - self.r.left()) / self.r.width()).clamp(0.0, 1.0))
    }
    fn y(&self, db: f32) -> f32 {
        self.r.center().y - db / self.top * self.r.height() / 2.0
    }
    fn db(&self, y: f32) -> f32 {
        ((self.r.center().y - y) / self.r.height() * 2.0 * self.top).clamp(-self.top, self.top)
    }
    fn paper(&self, p: &Painter) {
        p.rect_filled(self.r, 0.0, EDGE);
        for (hz, name) in [(50.0, ""), (100.0, "100"), (200.0, ""), (500.0, ""), (1000.0, "1k"), (2000.0, ""), (5000.0, ""), (10000.0, "10k")] {
            p.vline(self.x(hz), self.r.y_range(), Stroke::new(1.0, LINE));
            p.text(pos2(self.x(hz) + 2.0, self.r.bottom()), Align2::LEFT_BOTTOM, name, FontId::proportional(9.0), DIM);
        }
        for db in [-0.5, 0.0, 0.5] {
            let v = db * self.top;
            p.hline(self.r.x_range(), self.y(v), Stroke::new(1.0, if db == 0.0 { LINE_BAR } else { LINE }));
            p.text(pos2(self.r.left() + 2.0, self.y(v)), Align2::LEFT_BOTTOM, if v == 0.0 { "0".into() } else { format!("{v:+.0}") }, FontId::proportional(9.0), DIM);
        }
    }
    fn line(&self, p: &Painter, f: impl Fn(f32) -> f32, s: Stroke) {
        let n = (self.r.width() / 1.5) as usize;
        let at = |i: usize| {
            let x = self.r.left() + self.r.width() * i as f32 / n as f32;
            pos2(x, self.y(f(self.hz(x))).clamp(self.r.top() - 4.0, self.r.bottom() + 4.0))
        };
        p.add(epaint::Shape::line((0..=n).map(at).collect(), s));
    }
    /// The sound as it plays, before in the background and after in front of it.
    fn sound(&self, p: &Painter, s: &Sound) {
        for (list, color) in [(&s.before, LINE_BEAT), (&s.after, HOVER)] {
            let bottom = self.r.bottom();
            let wide = self.r.width() / (POINTS as f32 - 1.0);
            for (i, v) in list.iter().enumerate() {
                let high = ((v + 72.0) / 72.0).clamp(0.0, 1.0) * self.r.height() * 0.9;
                if high > 0.0 {
                    let x = self.r.left() + i as f32 * wide;
                    let inset = if color == HOVER { 4.0 } else { 1.0 };
                    let bar = Rect::from_x_y_ranges(x - wide / 2.0 + inset..=x + wide / 2.0 - inset, bottom - high..=bottom);
                    p.rect_filled(bar, 0.0, color);
                }
            }
        }
    }
}
fn graph(ui: &mut Ui, top: f32) -> (Graph, Response) {
    let wide = ui.available_width().clamp(200.0, 760.0);
    let (r, c) = ui.allocate_exact_size(vec2(wide, (wide * 0.4).clamp(170.0, 280.0)), Sense::click_and_drag());
    (Graph { r, top }, c)
}

/// How strong each third of an octave is while it plays, in dB, as it goes in and as it comes out.
#[derive(Clone)]
struct Sound {
    before: Vec<f32>,
    after: Vec<f32>,
    /// Slower, for a curve that is made from it.
    long: Vec<f32>,
}
fn scope(ui: &Ui, owner: Owner) -> Sound {
    let quiet = Sound { before: vec![-99.0; POINTS], after: vec![-99.0; POINTS], long: vec![-99.0; POINTS] };
    let Owner::Effect(insert, slot) = owner else { return quiet };
    let Some(shared) = ui.data(|d| d.get_temp::<Arc<Shared>>(Id::unique("shared"))) else { return quiet };
    let key = Scope::key(insert, slot);
    let id = Id::unique("scope");
    let mut old = ui.data(|d| d.get_temp::<(u64, Sound)>(id)).filter(|o| o.0 == key).map_or(quiet, |o| o.1);
    if shared.scope.at.swap(key, Relaxed) != key {
        shared.scope.ring.iter().flatten().for_each(|v| v.store(0, Relaxed));
    }
    if shared.playing.load(Relaxed) {
        let x = shared.scope.sound();
        for (c, list) in [(0, &mut old.before), (1, &mut old.after)] {
            let one: Vec<[f32; 2]> = x.iter().map(|f| [f[c] * 0.5; 2]).collect();
            let now = crate::listen::thirds(&one, RATE);
            for (i, (v, n)) in list.iter_mut().zip(now).enumerate() {
                // 75 dB is what the measure gives for a full-scale tone.
                let n = n.map_or(-99.0, |n| n - 75.0);
                *v = if n > *v { n } else { (*v - 1.5).max(n) };
                if c == 0 {
                    old.long[i] = if old.long[i] < -98.0 { n } else { old.long[i] + (n - old.long[i]) * 0.03 };
                }
            }
        }
        ui.ctx().request_repaint();
    } else {
        old.before.iter_mut().chain(&mut old.after).for_each(|v| *v = -99.0);
    }
    ui.data_mut(|d| d.insert_temp(id, (key, old.clone())));
    old
}

fn curve(ui: &mut Ui, owner: Owner, x: &mut EqFilter, look: &mut Look, sound: &Sound) {
    let (g, c) = graph(ui, 24.0);
    let place = |b: &CurveBand| pos2(g.x(b.freq.max(20.0)), g.y(if b.kind.has_gain() { b.gain } else { 0.0 }));
    let near = |x: &EqFilter, p: Pos2| {
        let far = |i: &usize| place(&x.sound.curve[*i]).distance(p);
        (0..BANDS).filter(|i| x.sound.curve[*i].on).min_by(|a, b| far(a).total_cmp(&far(b))).filter(|i| far(i) < 14.0)
    };
    if ui.input(|i| i.pointer.any_pressed())
        && c.contains_pointer()
        && let Some(i) = c.interact_pointer_pos().and_then(|p| near(x, p))
    {
        look.band = i;
    }
    if c.double_clicked()
        && let Some(p) = c.interact_pointer_pos()
    {
        match near(x, p) {
            Some(i) => x.sound.curve[i].gain = 0.0,
            // A new band: one that is off, or that does nothing yet.
            None => {
                if let Some(i) = (0..BANDS).find(|i| !x.sound.curve[*i].works()) {
                    let kind = CurveKind::Bell;
                    x.sound.curve[i] = CurveBand { kind, freq: g.hz(p.x), gain: g.db(p.y), ..CurveBand::default() };
                    look.band = i;
                }
            }
        }
    }
    let b = &mut x.sound.curve[look.band];
    if c.dragged_by(PointerButton::Primary) && b.on {
        // By how far it moved, so that a grab beside the middle does not make it jump.
        let d = c.drag_delta() * if ui.input(|i| i.modifiers.shift) { 0.15 } else { 1.0 };
        b.freq = g.hz(g.x(b.freq.max(20.0)) + d.x).clamp(20.0, 20000.0);
        if b.kind.has_gain() {
            b.gain = (b.gain - d.y / g.r.height() * 2.0 * g.top).clamp(-24.0, 24.0);
        }
    }
    let turn = ui.input(|i| i.smooth_scroll_delta().y);
    if c.hovered() && turn != 0.0 && ui.input(|i| i.modifiers.alt) {
        b.q = (b.q * (turn * 0.01).exp()).clamp(0.1, 40.0);
    }
    c.context_menu(|ui| {
        let b = &mut x.sound.curve[look.band];
        ui.label(RichText::new(format!("Band {}", look.band + 1)).color(DIM));
        for k in CurveKind::ALL {
            if ui.selectable_label(b.on && b.kind == *k, k.label()).clicked() {
                (b.on, b.kind) = (true, *k);
                ui.close();
            }
        }
        if ui.button("Off").clicked() {
            b.on = false;
            ui.close();
        }
    });
    let p = ui.painter_at(g.r);
    g.paper(&p);
    g.sound(&p, sound);
    let bands = x.sound.curve;
    let rate = if x.sound.whole.fine { RATE * 2.0 } else { RATE };
    // One line for each part of the stereo sound that has bands of its own.
    let sides: Vec<Side> = Side::ALL.iter().copied().filter(|s| *s != Side::Both && bands.iter().any(|b| b.works() && b.side == *s)).collect();
    let sum = |hz: f32, side: Side| bands.iter().filter(|b| b.side == Side::Both || b.side == side).map(|b| band_gain(b, hz, rate)).sum::<f32>();
    let mut names = vec![];
    for s in &sides {
        g.line(&p, |hz| sum(hz, *s), Stroke::new(1.0, CURVE));
        names.push(s.label());
    }
    g.line(&p, |hz| sum(hz, Side::Both), Stroke::new(2.0, ACCENT));
    for (i, b) in bands.iter().enumerate().filter(|(_, b)| b.on) {
        let q = place(b);
        let fill = if i == look.band { ACCENT } else if b.works() { TEXT } else { RAISED };
        p.circle(q, 7.0, fill, Stroke::new(1.0, LINE_BAR));
        let ink = if i == look.band || b.works() { INK } else { DIM };
        p.text(q, Align2::CENTER_CENTER, i + 1, FontId::proportional(10.0), ink);
    }
    c.on_hover_text("Drag a number to move its band, Shift for fine moves. Double-click an empty place for a new band, and a number to flatten it. Right-click for its kind, Alt and scroll for how narrow it is");
    if !names.is_empty() {
        ui.label(RichText::new(format!("Thin blue lines: {}", names.join(", ").to_lowercase())).size(11.0).color(DIM));
    }
    group(ui, "Band", |ui| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| numbers(ui, &mut look.band, BANDS, |i| bands[i].on));
            ui.horizontal(|ui| {
                let b = &mut x.sound.curve[look.band];
                ui.checkbox(&mut b.on, "On");
                choose(ui, "kind", &mut b.kind, CurveKind::ALL, CurveKind::label);
            });
            ui.horizontal(|ui| {
                let b = &mut x.sound.curve[look.band];
                choose(ui, "slope", &mut b.slope, Slope::ALL, Slope::label);
                choose(ui, "side", &mut b.side, Side::ALL, Side::label);
            });
        });
        let n = look.band + 1;
        knob(ui, owner, x, &format!("curve{n}.freq"), "Frequency", hz);
        knob(ui, owner, x, &format!("curve{n}.gain"), "Gain", dbs);
        knob(ui, owner, x, &format!("curve{n}.q"), "Narrow", narrow);
        block(ui, 106.0, |ui| {
            ui.label(RichText::new("What it raises").size(11.0).color(DIM));
            choose(ui, "curve character", &mut x.sound.whole.curve_character, Character::ALL, Character::label);
        });
    });
}

fn split(ui: &mut Ui, owner: Owner, x: &mut EqFilter) {
    group(ui, "Split: bass, middle and treble apart", |ui| {
        ui.vertical(|ui| {
            ui.checkbox(&mut x.sound.split.on, "On");
            choose(ui, "listen", &mut x.sound.split.listen, Listen::ALL, Listen::label);
        });
        ui.add_enabled_ui(x.sound.split.on, |ui| {
            for (k, n, f) in [
                ("low_level", "Bass", level_db as fn(f32) -> String), ("low", "Bass ends", hz), ("middle_level", "Middle", level_db),
                ("high", "Treble from", hz), ("high_level", "Treble", level_db),
            ] {
                knob(ui, owner, x, &format!("split.{k}"), n, f);
            }
        });
    });
}

fn draw(ui: &mut Ui, owner: Owner, x: &mut EqFilter, look: &mut Look, sound: &Sound) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Curve").size(11.0).color(DIM));
        let mut at = look.bank.wrapping_sub(1);
        let used = |i: usize| x.banks.get(i).is_some_and(|b| *b != Bank::default());
        numbers(ui, &mut at, BANKS, used);
        if at != look.bank.wrapping_sub(1) {
            look.bank = at + 1;
            x.sound.draw.bank = look.bank as f32;
        }
        let base = look.bank == 0;
        let b = Button::new(RichText::new("Always").color(if base { INK } else { TEXT })).fill(if base { ACCENT } else { RAISED });
        if ui.add(b).on_hover_text("A curve that is added to whichever of the eight is in use").clicked() {
            look.bank = 0;
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (p, n, tip) in [
            (Pen::Volume, "Volume", "Draw how loud each part of the sound is"), (Pen::Pan, "Left and right", "Draw where each part of the sound sits. Up is right"),
            (Pen::Lock, "Lock", "Mark points that stay as they are"),
        ] {
            ui.selectable_value(&mut look.pen, p, n).on_hover_text(tip);
        }
        ui.checkbox(&mut look.line, "Straight line").on_hover_text("Draw a line from where you press to where you let go");
    });
    let (g, c) = graph(ui, 24.0);
    let wide = g.r.width() / (POINTS as f32 - 1.0);
    let of = |q: Pos2| (((q.x - g.r.left()) / wide).round().clamp(0.0, POINTS as f32 - 1.0) as usize, g.db(q.y) / g.top);
    let bank = if look.bank == 0 { &mut x.base } else { x.bank_mut(look.bank - 1) };
    let old = bank.clone();
    if ui.input(|i| i.pointer.primary_pressed()) && c.contains_pointer() {
        look.from = c.interact_pointer_pos().map(of);
        if look.pen == Pen::Lock
            && let Some((i, _)) = look.from
        {
            bank.lock[i] = !bank.lock[i];
        }
    }
    if let Some(q) = c.interact_pointer_pos().filter(|_| c.dragged_by(PointerButton::Primary) || c.clicked()) {
        let to = of(q);
        let from = look.from.unwrap_or(to);
        if look.pen != Pen::Lock {
            let (a, b) = if from.0 <= to.0 { (from, to) } else { (to, from) };
            for i in a.0..=b.0 {
                let v = if a.0 == b.0 { to.1 } else { a.1 + (b.1 - a.1) * (i - a.0) as f32 / (b.0 - a.0) as f32 };
                if !bank.lock[i] {
                    match look.pen {
                        Pen::Pan => bank.pan[i] = v,
                        _ => bank.volume[i] = v * g.top,
                    }
                }
            }
        }
        // By hand, the next stroke goes on from here. A straight line keeps its start.
        if !look.line {
            look.from = Some(to);
        }
    }
    let p = ui.painter_at(g.r);
    g.paper(&p);
    g.sound(&p, sound);
    let zero = g.r.center().y;
    for i in 0..POINTS {
        let v = if look.pen == Pen::Pan { bank.pan[i] * g.top } else { bank.volume[i] };
        let at = g.r.left() + i as f32 * wide;
        let bar = Rect::from_two_pos(pos2(at - 2.0, zero), pos2(at + 2.0, g.y(v)));
        let color = if bank.lock[i] { CURVE } else { DIM };
        p.rect_filled(bar, 0.0, color);
        p.circle_filled(pos2(at, g.y(v)), 3.0, if bank.lock[i] { CURVE } else { TEXT });
    }
    let hover = c.hover_pos().map(of).map(|(i, _)| format!("{}: {}, {}\n", hz(point_hz(i as f32)), dbs(bank.volume[i]), pan(bank.pan[i])));
    c.on_hover_text(format!("{}Drag to draw", hover.unwrap_or_default()));
    if look.pen != Pen::Pan {
        // What really sounds, with the blend, the shift and the curve that is always added.
        let all = drawn(x, &x.sound.draw);
        for (c, s) in all.iter().zip([Stroke::new(2.0, ACCENT), Stroke::new(1.0, CURVE)]).take(if all[0] == all[1] { 1 } else { 2 }) {
            let pts = (0..POINTS).map(|i| pos2(g.r.left() + i as f32 * wide, g.y(c[i] as f32)));
            p.add(epaint::Shape::line(pts.collect(), s));
        }
    }
    let bank = if look.bank == 0 { &mut x.base } else { x.bank_mut(look.bank - 1) };
    ui.horizontal_wrapped(|ui| {
        if ui.button("Flat").on_hover_text("Back to nothing, except for locked points").clicked() {
            if look.pen == Pen::Pan {
                (0..POINTS).filter(|i| !old.lock[*i]).for_each(|i| bank.pan[i] = 0.0);
            } else {
                bank.redraw(|_| 0.0);
            }
        }
        if ui.button("Round off").on_hover_text("Smooths the curve, except for locked points").clicked() {
            let v = bank.volume;
            bank.redraw(|i| (v[i.saturating_sub(1)] + 2.0 * v[i] + v[(i + 1).min(POINTS - 1)]) / 4.0);
        }
        if ui.button("Join the locked").on_hover_text("Draws straight lines from one locked point to the next").clicked() {
            let (v, l) = (bank.volume, bank.lock);
            bank.redraw(|i| {
                let a = (0..=i).rev().find(|j| l[*j]);
                let b = (i..POINTS).find(|j| l[*j]);
                match (a, b) {
                    (Some(a), Some(b)) => v[a] + (v[b] - v[a]) * (i - a) as f32 / (b - a).max(1) as f32,
                    (Some(a), None) | (None, Some(a)) => v[a],
                    _ => v[i],
                }
            });
        }
        if ui.button("Chance").on_hover_text("A random curve, except for locked points").clicked() {
            let seed = ui.input(|i| i.time);
            bank.redraw(|i| (((seed + i as f64 * 12.9898).sin() * 43758.5453).fract() * 12.0) as f32);
        }
        let heard = sound.long.iter().any(|v| *v > -90.0);
        let r = ui.add_enabled(heard, Button::new("Even out"));
        if r.on_hover_text("Raises what is weak and lowers what is strong in the sound that plays, as most finished music has it").on_disabled_hover_text("Play the song for a few seconds first").clicked() {
            let l: [Option<f32>; POINTS] = std::array::from_fn(|i| Some(sound.long[i]).filter(|v| *v > -90.0));
            let new = crate::listen::toward(&l, |i| Some(crate::listen::natural(i)), 9.0);
            bank.redraw(|i| new[i]);
        }
    });
    group(ui, "Drawn curve", |ui| {
        for (k, n, f) in [
            ("bank", "Which curve", (|v| format!("{v:.2}")) as fn(f32) -> String), ("mix", "Strength", signed_pct), ("shift", "Shift", thirds),
            ("width", "Roundness", pct), ("smooth", "Glides in", secs),
        ] {
            knob(ui, owner, x, &format!("draw.{k}"), n, f);
        }
    });
}

fn filters(ui: &mut Ui, owner: Owner, x: &mut EqFilter, look: &mut Look, sound: &Sound) {
    ui.horizontal_wrapped(|ui| {
        numbers(ui, &mut look.unit, UNITS, |i| x.sound.filter[i].on);
        let way: Vec<String> = (x.sound.filter.iter().enumerate().filter(|(_, u)| u.on))
            .map(|(i, u)| match u.route {
                Route::Row => format!("> {}", i + 1),
                Route::Side => format!("+ {}", i + 1),
                Route::Fed => format!("({})", i + 1),
            })
            .collect();
        let t = if way.is_empty() { "All filters are off".into() } else { format!("Sound {}", way.join(" ")) };
        ui.label(RichText::new(t).size(11.0).color(DIM)).on_hover_text("> works on what comes before it, + is added side by side, (n) hears only what the one before sends");
    });
    let (g, c) = graph(ui, 36.0);
    let i = look.unit;
    let n = i + 1;
    if let Some(q) = c.interact_pointer_pos().filter(|_| c.dragged_by(PointerButton::Primary) || c.clicked()) {
        let u = &mut x.sound.filter[i];
        if c.clicked() || c.drag_started() {
            u.on = true;
        }
        u.cutoff = g.hz(q.x);
        if u.kind.has_level() {
            u.gain = g.db(q.y).clamp(-24.0, 24.0);
        } else {
            u.resonance = ((g.r.bottom() - q.y) / g.r.height()).clamp(0.0, 1.0);
        }
    }
    let p = ui.painter_at(g.r);
    g.paper(&p);
    g.sound(&p, sound);
    for (j, u) in x.sound.filter.iter().enumerate().filter(|(j, u)| u.on && *j != i) {
        g.line(&p, |hz| unit_gain(u, hz, RATE), Stroke::new(1.0, LINE_BAR));
        p.text(pos2(g.x(u.cutoff), g.r.top() + 2.0), Align2::CENTER_TOP, j + 1, FontId::proportional(10.0), DIM);
    }
    let u = x.sound.filter[i];
    g.line(&p, |hz| unit_gain(&u, hz, RATE), Stroke::new(if u.on { 2.0 } else { 1.0 }, if u.on { ACCENT } else { LINE_BAR }));
    c.on_hover_text(if u.kind.has_level() { "Drag for the frequency and the gain" } else { "Drag across for the frequency, up for the resonance" });
    group(ui, &format!("Filter {n}"), |ui| {
        ui.vertical(|ui| {
            let u = &mut x.sound.filter[i];
            ui.horizontal(|ui| {
                ui.checkbox(&mut u.on, "On");
                choose(ui, "kind", &mut u.kind, UnitKind::ALL, UnitKind::label);
            });
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!matches!(u.kind, UnitKind::Ladder | UnitKind::Comb | UnitKind::Vowel), |ui| choose(ui, "slope", &mut u.slope, Slope::ALL, Slope::label));
                choose(ui, "character", &mut u.character, Character::ALL, Character::label);
            });
            choose(ui, "route", &mut u.route, Route::ALL, Route::label);
        });
        let mut put = |ui: &mut Ui, k: &str, label: &str, f: fn(f32) -> String| knob(ui, owner, x, &format!("filter{n}.{k}"), label, f);
        put(ui, "cutoff", "Cutoff", hz);
        put(ui, "resonance", if u.kind == UnitKind::Comb { "Ring" } else { "Resonance" }, pct);
        if u.kind.has_level() {
            put(ui, "gain", "Gain", dbs);
        }
        if u.kind == UnitKind::Mix {
            put(ui, "low", "Below", signed_pct);
            put(ui, "band", "Around", signed_pct);
            put(ui, "high", "Above", signed_pct);
        }
        if u.kind == UnitKind::Vowel {
            put(ui, "vowel", "Vowel", vowel);
        }
        put(ui, "input", "Volume in", level_db);
        put(ui, "level", "Volume out", level_db);
        put(ui, "pan", "Left / right", pan);
        put(ui, "next", "Into next", signed_pct);
    });
    group(ui, "Distortion", |ui| {
        knob(ui, owner, x, &format!("filter{n}.drive"), "Distortion", dbs);
        knob(ui, owner, x, &format!("filter{n}.drive_mix"), "Mix", pct);
        ui.checkbox(&mut x.sound.filter[i].drive_after, "After the filter");
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eqfilter::linkable;

    #[test]
    fn every_name_is_a_knob() {
        let mut s = EqSound::default();
        for (i, (k, n)) in KNOBS.iter().enumerate() {
            assert!(s.knob(k).is_some() && linkable(k), "{k}");
            assert!(KNOBS[..i].iter().all(|o| o.1 != *n), "{n}");
        }
    }
}
