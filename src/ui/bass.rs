//! The Bass instrument on the screen, one tab at a time.

use super::face::{self, Form, beside, cards, cells, check, named, note, title, title_on};
use super::shared::{round, *};
use super::widgets::*;
use super::*;
use crate::bass::*;
use crate::motion::{Link, MAX_LINKS, Source};

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Main,
    Body,
    Filter,
    Notes,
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

type Fmt = fn(f32) -> String;
fn knobs(ui: &mut Ui, form: Form, ch: usize, b: &mut Bass, list: &[(&str, &str, Fmt)]) {
    cells(ui, form, list.len(), |ui, i| {
        let (k, label, f) = list[i];
        let r = knob(ui, ch, b, k, label, f);
        // These only take whole numbers.
        match k {
            "sub_octave" => round(r, &mut b.sound.sub_octave),
            "semi_b" => round(r, &mut b.sound.semi_b),
            "copies" => round(r, &mut b.sound.copies),
            _ => {}
        }
    });
}

impl App {
    pub fn bass(&mut self, ui: &mut Ui) {
        let ch = self.channel;
        let names: Vec<String> = self.project.channels.iter().map(|c| c.name.clone()).collect();
        let inserts: Vec<String> = self.project.inserts.iter().map(|i| i.name.clone()).collect();
        let (kick, bpm) = (self.project.kick(), self.project.bpm);
        if !matches!(self.project.channels[ch].instrument, Instrument::Bass(_)) {
            return;
        }
        let (all, now) = self.ready_sounds();
        let about = now.map_or("", |i| &*all[i].about);
        let Instrument::Bass(b) = &mut self.project.channels[ch].instrument else { return };
        let id = Id::unique(("bass tab", ch));
        let mut tab = ui.data(|d| d.get_temp::<Tab>(id)).unwrap_or_default();
        face::dress(ui, face::BASS);
        let to = face::head(ui, face::BASS, Some(&names[ch]), id, b, &large::picks(&all), now, |_, _| {});
        face::tabs(ui, &mut tab, &[
            (Tab::Main, "Main", "How it sounds right now, and the knobs that matter most"),
            (Tab::Body, "Body", "The low layer, and what you hear above it"),
            (Tab::Filter, "Filter", "What the filter lets through, the distortion and the tone"),
            (Tab::Notes, "Notes", "How a note begins and ends, slides, and makes room for the kick"),
            (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, envelopes, macros and the pad"),
            (Tab::Pattern, "Pattern", "A line of steps that one held note plays, and the arpeggiator"),
            (Tab::Effects, "Effects", "Echo, reverb and more on the body, while the low layer stays clean"),
        ], |ui| {
            if let Some(c) = face::characters(ui, b.character(), "Character") {
                b.set_character(c);
            }
        });
        ui.data_mut(|d| d.insert_temp(id, tab));
        if let Some((to, from)) = take_link(ui.ctx())
            && b.motion.links.len() < MAX_LINKS
        {
            b.motion.links.push(Link { from, by: Source::Always, to, amount: 0.2 });
        }
        let place = Place { ch, head: "" };
        face::page(ui, ("bass", tab as u8), false, |ui| match tab {
            Tab::Main => {
                stage(ui, b, bpm, about);
                cards(ui, &[1.0], |ui, _| knobs(ui, Form::Dial(76.0), ch, b, &[
                    ("sub_level", "Low layer", level_db), ("body_level", "Body", level_db), ("cutoff", "Cutoff", hz), ("resonance", "Resonance", pct), ("wobble", "Wobble", octaves),
                    ("drive", "Dirt", dbs), ("dip", "Room for the kick", pct), ("level", "Volume", dbs),
                ]));
                cards(ui, &[1.2, 1.0], |ui, i| {
                    if i == 0 {
                        title(ui, "What it is made of");
                        face::line(ui, |ui| {
                            named(ui, "Body", |ui| {
                                if let Some(x) = face::segments(ui, Some(b.sound.body), BassBody::ALL, BassBody::label) {
                                    b.sound.body = x;
                                }
                            });
                            named(ui, "Filter", |ui| choose(ui, "filter", &mut b.sound.filter, BassFilter::ALL, BassFilter::label));
                        });
                    } else {
                        title(ui, "Macros of this sound");
                        macros_in_use(ui, place, &mut b.motion);
                    }
                });
            }
            Tab::Body => {
                stage(ui, b, bpm, about);
                body(ui, ch, b);
            }
            Tab::Filter => {
                stage(ui, b, bpm, about);
                filter(ui, ch, b);
            }
            Tab::Notes => {
                stage(ui, b, bpm, about);
                notes(ui, ch, b, &names, kick);
            }
            Tab::Movement => {
                let linked = b.motion.links.iter().any(|l| l.to == "wobble");
                let sound = &mut b.sound;
                let mut wobble = |ui: &mut Ui| {
                    if let Some((v, r)) = sound.knob("wobble") {
                        ui.add(Knob::new(v, r.lo..=r.hi, 0.0, "Moves the filter").auto(Owner::Channel(ch), "wobble").links(linked).fmt(octaves));
                    }
                };
                movement(ui, place, &mut b.motion, "Or right-click any knob and choose what turns it", Some(&mut wobble), |ui, i, to| pick_knob(ui, i, to, &[KNOBS, MOVES]));
            }
            Tab::Pattern => {
                let ready = || crate::basses::riffs().iter().map(|r| (r.name.as_str(), r.about.as_str(), &r.riff)).collect();
                pattern(ui, place, &mut b.line, &mut b.patterns, ready);
            }
            Tab::Effects => {
                let hint = "These effects belong to this bass. They work on the body, so the low notes stay clean.";
                effects(ui, &mut b.fx, &mut self.slot, fits, hint, |s| Owner::Inner(ch, s), &inserts, |ui| {
                    check(ui, &mut b.sound.fx_sub, "The low layer too").on_hover_text("Off keeps the low notes clean and in the middle");
                });
            }
        });
        if let Some(i) = to {
            self.use_sound(all[i]);
        }
    }
}

/// One low note as it really sounds: the body above, the low layer below.
fn stage(ui: &mut Ui, b: &Bass, bpm: f32, about: &str) {
    let high = face::tall(ui, 180.0);
    let wide = ui.available_width();
    let c = face::color(ui);
    let (r, resp, p) = face::stage(ui, wide, high, c);
    face::picture_ends(ui, r.bottom());
    let columns = (r.width() - 116.0).max(100.0) as usize;
    // Effects are not in the picture, so a change of them does not need a new one.
    let mut key = b.clone();
    (key.fx, key.patterns) = (vec![], vec![]);
    let seen = face::kept(ui, resp.id.with("wave"), &(key, bpm.to_bits(), columns), || {
        let (body, low) = crate::dsp::bass::sketch(b, bpm);
        let most = |x: &[f32]| x.iter().fold(0.05f32, |m, v| m.max(v.abs()));
        let (a, z) = (1.0 / most(&body), 1.0 / most(&low).max(0.25));
        (face::reach(&body, columns).iter().map(|v| v.map(|v| v * a)).collect::<Vec<_>>(), face::reach(&low, columns).iter().map(|v| v.map(|v| v * z)).collect::<Vec<_>>())
    });
    let split = r.top() + r.height() * 0.64;
    p.rect_filled(Rect::from_min_max(pos2(r.left(), split), r.max), CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 }, INK.gamma_multiply(0.14));
    let area = Rect::from_x_y_ranges(r.left() + 104.0..=r.right() - 12.0, r.y_range());
    for i in 1..4 {
        p.vline(area.left() + area.width() * i as f32 / 4.0, r.y_range(), Stroke::new(1.0, INK.gamma_multiply(0.2)));
    }
    let mid = r.top() + r.height() * 0.35;
    trace(&p, area, mid, r.height() * 0.24, &seen.0);
    let low = split + (r.bottom() - split) / 2.0;
    face::swing(&p, area, low, (r.bottom() - split) * 0.38, &seen.1.iter().map(|v| [v[0].min(0.0), v[1].max(0.0)]).collect::<Vec<_>>(), INK);
    note(&p, pos2(r.left() + 14.0, mid), Align2::LEFT_CENTER, "Body");
    note(&p, pos2(r.left() + 14.0, low), Align2::LEFT_CENTER, "Low layer");
    p.text(r.right_top() + vec2(-12.0, 8.0), Align2::RIGHT_TOP, about, FontId::proportional(13.0), INK);
    resp.on_hover_text("One low note for a beat, worked out with every knob as it stands: the body above, the low layer below. Without the effects");
}
/// A wave as a line, from the lowest and highest point of each column.
fn trace(p: &Painter, r: Rect, mid: f32, high: f32, wave: &[[f32; 2]]) {
    let px = 1.1 / high;
    let mut last: Option<[f32; 2]> = None;
    let line: Vec<[f32; 2]> = wave.iter().map(|v| {
        // Joined to the column before it, so that steep parts have no gaps.
        let l = last.replace(*v).unwrap_or(*v);
        [v[0].min(l[1]) - px, v[1].max(l[0]) + px]
    }).collect();
    let n = (line.len().max(2) - 1) as f32;
    let top: Vec<Pos2> = line.iter().enumerate().map(|(i, v)| pos2(r.left() + r.width() * i as f32 / n, mid - v[1] * high)).collect();
    face::fill_to(p, &top, |i| mid - line[i][0] * high, INK);
}

