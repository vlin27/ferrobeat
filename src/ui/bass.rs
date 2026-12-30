//! The Bass instrument on the screen, one tab at a time.

use super::mixer;
use super::motion::{flow, movement, round, section};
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
fn level_db(v: f32) -> String {
    if v <= SILENT { "off".into() } else { dbs(v) }
}
fn copies(v: f32) -> String {
    format!("{v:.0}x")
}
fn signed_pct(v: f32) -> String {
    format!("{:+.0}%", v * 100.0)
}
fn cut_hz(v: f32) -> String {
    if v <= 20.0 { "off".into() } else { hz(v) }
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
fn character(ui: &mut Ui, id: &str, c: &mut Character) {
    choose(ui, id, c, Character::ALL, Character::label);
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
                let Some((on, r)) = b.sound.knob("wobble") else { return };
                movement(ui, ch, &mut b.motion, KNOBS, "Or right-click a knob on the Sound tab", |ui| {
                    ui.add(Knob::new(on, r.lo..=r.hi, 0.0, "Moves filter").auto(Owner::Channel(ch), "wobble").fmt(octaves));
                });
            }
            Tab::Pattern => pattern(ui, ch, b),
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

fn pattern(ui: &mut Ui, ch: usize, b: &mut Bass) {
    flow(ui, |ui| {
        section(ui, "What plays", |ui| {
            ui.vertical(|ui| {
                choose(ui, "mode", &mut b.line.mode, PlayMode::ALL, PlayMode::label);
                if b.line.mode == PlayMode::Arp {
                    choose(ui, "order", &mut b.line.order, ArpOrder::ALL, ArpOrder::label);
                }
            });
            choose(ui, "speed", &mut b.line.speed, Speed::ALL, Speed::label);
            let mut line = |ui: &mut Ui, name: &str, label: &str, start: f32, f: fn(f32) -> String| {
                let full = format!("line.{name}");
                if let Some((v, r)) = b.line.knob(name) {
                    ui.add(Knob::new(v, r.lo..=r.hi, start, label).auto(Owner::Channel(ch), &full).fmt(f))
                } else {
                    ui.label("")
                }
            };
            line(ui, "swing", "Swing", 0.0, pct);
            line(ui, "own_tempo", "Own tempo", 0.0, |v| if v < 40.0 { "song's".into() } else { format!("{v:.1} BPM") });
            let r = line(ui, "octaves", "Octaves", 1.0, whole);
            round(r, &mut b.line.octaves);
            ui.checkbox(&mut b.line.pick, "Keys pick patterns").on_hover_text("C3 plays pattern 1, the next key pattern 2, and so on, instead of moving the pattern to the key");
        });
        let slot = b.slot();
        section(ui, "Pattern", |ui| {
            for i in 0..PATTERNS {
                let filled = b.riff(i).is_some_and(|r| *r != Riff::default());
                let t = RichText::new((i + 1).to_string()).color(if slot == i { INK } else if filled { TEXT } else { DIM });
                let fill = if slot == i { ACCENT } else { RAISED };
                if ui.add(Button::new(t).fill(fill).min_size(vec2(20.0, 20.0))).clicked() {
                    b.line.slot = (i + 1) as f32;
                }
            }
            ui.menu_button("Ready-made", |ui| {
                ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for r in crate::basses::riffs() {
                        if ui.button(&r.name).on_hover_text(&r.about).clicked() {
                            *b.riff_mut(slot) = r.riff.clone();
                            if b.line.mode == PlayMode::Notes {
                                b.line.mode = PlayMode::Pattern;
                            }
                            ui.close();
                        }
                    }
                });
            });
            ui.menu_button("...", |ui| {
                let clip = Id::unique("riff clip");
                if ui.button("Clear").clicked() {
                    *b.riff_mut(slot) = Riff::default();
                }
                for (t, by) in [("Up an octave", 12), ("Down an octave", -12), ("Up a semitone", 1), ("Down a semitone", -1)] {
                    if ui.button(t).clicked() {
                        b.riff_mut(slot).shift(by);
                    }
                }
                if ui.button("Copy").clicked() {
                    let r = b.riff_mut(slot).clone();
                    ui.data_mut(|d| d.insert_temp(clip, r));
                }
                if let Some(r) = ui.data(|d| d.get_temp::<Riff>(clip))
                    && ui.button("Paste").clicked()
                {
                    *b.riff_mut(slot) = r;
                }
            });
        });
    });
    if b.line.mode == PlayMode::Notes {
        let t = "The notes you draw play as they are. Pick \"Step pattern\" to let each long note play this line of steps.";
        ui.add(Label::new(RichText::new(t).color(DIM)).wrap());
    }
    grid(ui, b);
}

