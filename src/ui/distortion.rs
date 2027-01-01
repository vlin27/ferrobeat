//! Distortion on the screen, one tab at a time.

use super::face::{self, Form, beside, cards, cards_in, check, named, note, segments, title, title_on};
use super::large::{character, header, level_db, look_id, signed_pct, take_link, turn, turns};
use super::moves::{Named, macros, movement, numbers, sketch};
use super::widgets::*;
use super::*;
use crate::bass::Character;
use crate::distortion::*;
use crate::dsp::db;
use crate::dsp::distortion::{Table, picture, plain};
use crate::sounds::Filter;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Main,
    Tone,
    Digital,
    Pedals,
    Amp,
    Movement,
}
/// What the screen remembers of one effect.
#[derive(Clone, Copy, Default)]
struct Look {
    tab: Tab,
    stage: usize,
    /// Whether the lower half of the drawn curve is shown.
    lower: bool,
}
type Fmt = fn(f32) -> String;

fn volts(v: f32) -> String {
    format!("{v:.0} bit")
}
fn metres(v: f32) -> String {
    if v < 1.0 { format!("{:.0} cm", v * 100.0) } else { format!("{v:.1} m") }
}
fn ratio(v: f32) -> String {
    format!("{v:.1}:1")
}

/// Every knob that a link may turn, by the name people see.
static KNOBS: LazyLock<Vec<Named>> = LazyLock::new(|| {
    let mut out: Vec<Named> = vec![];
    let mut put = |k: String, n: String| out.push((k, n));
    for i in 1..=STAGES {
        for (k, n) in [
            ("drive", "drive"), ("threshold", "threshold"), ("bias", "bias"), ("tone", "tone"), ("mix", "mix"), ("level", "volume"),
        ] {
            put(format!("drive{i}.{k}"), format!("Stage {i}: {n}"));
        }
    }
    for (head, name, list) in [
        ("", "", &[("input", "Volume in"), ("level", "Volume out"), ("mix", "Mix")][..]),
        ("before.", "Before: ", &[("low_cut", "low cut"), ("high_cut", "high cut"), ("bass", "bass"), ("bass_from", "bass from"), ("treble", "treble"), ("treble_from", "treble from")]),
        ("bands.", "Clean parts: ", &[("low", "below"), ("high", "above"), ("low_level", "bass"), ("high_level", "treble")]),
        ("lift.", "Bass lift: ", &[("from", "from"), ("amount", "overtones"), ("colour", "colour"), ("top", "highest"), ("keep", "low bass kept")]),
        ("digital.", "Digital: ", &[("bits", "bits"), ("rate", "rate"), ("jitter", "unevenness"), ("errors", "errors"), ("punch", "holding"), ("punch_keep", "passes for"), ("punch_hold", "holds for"), ("mix", "mix")]),
        ("filter.", "Filter: ", &[("cutoff", "cutoff"), ("resonance", "resonance")]),
        ("amp.", "Amplifier: ", &[("gain", "gain"), ("bass", "bass"), ("middle", "middle"), ("treble", "treble"), ("presence", "presence"), ("power", "power")]),
        ("cabinet.", "Speaker: ", &[("size", "size"), ("edge", "microphone"), ("distance", "distance"), ("mix", "mix")]),
        ("after.", "After: ", &[("low_cut", "low cut"), ("high_cut", "high cut")]),
    ] {
        for (k, n) in list {
            put(format!("{head}{k}"), format!("{name}{n}"));
        }
    }
    for i in 1..=PEDALS {
        for (k, n) in [
            ("drive", "drive"), ("rate", "speed"), ("depth", "depth"), ("freq", "frequency"), ("feedback", "feedback"), ("time", "time"), ("decay", "length"),
            ("threshold", "threshold"), ("pitch", "pitch"), ("shake", "shake"), ("swing", "swing"), ("mix", "mix"), ("level", "volume"),
        ] {
            put(format!("pedal{i}.{k}"), format!("Pedal {i}: {n}"));
        }
    }
    for i in 1..=8 {
        put(format!("sliders.b{i}"), format!("Slider: {}", hz(SLIDERS[i - 1])));
    }
    out
});

