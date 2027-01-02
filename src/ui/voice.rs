//! Voice on the screen.

use super::face::{self, Form, cards, cells, check, mix, named, note, title, title_on};
use super::large::{character, header, level_db, look_id, take_link, turn};
use super::moves::{Named, macros, movement, ready_patterns, sketch};
use super::widgets::*;
use super::*;
use crate::bass::Character;
use crate::engine::{Scope, Shared};
use crate::moves::Drawn;
use crate::voice::*;
use std::f32::consts::TAU;
use std::sync::LazyLock;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Tune,
    Harmony,
    Robot,
    Movement,
}
type Fmt = fn(f32) -> String;

/// Every knob that a link may turn, by the name people see.
static KNOBS: LazyLock<Vec<Named>> = LazyLock::new(|| {
    let list = [
        ("mix", "Mix"), ("level", "Volume"), ("lead", "Voice: volume"), ("low_cut", "Low cut"), ("soften", "Soften s"), ("soften_from", "Soften s: from"), ("tune.amount", "Tune: amount"),
        ("tune.speed", "Tune: time to be in tune"), ("tune.natural", "Tune: own trembling"), ("tune.glide", "Tune: slide"), ("tune.stick", "Tune: stick"), ("tune.transpose", "Tune: half notes"),
        ("tune.fine", "Tune: fine"), ("tune.reference", "Tune: A is"), ("tune.throat", "Throat"), ("tune.throat_follows", "Throat follows"), ("tune.sure", "Tune: how clear"),
        ("vibrato.depth", "Vibrato"), ("vibrato.rate", "Vibrato: speed"), ("vibrato.after", "Vibrato: waits"), ("vibrato.grow", "Vibrato: grows"), ("harmony.level", "Harmony"),
        ("harmony.spread", "Harmony: spread"), ("harmony.breath", "Harmony: breath"), ("harmony.loose", "Harmony: loose"), ("harmony.glide", "Harmony: slide"), ("harmony.velocity", "Harmony: touch"),
        ("robot.amount", "Robot"), ("robot.bands", "Robot: bands"), ("robot.low", "Robot: from"), ("robot.high", "Robot: up to"), ("robot.width", "Robot: width"), ("robot.attack", "Robot: attack"),
        ("robot.release", "Robot: release"), ("robot.throat", "Robot: vowels"), ("robot.full", "Robot: even synth"), ("robot.consonants", "Robot: consonants"), ("robot.air", "Robot: air"),
        ("robot.air_from", "Robot: air from"), ("robot.level", "Robot: volume"), ("synth.note", "Synth: note"), ("synth.octave", "Synth: octave"), ("synth.fine", "Synth: fine"), ("synth.saw", "Synth: saw"),
        ("synth.pulse", "Synth: pulse"), ("synth.pulse_width", "Synth: pulse shape"), ("synth.sub", "Synth: octave below"), ("synth.noise", "Synth: noise"), ("synth.copies", "Synth: copies"),
        ("synth.detune", "Synth: apart"), ("synth.wide", "Synth: wide"), ("synth.glide", "Synth: slide"), ("synth.release", "Synth: release"),
    ];
    let mut all: Vec<Named> = list.iter().map(|(k, n)| (k.to_string(), n.to_string())).collect();
    for i in 1..=SINGERS {
        for (k, n) in [("interval", "interval"), ("level", "volume"), ("pan", "place"), ("throat", "throat"), ("fine", "fine"), ("late", "later")] {
            all.push((format!("voice{i}.{k}"), format!("Voice {i}: {n}")));
        }
    }
    all
});

