//! Distortion on the screen, one tab at a time.

use super::large::{header, level_db, signed_pct, take_link, turn, window_button};
use super::moves::{Named, block, group, macros, movement, numbers, sketch};
use super::widgets::*;
use super::*;
use crate::bass::Character;
use crate::distortion::*;
use crate::dsp::distortion::{Table, picture};
use crate::sounds::Filter;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Drive,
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
    pedal: usize,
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

fn knob(ui: &mut Ui, owner: Owner, x: &mut Distortion, name: &str, label: &str, fmt: Fmt) -> Response {
    turn(ui, owner, x, name, label, fmt, true)
}
fn knobs(ui: &mut Ui, owner: Owner, x: &mut Distortion, head: &str, list: &[(&str, &str, Fmt)]) {
    for (k, label, f) in list {
        knob(ui, owner, x, &format!("{head}.{k}"), label, *f);
    }
}

pub fn show(ui: &mut Ui, owner: Owner, x: &mut Distortion) {
    let id = Id::unique("look").with(format!("{owner:?}"));
    let mut look = ui.data(|d| d.get_temp::<Look>(id)).unwrap_or_default();
    take_link(ui, owner, &mut x.motion);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
        header(ui, x, id);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            knob(ui, owner, x, "input", "Volume in", dbs);
            knob(ui, owner, x, "level", "Volume out", dbs);
            knob(ui, owner, x, "mix", "Mix", pct);
            block(ui, 128.0, |ui| {
                ui.checkbox(&mut x.sound.whole.even, "Even volume").on_hover_text("Keeps it as loud as before, whatever you turn, so that you hear only the change of tone");
                // Inside an instrument nothing evens out the wait that this causes.
                if !matches!(owner, Owner::Inner(..)) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Quality").size(11.0).color(DIM));
                        choose(ui, "quality", &mut x.sound.whole.quality, Quality::ALL, Quality::label);
                    }).response.on_hover_text("How much finer than the song the distortion is worked out. More is cleaner in the treble and takes more computer power");
                }
            });
            window_button(ui, owner);
            macros(ui, owner, &mut x.motion, false);
        });
        ui.horizontal_wrapped(|ui| {
            for (t, name, tip) in [
                (Tab::Drive, "Drive", "Three stages of distortion, with a curve to draw, and which part of the sound they work on"),
                (Tab::Digital, "Digital", "The damage of early samplers, games and broken files, and a filter"),
                (Tab::Pedals, "Pedals", "Five pedals, as a guitarist has them on the floor"),
                (Tab::Amp, "Amplifier", "An amplifier, its speaker box, and the last tone controls"),
                (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, drawn patterns, the loudness of the sound, macro knobs and the pad"),
            ] {
                ui.selectable_value(&mut look.tab, t, name).on_hover_text(tip);
            }
        });
        match look.tab {
            Tab::Drive => drive(ui, owner, x, &mut look),
            Tab::Digital => digital(ui, owner, x),
            Tab::Pedals => pedals(ui, owner, x, &mut look),
            Tab::Amp => amp(ui, owner, x),
            Tab::Movement => movement(ui, owner, &mut x.motion, &KNOBS, "drive1.drive"),
        }
    });
    ui.data_mut(|d| d.insert_temp(id, look));
}