fn knobs(ui: &mut Ui, form: Form, owner: Owner, x: &mut Distortion, head: &str, list: &[(&str, &str, Fmt)]) {
    turns(ui, form, owner, x, head, list);
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut Distortion) {
    let id = look_id(owner);
    let mut look = ui.data(|d| d.get_temp::<Look>(id)).unwrap_or_default();
    take_link(ui, owner, &mut x.motion);
    face::dress(ui, face::DISTORTION);
    let about = header(ui, owner, x, id, face::DISTORTION);
    face::tabs(ui, &mut look.tab, &[
        (Tab::Main, "Main", "Three stages of distortion, each with its own curve"),
        (Tab::Tone, "Tone and parts", "What is louder before the distortion, and which part of the sound it works on"),
        (Tab::Digital, "Digital", "The damage of early samplers, games and broken files, and a filter"),
        (Tab::Pedals, "Pedals", "Five pedals, as a guitarist has them on the floor"),
        (Tab::Amp, "Amplifier", "An amplifier, its speaker box, and tone sliders"),
        (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad"),
    ], |ui| {
        character(ui, x, "Character");
        check(ui, &mut x.sound.whole.centre, "Centred").on_hover_text("Takes out the constant shift that uneven distortion leaves in the wave");
        // Inside an instrument nothing evens out the wait that this causes.
        if !matches!(owner, Owner::Inner(..)) {
            ui.spacing_mut().combo_width = 84.0;
            choose(ui, "quality", &mut x.sound.whole.quality, Quality::ALL, Quality::label);
            ui.label(RichText::new("Quality").color(DIM)).on_hover_text("How much finer than the song the distortion is worked out. More is cleaner in the treble and takes more computer power");
        }
    });
    face::page(ui, look.tab as u8, matches!(owner, Owner::Inner(..)), |ui| match look.tab {
        Tab::Main => main(ui, owner, x, &mut look, about),
        Tab::Tone => tone(ui, owner, x),
        Tab::Digital => digital(ui, owner, x),
        Tab::Pedals => pedals(ui, owner, x),
        Tab::Amp => amp(ui, owner, x),
        Tab::Movement => movement(ui, owner, &mut x.motion, &KNOBS, "drive1.drive"),
    });
    ui.data_mut(|d| d.insert_temp(id, look));
}

/// A bass note to show what happens to it, `t` from 0 to 1.
fn example(t: f64) -> f64 {
    let a = t * std::f64::consts::TAU * 24.0;
    let loud = (1.0 - (-t * 60.0).exp()) * (0.62 + 0.38 * (-(t * 2.0).fract() * 3.0).exp());
    loud * (a.sin() * 0.82 + (a * 3.0).sin() * 0.16)
}

fn main(ui: &mut Ui, owner: Owner, x: &mut Distortion, look: &mut Look, about: &str) {
    let n = look.stage + 1;
    let mut table = Table::new();
    table.make(&x.curve);
    let high = face::tall(ui, 190.0);
    let c = face::color(ui);
    let at = face::places(ui, high, &[(ui.available_width() * 0.22).clamp(160.0, 268.0), 0.0]);
    let r = at[0];
    face::picture_ends(ui, r.bottom());

    // How the chosen stage bends the wave: what goes in from left to right, what comes out upwards.
    let (resp, p) = face::plate(ui, r, "bend", c);
    let faint = Stroke::new(1.0, INK.gamma_multiply(0.3));
    p.hline(r.x_range(), r.center().y, faint);
    p.vline(r.center().x, r.y_range(), faint);
    p.add(epaint::Shape::dashed_line(&[r.left_bottom(), r.right_top()], faint, 5.0, 5.0));
    let s = x.sound.drive[look.stage];
    let wide = r.width() as usize;
    let line = (0..=wide).map(|i| {
        let y = picture(&s, i as f64 / wide as f64 * 2.0 - 1.0, &table).clamp(-1.0, 1.0) as f32;
        pos2(r.left() + i as f32, r.center().y - y * (r.height() / 2.0 - 6.0))
    });
    p.add(epaint::Shape::line(line.collect(), Stroke::new(5.0, if s.on { INK } else { INK.gamma_multiply(0.4) })));
    note(&p, r.min + vec2(12.0, 8.0), Align2::LEFT_TOP, "Out");
    note(&p, r.max - vec2(12.0, 8.0), Align2::RIGHT_BOTTOM, "In");
    face::trim(&p, r);
    resp.on_hover_text("What goes in, from left to right, and what comes out, upwards. The dashed line changes nothing");

    // A note before and after all stages.
    let r = at[1];
    let (resp, p) = face::plate(ui, r, "note", c);
    let (mid, tall) = (r.center().y, r.height() * 0.41);
    let w = x.sound.whole;
    let through = |u: f64| {
        let u = u * db(w.input) as f64;
        let (mut y, mut any) = (u, false);
        for s in x.sound.drive.iter().filter(|s| s.on) {
            y = if s.way == Way::Side && any { y + picture(s, u, &table) } else { picture(s, y, &table) };
            any = true;
        }
        y
    };
    let columns = r.width() as usize;
    let fine = 4;
    let dry: Vec<f32> = (0..columns * fine).map(|i| example(i as f64 / (columns * fine) as f64) as f32).collect();
    let mut wet: Vec<f32> = dry.iter().map(|v| through(*v as f64) as f32).collect();
    let power = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>().sqrt();
    let even = if w.even { power(&dry) / power(&wet).max(1e-6) } else { 1.0 } * db(w.level);
    for (y, d) in wet.iter_mut().zip(&dry) {
        *y = (d + (*y * even - d) * w.mix).clamp(-1.2, 1.2);
    }
    face::swing(&p, r, mid, tall, &face::reach(&dry, columns), INK.gamma_multiply(0.2));
    face::swing(&p, r, mid, tall, &face::reach(&wet, columns), INK);
    let t = &mut x.sound.drive[look.stage].threshold;
    let resp = resp.on_hover_cursor(CursorIcon::ResizeVertical).on_hover_text("A bass note after all stages, and pale behind it as it was. Drag the lines: the sound of this stage cannot go over them");
    if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
        *t = (20.0 * ((q.y - mid).abs() / tall).max(1e-3).log10()).clamp(-48.0, 0.0);
    }
    let y = db(*t) * tall;
    for y in [mid - y, mid + y] {
        p.hline(r.x_range(), y, Stroke::new(2.5, TEXT));
    }
    // Below the line where they would cross.
    let top = if mid - y < r.top() + 28.0 { (mid - y + 6.0).max(r.top() + 8.0) } else { r.top() + 8.0 };
    note(&p, pos2(r.left() + 14.0, top), Align2::LEFT_TOP, about);
    face::tag(&p, pos2(r.right() - 12.0, mid - y + 5.0), Align2::RIGHT_TOP, format!("Threshold {}", dbs(*t)));
    face::trim(&p, r);

    // The kinds of distortion, each with its curve.
    let per = if ui.available_width() < 760.0 { 5 } else { 10 };
    let kind = &mut x.sound.drive[look.stage].kind;
    for (k, r) in Dirt::ALL.iter().zip(face::slots(ui, 10, per, 58.0, 4.0)) {
        let (c, ink) = face::tile(ui, r, ui.scope_id().with(("kind", k.label())), *kind == *k);
        let p = ui.painter();
        p.text(pos2(r.center().x, r.bottom() - 8.0), Align2::CENTER_BOTTOM, if *k == Dirt::Drawn { "Drawn" } else { k.label() }, bold(12.5), ink);
        let a = Rect::from_center_size(pos2(r.center().x, r.top() + 20.0), vec2(34.0, 22.0));
        let push = match k {
            Dirt::Fold | Dirt::Sine => 6.0,
            Dirt::Rectify | Dirt::Drawn => 1.0,
            _ => 2.4,
        };
        let v: Vec<f32> = (0..=68).map(|i| plain(*k, (i as f64 / 34.0 - 1.0) * push, &table) as f32).collect();
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |m, v| (m.0.min(*v), m.1.max(*v)));
        let line = v.iter().enumerate().map(|(i, v)| pos2(a.left() + i as f32 / 2.0, a.bottom() - (v - lo) / (hi - lo).max(0.01) * a.height()));
        p.add(epaint::Shape::line(line.collect(), Stroke::new(1.8, ink)));
        c.widget_info(|| WidgetInfo::selected(Role::Button, true, *kind == *k, k.label()));
        if c.clicked() {
            *kind = *k;
        }
    }

    let head = format!("drive{n}.");
    cards(ui, &[0.16, 1.0, 0.24], |ui, i| match i {
        0 => {
            title(ui, "Stage");
            let s = &mut x.sound.drive;
            ui.horizontal(|ui| numbers(ui, &mut look.stage, STAGES, |i| s[i].on));
            let s = &mut s[n - 1];
            check(ui, &mut s.on, "On");
            ui.spacing_mut().combo_width = ui.available_width();
            if n > 1 {
                choose(ui, "way", &mut s.way, Way::ALL, Way::label);
            }
            choose(ui, "character", &mut s.character, Character::ALL, Character::label);
        }
        1 => {
            let both = std::cell::RefCell::new(&mut *x);
            beside(ui, 136.0, |ui| {
                knobs(ui, Form::Dial(104.0), owner, &mut both.borrow_mut(), &head, &[("drive", "Drive", dbs)]);
            }, |ui| {
                ui.add_space(20.0);
                knobs(ui, Form::Dial(70.0), owner, &mut both.borrow_mut(), &head, &[
                    ("threshold", "Threshold", dbs), ("bias", "Lean", signed_pct), ("tone", "High cut", hz), ("mix", "Mix of the stage", pct), ("level", "Its volume", level_db),
                ]);
            });
        }
        _ => {
            title(ui, "Whole effect");
            knobs(ui, Form::Dial(42.0), owner, x, "", &[("input", "In", dbs), ("level", "Out", dbs), ("mix", "Mix", pct)]);
            ui.spacing_mut().item_spacing.y = 2.0;
            check(ui, &mut x.sound.whole.even, "Keeps it as loud").on_hover_text("Keeps it as loud as before, whatever you turn, so that you hear only the change of tone");
            check(ui, &mut x.sound.drive[n - 1].boost, "Boost, 100 times").on_hover_text("Pushes 40 dB harder, for a single, thin sound");
        }
    });
    if x.sound.drive.iter().any(|d| d.kind == Dirt::Drawn) {
        cards(ui, &[1.0], |ui, _| {
            title(ui, "Drawn curve: what goes in, from left to right, and what comes out, upwards");
            let both = std::cell::RefCell::new((&mut *x, &mut *look));
            beside(ui, 160.0, |ui| {
                let (x, look) = &mut *both.borrow_mut();
                let mut two = x.curve.down.is_some();
                if check(ui, &mut two, "Two halves").on_hover_text("The upper and the lower half of the wave get a curve each").changed() {
                    x.curve.down = two.then(|| x.curve.up.clone());
                    look.lower &= two;
                }
                if two && let Some(l) = segments(ui, Some(look.lower), &[false, true], |l| if l { "Lower" } else { "Upper" }) {
                    look.lower = l;
                }
                ui.add(Slider::new(&mut x.curve.smooth, 0.0..=1.0).show_value(false).text("round"));
            }, |ui| {
                let (x, look) = &mut *both.borrow_mut();
                let d = if look.lower { x.curve.down.get_or_insert_with(straight) } else { &mut x.curve.up };
                let wide = ui.available_width().min(560.0);
                sketch(ui, d, straight(), 150.0, wide);
            });
        });
    }
    macros(ui, owner, &mut x.motion, true);
}