fn body(ui: &mut Ui, ch: usize, b: &mut Bass) {
    cards(ui, &[1.0], |ui, _| {
        title(ui, "Body: what you hear above the low layer");
        let both = std::cell::RefCell::new(&mut *b);
        beside(ui, 150.0, |ui| {
            let b = &mut **both.borrow_mut();
            named(ui, "Made of", |ui| choose(ui, "body", &mut b.sound.body, BassBody::ALL, BassBody::label));
            named(ui, "Character", |ui| character(ui, "body character", &mut b.sound.body_character));
            if b.sound.body == BassBody::Guitar {
                named(ui, "Which bass guitar", |ui| {
                    ComboBox::from_id_salt("guitar").selected_text(guitar(b.sound.guitar.name())).show_ui(ui, |ui| {
                        for n in GUITARS {
                            if let Some(x) = crate::measured::Body::new(n) {
                                ui.selectable_value(&mut b.sound.guitar, x, guitar(n));
                            }
                        }
                    });
                });
            }
        }, |ui| {
            let b = &mut **both.borrow_mut();
            let mut list: Vec<(&str, &str, Fmt)> = vec![("body_level", "Level", level_db)];
            match b.sound.body {
                BassBody::Tones | BassBody::Acid => {
                    list.extend([("blend", "Saw to square", pct as Fmt), ("pulse", "Pulse", pct)]);
                    if b.sound.body == BassBody::Tones {
                        list.extend([("mix", "Tone 1 or 2", pct as Fmt), ("semi_b", "Tone 2 pitch", semis), ("detune", "Detune", cents)]);
                    }
                }
                BassBody::Fm => list.extend([("fm_ratio", "Pitch", times as Fmt), ("fm_amount", "Amount", plain), ("fm_decay", "Decay", secs), ("fm_sustain", "Sustain", pct), ("fm_feedback", "Roughness", pct)]),
                BassBody::Guitar => list.extend([("guitar_tone", "Brightness", pct as Fmt), ("guitar_mute", "Muted", pct), ("guitar_pick", "Pick noise", times)]),
            }
            knobs(ui, Form::Dial(56.0), ch, b, &list);
            if matches!(b.sound.body, BassBody::Tones | BassBody::Acid) {
                check(ui, &mut b.sound.old_square, "Old square").on_hover_text("The lopsided square wave of an old acid machine");
            }
        });
    });
    cards(ui, &[1.1, 1.0], |ui, i| {
        if i == 0 {
            title_on(ui, &mut b.sound.sub, "Low layer: the deep note underneath").on_hover_text("A plain, clean tone under everything. It skips the filter and the distortion");
            let both = std::cell::RefCell::new(&mut *b);
            beside(ui, 110.0, |ui| {
                ui.spacing_mut().combo_width = 106.0;
                named(ui, "Wave", |ui| choose(ui, "sub", &mut both.borrow_mut().sound.sub_wave, SubWave::ALL, SubWave::label));
            }, |ui| {
                knobs(ui, Form::Dial(52.0), ch, &mut both.borrow_mut(), &[("sub_level", "Level", level_db), ("sub_octave", "Octave", whole), ("warmth", "Warmth", pct), ("split", "Up to", hz)]);
            });
        } else {
            title(ui, "Copies and noise");
            knobs(ui, Form::Dial(52.0), ch, b, &[("copies", "Copies", copies), ("spread", "Spread", cents), ("width", "Width", pct), ("noise", "Noise", level_db), ("tune", "Tuning", semis)]);
        }
    });
}

