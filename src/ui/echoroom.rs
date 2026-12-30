//! Echo and room on the screen, one tab at a time.

use super::face::{self, Form, beside, cards, cells, check, named, note, segments, title, title_on};
use super::large::{character, header, level_db, look_id, signed_pct, take_link, turn};
use super::moves::{Named, macros, movement, ready_patterns, sketch};
use super::widgets::*;
use super::*;
use crate::bass::Character;
use crate::echoroom::{Change, Cut, ECHOES, EchoRoom, EchoSound, Make, RoomKind, Source, Way};
use crate::eqfilter::{POINTS, Side, Slope, point_hz};
use crate::moves::{Dot, Drawn};
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Main,
    Echoes,
    Room,
    Space,
    Movement,
}
/// What is drawn over the length of the space.
#[derive(Clone, Copy, PartialEq, Default)]
enum Over {
    #[default]
    Volume,
    Pan,
    Width,
    Tone,
}
#[derive(Clone, Copy, Default)]
struct Look {
    tab: Tab,
    unit: usize,
    over: Over,
}

const ECHO: [(&str, &str); 27] = [
    ("steps", "time in steps"), ("secs", "time in seconds"), ("feedback", "feedback"), ("level", "volume"), ("pan", "left or right"), ("input", "volume in"),
    ("next", "into the next"), ("offset", "right side later"), ("cutoff", "filter"), ("resonance", "resonance"), ("gain", "filter gain"), ("in_cutoff", "filter going in"),
    ("in_resonance", "resonance going in"), ("in_gain", "gain going in"), ("in_pan", "side going in"), ("drive", "distortion"), ("bits", "bits"), ("rate", "sample rate"),
    ("smear", "blur"), ("smear_size", "blur length"), ("wow", "tape wobble"), ("wow_rate", "wobble speed"), ("wow_filter", "filter wobble"), ("slide", "slide time"),
    ("pieces", "pieces"), ("piece_shape", "shape of the pieces"), ("width", "width"),
];
const ROOM: [(&str, &str); 20] = [
    ("level", "volume"), ("decay", "decay"), ("size", "size"), ("predelay", "gap before"), ("pre_steps", "gap in steps"), ("damp", "damping"), ("bass", "bass decay"), ("crossover", "bass ends"),
    ("diffusion", "diffusion"), ("early", "first reflections"), ("late", "tail"), ("wow", "movement"), ("wow_rate", "movement speed"), ("width", "width"), ("low_cut", "low cut"),
    ("high_cut", "high cut"), ("shimmer", "shimmer"), ("shimmer_pitch", "shimmer pitch"), ("gate", "gate"), ("echoes", "echoes into it"),
];
const SPACE: [(&str, &str); 9] = [
    ("level", "volume"), ("predelay", "gap before"), ("pre_steps", "gap in steps"), ("in_width", "width going in"), ("width", "width"), ("low_cut", "low cut"), ("high_cut", "high cut"),
    ("echoes", "echoes into it"), ("room", "room into it"),
];
const ALL: [(&str, &str); 11] = [
    ("wet", "Echoes and room"), ("dry", "Original"), ("freeze", "Freeze"), ("duck", "Step back"), ("duck_release", "Come back"), ("input", "Volume in"), ("level", "Volume out"),
    ("low_cut", "Low cut"), ("high_cut", "High cut"), ("tone", "Tone"), ("width", "Width"),
];
/// Every knob that a link may turn, by the name people see.
static KNOBS: LazyLock<Vec<Named>> = LazyLock::new(|| {
    let mut out: Vec<Named> = ALL.map(|(k, n)| (k.into(), n.into())).to_vec();
    for i in 1..=ECHOES {
        out.extend(ECHO.iter().map(|(k, n)| (format!("echo{i}.{k}"), format!("Echo {i}: {n}"))));
    }
    out.extend(ROOM.iter().map(|(k, n)| (format!("room.{k}"), format!("Room: {n}"))));
    out.extend(SPACE.map(|(k, n)| (format!("space.{k}"), format!("Space: {n}"))));
    out
});

fn metres(v: f32) -> String {
    format!("{v:.1} m")
}
fn millis(v: f32) -> String {
    format!("{v:.2} ms")
}
fn bits(v: f32) -> String {
    if v >= 24.0 { "off".into() } else { format!("{v:.1} bit") }
}
fn rate(v: f32) -> String {
    if v >= 48000.0 { "off".into() } else { hz(v) }
}
fn no_low(v: f32) -> String {
    if v <= 20.0 { "off".into() } else { hz(v) }
}
fn no_high(v: f32) -> String {
    if v >= 20000.0 { "off".into() } else { hz(v) }
}
fn count(v: f32) -> String {
    if v < 0.5 { "off".into() } else { format!("{v:.0}") }
}
fn gate(v: f32) -> String {
    if v <= 0.0 { "off".into() } else { secs(v) }
}