/// The steps of the pattern, 16 in a row where there is room: drag the bar for the pitch, the thin line for the length, and
/// click the three boxes.
fn grid(ui: &mut Ui, b: &mut Bass) {
    let slot = b.slot();
    let mut riff = b.riff(slot).cloned().unwrap_or_default();
    let old = riff.clone();
    let mut n = riff.steps.len();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Steps").color(DIM));
        if ui.add(DragValue::new(&mut n).range(1..=MAX_STEPS).speed(0.1)).changed() {
            riff.steps.resize(n.clamp(1, MAX_STEPS), Step::default());
        }
        ui.label(RichText::new("Drag up or down for the pitch. Double-click for a rest").size(11.0).color(DIM));
    });
    let across = if ui.available_width() < 420.0 { 8 } else { 16 };
    let wide = ((ui.available_width() - 62.0) / across as f32).clamp(20.0, 44.0);
    for (row, steps) in riff.steps.chunks_mut(across).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let (names, _) = ui.allocate_exact_size(vec2(54.0, 156.0), Sense::hover());
            for (y, t) in [(36.0, "Pitch"), (81.0, "Length"), (97.0, "Slide"), (113.0, "Accent"), (131.0, "Sweep"), (149.0, "Step")] {
                ui.painter().text(pos2(names.left(), names.top() + y), Align2::LEFT_CENTER, t, FontId::proportional(11.0), DIM);
            }
            for (i, s) in steps.iter_mut().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(wide - 2.0, 156.0), Sense::hover());
                let id = ui.scope_id().with(("step", row, i));
                let part = |top: f32, high: f32| Rect::from_min_size(r.min + vec2(0.0, top), vec2(r.width(), high));
                let (pitch, length) = (part(0.0, 72.0), part(75.0, 12.0));
                let c = ui.interact(pitch, id.with("p"), Sense::click_and_drag());
                if c.dragged()
                    && let Some(q) = c.interact_pointer_pos()
                {
                    let v = (pitch.center().y - q.y) / (pitch.height() / 2.0 - 4.0) * 12.0;
                    (s.pitch, s.rest) = ((v.round() as i32).clamp(-24, 24) as i8, false);
                }
                if c.double_clicked() {
                    s.rest = !s.rest;
                }
                let p = ui.painter();
                p.rect_filled(pitch, 0.0, if i % 4 == 0 { RAISED } else { EDGE });
                p.hline(pitch.x_range(), pitch.center().y, Stroke::new(1.0, LINE_BAR));
                if !s.rest {
                    let y = pitch.center().y - (s.pitch as f32 / 12.0).clamp(-1.0, 1.0) * (pitch.height() / 2.0 - 4.0);
                    let bar = Rect::from_center_size(pos2(r.center().x, y), vec2(r.width() - 4.0, 7.0));
                    p.rect_filled(bar, 1.0, ACCENT);
                    let above = s.pitch <= 0;
                    let ty = if above { y - 11.0 } else { y + 11.0 };
                    p.text(pos2(r.center().x, ty), Align2::CENTER_CENTER, format!("{:+}", s.pitch), FontId::proportional(10.0), DIM);
                }
                let tip = if s.rest { "A rest".to_string() } else { if s.bend != 0.0 { format!("{:+} semitones, bends by {:+.2}", s.pitch, s.bend) } else { format!("{:+} semitones", s.pitch) } };
                c.context_menu(|ui| {
                    ui.horizontal(|ui| {
                        ui.label("Semitones");
                        ui.add(DragValue::new(&mut s.pitch).range(-36..=36));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Length");
                        let mut v = s.length * 100.0;
                        if ui.add(DragValue::new(&mut v).range(5.0..=100.0).suffix("%")).changed() {
                            s.length = v / 100.0;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Bend by its end");
                        ui.add(DragValue::new(&mut s.bend).range(-12.0..=12.0).speed(0.05).max_decimals(2).suffix(" st"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Sweep, in steps");
                        ui.add(DragValue::new(&mut s.sweep).range(-16.0..=16.0).speed(0.05).max_decimals(2));
                    });
                    ui.checkbox(&mut s.rest, "Rest");
                });
                c.on_hover_text(tip);
                let c = ui.interact(length, id.with("l"), Sense::click_and_drag());
                if let Some(q) = c.interact_pointer_pos().filter(|_| c.dragged() || c.clicked()) {
                    s.length = ((q.x - length.left()) / length.width()).clamp(0.05, 1.0);
                }
                let p = ui.painter();
                p.rect_filled(length, 0.0, EDGE);
                if !s.rest {
                    let end = if s.slide { 1.0 } else { s.length };
                    p.rect_filled(Rect::from_min_size(length.min, vec2(length.width() * end, length.height())), 0.0, if s.slide { DIM } else { ACCENT });
                }
                c.on_hover_text(if s.slide { "Slides into the next step".to_string() } else { format!("Sounds for {} of the step", pct(s.length)) });
                for (top, on, name) in [(91.0, &mut s.slide, "Slide: flow into the next step"), (107.0, &mut s.accent, "Accent: louder and brighter")] {
                    let b = part(top, 12.0);
                    let c = ui.interact(b, id.with(name), Sense::click());
                    if c.clicked() {
                        *on = !*on;
                    }
                    ui.painter().rect_filled(b, 0.0, if *on { ACCENT } else { RAISED });
                    c.on_hover_text(name);
                }
                let area = part(123.0, 16.0);
                let c = ui.interact(area, id.with("s"), Sense::click_and_drag());
                if c.dragged() {
                    let v = s.sweep - c.drag_delta().y * 0.05;
                    s.sweep = v.clamp(-16.0, 16.0);
                }
                if c.drag_stopped() {
                    s.sweep = (s.sweep * 4.0).round() / 4.0;
                }
                if c.double_clicked() {
                    s.sweep = 0.0;
                }
                let p = ui.painter();
                p.rect_filled(area, 0.0, EDGE);
                if s.sweep != 0.0 && !s.rest {
                    let w = (s.sweep.abs() / 4.0).sqrt().clamp(0.25, 1.0) * (area.width() - 6.0);
                    let (low, high) = (area.bottom() - 3.0, area.top() + 3.0);
                    let (a, z) = if s.sweep > 0.0 { (low, high) } else { (high, low) };
                    p.line_segment([pos2(area.left() + 3.0, a), pos2(area.left() + 3.0 + w, z)], Stroke::new(2.0, ACCENT));
                }
                let way = if s.sweep == 0.0 { "No sweep".to_string() } else { format!("Sweeps {} over {} steps", if s.sweep > 0.0 { "up" } else { "down" }, (s.sweep.abs() * 100.0).round() / 100.0) };
                c.on_hover_text(format!("{way}. Drag up or down, double-click for none. The Sweep knobs on the Sound tab say how far"));
                let at = part(143.0, 12.0).center();
                ui.painter().text(at, Align2::CENTER_CENTER, (row * across + i + 1).to_string(), FontId::proportional(10.0), DIM);
            }
        });
    }
    if riff != old {
        *b.riff_mut(slot) = riff;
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
        for n in GUITARS {
            assert!(crate::measured::Body::new(n).is_some(), "{n}");
        }
    }
}
