//! The Drums instrument on the screen: the pads, and one tab at a time for the pad that is picked or for the kit.

use super::face::{self, Form, beside, cards, cells, check, named, note, segments, title, title_on};
use super::shared::{MOVES, Place, character, cut_hz, effects, level_db, links, movement, pick_knob, round};
use super::widgets::*;
use super::*;
use crate::drumkits;
use crate::drums::{Pad, *};
use crate::measured::Body;
use crate::motion::{Link, MAX_LINKS, Source};

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Main,
    Beat,
    Drum,
    Pad,
    Samples,
    Movement,
    Kit,
}

/// Every knob of a pad that a link may turn, by the name people see.
pub const KNOBS: &[(&str, &str)] = &[
    ("tune", "Pitch"),
    ("level", "Volume"),
    ("pan", "Left or right"),
    ("send", "Send"),
    ("morph", "Morph"),
    ("tone_level", "Tone: level"),
    ("pitch_start", "Tone: starts at"),
    ("pitch_end", "Tone: settles at"),
    ("pitch_time", "Tone: slide time"),
    ("pitch_curve", "Tone: slide shape"),
    ("tone_hold", "Tone: hold"),
    ("tone_decay", "Tone: decay"),
    ("tone_curve", "Tone: decay shape"),
    ("harmonics", "Tone: overtones"),
    ("second_level", "Second tone: level"),
    ("second_ratio", "Second tone: pitch"),
    ("second_decay", "Second tone: decay"),
    ("ring_mod", "Second tone: ring"),
    ("click_level", "Click: level"),
    ("click_noise", "Click: noise"),
    ("click_freq", "Click: pitch"),
    ("click_decay", "Click: decay"),
    ("noise_level", "Noise: level"),
    ("metal", "Noise: metal"),
    ("metal_pitch", "Noise: metal pitch"),
    ("noise_low_cut", "Noise: low cut"),
    ("noise_low_ring", "Noise: low cut ring"),
    ("noise_high_cut", "Noise: high cut"),
    ("noise_hold", "Noise: hold"),
    ("noise_decay", "Noise: decay"),
    ("noise_curve", "Noise: decay shape"),
    ("noise_sweep", "Noise: sweep"),
    ("skin_level", "Skin: level"),
    ("skin_pitch", "Skin: pitch"),
    ("skin_decay", "Skin: ring"),
    ("tension", "Skin: tension"),
    ("material", "Skin: material"),
    ("real_level", "Real drum: level"),
    ("real_tune", "Real drum: pitch"),
    ("real_ring", "Real drum: ring"),
    ("real_tone", "Real drum: brightness"),
    ("real_damp", "Real drum: muted"),
    ("samples_level", "Samples: level"),
    ("samples_tune", "Samples: pitch"),
    ("cutoff", "Filter: cutoff"),
    ("resonance", "Filter: resonance"),
    ("open", "Filter: opens by"),
    ("low_cut", "Low cut"),
    ("bass", "Tone: bass"),
    ("middle", "Tone: middle"),
    ("middle_freq", "Tone: middle pitch"),
    ("treble", "Tone: treble"),
    ("boost", "Low boost"),
    ("drive", "Distortion"),
    ("bits", "Low quality: bits"),
    ("sample_rate", "Low quality: rate"),
    ("length", "Length"),
    ("release", "Fade-out"),
    ("width", "Width"),
];

fn top_hz(v: f32) -> String {
    if v >= OPEN { "off".into() } else { hz(v) }
}
fn as_long(v: f32) -> String {
    if v >= ENDLESS { "as it is".into() } else { secs(v) }
}
fn bits(v: f32) -> String {
    if v >= 16.0 { "off".into() } else { format!("{v:.1} bit") }
}
fn rate(v: f32) -> String {
    if v >= 48000.0 { "off".into() } else { hz(v) }
}
fn count(v: f32) -> String {
    format!("{v:.0}x")
}
fn a_second(v: f32) -> String {
    format!("{v:.1} / s")
}
fn real_name(b: Body) -> String {
    b.name().replace('_', " ")
}

/// A knob of the picked pad. Its name for automation has the pad in front.
fn knob(ui: &mut Ui, at: (usize, usize), p: &mut Pad, name: &str, label: &str, fmt: fn(f32) -> String) -> Response {
    let start = PadSound::default().knob(name).map_or(0.0, |k| *k.0);
    let linked = p.links.iter().any(|l| l.to == name);
    let full = format!("pad{}.{name}", at.1 + 1);
    let Some((v, r)) = p.sound.knob(name) else { return ui.label(name) };
    let k = Knob::new(v, r.lo..=r.hi, start, label).auto(Owner::Channel(at.0), &full).fmt(fmt);
    let k = if linkable(name) { k.links(linked) } else { k };
    ui.add(if r.log { k.log() } else { k })
}
type Fmt = fn(f32) -> String;
fn knobs(ui: &mut Ui, form: Form, at: (usize, usize), p: &mut Pad, list: &[(&str, &str, Fmt)]) {
    ui.push_id(ui.next_auto_id(), |ui| cells(ui, form, list.len(), |ui, i| {
        let (n, l, f) = list[i];
        let r = knob(ui, at, p, n, l, f);
        // These only take whole numbers.
        match n {
            "claps" => round(r, &mut p.sound.claps),
            "repeats" => round(r, &mut p.sound.repeats),
            _ => {}
        }
    }));
}

/// What a click on this page asks for that needs more than the instrument's settings.
enum Ask {
    Hit(u8, f32),
    Files(usize),
    Song(Vec<Note>),
}

/// The sound files that are loaded, by their path.
type Loaded = HashMap<String, Result<Arc<Sample>, String>>;
fn loaded(p: &Pad, all: &Loaded) -> Vec<Option<Arc<Sample>>> {
    (0..LAYERS).map(|i| p.layers.get(i).and_then(|l| all.get(&l.path)?.as_ref().ok().cloned())).collect()
}

