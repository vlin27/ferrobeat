//! The Synth instrument on the screen, one tab at a time and one layer at a time.

use super::mixer;
use super::shared::{round, section, *};
use super::widgets::*;
use super::*;
use crate::bass::*;
use crate::motion::{Link, MAX_LINKS, Source};
use crate::overtones::{Frame as Tones, NAMED};
use crate::presets;
use crate::super_synth::{linkable, *};

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Tones,
    Overtones,
    Filters,
    Movement,
    Notes,
    Layers,
    Effects,
}
/// What is on show: the tab, the layer, and the tone, overtones and frame picked there.
#[derive(Clone, Copy, Default)]
struct Look {
    tab: Tab,
    layer: usize,
    tone: usize,
    over: usize,
    frame: usize,
}

type Fmt = fn(f32) -> String;
fn octs(v: f32) -> String {
    format!("{v:+.0}")
}
fn ring_time(v: f32) -> String {
    if v >= 30.0 { "off".into() } else { secs(v) }
}
fn key(v: f32) -> String {
    key_name(v.round().clamp(0.0, 127.0) as u8)
}
fn off_db(v: f32) -> String {
    if v <= 0.0 { "off".into() } else { dbs(v) }
}

/// Every knob: its name, what people see, and how its value is written. The links use the same list.
const TONE: &[(&str, &str, Fmt)] = &[
    ("level", "Level", level_db),
    ("octave", "Octave", octs),
    ("semi", "Semitones", semis),
    ("fine", "Fine", cents),
    ("ratio", "Times pitch", times),
    ("shift", "Shift", hz2),
    ("hz", "Fixed pitch", hz2),
    ("pan", "Pan", pan),
    ("pulse", "Pulse", pct),
    ("phase", "Starts at", pct),
    ("copies", "Copies", copies),
    ("spread", "Spread", cents),
    ("sides", "Outer copies", pct),
    ("width", "Width", pct),
    ("to", "Filter 1 / 2", pct),
    ("dry", "Past filters", pct),
    ("velocity", "Velocity", pct),
    ("delay", "Comes in", secs),
    ("attack", "Attack", secs),
    ("decay", "Decay", secs),
    ("sustain", "Sustain", pct),
    ("lean", "Lean", signed_pct),
    ("sync", "Sync", times),
    ("fold", "Fold", pct),
    ("drive", "Drive", off_db),
    ("crush", "Crush", pct),
    ("hold", "Hold", pct),
    ("soften", "Soften", pct),
    ("fm1", "By tone 1", plain),
    ("fm2", "By tone 2", plain),
    ("fm3", "By tone 3", plain),
    ("fm4", "By tone 4", plain),
    ("fm5", "By tone 5", plain),
    ("fm6", "By tone 6", plain),
    ("ring", "Ring", pct),
];
const OVER: &[(&str, &str, Fmt)] = &[
    ("place", "Place", pct),
    ("time", "Time", secs),
    ("count", "Count", whole),
    ("tilt", "Tilt", dbs),
    ("odd_even", "Odd / even", signed_pct),
    ("comb_every", "Every", whole),
    ("comb", "Comb", pct),
    ("stretch", "Stretch", signed_pct),
    ("scatter", "Scatter", pct),
    ("seed", "Which", whole),
    ("formant", "Mouth", semis),
    ("voice", "Stays put", pct),
    ("ring_out", "Rings out", ring_time),
    ("rise", "Rises in", secs),
    ("blur", "Blur", pct),
    ("lag", "Lag", secs),
    ("sides", "Sides", pct),
    ("swirl", "Swirl", pct),
    ("swirl_rate", "Swirl speed", hz2),
    ("swirl_size", "Swirl size", plain),
];
const FILTER: &[(&str, &str, Fmt)] = &[
    ("cutoff", "Cutoff", hz),
    ("resonance", "Resonance", pct),
    ("drive", "Drive", off_db),
    ("env", "Opens by", octaves),
    ("attack", "Attack", secs),
    ("decay", "Decay", secs),
    ("sustain", "Sustain", pct),
    ("release", "Release", secs),
    ("key", "Key follow", signed_pct),
    ("velocity", "Velocity", octaves),
    ("gap", "Gap", octaves),
    ("vowel", "Vowel", pct),
    ("mix", "Mix", pct),
    ("level", "Level", dbs),
    ("pan", "Pan", pan),
];
const WHOLE: &[(&str, &str, Fmt)] = &[
    ("level", "Level", dbs),
    ("tune", "Tuning", semis),
    ("attack", "Attack", secs),
    ("decay", "Decay", secs),
    ("sustain", "Sustain", pct),
    ("release", "Release", secs),
    ("velocity", "Velocity", pct),
    ("punch", "Punch", pct),
    ("voices", "Voices", whole),
    ("glide", "Slide", secs),
    ("glide_by_distance", "By distance", pct),
    ("strum", "Strum", secs),
    ("length", "Length", pct),
    ("pitch_start", "Starts at", semis),
    ("pitch_time", "Slides for", secs),
    ("vibrato", "Vibrato", cents),
    ("vibrato_rate", "Speed", hz2),
    ("vibrato_delay", "Comes in", secs),
    ("drift", "Drift", pct),
    ("alternate", "Left, right", pct),
    ("detune", "Detune all", times),
    ("bend_all", "Bend all", times),
    ("serial", "1 into 2", pct),
    ("brightness", "Brightness", octaves),
    ("drive", "Drive", off_db),
    ("sweep_filter", "Sweep filter", octaves),
    ("sweep_pitch", "Sweep pitch", semis),
    ("sweep_round", "Way back", pct),
    ("accent", "Accent", pct),
];
const GATE: &[(&str, &str, Fmt)] = &[
    ("depth", "Depth", pct),
    ("length", "Length", pct),
    ("smooth", "Smooth", pct),
    ("swing", "Swing", pct),
    ("side", "Right is late", steps),
    ("wait", "Waits", secs),
    ("fade", "Fades in", secs),
];
/// These only take whole numbers.
const STEPPED: &[&str] = &["octave", "semi", "copies", "count", "comb_every", "seed", "voices"];