fn tone(ui: &mut Ui, owner: Owner, x: &mut Distortion) {
    cards(ui, &[1.0, 0.36], |ui, i| {
        if i == 0 {
            title(ui, "Before: what is louder here distorts more");
            knobs(ui, Form::Dial(56.0), owner, x, "before.", &[
                ("low_cut", "Low cut", hz), ("bass", "Bass", dbs), ("bass_from", "Bass up to", hz), ("treble", "Treble", dbs), ("treble_from", "Treble from", hz), ("high_cut", "High cut", hz),
            ]);
        } else {
            title(ui, "After: takes the harshness off");
            knobs(ui, Form::Dial(56.0), owner, x, "after.", &[("low_cut", "Low cut", hz), ("high_cut", "High cut", hz)]);
        }
    });
    cards(ui, &[1.0], |ui, _| {
        title_on(ui, &mut x.sound.bands.on, "Distort only the middle");
        let high = face::tall(ui, 130.0);
        let wide = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(wide, high), Sense::hover());
        face::picture_ends(ui, r.bottom());
        parts_of(ui, r, &mut x.sound.bands);
        let both = std::cell::RefCell::new(&mut *x);
        beside(ui, wide - 420.0, |ui| {
            knobs(ui, Form::Dial(56.0), owner, &mut both.borrow_mut(), "bands.", &[("low", "Clean below", hz), ("low_level", "Bass volume", level_db), ("high", "Clean above", hz), ("high_level", "Treble volume", level_db)]);
        }, |ui| {
            named(ui, "What you hear", |ui| {
                let hear = &mut both.borrow_mut().sound.bands.hear;
                if let Some(h) = segments(ui, Some(*hear), Heard::ALL, |h| match h {
                    Heard::All => "Everything",
                    Heard::Dirt => "Only the dirt",
                    Heard::Clean => "Only the clean",
                }) {
                    *hear = h;
                }
            });
        });
    });
    cards(ui, &[1.0], |ui, _| {
        title_on(ui, &mut x.sound.lift.on, "Overtones of the bass: lets a phone play it");
        knobs(ui, Form::Dial(56.0), owner, x, "lift.", &[("amount", "Overtones", level_db), ("from", "Made from", hz), ("colour", "Round, nasal", pct), ("top", "Highest", hz), ("keep", "Low bass kept", level_db)]);
    });
}
/// Which part of the sound is distorted: from low at the left to high at the right.
fn parts_of(ui: &mut Ui, r: Rect, b: &mut Bands) {
    let c = face::color(ui);
    let p = ui.painter_at(r);
    p.rect_filled(r, 6.0, EDGE);
    let at = |hz: f32| (hz / 20.0).log(1000.0).clamp(0.0, 1.0);
    let (a, z) = (at(b.low), at(b.high).max(at(b.low)));
    // A usual spectrum, loud in the bass.
    let tall = |t: f32| 0.06 + 0.68 * (-((t - 0.3) / 0.33).powi(2)).exp() + 0.07 * (t * 31.0).sin() * (-t).exp() + 0.03 * (t * 140.0).sin();
    for (from, to, v, ink) in [(0.0, a, db(b.low_level), CAP), (a, z, 1.0, c), (z, 1.0, db(b.high_level), CAP)] {
        let line: Vec<Pos2> = (0..=80).map(|i| {
            let t = from + (to - from) * i as f32 / 80.0;
            pos2(r.left() + t * r.width(), r.bottom() - (tall(t) * v).clamp(0.01, 0.97) * r.height())
        }).collect();
        face::fill_to(&p, &line, |_| r.bottom(), ink);
    }
    for (i, t) in [a, z].into_iter().enumerate() {
        let x = r.left() + t * r.width();
        let grip = ui.interact(Rect::from_x_y_ranges(x - 8.0..=x + 8.0, r.y_range()), ui.scope_id().with(("edge", i)), Sense::drag());
        p.vline(x, r.y_range(), Stroke::new(if grip.hovered() || grip.dragged() { 5.0 } else { 3.0 }, TEXT));
        if let Some(q) = grip.interact_pointer_pos().filter(|_| grip.dragged()) {
            let hz = 20.0 * 1000f32.powf(((q.x - r.left()) / r.width()).clamp(0.0, 1.0));
            if i == 0 { b.low = hz.clamp(20.0, 2000.0) } else { b.high = hz.clamp(200.0, 20000.0) }
        }
        grip.on_hover_cursor(CursorIcon::ResizeHorizontal).on_hover_text(["Where the clean bass ends", "Where the clean treble begins"][i]);
    }
    for (x, align, t) in [(r.left() + 14.0, Align2::LEFT_TOP, "Clean bass"), (r.left() + a * r.width() + 12.0, Align2::LEFT_TOP, "Distorted"), (r.right() - 14.0, Align2::RIGHT_TOP, "Clean treble")] {
        p.text(pos2(x, r.top() + 9.0), align, t, bold(13.0), TEXT);
    }
}