impl App {
    pub fn drums(&mut self, ui: &mut Ui) {
        let ch = self.channel;
        let inserts: Vec<String> = self.project.inserts.iter().map(|i| i.name.clone()).collect();
        let steps = self.project.patterns[self.pattern].steps;
        let struck = self.shared.last_key.swap(u8::MAX, Relaxed);
        let bpm = self.project.bpm;
        self.over_pad = None;
        if !matches!(self.project.channels.get(ch).map(|c| &c.instrument), Some(Instrument::Drums(_))) {
            return;
        }
        let name = self.project.channels[ch].name.clone();
        let (all, now) = self.ready_sounds();
        let Instrument::Drums(d) = &mut self.project.channels[ch].instrument else { return };
        let mut ask = None;
        let id = Id::unique("drums tab");
        let (mut tab, mut layer) = ui.data(|d| d.get_temp::<(Tab, usize)>(id)).unwrap_or_default();
        face::dress(ui, face::DRUMS);
        let to = face::head(ui, face::DRUMS, Some(&name), Id::unique(("drums", ch)), d, &large::picks(&all), now, |_, _| {});
        let at = self.pad;
        face::tabs(ui, &mut tab, &[
            (Tab::Main, "Main", "The pads, the drum you picked, and the faders of the kit"),
            (Tab::Beat, "Beat", "Sixteen step patterns with a row for each pad"),
            (Tab::Drum, "Drum", "What the sound of the pad is made of: tones, click, noise, a skin and a real drum"),
            (Tab::Pad, "Pad", "Its filter, tone and distortion, its key, what it cuts off, where it goes, repeats"),
            (Tab::Samples, "Samples", "Sound files of your own on the pad, up to eight"),
            (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, envelopes, macro knobs and links"),
            (Tab::Kit, "Kit", "The limiter, one character for all, and effects on the whole kit"),
        ], |ui| {
            let (now, what) = d.pads.get(at).map_or((None, format!("Pad {}", at + 1)), |p| (p.character(), p.title(at)));
            if let Some(c) = face::characters(ui, now, &format!("Character of {what}")) {
                d.pad_mut(at).set_character(c);
            }
        });
        if let Some((to, from)) = take_link(ui.ctx()) {
            let link = |to: &str| Link { from, by: Source::Always, to: to.into(), amount: 0.2 };
            match to.split_once('.').and_then(|(p, k)| Some((p.strip_prefix("pad")?.parse::<usize>().ok()?, k))) {
                Some((i, k)) if (1..=PADS).contains(&i) => {
                    let l = &mut d.pad_mut(i - 1).links;
                    if l.len() < PAD_LINKS {
                        l.push(link(k));
                    }
                }
                _ if d.motion.links.len() < MAX_LINKS => d.motion.links.push(link(&to)),
                _ => {}
            }
        }
        if let Some(k) = Some(struck).filter(|k| *k < 128 && self.learn) {
            d.pad_mut(self.pad).key = k;
            self.learn = false;
        }
        let samples = &self.samples;
        let (pad, learn, over) = (&mut self.pad, &mut self.learn, &mut self.over_pad);
        let slot = &mut self.slot;
        face::page(ui, ("drums", tab as u8), false, |ui| {
            if matches!(tab, Tab::Main | Tab::Drum | Tab::Pad | Tab::Samples) {
                // The pads at the left, and what is picked beside them.
                let wide = ui.available_width();
                // In a small window the knobs of the pad need a second row.
                let more = if wide * 0.525 < 570.0 { 96.0 } else { 0.0 };
                let high = face::tall(ui, if tab == Tab::Main { 330.0 + more } else { 190.0 });
                let side = if tab == Tab::Main { wide * 0.475 } else { (wide * 0.34).min(high * 2.0) };
                let r = face::places(ui, high, &[side, 0.0]);
                face::picture_ends(ui, r[0].bottom());
                pads(ui, r[0], d, pad, samples, &mut ask, over);
                let i = *pad;
                // Only a real change creates the pad.
                let mut p = d.pads.get(i).cloned().unwrap_or_else(|| Pad::empty(i));
                let old = p.clone();
                ui.push_id(i, |ui| {
                    let at = (ch, i);
                    match tab {
                        Tab::Main => {
                            let (top, low) = r[1].split_top_bottom_at_y(r[1].bottom() - 154.0 - more);
                            wave(ui, top, i, &mut p, samples, &mut ask);
                            quick(ui, low.with_min_y(low.top() + 8.0), at, &mut p);
                        }
                        Tab::Samples => {
                            picture(ui, r[1], p.layers.get(layer.min(p.layers.len().max(1) - 1)), samples);
                            files_of(ui, at, &mut p, &mut layer, samples, &mut ask);
                        }
                        _ => {
                            wave(ui, r[1], i, &mut p, samples, &mut ask);
                            if tab == Tab::Drum { sound(ui, at, &mut p) } else { played(ui, at, &mut p, d, &inserts, learn) }
                        }
                    }
                });
                if p != old {
                    *d.pad_mut(i) = p;
                }
                if tab == Tab::Main {
                    faders(ui, ch, d);
                }
                return;
            }
            match tab {
                Tab::Movement => {
                    let place = Place { ch, head: "" };
                    movement(ui, place, &mut d.motion, "These turn the knob on every pad at once", None, |ui, i, k| pick_knob(ui, i, k, &[KNOBS, MOVES]));
                    pad_links(ui, d, pad);
                }
                Tab::Beat => beat(ui, ch, d, pad, steps, &mut ask),
                _ => {
                    kit(ui, ch, d, samples, bpm);
                    let t = "These effects belong to this kit. Pads that go to a mixer track of their own skip them.";
                    effects(ui, &mut d.fx, slot, fits, t, |s| Owner::Inner(ch, s), &inserts, |_| {});
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(id, (tab, layer)));
        if let Some(i) = to {
            self.use_sound(all[i]);
        }
        match ask {
            Some(Ask::Hit(key, vel)) => self.test_hit(ui, key, vel),
            Some(Ask::Files(i)) => {
                let what = move |d: rfd::FileDialog| d.add_filter("Sound files", &files::AUDIO).pick_files().map(|v| Job::PadSamples(ch, i, v));
                self.dialog(ui.ctx(), what);
            }
            Some(Ask::Song(notes)) => {
                let p = &mut self.project.patterns[self.pattern];
                p.notes[ch] = notes;
                self.piano.selection.clear();
                self.say("Wrote the pattern into the song as notes.");
            }
            None => {}
        }
        if self.learn {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    /// Puts sound files on a pad, each as a sample of its own.
    pub fn pad_samples(&mut self, ch: usize, pad: usize, list: Vec<PathBuf>) {
        for f in list {
            let path = f.to_string_lossy().into_owned();
            if self.sound(&path).is_none() {
                continue;
            }
            let Some(Instrument::Drums(d)) = self.project.channels.get_mut(ch).map(|c| &mut c.instrument) else { return };
            let p = d.pad_mut(pad.min(PADS - 1));
            if p.layers.len() >= LAYERS {
                self.fail(format!("A pad holds at most {LAYERS} samples."));
                return;
            }
            if p.name.is_empty() {
                p.name = f.file_stem().map(|n| n.to_string_lossy().chars().take(32).collect()).unwrap_or_default();
            }
            p.layers.push(Layer { path, ..Layer::default() });
        }
    }
}

/// What a hit of a pad looks like, worked out again only when its sound changes.
fn hit_of(ui: &Ui, i: usize, p: &Pad, samples: &Loaded) -> Arc<Vec<f32>> {
    let layers = loaded(p, samples);
    let mut key = p.clone();
    (key.name, key.color, key.mute, key.solo) = (String::new(), None, false, false);
    let there: Vec<bool> = layers.iter().map(Option::is_some).collect();
    face::kept(ui, Id::unique(("a hit", i)), &(key, there), || crate::dsp::drums::sketch(p, &layers))
}

/// The pads, sixteen at a time, the first at the bottom left as on a drum machine. A click plays the pad, louder
/// further up.
fn pads(ui: &mut Ui, all: Rect, d: &mut Drums, picked: &mut usize, samples: &Loaded, ask: &mut Option<Ask>, over: &mut Option<usize>) {
    let bank = Id::unique("bank of pads");
    // Another pad, picked elsewhere, brings its bank along.
    let (mut b, last) = ui.data(|x| x.get_temp::<(usize, usize)>(bank)).unwrap_or((*picked / 16, *picked));
    if last != *picked {
        b = *picked / 16;
    }
    let mut row = ui.new_child(UiBuilder::new().max_rect(all.with_min_y(all.bottom() - 28.0)).layout(Layout::left_to_right(Align::Center)));
    if let Some(x) = segments(&mut row, Some(b), &[0, 1], |b| if b == 0 { "Pads 1 to 16" } else { "17 to 32" }) {
        b = x;
    }
    row.with_layout(Layout::right_to_left(Align::Center), |ui| {
        for (t, tip, by) in [("Next", "The next pad", 1), ("Back", "The pad before it", PADS - 1)] {
            if ui.button(t).on_hover_text(tip).clicked() {
                *picked = (*picked + by) % PADS;
                b = *picked / 16;
            }
        }
    });
    let gap = 5.0;
    let size = vec2((all.width() - gap * 3.0) / 4.0, (all.height() - 34.0 - gap * 3.0) / 4.0);
    let pointer = ui.input(|i| i.pointer.latest_pos());
    let kit = face::color(ui);
    let mut swap = None;
    for n in 0..16 {
        let i = b * 16 + n;
        let r = Rect::from_min_size(all.min + vec2((n % 4) as f32 * (size.x + gap), (3 - n / 4) as f32 * (size.y + gap)), size);
        let c = ui.interact(r, ui.scope_id().with(("pad", i)), Sense::click_and_drag());
        let empty = Pad::empty(i);
        let p = d.pads.get(i).unwrap_or(&empty);
        let on = p.sounds();
        let now = *picked == i;
        let fill = if now { ACCENT } else if !on { PANEL } else { p.color.map_or(kit, col) };
        let fill = if on && p.mute && !now { fill.lerp_to_gamma(BASE, 0.6) } else { fill };
        ui.painter().rect_filled(r, ROUND, if c.hovered() && !now { fill.lerp_to_gamma(TEXT, 0.12) } else { fill });
        let q = ui.painter_at(r);
        if on {
            let wave = hit_of(ui, i, p, samples);
            // All pads show the same length of time, so that a short sound looks short.
            let n = (size.x as usize).max(8);
            let span = (crate::dsp::drums::DRAWN * 0.5) as usize;
            let mut x = wave[..wave.len().min(span)].to_vec();
            x.resize(span, 0.0);
            let top = x.iter().fold(1e-6f32, |m, v| m.max(v.abs()));
            let seen: Vec<_> = face::reach(&x, n).iter().map(|v| v.map(|v| v / top)).collect();
            face::swing(&q, r, r.top() + size.y * 0.42, size.y * 0.32, &seen, INK.gamma_multiply(if size.y < 60.0 { 0.22 } else if now { 1.0 } else { 0.78 }));
        }
        if ui.input(|x| x.pointer.primary_pressed()) && c.contains_pointer() {
            *picked = i;
            let at = ui.input(|x| x.pointer.interact_pos()).unwrap_or(r.center());
            let hard = 1.0 - ((at.y - r.top()) / r.height()).clamp(0.0, 1.0);
            *ask = Some(Ask::Hit(p.key, 0.25 + 0.75 * hard));
        }
        if pointer.is_some_and(|q| r.contains(q)) {
            *over = Some(i);
        }
        let ink = if on || now { INK } else { DIM };
        let name = if on || !p.name.is_empty() { p.title(i) } else { (i + 1).to_string() };
        if size.y > 34.0 {
            q.text(r.left_bottom() + vec2(9.0, -5.0), Align2::LEFT_BOTTOM, name, bold(if size.y > 60.0 { 13.0 } else { 12.0 }), ink);
        }
        let mark = if p.solo { "Solo" } else if p.mute { "Mute" } else { "" };
        q.text(r.right_top() + vec2(-8.0, 5.0), Align2::RIGHT_TOP, mark, bold(11.0), ink);
        face::trim(&q, r);
        c.widget_info(|| WidgetInfo::selected(Role::Button, true, now, p.title(i)));
        if c.secondary_clicked() {
            *picked = i;
        }
        if c.drag_started() {
            c.dnd_set_drag_payload(i);
        }
        if let Some(from) = c.dnd_release_payload::<usize>().filter(|f| **f != i) {
            swap = Some((*from, i));
        }
        let tip = format!("{} on {}\nClick to play it, harder further up. Right-click for ready-made drums, mute, copy and more.\nDrag it onto another pad to swap the two. Drop a sound file here to add it", p.title(i), key_name(p.key));
        c.context_menu(|ui| pad_menu(ui, d, i));
        c.on_hover_text(tip);
    }
    if let Some((a, z)) = swap {
        d.pad_mut(a.max(z));
        d.pads.swap(a, z);
        // Each place keeps its key, so that songs play the new sound where the old one was.
        let (x, y) = (d.pads[a].key, d.pads[z].key);
        (d.pads[a].key, d.pads[z].key) = (y, x);
        *picked = z;
    }
    ui.data_mut(|x| x.insert_temp(bank, (b, *picked)));
}

/// The picked drum over time, and the pitch of its tone.
fn wave(ui: &mut Ui, r: Rect, i: usize, p: &mut Pad, samples: &Loaded, ask: &mut Option<Ask>) {
    let fill = face::color(ui);
    let (c, q) = face::plate(ui, r, "wave", fill);
    let toned = p.sound.tone_level > SILENT;
    if c.dragged() {
        let d = c.drag_delta();
        let long = if toned { "tone_decay" } else { "noise_decay" };
        for (name, by) in [(long, d.x / r.width() * 2.0), ("tune", -d.y / r.height() * 0.5)] {
            if let Some((v, k)) = p.sound.knob(name) {
                *v = if k.log { *v * (k.hi / k.lo.max(1e-4)).powf(by * 0.5) } else { *v + (k.hi - k.lo) * by }.clamp(k.lo, k.hi);
            }
        }
    }
    if c.clicked() {
        *ask = Some(Ask::Hit(p.key, 0.9));
    }
    let about = drumkits::drums().iter().find(|x| x.name == p.ready).map_or("", |x| &*x.about);
    if p.sounds() {
        let x = hit_of(ui, i, p, samples);
        let top = x.iter().fold(1e-6f32, |m, v| m.max(v.abs()));
        let seen: Vec<_> = face::reach(&x, r.width() as usize).iter().map(|v| v.map(|v| v / top)).collect();
        let head = if r.height() > 200.0 { 56.0 } else { 30.0 };
        let area = r.with_min_y(r.top() + head);
        face::swing(&q, area, area.center().y, area.height() * 0.44, &seen, INK);
        let secs = x.len() as f32 / crate::dsp::drums::DRAWN;
        if toned {
            let line = (0..=160).map(|k| {
                let t = k as f32 / 160.0;
                let hz = crate::dsp::drums::pitch_at(&p.sound, t * secs);
                pos2(r.left() + t * r.width(), r.bottom() - 10.0 - (hz / 25.0).max(1.0).log(400.0).min(1.0) * (area.height() - 20.0))
            });
            q.add(epaint::Shape::line(line.collect(), Stroke::new(3.5, TEXT)));
            note(&q, r.right_bottom() - vec2(12.0, 8.0), Align2::RIGHT_BOTTOM, "Ivory: pitch");
        }
        q.text(r.right_top() + vec2(-12.0, 9.0), Align2::RIGHT_TOP, super::widgets::secs(secs), FontId::proportional(13.0), INK);
    }
    q.text(r.min + vec2(14.0, 7.0), Align2::LEFT_TOP, p.title(i), bold(16.0), INK);
    if r.height() > 200.0 {
        let g = q.layout(about.to_string(), FontId::proportional(13.0), INK, r.width() - 28.0);
        q.galley(r.min + vec2(14.0, 28.0), g, INK);
    }
    face::trim(&q, r);
    c.on_hover_text("One hit as it really sounds. Click to hear it. Drag sideways for how long it rings, up and down for its pitch");
}

/// The menu of ready-made drums, with the name of the one that is on the pad.
fn ready_button(ui: &mut Ui, p: &mut Pad) {
    let name = if p.ready.is_empty() { "Ready-made drum".to_string() } else { p.ready.clone() };
    ui.menu_button(name, |ui| ready_menu(ui, |r| p.load(r))).response.on_hover_text("Another ready-made drum for this pad");
}

/// The dials of the picked drum that matter most.
fn quick(ui: &mut Ui, r: Rect, at: (usize, usize), p: &mut Pad) {
    ui.painter().rect_filled(r, ROUND, PANEL);
    let mut ui = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(12.0, 8.0))).layout(Layout::top_down(Align::Min)));
    ui.horizontal(|ui| {
        title(ui, &p.title(at.1));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ready_button(ui, p));
    });
    knobs(&mut ui, Form::Dial(52.0), at, p, &[
        ("tune", "Pitch", semis), ("tone_decay", "Tone rings", secs), ("noise_decay", "Noise rings", secs), ("cutoff", "Brightness", top_hz), ("drive", "Distortion", dbs), ("pan", "Side", pan), ("level", "Volume", dbs),
    ]);
}

/// The faders of the families and of the whole kit.
fn faders(ui: &mut Ui, ch: usize, d: &mut Drums) {
    cards(ui, &[1.0, 1.0], |ui, i| {
        let list: [(&str, &str, Fmt); 6] = if i == 0 {
            title(ui, "Families: one fader for all drums of a kind");
            [("kicks", "Kicks", level_db), ("snares", "Snares", level_db), ("hats", "Hi-hats", level_db), ("cymbals", "Cymbals", level_db), ("toms", "Toms", level_db), ("others", "The rest", level_db)]
        } else {
            title(ui, "The whole kit");
            [("tune", "Pitch", semis), ("decay", "Rings", times), ("tone", "Brightness", dbs), ("drive", "Distortion", dbs), ("human", "Human", pct), ("level", "Volume", dbs)]
        };
        cells(ui, Form::Fader(84.0), 6, |ui, i| _ = kit_knob(ui, ch, d, list[i].0, list[i].1, list[i].2));
    });
}

fn pad_links(ui: &mut Ui, d: &mut Drums, pad: &mut usize) {
    let name = |i: usize| d.pads.get(i).map_or(format!("Pad {}", i + 1), |p| p.title(i));
    let names: Vec<String> = (0..PADS).map(name).collect();
    cards(ui, &[1.0], |ui, _| {
        ui.horizontal(|ui| {
            title(ui, "Links of one pad");
            ComboBox::from_id_salt("whose links").selected_text(&names[*pad]).show_ui(ui, |ui| {
                (0..PADS).filter(|i| *i < d.pads.len()).for_each(|i| _ = ui.selectable_value(pad, i, &names[i]));
            });
        });
        let i = *pad;
        let mut mine = d.pads.get(i).map_or(vec![], |p| p.links.clone());
        let old = mine.clone();
        links(ui, &mut mine, PAD_LINKS, "Or right-click a knob on the Drum tab", &|ui, i, k| pick_knob(ui, i, k, &[KNOBS]));
        if mine != old {
            d.pad_mut(i).links = mine;
        }
    });
}

fn ready_menu(ui: &mut Ui, mut use_it: impl FnMut(&Pad)) {
    let mut family = |ui: &mut Ui, title: &str, g: &[drumkits::Ready<Pad>]| {
        ui.menu_button(title, |ui| {
            for r in g {
                if ui.button(&r.name).on_hover_text(&r.about).clicked() {
                    use_it(&r.made);
                    ui.close();
                }
            }
        });
    };
    for g in drumkits::drums().chunk_by(|a, b| a.group == b.group) {
        family(ui, &g[0].group, g);
    }
    ui.menu_button("Drums by genre", |ui| {
        ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
            for g in crate::genre_sounds::drums().chunk_by(|a, b| a.group == b.group) {
                family(ui, g[0].group.trim_start_matches("Genre: "), g);
            }
        });
    });
}

