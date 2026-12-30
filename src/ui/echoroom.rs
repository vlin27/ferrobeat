//! Echo and room on the screen, one tab at a time.

use super::large::{header, level_db, signed_pct, take_link, turn, window_button};
use super::moves::{Named, block, group, macros, movement, numbers, ready_sketch};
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
    Echoes,
    Room,
    Space,
    Mix,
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
/// A row of knobs by their names after `head`.
fn knobs(ui: &mut Ui, owner: Owner, x: &mut EchoRoom, head: &str, list: &[(&str, &str, Fmt, bool)]) {
    for (k, label, f, used) in list {
        turn(ui, owner, x, &format!("{head}{k}"), label, *f, *used);
    }
}
fn small(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(11.0).color(DIM));
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut EchoRoom) {
    // By its place in the song, so that the panel and its own window show the same.
    let id = Id::unique("echo look").with(format!("{owner:?}"));
    let mut look = ui.data(|d| d.get_temp::<Look>(id)).unwrap_or_default();
    take_link(ui, owner, &mut x.motion);
    let bpm = ui.data(|d| d.get_temp::<f32>(Id::unique("bpm"))).unwrap_or(120.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
        header(ui, x, id);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            knobs(ui, owner, x, "", &[("dry", "Original", level_db, true), ("wet", "Echo, room", level_db, true), ("duck", "Step back", dbs, true)]);
            let mut held = x.sound.whole.freeze > 0.5;
            block(ui, 66.0, |ui| {
                if toggle(ui, &mut held, "Freeze", ACCENT, "Holds what the echoes and the room have now without end, and lets nothing new in").clicked() {
                    x.sound.whole.freeze = held as u8 as f32;
                }
                window_button(ui, owner);
            });
            macros(ui, owner, &mut x.motion, false);
        });
        ui.horizontal_wrapped(|ui| {
            for (t, name, tip) in [
                (Tab::Echoes, "Echoes", "Eight echoes, each with its own time, filter and colour, which can feed each other"),
                (Tab::Room, "Room", "A room that is worked out: how large, how long it rings and what its walls are like"),
                (Tab::Space, "Space", "The sound of a real place or thing, taken from a sound file, or one of a few made here"),
                (Tab::Mix, "Mix", "What concerns the echoes, the room and the space together"),
                (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad"),
            ] {
                ui.selectable_value(&mut look.tab, t, name).on_hover_text(tip);
            }
        });
        match look.tab {
            Tab::Echoes => echoes(ui, owner, x, &mut look, bpm),
            Tab::Room => room(ui, owner, x, bpm),
            Tab::Space => space(ui, owner, x, &mut look, id),
            Tab::Mix => mix(ui, owner, x),
            Tab::Movement => movement(ui, owner, &mut x.motion, &KNOBS, "echo1.feedback"),
        }
    });
    ui.data_mut(|d| d.insert_temp(id, look));
}