/// The list a name belongs to, what comes before the label, and the name within the list.
fn list_of(name: &str) -> (&'static [(&'static str, &'static str, Fmt)], String, &str) {
    let Some((head, k)) = name.split_once('.') else { return (WHOLE, "Whole".into(), name) };
    let n = head.trim_start_matches(|c: char| !c.is_ascii_digit());
    match head.trim_end_matches(|c: char| c.is_ascii_digit()) {
        "osc" => (TONE, format!("Tone {n}"), k),
        "over" => (OVER, format!("Overtones {n}"), k),
        "filter" => (FILTER, format!("Filter {n}"), k),
        "gate" => (GATE, "Gate".into(), k),
        _ => (&[], String::new(), name),
    }
}
fn knob_name(name: &str) -> String {
    let (list, head, k) = list_of(name);
    if let Some(x) = list.iter().find(|x| x.0 == k) {
        return format!("{head}: {}", x.1.to_lowercase());
    }
    MOVES.iter().find(|x| x.0 == name).map_or_else(|| name.replace(['_', '.'], " "), |x| x.1.into())
}

/// One knob, by the name an assistant uses for it.
fn knob(ui: &mut Ui, at: Place, c: &mut Core, name: &str) -> Response {
    let (list, _, k) = list_of(name);
    let Some((_, label, fmt)) = list.iter().find(|x| x.0 == k) else { return ui.label(name) };
    let linked = c.motion.links.iter().any(|l| l.to == name);
    let first = Knobs::default().knob(name).map(|x| *x.0).unwrap_or_else(|| {
        name.strip_prefix("gate.").and_then(|k| GateSettings::default().knob(k).map(|x| *x.0)).unwrap_or(0.0)
    });
    let found = match name.strip_prefix("gate.") {
        Some(k) => c.gate.knob(k),
        None => c.knobs.knob(name),
    };
    let Some((v, r)) = found else { return ui.label(name) };
    let full = at.name(name);
    let kn = Knob::new(&mut *v, r.lo..=r.hi, first, label).auto(Owner::Channel(at.ch), &full).links(linked).fmt(*fmt);
    let done = ui.add(if r.log { kn.log() } else { kn });
    if STEPPED.contains(&k) {
        round(done.clone(), v);
    }
    done
}
fn knobs(ui: &mut Ui, at: Place, c: &mut Core, head: &str, names: &[&str]) {
    for n in names {
        knob(ui, at, c, &format!("{head}{n}"));
    }
}

/// The menu of everything a link can turn. An empty name becomes that of the first choice for a new link.
fn pick_knob(ui: &mut Ui, i: usize, to: &mut String, fx: &[(String, String)]) {
    if to.is_empty() {
        *to = "filter1.cutoff".into();
        return;
    }
    let name = fx.iter().find(|x| x.0 == *to).map_or_else(|| knob_name(to), |x| x.1.clone());
    ui.push_id(("to", i), |ui| {
        ui.menu_button(name, |ui| {
            let mut group = |ui: &mut Ui, title: &str, head: &str, list: &[(&str, &str, Fmt)]| {
                ui.menu_button(title, |ui| {
                    ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                        for (k, label, _) in list {
                            let full = format!("{head}{k}");
                            if ui.selectable_label(*to == full, *label).clicked() {
                                *to = full;
                                ui.close();
                            }
                        }
                    });
                });
            };
            group(ui, "Whole sound", "", WHOLE);
            (1..=TONES).for_each(|n| group(ui, &format!("Tone {n}"), &format!("osc{n}."), TONE));
            (1..=OVERS).for_each(|n| group(ui, &format!("Overtones {n}"), &format!("over{n}."), OVER));
            (1..=FILTERS).for_each(|n| group(ui, &format!("Filter {n}"), &format!("filter{n}."), FILTER));
            group(ui, "Gate", "gate.", GATE);
            ui.menu_button("Movement", |ui| {
                for (k, label) in MOVES {
                    if ui.selectable_label(to == k, *label).clicked() {
                        *to = (*k).into();
                        ui.close();
                    }
                }
            });
            if !fx.is_empty() {
                ui.menu_button("Effects", |ui| {
                    ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                        for (k, label) in fx {
                            if ui.selectable_label(to == k, label).clicked() {
                                *to = k.clone();
                                ui.close();
                            }
                        }
                    });
                });
            }
        });
    });
}