fn pad_menu(ui: &mut Ui, d: &mut Drums, i: usize) {
    let clip = Id::unique("pad clip");
    ui.menu_button("Ready-made drum", |ui| ready_menu(ui, |p| d.pad_mut(i).load(p)));
    if ui.button("Copy").clicked() {
        let p = d.pads.get(i).cloned().unwrap_or_else(|| Pad::empty(i));
        ui.data_mut(|x| x.insert_temp(clip, p));
    }
    if let Some(p) = ui.data(|x| x.get_temp::<Pad>(clip))
        && ui.button("Paste").on_hover_text("The sound, but not the key").clicked()
    {
        d.pad_mut(i).load(&p);
    }
    if let Some(p) = d.pads.get_mut(i) {
        check(ui, &mut p.mute, "Mute");
        check(ui, &mut p.solo, "Solo");
        ui.horizontal(|ui| {
            for c in PALETTE {
                let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                ui.painter().rect_filled(r, 3.0, col(c));
                if resp.clicked() {
                    p.color = Some(c);
                }
            }
        });
        if p.color.is_some() && ui.button("The color of the kit").clicked() {
            p.color = None;
        }
        if ui.button("Empty this pad").clicked() {
            *p = Pad { key: p.key, ..Pad::empty(i) };
        }
    }
    if ui.button("Keys as other programs have them").on_hover_text("The common layout of drum sounds on keys: kick on C3, snare on D3, closed hi-hat on F#3").clicked() {
        for (i, p) in d.pads.iter_mut().enumerate() {
            p.key = Pad::empty(i).key;
        }
    }
}

