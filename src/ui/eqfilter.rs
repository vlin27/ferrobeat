//! EQ and filters on the screen, one tab at a time.

use super::face::{self, Form, beside, cards, cells, check, color, named, segments, title, title_on};
use super::large::{character, header, level_db, look_id, signed_pct, take_link, turn};
use super::moves::{Named, macros, movement};
use super::widgets::*;
use super::*;
use crate::bass::Character;
use crate::dsp::eqfilter::{band_gain, drawn, unit_gain};
use crate::engine::{Scope, Shared};
use crate::eqfilter::{
    BANDS, BANKS, Bank, CurveBand, CurveKind, EqFilter, Listen, POINTS, Route, Side, Slope, UNITS, UnitKind, point_hz,
};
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

fn thirds(v: f32) -> String {
    format!("{:+.1} oct", v / 3.0)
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
    turn(ui, owner, x, name, label, fmt, used)
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut EqFilter) {
    let id = look_id(owner);
    let mut look = ui.data(|d| d.get_temp::<Look>(id)).unwrap_or(Look { band: 2, bank: 1, ..Look::default() });
    take_link(ui, owner, &mut x.motion);
    face::dress(ui, face::EQ);
    let about = header(ui, owner, x, id, face::EQ);
    face::tabs(ui, &mut look.tab, &[
        (Tab::Curve, "Curve", "Eight bands to raise or lower parts of the sound exactly, and a split into bass, middle and treble"),
        (Tab::Draw, "Draw", "Draw the tone by hand, and blend from one drawing to another"),
        (Tab::Filters, "Filters", "Eight filters with resonance, distortion, a comb and a vowel, in a row or side by side"),
        (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad"),
    ], |ui| _ = ui.add(Label::new(RichText::new(about).color(DIM)).truncate()));
    face::page(ui, look.tab as u8, matches!(owner, Owner::Inner(..)), |ui| {
        if look.tab != Tab::Movement {
            whole(ui, owner, x, look.tab);
        }
        let sound = scope(ui, owner);
        match look.tab {
            Tab::Curve => curve(ui, owner, x, &mut look, &sound),
            Tab::Draw => draw(ui, owner, x, &mut look, &sound),
            Tab::Filters => filters(ui, owner, x, &mut look, &sound),
            Tab::Movement => movement(ui, owner, &mut x.motion, &KNOBS, "filter1.cutoff"),
        }
    });
    // Looking at an empty curve does not make one.
    while x.banks.last().is_some_and(|b| *b == Bank::default()) {
        x.banks.pop();
    }
    ui.data_mut(|d| d.insert_temp(id, look));
}

/// What concerns the whole effect.
fn whole(ui: &mut Ui, owner: Owner, x: &mut EqFilter, tab: Tab) {
    cards(ui, &[1.0], |ui, _| {
        let wide = ui.available_width();
        let both = std::cell::RefCell::new(&mut *x);
        beside(ui, (wide - 640.0).clamp(300.0, 420.0), |ui| cells(ui, Form::Field, 3, |ui, i| {
            let (k, n, f) = [("input", "Volume in", dbs as fn(f32) -> String), ("level", "Volume out", dbs), ("mix", "Mix", pct)][i];
            knob(ui, owner, &mut both.borrow_mut(), k, n, f);
        }), |ui| {
            let x = &mut **both.borrow_mut();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.set_min_height(34.0);
                ui.spacing_mut().item_spacing.x = 12.0;
                if tab == Tab::Curve {
                    if let Some(c) = face::characters(ui, Some(x.sound.whole.curve_character), "What it raises") {
                        x.sound.whole.curve_character = c;
                    }
                } else {
                    character(ui, x, "Character");
                }
                // Inside an instrument nothing evens out the wait that these two cause.
                if !matches!(owner, Owner::Inner(..)) {
                    check(ui, &mut x.sound.whole.linear, "Linear").on_hover_text("Shifts no frequency in time, for a finished mix. The sound comes about 0.09 seconds later, which the app evens out while the song plays. Leave it off while you play live");
                    check(ui, &mut x.sound.whole.fine, "Fine").on_hover_text("Works at twice the sample rate. More exact above 10 kHz and cleaner distortion, for about twice the computer power");
                }
            });
        });
    });
    macros(ui, owner, &mut x.motion, true);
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
        p.rect_filled(self.r, ROUND, EDGE);
    }
    /// The scale, over the sound.
    fn scale(&self, p: &Painter) {
        let faint = Stroke::new(1.0, TEXT.gamma_multiply(0.16));
        for (hz, name) in [(50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1000.0, "1k"), (2000.0, "2k"), (5000.0, "5k"), (10000.0, "10k")] {
            p.vline(self.x(hz), self.r.y_range(), faint);
            p.text(pos2(self.x(hz) + 5.0, self.r.top() + 6.0), Align2::LEFT_TOP, name, FontId::proportional(12.0), DIM);
        }
        for db in [-0.5, 0.0, 0.5] {
            let v = db * self.top;
            p.hline(self.r.x_range(), self.y(v), faint);
            if v != 0.0 {
                p.text(pos2(self.r.left() + 8.0, self.y(v) - 3.0), Align2::LEFT_BOTTOM, format!("{v:+.0}"), FontId::proportional(12.0), DIM);
            }
        }
    }
    /// What the curve adds and takes, in the color of the plugin.
    fn fill(&self, p: &Painter, f: impl Fn(f32) -> f32, c: Color32) {
        let n = (self.r.width() / 3.0) as usize;
        let line: Vec<Pos2> = (0..=n).map(|i| {
            let x = self.r.left() + self.r.width() * i as f32 / n as f32;
            pos2(x, self.y(f(self.hz(x))).clamp(self.r.top(), self.r.bottom()))
        }).collect();
        face::fill_to(p, &line, |_| self.y(0.0), c);
    }
    /// The curve that counts, readable on any ground.
    fn main(&self, p: &Painter, f: impl Fn(f32) -> f32) {
        self.line(p, &f, Stroke::new(7.0, INK));
        self.line(p, &f, Stroke::new(3.5, TEXT));
    }
    fn line(&self, p: &Painter, f: impl Fn(f32) -> f32, s: Stroke) {
        let n = (self.r.width() / 1.5) as usize;
        let at = |i: usize| {
            let x = self.r.left() + self.r.width() * i as f32 / n as f32;
            pos2(x, self.y(f(self.hz(x))).clamp(self.r.top() - 4.0, self.r.bottom() + 4.0))
        };
        p.add(epaint::Shape::line((0..=n).map(at).collect(), s));
    }
    /// The sound as it plays: the way it comes out in color, and what was taken from it in grey. Says whether there is any.
    fn sound(&self, p: &Painter, s: &Sound, c: Color32) -> bool {
        if s.after.iter().chain(&s.before).all(|v| *v < -90.0) {
            return false;
        }
        let shape = |list: &[f32]| -> Vec<Pos2> {
            (0..=(POINTS - 1) * 6).map(|i| {
                let (k, t) = (i / 6, (i % 6) as f32 / 6.0);
                let (a, b) = (list[k], list[(k + 1).min(POINTS - 1)]);
                let v = a + (b - a) * (0.5 - 0.5 * (t * std::f32::consts::PI).cos());
                let high = ((v + 72.0) / 72.0).clamp(0.0, 1.0) * self.r.height() * 0.9;
                pos2(self.r.left() + self.r.width() * i as f32 / ((POINTS - 1) * 6) as f32, self.r.bottom() - high)
            }).collect()
        };
        let before = shape(&s.before);
        face::fill_to(p, &before, |_| self.r.bottom(), RAISED);
        face::fill_to(p, &shape(&s.after), |_| self.r.bottom(), c);
        p.add(epaint::Shape::line(before, Stroke::new(1.5, INK.gamma_multiply(0.45))));
        true
    }
}
fn graph(ui: &mut Ui, top: f32) -> (Graph, Response) {
    let high = face::tall(ui, 200.0);
    let (r, c) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::click_and_drag());
    face::picture_ends(ui, r.bottom());
    (Graph { r, top }, c)
}
/// A band or a filter in the row of eight: its number and kind, how it bends the sound, and two values.
#[allow(clippy::too_many_arguments)]
fn eighth(ui: &mut Ui, r: Rect, i: usize, now: bool, on: bool, works: bool, name: &str, lines: [String; 2], f: impl Fn(f32) -> f32) -> bool {
    let c = ui.interact(r, ui.scope_id().with(("eighth", i)), Sense::click());
    let tint = color(ui);
    let p = ui.painter_at(r);
    p.rect_filled(r, ROUND, if now { RAISED } else if c.hovered() { BAR_FILL } else { PANEL });
    let dim = |c: Color32| if on { c } else { c.gamma_multiply(0.45) };
    let mut job = text::LayoutJob::single_section(format!("{}  {name}", i + 1), TextFormat::simple(bold(12.5), dim(TEXT)));
    job.wrap = text::TextWrapping::truncate_at_width(r.width() - 48.0);
    let g = p.layout_job(job);
    p.galley(r.min + vec2(11.0, 7.0), g, TEXT);
    p.text(r.min + vec2(11.0, 25.0), Align2::LEFT_TOP, &lines[0], FontId::proportional(12.5), dim(TEXT));
    p.text(r.min + vec2(11.0, 42.0), Align2::LEFT_TOP, &lines[1], FontId::proportional(12.5), dim(DIM));
    let a = Rect::from_min_size(pos2(r.right() - 32.0, r.top() + 9.0), vec2(22.0, 12.0));
    let line = (0..=22).map(|i| pos2(a.left() + i as f32, a.center().y - f(i as f32 / 22.0).clamp(-1.0, 1.0) * a.height() / 2.0));
    p.add(epaint::Shape::line(line.collect(), Stroke::new(2.0, dim(if works { tint } else { DIM }))));
    c.widget_info(|| WidgetInfo::selected(Role::Button, true, now, format!("{} {name}", i + 1)));
    c.clicked()
}
fn row_of(ui: &mut Ui) -> Vec<Rect> {
    let per = if ui.available_width() < 860.0 { 4 } else { 8 };
    face::slots(ui, 8, per, 64.0, 4.0)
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
        (0..BANDS).filter(|i| x.sound.curve[*i].on).min_by(|a, b| far(a).total_cmp(&far(b))).filter(|i| far(i) < 18.0)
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
    let rolled = ui.input(|i| i.smooth_scroll_delta().y);
    if c.hovered() && rolled != 0.0 && ui.input(|i| i.modifiers.alt) {
        b.q = (b.q * (rolled * 0.01).exp()).clamp(0.1, 40.0);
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
    let tint = color(ui);
    g.paper(&p);
    let plays = g.sound(&p, sound, tint);
    g.scale(&p);
    let bands = x.sound.curve;
    let rate = if x.sound.whole.fine { RATE * 2.0 } else { RATE };
    // One line for each part of the stereo sound that has bands of its own.
    let sides: Vec<Side> = Side::ALL.iter().copied().filter(|s| *s != Side::Both && bands.iter().any(|b| b.works() && b.side == *s)).collect();
    let sum = |hz: f32, side: Side| bands.iter().filter(|b| b.side == Side::Both || b.side == side).map(|b| band_gain(b, hz, rate)).sum::<f32>();
    let mut names = vec![];
    for s in &sides {
        g.line(&p, |hz| sum(hz, *s), Stroke::new(4.0, INK));
        g.line(&p, |hz| sum(hz, *s), Stroke::new(1.5, TEXT));
        names.push(s.label());
    }
    if !plays {
        g.fill(&p, |hz| sum(hz, Side::Both), tint);
    }
    g.main(&p, |hz| sum(hz, Side::Both));
    for (i, b) in bands.iter().enumerate().filter(|(_, b)| b.on) {
        let q = place(b);
        let now = i == look.band;
        p.circle(q, if now { 13.0 } else { 12.0 }, if now { TEXT } else if b.works() { INK } else { CAP }, Stroke::new(1.5, TEXT));
        p.text(q, Align2::CENTER_CENTER, i + 1, bold(12.0), if now { INK } else { TEXT });
    }
    c.on_hover_text(key_names("Drag a number to move its band, Shift for fine moves. Double-click an empty place for a new band, and a number to flatten it. Right-click for its kind, Alt and scroll for how narrow it is"));
    if !names.is_empty() {
        p.text(g.r.right_bottom() - vec2(12.0, 8.0), Align2::RIGHT_BOTTOM, format!("Thin lines: {}", names.join(", ").to_lowercase()), FontId::proportional(12.0), TEXT);
    }
    face::trim(&p, g.r);
    for (i, r) in row_of(ui).into_iter().enumerate() {
        let b = bands[i];
        let lines = [hz(b.freq), if b.kind.has_gain() { dbs(b.gain) } else { String::new() }];
        // The kind is shown as it would be with a gain of its own.
        let mut like = CurveBand { freq: 632.0, gain: if b.kind == CurveKind::Bell { 9.0 } else { 12.0 }, on: true, q: if b.kind == CurveKind::Bell { 0.9 } else { 0.7 }, ..b };
        if b.gain < 0.0 {
            like.gain = -like.gain;
        }
        let shape = |t: f32| if b.kind == CurveKind::Phase { (t * std::f32::consts::TAU).sin() * 0.7 } else {
            let v = band_gain(&like, 20.0 * 1000f32.powf(t), RATE);
            if b.kind.has_gain() { v / 6.0 - like.gain.signum() } else { (v / 9.0 + 1.0).max(-1.0) }
        };
        if eighth(ui, r, i, i == look.band, b.on, b.works(), b.kind.label(), lines, shape) {
            look.band = i;
        }
    }
    let i = look.band;
    let head = format!("curve{}.", i + 1);
    cards(ui, &[1.0, 1.1], |ui, n| {
        let both = std::cell::RefCell::new(&mut *x);
        if n == 0 {
            title(ui, &format!("Band {}", i + 1));
            beside(ui, 256.0, |ui| {
                let b = &mut both.borrow_mut().sound.curve[i];
                ui.horizontal(|ui| {
                    choose(ui, "kind", &mut b.kind, CurveKind::ALL, CurveKind::label);
                    check(ui, &mut b.on, "On");
                });
                ui.horizontal(|ui| {
                    choose(ui, "slope", &mut b.slope, Slope::ALL, Slope::label);
                    ui.spacing_mut().combo_width = 112.0;
                    choose(ui, "side", &mut b.side, Side::ALL, Side::label);
                });
            }, |ui| {
                ui.add_space(12.0);
                cells(ui, Form::Field, 3, |ui, i| {
                    let (k, n, f) = [("freq", "Frequency", hz as fn(f32) -> String), ("gain", "Gain", dbs), ("q", "Narrow", narrow)][i];
                    knob(ui, owner, &mut both.borrow_mut(), &format!("{head}{k}"), n, f);
                });
            });
        } else {
            title(ui, "Split: bass, middle and treble apart");
            beside(ui, 134.0, |ui| {
                let s = &mut both.borrow_mut().sound.split;
                check(ui, &mut s.on, "On");
                choose(ui, "listen", &mut s.listen, Listen::ALL, Listen::label);
            }, |ui| {
                ui.add_space(12.0);
                let x = &mut **both.borrow_mut();
                let on = x.sound.split.on;
                cells(ui, Form::Field, 5, |ui, i| {
                    let (k, n, f) = [("low_level", "Bass", level_db as fn(f32) -> String), ("low", "Ends at", hz), ("middle_level", "Middle", level_db), ("high", "Treble from", hz), ("high_level", "Treble", level_db)][i];
                    turn(ui, owner, x, &format!("split.{k}"), n, f, on);
                });
            });
        }
    });
}

fn draw(ui: &mut Ui, owner: Owner, x: &mut EqFilter, look: &mut Look, sound: &Sound) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let tint = color(ui);
        for n in (0..=BANKS).map(|n| (n + 1) % (BANKS + 1)) {
            let now = look.bank == n;
            let used = if n == 0 { x.base != Bank::default() } else { x.banks.get(n - 1).is_some_and(|b| *b != Bank::default()) };
            let name = if n == 0 { "Always".into() } else { format!("Curve {n}") };
            let ink = if now || used { INK } else { TEXT };
            let b = Button::new(RichText::new(name).font(bold(13.0)).color(ink)).min_size(vec2(84.0, 34.0)).corner_radius(ROUND);
            let b = b.fill(if now { ACCENT } else if used { tint } else { PANEL });
            let tip = if n == 0 { "A curve that is added to whichever of the eight is in use" } else { "Colored once something is drawn on it" };
            if ui.add(b).on_hover_text(tip).clicked() {
                look.bank = n;
                if n > 0 {
                    x.sound.draw.bank = n as f32;
                }
            }
        }
        ui.add_space(12.0);
        if let Some(p) = segments(ui, Some(look.pen), &[Pen::Volume, Pen::Pan, Pen::Lock], |p| match p {
            Pen::Volume => "Volume",
            Pen::Pan => "Left and right",
            Pen::Lock => "Lock",
        }) {
            look.pen = p;
        }
        ui.add_space(6.0);
        check(ui, &mut look.line, "Straight line").on_hover_text("Draw a line from where you press to where you let go");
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
    let tint = color(ui);
    g.paper(&p);
    g.sound(&p, sound, BAR_FILL);
    g.scale(&p);
    let zero = g.r.center().y;
    for i in 0..POINTS {
        let v = if look.pen == Pen::Pan { bank.pan[i] * g.top } else { bank.volume[i] };
        let at = g.r.left() + i as f32 * wide;
        let bar = Rect::from_two_pos(pos2(at - wide * 0.4, zero), pos2(at + wide * 0.4, g.y(v)));
        p.rect_filled(bar, 3.0, if bank.lock[i] { CAP } else { tint });
        if bank.lock[i] {
            p.circle(pos2(at, g.y(v)), 5.0, TEXT, Stroke::new(1.5, INK));
        }
    }
    let hover = c.hover_pos().map(of).map(|(i, _)| format!("{}: {}, {}\n", hz(point_hz(i as f32)), dbs(bank.volume[i]), pan(bank.pan[i])));
    c.on_hover_text(format!("{}Drag to draw. Up is louder, or right. Points that are locked are grey and stay", hover.unwrap_or_default()));
    if look.pen != Pen::Pan {
        // What really sounds, with the blend, the shift and the curve that is always added.
        let all = drawn(x, &x.sound.draw);
        for (c, s) in all.iter().zip([3.5, 1.5]).take(if all[0] == all[1] { 1 } else { 2 }) {
            let pts: Vec<Pos2> = (0..POINTS).map(|i| pos2(g.r.left() + i as f32 * wide, g.y(c[i] as f32))).collect();
            p.add(epaint::Shape::line(pts.clone(), Stroke::new(s + 3.5, INK)));
            p.add(epaint::Shape::line(pts, Stroke::new(s, TEXT)));
        }
    }
    face::trim(&p, g.r);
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
    cards(ui, &[1.0], |ui, _| {
        title(ui, "Drawn curve");
        cells(ui, Form::Field, 5, |ui, i| {
            let (k, n, f) = [
                ("bank", "Which curve", (|v| format!("{v:.2}")) as fn(f32) -> String), ("mix", "Strength", signed_pct), ("shift", "Shift", thirds), ("width", "Roundness", pct), ("smooth", "Glides in", secs),
            ][i];
            knob(ui, owner, x, &format!("draw.{k}"), n, f);
        });
    });
}