fn below(v: f32) -> String {
    if v <= 20.0 { "off".into() } else { hz(v) }
}
fn key_name(v: f32) -> String {
    let k = v.round() as i32;
    format!("{}{}", NAMES[k.rem_euclid(12) as usize], k.div_euclid(12) - 1)
}
fn hundredths(v: f32) -> String {
    format!("{v:.0}")
}
fn step_count(v: f32) -> String {
    format!("{:+.0}", v.round())
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut Voice, inserts: &[String]) {
    let id = look_id(owner);
    let mut tab = ui.data(|d| d.get_temp::<Tab>(id)).unwrap_or_default();
    take_link(ui, owner, &mut x.motion);
    face::dress(ui, face::VOICE);
    let about = header(ui, owner, x, id, face::VOICE);
    face::tabs(ui, &mut tab, &[
        (Tab::Tune, "In tune", "Puts the voice in tune, moves it, and changes the size of the throat"),
        (Tab::Harmony, "Harmony", "Up to four more voices that sing along"),
        (Tab::Robot, "Robot", "A synth that speaks the words, known as a vocoder"),
        (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad"),
    ], |ui| character(ui, x, "Character"));
    face::page(ui, tab as u8, matches!(owner, Owner::Inner(..)), |ui| {
        match tab {
            Tab::Tune => tune(ui, owner, x, id, about),
            Tab::Harmony => harmony(ui, owner, x, id, about),
            Tab::Robot => robot(ui, owner, x, inserts, about),
            Tab::Movement => return movement(ui, owner, &mut x.motion, &KNOBS, "tune.transpose"),
        }
        macros(ui, owner, &mut x.motion, true);
    });
    ui.data_mut(|d| d.insert_temp(id, tab));
}

/// What was sung and what came out, moment by moment: when, and both as key numbers.
type Heights = Vec<(f64, f32, f32)>;
/// A moment of the line that is drawn: where from left to right, what is sung, what comes out, and the note it goes to.
#[derive(Clone, Copy)]
struct At {
    x: f32,
    sung: f32,
    out: f32,
    to: f32,
}

/// One sung line to show the settings with: when each note starts and ends, and how high it is, a little out of tune as
/// people are.
const SONG: [(f32, f32, f32); 9] = [
    (0.01, 0.1, 60.35), (0.105, 0.17, 62.3), (0.175, 0.3, 63.72), (0.315, 0.38, 65.4), (0.385, 0.53, 67.22), (0.56, 0.62, 65.25), (0.625, 0.71, 63.75), (0.715, 0.8, 62.35), (0.805, 0.99, 59.7),
];
/// The note that is in tune and nearest. The one it was on before is nearer by `stick`.
fn nearest(mask: u16, p: f32, before: Option<i32>, stick: f32) -> i32 {
    let far = |n: i32| (p - n as f32).abs() - if before == Some(n) { stick } else { 0.0 };
    let low = p.floor() as i32;
    (low - 7..low + 9).filter(|n| mask >> n.rem_euclid(12) & 1 == 1).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(low)
}
/// What the settings make of that line, worked out a hundredth of a second at a time.
fn example(x: &Voice) -> Vec<Vec<At>> {
    const LONG: f32 = 8.0;
    const RATE: f32 = 90.0;
    let (t, v, mask) = (x.sound.tune, x.sound.vibrato, x.allowed());
    let soft = |s: f32| 1.0 - (-1.0 / RATE / (s / 3.0).max(0.001)).exp();
    let moved = t.transpose + t.fine / 100.0 + 12.0 * (t.reference / 440.0).log2();
    let (mut goal, mut note) = (None::<f32>, None);
    SONG.iter().map(|&(a, b, mid)| {
        let long = (b - a) * LONG;
        let mut by = 0.0;
        (0..=(long * RATE) as usize).map(|i| {
            let s = i as f32 / RATE;
            let sung = mid - 0.9 * (-s / 0.05).exp() + 0.32 * (s * TAU * 5.3).sin() * ((s - 0.25) * 2.2).clamp(0.0, 1.0) - 0.35 * (s - long + 0.12).max(0.0) / 0.12 + 0.06 * (s * 3.1 + mid).sin();
            let at = a + s / LONG;
            if !t.on {
                return At { x: at, sung, out: sung, to: sung.round() };
            }
            let n = nearest(mask, 0.6 * mid + 0.4 * sung, note, t.stick);
            note = Some(n);
            let g = goal.map_or(n as f32, |g| g + (n as f32 - g) * soft(t.glide));
            goal = Some(g);
            let free = x.leave >> (mid.round() as i32).rem_euclid(12) & 1 == 1;
            let want = if free { 0.0 } else { g - (t.natural * mid + (1.0 - t.natural) * sung) };
            by += (want - by) * soft(t.speed);
            let shake = v.depth / 100.0 * (s * TAU * v.rate).sin() * ((s - v.after) / v.grow.max(0.01)).clamp(0.0, 1.0);
            At { x: at, sung, out: sung + by * t.amount + moved + shake, to: n as f32 + moved.round() }
        }).collect()
    }).collect()
}
/// The line that is sung now, or else the example. Says which of them it is.
fn melody(ui: &Ui, owner: Owner, x: &Voice, id: Id) -> (Vec<Vec<At>>, bool) {
    let key = id.with("heights");
    let (mut line, mut with) = ui.data(|d| d.get_temp::<(Arc<Heights>, Arc<VoiceSound>)>(key)).unwrap_or_default();
    let mut playing = false;
    if let Owner::Effect(insert, slot) = owner
        && let Some(shared) = ui.data(|d| d.get_temp::<Arc<Shared>>(Id::unique("shared")))
    {
        let at = Scope::key(insert, slot);
        if shared.scope.at.swap(at, Relaxed) != at {
            shared.scope.notes.iter().for_each(|v| v.store(f32::NAN.to_bits(), Relaxed));
        }
        playing = shared.playing.load(Relaxed);
        if playing {
            let now = ui.input(|i| i.time);
            let [sung, out] = [0, 1].map(|i| f32::from_bits(shared.scope.notes[i].load(Relaxed)));
            let list = Arc::make_mut(&mut line);
            list.retain(|v| now - v.0 < 5.0 && v.0 < now);
            list.push((now, sung, out));
            with = Arc::new(x.sound);
            ui.data_mut(|d| d.insert_temp(key, (line.clone(), with.clone())));
            ui.ctx().request_repaint();
        }
    }
    let heard = line.iter().any(|v| v.1.is_finite() && v.2.is_finite());
    // What was heard stays until a knob is turned, because then the example shows more.
    if !heard || !playing && *with != x.sound {
        return (example(x), false);
    }
    let end = line.last().map_or(0.0, |v| v.0);
    let mask = x.allowed();
    let mut runs: Vec<Vec<At>> = vec![];
    let mut last = f32::NAN;
    for v in line.iter() {
        let fine = v.1.is_finite() && v.2.is_finite();
        if fine {
            // A gap or a jump starts a new stroke.
            if !((v.2 - last).abs() < 3.0) {
                runs.push(vec![]);
            }
            let at = At { x: 1.0 - ((end - v.0) / 5.0) as f32, sung: v.1, out: v.2, to: nearest(mask, v.2, None, 0.0) as f32 };
            runs.last_mut().unwrap().push(at);
        }
        last = if fine { v.2 } else { f32::NAN };
    }
    (runs, true)
}

/// Stripes for the notes that are not in tune, with names beside the others. Gives where a height lies.
fn stripes(p: &Painter, r: Rect, mask: u16, all: &[f32], room: f32) -> impl Fn(f32) -> f32 + use<> {
    let (low, high) = all.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let (low, high) = if low > high { (60.0, 67.0) } else { (low, high) };
    let (low, high) = (low.floor() - room - 0.5, high.ceil() + room + 0.5);
    let row = r.height() / (high - low);
    let (top, left) = (r.top(), r.left());
    let y = move |k: f32| top + (high - k) * row;
    for k in low.ceil() as i32..=high as i32 {
        if mask >> k.rem_euclid(12) & 1 == 0 {
            p.rect_filled(Rect::from_x_y_ranges(r.x_range(), y(k as f32 + 0.5)..=y(k as f32 - 0.5)), 0.0, INK.gamma_multiply(0.13));
        } else if (row > 13.0 || k % 2 == 0 && row > 7.0 || k.rem_euclid(12) == 0) && y(k as f32) > r.top() + 8.0 && y(k as f32) < r.bottom() - 8.0 {
            p.text(pos2(left + 14.0, y(k as f32)), Align2::LEFT_CENTER, key_name(k as f32), bold(12.0), INK);
        }
    }
    face::trim(p, r);
    y
}
fn stroke(p: &Painter, r: Rect, runs: &[Vec<At>], y: impl Fn(&At) -> f32, thick: f32, c: Color32) {
    let (left, wide) = (r.left() + 54.0, r.width() - 68.0);
    for run in runs {
        let line: Vec<Pos2> = run.iter().map(|a| pos2(left + a.x * wide, y(a))).collect();
        p.add(epaint::Shape::line(line, Stroke::new(thick, c)));
    }
}
/// What is said about the picture, at its top and its bottom.
fn words(p: &Painter, r: Rect, about: &str, heard: bool) {
    note(p, r.left_top() + vec2(54.0, 8.0), Align2::LEFT_TOP, about);
    let what = if heard { "The last five seconds" } else { "An example. While the song plays, what is sung shows here" };
    note(p, r.left_bottom() + vec2(54.0, -8.0), Align2::LEFT_BOTTOM, what);
}

/// Twelve keys to click: which notes are in tune, and which are left alone.
fn keys(ui: &mut Ui, x: &mut Voice) {
    let mask = x.allowed();
    for (i, r) in face::slots(ui, 12, 12, 34.0, 4.0).into_iter().enumerate() {
        let name = NAMES[i];
        let c = ui.interact(r, ui.scope_id().with(("note", i)), Sense::click());
        let on = mask >> i & 1 == 1;
        let free = x.leave >> i & 1 == 1;
        let p = ui.painter();
        p.rect_filled(r, 6.0, if on { face::color(ui) } else if c.hovered() { RAISED } else { PANEL });
        p.text(r.center(), Align2::CENTER_CENTER, name, bold(13.0), if on { INK } else { DIM });
        if free {
            p.rect_filled(Rect::from_min_max(pos2(r.left() + 6.0, r.bottom() - 7.0), r.max - vec2(6.0, 3.0)), 2.0, TEXT);
        }
        if c.hovered() {
            p.rect_stroke(r, 6.0, Stroke::new(1.0, TEXT), StrokeKind::Inside);
        }
        if c.clicked() && (mask ^ 1 << i) != 0 {
            x.own = mask ^ 1 << i;
            x.sound.tune.scale = Scale::Own;
        }
        if c.secondary_clicked() {
            x.leave ^= 1 << i;
        }
        c.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, on, name));
        c.on_hover_text(format!("{name}: click to make it right or wrong. Right-click to leave it as it is sung, which is shown by an ivory line"));
    }
}
/// Which channel plays the notes that are followed.
fn player(ui: &mut Ui, x: &mut Voice, id: &str) {
    let names = ui.data(|d| d.get_temp::<Arc<Vec<String>>>(Id::unique("channels"))).unwrap_or_default();
    let now = x.from.and_then(|c| names.get(c)).map_or("Choose a channel", |n| n);
    named(ui, "Notes come from", |ui| {
        ComboBox::from_id_salt(id).selected_text(now).truncate().show_ui(ui, |ui| {
            for (i, n) in names.iter().enumerate() {
                ui.selectable_value(&mut x.from, Some(i), n);
            }
        }).response.on_hover_text("Draw the notes in the piano roll of this channel, or play them on a keyboard. Mute the channel if you don't want to hear it: its notes still count");
    });
}