/// A part of the sound with its loudness as a fader. The switch in its title turns it off and on.
fn part_of(ui: &mut Ui, at: (usize, usize), p: &mut Pad, level: &str, name: &str, tip: &str, add: impl FnOnce(&mut Ui, &mut Pad)) {
    if let Some((v, _)) = p.sound.knob(level) {
        let mut on = *v > SILENT;
        if title_on(ui, &mut on, name).on_hover_text(tip).changed() {
            *v = if on { -3.0 } else { SILENT };
        }
    }
    let both = std::cell::RefCell::new(&mut *p);
    beside(ui, 58.0, |ui| face::shaped(ui, Form::Fader(92.0), |ui| {
        knob(ui, at, &mut both.borrow_mut(), level, "Volume", level_db);
    }), |ui| add(ui, &mut both.borrow_mut()));
}

fn sound(ui: &mut Ui, at: (usize, usize), p: &mut Pad) {
    let f = Form::Field;
    cards(ui, &[1.0, 1.15], |ui, i| if i == 0 {
        part_of(ui, at, p, "tone_level", "Tone: the body", "A tone that slides from one pitch to another: the body of a kick, a tom or a snare", |ui, p| {
            knobs(ui, f, at, p, &[
                ("pitch_start", "Starts at", hz), ("pitch_end", "Settles at", hz), ("pitch_time", "Slides in", secs), ("pitch_curve", "Slide, shape", pct),
                ("tone_attack", "Fade-in", secs), ("tone_hold", "Hold", secs), ("tone_decay", "Decay", secs), ("tone_curve", "Fall, shape", pct),
                ("harmonics", "Overtones", super::shared::signed_pct), ("tone_phase", "Phase", pct), ("tone_delay", "Later by", secs), ("boost", "Low boost", dbs),
            ]);
            choose(ui, "wave", &mut p.sound.tone_wave, ToneWave::ALL, ToneWave::label);
        });
    } else {
        part_of(ui, at, p, "noise_level", "Noise and metal: the rattle", "Hiss for snares, claps and hi-hats, or six clashing waves for the metal of a drum machine", |ui, p| {
            knobs(ui, f, at, p, &[
                ("noise_low_cut", "Low cut", hz), ("noise_low_ring", "Low cut ring", pct), ("noise_high_cut", "High cut", top_hz), ("metal", "Metal", pct), ("metal_pitch", "Metal pitch", times),
                ("noise_attack", "Fade-in", secs), ("noise_hold", "Hold", secs), ("noise_decay", "Decay", secs), ("noise_curve", "Shape", pct), ("noise_delay", "Later by", secs),
                ("noise_sweep", "Sweep", octaves), ("noise_sweep_time", "Sweep time", secs), ("claps", "Hands", count), ("clap_gap", "Hands apart", secs),
            ]);
            check(ui, &mut p.sound.noise_same, "Same each time").on_hover_text("Exactly the same noise on every hit, as from a machine");
        });
    });
    cards(ui, &[1.0, 0.8, 1.0, 1.0], |ui, i| match i {
        0 => part_of(ui, at, p, "second_level", "Second tone", "Another tone beside it, for the skin of a snare or for bells", |ui, p| {
            knobs(ui, f, at, p, &[
                ("second_ratio", "Pitch", times), ("second_decay", "Decay", secs), ("second_slide", "Slides", pct), ("second_time", "Slide time", times), ("second_attack", "Fade-in", secs), ("second_phase", "Phase", pct), ("ring_mod", "Ring", pct),
            ]);
        }),
        1 => part_of(ui, at, p, "click_level", "Click: the start", "A few thousandths of a second at the start, which cuts through a busy song", |ui, p| {
            knobs(ui, f, at, p, &[("click_freq", "Pitch", hz), ("click_noise", "Noise", pct), ("click_decay", "Decay", secs), ("click_low_cut", "Low cut", cut_hz)]);
        }),
        2 => part_of(ui, at, p, "skin_level", "Skin: a modelled drum", "A drum skin or plate worked out from how it really moves", |ui, p| {
            knobs(ui, f, at, p, &[
                ("skin_pitch", "Pitch", hz), ("skin_decay", "Rings", secs), ("tension", "Tension", semis), ("material", "Material", pct), ("skin_shape", "Round, square", pct), ("mallet", "Stick", pct), ("hit_spot", "Hit at", pct),
            ]);
        }),
        _ => part_of(ui, at, p, "real_level", "Real: a measured drum", "A drum rebuilt from measurements of a real one", |ui, p| {
            let now = p.sound.real;
            ComboBox::from_id_salt("real").selected_text(real_name(now)).show_ui(ui, |ui| {
                for b in Body::all().filter(|b| !b.pitched()) {
                    ui.selectable_value(&mut p.sound.real, b, real_name(b));
                }
            });
            knobs(ui, f, at, p, &[("real_tune", "Pitch", semis), ("real_ring", "Rings", times), ("real_tone", "Brightness", pct), ("real_damp", "Muted", pct), ("real_knock", "Stick", times)]);
        }),
    });
}