type Fmt = fn(f32) -> String;
/// Something in a row of controls: a knob by its name after the head of the row, or whatever a function draws.
#[derive(Clone, Copy)]
enum Item {
    Knob(&'static str, &'static str, Fmt),
    /// One that does nothing at the moment unless the last is true.
    If(&'static str, &'static str, Fmt, bool),
    Other(&'static str, fn(&mut Ui, &mut EchoRoom, usize)),
}
use Item::{If, Knob as K, Other};
/// `i` is the echo it concerns.
fn row(ui: &mut Ui, owner: Owner, x: &mut EchoRoom, i: usize, head: &str, list: &[Item]) {
    ui.push_id((list.len(), head, ui.next_auto_id()), |ui| cells(ui, Form::Field, list.len(), |ui, n| match list[n] {
        K(k, label, f) => _ = turn(ui, owner, x, &format!("{head}{k}"), label, f, true),
        If(k, label, f, used) => _ = turn(ui, owner, x, &format!("{head}{k}"), label, f, used),
        Other(label, add) => {
            named(ui, label, |ui| {
                ui.spacing_mut().combo_width = ui.available_width();
                add(ui, x, i);
            });
        }
    }));
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut EchoRoom) {
    let id = look_id(owner);
    let mut look = ui.data(|d| d.get_temp::<Look>(id)).unwrap_or_default();
    take_link(ui, owner, &mut x.motion);
    let bpm = ui.data(|d| d.get_temp::<f32>(Id::unique("bpm"))).unwrap_or(120.0);
    face::dress(ui, face::ECHO);
    let about = header(ui, owner, x, id, face::ECHO);
    face::tabs(ui, &mut look.tab, &[
        (Tab::Main, "Main", "Everything at a glance: echoes, room and space, and how loud they are"),
        (Tab::Echoes, "Echoes", "Eight echoes, each with its own time, filter and colour, which can feed each other"),
        (Tab::Room, "Room", "A room that is worked out: how large, how long it rings and what its walls are like"),
        (Tab::Space, "Space", "The sound of a real place or thing, taken from a sound file, or one of a few made here"),
        (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad"),
    ], |ui| character(ui, x, "Character"));
    face::page(ui, look.tab as u8, matches!(owner, Owner::Inner(..)), |ui| match look.tab {
        Tab::Main => main(ui, owner, x, &look, bpm, about),
        Tab::Echoes => echoes(ui, owner, x, &mut look, bpm),
        Tab::Room => room(ui, owner, x),
        Tab::Space => space(ui, owner, x, &mut look, id),
        Tab::Movement => movement(ui, owner, &mut x.motion, &KNOBS, "echo1.feedback"),
    });
    ui.data_mut(|d| d.insert_temp(id, look));
}

/// How long until the echo of a unit comes, in seconds.
fn wait(s: &EchoSound, i: usize, bpm: f32) -> f32 {
    let e = &s.echo[i];
    (if e.sync { e.steps * 15.0 / bpm } else { e.secs }).min(crate::echoroom::LONGEST)
}
/// When a single hit comes back: seconds, how loud on each side, and which echo it is.
fn repeats(s: &EchoSound, bpm: f32) -> Vec<(f32, [f32; 2], usize)> {
    let level = |v: f32| if v <= -60.0 { 0.0 } else { crate::dsp::db(v) };
    let mut out = vec![];
    let mut fed: Vec<(f32, [f32; 2])> = vec![];
    for (i, e) in s.echo.iter().enumerate() {
        let mut next = vec![];
        if e.on {
            let g = level(e.input);
            fed.push((0.0, [g; 2]));
            let long = wait(s, i, bpm);
            let (l, r) = (1.0 - e.in_pan.max(0.0), 1.0 + e.in_pan.min(0.0));
            for (at, v) in &fed {
                let mut v = [v[0] * l, v[1] * r];
                match e.way {
                    Way::PingPong => v = [(v[0] + v[1]) * 0.7, 0.0],
                    Way::Mono => v = [(v[0] + v[1]) * 0.5; 2],
                    _ => {}
                }
                for k in 1..=24 {
                    if v[0].max(v[1]) < 0.002 {
                        break;
                    }
                    let t = at + long * k as f32;
                    let p = [v[0] * level(e.level) * (1.0 - e.pan.max(0.0)), v[1] * level(e.level) * (1.0 + e.pan.min(0.0))];
                    out.push((t, p, i));
                    if e.next != 0.0 && next.len() < 48 {
                        next.push((t, v.map(|v| v * e.next.abs())));
                    }
                    v = v.map(|v| (v * e.feedback).min(2.0));
                    if matches!(e.way, Way::PingPong | Way::Swap) {
                        v.swap(0, 1);
                    }
                }
            }
        }
        fed = next;
    }
    out
}

fn level_of(v: f32) -> f32 {
    if v <= -60.0 { 0.0 } else { crate::dsp::db(v) }
}
/// A number between 0 and 1 that looks random.
fn odd(k: usize) -> f32 {
    ((k as f32 * 12.9898).sin() * 43758.547).rem_euclid(1.0)
}

/// What comes after one short sound: the echoes as bars, the room and the space as pale shapes behind them.
fn after(ui: &mut Ui, x: &mut EchoRoom, i: usize, bpm: f32, about: &str) {
    let high = face::tall(ui, 170.0);
    let (wide, ink) = (ui.available_width(), face::color(ui));
    let (r, c, p) = face::stage(ui, wide, high, ink);
    face::picture_ends(ui, r.bottom());
    let beat = 60.0 / bpm;
    let s = x.sound;
    // Until about the sixth repeat or the end of the room, but as it was while something is dragged.
    let last = repeats(&s, bpm).iter().filter(|h| h.1[0].max(h.1[1]) > 0.02).map(|h| h.0).fold(beat, f32::max);
    let longest = (0..ECHOES).filter(|i| s.echo[*i].on).map(|i| wait(&s, i, bpm)).fold(beat, f32::max);
    let room = if s.room.on { s.room.decay * 0.7 } else { 0.0 };
    let bars = (last.min(longest * 6.0).max(room.min(12.0)) * 1.05 / (beat * 4.0)).ceil().clamp(1.0, 16.0);
    let id = c.id.with("bars");
    let bars = if c.dragged() { ui.data(|d| d.get_temp(id)).unwrap_or(bars) } else { bars };
    ui.data_mut(|d| d.insert_temp(id, bars));
    let all = bars * beat * 4.0;
    let from = r.left() + 6.0;
    let at = |t: f32| from + t / all * (r.width() - 12.0);
    if c.dragged_by(PointerButton::Primary) && let Some(q) = c.interact_pointer_pos() {
        let e = &mut x.sound.echo[i];
        e.on = true;
        let t = ((q.x - from) / (r.width() - 12.0) * all).max(0.001);
        let fine = ui.input(|i| i.modifiers.shift);
        if c.drag_delta().x != 0.0 {
            if e.sync {
                let s = t / beat * 4.0;
                e.steps = (if fine { s } else { (s * 2.0).round().max(1.0) / 2.0 }).clamp(0.0625, 64.0);
            } else {
                e.secs = t.clamp(0.001, 8.0);
            }
        }
        e.level = (e.level - c.drag_delta().y * 0.15).clamp(-60.0, 12.0);
    }
    for k in 1..(bars as usize * 4) {
        p.vline(at(k as f32 * beat), r.y_range(), Stroke::new(1.0, INK.gamma_multiply(if k % 4 == 0 { 0.4 } else { 0.18 })));
    }
    let mid = r.center().y;
    let tall = |v: f32| ((20.0 * v.max(1e-5).log10() + 48.0) / 48.0).clamp(0.0, 1.08) * r.height() * 0.42;
    let wet = level_of(s.whole.wet);
    let columns = r.width() as usize / 3;
    let pale = |f: &dyn Fn(f32) -> f32, c: Color32| {
        let v: Vec<[f32; 2]> = (0..=columns).map(|i| {
            let t = (i as f32 / columns as f32 * r.width() - 6.0) / (r.width() - 12.0) * all;
            let v = tall(f(t) * wet) * (1.0 - 0.1 * odd(i)) / r.height();
            [-v, v]
        }).collect();
        if v.iter().any(|v| v[1] > 0.0) {
            face::swing(&p, r, mid, r.height(), &v, c);
        }
    };
    if s.space.on && let Ok(m) = crate::dsp::space::made(x, 48000.0) {
        let gap = if s.space.sync { s.space.pre_steps * beat / 4.0 } else { s.space.predelay };
        let top = m.shape.iter().fold(1e-6f32, |m, v| m.max(*v));
        pale(&|t| {
            let i = (t - gap) / m.secs.max(1e-3) * m.shape.len() as f32;
            if i < 0.0 { 0.0 } else { m.shape.get(i as usize).map_or(0.0, |v| v / top * level_of(s.space.level) * 1.5) }
        }, INK.gamma_multiply(0.22));
    }
    if s.room.on {
        let q = s.room;
        let gap = if q.sync { q.pre_steps * beat / 4.0 } else { q.predelay };
        pale(&|t| {
            let u = t - gap;
            if u < 0.0 || q.gate > 0.0 && u > q.gate {
                return 0.0;
            }
            let rise = if q.kind == RoomKind::Bloom { (u / (q.decay * 0.18)).min(1.0) } else { 1.0 };
            level_of(q.level) * 1.5 * crate::dsp::db(-60.0 * u / q.decay) * rise
        }, INK.gamma_multiply(0.38));
    }
    p.hline(r.x_range(), mid, Stroke::new(1.0, INK.gamma_multiply(0.5)));
    let mut hits = repeats(&s, bpm);
    hits.sort_by_key(|h| h.2 == i);
    // The chosen echo is black, the others see through.
    for (t, v, unit) in hits {
        let w = (r.width() / 110.0).clamp(4.0, 11.0) * (1.0 + s.echo[unit].smear);
        let b = Rect::from_x_y_ranges(at(t) - w / 2.0..=at(t) + w / 2.0, mid - tall(v[0] * wet)..=mid + tall(v[1] * wet));
        p.rect_filled(b, 0.0, if unit == i { INK } else { INK.gamma_multiply(0.6) });
    }
    let one = tall(level_of(s.whole.dry));
    p.rect_filled(Rect::from_x_y_ranges(r.left()..=r.left() + 9.0, mid - one..=mid + one), 0.0, TEXT);
    note(&p, r.min + vec2(20.0, 8.0), Align2::LEFT_TOP, about);
    note(&p, r.left_bottom() + vec2(20.0, -8.0), Align2::LEFT_BOTTOM, format!("Drag sideways: time of echo {}. Up and down: its volume", i + 1));
    p.text(r.right_top() + vec2(-12.0, 8.0), Align2::RIGHT_TOP, "Left", FontId::proportional(13.0), INK);
    p.text(r.right_bottom() - vec2(12.0, 8.0), Align2::RIGHT_BOTTOM, "Right", FontId::proportional(13.0), INK);
    face::trim(&p, r);
    c.on_hover_cursor(CursorIcon::Move).on_hover_text("What a single short sound gives: itself in white, its echoes as bars, and the room and the space as pale shapes. A thin line is a beat. Shift moves the echo freely");
}

fn echo_time(e: &crate::echoroom::Echo) -> Item {
    if e.sync { K("steps", "Time", steps) } else { K("secs", "Time", secs) }
}
const WAY: Item = Other("Where the repeats go", |ui, x, i| choose(ui, "way", &mut x.sound.echo[i].way, Way::ALL, Way::label));

fn main(ui: &mut Ui, owner: Owner, x: &mut EchoRoom, look: &Look, bpm: f32, about: &str) {
    let i = look.unit;
    after(ui, x, i, bpm, about);
    cards(ui, &[1.0, 1.35, 0.8], |ui, n| match n {
        0 => {
            title_on(ui, &mut x.sound.echo[i].on, &format!("Echo {}", i + 1));
            let head = format!("echo{}.", i + 1);
            let time = echo_time(&x.sound.echo[i]);
            row(ui, owner, x, i, &head, &[time, K("feedback", "Repeats", pct)]);
            row(ui, owner, x, i, &head, &[K("level", "Volume", level_db), WAY]);
        }
        1 => {
            title_on(ui, &mut x.sound.room.on, "Room");
            if let Some(k) = segments(ui, Some(x.sound.room.kind), RoomKind::ALL, RoomKind::label) {
                x.sound.room.kind = k;
            }
            row(ui, owner, x, i, "room.", &[K("decay", "Length", secs), K("size", "Size", metres), K("level", "Volume", level_db)]);
        }
        _ => {
            title_on(ui, &mut x.sound.space.on, "Space");
            named(ui, "Made from", |ui| choose(ui, "source", &mut x.make.source, Source::ALL, Source::label));
            row(ui, owner, x, i, "space.", &[K("level", "Volume", level_db)]);
        }
    });
    let used = x.sound.whole.duck > 0.0;
    cards(ui, &[1.0], |ui, _| {
        title(ui, "Everything after the sound itself");
        row(ui, owner, x, i, "", &[
            K("dry", "Original", level_db), K("wet", "Echoes and rooms", level_db), K("low_cut", "Low cut", no_low), K("high_cut", "High cut", no_high), K("tone", "Dark, bright", dbs), K("width", "Width", pct),
        ]);
        row(ui, owner, x, i, "", &[
            K("duck", "Steps back while it plays", dbs), If("duck_release", "Comes back in", secs, used), K("freeze", "Freeze", pct), K("input", "Goes in", level_db), K("level", "Volume out", dbs),
            Other("Which part", |ui, x, _| choose(ui, "side", &mut x.sound.whole.side, Side::ALL, Side::label)),
        ]);
    });
    macros(ui, owner, &mut x.motion, true);
}

fn echoes(ui: &mut Ui, owner: Owner, x: &mut EchoRoom, look: &mut Look, bpm: f32) {
    let per = if ui.available_width() < 760.0 { 4 } else { 8 };
    for (i, r) in face::slots(ui, ECHOES, per, 46.0, 4.0).into_iter().enumerate() {
        let e = x.sound.echo[i];
        let c = ui.interact(r, ui.scope_id().with(("echo", i)), Sense::click());
        let on = look.unit == i;
        let (fill, ink) = if on { (ACCENT, INK) } else if e.on { (face::color(ui), INK) } else { (if c.hovered() { BAR_FILL } else { PANEL }, DIM) };
        let p = ui.painter();
        p.rect_filled(r, ROUND, fill);
        p.text(r.min + vec2(11.0, 6.0), Align2::LEFT_TOP, format!("Echo {}", i + 1), bold(13.0), ink);
        p.text(r.left_bottom() + vec2(11.0, -6.0), Align2::LEFT_BOTTOM, if !e.on { "off".into() } else if e.sync { steps(e.steps) } else { secs(e.secs) }, FontId::proportional(12.0), ink);
        c.widget_info(|| WidgetInfo::selected(Role::Button, true, on, format!("Echo {}", i + 1)));
        if c.clicked() {
            look.unit = i;
        }
    }
    let i = look.unit;
    after(ui, x, i, bpm, "");
    let head = format!("echo{}.", i + 1);
    let head = &head[..];
    let e = x.sound.echo[i];
    let slides = e.change == Change::Slide;
    cards(ui, &[1.5, 1.3], |ui, n| if n == 0 {
        ui.horizontal(|ui| {
            // The switch dims only what comes after it in its own card, so it stands in the card itself.
            check(ui, &mut x.sound.echo[i].on, "").on_hover_text("Switches this echo on or off");
            title(ui, &format!("Echo {}", i + 1));
            check(ui, &mut x.sound.echo[i].sync, "In time with the song");
            if i + 1 < ECHOES && ui.button("Copy to next").on_hover_text("Gives the next echo the same settings").clicked() {
                x.sound.echo[i + 1] = x.sound.echo[i];
                look.unit = i + 1;
            }
        });
        if !e.on {
            ui.set_opacity(0.45);
        }
        row(ui, owner, x, i, head, &[echo_time(&e), K("feedback", "Repeats", pct), K("level", "Volume", level_db), K("offset", "One side later", signed_pct), K("pan", "Left, right", pan)]);
        row(ui, owner, x, i, head, &[K("width", "Width", pct), If("next", "Into the next", signed_pct, i + 1 < ECHOES), K("input", "Goes in", level_db), K("in_pan", "From the side", pan), If("slide", "Slides in", secs, slides)]);
        row(ui, owner, x, i, head, &[
            WAY, Other("When its time changes", |ui, x, i| choose(ui, "change", &mut x.sound.echo[i].change, Change::ALL, Change::label)),
            Other("Character", |ui, x, i| choose(ui, "character", &mut x.sound.echo[i].character, Character::ALL, Character::label)),
        ]);
    } else {
        title(ui, "What wears the repeats down");
        row(ui, owner, x, i, head, &[K("drive", "Distortion", dbs), K("bits", "Bits", bits), K("rate", "Rate", rate), K("smear", "Blur", pct), If("smear_size", "Blur length", |v| format!("{v:.1} ms"), e.smear > 0.0)]);
        row(ui, owner, x, i, head, &[K("wow", "Waver", millis), K("wow_rate", "Its speed", hz2), If("wow_filter", "Of the filter", octaves, e.kind != Cut::Off), K("pieces", "Pieces", count), If("piece_shape", "Hard, soft", pct, e.pieces >= 0.5)]);
        face::line(ui, |ui| {
            let e = &mut x.sound.echo[i];
            check(ui, &mut e.first, "The first one too");
            check(ui, &mut e.flip, "Turn each over").on_hover_text("Turns every repeat upside down against the one before, which thins the bass of short echoes");
            check(ui, &mut e.flip_out, "Turn all over").on_hover_text("Turns the whole sound of this echo upside down");
        });
    });
    cards(ui, &[1.0, 1.0], |ui, n| if n == 0 {
        title(ui, "Filter for what goes in, once");
        let on = e.in_kind != Cut::Off;
        row(ui, owner, x, i, head, &[
            Other("Kind", |ui, x, i| choose(ui, "in kind", &mut x.sound.echo[i].in_kind, Cut::ALL, Cut::label)),
            Other("How steep", |ui, x, i| choose(ui, "in slope", &mut x.sound.echo[i].in_slope, Slope::ALL, Slope::label)),
            If("in_cutoff", "Cutoff", hz, on), If("in_resonance", "Resonance", pct, on), If("in_gain", "Gain", dbs, e.in_kind.has_gain()),
        ]);
    } else {
        title(ui, "Filter for the repeats, each time again");
        let on = e.kind != Cut::Off;
        row(ui, owner, x, i, head, &[
            Other("Kind", |ui, x, i| choose(ui, "kind", &mut x.sound.echo[i].kind, Cut::ALL, Cut::label)),
            Other("How steep", |ui, x, i| choose(ui, "slope", &mut x.sound.echo[i].slope, Slope::ALL, Slope::label)),
            If("cutoff", "Cutoff", hz, on), If("resonance", "Resonance", pct, on), If("gain", "Gain", dbs, e.kind.has_gain()),
        ]);
    });
}

fn room(ui: &mut Ui, owner: Owner, x: &mut EchoRoom) {
    let high = face::tall(ui, 170.0);
    let (wide, ink) = (ui.available_width(), face::color(ui));
    let (r, c, p) = face::stage(ui, wide, high, ink);
    face::picture_ends(ui, r.bottom());
    if c.dragged_by(PointerButton::Primary) {
        let d = c.drag_delta() * if ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 };
        let q = &mut x.sound.room;
        q.on = true;
        q.size = (q.size * ((d.x - d.y) * 0.008).exp()).clamp(2.0, 60.0);
    }
    let q = x.sound.room;
    // The room from the front, with the ways of the sound over its walls.
    let big = (q.size / 2.0).log(30.0).clamp(0.0, 1.0);
    let k = (r.height() / 330.0).min(r.width() / 1000.0);
    let (w, h) = ((170.0 + big * 760.0) * k, (90.0 + big * 170.0) * k);
    let foot = r.center().y + (h * 0.95) / 2.0;
    let (left, right) = (r.center().x - w / 2.0, r.center().x + w / 2.0);
    let (dx, dy) = (w * 0.21, h * 0.42);
    let back = foot - dy - h * 0.55;
    let face_of = |q: [Pos2; 4], v: f32| p.add(epaint::Shape::convex_polygon(q.to_vec(), INK.gamma_multiply(v), Stroke::NONE));
    face_of([pos2(left, foot), pos2(right, foot), pos2(right - dx, foot - dy), pos2(left + dx, foot - dy)], 0.85);
    face_of([pos2(left + dx, foot - dy), pos2(right - dx, foot - dy), pos2(right - dx, back), pos2(left + dx, back)], 0.55);
    face_of([pos2(left, foot), pos2(left + dx, foot - dy), pos2(left + dx, back), pos2(left, foot - h * 0.95)], 0.34);
    face_of([pos2(right, foot), pos2(right - dx, foot - dy), pos2(right - dx, back), pos2(right, foot - h * 0.95)], 0.34);
    let source = pos2(left + w * 0.34, foot - dy * 0.3);
    let ways: [&[Pos2]; 2] = [
        &[source, pos2(right - dx * 0.5, foot - dy * 0.9), pos2(r.center().x - dx * 0.1, foot - dy - h * 0.35), pos2(left + dx * 0.55, foot - dy * 0.7), pos2(r.center().x + w * 0.12, foot - dy * 0.15)],
        &[source, pos2(left + dx * 0.9, foot - dy - h * 0.2), pos2(right - dx, foot - dy - h * 0.3)],
    ];
    for way in ways {
        p.add(epaint::Shape::line(way.to_vec(), Stroke::new(2.0, TEXT)));
    }
    p.circle_filled(source, 8.0, TEXT);
    note(&p, r.min + vec2(14.0, 8.0), Align2::LEFT_TOP, format!("{}, {}, silent after {}", q.kind.label(), metres(q.size), secs(q.decay)));
    note(&p, r.left_bottom() + vec2(14.0, -8.0), Align2::LEFT_BOTTOM, "Drag for the size");
    c.on_hover_cursor(CursorIcon::ResizeNwSe).on_hover_text("A larger room answers later, and sounds farther away");
    cards(ui, &[1.0], |ui, _| {
        title_on(ui, &mut x.sound.room.on, "Room");
        let both = std::cell::RefCell::new(&mut *x);
        beside(ui, 372.0, |ui| {
            let q = &mut both.borrow_mut().sound.room;
            named(ui, "Kind", |ui| if let Some(k) = segments(ui, Some(q.kind), RoomKind::ALL, RoomKind::label) {
                q.kind = k;
            });
        }, |ui| {
            row(ui, owner, &mut both.borrow_mut(), 0, "room.", &[
                Other("Character", |ui, x, _| choose(ui, "character", &mut x.sound.room.character, Character::ALL, Character::label)),
                K("level", "Volume", level_db), K("decay", "Length", secs), K("size", "Size", metres),
            ]);
        });
        let gap = if q.sync { K("pre_steps", "Gap before it", steps) } else { K("predelay", "Gap before it", secs) };
        row(ui, owner, x, 0, "room.", &[
            K("early", "First reflections", level_db), K("late", "Tail", level_db), K("diffusion", "Even", pct), K("width", "Width", pct), K("echoes", "Echoes into it", pct), gap,
            Other("", |ui, x, _| _ = check(ui, &mut x.sound.room.sync, "In time").on_hover_text("The gap follows the tempo of the song")),
        ]);
    });
    cards(ui, &[1.0, 0.55, 1.0], |ui, n| match n {
        0 => {
            title(ui, "How it fades");
            row(ui, owner, x, 0, "room.", &[K("damp", "High fades from", no_high), K("bass", "Bass lasts", times), If("crossover", "Bass below", hz, q.bass != 1.0), K("gate", "Cut off after", gate)]);
        }
        1 => {
            title(ui, "What goes in");
            row(ui, owner, x, 0, "room.", &[K("low_cut", "Low cut", no_low), K("high_cut", "High cut", no_high)]);
        }
        _ => {
            title(ui, "Shimmer and waver");
            row(ui, owner, x, 0, "room.", &[K("shimmer", "Shimmer", pct), If("shimmer_pitch", "Its pitch", semis, q.shimmer > 0.0), K("wow", "Waver", millis), If("wow_rate", "Its speed", hz2, q.wow > 0.0)]);
        }
    });
}

fn space(ui: &mut Ui, owner: Owner, x: &mut EchoRoom, look: &mut Look, id: Id) {
    let picked = id.with("file");
    if let Some(p) = ui.data_mut(|d| d.remove_temp::<PathBuf>(picked)) {
        x.file = p.to_string_lossy().into();
        (x.make.source, x.sound.space.on) = (Source::File, true);
    }
    let high = face::tall(ui, 130.0);
    let (wide, ink) = (ui.available_width(), face::color(ui));
    let (r, c, p) = face::stage(ui, wide, high, ink);
    face::picture_ends(ui, r.bottom());
    match crate::dsp::space::made(x, 48000.0) {
        Ok(s) => {
            let top = s.shape.iter().fold(1e-6f32, |m, v| m.max(*v));
            let n = r.width() as usize;
            let v: Vec<[f32; 2]> = (0..=n).map(|i| {
                // In dB, as the ear hears it.
                let v = s.shape.get(i * s.shape.len() / (n + 1)).copied().unwrap_or(0.0);
                let v = ((20.0 * (v / top).max(1e-5).log10() + 60.0) / 60.0).max(0.0);
                [-v, v]
            }).collect();
            face::swing(&p, r, r.center().y, r.height() * 0.4, &v, if x.sound.space.on { INK } else { INK.gamma_multiply(0.5) });
            note(&p, r.min + vec2(14.0, 8.0), Align2::LEFT_TOP, format!("{}, {}", x.make.source.label(), secs(s.secs)));
            c.on_hover_text("What a single click sounds like in this space, from its start to its end");
        }
        Err(e) => _ = note(&p, r.center(), Align2::CENTER_CENTER, e),
    }
    face::trim(&p, r);
    let q = x.sound.space;
    cards(ui, &[1.0], |ui, _| {
        title_on(ui, &mut x.sound.space.on, "Space: takes the tail of one sound and gives it to another");
        face::line(ui, |ui| {
            named(ui, "Made from", |ui| if let Some(k) = segments(ui, Some(x.make.source), Source::ALL, Source::label) {
                x.make.source = k;
            });
            named(ui, "", |ui| {
                if ui.button("Choose a sound file").on_hover_text("A recording of a clap or a balloon in a real place, or any other sound. At most 10 seconds of it are used").clicked() {
                    let ctx = ui.ctx().clone();
                    // Off this thread, so that the app keeps drawing.
                    std::thread::spawn(move || {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Sound files", &files::AUDIO).pick_file() {
                            ctx.data_mut(|d| d.insert_temp(picked, p));
                            ctx.request_repaint();
                        }
                    });
                }
            });
            if x.make.source == Source::File {
                let name = Path::new(&x.file).file_name().map_or("No file yet".into(), |n| n.to_string_lossy().into_owned());
                ui.label(RichText::new(name).color(DIM));
            }
        });
        let file = x.make.source == Source::File;
        let list = [
            ("start", "Begins at", pct as Fmt, file), ("end", "Ends at", pct, file), ("length", "Length", secs, !file), ("stretch", "Stretch", times, true), ("fall", "Fades by", dbs, true), ("blur", "Into itself", count, true),
        ];
        cells(ui, Form::Field, list.len() + 2, |ui, i| {
            let Some((k, label, f, used)) = list.get(i).copied() else {
                if i == list.len() {
                    turn(ui, owner, x, "space.level", "Volume", level_db, true);
                } else {
                    check(ui, &mut x.make.reverse, "Backwards");
                    check(ui, &mut x.make.even, "Even volume").on_hover_text("Makes every file equally loud");
                }
                return;
            };
            let base = Make::default().knob(k).map_or(0.0, |k| *k.0);
            let Some((v, r)) = x.make.knob(k) else { return };
            let k = Knob::new(v, r.lo..=r.hi, base, label).fmt(f);
            ui.add_enabled(used, if r.log { k.log() } else { k });
        });
        x.make.blur = x.make.blur.round();
    });
    cards(ui, &[1.3, 1.0], |ui, n| if n == 0 {
        title(ui, "Before it");
        let gap = if q.sync { K("pre_steps", "Gap", steps) } else { K("predelay", "Gap", secs) };
        row(ui, owner, x, 0, "space.", &[
            gap, K("in_width", "Width in", pct), K("echoes", "Echoes into it", pct), K("room", "Room into it", pct),
            Other("", |ui, x, _| _ = check(ui, &mut x.sound.space.sync, "In time").on_hover_text("The gap follows the tempo of the song")),
        ]);
    } else {
        title(ui, "After it");
        row(ui, owner, x, 0, "space.", &[K("width", "Width", pct), K("low_cut", "Low cut", no_low), K("high_cut", "High cut", no_high)]);
    });
    cards(ui, &[1.0], |ui, _| {
        let to = match look.over {
            Over::Pan => &mut x.pan,
            Over::Width => &mut x.width,
            _ => &mut x.volume,
        };
        let flat = if look.over == Over::Volume { 1.0 } else { 0.5 };
        let plain = Drawn { dots: vec![Dot { at: 0.0, to: flat, bend: 0.0, hold: false }, Dot { at: 1.0, to: flat, bend: 0.0, hold: false }] };
        let mut d = to.clone().unwrap_or_else(|| plain.clone());
        let is_tone = look.over == Over::Tone;
        ui.horizontal(|ui| {
            title(ui, "Drawn over its length");
            if let Some(o) = segments(ui, Some(look.over), &[Over::Volume, Over::Pan, Over::Width, Over::Tone], |o| match o {
                Over::Volume => "Volume",
                Over::Pan => "Left and right",
                Over::Width => "Width",
                Over::Tone => "Tone",
            }) {
                look.over = o;
            }
            if !is_tone {
                ready_patterns(ui, |x| d = x.clone());
            }
        });
        if is_tone {
            return tone(ui, x);
        }
        let wide = ui.available_width();
        sketch(ui, &mut d, plain.clone(), 90.0, wide);
        *to = (d != plain).then_some(d);
    });
}
/// The drawn tone of the space.
fn tone(ui: &mut Ui, x: &mut EchoRoom) {
    let (r, c) = ui.allocate_exact_size(vec2(ui.available_width(), 90.0), Sense::click_and_drag());
    let ink = face::color(ui);
    let step = r.width() / POINTS as f32;
    let of = |q: Pos2| ((((q.x - r.left()) / step) as usize).min(POINTS - 1), ((r.center().y - q.y) / r.height() * 48.0).clamp(-24.0, 24.0));
    if let Some(q) = c.interact_pointer_pos().filter(|_| c.dragged_by(PointerButton::Primary) || c.clicked()) {
        x.tone.resize(POINTS, 0.0);
        // From where the pointer was, so that a quick stroke leaves no gaps.
        let ((a, _), (b, v)) = (of(q - c.drag_delta()), of(q));
        x.tone[a.min(b)..=a.max(b)].fill(v);
    }
    let p = ui.painter_at(r);
    p.rect_filled(r, 6.0, EDGE);
    p.hline(r.x_range(), r.center().y, Stroke::new(1.0, LINE_BAR));
    for i in 0..POINTS {
        let v = x.tone.get(i).copied().unwrap_or(0.0);
        let left = r.left() + i as f32 * step;
        p.rect_filled(Rect::from_two_pos(pos2(left + 1.0, r.center().y), pos2(left + step - 1.0, r.center().y - v / 48.0 * r.height() - 1.0)), 0.0, ink);
    }
    let hover = c.hover_pos().map(|q| of(q).0).map_or(String::new(), |i| format!("{}: {}\n", hz(point_hz(i as f32)), dbs(x.tone.get(i).copied().unwrap_or(0.0))));
    c.on_hover_text(format!("{hover}Drag to draw which parts of the sound ring in the space"));
    ui.horizontal(|ui| {
        if ui.button("Flat").clicked() {
            x.tone.clear();
        }
        let mut v = x.make.tone_mix * 100.0;
        if ui.add(DragValue::new(&mut v).range(-100.0..=100.0).speed(0.5).max_decimals(1).prefix("strength ").suffix("%")).changed() {
            x.make.tone_mix = v / 100.0;
        }
    });
}