fn tune(ui: &mut Ui, owner: Owner, x: &mut Voice, id: Id, about: &str) {
    let (wide, high, c) = (ui.available_width(), face::tall(ui, 180.0), face::color(ui));
    let (r, resp, p) = face::stage(ui, wide, high, c);
    face::picture_ends(ui, r.bottom());
    let (runs, heard) = melody(ui, owner, x, id);
    let y = stripes(&p, r, x.allowed(), &runs.iter().flatten().flat_map(|a| [a.sung, a.out]).collect::<Vec<_>>(), 1.0);
    stroke(&p, r, &runs, |a| y(a.sung), 2.5, INK.gamma_multiply(0.5));
    stroke(&p, r, &runs, |a| y(a.out), 6.0, INK);
    words(&p, r, about, heard);
    note(&p, r.right_bottom() - vec2(14.0, 8.0), Align2::RIGHT_BOTTOM, "Pale: as sung. Dark: as it comes out");
    resp.on_hover_text("The melody of the voice. The stripes without shade are the notes that are in tune");
    keys(ui, x);
    cards(ui, &[1.0], |ui, _| {
        let on = x.sound.tune.on;
        let all: [(&str, &str, Fmt); 8] = [
            ("tune.amount", "Amount", pct), ("tune.speed", "In tune after", secs), ("tune.natural", "Natural", pct), ("tune.transpose", "Note", semis), ("tune.throat", "Throat", semis),
            ("vibrato.depth", "Vibrato", hundredths), ("mix", "Mix", pct), ("level", "Volume", level_db),
        ];
        cells(ui, Form::Dial(76.0), 8, |ui, i| {
            let (k, label, f) = all[i];
            turn(ui, owner, x, k, label, f, on || i > 5);
        });
    });
    cards(ui, &[1.35, 0.8, 0.55], |ui, i| match i {
        0 => {
            title_on(ui, &mut x.sound.tune.on, "In tune").on_hover_text("For one voice that sings one note at a time");
            let notes = x.sound.tune.by == Guide::Notes;
            mix(ui, if notes { &[130.0, 150.0, 110.0] } else { &[130.0, 64.0, 150.0] }, |ui, i| {
                let t = &mut x.sound.tune;
                match i {
                    0 => named(ui, "Goes", |ui| choose(ui, "by", &mut t.by, Guide::ALL, Guide::label)),
                    1 if notes => player(ui, x, "tune from"),
                    1 => _ = ui.scope(|ui| named(ui, "Key", |ui| choose(ui, "key", &mut t.key, Root::ALL, Root::label))).response.on_hover_text("The note on which the song comes to rest"),
                    _ if notes => _ = named(ui, " ", |ui| check(ui, &mut t.exact, "Exact octave").on_hover_text("Goes to exactly the note that is played. Off stays in the octave that is sung")),
                    _ => _ = ui.scope(|ui| named(ui, "Scale", |ui| choose(ui, "scale", &mut t.scale, Scale::ALL, Scale::label))).response.on_hover_text("Which notes belong to the key"),
                }
            });
            mix(ui, &[74.0, 74.0, 74.0, 110.0], |ui, i| match i {
                0 => _ = turn(ui, owner, x, "tune.glide", "Slide", secs, true),
                1 => _ = turn(ui, owner, x, "tune.stick", "Stick", semis, true),
                2 => _ = turn(ui, owner, x, "tune.sure", "How clear", pct, true),
                _ => named(ui, "Character", |ui| choose(ui, "tune character", &mut x.sound.tune.character, Character::ALL, Character::label)),
            });
        }
        1 => {
            title(ui, "Note and throat");
            let on = x.sound.tune.on;
            let all: [(&str, &str, Fmt); 4] = [("tune.fine", "Fine", hundredths), ("tune.reference", "A is", hz2), ("tune.throat_follows", "Throat follows note", pct), ("lead", "Voice volume", level_db)];
            mix(ui, &[120.0; 4], |ui, i| _ = turn(ui, owner, x, all[i].0, all[i].1, all[i].2, on || i == 3));
        }
        _ => {
            title(ui, "Vibrato").on_hover_text("Trembling that is added. Turn up the large knob Vibrato first");
            let on = x.sound.tune.on && x.sound.vibrato.depth > 0.0;
            let all: [(&str, &str, Fmt); 3] = [("vibrato.rate", "Speed", hz2), ("vibrato.after", "Waits", secs), ("vibrato.grow", "Grows in", secs)];
            mix(ui, &[140.0, 66.0, 66.0], |ui, i| _ = turn(ui, owner, x, all[i].0, all[i].1, all[i].2, on));
        }
    });
    cards(ui, &[1.0, 1.3], |ui, i| {
        if i == 0 {
            title(ui, "Clean up first");
            let used = x.sound.whole.soften > 0.0;
            let all: [(&str, &str, Fmt); 3] = [("low_cut", "Low cut", below), ("soften", "Soften s", pct), ("soften_from", "From", hz)];
            mix(ui, &[74.0; 3], |ui, i| _ = turn(ui, owner, x, all[i].0, all[i].1, all[i].2, used || i < 2));
        } else {
            title(ui, "What it hears, and what you hear");
            let w = &mut x.sound.whole;
            mix(ui, &[110.0; 3], |ui, i| match i {
                0 => _ = ui.scope(|ui| named(ui, "It hears", |ui| choose(ui, "lowest", &mut w.lowest, Lowest::ALL, Lowest::label))).response.on_hover_text("The lowest voice it understands. Lower takes longer to hear, which the app evens out"),
                1 => named(ui, "From", |ui| choose(ui, "listen", &mut w.listen, Ears::ALL, Ears::label)),
                _ => named(ui, "Listen to", |ui| choose(ui, "hear", &mut w.hear, Heard::ALL, Heard::label)),
            });
        }
    });
}