fn filter(ui: &mut Ui, ch: usize, b: &mut Bass) {
    cards(ui, &[1.0], |ui, _| {
        title(ui, "Filter: takes parts of the sound away");
        let both = std::cell::RefCell::new(&mut *b);
        beside(ui, 150.0, |ui| {
            let s = &mut both.borrow_mut().sound;
            named(ui, "Kind", |ui| choose(ui, "filter", &mut s.filter, BassFilter::ALL, BassFilter::label));
            named(ui, "Character", |ui| character(ui, "filter character", &mut s.filter_character));
        }, |ui| {
            knobs(ui, Form::Dial(56.0), ch, &mut both.borrow_mut(), &[
                ("cutoff", "Cutoff", hz), ("resonance", "Resonance", pct), ("open", "Opens by", octaves), ("open_decay", "Closes in", secs), ("key_follow", "High notes", signed_pct), ("vel_open", "Hard notes", octaves),
            ]);
        });
    });
    cards(ui, &[1.0, 1.1, 0.85], |ui, i| match i {
        0 => {
            title(ui, "Distortion");
            knobs(ui, Form::Dial(52.0), ch, b, &[("drive_before", "Before filter", dbs), ("drive", "After filter", dbs)]);
            named(ui, "Character", |ui| character(ui, "drive character", &mut b.sound.drive_character));
        }
        1 => {
            title(ui, "Tone of the body");
            knobs(ui, Form::Dial(52.0), ch, b, &[("bass", "Bass", dbs), ("middle", "Middle", dbs), ("treble", "Treble", dbs), ("low_cut", "Low cut", cut_hz)]);
        }
        _ => {
            title(ui, "Sweeps of the pattern's steps");
            knobs(ui, Form::Dial(52.0), ch, b, &[("sweep_filter", "Filter", octaves), ("sweep_pitch", "Pitch", semis), ("sweep_round", "Open, close", pct)]);
        }
    });
}

