//! Voice on the screen.

use super::large::{header, level_db, take_link, turn, window_button};
use super::moves::{Named, block, group, macros, movement, ready_sketch};
use super::widgets::*;
use super::*;
use crate::bass::Character;
use crate::engine::{Scope, Shared};
use crate::moves::Drawn;
use crate::voice::*;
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
fn knobs(ui: &mut Ui, owner: Owner, x: &mut Voice, list: &[(&str, &str, Fmt)]) {
    for (k, label, f) in list {
        turn(ui, owner, x, k, label, *f, true);
    }
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut Voice, inserts: &[String]) {
    let id = Id::unique("look").with(format!("{owner:?}"));
    let mut tab = ui.data(|d| d.get_temp::<Tab>(id)).unwrap_or_default();
    take_link(ui, owner, &mut x.motion);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
        header(ui, x, id);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            knobs(ui, owner, x, &[("mix", "Mix", pct), ("level", "Volume", level_db), ("low_cut", "Low cut", below), ("soften", "Soften s", pct)]);
            let used = x.sound.whole.soften > 0.0;
            turn(ui, owner, x, "soften_from", "From", hz, used);
            block(ui, 170.0, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Listen to").size(11.0).color(DIM));
                    choose(ui, "hear", &mut x.sound.whole.hear, Heard::ALL, Heard::label);
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("It hears").size(11.0).color(DIM)).on_hover_text("The lowest voice it understands. Lower takes longer to hear, which the app evens out");
                    choose(ui, "lowest", &mut x.sound.whole.lowest, Lowest::ALL, Lowest::label);
                });
            });
            window_button(ui, owner);
            macros(ui, owner, &mut x.motion, false);
        });
        ui.horizontal_wrapped(|ui| {
            for (t, name, tip) in [
                (Tab::Tune, "In tune", "Puts the voice in tune, moves it, and changes the size of the throat"),
                (Tab::Harmony, "Harmony", "Up to four more voices that sing along"),
                (Tab::Robot, "Robot", "A synth that speaks the words, known as a vocoder"),
                (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad"),
            ] {
                ui.selectable_value(&mut tab, t, name).on_hover_text(tip);
            }
        });
        match tab {
            Tab::Tune => tune(ui, owner, x, id),
            Tab::Harmony => harmony(ui, owner, x),
            Tab::Robot => robot(ui, owner, x, inserts),
            Tab::Movement => movement(ui, owner, &mut x.motion, &KNOBS, "tune.transpose"),
        }
    });
    ui.data_mut(|d| d.insert_temp(id, tab));
}

/// What was sung and what came out, moment by moment: when, and both as key numbers.
type Heights = Vec<(f64, f32, f32)>;