fn digital(ui: &mut Ui, owner: Owner, x: &mut Distortion) {
    let high = face::tall(ui, 150.0);
    let wide = ui.available_width();
    let c = face::color(ui);
    let (r, resp, p) = face::stage(ui, wide, high, c);
    face::picture_ends(ui, r.bottom());
    let d = x.sound.digital;
    let smooth = |t: f32| 0.82 * (t * std::f32::consts::TAU * 2.0).sin() + 0.12 * (t * std::f32::consts::TAU * 10.0 + 1.0).sin();
    let y = |v: f32| r.center().y - v * r.height() * 0.42;
    let n = r.width() as usize;
    let line = |f: &dyn Fn(usize) -> f32| (0..=n).map(|i| pos2(r.left() + i as f32, y(f(i)))).collect::<Vec<_>>();
    p.add(epaint::Shape::line(line(&|i| smooth(i as f32 / n as f32)), Stroke::new(2.0, INK.gamma_multiply(0.4))));
    // Taken so seldom, and rounded so roughly.
    let hold = if d.on { (400.0 / d.rate).min(0.2) * n as f32 } else { 1.0 }.max(1.0);
    let q = 2f32.powf(d.bits.min(16.0) - 1.0);
    let odd = |k: usize| ((k as f32 * 12.9898).sin() * 43758.547).rem_euclid(1.0);
    let hurt = |i: usize| {
        let k = (i as f32 / hold) as usize;
        let late = (odd(k + 9) - 0.5) * d.jitter * hold * if d.on { 1.0 } else { 0.0 };
        let v = smooth(((k as f32 * hold + late) / n as f32).clamp(0.0, 1.0));
        let v = if !d.on { v } else if odd(k + 5) < d.errors * 0.4 { odd(k) * 2.0 - 1.0 } else { (v * q).round() / q };
        let v0 = smooth(i as f32 / n as f32);
        v0 + (v - v0) * if d.on { d.mix } else { 1.0 }
    };
    p.add(epaint::Shape::line(line(&hurt), Stroke::new(3.0, INK)));
    note(&p, r.min + vec2(14.0, 8.0), Align2::LEFT_TOP, "What is left of a smooth wave");
    face::trim(&p, r);
    resp.on_hover_text("The pale line is the wave as it was. The digital damage makes the dark one of it");
    cards(ui, &[1.1, 0.8, 0.8], |ui, i| match i {
        0 => {
            title_on(ui, &mut x.sound.digital.on, "Digital damage");
            knobs(ui, Form::Dial(64.0), owner, x, "digital.", &[("bits", "Bits", volts), ("rate", "Rate", hz), ("jitter", "Uneven", pct), ("errors", "Errors", pct), ("mix", "Mix", pct)]);
            named(ui, "Steps of loudness", |ui| choose(ui, "steps", &mut x.sound.digital.steps, Steps::ALL, Steps::label));
        }
        1 => {
            title(ui, "Holding: freezes short parts");
            knobs(ui, Form::Dial(64.0), owner, x, "digital.", &[("punch", "Strength", pct), ("punch_keep", "Passes for", secs), ("punch_hold", "Holds for", secs)]);
            named(ui, "Length of the held part", |ui| choose(ui, "pair", &mut x.sound.digital.punch_link, Pair::ALL, Pair::label));
        }
        _ => {
            title_on(ui, &mut x.sound.filter.on, "Filter");
            knobs(ui, Form::Dial(64.0), owner, x, "filter.", &[("cutoff", "Cutoff", hz), ("resonance", "Resonance", pct)]);
            let f = &mut x.sound.filter;
            face::line(ui, |ui| {
                ui.spacing_mut().combo_width = 108.0;
                named(ui, "Kind", |ui| choose(ui, "filter", &mut f.kind, Filter::ALL, Filter::label));
                named(ui, "Where", |ui| choose(ui, "place", &mut f.place, Place::ALL, Place::label));
                check(ui, &mut f.steep, "Steep").on_hover_text("Twice as steep");
            });
        }
    });
}