/// The wave of a sample, pale where it is left out.
fn picture(ui: &mut Ui, r: Rect, l: Option<&Layer>, samples: &Loaded) {
    let fill = face::color(ui);
    let (_, p) = face::plate(ui, r, "sample", fill);
    let Some(l) = l else {
        p.text(r.center(), Align2::CENTER_CENTER, "No sound files on this pad. Drop one on a pad, or add some below", bold(14.0), INK);
        return;
    };
    let name = Path::new(&l.path).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match samples.get(&l.path) {
        Some(Ok(s)) if !s.frames.is_empty() => {
            let (n, w) = (s.frames.len(), r.width() as usize);
            let (lo, hi) = (l.start.min(l.end), l.start.max(l.end));
            let seen: Vec<[f32; 2]> = (0..w).map(|x| {
                let (a, b) = (x * n / w, ((x + 1) * n / w).max(x * n / w + 1).min(n));
                // Enough of them to see the shape, however long the file.
                let top = (a..b).step_by(((b - a) / 24).max(1)).map(|i| s.frames[i][0].abs().max(s.frames[i][1].abs())).fold(0.0, f32::max);
                [-top, top]
            }).collect();
            let area = r.with_min_y(r.top() + 26.0);
            face::swing(&p, area, area.center().y, area.height() * 0.46, &seen, INK.gamma_multiply(0.25));
            let used = Rect::from_x_y_ranges(r.left() + lo * r.width()..=r.left() + hi * r.width(), r.y_range());
            face::swing(&p.with_clip_rect(used.intersect(p.clip_rect())), area, area.center().y, area.height() * 0.46, &seen, INK);
            for x in [used.left() + 1.5, used.right() - 1.5] {
                p.vline(x, r.y_range(), Stroke::new(3.0, TEXT));
            }
        }
        Some(Err(e)) => _ = p.text(r.center(), Align2::CENTER_CENTER, e, bold(13.0), INK),
        _ => {}
    }
    note(&p, r.min + vec2(14.0, 8.0), Align2::LEFT_TOP, name);
    face::trim(&p, r);
}