/// What the other voices sing to a line: none for those that are off or wait for played notes.
fn sing(x: &Voice, runs: &[Vec<At>], i: usize) -> Option<Vec<Vec<At>>> {
    let (v, h, mask) = (x.sound.voice[i], x.sound.harmony, x.allowed());
    if !v.on || v.by == Step::Notes {
        return None;
    }
    let scale: Vec<i32> = (0..128).filter(|n| mask >> (n % 12) & 1 == 1).collect();
    Some(runs.iter().map(|run| run.iter().map(|a| {
        let goal = if v.by == Step::Halves {
            a.out + v.interval.round()
        } else {
            let at = scale.partition_point(|n| (*n as f32) < a.to - 0.5) as i32 + v.interval.round() as i32;
            scale[at.clamp(0, scale.len() as i32 - 1) as usize] as f32 + a.out - a.to
        };
        let out = goal + v.fine / 100.0 + h.loose * 0.25 * (a.x * 60.0 + i as f32 * 2.0).sin();
        At { x: a.x + (v.late + h.loose * 0.02) / 8.0, out, ..*a }
    }).collect()).collect())
}

fn harmony(ui: &mut Ui, owner: Owner, x: &mut Voice, id: Id, about: &str) {
    let (wide, high, c) = (ui.available_width(), face::tall(ui, 180.0), face::color(ui));
    let (r, resp, p) = face::stage(ui, wide, high, c);
    face::picture_ends(ui, r.bottom());
    let (runs, heard) = melody(ui, owner, x, id);
    let all: Vec<_> = (0..SINGERS).filter_map(|i| sing(x, &runs, i)).collect();
    let y = stripes(&p, r, x.allowed(), &runs.iter().chain(all.iter().flatten()).flatten().map(|a| a.out).collect::<Vec<_>>(), 2.0);
    for v in &all {
        stroke(&p, r, v, |a| y(a.out), 3.5, INK.gamma_multiply(0.7));
    }
    if x.sound.whole.lead > -60.0 {
        stroke(&p, r, &runs, |a| y(a.out), 6.0, TEXT);
    }
    words(&p, r, about, heard);
    let t = &x.sound.tune;
    let played = x.sound.voice.iter().any(|v| v.on && v.by == Step::Notes);
    let steps = x.sound.voice.iter().any(|v| v.on && v.by == Step::Scale);
    let what = if steps { format!("Ivory: the voice itself. Steps are counted in {} {}", t.key.label(), t.scale.label().to_lowercase()) } else { "Ivory: the voice itself".into() };
    note(&p, r.right_bottom() - vec2(14.0, 8.0), Align2::RIGHT_BOTTOM, what);
    resp.on_hover_text("The voice and those that sing along. The key and the scale are chosen on the tab In tune. Voices that follow played notes are not in the picture");
    cards(ui, &[1.0; SINGERS], |ui, i| {
        title_on(ui, &mut x.sound.voice[i].on, &format!("Voice {}", i + 1));
        let v = x.sound.voice[i];
        let all: [(&str, &str, Fmt); 6] = [("interval", "Interval", step_count), ("level", "Volume", level_db), ("pan", "Place", pan), ("throat", "Throat", semis), ("fine", "Fine", hundredths), ("late", "Later", secs)];
        mix(ui, &[160.0], |ui, _| named(ui, "Interval counts", |ui| choose(ui, "by", &mut x.sound.voice[i].by, Step::ALL, Step::label)));
        mix(ui, &[62.0; 6], |ui, n| {
            let (k, label, f) = all[n];
            turn(ui, owner, x, &format!("voice{}.{k}", i + 1), label, f, n > 0 || v.by != Step::Notes);
        });
    });
    cards(ui, &[1.0], |ui, _| {
        title(ui, "All four");
        let all: [(&str, &str, Fmt); 7] = [
            ("harmony.level", "Volume", level_db), ("harmony.spread", "Spread", pct), ("harmony.breath", "Breath", pct), ("harmony.loose", "Loose", pct), ("harmony.glide", "Slide", secs), ("harmony.velocity", "Touch", pct),
            ("lead", "Voice itself", level_db),
        ];
        let least = [74.0, 74.0, 74.0, 74.0, 74.0, 74.0, 74.0, 130.0];
        mix(ui, &least[..7 + played as usize], |ui, i| match all.get(i) {
            Some((k, label, f)) => _ = turn(ui, owner, x, k, label, *f, true),
            None => player(ui, x, "harmony from"),
        });
    });
}