/// One character for the whole sound.
pub fn all_character(ui: &mut Ui, c: &mut Core) {
    let now = c.character();
    ComboBox::from_id_salt("character").width(92.0).selected_text(now.map_or("Mixed", Character::label)).show_ui(ui, |ui| {
        for x in Character::ALL {
            if ui.selectable_label(now == Some(*x), x.label()).clicked() {
                c.set_character(*x);
            }
        }
    }).response.on_hover_text("Character: the kind of maths behind the sound. The knobs stay where they are.\nClean is exact, Warm is round like a valve amplifier, Vintage sags and drifts like an old synth, Aggressive is hard and bright");
}

impl App {
    pub fn super_synth(&mut self, ui: &mut Ui) {
        let ch = self.channel;
        let inserts: Vec<String> = self.project.inserts.iter().map(|i| i.name.clone()).collect();
        let Some(Instrument::SuperSynth(s)) = self.project.channels.get_mut(ch).map(|c| &mut c.instrument) else { return };
        let id = Id::unique(("synth look", ch));
        let mut look = ui.data(|d| d.get_temp::<Look>(id)).unwrap_or_default();
        look.layer = look.layer.min(s.stack.len());
        let mut ask = None;
        ui.horizontal_wrapped(|ui| {
            for (t, name, tip) in [
                (Tab::Tones, "Tones", "Six waves that sound together or bend each other"),
                (Tab::Overtones, "Overtones", "Sounds built from single overtones, drawn, measured or read from a picture"),
                (Tab::Filters, "Filters", "Two filters, and the volume of each note"),
                (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, envelopes, macro knobs and the pad"),
                (Tab::Notes, "Notes", "Chords, slides, step patterns, the arpeggiator and the rhythm gate"),
                (Tab::Layers, "Layers", "Up to four of these synths on top of each other"),
                (Tab::Effects, "Effects", "Echo, reverb and more, inside this instrument"),
            ] {
                ui.selectable_value(&mut look.tab, t, name).on_hover_text(tip);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if !s.stack.is_empty() {
                ui.label(RichText::new("Layer").color(DIM));
                for i in 0..=s.stack.len() {
                    ui.selectable_value(&mut look.layer, i, (i + 1).to_string());
                }
                ui.add_space(6.0);
            }
            ui.label(RichText::new("Character").color(DIM));
            let core = if look.layer == 0 { &mut s.core } else { &mut s.stack[look.layer - 1].core };
            all_character(ui, core);
            ui.add_space(6.0);
            if ui.button("Surprise me").on_hover_text("A new sound by chance. What is ticked under Keep stays").clicked() {
                let n = crate::model::new_id() as u32 | 1;
                s.roll(n);
                look.layer = 0;
            }
            ui.menu_button("Keep", |ui| {
                ui.label(RichText::new("Stays when the sound changes").size(11.0).color(DIM));
                for p in Part::ALL {
                    let mut on = s.keep.contains(p);
                    if ui.checkbox(&mut on, p.label()).changed() {
                        if on { s.keep.push(*p) } else { s.keep.retain(|x| x != p) }
                    }
                }
            });
        });
        let head = if look.layer == 0 { String::new() } else { format!("stack{}.", look.layer + 1) };
        let at = Place { ch, head: &head };
        if let Some((to, from)) = take_link(ui.ctx()) {
            let c = if look.layer == 0 { &mut s.core } else { &mut s.stack[look.layer - 1].core };
            let to = to.strip_prefix(&head).unwrap_or(&to).to_string();
            if c.motion.links.len() < MAX_LINKS && linkable(&to) {
                c.motion.links.push(Link { from, by: Source::Always, to, amount: 0.2 });
            }
        }
        ui.push_id(("synth", look.tab as u8, look.layer), |ui| {
            if look.tab == Tab::Layers {
                return layers(ui, ch, s, &mut look.layer);
            }
            let c = if look.layer == 0 { &mut s.core } else { &mut s.stack[look.layer - 1].core };
            match look.tab {
                Tab::Tones => tones(ui, at, c, &mut look.tone),
                Tab::Overtones => ask = overtones(ui, at, c, &mut look),
                Tab::Filters => filters(ui, at, c),
                Tab::Movement => {
                    let mut fx: Vec<(String, String)> = vec![];
                    for (i, s) in c.fx.iter().enumerate() {
                        for (k, v) in s.effect.kind().describe().as_object().into_iter().flatten() {
                            if v.get("from").is_some() {
                                fx.push((format!("fx{}.{k}", s.id), format!("{}: {}", crate::sounds::slot_name(&c.fx, i), k.replace('_', " "))));
                            }
                        }
                    }
                    movement(ui, at, &mut c.motion, "Or right-click a knob to link it", None, |ui, i, to| pick_knob(ui, i, to, &fx));
                }
                Tab::Notes => notes(ui, at, c),
                Tab::Effects => {
                    mixer::chain(ui, &mut c.fx, &mut self.slot, fits);
                    ui.separator();
                    ui.horizontal_wrapped(|ui| match c.fx.iter_mut().find(|s| s.id == self.slot) {
                        Some(s) => {
                            if !s.on {
                                ui.set_opacity(0.5);
                            }
                            let owner = if look.layer == 0 { Owner::Inner(ch, s.id) } else { Owner::Stacked(ch, look.layer + 1, s.id) };
                            ui.push_id(s.id, |ui| mixer::effect(ui, owner, &mut s.effect, &inserts));
                        }
                        None => {
                            ui.label(RichText::new("These effects belong to this synth. Links on the Movement tab can turn their knobs.").color(DIM));
                        }
                    });
                }
                Tab::Layers => {}
            }
        });
        ui.data_mut(|d| d.insert_temp(id, look));
        if let Some(picture) = ask {
            let (layer, over) = (look.layer, look.over);
            self.dialog(ui.ctx(), move |d| {
                let d = if picture { d.add_filter("PNG picture", &["png"]) } else { d.add_filter("Sound files", &files::AUDIO) };
                Some(Job::Frames(ch, layer, over, d.pick_file()?, picture))
            });
        }
    }
    /// Puts what a recording or a picture is made of into a set of overtones.
    pub fn take_frames(&mut self, ch: usize, layer: usize, over: usize, path: &Path, picture: bool) {
        let made = if picture { crate::overtones::from_picture(path) } else { crate::overtones::from_file(path) };
        let to = match self.project.channels.get_mut(ch).map(|c| &mut c.instrument) {
            Some(Instrument::SuperSynth(s)) if layer == 0 => Some(&mut s.core),
            Some(Instrument::SuperSynth(s)) => s.stack.get_mut(layer - 1).map(|l| &mut l.core),
            _ => None,
        };
        match (made, to) {
            (Ok(f), Some(c)) => {
                c.frames[over] = f;
                c.knobs.over[over].run = Run::Once;
                self.say("Its overtones are in. Pick the wave Overtones for a tone to hear them.");
            }
            (Err(e), _) => self.say(e),
            _ => {}
        }
    }
}

fn tones(ui: &mut Ui, at: Place, c: &mut Core, tone: &mut usize) {
    let need = c.knobs.needed();
    let each = ((ui.available_width() + 4.0) / 124.0).clamp(1.0, TONES as f32) as usize;
    let mut one = |ui: &mut Ui, i: usize| {
        let o = c.knobs.osc[i];
        let what = if !o.on { "off" } else if o.level > SILENT { o.wave.label() } else if need[i] { "bends" } else { "silent" };
        let fill = if *tone == i { RAISED } else { BG };
        Frame::new().fill(fill).inner_margin(4.0).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut c.knobs.osc[i].on, "").on_hover_text("Whether this tone runs");
                    if ui.selectable_label(*tone == i, format!("Tone {}", i + 1)).clicked() {
                        *tone = i;
                    }
                });
                let r = ui.scope(|ui| {
                    if !o.on {
                        ui.set_opacity(0.4);
                    }
                    drawing(ui, 60.0, |t| crate::dsp::super_synth::look(c, i, (t * 2.0).fract()));
                });
                if r.response.interact(Sense::click()).clicked() {
                    *tone = i;
                }
                ui.label(RichText::new(what).size(11.0).color(DIM));
            });
        });
    };
    for row in (0..TONES).step_by(each) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            (row..(row + each).min(TONES)).for_each(|i| one(ui, i));
        });
    }
    let i = *tone;
    let head = format!("osc{}.", i + 1);
    ui.add_enabled_ui(c.knobs.osc[i].on, |ui| {
        flow(ui, |ui| {
            section(ui, &format!("Tone {}: wave", i + 1), |ui| {
                ui.vertical(|ui| {
                    choose(ui, "wave", &mut c.knobs.osc[i].wave, ToneWave::ALL, ToneWave::label);
                    ui.checkbox(&mut c.knobs.osc[i].free, "Free").on_hover_text("Start anywhere in the wave, as analog synths do");
                    ui.checkbox(&mut c.knobs.osc[i].still, "Holds still").on_hover_text("Stays on its note while sweeps and bends of the note move the other tones");
                    ui.checkbox(&mut c.knobs.osc[i].invert, "Upside down").on_hover_text("Takes sound away from other tones instead of adding");
                });
                knobs(ui, at, c, &head, &["level", "pan"]);
                if c.knobs.osc[i].wave == ToneWave::Square {
                    knobs(ui, at, c, &head, &["pulse"]);
                }
                knobs(ui, at, c, &head, &["phase", "to", "dry", "velocity"]);
            });
            section(ui, "Pitch", |ui| {
                ui.checkbox(&mut c.knobs.osc[i].fixed, "Fixed").on_hover_text("Every key gives the same pitch");
                if c.knobs.osc[i].fixed {
                    knobs(ui, at, c, &head, &["hz"]);
                } else {
                    knobs(ui, at, c, &head, &["octave", "semi", "fine", "ratio", "shift"]);
                }
            });
            section(ui, "Copies, for a wide sound", |ui| knobs(ui, at, c, &head, &["copies", "spread", "sides", "width"]));
            section(ui, "Its own fade, on top of the whole", |ui| knobs(ui, at, c, &head, &["delay", "attack", "decay", "sustain"]));
            section(ui, "Bends the wave", |ui| knobs(ui, at, c, &head, &["lean", "sync", "fold", "drive", "crush", "hold", "soften"]));
            section(ui, "Bent by other tones (FM)", |ui| {
                knobs(ui, at, c, &head, &["fm1", "fm2", "fm3", "fm4", "fm5", "fm6"]);
            });
            section(ui, "Ring modulation: multiplied with", |ui| {
                choose(ui, "ring", &mut c.knobs.osc[i].ring_with, Tone::ALL, Tone::label);
                knobs(ui, at, c, &head, &["ring"]);
            });
        });
    });
    ui.add_space(4.0);
    flow(ui, |ui| {
        section(ui, "All tones", |ui| {
            character(ui, "tone character", &mut c.knobs.sound.tone_character);
            knobs(ui, at, c, "", &["detune", "bend_all", "drift"]);
        });
        section(ui, "Which tone bends which", |ui| grid(ui, c, tone));
    });
}