fn files_of(ui: &mut Ui, at: (usize, usize), p: &mut Pad, picked: &mut usize, samples: &Loaded, ask: &mut Option<Ask>) {
    let mut act = None;
    *picked = (*picked).min(p.layers.len().max(1) - 1);
    let now = *picked;
    cards(ui, &[1.0, 1.0], |ui, i| if i == 0 {
        title(ui, &format!("Samples of {}", p.title(at.1)));
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(p.layers.len() < LAYERS, Button::new("Add files...")).on_hover_text("Or drop files on a pad").clicked() {
                *ask = Some(Ask::Files(at.1));
            }
            if p.layers.len() > 1 && ui.button("Spread by loudness").on_hover_text("Gives each sample its own share of soft to hard hits, in this order").clicked() {
                let n = p.layers.len() as f32;
                for (i, l) in p.layers.iter_mut().enumerate() {
                    (l.low_vel, l.high_vel) = (i as f32 / n, (i + 1) as f32 / n);
                }
            }
        });
        let last = p.layers.len().max(1) - 1;
        if p.layers.is_empty() {
            ui.add(Label::new(RichText::new("They can play alone or together with what the Drum tab makes.").color(DIM)).wrap());
        }
        for (i, l) in p.layers.iter_mut().enumerate() {
            ui.push_id(i, |ui| ui.horizontal(|ui| {
                check(ui, &mut l.on, "").on_hover_text("On or off");
                let name = Path::new(&l.path).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let on = now == i;
                let b = Button::new(RichText::new(name).color(if on { INK } else { TEXT })).truncate();
                let tip = match samples.get(&l.path) {
                    Some(Err(e)) => format!("{}\n{e}", l.path),
                    _ => l.path.clone(),
                };
                if ui.add_sized([(ui.available_width() - 270.0).max(100.0), 26.0], if on { b.fill(ACCENT) } else { b }).on_hover_text(tip).clicked() {
                    *picked = i;
                }
                // Which hits it answers.
                let (r, c) = ui.allocate_exact_size(vec2(70.0, 12.0), Sense::hover());
                ui.painter().rect_filled(r, 4.0, EDGE);
                let x = |v: f32| r.left() + v * r.width();
                ui.painter().rect_filled(Rect::from_x_y_ranges(x(l.low_vel)..=x(l.high_vel), r.y_range()), 4.0, face::color(ui));
                c.on_hover_text("Which hits it answers, soft on the left");
                for (t, on, a) in [("Up", i > 0, 0), ("Down", i < last, 1), ("Remove", true, 2)] {
                    if ui.add_enabled(on, Button::new(t)).clicked() {
                        act = Some((i, a));
                    }
                }
            }));
        }
    } else {
        title(ui, "All samples of the pad");
        named(ui, "When several fit", |ui| choose(ui, "pick", &mut p.sound.samples, Pick::ALL, Pick::label));
        knobs(ui, Form::Field, at, p, &[("samples_level", "Level", level_db), ("samples_tune", "Pitch", semis), ("samples_delay", "Later by", secs)]);
    });
    if let Some(mut l) = p.layers.get(now).cloned() {
        cards(ui, &[1.0], |ui, _| {
            title(ui, "This sample");
            let start = Layer::default();
            let list: [(&str, &str, Fmt); 12] = [
                ("level", "Level", level_db),
                ("pan", "Pan", pan),
                ("tune", "Pitch", semis),
                ("start", "Start", pct),
                ("end", "End", pct),
                ("low_vel", "Softest hit", pct),
                ("high_vel", "Hardest hit", pct),
                ("delay", "Later by", secs),
                ("attack", "Fade-in", secs),
                ("decay", "Decay", as_long),
                ("sustain", "Sustain", pct),
                ("high_cut", "High cut", top_hz),
            ];
            cells(ui, Form::Field, list.len(), |ui, i| {
                let (n, label, f) = list[i];
                let full = format!("pad{}.layer{}.{n}", at.1 + 1, now + 1);
                let first = start.clone().knob(n).map_or(0.0, |k| *k.0);
                let Some((v, r)) = l.knob(n) else { return };
                let k = Knob::new(v, r.lo..=r.hi, first, label).auto(Owner::Channel(at.0), &full).fmt(f);
                ui.add(if r.log { k.log() } else { k });
            });
            check(ui, &mut l.reverse, "Backwards");
        });
        p.layers[now] = l;
    }
    match act {
        Some((i, 0)) => p.layers.swap(i, i - 1),
        Some((i, 1)) => p.layers.swap(i, i + 1),
        Some((i, _)) => drop(p.layers.remove(i)),
        None => {}
    }
}

fn route(ui: &mut Ui, id: &str, none: &str, to: &mut Option<usize>, inserts: &[String]) {
    let name = |i: usize| format!("{i}  {}", inserts.get(i).map_or("", |s| s));
    ComboBox::from_id_salt(id).selected_text(to.map_or(none.to_string(), name)).show_ui(ui, |ui| {
        ui.selectable_value(to, None, none);
        for i in 1..inserts.len() {
            ui.selectable_value(to, Some(i), name(i));
        }
    });
}
fn group(ui: &mut Ui, v: &mut u8) {
    let d = DragValue::new(v).range(0..=255).speed(0.05);
    ui.add(d.custom_formatter(|v, _| if v == 0.0 { "none".into() } else { format!("{v:.0}") }));
}