fn pedals(ui: &mut Ui, owner: Owner, x: &mut Distortion) {
    ui.label(RichText::new("The sound runs from pedal 1 to pedal 5. Press the round switch to turn one on.").color(DIM));
    let high = face::tall(ui, 380.0);
    let (deep, on) = (face::deep(ui), x.sound.pedal.map(|p| p.on));
    let top = ui.cursor().top();
    let small = ui.available_width() < 700.0;
    cards_in(ui, &[1.0; PEDALS], high, |i| if on[i] { deep } else { PANEL }, |ui, i| {
        let n = i + 1;
        if on[i] {
            tint(ui, ACCENT);
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(n.to_string()).font(bold(20.0)));
            ui.spacing_mut().combo_width = ui.available_width();
            choose(ui, "pedal", &mut x.sound.pedal[i].kind, Pedal::ALL, Pedal::label);
        });
        ui.add_space(6.0);
        let list: &[(&str, &str, Fmt)] = match x.sound.pedal[i].kind {
            Pedal::Overdrive => &[("drive", "Drive", dbs), ("low_cut", "Low cut", hz), ("low", "Low", dbs), ("middle", "Middle", dbs), ("treble", "Treble", dbs), ("high", "High", dbs), ("high_cut", "High cut", hz)],
            Pedal::Tube => &[("drive", "Drive", dbs), ("low_cut", "Low cut", hz), ("high_cut", "High cut", hz)],
            Pedal::Chorus => &[("rate", "Speed", hz2), ("depth", "Depth", pct), ("mix", "Mix", pct)],
            Pedal::Flanger => &[("rate", "Speed", hz2), ("depth", "Depth", pct), ("feedback", "Feedback", signed_pct), ("high_cut", "High cut", hz), ("mix", "Mix", pct)],
            Pedal::Phaser => &[("rate", "Speed", hz2), ("depth", "Depth", pct), ("freq", "Frequency", hz), ("feedback", "Feedback", signed_pct), ("mix", "Mix", pct)],
            Pedal::Room => &[("decay", "Length", secs), ("low_cut", "Low cut", hz), ("high_cut", "High cut", hz), ("mix", "Mix", pct)],
            Pedal::Echo => &[("time", "Time", secs), ("feedback", "Repeats", signed_pct), ("low_cut", "Low cut", hz), ("high_cut", "High cut", hz), ("mix", "Mix", pct)],
            Pedal::Gate => &[("threshold", "Threshold", dbs), ("attack", "Opens in", secs), ("release", "Closes in", secs)],
            Pedal::Tone => &[("low", "Low", dbs), ("middle", "Middle", dbs), ("treble", "Treble", dbs), ("high", "High", dbs)],
            Pedal::Compressor => &[("threshold", "Threshold", dbs), ("ratio", "Ratio", ratio), ("attack", "Grips in", secs), ("release", "Lets go in", secs)],
            Pedal::Wobble => &[("rate", "Speed", hz2), ("pitch", "Pitch", cents), ("shake", "Volume", pct), ("swing", "Left / right", pct)],
        };
        let list: Vec<_> = list.iter().copied().chain([("level", "Volume", level_db as Fmt)]).collect();
        ui.scope(|ui| {
            if !on[i] {
                ui.set_opacity(0.55);
            }
            knobs(ui, Form::Dial(if list.len() > 6 { 46.0 } else { 58.0 }), owner, x, &format!("pedal{n}."), &list);
        });
        // The switch stands at the foot of the pedal.
        if !small {
            ui.add_space((top + high - 108.0 - ui.cursor().top()).max(0.0));
        }
        let wide = ui.available_width();
        let (r, c) = ui.allocate_exact_size(vec2(wide, 86.0), Sense::click());
        let p = ui.painter();
        let at = pos2(r.center().x, r.top() + 34.0);
        p.circle(at, 27.0, if on[i] { TEXT } else { CAP }, Stroke::new(8.0, if c.hovered() { HOVER } else { RAISED }));
        p.circle_filled(at + vec2(44.0, 0.0), 5.0, if on[i] { TEXT } else { EDGE });
        p.text(r.center_bottom(), Align2::CENTER_BOTTOM, if on[i] { "On" } else { "Off" }, bold(13.0), TEXT);
        c.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on[i], format!("Pedal {n}")));
        if c.clicked() {
            x.sound.pedal[i].on = !on[i];
        }
    });
    face::picture_ends(ui, top + high);
}

