//! Loudness on the screen.

use super::face::{self, Form, cards, cells, check, named, note, tag, title, title_on};
use super::large::{character, header, level_db, look_id, take_link, turn, turns};
use super::moves::{Named, macros, movement, sketch};
use super::widgets::*;
use super::*;
use crate::bass::Character;
use crate::engine::{Scope, Shared};
use crate::loudness::*;
use crate::parts::Parts;
use std::sync::LazyLock;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Main,
    Whole,
    Parts,
    Hits,
    Peaks,
    Movement,
}
type Fmt = fn(f32) -> String;
/// The settings of a compressor, by name, with how they are shown.
const GRIP: [(&str, &str, Fmt); 22] = [
    ("threshold", "Threshold", dbs),
    ("ratio", "Ratio", to_one),
    ("knee", "Knee", dbs),
    ("attack", "Attack", secs),
    ("release", "Release", secs),
    ("gain", "Volume", level_db),
    ("mix", "Mix", pct),
    ("input", "Volume in", dbs),
    ("most", "At most", dbs),
    ("attack_curve", "Att. curve", plain),
    ("release_curve", "Rel. curve", plain),
    ("release_late", "2nd release", zero_off),
    ("sustain", "Sustain", zero_off),
    ("link", "Sides linked", pct),
    ("low_cut", "Hears from", low_off),
    ("high_cut", "Hears up to", high_off),
    ("lift", "Lift", dbs),
    ("lift_below", "Lift below", dbs),
    ("soft", "Rounds from", full_off),
    ("top", "Highest", dbs),
    ("uneven", "Uneven", pct),
    ("width", "Width", pct),
];
const PARTS: [&str; 4] = ["Bass", "Middle", "Treble", "Compressor"];

/// Every knob that a link may turn, by the name people see.
static KNOBS: LazyLock<Vec<Named>> = LazyLock::new(|| {
    let one = |k: &str, n: &str| (k.to_string(), n.to_string());
    let mut all: Vec<Named> = [
        ("input", "Volume in"), ("level", "Volume out"), ("mix", "Mix"), ("low_cut", "Rumble below"),
    ].iter().map(|(k, n)| one(k, n)).collect();
    for i in [3, 0, 1, 2] {
        all.extend(GRIP.iter().map(|(k, n, _)| (format!("{}.{k}", GRIPS[i]), format!("{}: {}", PARTS[i], n.to_lowercase()))));
    }
    let rest = [
        ("split.low", "Bass ends"), ("split.high", "Treble from"), ("split.mix", "Three parts: mix"), ("punch.attack", "Punch: start"), ("punch.release", "Punch: tail"),
        ("punch.split", "Punch: from"), ("punch.low_level", "Punch: volume below"), ("punch.high_level", "Punch: volume above"), ("punch.drive", "Punch: drive"),
        ("gate.threshold", "Gate: opens at"), ("gate.back", "Gate: slack"), ("gate.floor", "Gate: turns down"), ("gate.attack", "Gate: opens in"), ("gate.hold", "Gate: hold"),
        ("gate.release", "Gate: closes in"), ("gate.low_cut", "Gate: hears from"), ("gate.high_cut", "Gate: hears up to"), ("clip.drive", "Clipper: drive"),
        ("clip.threshold", "Clipper: rounds from"), ("clip.ceiling", "Clipper: highest"), ("clip.shape", "Clipper: hardness"), ("clip.gain", "Clipper: volume"), ("clip.mix", "Clipper: mix"),
        ("aim.loud", "Aim: loudness"), ("aim.speed", "Aim: speed"), ("aim.most", "Aim: at most"), ("limit.gain", "Limiter: gain"), ("limit.ceiling", "Limiter: ceiling"),
        ("limit.soft", "Limiter: rounds from"), ("limit.attack", "Limiter: attack"), ("limit.attack_curve", "Limiter: attack curve"), ("limit.release", "Limiter: release"),
        ("limit.release_curve", "Limiter: release curve"), ("limit.sustain", "Limiter: sustain"), ("limit.link", "Limiter: sides linked"),
    ];
    all.extend(rest.iter().map(|(k, n)| one(k, n)));
    all
});