/// The whole table of who bends whom, to drag numbers in.
fn grid(ui: &mut Ui, c: &mut Core, tone: &mut usize) {
    Grid::new("fm").num_columns(TONES + 1).spacing(vec2(4.0, 2.0)).show(ui, |ui| {
        ui.label(RichText::new("bent by").size(11.0).color(DIM));
        for j in 1..=TONES {
            ui.label(RichText::new(j.to_string()).size(11.0).color(DIM));
        }
        ui.end_row();
        for i in 0..TONES {
            if ui.selectable_label(*tone == i, format!("Tone {}", i + 1)).clicked() {
                *tone = i;
            }
            for j in 1..=TONES {
                let on = c.knobs.osc[i].on && c.knobs.osc[j - 1].on;
                if let Some((v, r)) = c.knobs.osc[i].knob(&format!("fm{j}")) {
                    let d = DragValue::new(v).range(r.lo..=r.hi).speed(0.02).max_decimals(2);
                    let d = d.custom_formatter(|v, _| if v == 0.0 { "-".into() } else { format!("{v:.2}") });
                    let tip = if i + 1 == j { format!("How much tone {j} bends itself (feedback)") } else { format!("How much tone {j} bends tone {}", i + 1) };
                    ui.add_enabled(on, d).on_hover_text(tip).on_disabled_hover_text("Switch both tones on first");
                }
            }
            ui.end_row();
        }
    });
}