fn filters(ui: &mut Ui, owner: Owner, x: &mut EqFilter, look: &mut Look, sound: &Sound) {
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
    let tint = color(ui);
    g.paper(&p);
    let plays = g.sound(&p, sound, tint);
    g.scale(&p);
    let u = x.sound.filter[i];
    if !plays && u.on {
        g.fill(&p, |hz| unit_gain(&u, hz, RATE), tint);
    }
    for (j, u) in x.sound.filter.iter().enumerate().filter(|(j, u)| u.on && *j != i) {
        g.line(&p, |hz| unit_gain(u, hz, RATE), Stroke::new(1.5, DIM));
        p.text(pos2(g.x(u.cutoff), g.r.top() + 24.0), Align2::CENTER_TOP, j + 1, bold(12.0), TEXT);
    }
    if u.on {
        g.main(&p, |hz| unit_gain(&u, hz, RATE));
    } else {
        g.line(&p, |hz| unit_gain(&u, hz, RATE), Stroke::new(2.0, LINE_BAR));
    }
    face::trim(&p, g.r);
    c.on_hover_text(if u.kind.has_level() { "Drag for the frequency and the gain" } else { "Drag across for the frequency, up for the resonance" });
    for (j, r) in row_of(ui).into_iter().enumerate() {
        let u = x.sound.filter[j];
        let how = match u.route {
            Route::Row => "in a row",
            Route::Side => "side by side",
            Route::Fed => "only from before",
        };
        if eighth(ui, r, j, j == i, u.on, u.on, u.kind.label(), [hz(u.cutoff), if u.on { how.into() } else { "off".into() }], |t| unit_gain(&u, 20.0 * 1000f32.powf(t), RATE) / 18.0) {
            look.unit = j;
        }
    }
    let used = move |u: &crate::eqfilter::Unit| {
        let mut list: Vec<(&str, &str, fn(f32) -> String)> = vec![("cutoff", "Cutoff", hz), ("resonance", if u.kind == UnitKind::Comb { "Ring" } else { "Resonance" }, pct)];
        if u.kind.has_level() {
            list.push(("gain", "Gain", dbs));
        }
        if u.kind == UnitKind::Mix {
            list.extend([("low", "Below", signed_pct as fn(f32) -> String), ("band", "Around", signed_pct), ("high", "Above", signed_pct)]);
        }
        if u.kind == UnitKind::Vowel {
            list.push(("vowel", "Vowel", vowel));
        }
        list
    };
    let dials = |ui: &mut Ui, x: &mut EqFilter, list: &[(&str, &str, fn(f32) -> String)]| cells(ui, Form::Dial(56.0), list.len(), |ui, i| {
        let (k, label, f) = list[i];
        knob(ui, owner, x, &format!("filter{n}.{k}"), label, f);
    });
    cards(ui, &[1.5, 1.0, 0.7], |ui, part| match part {
        0 => {
            title_on(ui, &mut x.sound.filter[i].on, &format!("Filter {n}"));
            let list = used(&x.sound.filter[i]);
            let both = std::cell::RefCell::new(&mut *x);
            beside(ui, 226.0, |ui| {
                let u = &mut both.borrow_mut().sound.filter[i];
                ui.spacing_mut().combo_width = 108.0;
                ui.horizontal(|ui| {
                    named(ui, "Kind", |ui| choose(ui, "kind", &mut u.kind, UnitKind::ALL, UnitKind::label));
                    let steep = !matches!(u.kind, UnitKind::Ladder | UnitKind::Comb | UnitKind::Vowel);
                    named(ui, "How steep", |ui| ui.add_enabled_ui(steep, |ui| choose(ui, "slope", &mut u.slope, Slope::ALL, Slope::label)));
                });
                ui.horizontal(|ui| {
                    named(ui, "Character", |ui| choose(ui, "character", &mut u.character, Character::ALL, Character::label));
                    named(ui, "How it joins", |ui| choose(ui, "route", &mut u.route, Route::ALL, Route::label));
                });
            }, |ui| dials(ui, &mut both.borrow_mut(), &list));
        }
        1 => {
            title(ui, "In and out");
            dials(ui, x, &[("input", "Volume in", level_db), ("level", "Volume out", level_db), ("pan", "Left, right", pan), ("next", "Into the next", signed_pct)]);
        }
        _ => {
            title(ui, "Distortion");
            dials(ui, x, &[("drive", "Strength", dbs), ("drive_mix", "Mix", pct)]);
            check(ui, &mut x.sound.filter[i].drive_after, "After the filter");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eqfilter::{EqSound, linkable};

    #[test]
    fn every_name_is_a_knob() {
        let mut s = EqSound::default();
        for (i, (k, n)) in KNOBS.iter().enumerate() {
            assert!(s.knob(k).is_some() && linkable(k), "{k}");
            assert!(KNOBS[..i].iter().all(|o| o.1 != *n), "{n}");
        }
    }
}