fn to_one(v: f32) -> String {
    format!("{v:.1} : 1")
}
fn zero_off(v: f32) -> String {
    if v <= 0.0 { "off".into() } else { secs(v) }
}
fn full_off(v: f32) -> String {
    if v >= 0.0 { "off".into() } else { dbs(v) }
}
fn low_off(v: f32) -> String {
    if v <= 20.0 { "off".into() } else { hz(v) }
}
fn high_off(v: f32) -> String {
    if v >= 20000.0 { "off".into() } else { hz(v) }
}
fn rumble(v: f32) -> String {
    if v <= 10.0 { "off".into() } else { hz(v) }
}
fn ceiling(v: f32) -> String {
    if v >= 12.0 { "off".into() } else { dbs(v) }
}
fn lufs(v: f32) -> String {
    format!("{v:.1} LUFS")
}
fn fields(ui: &mut Ui, owner: Owner, x: &mut Loudness, head: &str, list: &[(&str, &str, Fmt)]) {
    turns(ui, Form::Field, owner, x, head, list);
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut Loudness, names: &[String]) {
    let id = look_id(owner);
    let (mut tab, mut part) = ui.data(|d| d.get_temp::<(Tab, usize)>(id)).unwrap_or_default();
    take_link(ui, owner, &mut x.motion);
    face::dress(ui, face::LOUDNESS);
    let about = header(ui, owner, x, id, face::LOUDNESS);
    face::tabs(ui, &mut tab, &[
        (Tab::Main, "Main", "How loud it is, and the knobs that matter most"),
        (Tab::Whole, "Compressor", "Turns loud moments down, for the whole sound"),
        (Tab::Parts, "Three parts", "Bass, middle and treble, each with a compressor of its own"),
        (Tab::Hits, "Gate and punch", "The start and tail of each hit, and silence for what is quiet between them"),
        (Tab::Peaks, "Peaks", "Clipper, limiter and a loudness to aim for: what makes a finished song loud"),
        (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad"),
    ], |ui| {
        character(ui, x, "Character");
        ui.allocate_ui(vec2(70.0, 32.0), |ui| face::shaped(ui, Form::Field, |ui| turn(ui, owner, x, "mix", "Mix", pct, true)));
    });
    face::page(ui, tab as u8, matches!(owner, Owner::Inner(..)), |ui| match tab {
        Tab::Main => main(ui, owner, x, id, about),
        Tab::Whole => whole(ui, owner, x, id, names),
        Tab::Parts => parts(ui, owner, x, &mut part, names),
        Tab::Hits => hits(ui, owner, x, id, names),
        Tab::Peaks => peaks(ui, owner, x, id),
        Tab::Movement => movement(ui, owner, &mut x.motion, &KNOBS, "comp.threshold"),
    });
    ui.data_mut(|d| d.insert_temp(id, (tab, part)));
}

/// The highest before and after in a short stretch of sound, and how far it was turned down, in dB.
type Step = [f32; 3];
/// What is on the picture: the stretches from left to right, how loud it is, and whether it is the song that plays.
struct Seen {
    steps: Vec<Step>,
    loud: Option<f64>,
    song: bool,
}
/// The last seconds of the song, as they come in.
#[derive(Clone, Default)]
struct Past {
    at: usize,
    part: [f32; 3],
    steps: Vec<Step>,
    /// The sound itself, to measure it as an ear hears it.
    tail: Vec<[f32; 2]>,
    fresh: usize,
    loud: Option<f64>,
}
const STEP: usize = 512;
const STEPS: usize = 560;

fn heard(ui: &Ui, owner: Owner, x: &Loudness, id: Id) -> Seen {
    live(ui, owner, id).unwrap_or_else(|| {
        let kept = id.with("example");
        // A new one for each step of a drag would make the knob slow to follow.
        let old = ui.data(|d| d.get_temp::<(Arc<Loudness>, Arc<(Vec<Step>, Option<f64>)>)>(kept));
        let made = match old {
            Some((_, v)) if ui.input(|i| i.pointer.primary_down()) => v,
            _ => face::kept(ui, kept, x, || example(x)),
        };
        Seen { steps: made.0.clone(), loud: made.1, song: false }
    })
}
fn live(ui: &Ui, owner: Owner, id: Id) -> Option<Seen> {
    let Owner::Effect(insert, slot) = owner else { return None };
    let shared = ui.data(|d| d.get_temp::<Arc<Shared>>(Id::unique("shared")))?;
    let rate = ui.data(|d| d.get_temp::<f32>(Id::unique("rate"))).unwrap_or(48000.0);
    let key = Scope::key(insert, slot);
    if shared.scope.at.swap(key, Relaxed) != key {
        shared.scope.ring.iter().flatten().for_each(|v| v.store(0, Relaxed));
    }
    let now = shared.scope.i.load(Relaxed);
    let kept = id.with("past");
    if !shared.playing.load(Relaxed) {
        ui.data_mut(|d| d.insert_temp(kept, Past { at: now, ..Default::default() }));
        return None;
    }
    ui.ctx().request_repaint();
    let mut p = ui.data_mut(|d| d.remove_temp::<Past>(kept)).unwrap_or_else(|| Past { at: now, ..Default::default() });
    let down = shared.scope.meters.iter().map(|m| f32::from_bits(m.load(Relaxed)).min(0.0)).sum::<f32>();
    while p.at != now {
        // Both sides come added together.
        let v = shared.scope.ring[p.at].each_ref().map(|v| f32::from_bits(v.load(Relaxed)) * 0.5);
        p.tail.push([v[1]; 2]);
        p.fresh += 1;
        p.part = [p.part[0].max(v[0].abs()), p.part[1].max(v[1].abs()), p.part[2] + 1.0];
        if p.part[2] as usize >= STEP {
            p.steps.push([p.part[0], p.part[1], down]);
            p.part = [0.0; 3];
        }
        p.at = (p.at + 1) % Scope::LEN;
    }
    let most = (rate * 3.0) as usize;
    if p.tail.len() > most {
        p.tail.drain(..p.tail.len() - most);
    }
    if p.steps.len() > STEPS {
        p.steps.drain(..p.steps.len() - STEPS);
    }
    if p.fresh as f32 > rate / 4.0 {
        (p.loud, p.fresh) = (crate::listen::loudness(&p.tail, rate), 0);
    }
    let out = Seen { steps: p.steps.clone(), loud: p.loud, song: true };
    ui.data_mut(|d| d.insert_temp(kept, p));
    Some(out)
}
/// Two bars of drums and bass that run through the effect, for when nothing plays.
fn example(x: &Loudness) -> (Vec<Step>, Option<f64>) {
    const RATE: f32 = 32000.0;
    const PART: usize = 160;
    let sixteenth = 60.0 / 174.0 / 4.0;
    let hits = |list: &[usize], t: f32| list.iter().map(|h| t - *h as f32 * sixteenth).filter(|d| *d >= 0.0).fold(None, |_, d| Some(d));
    let mut seed = 1u32;
    let mut buf: Vec<[f32; 2]> = (0..(32.0 * sixteenth * RATE) as usize).map(|i| {
        let t = i as f32 / RATE;
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let hiss = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
        let kick = hits(&[0, 10, 16, 26], t).map_or(0.0, |d| (40.0 * d - 5.0 * (-d * 30.0).exp()).mul_add(std::f32::consts::TAU, 0.0).sin() * (-d * 11.0).exp());
        let snare = hits(&[4, 12, 20, 28, 31], t).map_or(0.0, |d| (hiss * 0.7 + (d * 190.0 * std::f32::consts::TAU).sin() * 0.5) * (-d * 16.0).exp());
        let hat = (t / (2.0 * sixteenth)).fract() * 2.0 * sixteenth;
        let bass = (t * 55.0 * std::f32::consts::TAU).sin() * 0.16;
        [0.62 * kick + 0.55 * snare + hiss * 0.16 * (-hat * 60.0).exp() + bass; 2]
    }).collect();
    let high = |b: &[[f32; 2]]| b.iter().fold(0.0f32, |m, v| m.max(v[0].abs()).max(v[1].abs()));
    let mut player = crate::dsp::loudness::Player::new(RATE);
    let steps = buf.chunks_mut(PART).map(|b| {
        let before = high(b);
        player.run(b, x, &crate::dsp::Scene { rate: RATE, bpm: 174.0, pos: None, ticks: 0.0, key: &[] });
        [before, high(b), player.meters.iter().map(|m| m.min(0.0)).sum()]
    }).collect();
    (steps, crate::listen::loudness(&buf, RATE))
}

/// The level that the picture shows as a line to drag: its name, and what is said before the number.
fn line_of(x: &Loudness, tab: Tab) -> (&'static str, &'static str) {
    let s = &x.sound;
    let (press, lid) = (("comp.threshold", "Turns down from"), ("limit.ceiling", "Ceiling"));
    let (cut, gate) = (("clip.threshold", "Rounds from"), ("gate.threshold", "Silent below"));
    match tab {
        Tab::Hits => gate,
        Tab::Peaks if s.limit.on || !s.clip.on => lid,
        Tab::Peaks => cut,
        Tab::Main if !s.comp.on && s.limit.on => lid,
        Tab::Main if !s.comp.on && s.clip.on => cut,
        Tab::Main if !s.comp.on && s.gate.on => gate,
        _ => press,
    }
}
/// The sound before, pale, and after, dark, with a line to drag, and below it how much is turned down.
fn picture(ui: &mut Ui, r: Rect, x: &mut Loudness, tab: Tab, now: &Seen, about: &str) {
    let fill = face::color(ui);
    let r0 = r.with_max_y(r.bottom() - 62.0);
    let (resp, p) = face::plate(ui, r0, "before and after", fill);
    let (name, says) = line_of(x, tab);
    if let (true, Some((v, k))) = (resp.dragged(), x.sound.knob(name)) {
        let fine = if ui.input(|i| i.modifiers.shift) { 0.1 } else { 1.0 };
        *v = (*v - resp.drag_delta().y / 7.0 * fine).clamp(k.lo, k.hi.min(0.0));
    }
    let half = r0.height() * 0.5;
    let mid = r0.top() + half;
    // Quiet sound is drawn larger than it is, or only peaks would be seen.
    let high = |v: f32| v.clamp(0.0, 1.15).powf(0.62) * half * 0.84;
    let n = now.steps.len();
    for i in 1..4 {
        p.vline(r0.left() + r0.width() * i as f32 / 4.0, r0.y_range(), Stroke::new(1.0, INK.gamma_multiply(0.16)));
    }
    let many = if now.song { STEPS } else { n.max(2) };
    let at = |i: usize| r0.left() + r0.width() * (i + many - n.min(many)) as f32 / (many - 1) as f32;
    for (k, ink) in [(0, INK.gamma_multiply(0.25)), (1, INK)] {
        let top: Vec<Pos2> = now.steps.iter().enumerate().map(|(i, s)| pos2(at(i), mid - high(s[k]).max(0.5))).collect();
        face::fill_to(&p, &top, |i| 2.0 * mid - top[i].y, ink);
    }
    let level = x.sound.knob(name).map_or(0.0, |k| *k.0);
    let y = high(10f32.powf(level / 20.0));
    let c = if resp.hovered() || resp.dragged() { Color32::WHITE } else { TEXT };
    for y in [mid - y, mid + y] {
        p.hline(r0.x_range(), y, Stroke::new(3.0, c));
    }
    let off = match name.split('.').next() {
        Some("limit") => !x.sound.limit.on,
        Some("clip") => !x.sound.clip.on,
        Some("gate") => !x.sound.gate.on,
        _ => !x.sound.comp.on,
    };
    tag(&p, pos2(r0.right() - 12.0, (mid - y).max(r0.top() + 14.0)), Align2::RIGHT_CENTER, format!("{says} {}{}", dbs(level), if off { ", off" } else { "" }));
    note(&p, r0.min + vec2(14.0, 10.0), Align2::LEFT_TOP, about);
    if !now.song {
        note(&p, r0.left_bottom() + vec2(14.0, -10.0), Align2::LEFT_BOTTOM, "An example beat. Play the song to see your own sound");
    }
    face::trim(&p, r0);
    resp.on_hover_cursor(CursorIcon::ResizeVertical).on_hover_text("The sound before, pale, and after, dark. Drag up or down to move the line, and hold Shift for small steps");

    let s = r.with_min_y(r0.bottom() + 6.0);
    let p = ui.painter_at(s);
    p.rect_filled(s, ROUND, EDGE);
    let down: Vec<Pos2> = now.steps.iter().enumerate().map(|(i, v)| pos2(at(i), s.top() + (-v[2] * 1.8).clamp(0.0, s.height()))).collect();
    face::fill_to(&p, &down, |_| s.top(), fill);
    let most = now.steps.iter().fold(0.0f32, |m, v| m.min(v[2]));
    p.text(s.left_bottom() + vec2(14.0, -7.0), Align2::LEFT_BOTTOM, "How much is turned down", FontId::proportional(13.0), DIM);
    let t = if most > -0.1 { "nothing".into() } else { format!("at most {}", dbs(most)) };
    p.text(s.right_bottom() + vec2(-14.0, -7.0), Align2::RIGHT_BOTTOM, t, FontId::proportional(13.0), TEXT);
    face::trim(&p, s);
}
/// How loud it is as an ear hears it, next to what is usual.
fn meter(ui: &mut Ui, r: Rect, loud: Option<f64>) {
    let p = ui.painter_at(r);
    p.rect_filled(r, ROUND, PANEL);
    let x = r.left() + 12.0;
    p.text(pos2(x, r.top() + 12.0), Align2::LEFT_TOP, "How loud it is", bold(13.0), TEXT);
    p.text(pos2(x, r.top() + 32.0), Align2::LEFT_TOP, loud.map_or("-".into(), |l| format!("{l:.1}")), bold(36.0), TEXT);
    p.text(pos2(x, r.top() + 78.0), Align2::LEFT_TOP, "LUFS, loudness as heard", FontId::proportional(12.0), DIM);
    let well = Rect::from_min_max(pos2(x, r.top() + 102.0), pos2(x + 54.0, r.bottom() - 12.0));
    p.rect_filled(well, 6.0, EDGE);
    let y = |l: f32| well.bottom() - ((l + 36.0) / 36.0).clamp(0.0, 1.0) * well.height();
    if let Some(l) = loud {
        p.rect_filled(well.with_min_y(y(l as f32)), 6.0, ACCENT);
    }
    for (l, t) in [(-7.0, "very loud"), (-14.0, "streaming"), (-23.0, "television")] {
        p.rect_filled(Rect::from_center_size(pos2(well.right() + 12.0, y(l)), vec2(8.0, 12.0)), 0.0, CAP);
        p.text(pos2(well.right() + 22.0, y(l)), Align2::LEFT_CENTER, t, FontId::proportional(13.0), DIM);
    }
    ui.interact(r, ui.scope_id().with("how loud"), Sense::hover()).on_hover_text("LUFS is a measure of how loud people hear something, not of its peaks. Streaming services play most songs at about -14. It is measured from both sides added together, over the last three seconds");
}

fn main(ui: &mut Ui, owner: Owner, x: &mut Loudness, id: Id, about: &str) {
    let high = face::tall(ui, 250.0);
    let at = face::places(ui, high, &[0.0, 190.0]);
    let now = heard(ui, owner, x, id);
    picture(ui, at[0], x, Tab::Main, &now, about);
    meter(ui, at[1], now.loud);
    face::picture_ends(ui, at[0].bottom());
    cards(ui, &[1.5, 0.8, 0.55], |ui, i| {
        let dials = |ui: &mut Ui, x: &mut Loudness, list: &[(&str, &str, Fmt)]| turns(ui, Form::Dial(54.0), owner, x, "", list);
        match i {
            0 => {
                title_on(ui, &mut x.sound.comp.on, "Compressor: turns loud moments down");
                dials(ui, x, &[("comp.threshold", "From", dbs), ("comp.ratio", "How strongly", to_one), ("comp.attack", "Grips in", secs), ("comp.release", "Lets go in", secs), ("comp.gain", "Volume after", level_db)]);
            }
            1 => {
                title_on(ui, &mut x.sound.limit.on, "Limiter: nothing gets past the ceiling");
                dials(ui, x, &[("limit.gain", "Louder", dbs), ("limit.ceiling", "Ceiling", ceiling)]);
            }
            _ => {
                title_on(ui, &mut x.sound.aim.on, "Aim for a loudness");
                dials(ui, x, &[("aim.loud", "Aim", lufs)]);
            }
        }
    });
    macros(ui, owner, &mut x.motion, true);
}
/// The picture over the whole width, for the other tabs.
fn stage(ui: &mut Ui, owner: Owner, x: &mut Loudness, id: Id, tab: Tab, least: f32) {
    let r = face::places(ui, face::tall(ui, least), &[0.0])[0];
    let now = heard(ui, owner, x, id);
    picture(ui, r, x, tab, &now, "");
    face::picture_ends(ui, r.bottom());
}

/// How loud comes in, from left to right, and how loud goes out, upwards, from -60 to 0 dB.
fn bend(ui: &mut Ui, r: Rect, x: &mut Loudness, i: usize, fill: Color32) -> Response {
    let (c, p) = face::plate(ui, r, &format!("curve {i}"), fill);
    let at = |a: f32, b: f32| pos2(r.left() + (a / 60.0 + 1.0) * r.width(), r.bottom() - (b / 60.0 + 1.0).clamp(0.0, 1.0) * r.height());
    let g = *x.sound.grip(i);
    let drawn = g.rule == Rule::Drawn;
    let d = &x.curves.0[i];
    let line: Vec<Pos2> = (0..=120).map(|n| {
        let v = n as f32 / 2.0 - 60.0;
        at(v, match (g.on, drawn) {
            (false, _) => v,
            (_, true) => d.height(n as f32 / 120.0) * 60.0 - 60.0,
            _ => v + crate::dsp::loudness::turned(&g, v as f64) as f32,
        })
    }).collect();
    face::fill_to(&p, &line, |_| r.bottom(), INK);
    p.extend(Shape::dashed_line(&[at(-60.0, -60.0), at(0.0, 0.0)], Stroke::new(1.0, INK.gamma_multiply(0.4)), 6.0, 6.0));
    if g.on && !drawn {
        p.vline(at(g.threshold, 0.0).x, r.y_range(), Stroke::new(2.0, TEXT));
    }
    face::trim(&p, r);
    c
}

fn whole(ui: &mut Ui, owner: Owner, x: &mut Loudness, id: Id, names: &[String]) {
    let high = face::tall(ui, 220.0);
    let wide = ui.available_width() * 0.36;
    let at = face::places(ui, high, &[wide, 0.0]);
    let fill = face::color(ui);
    if x.sound.comp.rule == Rule::Drawn {
        ui.scope_builder(UiBuilder::new().max_rect(at[0]), |ui| sketch(ui, &mut x.curves.0[3], straight(), at[0].height(), at[0].width()));
    } else {
        let c = bend(ui, at[0], x, 3, fill);
        if c.dragged() {
            let (d, g) = (c.drag_delta(), &mut x.sound.comp);
            g.threshold = (g.threshold + d.x / at[0].width() * 60.0).clamp(-60.0, 0.0);
            g.ratio = (g.ratio * (d.y * 0.012).exp()).clamp(0.4, 30.0);
        }
        let p = ui.painter_at(at[0]);
        note(&p, at[0].min + vec2(14.0, 10.0), Align2::LEFT_TOP, "Comes out");
        p.text(at[0].max - vec2(12.0, 10.0), Align2::RIGHT_BOTTOM, "Goes in", bold(13.0), TEXT);
        c.on_hover_cursor(CursorIcon::Move).on_hover_text("How loud comes in, from left to right, and how loud goes out, upwards. From -60 to 0 dB. The dashed line is no change. Drag sideways for where it begins, and up or down for how strongly");
    }
    let now = heard(ui, owner, x, id);
    picture(ui, at[1], x, Tab::Whole, &now, "");
    face::picture_ends(ui, at[0].bottom());
    grip(ui, owner, x, 3, names);
}

/// Everything about one compressor.
fn grip(ui: &mut Ui, owner: Owner, x: &mut Loudness, i: usize, names: &[String]) {
    let head = format!("{}.", GRIPS[i]);
    cards(ui, &[1.0], |ui, _| {
        let name = if i == 3 { "Compressor: turns loud moments down".into() } else { format!("{}: compressor", PARTS[i]) };
        ui.horizontal(|ui| {
            check_on(ui, &mut x.sound.grip(i).on, &name);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(h) = face::segments(ui, Some(x.sound.grip(i).hear), Heard::ALL, Heard::label) {
                    x.sound.grip(i).hear = h;
                }
                let rule = &mut x.sound.grip(i).rule;
                choose(ui, "rule", rule, Rule::ALL, Rule::label);
                ui.label(RichText::new("Decided by").color(DIM)).on_hover_text("Knobs: the knobs below. Drawn: a curve that you draw decides how loud comes out");
            });
        });
        if !x.sound.grip(i).on {
            ui.set_opacity(0.45);
        }
        let list = [("threshold", "From", dbs as Fmt), ("ratio", "How strongly", to_one), ("knee", "Begins gently over", dbs), ("attack", "Grips in", secs), ("release", "Lets go in", secs), ("gain", "Volume after", level_db), ("mix", "Mix", pct)];
        let drawn = x.sound.grip(i).rule == Rule::Drawn;
        fields(ui, owner, x, &head, if drawn { &list[3..] } else { &list });
        if drawn && i < 3 {
            let wide = ui.available_width();
            sketch(ui, &mut x.curves.0[i], straight(), 150.0, wide);
        }
    });
    cards(ui, &[1.2, 1.0], |ui, n| {
        if n == 0 {
            title(ui, "How it grips and lets go");
            fields(ui, owner, x, &head, &[
                ("attack_curve", "Grip, shape", plain), ("release_curve", "Letting go, shape", plain), ("release_late", "Second half in", zero_off), ("sustain", "Holds on", zero_off),
                ("most", "Never more than", dbs), ("link", "Both sides alike", pct),
            ]);
            face::line(ui, |ui| {
                check(ui, &mut x.sound.grip(i).smart, "Fast after short peaks").on_hover_text("Lets go fast after a short peak and slowly after a long loud part, so that it does not pump");
                if i == 3 {
                    ui.label(RichText::new("Acts before the peak").color(DIM)).on_hover_text("For all compressors. The sound comes out later by that, which the app evens out");
                    choose(ui, "look", &mut x.sound.whole.look, Look::ALL, Look::label);
                }
            });
        } else {
            title(ui, "What it listens to");
            fields(ui, owner, x, &head, &[("low_cut", "Not below", low_off), ("high_cut", "Not above", high_off)]);
            face::line(ui, |ui| {
                named(ui, "Looks at", |ui| choose(ui, "measure", &mut x.sound.grip(i).measure, Measure::ALL, Measure::label));
                named(ui, "Other track", |ui| key(ui, x, names));
                named(ui, " ", |ui| check(ui, &mut x.sound.grip(i).key, "Listen to that track").on_hover_text("Turns down when another track plays, such as the kick: ducking, or sidechain"));
            });
        }
    });
    cards(ui, &[0.7, 1.0, 1.0], |ui, n| match n {
        0 => {
            title(ui, "Lifts what is quiet");
            fields(ui, owner, x, &head, &[("lift", "By up to", dbs), ("lift_below", "Below", dbs)]);
        }
        1 => {
            title(ui, "Rounds the wave");
            fields(ui, owner, x, &head, &[("soft", "From", full_off), ("top", "Never above", dbs), ("uneven", "One half more", pct)]);
        }
        _ => {
            title(ui, "Before and after");
            let g = x.sound.grip(i);
            named(ui, "Character", |ui| choose(ui, "character", &mut g.character, Character::ALL, Character::label));
            fields(ui, owner, x, &head, &[("input", "Volume in", dbs), ("width", "Width", pct)]);
        }
    });
}
/// A title with a switch, next to which other things stay as clear as they are.
fn check_on(ui: &mut Ui, on: &mut bool, text: &str) {
    ui.scope(|ui| title_on(ui, on, text));
}
fn key(ui: &mut Ui, x: &mut Loudness, names: &[String]) {
    let k = &mut x.sound.whole.key_from;
    let name = |i: usize| if i == 0 { "Itself" } else { names.get(i).map_or("?", |n| n.as_str()) };
    ComboBox::from_id_salt("key").width(120.0).selected_text(name(*k)).show_ui(ui, |ui| {
        for i in 0..names.len() {
            ui.selectable_value(k, i, name(i));
        }
    });
}

