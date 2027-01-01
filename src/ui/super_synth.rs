//! The Synth instrument on the screen, one tab at a time and one layer at a time.

use super::face::{self, Form, beside, cards, cards_in, cells, check, named, note, title, title_on};
use super::shared::{round, *};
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
    Main,
    Tones,
    Overtones,
    Filters,
    Movement,
    Notes,
    Layers,
    Effects,
}
/// What is on show: the tab, the layer, and the tone, overtones, frame and filter picked there.
#[derive(Clone, Copy, Default)]
struct Look {
    tab: Tab,
    layer: usize,
    tone: usize,
    over: usize,
    frame: usize,
    filter: usize,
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
fn knobs(ui: &mut Ui, form: Form, at: Place, c: &mut Core, head: &str, names: &[&str]) {
    ui.push_id(ui.next_auto_id(), |ui| cells(ui, form, names.len(), |ui, i| {
        knob(ui, at, c, &format!("{head}{}", names[i]));
    }));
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

impl App {
    pub fn super_synth(&mut self, ui: &mut Ui) {
        let ch = self.channel;
        let inserts: Vec<String> = self.project.inserts.iter().map(|i| i.name.clone()).collect();
        if !matches!(self.project.channels.get(ch).map(|c| &c.instrument), Some(Instrument::SuperSynth(_))) {
            return;
        }
        let name = self.project.channels[ch].name.clone();
        let (all, now) = self.ready_sounds();
        let about = now.map_or("", |i| &*all[i].about);
        let Instrument::SuperSynth(s) = &mut self.project.channels[ch].instrument else { return };
        let id = Id::unique(("synth look", ch));
        let mut look = ui.data(|d| d.get_temp::<Look>(id)).unwrap_or_default();
        let mut ask = None;
        face::dress(ui, face::SYNTH);
        let to = face::head(ui, face::SYNTH, Some(&name), id, s, &large::picks(&all), now, |_, _| {});
        look.layer = look.layer.min(s.stack.len());
        face::tabs(ui, &mut look.tab, &[
            (Tab::Main, "Main", "How it sounds right now, and the knobs that matter most"),
            (Tab::Tones, "Tones", "Six waves that sound together or bend each other"),
            (Tab::Overtones, "Overtones", "Sounds built from single overtones, drawn, measured or read from a picture"),
            (Tab::Filters, "Filters", "Two filters, and how they open with each note"),
            (Tab::Notes, "Notes", "Chords, slides, step patterns, the arpeggiator and the rhythm gate"),
            (Tab::Layers, "Layers", "Up to four of these synths on top of each other"),
            (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, envelopes, macro knobs and the pad"),
            (Tab::Effects, "Effects", "Echo, reverb and more, inside this instrument"),
        ], |ui| {
            let c = core_of(s, look.layer);
            if let Some(x) = face::characters(ui, c.character(), "Character") {
                c.set_character(x);
            }
        });
        if !s.stack.is_empty() && look.tab != Tab::Layers {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Layer on show").color(DIM));
                let mut n = look.layer;
                super::moves::numbers(ui, &mut n, s.stack.len() + 1, |i| i == 0 || s.stack[i - 1].set.on);
                look.layer = n;
            });
        }
        let head = if look.layer == 0 { String::new() } else { format!("stack{}.", look.layer + 1) };
        let at = Place { ch, head: &head };
        if let Some((to, from)) = take_link(ui.ctx()) {
            let c = core_of(s, look.layer);
            let to = to.strip_prefix(&head).unwrap_or(&to).to_string();
            if c.motion.links.len() < MAX_LINKS && linkable(&to) {
                c.motion.links.push(Link { from, by: Source::Always, to, amount: 0.2 });
            }
        }
        face::page(ui, ("synth", look.tab as u8, look.layer), false, |ui| {
            if look.tab == Tab::Layers {
                return layers(ui, ch, s, &mut look.layer);
            }
            if look.tab == Tab::Main {
                return main(ui, at, s, &mut look, about);
            }
            let c = core_of(s, look.layer);
            match look.tab {
                Tab::Tones => tones(ui, at, c, &mut look.tone),
                Tab::Overtones => ask = overtones(ui, at, c, &mut look),
                Tab::Filters => filters(ui, at, c, &mut look.filter),
                Tab::Movement => {
                    let mut fx: Vec<(String, String)> = vec![];
                    for (i, s) in c.fx.iter().enumerate() {
                        for (k, v) in s.effect.kind().describe().as_object().into_iter().flatten() {
                            if v.get("from").is_some() {
                                fx.push((format!("fx{}.{k}", s.id), format!("{}: {}", crate::sounds::slot_name(&c.fx, i), k.replace('_', " "))));
                            }
                        }
                    }
                    movement(ui, at, &mut c.motion, "Or right-click any knob and choose what turns it", None, |ui, i, to| pick_knob(ui, i, to, &fx));
                }
                Tab::Notes => notes(ui, at, c),
                _ => {
                    let layer = look.layer;
                    let owner = |s| if layer == 0 { Owner::Inner(ch, s) } else { Owner::Stacked(ch, layer + 1, s) };
                    cards(ui, &[1.0], |ui, _| {
                        title(ui, "Before the effects: distortion of each note, and the volume");
                        let both = std::cell::RefCell::new(&mut *c);
                        beside(ui, 150.0, |ui| {
                            named(ui, "Character of the distortion", |ui| character(ui, "drive character", &mut both.borrow_mut().knobs.sound.drive_character));
                        }, |ui| knobs(ui, Form::Field, at, &mut both.borrow_mut(), "", &["drive", "level"]));
                    });
                    effects(ui, &mut c.fx, &mut self.slot, fits, "These effects belong to this synth. Links on the Movement tab can turn their knobs.", owner, &inserts, |_| {});
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(id, look));
        if let Some(i) = to {
            self.use_sound(all[i]);
        }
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

fn core_of(s: &mut SuperSynth, layer: usize) -> &mut Core {
    if layer == 0 { &mut s.core } else { &mut s.stack[layer - 1].core }
}

/// The six tones as columns, filled as high as they are loud.
fn columns(ui: &mut Ui, all: Rect, c: &mut Core, tone: &mut usize, show: bool) {
    let need = c.knobs.needed();
    let ink = face::color(ui);
    let wide = (all.width() - 6.0 * (TONES - 1) as f32) / TONES as f32;
    for i in 0..TONES {
        let r = Rect::from_min_size(all.min + vec2(i as f32 * (wide + 6.0), 0.0), vec2(wide, all.height()));
        let id = ui.scope_id().with(("tone", i));
        let a = ui.interact(r, id, Sense::click_and_drag());
        let o = &mut c.knobs.osc[i];
        if a.clicked() || a.drag_started() {
            *tone = i;
        }
        if a.dragged() && o.on {
            o.level = (o.level - a.drag_delta().y * 72.0 / r.height()).clamp(SILENT, 6.0);
        }
        if a.double_clicked() {
            o.level = 0.0;
        }
        let o = c.knobs.osc[i];
        let high = if o.on { ((o.level + 60.0) / 66.0).clamp(0.0, 1.0) } else { 0.0 };
        let (now, full) = (show && *tone == i, high > 0.02);
        let p = ui.painter_at(r);
        p.rect_filled(r, ROUND, if a.hovered() { BAR_FILL } else { PANEL });
        let top = r.bottom() - r.height() * high;
        p.rect_filled(Rect::from_min_max(pos2(r.left(), top), r.max), 0.0, if now { ACCENT } else { ink });
        let area = r.shrink2(vec2(8.0, 0.0));
        let (mid, tall) = (r.center().y, (r.height() * 0.16).min(52.0));
        let n = (area.width() * 1.5) as usize;
        let line: Vec<Pos2> = (0..=n).map(|k| {
            let t = k as f32 / n as f32;
            pos2(area.left() + t * area.width(), mid - crate::dsp::super_synth::look(c, i, (t * 2.0).fract()).clamp(-1.2, 1.2) * tall)
        }).collect();
        // The part of the line in the filled area is dark, the rest has the color.
        let pen = |c: Color32| Stroke::new(2.0, c);
        let above = Rect::from_min_max(r.min, pos2(r.right(), top));
        p.with_clip_rect(above.intersect(p.clip_rect())).add(epaint::Shape::line(line.clone(), pen(if !o.on { LINE_BAR } else if now { ACCENT } else { ink })));
        p.with_clip_rect(Rect::from_min_max(above.left_bottom(), r.max).intersect(p.clip_rect())).add(epaint::Shape::line(line, pen(INK)));
        let words = |y: f32| if full && r.bottom() - y - 4.0 > top { INK } else if now { ACCENT } else { DIM };
        let what = if !o.on { "off".into() } else if o.level > SILENT { dbs(o.level) } else if need[i] { "bends others".into() } else { "silent".into() };
        p.text(r.left_bottom() + vec2(10.0, -24.0), Align2::LEFT_BOTTOM, format!("{} {}", i + 1, o.wave.label()), bold(13.0), words(24.0));
        p.text(r.left_bottom() + vec2(10.0, -8.0), Align2::LEFT_BOTTOM, what, FontId::proportional(13.0), words(8.0));
        if now && !full {
            p.rect_stroke(r, ROUND, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
        }
        face::trim(&p, r);
        let b = Rect::from_min_size(pos2(r.right() - 42.0, r.top() + 8.0), vec2(34.0, 20.0));
        face::switch(ui, b, id.with("on"), &mut c.knobs.osc[i].on, "Whether this tone runs");
        a.on_hover_text("Drag up or down for its volume. A click picks it for the Tones tab");
    }
}

/// The overtones of a note before and after the filters, with the filters as a line, and its wave below if there is room.
fn result(ui: &mut Ui, r: Rect, c: &mut Core, filter: usize, strip: bool) {
    let fill = face::color(ui);
    let (top, low) = if strip { r.split_top_bottom_at_y(r.bottom() - 88.0) } else { (r, Rect::NOTHING) };
    let (a, p) = face::plate(ui, top, "result", fill);
    if a.dragged() {
        let d = a.drag_delta();
        let f = &mut c.knobs.filter[filter];
        f.on = true;
        f.resonance = (f.resonance - d.y / top.height()).clamp(0.0, 1.0);
        let name = format!("filter{}.cutoff", filter + 1);
        if let Some((v, r)) = c.knobs.knob(&name) {
            *v = (*v * 400f32.powf(d.x / top.width())).clamp(r.lo, r.hi);
        }
    }
    let mut key = c.clone();
    (key.fx, key.patterns, key.chord) = (vec![], vec![], vec![]);
    let seen = face::kept(ui, a.id.with("seen"), &key, || crate::dsp::super_synth::sketch(c));
    let y = |v: f32| top.bottom() - ((v + 60.0) / 75.0).clamp(0.0, 0.97) * top.height();
    let x = |i: f32| top.left() + top.width() * i / crate::dsp::super_synth::SEEN as f32;
    for (all, ink) in [(&seen.before, INK.gamma_multiply(0.22)), (&seen.after, INK)] {
        let line: Vec<Pos2> = all.iter().enumerate().map(|(i, v)| pos2(x(i as f32 + 0.5), y(*v))).collect();
        face::fill_to(&p, &line, |_| top.bottom(), ink);
    }
    let k = &c.knobs;
    let on: Vec<_> = k.filter.iter().filter(|f| f.on).collect();
    let line = (0..=240).map(|i| {
        let t = i as f32 / 240.0;
        let hz = crate::dsp::super_synth::seen_hz(t);
        let each: Vec<f32> = on.iter().map(|f| crate::dsp::super_synth::passes(f, k.sound.brightness, seen.at, hz)).collect();
        let g = match each[..] {
            [] => 1.0,
            [a] => a,
            [a, b, ..] => (a + b) / 2.0 * (1.0 - k.sound.serial) + a * b * k.sound.serial,
        };
        pos2(top.left() + t * top.width(), y(-14.0 + 20.0 * g.max(1e-5).log10()))
    });
    p.add(epaint::Shape::line(line.collect(), Stroke::new(3.5, TEXT)));
    note(&p, top.min + vec2(14.0, 8.0), Align2::LEFT_TOP, "Overtones before, pale, and after the filters, dark");
    face::trim(&p, top);
    a.on_hover_text(format!("One real note, without the effects. Low on the left, high on the right. Drag for the cutoff and the resonance of filter {}", filter + 1));
    if strip {
        let low = low.with_min_y(low.top() + 6.0);
        let p = ui.painter_at(low);
        p.rect_filled(low, ROUND, EDGE);
        let most = seen.wave.iter().fold(0.02f32, |m, v| m.max(v.abs()));
        let n = seen.wave.len().max(2) - 1;
        let line = seen.wave.iter().enumerate().map(|(i, v)| pos2(low.left() + low.width() * i as f32 / n as f32, low.center().y - v / most * (low.height() / 2.0 - 8.0)));
        p.add(epaint::Shape::line(line.collect(), Stroke::new(2.0, fill)));
        ui.interact(low, a_id(ui, "wave"), Sense::hover()).on_hover_text("The wave that comes out, four turns of a low A");
    }
}
fn a_id(ui: &Ui, name: &str) -> Id {
    ui.scope_id().with(name)
}

fn main(ui: &mut Ui, at: Place, s: &mut SuperSynth, look: &mut Look, about: &str) {
    let high = face::tall(ui, 250.0);
    let wide = ui.available_width();
    let r = face::places(ui, high, &[wide * 0.55, 0.0]);
    face::picture_ends(ui, r[0].bottom());
    let c = core_of(s, look.layer);
    columns(ui, r[0], c, &mut look.tone, false);
    result(ui, r[1], c, 0, true);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.menu_button("Keep", |ui| {
                ui.label(RichText::new("Stays when the sound changes").size(12.0).color(DIM));
                for p in Part::ALL {
                    let mut on = s.keep.contains(p);
                    if check(ui, &mut on, p.label()).changed() {
                        if on { s.keep.push(*p) } else { s.keep.retain(|x| x != p) }
                    }
                }
            });
            if ui.button("Surprise me").on_hover_text("A new sound by chance. What is ticked under Keep stays").clicked() {
                let n = crate::model::new_id() as u32 | 1;
                s.roll(n);
                look.layer = 0;
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(RichText::new(about).color(DIM)).truncate()));
        });
    });
    look.layer = look.layer.min(s.stack.len());
    let c = core_of(s, look.layer);
    let fade = Form::Fader(84.0);
    cards(ui, &[5.0, 4.0, 4.0, 2.2], |ui, i| match i {
        0 => {
            title(ui, "Filter");
            knobs(ui, fade, at, c, "", &["brightness", "filter1.cutoff", "filter1.resonance", "filter1.env", "filter1.decay"]);
        }
        1 => {
            title(ui, "Volume of a note");
            knobs(ui, fade, at, c, "", &["attack", "decay", "sustain", "release"]);
        }
        2 => {
            title(ui, "Thick and wide");
            knobs(ui, fade, at, c, "", &["detune", "glide", "vibrato", "drift"]);
        }
        _ => {
            title(ui, "Out");
            knobs(ui, fade, at, c, "", &["drive", "level"]);
        }
    });
    cards(ui, &[1.0], |ui, _| {
        title(ui, "Macros: one that turns several");
        cells(ui, Form::Field, crate::motion::MACROS, |ui, i| macro_of(ui, at, &mut c.motion, i, false));
    });
}

fn tones(ui: &mut Ui, at: Place, c: &mut Core, tone: &mut usize) {
    let high = face::tall(ui, 150.0);
    let r = face::places(ui, high, &[0.0]);
    face::picture_ends(ui, r[0].bottom());
    columns(ui, r[0], c, tone, true);
    let i = *tone;
    let head = format!("osc{}.", i + 1);
    let square = c.knobs.osc[i].wave == ToneWave::Square;
    let fixed = c.knobs.osc[i].fixed;
    cards(ui, &[1.0], |ui, _| {
        title_on(ui, &mut c.knobs.osc[i].on, &format!("Tone {}", i + 1));
        let both = std::cell::RefCell::new(&mut *c);
        beside(ui, 132.0, |ui| {
            named(ui, "Wave", |ui| choose(ui, "wave", &mut both.borrow_mut().knobs.osc[i].wave, ToneWave::ALL, ToneWave::label));
        }, |ui| {
            let mut list = vec!["level", "pan"];
            if fixed { list.push("hz") } else { list.extend(["octave", "semi", "fine", "ratio", "shift"]) }
            if square {
                list.push("pulse");
            }
            list.push("phase");
            knobs(ui, Form::Field, at, &mut both.borrow_mut(), &head, &list);
        });
        let o = &mut c.knobs.osc[i];
        face::line(ui, |ui| {
            check(ui, &mut o.free, "Starts anywhere").on_hover_text("Start anywhere in the wave, as analog synths do");
            check(ui, &mut o.still, "Holds still").on_hover_text("Stays on its note while sweeps and bends of the note move the other tones");
            check(ui, &mut o.invert, "Upside down").on_hover_text("Takes sound away from other tones instead of adding");
            check(ui, &mut o.fixed, "Same pitch on every key");
        });
    });
    cards(ui, &[1.1, 1.7, 1.2], |ui, n| match n {
        0 => {
            title(ui, "Copies, for a wide sound");
            knobs(ui, Form::Field, at, c, &head, &["copies", "spread", "sides", "width"]);
        }
        1 => {
            title(ui, "Bends the wave");
            knobs(ui, Form::Field, at, c, &head, &["lean", "sync", "fold", "drive", "crush", "hold", "soften"]);
        }
        _ => {
            title(ui, "Its own fade, on top of the whole");
            knobs(ui, Form::Field, at, c, &head, &["delay", "attack", "decay", "sustain", "velocity"]);
        }
    });
    cards(ui, &[1.35, 0.75, 0.75, 1.15], |ui, n| match n {
        0 => {
            title(ui, "Which tone bends which (FM)");
            grid(ui, c, tone);
            ui.label(RichText::new(format!("What bends tone {}", i + 1)).size(12.0).color(DIM));
            knobs(ui, Form::Field, at, c, &head, &["fm1", "fm2", "fm3", "fm4", "fm5", "fm6"]);
        }
        1 => {
            title(ui, "Ring modulation");
            named(ui, "Multiplied with", |ui| choose(ui, "ring", &mut c.knobs.osc[i].ring_with, Tone::ALL, Tone::label));
            knobs(ui, Form::Field, at, c, &head, &["ring"]);
        }
        2 => {
            title(ui, "Where it goes");
            knobs(ui, Form::Field, at, c, &head, &["to", "dry"]);
        }
        _ => {
            title(ui, "All tones");
            named(ui, "Character", |ui| character(ui, "tone character", &mut c.knobs.sound.tone_character));
            knobs(ui, Form::Field, at, c, "", &["detune", "bend_all", "drift"]);
        }
    });
}

/// The whole table of who bends whom, to drag numbers in.
fn grid(ui: &mut Ui, c: &mut Core, tone: &mut usize) {
    ui.spacing_mut().interact_size.y = 20.0;
    ui.spacing_mut().button_padding.y = 1.0;
    Grid::new("fm").num_columns(TONES + 1).spacing(vec2(4.0, 2.0)).show(ui, |ui| {
        ui.label(RichText::new("Bent by").size(12.0).color(DIM));
        for j in 1..=TONES {
            ui.label(RichText::new(format!("Tone {j}")).size(12.0).color(DIM));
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
    let i = look.over;
    look.frame = look.frame.min(c.frames[i].len() - 1);
    bars(ui, &mut c.frames[i][look.frame]);
    cards(ui, &[1.0], |ui, _| {
        ui.horizontal_wrapped(|ui| {
            title(ui, "Set of overtones");
            let both = [used(c, 0), used(c, 1)];
            super::moves::numbers(ui, &mut look.over, OVERS, |n| both[n]);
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
        let frames = &mut c.frames[i];
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Frame").color(DIM)).on_hover_text("The sound moves through these, one after another");
            super::moves::numbers(ui, &mut look.frame, frames.len(), |_| true);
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
    });
    let head = format!("over{}.", i + 1);
    cards(ui, &[1.0, 1.5], |ui, n| if n == 0 {
        title(ui, "Moves through its frames");
        let both = std::cell::RefCell::new(&mut *c);
        beside(ui, 132.0, |ui| {
            named(ui, "How", |ui| choose(ui, "run", &mut both.borrow_mut().knobs.over[i].run, Run::ALL, Run::label));
        }, |ui| knobs(ui, Form::Field, at, &mut both.borrow_mut(), &head, &["place", "time"]));
    } else {
        title(ui, "Which overtones");
        knobs(ui, Form::Field, at, c, &head, &["count", "tilt", "odd_even", "comb", "comb_every", "blur"]);
    });
    cards(ui, &[1.0, 1.0, 1.0], |ui, n| match n {
        0 => {
            title(ui, "Where they are, and the character of a voice");
            knobs(ui, Form::Field, at, c, &head, &["stretch", "scatter", "seed", "formant", "voice"]);
        }
        1 => {
            title(ui, "Over time");
            knobs(ui, Form::Field, at, c, &head, &["ring_out", "rise", "lag"]);
            check(ui, &mut c.knobs.over[i].scattered, "Soft start").on_hover_text("The overtones start anywhere in their waves instead of together");
        }
        _ => {
            title(ui, "Left, right and swirl");
            knobs(ui, Form::Field, at, c, &head, &["sides", "swirl", "swirl_rate", "swirl_size"]);
        }
    });
    ask
}

/// How loud each overtone is, in dB, to draw with the mouse.
fn bars(ui: &mut Ui, f: &mut Tones) {
    const SHOWN: usize = 64;
    let (wide, high, fill) = (ui.available_width(), face::tall(ui, 170.0), face::color(ui));
    let (r, c, p) = face::stage(ui, wide, high, fill);
    face::picture_ends(ui, r.bottom());
    let wide = r.width() / SHOWN as f32;
    let room = r.height() - 34.0;
    let top = f.amps.iter().fold(1e-6f32, |m, a| m.max(*a));
    for k in 0..SHOWN {
        let a = f.amps.get(k).copied().unwrap_or(0.0) / top;
        let high = ((20.0 * a.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0) * room;
        let x = r.left() + k as f32 * wide;
        if (k + 1) % 8 == 0 {
            p.vline(x + wide, r.y_range(), Stroke::new(1.0, INK.gamma_multiply(0.18)));
        }
        p.rect_filled(Rect::from_min_max(pos2(x + 2.0, r.bottom() - high), pos2(x + wide - 2.0, r.bottom())), 0.0, INK);
    }
    note(&p, r.min + vec2(14.0, 8.0), Align2::LEFT_TOP, "The first 64 overtones of this frame. Drag to draw");
    face::trim(&p, r);
    if let Some(q) = c.interact_pointer_pos().filter(|_| c.dragged() || c.clicked()) {
        let spot = |q: Pos2| (((q.x - r.left()) / wide) as usize).min(SHOWN - 1);
        let before = q - c.drag_delta();
        let (a, b) = (spot(before).min(spot(q)), spot(before).max(spot(q)));
        let t = ((r.bottom() - q.y) / room).clamp(0.0, 1.0);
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

fn filters(ui: &mut Ui, at: Place, c: &mut Core, now: &mut usize) {
    let high = face::tall(ui, 170.0);
    let r = face::places(ui, high, &[0.0]);
    face::picture_ends(ui, r[0].bottom());
    result(ui, r[0], c, *now, false);
    let on: Vec<bool> = c.knobs.filter.iter().map(|f| f.on).collect();
    cards(ui, &[1.0, 1.0], |ui, i| {
        let head = format!("filter{}.", i + 1);
        ui.horizontal(|ui| {
            title_on(ui, &mut c.knobs.filter[i].on, &format!("Filter {}", i + 1));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if *now == i {
                    ui.label(RichText::new("The picture turns this one").size(12.0).color(DIM));
                } else if ui.small_button("Turn it in the picture").clicked() {
                    *now = i;
                }
            });
        });
        if !on[i] {
            ui.set_opacity(0.45);
        }
        ui.push_id(i, |ui| {
            let kind = c.knobs.filter[i].kind;
            let both = std::cell::RefCell::new(&mut *c);
            beside(ui, 150.0, |ui| {
                named(ui, "Kind", |ui| choose(ui, "kind", &mut both.borrow_mut().knobs.filter[i].kind, FilterKind::ALL, FilterKind::label));
            }, |ui| {
                let mut list = vec!["cutoff", "resonance", "drive"];
                match kind {
                    FilterKind::Notches => list.push("gap"),
                    FilterKind::Vowel => list.push("vowel"),
                    _ => {}
                }
                knobs(ui, Form::Field, at, &mut both.borrow_mut(), &head, &list);
            });
            knobs(ui, Form::Field, at, c, &head, &["key", "velocity", "mix", "level", "pan"]);
            ui.label(RichText::new("Opens and closes with each note").size(12.0).color(DIM));
            knobs(ui, Form::Fader(80.0), at, c, &head, &["env", "attack", "decay", "sustain", "release"]);
        });
    });
    cards(ui, &[1.0, 1.0], |ui, i| if i == 0 {
        title(ui, "Both filters");
        let both = std::cell::RefCell::new(&mut *c);
        beside(ui, 132.0, |ui| {
            named(ui, "Character", |ui| character(ui, "filter character", &mut both.borrow_mut().knobs.sound.filter_character));
        }, |ui| knobs(ui, Form::Field, at, &mut both.borrow_mut(), "", &["serial", "brightness"]));
    } else {
        title(ui, "Sweeps of the notes and of the pattern's steps");
        knobs(ui, Form::Field, at, c, "", &["sweep_filter", "sweep_pitch", "sweep_round"]);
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
    cards(ui, &[1.35, 1.0, 1.35], |ui, i| match i {
        0 => {
            title(ui, "How keys play");
            face::line(ui, |ui| {
                named(ui, "Notes together", |ui| choose(ui, "voicing", &mut c.knobs.sound.voicing, Voicing::ALL, Voicing::label));
                check(ui, &mut c.knobs.sound.glide_always, "Always slide").on_hover_text("Also between notes that do not overlap");
            });
            knobs(ui, Form::Field, at, c, "", &["voices", "glide", "glide_by_distance", "length", "velocity", "accent", "punch", "alternate"]);
        }
        1 => {
            title(ui, "One key plays a chord");
            let now = CHORDS.iter().find(|x| x.1 == c.chord).map_or("Own", |x| x.0);
            ui.horizontal_wrapped(|ui| {
                ComboBox::from_id_salt("chord").width(100.0).selected_text(now).show_ui(ui, |ui| {
                    for (n, notes) in CHORDS {
                        if ui.selectable_label(now == n, n).clicked() {
                            c.chord = notes.to_vec();
                        }
                    }
                });
                if ui.add_enabled(c.chord.len() < MAX_CHORD, Button::new("+")).on_hover_text("One more note").clicked() {
                    c.chord.push(c.chord.last().map_or(0, |x| (x + 12).min(36)));
                }
                if !c.chord.is_empty() && ui.button("-").on_hover_text("One note less").clicked() {
                    c.chord.pop();
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for x in &mut c.chord {
                    ui.add(DragValue::new(x).range(-36..=36).speed(0.1)).on_hover_text("Semitones from the key");
                }
            });
            knobs(ui, Form::Field, at, c, "", &["strum"]);
        }
        _ => {
            title(ui, "Pitch of each note");
            knobs(ui, Form::Field, at, c, "", &["tune", "pitch_start", "pitch_time", "vibrato", "vibrato_rate", "vibrato_delay"]);
        }
    });
    cards(ui, &[1.0], |ui, _| {
        title_on(ui, &mut c.gate.on, "Rhythm gate: chops held notes in a rhythm").on_hover_text("Opens and closes the volume in a rhythm, also called a trance gate");
        face::line(ui, |ui| {
            named(ui, "Each step lasts", |ui| choose(ui, "gate speed", &mut c.gate.speed, Speed::ALL, Speed::label));
            check(ui, &mut c.gate.free, "Keeps running").on_hover_text("Do not start over with the first note");
            gate_head(ui, &mut c.gate_steps);
        });
        gate(ui, &mut c.gate_steps);
        knobs(ui, Form::Field, at, c, "gate.", &["depth", "length", "smooth", "swing", "side", "wait", "fade"]);
    });
    let ready = || crate::super_synths::riffs().iter().map(|r| (r.name.as_str(), r.about.as_str(), &r.what)).collect();
    pattern(ui, at, &mut c.line, &mut c.patterns, ready);
}

fn gate_head(ui: &mut Ui, steps: &mut Vec<f32>) {
    let mut n = steps.len();
    named(ui, "Steps", |ui| if ui.add(DragValue::new(&mut n).range(1..=MAX_GATE).speed(0.1)).changed() {
        steps.resize(n.clamp(1, MAX_GATE), 1.0);
    });
    ui.menu_button("Ready-made", |ui| {
        for g in crate::super_synths::gates() {
            if ui.button(&g.name).on_hover_text(&g.about).clicked() {
                *steps = g.what.clone();
                ui.close();
            }
        }
    });
}
/// How open each step of the gate is.
fn gate(ui: &mut Ui, steps: &mut [f32]) {
    let ink = face::color(ui);
    let per = 16.max(steps.len().div_ceil(2)).min(32);
    for (r, (i, s)) in face::slots(ui, steps.len(), per, 40.0, 4.0).into_iter().zip(steps.iter_mut().enumerate()) {
        let c = ui.interact(r, ui.scope_id().with(("gate", i)), Sense::click_and_drag());
        if c.clicked() {
            *s = if *s > 0.0 { 0.0 } else { 1.0 };
        } else if let Some(q) = c.interact_pointer_pos().filter(|_| c.dragged()) {
            *s = (((r.bottom() - q.y) / r.height()) * 20.0).round().clamp(0.0, 20.0) / 20.0;
        }
        let p = ui.painter_at(r);
        p.rect_filled(r, 0.0, if i % 4 == 0 { RAISED } else { EDGE });
        p.rect_filled(r.with_min_y(r.bottom() - r.height() * *s), 0.0, ink);
        corners(&p, r, PANEL);
        c.on_hover_text(format!("{} open. Click to open or close, drag for in between", pct(*s)));
    }
}

/// Which keys play which layer.
fn keys(ui: &mut Ui, s: &SuperSynth) {
    let (wide, high, fill) = (ui.available_width(), face::tall(ui, 150.0), face::color(ui));
    let (r, c, p) = face::stage(ui, wide, high, fill);
    face::picture_ends(ui, r.bottom());
    let area = Rect::from_min_max(r.min + vec2(0.0, 34.0), r.max);
    let one = r.width() / 128.0;
    for k in (0..128).filter(|k| [1, 3, 6, 8, 10].contains(&(k % 12))) {
        p.rect_filled(Rect::from_x_y_ranges(r.left() + k as f32 * one..=r.left() + (k + 1) as f32 * one, area.y_range()), 0.0, INK.gamma_multiply(0.1));
    }
    let tall = (area.height() / (EXTRA + 1) as f32).min(54.0);
    let bar = |n: usize, low: f32, high: f32, on: bool, words: String| {
        let y = area.top() + n as f32 * tall;
        let b = Rect::from_min_max(pos2(r.left() + low * one + 2.0, y + 3.0), pos2(r.left() + (high + 1.0) * one - 2.0, y + tall - 3.0));
        p.rect_filled(b, 5.0, if on { INK } else { INK.gamma_multiply(0.35) });
        p.with_clip_rect(b).text(b.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, words, bold(13.0), fill);
    };
    bar(0, 0.0, 127.0, true, "Layer 1: every key".into());
    for (i, l) in s.stack.iter().enumerate() {
        let (a, b) = (l.set.low.round(), l.set.high.round());
        bar(i + 1, a.min(b), b.max(a), l.set.on, format!("Layer {}: {} to {}", i + 2, key(a), key(b)));
    }
    note(&p, r.min + vec2(14.0, 8.0), Align2::LEFT_TOP, "Which keys play which layer, low on the left");
    c.on_hover_text("Each bar is a layer. The darker stripes are the black keys");
}

fn layers(ui: &mut Ui, ch: usize, s: &mut SuperSynth, layer: &mut usize) {
    let mut gone = None;
    keys(ui, s);
    let n = s.stack.len();
    cards_in(ui, &vec![1.0; n + 1], 120.0, |_| PANEL, |ui, i| {
        title(ui, &format!("Layer {}", i + 1));
        if i == 0 {
            ui.add(Label::new(RichText::new("Always on. Its volume is on the Main tab.").color(DIM)).wrap());
            return;
        }
        let (i, l) = (i - 1, &mut s.stack[i - 1]);
        let head = format!("stack{}.", i + 2);
        ui.horizontal_wrapped(|ui| {
            check(ui, &mut l.set.on, "On");
            if ui.button("Open").on_hover_text("Shows it on the other tabs").clicked() {
                *layer = i + 1;
            }
            if ui.button("Remove").clicked() {
                gone = Some(i);
            }
        });
        let mut row = |ui: &mut Ui, form: Form, list: &[(&str, &str, Fmt)]| cells(ui, form, list.len(), |ui, n| {
            let (k, label, f) = list[n];
            let first = LayerSettings::default().knob(k).map_or(0.0, |x| *x.0);
            let name = format!("{head}{k}_");
            let Some((v, r)) = l.set.knob(k) else { return };
            let done = ui.add(Knob::new(&mut *v, r.lo..=r.hi, first, label).auto(Owner::Channel(ch), &name).fmt(f));
            if matches!(k, "low" | "high") {
                round(done, v);
            }
        });
        row(ui, Form::Fader(130.0), &[("volume", "Level", level_db), ("pan", "Pan", pan), ("shift", "Semitones", semis)]);
        row(ui, Form::Field, &[("low", "Lowest key", key), ("high", "Highest key", key), ("soft", "Softest", pct), ("hard", "Hardest", pct)]);
    });
    if let Some(i) = gone {
        s.stack.remove(i);
        *layer = 0;
    }
    cards(ui, &[1.0], |ui, _| _ = ui.horizontal(|ui| {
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
    }));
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