fn amp(ui: &mut Ui, owner: Owner, x: &mut Distortion) {
    let (deep, on) = (face::deep(ui), x.sound.amp.on);
    cards_in(ui, &[1.0], 0.0, |_| if on { deep } else { PANEL }, |ui, _| {
        if on {
            tint(ui, ACCENT);
        }
        let a = &mut x.sound.amp;
        ui.horizontal(|ui| {
            check(ui, &mut a.on, "").on_hover_text("Switches the amplifier on or off");
            ui.label(RichText::new("Amplifier").font(bold(16.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().combo_width = 100.0;
                choose(ui, "valves", &mut a.character, Character::ALL, Character::label);
                ui.label("Character");
                if let Some(k) = segments(ui, Some(a.kind), AmpKind::ALL, AmpKind::label) {
                    a.kind = k;
                }
            });
        });
        if !on {
            ui.set_opacity(0.55);
        }
        knobs(ui, Form::Dial(84.0), owner, x, "amp.", &[
            ("gain", "Gain", dbs), ("bass", "Bass", dbs), ("middle", "Middle", dbs), ("treble", "Treble", dbs), ("presence", "Presence", dbs), ("power", "Power valves", dbs),
        ]);
    });
    let high = face::tall(ui, 250.0);
    let top = ui.cursor().top();
    cards_in(ui, &[1.0, 1.0], high, |_| PANEL, |ui, i| {
        if i == 0 {
            title_on(ui, &mut x.sound.cabinet.on, "Speaker box");
            let both = std::cell::RefCell::new(&mut *x);
            let wide = ui.available_width();
            beside(ui, wide * 0.55, |ui| {
                let wide = ui.available_width();
                let (r, _) = ui.allocate_exact_size(vec2(wide, high - 52.0), Sense::hover());
                speaker(ui, r, &mut both.borrow_mut().sound.cabinet);
            }, |ui| {
                let x = &mut **both.borrow_mut();
                named(ui, "Kind of box", |ui| choose(ui, "box", &mut x.sound.cabinet.kind, Box_::ALL, Box_::label));
                ui.set_max_width(210.0);
                knobs(ui, Form::Dial(60.0), owner, x, "cabinet.", &[("size", "Size", times), ("distance", "Distance", metres), ("edge", "Off centre", pct), ("mix", "Mix", pct)]);
            });
        } else {
            title_on(ui, &mut x.sound.sliders.on, "Tone sliders");
            let list: [(String, &str); 8] = std::array::from_fn(|i| (format!("b{}", i + 1), ["60 Hz", "125", "250", "500", "1 kHz", "2 kHz", "4 kHz", "8 kHz"][i]));
            let list = list.each_ref().map(|(k, n)| (k.as_str(), *n, dbs as Fmt));
            face::cells(ui, Form::Fader(high - 100.0), 8, |ui, i| {
                turn(ui, owner, x, &format!("sliders.{}", list[i].0), list[i].1, list[i].2, true);
            });
        }
    });
    face::picture_ends(ui, top + high);
}
/// The speaker from the front, with the microphone to drag: up is off its middle, right is farther away.
fn speaker(ui: &mut Ui, r: Rect, s: &mut Speaker) {
    let c = face::color(ui);
    let resp = ui.interact(r, ui.scope_id().with("speaker"), Sense::click_and_drag());
    let p = ui.painter_at(r);
    p.rect_filled(r, 6.0, EDGE);
    let k = (r.height().min(r.width()) / 260.0).max(0.3);
    let mid = pos2(r.left() + r.width() * 0.4, r.center().y);
    let far = |d: f32| (d / 0.01).log(300.0);
    let (from, wide, up) = (mid.x + 12.0 * k, r.right() - mid.x - 56.0 * k, 95.0 * k);
    if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
        s.edge = ((mid.y - q.y) / up).clamp(0.0, 1.0);
        s.distance = 0.01 * 300f32.powf(((q.x - from) / wide).clamp(0.0, 1.0));
    }
    let big = 0.7 + s.size * 0.15;
    p.circle_filled(mid, 118.0 * k * big, RAISED);
    p.circle_filled(mid, 98.0 * k * big, c);
    p.circle_filled(mid, 28.0 * k, INK);
    let m = pos2(from + far(s.distance) * wide, mid.y - s.edge * up);
    let to = m + vec2(38.0, -15.0) * k;
    p.line_segment([m, to], Stroke::new(12.0 * k, TEXT));
    p.circle_filled(m, 9.0 * k, TEXT);
    p.circle_filled(to, 6.0 * k, TEXT);
    p.text(r.left_bottom() + vec2(12.0, -9.0), Align2::LEFT_BOTTOM, "Drag the microphone", bold(13.0), TEXT);
    resp.on_hover_text("Up is off the middle of the speaker, which is darker. To the right is farther away, which is thinner");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::Parts;

    #[test]
    fn every_name_is_a_knob() {
        let mut s = DirtSound::default();
        for (i, (k, n)) in KNOBS.iter().enumerate() {
            assert!(s.knob(k).is_some() && linkable(k), "{k}");
            assert!(KNOBS[..i].iter().all(|o| o.1 != *n), "{n}");
        }
    }
}