fn parts(ui: &mut Ui, owner: Owner, x: &mut Loudness, part: &mut usize, names: &[String]) {
    *part = (*part).min(2);
    let high = face::tall(ui, 190.0);
    let at = face::places(ui, high, &[0.0, 0.0, 0.0]);
    let (low, top) = (hz(x.sound.split.low), hz(x.sound.split.high));
    for (i, says) in [format!("up to {low}"), format!("{low} to {top}"), format!("from {top}")].into_iter().enumerate() {
        let on = *part == i;
        let fill = if on { ACCENT } else { face::color(ui) };
        let c = bend(ui, at[i], x, i, fill);
        if c.clicked() {
            *part = i;
        }
        let p = ui.painter_at(at[i]);
        note(&p, at[i].min + vec2(14.0, 10.0), Align2::LEFT_TOP, PARTS[i]);
        p.text(at[i].min + vec2(14.0, 28.0), Align2::LEFT_TOP, says, FontId::proportional(13.0), INK);
        let works = x.sound.split.on && x.sound.grip(i).on;
        p.text(at[i].max - vec2(14.0, 10.0), Align2::RIGHT_BOTTOM, if works { "Goes in" } else { "untouched" }, bold(13.0), TEXT);
        c.widget_info(|| WidgetInfo::selected(Role::Button, true, on, PARTS[i]));
        c.on_hover_text("Click to change this part below. How loud comes in, from left to right, and how loud goes out, upwards. The dashed line is no change");
    }
    face::picture_ends(ui, at[0].bottom());
    cards(ui, &[1.0], |ui, _| {
        title_on(ui, &mut x.sound.split.on, "Works on bass, middle and treble apart");
        fields(ui, owner, x, "split.", &[("low", "Bass ends at", hz), ("high", "Treble begins at", hz), ("mix", "Mix of the three", pct)]);
        face::line(ui, |ui| {
            let s = &mut x.sound.split;
            ui.add_enabled_ui(!s.linear, |ui| {
                ui.label(RichText::new("Bass parted").color(DIM));
                choose(ui, "low slope", &mut s.low_slope, Grade::ALL, Grade::label);
                ui.label(RichText::new("Treble parted").color(DIM));
                choose(ui, "high slope", &mut s.high_slope, Grade::ALL, Grade::label);
            });
            check(ui, &mut s.linear, "No shift in time, for a finished song").on_hover_text("Parts them without shifting anything in time. Adds a delay of 11 ms, which is evened out");
        });
    });
    let i = *part;
    ui.push_id(("part", i), |ui| {
        if !x.sound.split.on {
            ui.set_opacity(0.45);
        }
        grip(ui, owner, x, i, names);
    });
}