fn paper(ui: &mut Ui, high: f32) -> (Rect, Response) {
    let wide = ui.available_width().clamp(200.0, 760.0);
    let (r, c) = ui.allocate_exact_size(vec2(wide, high), Sense::click_and_drag());
    ui.painter().rect_filled(r, 0.0, EDGE);
    (r, c)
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

fn echoes(ui: &mut Ui, owner: Owner, x: &mut EchoRoom, look: &mut Look, bpm: f32) {
    let (r, c) = paper(ui, 130.0);
    let i = look.unit;
    let beat = 60.0 / bpm;
    // Until about the sixth repeat, but as it was while something is dragged.
    let last = repeats(&x.sound, bpm).iter().filter(|h| h.1[0].max(h.1[1]) > 0.02).map(|h| h.0).fold(beat, f32::max);
    let longest = (0..ECHOES).filter(|i| x.sound.echo[*i].on).map(|i| wait(&x.sound, i, bpm)).fold(beat, f32::max);
    let bars = (last.min(longest * 6.0) * 1.05 / (beat * 4.0)).ceil().clamp(1.0, 16.0);
    let kept = c.id.with("bars");
    let bars = if c.dragged() { ui.data(|d| d.get_temp(kept)).unwrap_or(bars) } else { bars };
    ui.data_mut(|d| d.insert_temp(kept, bars));
    let all = bars * beat * 4.0;
    let at = |t: f32| r.left() + 6.0 + t / all * (r.width() - 12.0);
    if c.dragged_by(PointerButton::Primary) || c.clicked() {
        let e = &mut x.sound.echo[i];
        e.on = true;
        if let Some(q) = c.interact_pointer_pos() {
            let t = ((q.x - r.left() - 6.0) / (r.width() - 12.0) * all).max(0.001);
            let fine = ui.input(|i| i.modifiers.shift);
            if e.sync {
                let s = t / beat * 4.0;
                e.steps = (if fine { s } else { (s * 2.0).round().max(1.0) / 2.0 }).clamp(0.0625, 64.0);
            } else {
                e.secs = t.clamp(0.001, 8.0);
            }
        }
        if c.dragged() {
            e.feedback = (e.feedback - c.drag_delta().y / r.height()).clamp(0.0, 1.0);
        }
    }
    let p = ui.painter_at(r);
    for k in 0..=(bars as usize * 4) {
        p.vline(at(k as f32 * beat), r.y_range(), Stroke::new(1.0, if k % 4 == 0 { LINE_BAR } else { LINE_BEAT }));
    }
    let mid = r.center().y;
    p.hline(r.x_range(), mid, Stroke::new(1.0, LINE_BAR));
    let high = |v: f32| ((20.0 * v.max(1e-5).log10() + 48.0) / 48.0).clamp(0.0, 1.08) * r.height() * 0.46;
    let mut hits = repeats(&x.sound, bpm);
    hits.sort_by_key(|h| h.2 == i);
    let one = [level_of(x.sound.whole.dry); 2];
    for (t, v, unit) in hits.iter().map(|h| (h.0, h.1, Some(h.2))).chain([(0.0, one, None)]) {
        let color = if unit == Some(i) { ACCENT } else if unit.is_none() { TEXT } else { CURVE };
        let wide = if unit == Some(i) { 3.0 } else { 2.0 };
        p.vline(at(t), mid - high(v[0])..=mid, Stroke::new(wide, color));
        p.vline(at(t), mid..=mid + high(v[1]), Stroke::new(wide, color));
    }
    p.text(r.left_top() + vec2(9.0, 1.0), Align2::LEFT_TOP, "left", FontId::proportional(9.0), DIM);
    p.text(r.left_bottom() + vec2(9.0, -1.0), Align2::LEFT_BOTTOM, "right", FontId::proportional(9.0), DIM);
    c.on_hover_text("What a single hit gives: the original first, then its echoes. Drag across for the time of the chosen echo and up for more repeats. Shift moves it freely");

    let on: [bool; ECHOES] = std::array::from_fn(|i| x.sound.echo[i].on);
    ui.horizontal_wrapped(|ui| {
        numbers(ui, &mut look.unit, ECHOES, |i| on[i]);
        let i = look.unit;
        if ui.button("Copy to next").on_hover_text("Gives the next echo the same settings").clicked() && i + 1 < ECHOES {
            x.sound.echo[i + 1] = x.sound.echo[i];
            look.unit = i + 1;
        }
    });
    let i = look.unit;
    let head = format!("echo{}.", i + 1);
    let e = x.sound.echo[i];
    group(ui, &format!("Echo {}", i + 1), |ui| {
        block(ui, 212.0, |ui| {
            let e = &mut x.sound.echo[i];
            ui.horizontal(|ui| {
                ui.checkbox(&mut e.on, "On");
                ui.checkbox(&mut e.sync, "In time with the song");
            });
            ui.horizontal(|ui| {
                choose(ui, "way", &mut e.way, Way::ALL, Way::label);
                choose(ui, "character", &mut e.character, Character::ALL, Character::label);
            });
            ui.horizontal(|ui| choose(ui, "change", &mut e.change, Change::ALL, Change::label));
        });
        let time: (&str, &str, Fmt, bool) = if e.sync { ("steps", "Time", steps, true) } else { ("secs", "Time", secs, true) };
        knobs(ui, owner, x, &head, &[
            time, ("feedback", "Repeats", pct, true), ("level", "Volume", level_db, true), ("pan", "Pan", pan, true), ("offset", "Side later", signed_pct, true),
            ("width", "Width", pct, true),
        ]);
        if e.change == Change::Slide {
            knobs(ui, owner, x, &head, &[("slide", "Slide time", secs, true)]);
        }
    });
    group(ui, "What every repeat goes through", |ui| {
        block(ui, 212.0, |ui| {
            let e = &mut x.sound.echo[i];
            ui.horizontal(|ui| {
                choose(ui, "kind", &mut e.kind, Cut::ALL, Cut::label);
                choose(ui, "slope", &mut e.slope, Slope::ALL, Slope::label);
            });
            ui.checkbox(&mut e.first, "The first echo too");
            ui.checkbox(&mut e.flip, "Each upside down").on_hover_text("Turns every repeat upside down against the one before, which thins the bass of short echoes");
        });
        let filter = e.kind != Cut::Off;
        knobs(ui, owner, x, &head, &[
            ("cutoff", "Filter", hz, filter), ("resonance", "Resonance", pct, filter), ("gain", "Gain", dbs, e.kind.has_gain()), ("drive", "Distortion", dbs, true), ("bits", "Bits", bits, true),
            ("rate", "Sample rate", rate, true), ("smear", "Blur", pct, true), ("smear_size", "Blur length", |v| format!("{v:.1} ms"), e.smear > 0.0), ("wow", "Tape wobble", millis, true),
            ("wow_rate", "Its speed", hz2, true), ("wow_filter", "Filter wobble", octaves, filter),
        ]);
    });
    group(ui, "In and out", |ui| {
        block(ui, 212.0, |ui| {
            let e = &mut x.sound.echo[i];
            small(ui, "Filter for what goes in");
            ui.horizontal(|ui| {
                choose(ui, "in kind", &mut e.in_kind, Cut::ALL, Cut::label);
                choose(ui, "in slope", &mut e.in_slope, Slope::ALL, Slope::label);
            });
            ui.checkbox(&mut e.flip_out, "Upside down").on_hover_text("Turns the whole sound of this echo upside down");
        });
        let filter = e.in_kind != Cut::Off;
        knobs(ui, owner, x, &head, &[
            ("input", "Volume in", level_db, true), ("in_pan", "Side in", pan, true), ("in_cutoff", "Filter in", hz, filter), ("in_resonance", "Resonance", pct, filter),
            ("in_gain", "Gain in", dbs, e.in_kind.has_gain()), ("next", "Into the next", signed_pct, i + 1 < ECHOES), ("pieces", "Pieces", count, true), ("piece_shape", "Hardness", pct, e.pieces >= 0.5),
        ]);
    });
}
fn level_of(v: f32) -> f32 {
    if v <= -60.0 { 0.0 } else { crate::dsp::db(v) }
}

fn room(ui: &mut Ui, owner: Owner, x: &mut EchoRoom, bpm: f32) {
    let (r, c) = paper(ui, 130.0);
    if c.dragged_by(PointerButton::Primary) {
        let d = c.drag_delta() * if ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 };
        let q = &mut x.sound.room;
        q.on = true;
        q.decay = (q.decay * (d.x * 0.012).exp()).clamp(0.1, 60.0);
        q.size = (q.size * (-d.y * 0.012).exp()).clamp(2.0, 60.0);
    }
    let q = x.sound.room;
    let gap = if q.sync { q.pre_steps * 15.0 / bpm } else { q.predelay };
    let all = [0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0].into_iter().find(|v| *v >= (q.decay * q.bass.max(1.0) * 0.8 + gap).min(120.0)).unwrap_or(128.0);
    let p = ui.painter_at(r);
    let at = |t: f32| r.left() + t / all * r.width();
    let y = |db: f32| r.top() + 6.0 - db / 60.0 * (r.height() - 8.0);
    for k in 0..8 {
        let t = all * k as f32 / 8.0;
        p.vline(at(t), r.y_range(), Stroke::new(1.0, LINE));
        p.text(pos2(at(t) + 2.0, r.bottom()), Align2::LEFT_BOTTOM, secs(t), FontId::proportional(9.0), DIM);
    }
    p.hline(r.x_range(), y(-30.0), Stroke::new(1.0, LINE));
    // How each part of the sound fades. At the damping frequency it is twice as fast, and it gets faster above.
    let treble = if q.damp >= 20000.0 { q.decay } else { q.decay / (1.0 + (8000.0 / q.damp).powi(2)).max(1.0) };
    let ink = if q.on { 1.0 } else { 0.35 };
    let start = gap + q.size / 343.0;
    for (long, color, wide) in [(q.decay * q.bass, CURVE, 1.5), (treble, TEXT, 1.0), (q.decay, ACCENT, 2.0)] {
        p.line_segment([pos2(at(start), y(0.0)), pos2(at(start + long), y(-60.0))], Stroke::new(wide, color.gamma_multiply(ink)));
    }
    if q.early > -60.0 && matches!(q.kind, RoomKind::Room | RoomKind::Hall) {
        for k in 0..9 {
            let t = gap + q.size / 343.0 * (0.4 + k as f32 * 0.31);
            p.vline(at(t), y(q.early.min(0.0) - k as f32 * 2.0 - 4.0)..=y(-60.0), Stroke::new(1.0, DIM.gamma_multiply(ink)));
        }
    }
    p.vline(at(0.0) + 1.0, y(0.0)..=y(-60.0), Stroke::new(2.0, TEXT));
    c.on_hover_text("How the room fades, by 60 dB from top to bottom. Thick: the middle of the sound. Blue: its bass. Thin: its treble at 8 kHz. Drag across for a longer decay and up for a larger room");
    group(ui, "Room", |ui| {
        block(ui, 212.0, |ui| {
            let q = &mut x.sound.room;
            ui.horizontal(|ui| {
                ui.checkbox(&mut q.on, "On");
                ui.checkbox(&mut q.sync, "Gap in time");
            });
            ui.horizontal(|ui| {
                choose(ui, "kind", &mut q.kind, RoomKind::ALL, RoomKind::label);
                choose(ui, "character", &mut q.character, Character::ALL, Character::label);
            });
        });
        let gap: (&str, &str, Fmt, bool) = if q.sync { ("pre_steps", "Gap before", steps, true) } else { ("predelay", "Gap before", secs, true) };
        knobs(ui, owner, x, "room.", &[
            ("level", "Volume", level_db, true), ("decay", "Decay", secs, true), ("size", "Size", metres, true), gap, ("early", "First walls", level_db, true), ("late", "Tail", level_db, true),
            ("width", "Width", pct, true), ("echoes", "Echoes in", pct, true),
        ]);
    });
    group(ui, "Tone of the room", |ui| {
        knobs(ui, owner, x, "room.", &[
            ("damp", "Damping", no_high, true), ("bass", "Bass decay", times, true), ("crossover", "Bass ends", hz, q.bass != 1.0), ("low_cut", "Low cut", no_low, true), ("high_cut", "High cut", no_high, true),
            ("diffusion", "Diffusion", pct, true), ("wow", "Movement", millis, true), ("wow_rate", "Its speed", hz2, q.wow > 0.0),
        ]);
    });
    group(ui, "Special", |ui| {
        knobs(ui, owner, x, "room.", &[("shimmer", "Shimmer", pct, true), ("shimmer_pitch", "Its pitch", semis, q.shimmer > 0.0), ("gate", "Cut off after", gate, true)]);
    });
}