/// How a stage bends the wave: what goes in from left to right, what comes out upwards.
fn bend(ui: &mut Ui, x: &Distortion, i: usize) {
    let (r, c) = ui.allocate_exact_size(vec2(118.0, 118.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, EDGE);
    p.hline(r.x_range(), r.center().y, Stroke::new(1.0, LINE_BEAT));
    p.vline(r.center().x, r.y_range(), Stroke::new(1.0, LINE_BEAT));
    p.line_segment([r.left_bottom(), r.right_top()], Stroke::new(1.0, LINE_BEAT));
    let mut table = Table::new();
    table.make(&x.curve);
    let s = &x.sound.drive[i];
    let at = |i: usize| {
        let u = i as f64 / 59.0 - 1.0;
        let y = picture(s, u, &table).clamp(-1.05, 1.05) as f32;
        pos2(r.left() + r.width() * i as f32 / 118.0, r.center().y - y * r.height() / 2.0)
    };
    p.add(epaint::Shape::line((0..=118).map(at).collect(), Stroke::new(2.0, if s.on { ACCENT } else { LINE_BAR })));
    c.on_hover_text("What goes in, from left to right, and what comes out, upwards. A straight line changes nothing");
}

fn drive(ui: &mut Ui, owner: Owner, x: &mut Distortion, look: &mut Look) {
    let n = look.stage + 1;
    group(ui, "Stages of distortion", |ui| {
        bend(ui, x, look.stage);
        block(ui, 190.0, |ui| {
            let s = &mut x.sound.drive;
            ui.horizontal(|ui| numbers(ui, &mut look.stage, STAGES, |i| s[i].on));
            let s = &mut s[n - 1];
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.on, "On");
                ui.checkbox(&mut s.boost, "Boost").on_hover_text("Pushes 40 dB harder, for a single, thin sound");
            });
            choose(ui, "kind", &mut s.kind, Dirt::ALL, Dirt::label);
            choose(ui, "character", &mut s.character, Character::ALL, Character::label);
            if n > 1 {
                choose(ui, "way", &mut s.way, Way::ALL, Way::label);
            }
        });
        knobs(ui, owner, x, &format!("drive{n}"), &[
            ("drive", "Drive", dbs), ("threshold", "Threshold", dbs), ("bias", "Bias", signed_pct), ("tone", "Tone", hz), ("mix", "Mix", pct), ("level", "Volume", level_db),
        ]);
    });
    if x.sound.drive.iter().any(|d| d.kind == Dirt::Drawn) {
        group(ui, "Drawn curve: what goes in, from left to right, and what comes out, upwards", |ui| {
            block(ui, 120.0, |ui| {
                let mut two = x.curve.down.is_some();
                if ui.checkbox(&mut two, "Two halves").on_hover_text("The upper and the lower half of the wave get a curve each").changed() {
                    x.curve.down = two.then(|| x.curve.up.clone());
                    look.lower &= two;
                }
                ui.add_enabled_ui(two, |ui| {
                    ui.selectable_value(&mut look.lower, false, "Upper half");
                    ui.selectable_value(&mut look.lower, true, "Lower half");
                });
                ui.add(Slider::new(&mut x.curve.smooth, 0.0..=1.0).show_value(false).text("round"));
            });
            let d = if look.lower { x.curve.down.get_or_insert_with(straight) } else { &mut x.curve.up };
            sketch(ui, d, straight(), 150.0, 220.0);
        });
    }
    group(ui, "Before: what distorts most", |ui| {
        knobs(ui, owner, x, "before", &[
            ("low_cut", "Low cut", hz), ("bass_from", "Bass from", hz), ("bass", "Bass", dbs), ("treble_from", "Treble from", hz), ("treble", "Treble", dbs), ("high_cut", "High cut", hz),
        ]);
    });
    group(ui, "Clean parts: keep bass and treble out of it", |ui| {
        block(ui, 100.0, |ui| {
            ui.checkbox(&mut x.sound.bands.on, "On");
            choose(ui, "hear", &mut x.sound.bands.hear, Heard::ALL, Heard::label);
        });
        ui.add_enabled_ui(x.sound.bands.on, |ui| {
            knobs(ui, owner, x, "bands", &[("low", "Clean below", hz), ("low_level", "Bass", level_db), ("high", "Clean above", hz), ("high_level", "Treble", level_db)]);
        });
    });
    group(ui, "Bass lift: lets small speakers play low notes", |ui| {
        ui.checkbox(&mut x.sound.lift.on, "On");
        ui.add_enabled_ui(x.sound.lift.on, |ui| {
            knobs(ui, owner, x, "lift", &[("from", "From", hz), ("amount", "Overtones", level_db), ("colour", "Colour", pct), ("top", "Highest", hz), ("keep", "Low bass", level_db)]);
        });
    });
}