fn overtones(ui: &mut Ui, at: Place, c: &mut Core, look: &mut Look) -> Option<bool> {
    let mut ask = None;
    let used = |c: &Core, n: usize| c.knobs.osc.iter().any(|o| o.on && o.wave == [ToneWave::Over1, ToneWave::Over2][n]);
    ui.horizontal_wrapped(|ui| {
        for i in 0..OVERS {
            ui.selectable_value(&mut look.over, i, format!("Overtones {}", i + 1));
        }
        if !used(c, look.over) {
            ui.label(RichText::new("No tone plays these yet.").color(DIM));
            let wave = [ToneWave::Over1, ToneWave::Over2][look.over];
            let free = c.knobs.osc.iter().position(|o| !o.on).unwrap_or(0);
            if ui.button(format!("Play them with tone {}", free + 1)).clicked() {
                (c.knobs.osc[free].on, c.knobs.osc[free].wave) = (true, wave);
            }
            if ui.button("Only them").on_hover_text("Tone 1 plays them, and the others stop").clicked() {
                c.knobs.osc.iter_mut().for_each(|o| o.on = false);
                (c.knobs.osc[0].on, c.knobs.osc[0].wave) = (true, wave);
            }
        }
    });
    let i = look.over;
    let head = format!("over{}.", i + 1);
    let frames = &mut c.frames[i];
    look.frame = look.frame.min(frames.len() - 1);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.label(RichText::new("Frames").color(DIM)).on_hover_text("The sound moves through these, one after another");
        for n in 0..frames.len() {
            ui.selectable_value(&mut look.frame, n, (n + 1).to_string());
        }
        if ui.add_enabled(frames.len() < MAX_FRAMES, Button::new("+")).on_hover_text("Another frame after this one").clicked() {
            let f = frames[look.frame].clone();
            look.frame += 1;
            frames.insert(look.frame, f);
        }
        if ui.add_enabled(frames.len() > 1, Button::new("-")).on_hover_text("Take this frame out").clicked() {
            frames.remove(look.frame);
            look.frame = look.frame.min(frames.len() - 1);
        }
        ui.menu_button("Ready-made", |ui| {
            ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for (n, about) in NAMED {
                    if ui.button(n.replace('_', " ")).on_hover_text(*about).clicked() {
                        frames[look.frame] = Tones::named(n);
                        ui.close();
                    }
                }
            });
        });
        if ui.button("From a recording...").on_hover_text("Measures the overtones of one recorded note, all the way through").clicked() {
            ask = Some(false);
        }
        if ui.button("From a picture...").on_hover_text("A PNG picture as sound: left to right is time, bottom to top the overtones, bright is loud").clicked() {
            ask = Some(true);
        }
    });
    bars(ui, &mut frames[look.frame]);
    flow(ui, |ui| {
        section(ui, "Moves through its frames", |ui| {
            choose(ui, "run", &mut c.knobs.over[i].run, Run::ALL, Run::label);
            knobs(ui, at, c, &head, &["place", "time"]);
        });
        section(ui, "Which overtones", |ui| knobs(ui, at, c, &head, &["count", "tilt", "odd_even", "comb", "comb_every", "blur"]));
        section(ui, "Where they are", |ui| knobs(ui, at, c, &head, &["stretch", "scatter", "seed"]));
        section(ui, "Character of a voice", |ui| knobs(ui, at, c, &head, &["formant", "voice"]));
        section(ui, "Over time", |ui| {
            knobs(ui, at, c, &head, &["ring_out", "rise", "lag"]);
            ui.checkbox(&mut c.knobs.over[i].scattered, "Soft start").on_hover_text("The overtones start anywhere in their waves instead of together");
        });
        section(ui, "Left, right and swirl", |ui| knobs(ui, at, c, &head, &["sides", "swirl", "swirl_rate", "swirl_size"]));
    });
    ask
}