fn played(ui: &mut Ui, at: (usize, usize), p: &mut Pad, d: &Drums, inserts: &[String], learn: &mut bool) {
    let f = Form::Field;
    cards(ui, &[1.05, 0.95, 1.0], |ui, i| match i {
        0 => {
            title(ui, "This pad");
            face::line(ui, |ui| {
                named(ui, "Name", |ui| ui.add(TextEdit::singleline(&mut p.name).hint_text(format!("Pad {}", at.1 + 1)).desired_width(120.0).char_limit(32)));
                named(ui, "Family", |ui| ui.scope(|ui| choose(ui, "part", &mut p.sound.part, Part::ALL, Part::label)).response.on_hover_text("Which fader of the kit moves it. A bass can make room for the pads marked Kick"));
                named(ui, "Key", |ui| ui.horizontal(|ui| {
                    let k = DragValue::new(&mut p.key).range(0..=127).speed(0.1);
                    ui.add(k.custom_formatter(|v, _| key_name(v as u8)).custom_parser(|t| {
                        crate::tools::parse_key(Some(&serde_json::Value::from(t))).ok().map(f64::from).or_else(|| t.parse().ok())
                    }));
                    ui.toggle_value(learn, "Learn").on_hover_text("Then press a key on the keyboard you play");
                }));
                check(ui, &mut p.mute, "Mute");
                check(ui, &mut p.solo, "Solo");
                ready_button(ui, p);
            });
        }
        1 => {
            title(ui, "How it stops");
            face::line(ui, |ui| {
                named(ui, "Cuts off group", |ui| ui.scope(|ui| group(ui, &mut p.cuts)).response.on_hover_text("Hitting this pad stops the pads that are cut by the same number"));
                named(ui, "Is cut by group", |ui| ui.scope(|ui| group(ui, &mut p.cut_by)).response.on_hover_text("An open hi-hat with the number of the closed one stops when that is hit"));
                check(ui, &mut p.sound.overlap, "Rings on").on_hover_text("Earlier hits of this pad go on under new ones");
                check(ui, &mut p.sound.gate, "Stops with the note").on_hover_text("Otherwise it rings for as long as the drum does");
            });
        }
        _ => {
            title(ui, "Where it goes");
            face::line(ui, |ui| {
                named(ui, "Mixer track", |ui| route(ui, "out", "With the kit", &mut p.output, inserts));
                named(ui, "A copy also to", |ui| route(ui, "send", "Nowhere", &mut p.send_to, inserts));
            });
            knobs(ui, f, at, p, &[("send", "Copy", level_db), ("pan", "Side", pan), ("level", "Volume", dbs)]);
        }
    });
    cards(ui, &[1.2, 1.0, 1.0], |ui, i| match i {
        0 => {
            title(ui, "Filter: takes parts of the sound away");
            let both = std::cell::RefCell::new(&mut *p);
            beside(ui, 132.0, |ui| {
                let p = &mut **both.borrow_mut();
                named(ui, "Kind", |ui| choose(ui, "filter", &mut p.sound.filter, crate::bass::BassFilter::ALL, crate::bass::BassFilter::label));
                named(ui, "Character", |ui| character(ui, "filter character", &mut p.sound.filter_character));
            }, |ui| knobs(ui, f, at, &mut both.borrow_mut(), &[
                ("cutoff", "Cutoff", top_hz), ("resonance", "Resonance", pct), ("open", "Opens by", octaves), ("open_decay", "Closes in", secs), ("vel_open", "Hard hits", octaves), ("low_cut", "Low cut", cut_hz), ("low_cut_ring", "Low cut ring", pct),
            ]));
        }
        1 => {
            title(ui, "Tone");
            knobs(ui, f, at, p, &[("bass", "Bass", dbs), ("middle", "Middle", dbs), ("treble", "Treble", dbs), ("middle_freq", "Middle at", hz), ("middle_width", "Middle width", octaves)]);
        }
        _ => {
            title(ui, "Distortion and low quality");
            knobs(ui, f, at, p, &[("drive", "Drive", dbs), ("bits", "Bits", bits), ("sample_rate", "Rate", rate)]);
            face::line(ui, |ui| {
                ui.spacing_mut().combo_width = 104.0;
                named(ui, "Its character", |ui| character(ui, "drive character", &mut p.sound.drive_character));
                named(ui, "Of tones and noise", |ui| character(ui, "sound character", &mut p.sound.sound_character));
            });
        }
    });
    cards(ui, &[1.3, 1.0, 0.8], |ui, i| match i {
        0 => {
            title(ui, "The whole pad");
            knobs(ui, f, at, p, &[("tune", "Pitch", semis), ("attack", "Fade-in", secs), ("length", "Length", as_long), ("release", "Fade-out", secs), ("width", "Width", pct), ("velocity", "Soft hits", pct), ("human", "Human", pct)]);
        }
        1 => {
            title(ui, "Repeats: more hits from one");
            knobs(ui, f, at, p, &[("repeats", "Hits", count), ("repeat_rate", "Speed", a_second), ("repeat_fade", "Softer by", pct), ("delay", "Later by", secs)]);
        }
        _ => {
            title(ui, "Morph into another pad");
            let name = |i: usize| d.pads.get(i).map_or(format!("Pad {}", i + 1), |p| p.title(i));
            ComboBox::from_id_salt("morph").selected_text(p.morph_to.map_or("Nothing".into(), name)).show_ui(ui, |ui| {
                ui.selectable_value(&mut p.morph_to, None, "Nothing");
                for i in (0..d.pads.len()).filter(|i| *i != at.1) {
                    ui.selectable_value(&mut p.morph_to, Some(i), name(i));
                }
            });
            knobs(ui, f, at, p, &[("morph", "Amount", pct)]);
        }
    });
}

/// A knob of the kit or of how the pattern plays.
fn kit_knob(ui: &mut Ui, ch: usize, d: &mut Drums, name: &str, label: &str, fmt: fn(f32) -> String) -> Response {
    let start = Drums::default().knob(name).map_or(0.0, |k| *k.0);
    let Some((v, r)) = d.knob(name) else { return ui.label(name) };
    let k = Knob::new(v, r.lo..=r.hi, start, label).auto(Owner::Channel(ch), name).fmt(fmt);
    ui.add(if r.log { k.log() } else { k })
}

fn kit(ui: &mut Ui, ch: usize, d: &mut Drums, samples: &Loaded, bpm: f32) {
    let (wide, high, fill) = (ui.available_width(), face::tall(ui, 200.0), face::color(ui));
    let (r, c, p) = face::stage(ui, wide, high, fill);
    face::picture_ends(ui, r.bottom());
    let layers: Vec<_> = (0..PADS).flat_map(|i| d.pads.get(i).map_or(vec![None; LAYERS], |p| loaded(p, samples))).collect();
    let there: Vec<bool> = layers.iter().map(Option::is_some).collect();
    let mut key = d.clone();
    key.fx.clear();
    let columns = r.width() as usize;
    let seen = face::kept(ui, c.id.with("beat"), &(key, there, bpm.to_bits(), columns), || {
        [false, true].map(|limit| face::reach(&crate::dsp::drums::sketch_beat(d, &layers, bpm, limit), columns))
    });
    beats(&p, r, 16);
    let (mid, tall) = (r.center().y + 8.0, r.height() * 0.36);
    let limit = d.sound.limit;
    face::swing(&p, r, mid, tall, &seen[0], if limit { INK.gamma_multiply(0.25) } else { INK });
    if limit {
        face::swing(&p, r, mid, tall, &seen[1], INK);
        for s in [-1.0, 1.0] {
            p.hline(r.x_range(), mid + s * tall * 0.891, Stroke::new(3.0, TEXT));
        }
    }
    let empty = d.beat(d.slot()).is_none_or(Beat::is_empty);
    note(&p, r.min + vec2(14.0, 8.0), Align2::LEFT_TOP, if empty { "The step pattern in use is empty. Fill it on the Beat tab" } else { "One bar of the step pattern, played with this kit" });
    if limit {
        note(&p, r.right_top() + vec2(-14.0, 8.0), Align2::RIGHT_TOP, "Pale: without the limiter");
    }
    face::trim(&p, r);
    c.on_hover_text("Without the effects of the kit. The ivory lines are as loud as the limiter lets it get");
    cards(ui, &[1.0, 1.0], |ui, i| if i == 0 {
        title_on(ui, &mut d.sound.limit, "Limiter: a dense, loud kit").on_hover_text("Holds back the loudest moments, so that the kit stays below -1 dB");
        let list: [(&str, &str, Fmt); 2] = [("limit_gain", "Push", dbs), ("limit_release", "Lets go in", secs)];
        cells(ui, Form::Field, 2, |ui, i| _ = kit_knob(ui, ch, d, list[i].0, list[i].1, list[i].2));
    } else {
        title(ui, "Every pad at once");
        named(ui, "Character", |ui| if let Some(c) = segments(ui, d.character(), Character::ALL, Character::label) {
            d.set_character(c);
        });
    });
}
fn beats(p: &Painter, r: Rect, n: usize) {
    for i in 1..n {
        p.vline(r.left() + r.width() * i as f32 / n as f32, r.y_range(), Stroke::new(1.0, INK.gamma_multiply(if i % 4 == 0 { 0.4 } else { 0.14 })));
    }
}