/// The bands of the robot while it says one vowel: how loud the voice is in each, and what comes out.
fn bands(x: &Voice) -> Vec<[f32; 2]> {
    let (r, s) = (x.sound.robot, x.sound.synth);
    let n = r.bands.round().max(1.0) as usize;
    let at = |u: f32| if r.spacing == crate::voice::Spacing::Even { r.low * (r.high / r.low).powf(u) } else { r.low + (r.high - r.low) * u };
    let vowel = |h: f32| {
        [(620.0, 1.0, 5.0), (1180.0, 0.62, 7.0), (2600.0, 0.3, 8.0), (3500.0, 0.2, 8.0)].iter().map(|(f, g, q): &(f32, f32, f32)| g / (1.0 + (q * (h / f - f / h)).powi(2)).sqrt()).sum::<f32>() * (h / 160.0).min(1.0) + 0.05
    };
    let base = 130.8 * s.octave.round().exp2();
    let synth = |h: f32| {
        if r.carrier != Carrier::Synth {
            return 0.7;
        }
        let low = if h < base * 0.8 { 0.25 } else { 1.0 };
        (s.saw + s.pulse * 0.8) * (h / base).max(1.0).powf(-0.9 * (1.0 - r.full)) * low + s.noise * 0.9 + s.sub * if h < base { 0.8 } else { 0.05 }
    };
    let throat = (r.throat / 12.0).exp2();
    let tall = |v: f32| ((20.0 * v.max(1e-5).log10() + 34.0) / 36.0).clamp(0.01, 1.0);
    (0..n).map(|i| {
        let u = (i as f32 + 0.5) / n as f32;
        let from = at(if r.invert { 1.0 - u } else { u });
        let out = vowel(from / throat) * synth(at(u)).min(1.2) * (x.levels.height(u) * 2.0).powf(1.2) * 10f32.powf(r.level / 20.0);
        [tall(vowel(at(u))), tall(out)]
    }).collect()
}

