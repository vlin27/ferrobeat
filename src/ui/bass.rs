//! The Bass instrument on the screen, one tab at a time.

use super::mixer;
use super::shared::{round, section, *};
use super::widgets::*;
use super::*;
use crate::bass::*;
use crate::motion::{Link, MAX_LINKS, Source};

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Sound,
    Movement,
    Pattern,
    Effects,
}

/// Every knob of the sound that a link may turn, by the name people see.
const KNOBS: &[(&str, &str)] = &[
    ("sub_level", "Low layer: level"),
    ("warmth", "Low layer: warmth"),
    ("split", "Low layer: split"),
    ("body_level", "Body: level"),
    ("blend", "Body: saw or square"),
    ("mix", "Body: tone 1 or 2"),
    ("semi_b", "Body: tone 2 pitch"),
    ("detune", "Body: detune"),
    ("pulse", "Body: pulse width"),
    ("spread", "Body: spread"),
    ("width", "Body: width"),
    ("fm_ratio", "Body: FM pitch"),
    ("fm_amount", "Body: FM amount"),
    ("fm_feedback", "Body: FM roughness"),
    ("noise", "Body: noise"),
    ("tune", "Tuning"),
    ("cutoff", "Filter: cutoff"),
    ("resonance", "Filter: resonance"),
    ("drive_before", "Drive before the filter"),
    ("drive", "Drive after the filter"),
    ("bass", "Tone: bass"),
    ("middle", "Tone: middle"),
    ("treble", "Tone: treble"),
    ("low_cut", "Tone: low cut"),
    ("wobble", "Filter: wobble"),
    ("open", "Filter: opens by"),
    ("open_decay", "Filter: closes in"),
    ("sweep_filter", "Notes: sweep of the filter"),
    ("sweep_pitch", "Notes: sweep of the pitch"),
    ("sweep_round", "Notes: sweeps open and close"),
    ("copies", "Body: copies"),
    ("fm_decay", "Body: FM decay"),
    ("fm_sustain", "Body: FM sustain"),
    ("guitar_tone", "Guitar: tone"),
    ("guitar_mute", "Guitar: mute"),
    ("guitar_pick", "Guitar: finger or pick"),
    ("attack", "Volume: attack"),
    ("decay", "Volume: decay"),
    ("sustain", "Volume: sustain"),
    ("release", "Volume: release"),
    ("length", "Notes: length"),
    ("glide", "Notes: slide"),
    ("level", "Volume"),
];
/// The list of knobs a link can turn. An empty name becomes that of the first choice for a new link.
fn pick_knob(ui: &mut Ui, i: usize, to: &mut String) {
    if to.is_empty() {
        *to = "cutoff".into();
        return;
    }
    ComboBox::from_id_salt(("to", i)).width(150.0).selected_text(knob_name(to)).show_ui(ui, |ui| {
        for (k, n) in KNOBS.iter().chain(MOVES) {
            if ui.selectable_label(to == k, *n).clicked() {
                *to = (*k).into();
            }
        }
    });
}
fn knob_name(k: &str) -> String {
    MOVES.iter().chain(KNOBS).find(|x| x.0 == k).map_or_else(|| k.replace(['_', '.'], " "), |x| x.1.into())
}

/// A knob of the sound, which can be linked.
fn knob(ui: &mut Ui, ch: usize, b: &mut Bass, name: &str, label: &str, fmt: fn(f32) -> String) -> Response {
    let start = BassSound::default().knob(name).map_or(0.0, |k| *k.0);
    let linkable = crate::bass::linkable(name);
    let linked = b.motion.links.iter().any(|l| l.to == name) || name == "cutoff" && b.sound.wobble > 0.0;
    let Some((v, r)) = b.sound.knob(name) else { return ui.label(name) };
    let k = Knob::new(v, r.lo..=r.hi, start, label).auto(Owner::Channel(ch), name).fmt(fmt);
    let k = if linkable { k.links(linked) } else { k };
    ui.add(if r.log { k.log() } else { k })
}

/// One character for the whole sound.
pub fn all_character(ui: &mut Ui, b: &mut Bass) {
    let now = b.character();
    ComboBox::from_id_salt("character").width(92.0).selected_text(now.map_or("Mixed", Character::label)).show_ui(ui, |ui| {
        for c in Character::ALL {
            if ui.selectable_label(now == Some(*c), c.label()).clicked() {
                b.set_character(*c);
            }
        }
    }).response.on_hover_text("Character: the kind of maths behind the sound. The knobs stay where they are.\nClean is exact, Warm is round like a valve amplifier, Vintage sags and drifts like an old synth, Aggressive is hard and bright");
}