fn notes(ui: &mut Ui, ch: usize, b: &mut Bass, names: &[String], kick: Option<usize>) {
    cards(ui, &[1.0, 1.0], |ui, i| {
        if i == 0 {
            title(ui, "Volume of a note");
            knobs(ui, Form::Dial(56.0), ch, b, &[("attack", "Attack", secs), ("decay", "Decay", secs), ("sustain", "Sustain", pct), ("release", "Release", secs)]);
        } else {
            title(ui, "Slides and accents");
            knobs(ui, Form::Dial(56.0), ch, b, &[("glide", "Slide", secs), ("length", "Length", pct), ("accent", "Accent", pct), ("accent_decay", "Accent fall", secs)]);
        }
    });
    cards(ui, &[1.0, 1.0], |ui, i| {
        if i == 0 {
            title(ui, "Makes room for the kick");
            let both = std::cell::RefCell::new(&mut *b);
            beside(ui, 160.0, |ui| {
                named(ui, "Listens to", |ui| {
                    let b = &mut **both.borrow_mut();
                    let auto = kick.map_or("No kick yet".to_string(), |k| format!("{} (found)", names[k]));
                    let now = b.dip_from.and_then(|c| names.get(c)).unwrap_or(&auto);
                    ComboBox::from_id_salt("dip").width(150.0).selected_text(now).show_ui(ui, |ui| {
                        ui.selectable_value(&mut b.dip_from, None, "The first kick");
                        for (i, n) in names.iter().enumerate().filter(|(i, _)| *i != ch) {
                            ui.selectable_value(&mut b.dip_from, Some(i), n);
                        }
                    });
                });
            }, |ui| knobs(ui, Form::Dial(56.0), ch, &mut both.borrow_mut(), &[("dip", "Depth", pct), ("dip_release", "Comes back", secs)]));
        } else {
            title(ui, "How notes behave");
            check(ui, &mut b.sound.glide_always, "Always slide").on_hover_text("Also between notes that do not overlap");
            check(ui, &mut b.sound.sweep_low, "Low layer bends too").on_hover_text("Off, the low layer stays on its note while sweeps and bends move the rest");
            check(ui, &mut b.sound.restart, "Start afresh").on_hover_text("Overlapping notes start over instead of flowing on");
        }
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