fn space(ui: &mut Ui, owner: Owner, x: &mut EchoRoom, look: &mut Look, id: Id) {
    let picked = id.with("file");
    if let Some(p) = ui.data_mut(|d| d.remove_temp::<PathBuf>(picked)) {
        x.file = p.to_string_lossy().into();
        (x.make.source, x.sound.space.on) = (Source::File, true);
    }
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut x.sound.space.on, "On");
        choose(ui, "source", &mut x.make.source, Source::ALL, Source::label);
        if ui.button("Choose a file").on_hover_text("A recording of a clap or a balloon in a real place, or any other sound. At most 10 seconds of it are used").clicked() {
            let ctx = ui.ctx().clone();
            // Off this thread, so that the app keeps drawing.
            std::thread::spawn(move || {
                if let Some(p) = rfd::FileDialog::new().add_filter("Sound files", &files::AUDIO).pick_file() {
                    ctx.data_mut(|d| d.insert_temp(picked, p));
                    ctx.request_repaint();
                }
            });
        }
        if x.make.source == Source::File {
            let name = Path::new(&x.file).file_name().map_or("No file yet".into(), |n| n.to_string_lossy().into_owned());
            small(ui, &name);
        }
    });
    let (r, c) = paper(ui, 90.0);
    match crate::dsp::space::made(x, 48000.0) {
        Ok(s) => {
            let p = ui.painter_at(r);
            let top = s.shape.iter().fold(1e-6f32, |m, v| m.max(*v));
            let n = s.shape.len() as f32;
            for (i, v) in s.shape.iter().enumerate() {
                // In dB, as the ear hears it.
                let high = ((20.0 * (v / top).max(1e-5).log10() + 60.0) / 60.0).max(0.0) * r.height() * 0.46;
                let at = r.left() + (i as f32 + 0.5) / n * r.width();
                p.vline(at, r.center().y - high..=r.center().y + high, Stroke::new(r.width() / n + 0.2, if x.sound.space.on { ACCENT } else { LINE_BAR }));
            }
            p.text(r.right_bottom() - vec2(3.0, 0.0), Align2::RIGHT_BOTTOM, secs(s.secs), FontId::proportional(10.0), TEXT);
            c.on_hover_text("What a single click sounds like in this space, from its start to its end");
        }
        Err(e) => _ = ui.painter().text(r.center(), Align2::CENTER_CENTER, e, FontId::proportional(11.0), DIM),
    }
    let q = x.sound.space;
    group(ui, "Space", |ui| {
        block(ui, 100.0, |ui| ui.checkbox(&mut x.sound.space.sync, "Gap in time"));
        let gap: (&str, &str, Fmt, bool) = if q.sync { ("pre_steps", "Gap before", steps, true) } else { ("predelay", "Gap before", secs, true) };
        knobs(ui, owner, x, "space.", &[
            ("level", "Volume", level_db, true), gap, ("low_cut", "Low cut", no_low, true), ("high_cut", "High cut", no_high, true), ("in_width", "Width in", pct, true), ("width", "Width", pct, true),
            ("echoes", "Echoes in", pct, true), ("room", "Room in", pct, true),
        ]);
    });
    group(ui, "How it is made", |ui| {
        block(ui, 100.0, |ui| {
            ui.checkbox(&mut x.make.reverse, "Backwards");
            ui.checkbox(&mut x.make.even, "Even volume").on_hover_text("Makes every file equally loud");
        });
        let file = x.make.source == Source::File;
        for (k, label, f, used) in [
            ("start", "Start", pct as Fmt, file), ("end", "End", pct, file), ("length", "Length", secs, !file), ("stretch", "Stretch", times, true), ("fall", "Fade more", dbs, true), ("blur", "Blur", count, true),
        ] {
            let base = Make::default().knob(k).map_or(0.0, |k| *k.0);
            let Some((v, r)) = x.make.knob(k) else { continue };
            let k = Knob::new(v, r.lo..=r.hi, base, label).fmt(f);
            ui.add_enabled(used, if r.log { k.log() } else { k });
        }
        x.make.blur = x.make.blur.round();
    });
    group(ui, "Draw over its length", |ui| {
        ui.horizontal_wrapped(|ui| {
            for (o, n) in [(Over::Volume, "Volume"), (Over::Pan, "Left and right"), (Over::Width, "Width"), (Over::Tone, "Tone")] {
                ui.selectable_value(&mut look.over, o, n);
            }
        });
        ui.end_row();
        if look.over == Over::Tone {
            return tone(ui, x);
        }
        let to = match look.over {
            Over::Pan => &mut x.pan,
            Over::Width => &mut x.width,
            _ => &mut x.volume,
        };
        let flat = if look.over == Over::Volume { 1.0 } else { 0.5 };
        let plain = Drawn { dots: vec![Dot { at: 0.0, to: flat, bend: 0.0, hold: false }, Dot { at: 1.0, to: flat, bend: 0.0, hold: false }] };
        let mut d = to.clone().unwrap_or_else(|| plain.clone());
        let mut clear = false;
        ready_sketch(ui, &mut d, |ui| clear = ui.button("Flat").clicked());
        *to = (!clear && d != plain).then_some(d);
    });
}
/// The drawn tone of the space.
fn tone(ui: &mut Ui, x: &mut EchoRoom) {
    let wide = ui.max_rect().width().clamp(180.0, 420.0);
    block(ui, wide, |ui| {
        let (r, c) = ui.allocate_exact_size(vec2(wide, 84.0), Sense::click_and_drag());
        let step = r.width() / POINTS as f32;
        let of = |q: Pos2| ((((q.x - r.left()) / step) as usize).min(POINTS - 1), ((r.center().y - q.y) / r.height() * 48.0).clamp(-24.0, 24.0));
        if let Some(q) = c.interact_pointer_pos().filter(|_| c.dragged_by(PointerButton::Primary) || c.clicked()) {
            x.tone.resize(POINTS, 0.0);
            // From where the pointer was, so that a quick stroke leaves no gaps.
            let ((a, _), (b, v)) = (of(q - c.drag_delta()), of(q));
            x.tone[a.min(b)..=a.max(b)].fill(v);
        }
        let p = ui.painter_at(r);
        p.rect_filled(r, 0.0, EDGE);
        p.hline(r.x_range(), r.center().y, Stroke::new(1.0, LINE_BAR));
        for i in 0..POINTS {
            let v = x.tone.get(i).copied().unwrap_or(0.0);
            let left = r.left() + i as f32 * step;
            p.rect_filled(Rect::from_two_pos(pos2(left + 1.0, r.center().y), pos2(left + step - 1.0, r.center().y - v / 48.0 * r.height() - 1.0)), 0.0, ACCENT);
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
    });
}

fn mix(ui: &mut Ui, owner: Owner, x: &mut EchoRoom) {
    group(ui, "Echoes, room and space together", |ui| {
        block(ui, 100.0, |ui| {
            small(ui, "Works on");
            choose(ui, "side", &mut x.sound.whole.side, Side::ALL, Side::label);
        });
        knobs(ui, owner, x, "", &[
            ("low_cut", "Low cut", no_low, true), ("high_cut", "High cut", no_high, true), ("tone", "Tone", dbs, true), ("width", "Width", pct, true), ("input", "Volume in", level_db, true),
            ("level", "Volume out", dbs, true),
        ]);
    });
    let used = x.sound.whole.duck > 0.0;
    group(ui, "Step back while the sound plays", |ui| {
        knobs(ui, owner, x, "", &[("duck", "Step back", dbs, true), ("duck_release", "Comes back", secs, used)]);
    });
    group(ui, "Hold", |ui| knobs(ui, owner, x, "", &[("freeze", "Freeze", pct, true)]));
}