fn digital(ui: &mut Ui, owner: Owner, x: &mut Distortion) {
    group(ui, "Digital damage", |ui| {
        block(ui, 110.0, |ui| {
            ui.checkbox(&mut x.sound.digital.on, "On");
            choose(ui, "steps", &mut x.sound.digital.steps, Steps::ALL, Steps::label);
        });
        knobs(ui, owner, x, "digital", &[("bits", "Bits", volts), ("rate", "Rate", hz), ("jitter", "Uneven", pct), ("errors", "Errors", pct), ("mix", "Mix", pct)]);
    });
    group(ui, "Holding: freezes the wave for moments", |ui| {
        knobs(ui, owner, x, "digital", &[("punch", "Strength", pct), ("punch_keep", "Passes for", secs), ("punch_hold", "Holds for", secs)]);
        choose(ui, "pair", &mut x.sound.digital.punch_link, Pair::ALL, Pair::label);
    });
    group(ui, "Filter", |ui| {
        block(ui, 130.0, |ui| {
            let f = &mut x.sound.filter;
            ui.horizontal(|ui| {
                ui.checkbox(&mut f.on, "On");
                ui.checkbox(&mut f.steep, "Steep");
            });
            choose(ui, "filter", &mut f.kind, Filter::ALL, Filter::label);
            choose(ui, "place", &mut f.place, Place::ALL, Place::label);
        });
        knobs(ui, owner, x, "filter", &[("cutoff", "Cutoff", hz), ("resonance", "Resonance", pct)]);
    });
}

fn pedals(ui: &mut Ui, owner: Owner, x: &mut Distortion, look: &mut Look) {
    ui.horizontal_wrapped(|ui| {
        for i in 0..PEDALS {
            let p = &mut x.sound.pedal[i];
            let on = look.pedal == i;
            let ink = if on { INK } else if p.on { TEXT } else { DIM };
            let b = Button::new(RichText::new(format!("{}  {}", i + 1, p.kind.label())).color(ink)).min_size(vec2(84.0, 34.0)).fill(if on { ACCENT } else { RAISED });
            if ui.add(b).on_hover_text("The sound runs through the pedals from 1 to 5").clicked() {
                look.pedal = i;
            }
        }
    });
    let n = look.pedal + 1;
    let kind = x.sound.pedal[look.pedal].kind;
    group(ui, &format!("Pedal {n}"), |ui| {
        block(ui, 110.0, |ui| {
            let p = &mut x.sound.pedal[n - 1];
            ui.checkbox(&mut p.on, "On");
            choose(ui, "pedal", &mut p.kind, Pedal::ALL, Pedal::label);
        });
        let list: &[(&str, &str, Fmt)] = match kind {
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
        knobs(ui, owner, x, &format!("pedal{n}"), list);
        knob(ui, owner, x, &format!("pedal{n}.level"), "Volume", level_db);
    });
}

fn amp(ui: &mut Ui, owner: Owner, x: &mut Distortion) {
    group(ui, "Amplifier", |ui| {
        block(ui, 110.0, |ui| {
            let a = &mut x.sound.amp;
            ui.checkbox(&mut a.on, "On");
            choose(ui, "amp", &mut a.kind, AmpKind::ALL, AmpKind::label);
            choose(ui, "valves", &mut a.character, Character::ALL, Character::label);
        });
        knobs(ui, owner, x, "amp", &[
            ("gain", "Gain", dbs), ("bass", "Bass", dbs), ("middle", "Middle", dbs), ("treble", "Treble", dbs), ("presence", "Presence", dbs), ("power", "Power", dbs),
        ]);
    });
    group(ui, "Speaker box and microphone", |ui| {
        block(ui, 130.0, |ui| {
            ui.checkbox(&mut x.sound.cabinet.on, "On");
            choose(ui, "box", &mut x.sound.cabinet.kind, Box_::ALL, Box_::label);
        });
        knobs(ui, owner, x, "cabinet", &[("size", "Size", times), ("edge", "Off centre", pct), ("distance", "Distance", metres), ("mix", "Mix", pct)]);
    });
    group(ui, "Tone of the result", |ui| {
        ui.checkbox(&mut x.sound.sliders.on, "Sliders");
        ui.add_enabled_ui(x.sound.sliders.on, |ui| {
            for (i, f) in SLIDERS.iter().enumerate() {
                knob(ui, owner, x, &format!("sliders.b{}", i + 1), &hz(*f).replace(".00", ""), dbs);
            }
        });
    });
    group(ui, "After everything", |ui| {
        knobs(ui, owner, x, "after", &[("low_cut", "Low cut", hz), ("high_cut", "High cut", hz)]);
        ui.checkbox(&mut x.sound.whole.centre, "Keep centred").on_hover_text("Takes out the constant shift that uneven distortion leaves in the wave");
    });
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