fn beat(ui: &mut Ui, ch: usize, d: &mut Drums, picked: &mut usize, steps: u32, ask: &mut Option<Ask>) {
    let slot = d.slot();
    cards(ui, &[1.0, 1.0], |ui, card| if card == 0 {
        title(ui, "What plays");
        let both = std::cell::RefCell::new(&mut *d);
        beside(ui, 280.0, |ui| face::line(ui, |ui| {
            let d = &mut **both.borrow_mut();
            named(ui, "The hits come from", |ui| choose(ui, "mode", &mut d.line.mode, DrumMode::ALL, DrumMode::label));
            named(ui, "Each step lasts", |ui| choose(ui, "speed", &mut d.line.speed, crate::bass::Speed::ALL, crate::bass::Speed::label));
        }), |ui| {
            let list: [(&str, &str, Fmt); 2] = [("line.swing", "Swing", pct), ("line.own_tempo", "Own tempo", |v| if v < 40.0 { "song's".into() } else { format!("{v:.1} BPM") })];
            cells(ui, Form::Field, 2, |ui, i| _ = kit_knob(ui, ch, &mut both.borrow_mut(), list[i].0, list[i].1, list[i].2));
        });
        check(ui, &mut d.line.pick, "Keys pick patterns").on_hover_text("C3 plays pattern 1, the next key pattern 2, and so on");
    } else {
        title(ui, "Pattern");
        ui.horizontal_wrapped(|ui| {
            let mut now = slot;
            super::moves::numbers(ui, &mut now, PATTERNS, |i| d.beat(i).is_some_and(|b| !b.is_empty()));
            if now != slot {
                d.line.slot = (now + 1) as f32;
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Ready-made", |ui| {
                ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for r in drumkits::beats() {
                        if ui.button(&r.name).on_hover_text(&r.about).clicked() {
                            *d.beat_mut(slot) = r.made.clone();
                            d.line.mode = DrumMode::Pattern;
                            ui.close();
                        }
                    }
                });
            });
            let clip = Id::unique("beat clip");
            if ui.button("Copy").clicked() {
                let b = d.beat(slot).cloned().unwrap_or_default();
                ui.data_mut(|x| x.insert_temp(clip, b));
            }
            let kept = ui.data(|x| x.get_temp::<Beat>(clip));
            if ui.add_enabled(kept.is_some(), Button::new("Paste")).clicked()
                && let Some(b) = kept
            {
                *d.beat_mut(slot) = b;
            }
            if ui.button("Clear").clicked() {
                *d.beat_mut(slot) = Beat::default();
            }
            if ui.button("Write into the song").on_hover_text("Replaces this kit's notes in the open part of the song with this pattern, to change them there").clicked()
                && let Some(b) = d.beat(slot)
            {
                *ask = Some(Ask::Song(b.notes(&d.pads, steps)));
                d.line.mode = DrumMode::Pads;
            }
        });
    });
    if d.line.mode == DrumMode::Pads {
        let t = "The notes you draw play the pads. Pick \"Step pattern\" to let each long note play this pattern.";
        ui.add(Label::new(RichText::new(t).color(DIM)).wrap());
    }
    cards(ui, &[1.0], |ui, _| step_grid(ui, d, slot, picked, ask));
}

/// A row for each pad with a sound. A click sets a hit or takes it away, and dragging paints more.
fn step_grid(ui: &mut Ui, d: &mut Drums, slot: usize, picked: &mut usize, ask: &mut Option<Ask>) {
    let mut b = d.beat(slot).cloned().unwrap_or_default();
    let old = b.clone();
    let id = ui.scope_id();
    // The loudness of new hits, and what the drag under way does.
    let (mut vel, mut paint) = ui.data(|x| x.get_temp::<(f32, Option<bool>)>(id)).unwrap_or((0.8, None));
    ui.horizontal(|ui| {
        ui.label(RichText::new("Steps").color(DIM));
        let mut n = b.steps;
        if ui.add(DragValue::new(&mut n).range(1..=MAX_STEPS).speed(0.1)).changed() {
            b.resize(n);
        }
        ui.label(RichText::new("New hits").color(DIM));
        for (v, name) in [(0.45, "Soft"), (0.8, "Normal"), (1.0, "Hard")] {
            ui.selectable_value(&mut vel, v, name);
        }
        ui.label(RichText::new("A taller block is a louder hit. Right-click one for its exact loudness and rolls").size(12.0).color(DIM));
    });
    let steps = b.steps;
    let rows: Vec<usize> = (0..d.pads.len()).filter(|i| d.pads[*i].sounds() || b.row(*i).is_some()).rev().collect();
    let high = ((face::tall(ui, 0.0) - 20.0) / rows.len().max(1) as f32 - 3.0).clamp(20.0, 34.0);
    let kit = face::color(ui);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        let (down, pressed) = ui.input(|i| (i.pointer.primary_down() || i.pointer.primary_pressed(), i.pointer.primary_pressed()));
        if !down {
            paint = None;
        }
        let wide = ((ui.available_width() - 118.0) / steps as f32 - 3.0).max(8.0);
        for i in rows {
            let p = &d.pads[i];
            let now = *picked == i;
            let color = if now { ACCENT } else { p.color.map_or(kit, col) };
            ui.horizontal(|ui| {
                let name = Button::new(RichText::new(p.title(i)).color(if now { INK } else { TEXT })).truncate();
                if ui.add_sized([112.0, high], if now { name.fill(ACCENT) } else { name }).clicked() {
                    *picked = i;
                    *ask = Some(Ask::Hit(p.key, 0.8));
                }
                for s in 0..steps {
                    let (r, c) = ui.allocate_exact_size(vec2(wide, high), Sense::click());
                    let t = b.row(i).map_or(Tap::default(), |r| r[s]);
                    let on = t.vel > 0.0;
                    let q = ui.painter_at(r);
                    q.rect_filled(r, 0.0, if s / 4 % 2 == 0 { EDGE } else { RAISED });
                    if on {
                        q.rect_filled(r.with_min_y(r.bottom() - r.height() * (0.2 + 0.8 * t.vel)), 0.0, color);
                        if t.times > 1 {
                            q.text(r.center_bottom() - vec2(0.0, 2.0), Align2::CENTER_BOTTOM, t.times.to_string(), bold(12.0), INK);
                        }
                    }
                    corners(&q, r, PANEL);
                    let inside = ui.input(|x| x.pointer.interact_pos()).is_some_and(|q| r.contains(q)) && ui.rect_contains_pointer(r);
                    if down && inside && (pressed || paint.is_some()) {
                        let add = *paint.get_or_insert(!on);
                        if add != on {
                            b.row_mut(i)[s] = if add { Tap::on(vel) } else { Tap::default() };
                        }
                    }
                    c.context_menu(|ui| {
                        let mut t = t;
                        let mut v = t.vel * 100.0;
                        ui.horizontal(|ui| {
                            ui.label("Loudness");
                            if ui.add(DragValue::new(&mut v).range(0.0..=100.0).speed(0.3).max_decimals(0).suffix("%")).changed() {
                                t.vel = v / 100.0;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Quick hits in this step");
                            t.times = t.times.max(1);
                            ui.add(DragValue::new(&mut t.times).range(1..=8).speed(0.05));
                        });
                        if t.vel > 0.0 || on {
                            b.row_mut(i)[s] = t;
                        }
                    });
                }
            });
        }
    });
    ui.data_mut(|x| x.insert_temp(id, (vel, paint)));
    if b != old {
        *d.beat_mut(slot) = b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_is_a_knob() {
        let mut s = PadSound::default();
        for (k, _) in KNOBS {
            assert!(s.knob(k).is_some() && linkable(k), "{k}");
        }
    }
}