/// The line that is sung and the one that comes out, against the notes that are in tune.
fn picture(ui: &mut Ui, owner: Owner, x: &Voice, id: Id, wide: f32) {
    let (r, c) = ui.allocate_exact_size(vec2(wide, 130.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, EDGE);
    let key = id.with("heights");
    let mut line = ui.data(|d| d.get_temp::<Arc<Heights>>(key)).unwrap_or_default();
    let now = ui.input(|i| i.time);
    if let Owner::Effect(insert, slot) = owner
        && let Some(shared) = ui.data(|d| d.get_temp::<Arc<Shared>>(Id::unique("shared")))
    {
        let at = Scope::key(insert, slot);
        if shared.scope.at.swap(at, Relaxed) != at {
            shared.scope.notes.iter().for_each(|v| v.store(f32::NAN.to_bits(), Relaxed));
        }
        if shared.playing.load(Relaxed) {
            let [sung, out] = [0, 1].map(|i| f32::from_bits(shared.scope.notes[i].load(Relaxed)));
            let new = (now, sung, out);
            let list = Arc::make_mut(&mut line);
            list.retain(|v| now - v.0 < 5.0 && v.0 < now);
            list.push(new);
            ui.data_mut(|d| d.insert_temp(key, line.clone()));
            ui.ctx().request_repaint();
        }
    }
    let mut all: Vec<f32> = line.iter().flat_map(|v| [v.1, v.2]).filter(|v| v.is_finite()).collect();
    all.sort_by(f32::total_cmp);
    let middle = all.get(all.len() / 2).map_or(60.0, |v| v.round());
    let span = all.last().zip(all.first()).map_or(0.0, |(a, b)| (a - middle).max(middle - b));
    let half = (span + 1.5).clamp(6.5, 16.5);
    let row = r.height() / (half * 2.0);
    let y = |k: f32| r.center().y - (k - middle) * row;
    let mask = x.allowed();
    for k in (middle - half).ceil() as i32..=(middle + half).floor() as i32 {
        let bar = Rect::from_x_y_ranges(r.x_range(), y(k as f32 + 0.5)..=y(k as f32 - 0.5));
        if mask >> k.rem_euclid(12) & 1 == 1 {
            p.rect_filled(bar.shrink2(vec2(0.0, 0.5)), 0.0, LINE);
            if row > 7.0 || k.rem_euclid(12) == 0 {
                p.text(pos2(r.left() + 3.0, bar.center().y), Align2::LEFT_CENTER, key_name(k as f32), FontId::proportional(9.0), DIM);
            }
        }
    }
    let end = line.last().map_or(now, |v| v.0);
    let left = r.left() + 26.0;
    for (which, color, thick) in [(0, DIM, 1.0), (1, CURVE, 2.0)] {
        for w in line.windows(2) {
            let v = [w[0], w[1]].map(|v| if which == 0 { v.1 } else { v.2 });
            if v.iter().all(|v| v.is_finite()) && (v[0] - v[1]).abs() < 3.0 {
                let at = [0, 1].map(|i| pos2(r.right() - ((end - w[i].0) / 5.0) as f32 * (r.right() - left), y(v[i])));
                p.line_segment(at, Stroke::new(thick, color));
            }
        }
    }
    if line.is_empty() {
        p.text(r.center(), Align2::CENTER_CENTER, "Play the song to see what is sung", FontId::proportional(12.0), DIM);
    }
    c.on_hover_text("The last five seconds. Grey is what is sung, blue what comes out. The stripes are the notes that are in tune");
}

/// Twelve keys to click: which notes are in tune, and which are left alone.
fn keys(ui: &mut Ui, x: &mut Voice, wide: f32) {
    let size = vec2((wide - 11.0) / 12.0, 26.0);
    let mask = x.allowed();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        for (i, name) in NAMES.iter().enumerate() {
            let (r, c) = ui.allocate_exact_size(size, Sense::click());
            let on = mask >> i & 1 == 1;
            let free = x.leave >> i & 1 == 1;
            let black = name.len() > 1;
            let p = ui.painter();
            let fill = if on { ACCENT } else if black { EDGE } else { RAISED };
            p.rect_filled(r, 2.0, fill);
            p.text(r.center(), Align2::CENTER_CENTER, name, FontId::proportional(11.0), if on { INK } else { DIM });
            if free {
                p.rect_filled(Rect::from_min_max(pos2(r.left() + 3.0, r.bottom() - 5.0), r.max - vec2(3.0, 2.0)), 0.0, RED);
            }
            if c.hovered() {
                p.rect_stroke(r, 2.0, Stroke::new(1.0, TEXT), StrokeKind::Inside);
            }
            if c.clicked() && (mask ^ 1 << i) != 0 {
                x.own = mask ^ 1 << i;
                x.sound.tune.scale = Scale::Own;
            }
            if c.secondary_clicked() {
                x.leave ^= 1 << i;
            }
            c.on_hover_text(format!("{name}: click to make it right or wrong. Right-click to leave it as it is sung, which is shown in red"));
        }
    });
}
/// Which channel plays the notes that are followed.
fn player(ui: &mut Ui, x: &mut Voice, id: &str) {
    let names = ui.data(|d| d.get_temp::<Arc<Vec<String>>>(Id::unique("channels"))).unwrap_or_default();
    ui.label(RichText::new("Notes come from").size(11.0).color(DIM));
    let now = x.from.and_then(|c| names.get(c)).map_or("Choose a channel", |n| n);
    ComboBox::from_id_salt(id).width(116.0).selected_text(now).show_ui(ui, |ui| {
        for (i, n) in names.iter().enumerate() {
            ui.selectable_value(&mut x.from, Some(i), n);
        }
    }).response.on_hover_text("Draw the notes in the piano roll of this channel, or play them on a keyboard. Mute the channel if you don't want to hear it: its notes still count");
}