/// How loud each overtone is, in dB, to draw with the mouse.
fn bars(ui: &mut Ui, f: &mut Tones) {
    const SHOWN: usize = 48;
    let (r, c) = ui.allocate_exact_size(vec2(ui.available_width().min(720.0), 90.0), Sense::click_and_drag());
    let p = ui.painter();
    p.rect_filled(r, 0.0, EDGE);
    let wide = r.width() / SHOWN as f32;
    let top = f.amps.iter().fold(1e-6f32, |m, a| m.max(*a));
    for k in 0..SHOWN {
        let a = f.amps.get(k).copied().unwrap_or(0.0) / top;
        let high = ((20.0 * a.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0) * (r.height() - 6.0);
        let x = r.left() + k as f32 * wide;
        p.rect_filled(Rect::from_min_max(pos2(x + 1.0, r.bottom() - high), pos2(x + wide - 1.0, r.bottom())), 0.0, ACCENT);
        if (k + 1) % 8 == 0 {
            p.vline(x + wide, r.y_range(), Stroke::new(1.0, LINE_BEAT));
        }
    }
    if let Some(q) = c.interact_pointer_pos().filter(|_| c.dragged() || c.clicked()) {
        let spot = |q: Pos2| (((q.x - r.left()) / wide) as usize).min(SHOWN - 1);
        let before = q - c.drag_delta();
        let (a, b) = (spot(before).min(spot(q)), spot(before).max(spot(q)));
        let t = ((r.bottom() - q.y) / (r.height() - 6.0)).clamp(0.0, 1.0);
        let v = if t < 0.03 { 0.0 } else { 10f32.powf((t * 60.0 - 60.0) / 20.0) };
        let mut amps: Vec<f32> = f.amps.iter().map(|x| x / top).collect();
        amps.resize(amps.len().max(b + 1), 0.0);
        amps[a..=b].fill(v);
        if amps.iter().any(|a| *a > 0.0) {
            *f = Tones::drawn(&amps);
        }
    }
    c.on_hover_text("How loud each overtone is: the note itself on the left, then twice its pitch, three times and so on. Drag to draw");
}

fn filters(ui: &mut Ui, at: Place, c: &mut Core) {
    flow(ui, |ui| {
        for i in 0..FILTERS {
            let head = format!("filter{}.", i + 1);
            section(ui, &format!("Filter {}", i + 1), |ui| {
                ui.vertical(|ui| {
                    ui.push_id(i, |ui| {
                        ui.checkbox(&mut c.knobs.filter[i].on, "On");
                        choose(ui, "kind", &mut c.knobs.filter[i].kind, FilterKind::ALL, FilterKind::label);
                    });
                });
                let on = c.knobs.filter[i].on;
                ui.add_enabled_ui(on, |ui| {
                    knobs(ui, at, c, &head, &["cutoff", "resonance", "drive"]);
                    match c.knobs.filter[i].kind {
                        FilterKind::Notches => knobs(ui, at, c, &head, &["gap"]),
                        FilterKind::Vowel => knobs(ui, at, c, &head, &["vowel"]),
                        _ => {}
                    }
                    knobs(ui, at, c, &head, &["key", "velocity", "mix", "level", "pan"]);
                });
            });
            section(ui, &format!("Filter {}: opens and closes with each note", i + 1), |ui| {
                ui.add_enabled_ui(c.knobs.filter[i].on, |ui| knobs(ui, at, c, &head, &["env", "attack", "decay", "sustain", "release"]));
            });
        }
        section(ui, "Both filters", |ui| {
            character(ui, "filter character", &mut c.knobs.sound.filter_character);
            knobs(ui, at, c, "", &["serial", "brightness"]);
        });
        section(ui, "Distortion after them", |ui| {
            character(ui, "drive character", &mut c.knobs.sound.drive_character);
            knobs(ui, at, c, "", &["drive"]);
        });
        section(ui, "Volume of each note", |ui| knobs(ui, at, c, "", &["attack", "decay", "sustain", "release", "velocity", "punch", "level"]));
        section(ui, "Pitch of each note", |ui| knobs(ui, at, c, "", &["tune", "pitch_start", "pitch_time", "vibrato", "vibrato_rate", "vibrato_delay"]));
    });
}

const CHORDS: [(&str, &[i8]); 12] = [
    ("Off", &[]),
    ("Octave", &[0, 12]),
    ("Fifth", &[0, 7]),
    ("Minor", &[0, 3, 7]),
    ("Major", &[0, 4, 7]),
    ("Minor 7", &[0, 3, 7, 10]),
    ("Major 7", &[0, 4, 7, 11]),
    ("Minor 9", &[0, 3, 7, 10, 14]),
    ("Major 9", &[0, 4, 7, 11, 14]),
    ("Sus 2", &[0, 2, 7]),
    ("Sus 4", &[0, 5, 7]),
    ("Seventh", &[0, 4, 7, 10]),
];

fn notes(ui: &mut Ui, at: Place, c: &mut Core) {
    flow(ui, |ui| {
        section(ui, "How keys play", |ui| {
            ui.vertical(|ui| {
                choose(ui, "voicing", &mut c.knobs.sound.voicing, Voicing::ALL, Voicing::label);
                ui.checkbox(&mut c.knobs.sound.glide_always, "Always slide").on_hover_text("Also between notes that do not overlap");
            });
            knobs(ui, at, c, "", &["voices", "glide", "glide_by_distance", "length", "alternate", "accent", "sweep_filter", "sweep_round", "sweep_pitch"]);
        });
        section(ui, "One key plays a chord", |ui| {
            ui.vertical(|ui| {
                let now = CHORDS.iter().find(|x| x.1 == c.chord).map_or("Own", |x| x.0);
                ComboBox::from_id_salt("chord").width(78.0).selected_text(now).show_ui(ui, |ui| {
                    for (n, notes) in CHORDS {
                        if ui.selectable_label(now == n, n).clicked() {
                            c.chord = notes.to_vec();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    for x in &mut c.chord {
                        ui.add(DragValue::new(x).range(-36..=36).speed(0.1));
                    }
                    if ui.add_enabled(c.chord.len() < MAX_CHORD, Button::new("+")).clicked() {
                        c.chord.push(c.chord.last().map_or(0, |x| (x + 12).min(36)));
                    }
                    if !c.chord.is_empty() && ui.button("-").clicked() {
                        c.chord.pop();
                    }
                });
            });
            knobs(ui, at, c, "", &["strum"]);
        });
        section(ui, "Rhythm gate: chops the sound", |ui| {
            ui.vertical(|ui| {
                ui.checkbox(&mut c.gate.on, "On").on_hover_text("Opens and closes the volume in a rhythm, also called a trance gate");
                choose(ui, "gate speed", &mut c.gate.speed, Speed::ALL, Speed::label);
                ui.checkbox(&mut c.gate.free, "Keeps running").on_hover_text("Do not start over with the first note");
            });
            knobs(ui, at, c, "gate.", &["depth", "length", "smooth", "swing", "side", "wait", "fade"]);
        });
        section(ui, "Rhythm of the gate", |ui| gate(ui, &mut c.gate_steps));
    });
    let ready = || crate::super_synths::riffs().iter().map(|r| (r.name.as_str(), r.about.as_str(), &r.what)).collect();
    pattern(ui, at, &mut c.line, &mut c.patterns, ready);
}

/// How open each step of the gate is.
fn gate(ui: &mut Ui, steps: &mut Vec<f32>) {
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let mut n = steps.len();
            ui.label(RichText::new("Steps").color(DIM));
            if ui.add(DragValue::new(&mut n).range(1..=MAX_GATE).speed(0.1)).changed() {
                steps.resize(n.clamp(1, MAX_GATE), 1.0);
            }
            ui.menu_button("Ready-made", |ui| {
                for g in crate::super_synths::gates() {
                    if ui.button(&g.name).on_hover_text(&g.about).clicked() {
                        *steps = g.what.clone();
                        ui.close();
                    }
                }
            });
        });
        for row in 0..steps.len().div_ceil(16) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for s in steps.iter_mut().skip(row * 16).take(16) {
                    let (r, c) = ui.allocate_exact_size(vec2(16.0, 36.0), Sense::click_and_drag());
                    if c.clicked() {
                        *s = if *s > 0.0 { 0.0 } else { 1.0 };
                    } else if let Some(q) = c.interact_pointer_pos().filter(|_| c.dragged()) {
                        *s = (((r.bottom() - q.y) / r.height()) * 20.0).round().clamp(0.0, 20.0) / 20.0;
                    }
                    ui.painter().rect_filled(r, 0.0, EDGE);
                    let high = r.height() * *s;
                    ui.painter().rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - high), r.max), 0.0, ACCENT);
                    c.on_hover_text(format!("{} open. Click to open or close, drag for in between", pct(*s)));
                }
            });
        }
    });
}