fn hits(ui: &mut Ui, owner: Owner, x: &mut Loudness, id: Id, names: &[String]) {
    stage(ui, owner, x, id, Tab::Hits, 220.0);
    cards(ui, &[1.0, 1.0], |ui, i| if i == 0 {
        title_on(ui, &mut x.sound.gate.on, "Gate: silence for what is quiet");
        fields(ui, owner, x, "gate.", &[
            ("threshold", "Opens at", dbs), ("floor", "Turned down to", level_db), ("back", "Closes later by", dbs), ("attack", "Opens in", secs), ("hold", "Stays open", secs),
            ("release", "Closes in", secs), ("low_cut", "Not below", low_off), ("high_cut", "Not above", high_off),
        ]);
        face::line(ui, |ui| {
            check(ui, &mut x.sound.gate.key, "Another track opens it");
            if x.sound.gate.key {
                key(ui, x, names);
            }
        });
    } else {
        title_on(ui, &mut x.sound.punch.on, "Punch: the start and the tail of each hit");
        turns(ui, Form::Dial(54.0), owner, x, "punch.", &[("attack", "Start", dbs), ("release", "Tail", dbs)]);
        ui.push_id("rest", |ui| {
            fields(ui, owner, x, "punch.", &[("split", "Not below", low_off), ("drive", "Distortion", dbs), ("high_level", "Changed part", level_db), ("low_level", "Part left alone", level_db)]);
        });
        face::line(ui, |ui| {
            let p = &mut x.sound.punch;
            named(ui, "A start is", |ui| choose(ui, "start", &mut p.attack_shape, Edge::ALL, Edge::label));
            named(ui, "A tail is", |ui| choose(ui, "tail", &mut p.release_shape, Edge::ALL, Edge::label));
        });
    });
}