impl App {
    pub fn bass(&mut self, ui: &mut Ui) {
        let ch = self.channel;
        let names: Vec<String> = self.project.channels.iter().map(|c| c.name.clone()).collect();
        let inserts: Vec<String> = self.project.inserts.iter().map(|i| i.name.clone()).collect();
        let kick = self.project.kick();
        let Some(Instrument::Bass(b)) = self.project.channels.get_mut(ch).map(|c| &mut c.instrument) else { return };
        let id = Id::unique("bass tab");
        let mut tab = ui.data(|d| d.get_temp::<Tab>(id)).unwrap_or_default();
        ui.horizontal(|ui| {
            for (t, name, tip) in [
                (Tab::Sound, "Sound", "The low layer, the body, the filter and the distortion"),
                (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, envelopes, macro knobs and the pad"),
                (Tab::Pattern, "Pattern", "A line of steps that one held note plays, and the arpeggiator"),
                (Tab::Effects, "Effects", "Echo, reverb and more on the body, while the low layer stays clean"),
            ] {
                ui.selectable_value(&mut tab, t, name).on_hover_text(tip);
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Character").color(DIM));
            all_character(ui, b);
        });
        ui.data_mut(|d| d.insert_temp(id, tab));
        if let Some((to, from)) = take_link(ui.ctx())
            && b.motion.links.len() < MAX_LINKS
        {
            b.motion.links.push(Link { from, by: Source::Always, to, amount: 0.2 });
        }
        ui.push_id(("bass", tab as u8), |ui| match tab {
            Tab::Sound => {
                flow(ui, |ui| sound(ui, ch, b, &names, kick));
            }
            Tab::Movement => {
                let linked = b.motion.links.iter().any(|l| l.to == "wobble");
                let wobble = |ui: &mut Ui| {
                    if let Some((v, r)) = b.sound.knob("wobble") {
                        ui.add(Knob::new(v, r.lo..=r.hi, 0.0, "Moves filter").auto(Owner::Channel(ch), "wobble").links(linked).fmt(octaves));
                    }
                };
                movement(ui, Place { ch, head: "" }, &mut b.motion, wobble, pick_knob);
            }
            Tab::Pattern => {
                let ready = || crate::basses::riffs().iter().map(|r| (r.name.as_str(), r.about.as_str(), &r.riff)).collect();
                pattern(ui, Place { ch, head: "" }, &mut b.line, &mut b.patterns, ready);
            }
            Tab::Effects => {
                ui.checkbox(&mut b.sound.fx_sub, "The low layer too").on_hover_text("Off keeps the low notes clean and in the middle");
                mixer::chain(ui, &mut b.fx, &mut self.slot, fits);
                ui.separator();
                ui.horizontal_wrapped(|ui| match b.fx.iter_mut().find(|s| s.id == self.slot) {
                    Some(s) => {
                        if !s.on {
                            ui.set_opacity(0.5);
                        }
                        ui.push_id(s.id, |ui| mixer::effect(ui, Owner::Inner(ch, s.id), &mut s.effect, &inserts));
                    }
                    None => {
                        let t = "These effects belong to this bass. They work on the body, so the low notes stay clean.";
                        ui.label(RichText::new(t).color(DIM));
                    }
                });
            }
        });
    }
}

fn sound(ui: &mut Ui, ch: usize, b: &mut Bass, names: &[String], kick: Option<usize>) {
    section(ui, "Low layer", |ui| {
        ui.vertical(|ui| {
            ui.checkbox(&mut b.sound.sub, "On").on_hover_text("A plain, clean tone under everything. It skips the filter and the distortion");
            choose(ui, "sub", &mut b.sound.sub_wave, SubWave::ALL, SubWave::label);
        });
        ui.add_enabled_ui(b.sound.sub, |ui| {
            knob(ui, ch, b, "sub_level", "Level", level_db);
            let r = knob(ui, ch, b, "sub_octave", "Octave", whole);
            round(r, &mut b.sound.sub_octave);
            knob(ui, ch, b, "warmth", "Warmth", pct);
            knob(ui, ch, b, "split", "Split", hz);
        });
    });
    section(ui, "Body", |ui| {
        ui.vertical(|ui| {
            choose(ui, "body", &mut b.sound.body, BassBody::ALL, BassBody::label);
            character(ui, "body character", &mut b.sound.body_character);
        });
        knob(ui, ch, b, "body_level", "Level", level_db);
        match b.sound.body {
            BassBody::Tones | BassBody::Acid => {
                knob(ui, ch, b, "blend", "Saw / square", pct);
                knob(ui, ch, b, "pulse", "Pulse", pct);
                if b.sound.body == BassBody::Tones {
                    knob(ui, ch, b, "mix", "Tone 1 / 2", pct);
                    let r = knob(ui, ch, b, "semi_b", "Tone 2 pitch", semis);
                    round(r, &mut b.sound.semi_b);
                    knob(ui, ch, b, "detune", "Detune", cents);
                }
                ui.checkbox(&mut b.sound.old_square, "Old square").on_hover_text("The lopsided square wave of an old acid machine");
            }
            BassBody::Fm => {
                knob(ui, ch, b, "fm_ratio", "Pitch", times);
                knob(ui, ch, b, "fm_amount", "Amount", plain);
                knob(ui, ch, b, "fm_decay", "Decay", secs);
                knob(ui, ch, b, "fm_sustain", "Sustain", pct);
                knob(ui, ch, b, "fm_feedback", "Roughness", pct);
            }
            BassBody::Guitar => {
                ComboBox::from_id_salt("guitar").width(92.0).selected_text(guitar(b.sound.guitar.name())).show_ui(ui, |ui| {
                    for n in GUITARS {
                        if let Some(x) = crate::measured::Body::new(n) {
                            ui.selectable_value(&mut b.sound.guitar, x, guitar(n));
                        }
                    }
                });
                knob(ui, ch, b, "guitar_tone", "Brightness", pct);
                knob(ui, ch, b, "guitar_mute", "Muted", pct);
                knob(ui, ch, b, "guitar_pick", "Pick noise", times);
            }
        }
    });
    section(ui, "Width and noise", |ui| {
        let r = knob(ui, ch, b, "copies", "Copies", copies);
        round(r, &mut b.sound.copies);
        knob(ui, ch, b, "spread", "Spread", cents);
        knob(ui, ch, b, "width", "Width", pct);
        knob(ui, ch, b, "noise", "Noise", level_db);
        knob(ui, ch, b, "tune", "Tuning", semis);
    });
    section(ui, "Filter", |ui| {
        ui.vertical(|ui| {
            choose(ui, "filter", &mut b.sound.filter, BassFilter::ALL, BassFilter::label);
            character(ui, "filter character", &mut b.sound.filter_character);
        });
        knob(ui, ch, b, "cutoff", "Cutoff", hz);
        knob(ui, ch, b, "resonance", "Resonance", pct);
        knob(ui, ch, b, "open", "Opens by", octaves);
        knob(ui, ch, b, "open_decay", "Closes in", secs);
        knob(ui, ch, b, "key_follow", "Key follow", signed_pct);
        knob(ui, ch, b, "vel_open", "Velocity", octaves);
    });
    section(ui, "Distortion", |ui| {
        character(ui, "drive character", &mut b.sound.drive_character);
        knob(ui, ch, b, "drive_before", "Before filter", dbs);
        knob(ui, ch, b, "drive", "After filter", dbs);
    });
    section(ui, "Tone of the body", |ui| {
        knob(ui, ch, b, "bass", "Bass", dbs);
        knob(ui, ch, b, "middle", "Middle", dbs);
        knob(ui, ch, b, "treble", "Treble", dbs);
        knob(ui, ch, b, "low_cut", "Low cut", cut_hz);
    });
    section(ui, "Volume", |ui| {
        knob(ui, ch, b, "attack", "Attack", secs);
        knob(ui, ch, b, "decay", "Decay", secs);
        knob(ui, ch, b, "sustain", "Sustain", pct);
        knob(ui, ch, b, "release", "Release", secs);
        knob(ui, ch, b, "level", "Level", dbs);
    });
    section(ui, "Notes", |ui| {
        knob(ui, ch, b, "glide", "Slide", secs);
        knob(ui, ch, b, "length", "Length", pct);
        knob(ui, ch, b, "accent", "Accent", pct);
        knob(ui, ch, b, "accent_decay", "Accent fall", secs);
        knob(ui, ch, b, "sweep_filter", "Sweep filter", octaves);
        knob(ui, ch, b, "sweep_pitch", "Sweep pitch", semis);
        knob(ui, ch, b, "sweep_round", "Open and close", pct);
        ui.vertical(|ui| {
            ui.checkbox(&mut b.sound.glide_always, "Always slide").on_hover_text("Also between notes that do not overlap");
            ui.checkbox(&mut b.sound.sweep_low, "Low layer bends too").on_hover_text("Off, the low layer stays on its note while sweeps and bends move the rest");
            ui.checkbox(&mut b.sound.restart, "Start afresh").on_hover_text("Overlapping notes start over instead of flowing on");
        });
    });
    section(ui, "Kick dip", |ui| {
        knob(ui, ch, b, "dip", "Depth", pct);
        knob(ui, ch, b, "dip_release", "Comes back", secs);
        ui.vertical(|ui| {
            ui.label(RichText::new("Makes room for").size(11.0).color(DIM));
            let auto = kick.map_or("No kick yet".to_string(), |k| format!("{} (found)", names[k]));
            let now = b.dip_from.and_then(|c| names.get(c)).unwrap_or(&auto);
            ComboBox::from_id_salt("dip").width(110.0).selected_text(now).show_ui(ui, |ui| {
                ui.selectable_value(&mut b.dip_from, None, "The first kick");
                for (i, n) in names.iter().enumerate().filter(|(i, _)| *i != ch) {
                    ui.selectable_value(&mut b.dip_from, Some(i), n);
                }
            });
        });
    });
}
const GUITARS: [&str; 3] = ["bass", "pick_bass", "upright_bass"];
fn guitar(n: &str) -> &'static str {
    match n {
        "pick_bass" => "Picked",
        "upright_bass" => "Upright",
        _ => "Fingered",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_is_a_knob() {
        let mut s = BassSound::default();
        for (k, _) in KNOBS {
            assert!(s.knob(k).is_some() && crate::bass::linkable(k), "{k}");
        }
        for (k, _) in MOVES {
            assert!(crate::motion::Links::default().moves(k), "{k}");
        }
        for n in GUITARS {
            assert!(crate::measured::Body::new(n).is_some(), "{n}");
        }
    }
}