fn robot(ui: &mut Ui, owner: Owner, x: &mut Voice, inserts: &[String], about: &str) {
    let (wide, high, c) = (ui.available_width(), face::tall(ui, 160.0), face::color(ui));
    let (r, resp, p) = face::stage(ui, wide, high, c);
    face::picture_ends(ui, r.bottom());
    let all = bands(x);
    let w = r.width() / all.len() as f32;
    let on = x.sound.robot.on;
    for (i, v) in all.iter().enumerate() {
        let bar = |part: f32, tall: f32| {
            let mid = r.left() + (i as f32 + 0.5) * w;
            Rect::from_min_max(pos2(mid - w * part / 2.0, r.bottom() - tall * (r.height() - 60.0)), pos2(mid + w * part / 2.0, r.bottom()))
        };
        p.rect_filled(bar(0.9, v[0]), 0.0, INK.gamma_multiply(0.26));
        if on {
            p.rect_filled(bar((0.4 + 0.32 * x.sound.robot.width).min(0.9), v[1]), 0.0, INK);
        }
    }
    face::trim(&p, r);
    note(&p, r.left_top() + vec2(14.0, 8.0), Align2::LEFT_TOP, about);
    let b = x.sound.robot;
    let what = if on { format!("{} bands, from {} to {}", all.len(), hz(b.low), hz(b.high)) } else { "The robot is off: only the voice is heard".into() };
    p.text(r.left_top() + vec2(14.0, 28.0), Align2::LEFT_TOP, what, FontId::proportional(13.0), INK);
    note(&p, r.right_top() + vec2(-14.0, 8.0), Align2::RIGHT_TOP, "Pale: the voice. Dark: the synth that speaks");
    resp.on_hover_text("An example: the voice sings 'ah'. Its loudness in each band, low on the left, and what the synth makes of it");

    let synth = on && b.carrier == Carrier::Synth;
    cards(ui, &[1.0, 1.3], |ui, i| {
        if i == 0 {
            title_on(ui, &mut x.sound.robot.on, "Robot: a synth that speaks");
            let track = b.carrier == Carrier::Track;
            mix(ui, if track { &[110.0, 110.0, 110.0] } else { &[120.0, 110.0] }, |ui, i| match i {
                0 => named(ui, "What speaks", |ui| choose(ui, "carrier", &mut x.sound.robot.carrier, Carrier::ALL, Carrier::label)),
                1 if track => named(ui, "Track", |ui| {
                    ComboBox::from_id_salt("track").selected_text(inserts.get(x.track).map_or("", |n| n)).truncate().show_ui(ui, |ui| {
                        for (i, n) in inserts.iter().enumerate().skip(1) {
                            ui.selectable_value(&mut x.track, i, n);
                        }
                    });
                }),
                _ => named(ui, "Character", |ui| choose(ui, "robot character", &mut x.sound.robot.character, Character::ALL, Character::label)),
            });
            let air = b.air > -60.0;
            let all: [(&str, &str, Fmt); 7] = [
                ("amount", "Amount", pct), ("level", "Volume", level_db), ("attack", "Attack", secs), ("release", "Release", secs), ("consonants", "Consonants", level_db), ("air", "Air", level_db), ("air_from", "Air from", hz),
            ];
            mix(ui, &[74.0; 7], |ui, i| _ = turn(ui, owner, x, &format!("robot.{}", all[i].0), all[i].1, all[i].2, air || i < 6));
        } else {
            title(ui, "Its synth");
            if !synth {
                ui.set_opacity(0.45);
            }
            let notes = x.sound.synth.play == Player::Notes;
            let fixed = x.sound.synth.play == Player::Fixed;
            mix(ui, if notes { &[120.0, 130.0] } else { &[120.0, 130.0][..1] }, |ui, i| match i {
                0 => named(ui, "It plays", |ui| choose(ui, "play", &mut x.sound.synth.play, Player::ALL, Player::label)),
                _ => player(ui, x, "synth from"),
            });
            let all: [(&str, &str, Fmt); 13] = [
                ("note", "Note", key_name), ("octave", "Octave", step_count), ("fine", "Fine", hundredths), ("glide", "Slide", secs), ("release", "Release", secs), ("saw", "Saw", pct), ("pulse", "Pulse", pct),
                ("pulse_width", "Pulse shape", pct), ("sub", "Low octave", pct), ("noise", "Noise", pct), ("copies", "Copies", whole), ("detune", "Apart", hundredths), ("wide", "Wide", pct),
            ];
            cells(ui, Form::Field, all.len(), |ui, i| _ = turn(ui, owner, x, &format!("synth.{}", all[i].0), all[i].1, all[i].2, fixed || i > 0));
        }
    });
    cards(ui, &[1.5, 1.0, 1.0], |ui, i| {
        if i == 0 {
            title(ui, "Bands: how finely the words are copied");
            mix(ui, &[130.0, 90.0, 96.0, 60.0], |ui, i| {
                let r = &mut x.sound.robot;
                match i {
                    0 => named(ui, "Spacing", |ui| choose(ui, "spacing", &mut r.spacing, crate::voice::Spacing::ALL, crate::voice::Spacing::label)),
                    1 => named(ui, "Slope", |ui| choose(ui, "slope", &mut r.slope, Slope::ALL, Slope::label)),
                    2 => _ = named(ui, " ", |ui| check(ui, &mut r.invert, "Turn round")).on_hover_text("The low bands of the voice shape the high ones of the synth and the other way round"),
                    _ => _ = named(ui, " ", |ui| check(ui, &mut r.freeze, "Hold")).on_hover_text("Holds the vowel that is sounding now"),
                }
            });
            let all: [(&str, &str, Fmt); 6] = [("bands", "Bands", whole), ("low", "From", hz), ("high", "Up to", hz), ("width", "Width", pct), ("throat", "Vowels", semis), ("full", "Even synth", pct)];
            mix(ui, &[62.0; 6], |ui, i| _ = turn(ui, owner, x, &format!("robot.{}", all[i].0), all[i].1, all[i].2, true));
            return;
        }
        let (d, name, tip) = if i == 1 { (&mut x.levels, "How loud each band is", "Low bands on the left. The middle leaves a band unchanged, the bottom is silent") } else { (&mut x.places, "Where: up is right", "Low bands on the left. The middle is the centre, the bottom is left") };
        let flat = Drawn::read("0:0.5 1:0.5").unwrap_or_default();
        title(ui, name).on_hover_text(tip);
        let wide = ui.available_width();
        sketch(ui, d, flat.clone(), 62.0, wide);
        ui.horizontal(|ui| {
            ready_patterns(ui, |x| *d = x.clone());
            if ui.button("Flat").clicked() {
                *d = flat;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::Parts;

    #[test]
    fn the_example_ends_in_tune() {
        let mut x = Voice::default();
        let off = |x: &Voice| example(x).iter().map(|n| n[n.len() / 2]).map(|a| (a.out - a.out.round()).abs()).fold(0.0, f32::max);
        assert!(off(&x) > 0.2, "nothing changes while it is off");
        x.sound.tune = Tune { on: true, natural: 0.0, speed: 0.0, ..x.sound.tune };
        assert!(off(&x) < 0.05);
        x.sound.voice[0].on = true;
        let line = example(&x);
        let above = sing(&x, &line, 0).unwrap();
        assert!(above[2][40].out > line[2][40].out + 1.0);
    }

    #[test]
    fn every_name_is_a_knob() {
        let mut s = VoiceSound::default();
        for (i, (k, n)) in KNOBS.iter().enumerate() {
            assert!(s.knob(k).is_some() && linkable(k), "{k}");
            assert!(KNOBS[..i].iter().all(|o| o.1 != *n), "{n}");
        }
    }
}