fn layers(ui: &mut Ui, ch: usize, s: &mut SuperSynth, layer: &mut usize) {
    let mut gone = None;
    flow(ui, |ui| {
        section(ui, "Layer 1", |ui| {
            ui.label(RichText::new("Always on. Its level is on the Filters tab.").color(DIM));
        });
        for (i, l) in s.stack.iter_mut().enumerate() {
            let head = format!("stack{}.", i + 2);
            section(ui, &format!("Layer {}", i + 2), |ui| {
                ui.vertical(|ui| {
                    ui.checkbox(&mut l.set.on, "On");
                    if ui.button("Open").on_hover_text("Show its tones").clicked() {
                        *layer = i + 1;
                    }
                    if ui.button("Remove").clicked() {
                        gone = Some(i);
                    }
                });
                for (k, label, f) in [
                    ("volume", "Level", level_db as Fmt),
                    ("pan", "Pan", pan),
                    ("shift", "Semitones", semis),
                    ("low", "Lowest key", key),
                    ("high", "Highest key", key),
                    ("soft", "Softest", pct),
                    ("hard", "Hardest", pct),
                ] {
                    let first = LayerSettings::default().knob(k).map_or(0.0, |x| *x.0);
                    let name = format!("{head}{k}_");
                    if let Some((v, r)) = l.set.knob(k) {
                        let done = ui.add(Knob::new(&mut *v, r.lo..=r.hi, first, label).auto(Owner::Channel(ch), &name).fmt(f));
                        if matches!(k, "low" | "high") {
                            round(done, v);
                        }
                    }
                }
            });
        }
    });
    if let Some(i) = gone {
        s.stack.remove(i);
        *layer = 0;
    }
    ui.horizontal(|ui| {
        let room = s.stack.len() < EXTRA;
        if ui.add_enabled(room, Button::new("+ Layer")).on_hover_text("A plain synth on top").clicked() {
            s.stack.push(Layer::default());
            *layer = s.stack.len();
        }
        if ui.add_enabled(room, Button::new("+ Copy of layer 1")).clicked() {
            s.stack.push(Layer { core: s.core.clone(), ..Layer::default() });
        }
        ui.add_enabled_ui(room, |ui| {
            ui.menu_button("+ Ready-made sound", |ui| {
                ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for p in presets::all() {
                        if let Instrument::SuperSynth(x) = &p.instrument
                            && ui.button(&p.name).on_hover_text(&p.about).clicked()
                        {
                            s.stack.push(Layer { core: x.core.clone(), ..Layer::default() });
                            ui.close();
                        }
                    }
                });
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sounds::Numbered;

    #[test]
    fn every_knob_is_on_the_screen_with_a_name() {
        for (list, names) in [
            (TONE, ToneSettings::NAMES),
            (OVER, OverSettings::NAMES),
            (FILTER, FilterSettings::NAMES),
            (WHOLE, SynthSound::NAMES),
            (GATE, GateSettings::NAMES),
        ] {
            let mut a: Vec<_> = list.iter().map(|x| x.0).collect();
            let mut b = names.to_vec();
            (a.sort_unstable(), b.sort_unstable());
            assert_eq!(a, b);
        }
        // And each is drawn somewhere: its name stands in this file twice, in the list and on a tab.
        let me = include_str!("super_synth.rs");
        for (k, ..) in TONE.iter().chain(OVER).chain(FILTER).chain(WHOLE).chain(GATE) {
            assert!(me.matches(&format!("\"{k}\"")).count() >= 2, "{k}");
        }
    }
}