fn tune(ui: &mut Ui, owner: Owner, x: &mut Voice, id: Id) {
    group(ui, "In tune: for one voice that sings one note at a time", |ui| {
        block(ui, 128.0, |ui| {
            ui.checkbox(&mut x.sound.tune.on, "On");
            choose(ui, "by", &mut x.sound.tune.by, Guide::ALL, Guide::label);
            if x.sound.tune.by == Guide::Notes {
                player(ui, x, "tune from");
                ui.checkbox(&mut x.sound.tune.exact, "Exact octave").on_hover_text("Goes to exactly the note that is played. Off stays in the octave that is sung");
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let t = &mut x.sound.tune;
                    ComboBox::from_id_salt("key").width(38.0).selected_text(t.key.label()).show_ui(ui, |ui| {
                        Root::ALL.iter().for_each(|k| _ = ui.selectable_value(&mut t.key, *k, k.label()));
                    }).response.on_hover_text("The key: the note on which the song comes to rest");
                    ComboBox::from_id_salt("scale").width(84.0).selected_text(t.scale.label()).show_ui(ui, |ui| {
                        Scale::ALL.iter().for_each(|k| _ = ui.selectable_value(&mut t.scale, *k, k.label()));
                    }).response.on_hover_text("The scale: which notes belong to the key");
                });
            }
            choose(ui, "listen", &mut x.sound.whole.listen, Ears::ALL, Ears::label);
        });
        let left = ui.available_width() - 6.0;
        let wide = if left < 240.0 { ui.max_rect().width() - 6.0 } else { left }.clamp(200.0, 460.0);
        block(ui, wide, |ui| {
            picture(ui, owner, x, id, wide);
            keys(ui, x, wide);
        });
        ui.end_row();
        ui.add_enabled_ui(x.sound.tune.on, |ui| {
            knobs(ui, owner, x, &[
                ("tune.amount", "Amount", pct), ("tune.speed", "In tune after", secs), ("tune.natural", "Natural", pct), ("tune.glide", "Slide", secs), ("tune.stick", "Stick", semis), ("tune.sure", "How clear", pct),
            ]);
            block(ui, 96.0, |ui| {
                ui.label(RichText::new("Character").size(11.0).color(DIM));
                choose(ui, "tune character", &mut x.sound.tune.character, Character::ALL, Character::label);
            });
        });
    });
    group(ui, "Note and throat", |ui| {
        ui.add_enabled_ui(x.sound.tune.on, |ui| {
            knobs(ui, owner, x, &[
                ("tune.transpose", "Note", semis), ("tune.fine", "Fine", hundredths), ("tune.throat", "Throat", semis), ("tune.throat_follows", "Follows note", pct), ("tune.reference", "A is", hz2),
            ]);
        });
        knobs(ui, owner, x, &[("lead", "Voice volume", level_db)]);
    });
    group(ui, "Vibrato: trembling that is added", |ui| {
        ui.add_enabled_ui(x.sound.tune.on, |ui| {
            knobs(ui, owner, x, &[("vibrato.depth", "Depth", hundredths), ("vibrato.rate", "Speed", hz2), ("vibrato.after", "Waits", secs), ("vibrato.grow", "Grows in", secs)]);
        });
    });
}

fn harmony(ui: &mut Ui, owner: Owner, x: &mut Voice) {
    for i in 0..SINGERS {
        group(ui, &format!("Voice {}", i + 1), |ui| {
            block(ui, 124.0, |ui| {
                let v = &mut x.sound.voice[i];
                ui.checkbox(&mut v.on, "On");
                choose(ui, &format!("by {i}"), &mut v.by, Step::ALL, Step::label);
            });
            let v = x.sound.voice[i];
            let name = |k: &str| format!("voice{}.{k}", i + 1);
            turn(ui, owner, x, &name("interval"), "Interval", step_count, v.on && v.by != Step::Notes);
            for (k, label, f) in [("level", "Volume", level_db as Fmt), ("pan", "Place", pan), ("throat", "Throat", semis), ("fine", "Fine", hundredths), ("late", "Later", secs)] {
                turn(ui, owner, x, &name(k), label, f, v.on);
            }
        });
    }
    group(ui, "All four", |ui| {
        knobs(ui, owner, x, &[
            ("harmony.level", "Volume", level_db), ("harmony.spread", "Spread", pct), ("harmony.breath", "Breath", pct), ("harmony.loose", "Loose", pct), ("harmony.glide", "Slide", secs), ("harmony.velocity", "Touch", pct),
            ("lead", "Voice itself", level_db),
        ]);
        ui.end_row();
        block(ui, 300.0, |ui| {
            if x.sound.voice.iter().any(|v| v.on && v.by == Step::Notes) {
                player(ui, x, "harmony from");
            }
            if x.sound.voice.iter().any(|v| v.on && v.by == Step::Scale) {
                let t = &x.sound.tune;
                ui.label(RichText::new(format!("Steps are counted in {} {}, set under 'In tune'", t.key.label(), t.scale.label().to_lowercase())).size(11.0).color(DIM));
            }
        });
    });
}