fn peaks(ui: &mut Ui, owner: Owner, x: &mut Loudness, id: Id) {
    stage(ui, owner, x, id, Tab::Peaks, 210.0);
    cards(ui, &[1.0], |ui, _| {
        title_on(ui, &mut x.sound.clip.on, "Clipper: rounds off the peaks");
        cells(ui, Form::Field, 7, |ui, i| {
            let list = [("clip.drive", "Volume before", dbs as Fmt), ("clip.threshold", "Rounds from", dbs), ("clip.shape", "Soft, hard", pct), ("clip.ceiling", "Never above", dbs), ("clip.gain", "Volume after", dbs), ("clip.mix", "Mix", pct)];
            match list.get(i) {
                Some((k, label, f)) => _ = turn(ui, owner, x, k, label, *f, true),
                None => named(ui, "Character", |ui| choose(ui, "clip character", &mut x.sound.clip.character, Character::ALL, Character::label)),
            }
        });
    });
    cards(ui, &[1.0], |ui, _| {
        title_on(ui, &mut x.sound.limit.on, "Limiter: nothing gets past the ceiling");
        fields(ui, owner, x, "limit.", &[
            ("gain", "Louder", dbs), ("ceiling", "Ceiling", ceiling), ("attack", "Begins before a peak", secs), ("release", "Comes back in", secs), ("sustain", "Stays down", zero_off),
            ("soft", "Rounds before it", full_off), ("attack_curve", "Grip, shape", plain), ("release_curve", "Letting go, shape", plain), ("link", "Both sides alike", pct),
        ]);
        face::line(ui, |ui| {
            let l = &mut x.sound.limit;
            ui.label(RichText::new("Character").color(DIM));
            choose(ui, "limit character", &mut l.character, Character::ALL, Character::label);
            check(ui, &mut l.between, "Peaks between samples too").on_hover_text("Also catches peaks between the samples, which players and MP3 files would bring out");
            check(ui, &mut l.smart, "Fast after short peaks");
        });
    });
    cards(ui, &[1.0, 1.3], |ui, i| if i == 0 {
        title_on(ui, &mut x.sound.aim.on, "Aim for a loudness");
        fields(ui, owner, x, "aim.", &[("loud", "Aim", lufs), ("most", "At most by", dbs), ("speed", "Gets there in", secs)]);
    } else {
        title(ui, "The whole effect");
        fields(ui, owner, x, "", &[("input", "Volume in", dbs), ("level", "Volume out", dbs), ("low_cut", "Low cut", rumble)]);
        face::line(ui, |ui| {
            check(ui, &mut x.sound.whole.even, "As loud as before").on_hover_text("Keeps the result as loud as the sound that comes in, so that you judge the tone and are not fooled by loudness. Switch it off when you are done");
            check(ui, &mut x.sound.whole.fine, "Finer, costs power").on_hover_text("Rounds the wave off at twice the rate: cleaner treble for more computer power");
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_shows_what_a_limiter_does() {
        let mut x = Loudness::default();
        x.sound.comp.on = false;
        let (plain, before) = example(&x);
        assert!(plain.iter().all(|s| (s[0] - s[1]).abs() < 0.05 && s[2] > -0.1), "nothing is on");
        (x.sound.limit.on, x.sound.limit.gain, x.sound.limit.ceiling) = (true, 12.0, -1.0);
        let (pressed, after) = example(&x);
        assert!(pressed.iter().all(|s| s[1] <= 0.9) && pressed.iter().any(|s| s[2] < -3.0));
        assert!(after > before);
    }
    #[test]
    fn every_name_is_a_knob() {
        let mut s = LoudSound::default();
        for (i, (k, n)) in KNOBS.iter().enumerate() {
            assert!(s.knob(k).is_some() && linkable(k), "{k}");
            assert!(KNOBS[..i].iter().all(|o| o.1 != *n), "{n}");
        }
    }
}