fn robot(ui: &mut Ui, owner: Owner, x: &mut Voice, inserts: &[String]) {
    group(ui, "Robot: a synth that speaks", |ui| {
        block(ui, 140.0, |ui| {
            let r = &mut x.sound.robot;
            ui.checkbox(&mut r.on, "On");
            choose(ui, "carrier", &mut r.carrier, Carrier::ALL, Carrier::label);
            if r.carrier == Carrier::Track {
                ComboBox::from_id_salt("track").width(116.0).selected_text(inserts.get(x.track).map_or("", |n| n)).show_ui(ui, |ui| {
                    for (i, n) in inserts.iter().enumerate().skip(1) {
                        ui.selectable_value(&mut x.track, i, n);
                    }
                });
            }
            choose(ui, "robot character", &mut x.sound.robot.character, Character::ALL, Character::label);
        });
        ui.add_enabled_ui(x.sound.robot.on, |ui| {
            knobs(ui, owner, x, &[
                ("robot.amount", "Amount", pct), ("robot.level", "Volume", level_db), ("robot.attack", "Attack", secs), ("robot.release", "Release", secs), ("robot.consonants", "Consonants", level_db), ("robot.air", "Air", level_db),
            ]);
            let air = x.sound.robot.air > -60.0;
            turn(ui, owner, x, "robot.air_from", "Air from", hz, air);
        });
    });
    ui.add_enabled_ui(x.sound.robot.on, |ui| {
        if x.sound.robot.carrier == Carrier::Synth {
            group(ui, "Its synth", |ui| {
                block(ui, 124.0, |ui| {
                    choose(ui, "play", &mut x.sound.synth.play, Player::ALL, Player::label);
                    if x.sound.synth.play == Player::Notes {
                        player(ui, x, "synth from");
                    }
                });
                let fixed = x.sound.synth.play == Player::Fixed;
                turn(ui, owner, x, "synth.note", "Note", key_name, fixed);
                knobs(ui, owner, x, &[
                    ("synth.octave", "Octave", step_count), ("synth.fine", "Fine", hundredths), ("synth.saw", "Saw", pct), ("synth.pulse", "Pulse", pct), ("synth.pulse_width", "Pulse shape", pct), ("synth.sub", "Low octave", pct), ("synth.noise", "Noise", pct),
                    ("synth.copies", "Copies", whole), ("synth.detune", "Apart", hundredths), ("synth.wide", "Wide", pct), ("synth.glide", "Slide", secs), ("synth.release", "Release", secs),
                ]);
            });
        }
        group(ui, "Bands: how finely the words are copied", |ui| {
            block(ui, 124.0, |ui| {
                let r = &mut x.sound.robot;
                choose(ui, "spacing", &mut r.spacing, crate::voice::Spacing::ALL, crate::voice::Spacing::label);
                choose(ui, "slope", &mut r.slope, Slope::ALL, Slope::label);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut r.invert, "Turn round").on_hover_text("The low bands of the voice shape the high ones of the synth and the other way round");
                    ui.checkbox(&mut r.freeze, "Hold").on_hover_text("Holds the vowel that is sounding now");
                });
            });
            knobs(ui, owner, x, &[
                ("robot.bands", "Bands", whole), ("robot.low", "From", hz), ("robot.high", "Up to", hz), ("robot.width", "Width", pct), ("robot.throat", "Vowels", semis), ("robot.full", "Even synth", pct),
            ]);
        });
        group(ui, "Drawn over the bands, low on the left", |ui| {
            // Side by side, with their tops in line.
            ui.horizontal_top(|ui| {
                for (d, name, tip) in [(&mut x.levels, "How loud: up is louder", "The middle leaves it unchanged, the bottom is silent"), (&mut x.places, "Where: up is right", "The middle is the centre, the bottom is left")] {
                    block(ui, 236.0, |ui| {
                        ui.label(RichText::new(name).size(11.0).color(DIM)).on_hover_text(tip);
                        let mut flat = false;
                        ready_sketch(ui, d, |ui| flat = ui.button("Flat").clicked());
                        if flat {
                            *d = Drawn::read("0:0.5 1:0.5").unwrap_or_default();
                        }
                    });
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::Parts;

    #[test]
    fn every_name_is_a_knob() {
        let mut s = VoiceSound::default();
        for (i, (k, n)) in KNOBS.iter().enumerate() {
            assert!(s.knob(k).is_some() && linkable(k), "{k}");
            assert!(KNOBS[..i].iter().all(|o| o.1 != *n), "{n}");
        }
    }
}
