//! The Drums instrument on the screen: the pads, and one tab at a time for the pad that is picked or for the kit.

use super::mixer;
use super::shared::{MOVES, Place, flow, links, movement, pick_knob, round, section};
use super::widgets::*;
use super::*;
use crate::drumkits;
use crate::drums::{Pad, *};
use crate::measured::Body;
use crate::motion::{Link, MAX_LINKS, Source};

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Sound,
    Samples,
    Pad,
    Movement,
    Beat,
    Kit,
    Effects,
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

fn level_db(v: f32) -> String {
    if v <= SILENT { "off".into() } else { dbs(v) }
}
fn cut_hz(v: f32) -> String {
    if v <= 20.0 { "off".into() } else { hz(v) }
}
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
fn part_color(p: Part) -> Color32 {
    let c = match p {
        Part::Kick => (190, 112, 98),
        Part::Snare => (186, 156, 84),
        Part::Hat => (92, 150, 145),
        Part::Cymbal => (112, 138, 184),
        Part::Tom => (172, 116, 146),
        Part::Other => (142, 146, 96),
    };
    Color32::from_rgb(c.0, c.1, c.2)
}
fn color_of(p: &Pad) -> Color32 {
    p.color.map_or_else(|| part_color(p.sound.part), col)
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
fn character(ui: &mut Ui, id: &str, c: &mut Character) {
    choose(ui, id, c, Character::ALL, Character::label);
}
const CHARACTER: &str = "Character: the kind of maths behind the sound. The knobs stay where they are.\nClean is exact, Warm is round like a valve amplifier, Vintage is grainy and drifts like an old drum machine, Aggressive is hard and bright";
fn all_of(ui: &mut Ui, id: &str, now: Option<Character>, mut set: impl FnMut(Character)) {
    ComboBox::from_id_salt(id).width(92.0).selected_text(now.map_or("Mixed", Character::label)).show_ui(ui, |ui| {
        for c in Character::ALL {
            if ui.selectable_label(now == Some(*c), c.label()).clicked() {
                set(*c);
            }
        }
    }).response.on_hover_text(CHARACTER);
}
/// One character for the whole kit.
pub fn all_character(ui: &mut Ui, d: &mut Drums) {
    let now = d.character();
    all_of(ui, "kit character", now, |c| d.set_character(c));
}

/// What a click on this page asks for that needs more than the instrument's settings.
enum Ask {
    Hit(u8, f32),
    Files(usize),
    Song(Vec<Note>),
}

impl App {
    pub fn drums(&mut self, ui: &mut Ui) {
        let ch = self.channel;
        let inserts: Vec<String> = self.project.inserts.iter().map(|i| i.name.clone()).collect();
        let steps = self.project.patterns[self.pattern].steps;
        let struck = self.shared.last_key.swap(u8::MAX, Relaxed);
        self.over_pad = None;
        let Some(Instrument::Drums(d)) = self.project.channels.get_mut(ch).map(|c| &mut c.instrument) else { return };
        let mut ask = None;
        let id = Id::unique("drums tab");
        let (mut tab, mut layer) = ui.data(|d| d.get_temp::<(Tab, usize)>(id)).unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            for (t, name, tip) in [
                (Tab::Sound, "Sound", "What the pad's sound is made of: tones, click, noise, a skin and a real drum"),
                (Tab::Samples, "Samples", "Sound files of your own on the pad, up to eight"),
                (Tab::Pad, "Pad", "How the pad is played: its key, what it cuts off, where it goes, repeats"),
                (Tab::Movement, "Movement", "What turns knobs by itself: wobbles, envelopes, macro knobs and links"),
                (Tab::Beat, "Beat", "Sixteen step patterns with a row for each pad"),
                (Tab::Kit, "Kit", "A fader for each kind of drum, and knobs for the whole kit"),
                (Tab::Effects, "Effects", "Echo, reverb and more on the whole kit"),
            ] {
                ui.selectable_value(&mut tab, t, name).on_hover_text(tip);
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Character of the kit").color(DIM));
            all_character(ui, d);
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
        let grid = matches!(tab, Tab::Sound | Tab::Samples | Tab::Pad);
        let wide = super::shared::roomy(ui);
        let samples = &self.samples;
        let (pad, learn, over) = (&mut self.pad, &mut self.learn, &mut self.over_pad);
        let slot = &mut self.slot;
        ui.push_id(("drums", tab as u8), |ui| {
            if grid {
                let mut content = |ui: &mut Ui, d: &mut Drums, i: usize, ask: &mut Option<Ask>| {
                    // Only a real change creates the pad.
                    let mut p = d.pads.get(i).cloned().unwrap_or_else(|| Pad::empty(i));
                    let old = p.clone();
                    ui.push_id(i, |ui| match tab {
                        Tab::Samples => files_of(ui, (ch, i), &mut p, &mut layer, samples, ask),
                        Tab::Pad => played(ui, (ch, i), &mut p, d, &inserts, learn),
                        _ => sound(ui, (ch, i), &mut p),
                    });
                    if p != old {
                        *d.pad_mut(i) = p;
                    }
                };
                if wide {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(316.0);
                            pads(ui, d, pad, 316.0, 46.0, &mut ask, over);
                        });
                        ui.vertical(|ui| content(ui, d, *pad, &mut ask));
                    });
                } else {
                    let seen = ui.clip_rect().right() - ui.cursor().left() - 10.0;
                    let w = ui.available_width().min(seen.max(240.0));
                    pads(ui, d, pad, w, 30.0, &mut ask, over);
                    content(ui, d, *pad, &mut ask);
                }
                return;
            }
            match tab {
                Tab::Movement => {
                    let place = Place { ch, head: "" };
                    movement(ui, place, &mut d.motion, "These turn the knob on every pad at once", |_| {}, |ui, i, k| pick_knob(ui, i, k, &[KNOBS, MOVES]));
                    let i = *pad;
                    let mut p = d.pads.get(i).cloned().unwrap_or_else(|| Pad::empty(i));
                    let old = p.links.len();
                    section(ui, &format!("Links of one pad: {}", p.title(i)), |ui| {
                        links(ui, &mut p.links, PAD_LINKS, "Or right-click a knob on the Sound tab", |ui, i, k| pick_knob(ui, i, k, &[KNOBS]));
                    });
                    if p.links.len() != old || d.pads.get(i).is_some_and(|q| q.links != p.links) {
                        d.pad_mut(i).links = p.links;
                    }
                }
                Tab::Beat => beat(ui, ch, d, pad, steps, &mut ask),
                Tab::Kit => kit(ui, ch, d),
                _ => {
                    mixer::chain(ui, &mut d.fx, slot, fits);
                    ui.separator();
                    ui.horizontal_wrapped(|ui| match d.fx.iter_mut().find(|s| s.id == *slot) {
                        Some(s) => {
                            if !s.on {
                                ui.set_opacity(0.5);
                            }
                            ui.push_id(s.id, |ui| mixer::effect(ui, Owner::Inner(ch, s.id), &mut s.effect, &inserts));
                        }
                        None => {
                            let t = "These effects belong to this kit. Pads that go to a mixer track of their own skip them.";
                            ui.label(RichText::new(t).color(DIM));
                        }
                    });
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(id, (tab, layer)));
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

/// The pads, sixteen at a time. A click plays the pad, louder further up.
fn pads(ui: &mut Ui, d: &mut Drums, picked: &mut usize, wide: f32, high: f32, ask: &mut Option<Ask>, over: &mut Option<usize>) {
    let bank = ui.scope_id().with("bank");
    let mut b = ui.data(|x| x.get_temp::<usize>(bank)).unwrap_or(*picked / 16);
    ui.horizontal(|ui| {
        for (i, name) in ["Pads 1 to 16", "17 to 32"].into_iter().enumerate() {
            if ui.selectable_label(b == i, name).clicked() {
                b = i;
            }
        }
        if ui.small_button("<").on_hover_text("The pad before it").clicked() {
            *picked = (*picked + PADS - 1) % PADS;
            b = *picked / 16;
        }
        if ui.small_button(">").on_hover_text("The next pad").clicked() {
            *picked = (*picked + 1) % PADS;
            b = *picked / 16;
        }
    });
    ui.data_mut(|x| x.insert_temp(bank, b));
    let gap = 3.0;
    let size = vec2((wide - gap * 3.0) / 4.0, high);
    let (all, _) = ui.allocate_exact_size(vec2(wide, (high + gap) * 4.0), Sense::hover());
    let pointer = ui.input(|i| i.pointer.latest_pos());
    let mut swap = None;
    for n in 0..16 {
        let i = b * 16 + n;
        let r = Rect::from_min_size(all.min + vec2((n % 4) as f32 * (size.x + gap), (n / 4) as f32 * (size.y + gap)), size);
        let c = ui.interact(r, ui.scope_id().with(("pad", i)), Sense::click_and_drag());
        let empty = Pad::empty(i);
        let p = d.pads.get(i).unwrap_or(&empty);
        let on = p.sounds();
        let fill = if on { color_of(p).gamma_multiply(if p.mute { 0.35 } else { 0.85 }) } else { EDGE };
        let q = ui.painter();
        q.rect_filled(r, 2.0, if c.hovered() { fill.lerp_to_gamma(TEXT, 0.12) } else { fill });
        if *picked == i {
            q.rect_stroke(r, 2.0, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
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
        let clip = ui.painter_at(r.shrink(3.0));
        let name = if on || !p.name.is_empty() { p.title(i) } else { (i + 1).to_string() };
        clip.text(r.left_top() + vec2(5.0, 4.0), Align2::LEFT_TOP, name, FontId::proportional(12.0), if on { TEXT } else { DIM });
        if high > 36.0 {
            clip.text(r.left_bottom() + vec2(5.0, -3.0), Align2::LEFT_BOTTOM, key_name(p.key), FontId::proportional(10.0), TEXT.gamma_multiply(0.65));
        }
        let mark = if p.solo { "S" } else if p.mute { "M" } else if p.layers.is_empty() { "" } else { "~" };
        clip.text(r.right_bottom() + vec2(-5.0, -3.0), Align2::RIGHT_BOTTOM, mark, FontId::proportional(11.0), TEXT);
        if c.secondary_clicked() {
            *picked = i;
        }
        if c.drag_started() {
            c.dnd_set_drag_payload(i);
        }
        if let Some(from) = c.dnd_release_payload::<usize>().filter(|f| **f != i) {
            swap = Some((*from, i));
        }
        c.context_menu(|ui| pad_menu(ui, d, i));
        c.on_hover_text("Click to play it, harder further up. Right-click for ready-made drums, copy and more.\nDrag it onto another pad to swap the two. Drop a sound file here to add it");
    }
    if let Some((a, z)) = swap {
        d.pad_mut(a.max(z));
        d.pads.swap(a, z);
        // Each place keeps its key, so that songs play the new sound where the old one was.
        let (x, y) = (d.pads[a].key, d.pads[z].key);
        (d.pads[a].key, d.pads[z].key) = (y, x);
        *picked = z;
    }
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
        ui.checkbox(&mut p.mute, "Mute");
        ui.checkbox(&mut p.solo, "Solo");
        ui.horizontal(|ui| {
            for c in PALETTE {
                let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                ui.painter().rect_filled(r, 3.0, col(c));
                if resp.clicked() {
                    p.color = Some(c);
                }
            }
        });
        if p.color.is_some() && ui.button("The color of its kind").clicked() {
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

/// The layers a pad's sound is made of: which knob is its loudness, its name, and what it is good for.
const PARTS: [(&str, &str, &str); 6] = [
    ("tone_level", "Tone", "A tone that slides from one pitch to another: the body of a kick, a tom or a snare"),
    ("second_level", "Second tone", "Another tone beside it, for the skin of a snare or for bells"),
    ("click_level", "Click", "A few thousandths of a second at the start, which cuts through a busy song"),
    ("noise_level", "Noise and metal", "Hiss for snares, claps and hi-hats, or six clashing waves for the metal of a drum machine"),
    ("skin_level", "Skin", "A drum skin or plate worked out from how it really moves"),
    ("real_level", "Real drum", "A drum rebuilt from measurements of a real one"),
];
/// The knobs of a layer, unless it is off.
fn part_of(ui: &mut Ui, at: (usize, usize), p: &mut Pad, level: &str, add: impl FnOnce(&mut Ui, &mut Pad)) {
    let title = PARTS.iter().find(|x| x.0 == level).map_or("", |x| x.1);
    if p.sound.knob(level).is_some_and(|k| *k.0 > SILENT) {
        section(ui, title, |ui| {
            knob(ui, at, p, level, "Level", level_db);
            add(ui, p);
        });
    }
}

fn sound(ui: &mut Ui, at: (usize, usize), p: &mut Pad) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(p.title(at.1)).size(15.0).strong());
        ui.menu_button("Ready-made drum", |ui| ready_menu(ui, |r| p.load(r)));
        ui.label(RichText::new("Character").color(DIM));
        all_of(ui, "pad character", p.character(), |c| p.set_character(c));
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Made of").color(DIM));
        for (level, name, tip) in PARTS {
            let Some((v, _)) = p.sound.knob(level) else { continue };
            let mut on = *v > SILENT;
            if ui.toggle_value(&mut on, name).on_hover_text(tip).changed() {
                *v = if on { -3.0 } else { SILENT };
            }
        }
    });
    flow(ui, |ui| {
        part_of(ui, at, p, "tone_level", |ui, p| {
            choose(ui, "wave", &mut p.sound.tone_wave, ToneWave::ALL, ToneWave::label);
            for (n, l, f) in [
                ("pitch_start", "Starts at", hz as fn(f32) -> String),
                ("pitch_end", "Settles at", hz),
                ("pitch_time", "Slide", secs),
                ("pitch_curve", "Slide shape", pct),
                ("tone_attack", "Fade-in", secs),
                ("tone_hold", "Hold", secs),
                ("tone_decay", "Decay", secs),
                ("tone_curve", "Shape", pct),
                ("harmonics", "Overtones", |v| format!("{:+.0}%", v * 100.0)),
                ("tone_phase", "Phase", pct),
                ("tone_delay", "Later by", secs),
                ("boost", "Low boost", dbs),
            ] {
                knob(ui, at, p, n, l, f);
            }
        });
        part_of(ui, at, p, "second_level", |ui, p| {
            for (n, l, f) in [
                ("second_ratio", "Pitch", times as fn(f32) -> String),
                ("second_slide", "Slides", pct),
                ("second_time", "Slide time", times),
                ("second_attack", "Fade-in", secs),
                ("second_decay", "Decay", secs),
                ("second_phase", "Phase", pct),
                ("ring_mod", "Ring", pct),
            ] {
                knob(ui, at, p, n, l, f);
            }
        });
        part_of(ui, at, p, "click_level", |ui, p| {
            for (n, l, f) in [
                ("click_noise", "Noise", pct as fn(f32) -> String),
                ("click_freq", "Pitch", hz),
                ("click_decay", "Decay", secs),
                ("click_low_cut", "Low cut", cut_hz),
            ] {
                knob(ui, at, p, n, l, f);
            }
        });
        part_of(ui, at, p, "noise_level", |ui, p| {
            for (n, l, f) in [
                ("metal", "Metal", pct as fn(f32) -> String),
                ("metal_pitch", "Metal pitch", times),
                ("noise_low_cut", "Low cut", hz),
                ("noise_low_ring", "Low cut ring", pct),
                ("noise_high_cut", "High cut", top_hz),
                ("noise_attack", "Fade-in", secs),
                ("noise_hold", "Hold", secs),
                ("noise_decay", "Decay", secs),
                ("noise_curve", "Shape", pct),
                ("noise_sweep", "Sweep", octaves),
                ("noise_sweep_time", "Sweep time", secs),
                ("noise_delay", "Later by", secs),
            ] {
                knob(ui, at, p, n, l, f);
            }
            let r = knob(ui, at, p, "claps", "Hands", count);
            round(r, &mut p.sound.claps);
            knob(ui, at, p, "clap_gap", "Hands apart", secs);
            ui.checkbox(&mut p.sound.noise_same, "Same each time").on_hover_text("Exactly the same noise on every hit, as from a machine");
        });
        part_of(ui, at, p, "skin_level", |ui, p| {
            for (n, l, f) in [
                ("skin_pitch", "Pitch", hz as fn(f32) -> String),
                ("skin_decay", "Ring", secs),
                ("tension", "Tension", semis),
                ("material", "Material", pct),
                ("skin_shape", "Round / square", pct),
                ("mallet", "Stick", pct),
                ("hit_spot", "Hit at", pct),
            ] {
                knob(ui, at, p, n, l, f);
            }
        });
        part_of(ui, at, p, "real_level", |ui, p| {
            let now = p.sound.real;
            ComboBox::from_id_salt("real").width(104.0).selected_text(real_name(now)).show_ui(ui, |ui| {
                for b in Body::all().filter(|b| !b.pitched()) {
                    ui.selectable_value(&mut p.sound.real, b, real_name(b));
                }
            });
            for (n, l, f) in [
                ("real_tune", "Pitch", semis as fn(f32) -> String),
                ("real_ring", "Ring", times),
                ("real_tone", "Brightness", pct),
                ("real_damp", "Muted", pct),
                ("real_knock", "Stick", times),
            ] {
                knob(ui, at, p, n, l, f);
            }
        });
        section(ui, "Filter", |ui| {
            ui.vertical(|ui| {
                choose(ui, "filter", &mut p.sound.filter, crate::bass::BassFilter::ALL, crate::bass::BassFilter::label);
                character(ui, "filter character", &mut p.sound.filter_character);
            });
            for (n, l, f) in [
                ("cutoff", "Cutoff", top_hz as fn(f32) -> String),
                ("resonance", "Resonance", pct),
                ("open", "Opens by", octaves),
                ("open_decay", "Closes in", secs),
                ("vel_open", "Velocity", octaves),
                ("low_cut", "Low cut", cut_hz),
                ("low_cut_ring", "Low cut ring", pct),
            ] {
                knob(ui, at, p, n, l, f);
            }
        });
        section(ui, "Tone knobs", |ui| {
            for (n, l, f) in [
                ("bass", "Bass", dbs as fn(f32) -> String),
                ("middle", "Middle", dbs),
                ("middle_freq", "Middle at", hz),
                ("middle_width", "Middle width", octaves),
                ("treble", "Treble", dbs),
            ] {
                knob(ui, at, p, n, l, f);
            }
        });
        section(ui, "Distortion and low quality", |ui| {
            character(ui, "drive character", &mut p.sound.drive_character);
            knob(ui, at, p, "drive", "Drive", dbs);
            knob(ui, at, p, "bits", "Bits", bits);
            knob(ui, at, p, "sample_rate", "Rate", rate);
        });
        section(ui, "The whole pad", |ui| {
            for (n, l, f) in [
                ("tune", "Pitch", semis as fn(f32) -> String),
                ("attack", "Fade-in", secs),
                ("length", "Length", as_long),
                ("release", "Fade-out", secs),
                ("width", "Width", pct),
                ("pan", "Pan", pan),
                ("level", "Level", dbs),
            ] {
                knob(ui, at, p, n, l, f);
            }
            ui.vertical(|ui| {
                ui.label(RichText::new("Tones and noise").size(11.0).color(DIM));
                character(ui, "sound character", &mut p.sound.sound_character);
            });
        });
    });
}

/// The wave of a sample, with what is left out in the dark.
fn picture(ui: &mut Ui, s: Option<&Result<Arc<Sample>, String>>, l: &Layer) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(420.0), 56.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 0.0, EDGE);
    let s = match s {
        Some(Ok(s)) if !s.frames.is_empty() => s,
        Some(Err(e)) => {
            p.text(r.center(), Align2::CENTER_CENTER, e, FontId::proportional(11.0), RED);
            return;
        }
        _ => return,
    };
    let (n, w) = (s.frames.len(), r.width() as usize);
    let (lo, hi) = (l.start.min(l.end), l.start.max(l.end));
    for x in 0..w {
        let (a, b) = (x * n / w, ((x + 1) * n / w).max(x * n / w + 1).min(n));
        // Enough of them to see the shape, however long the file.
        let top = (a..b).step_by(((b - a) / 24).max(1)).map(|i| s.frames[i][0].abs().max(s.frames[i][1].abs())).fold(0.0, f32::max);
        let t = x as f32 / w as f32;
        let h = (top * 27.0).clamp(0.5, 27.0);
        let c = if (lo..=hi).contains(&t) { ACCENT } else { LINE_BAR };
        p.vline(r.left() + x as f32, r.center().y - h..=r.center().y + h, Stroke::new(1.0, c));
    }
}

fn files_of(ui: &mut Ui, at: (usize, usize), p: &mut Pad, picked: &mut usize, samples: &HashMap<String, Result<Arc<Sample>, String>>, ask: &mut Option<Ask>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(p.title(at.1)).size(15.0).strong());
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
    if p.layers.is_empty() {
        let t = "No sound files on this pad. They can play alone or together with what the Sound tab makes.";
        ui.add(Label::new(RichText::new(t).color(DIM)).wrap());
        return;
    }
    *picked = (*picked).min(p.layers.len() - 1);
    let (mut act, last) = (None, p.layers.len() - 1);
    for (i, l) in p.layers.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut l.on, "").on_hover_text("On or off");
                let name = Path::new(&l.path).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if ui.add_sized([150.0, 20.0], Button::selectable(*picked == i, name).truncate()).on_hover_text(&l.path).clicked() {
                    *picked = i;
                }
                // Which hits it answers.
                let (r, _) = ui.allocate_exact_size(vec2(70.0, 12.0), Sense::hover());
                ui.painter().rect_filled(r, 0.0, EDGE);
                let x = |v: f32| r.left() + v * r.width();
                ui.painter().rect_filled(Rect::from_x_y_ranges(x(l.low_vel)..=x(l.high_vel), r.y_range()), 0.0, DIM);
                for (t, tip, on, a) in [("^", "Move up", i > 0, 0), ("v", "Move down", i < last, 1), ("x", "Remove", true, 2)] {
                    if ui.add_enabled(on, Button::new(t).small()).on_hover_text(tip).clicked() {
                        act = Some((i, a));
                    }
                }
            });
        });
    }
    match act {
        Some((i, 0)) => p.layers.swap(i, i - 1),
        Some((i, 1)) => p.layers.swap(i, i + 1),
        Some((i, _)) => drop(p.layers.remove(i)),
        None => {}
    }
    let i = (*picked).min(p.layers.len().max(1) - 1);
    if let Some(mut l) = p.layers.get(i).cloned() {
        picture(ui, samples.get(&l.path), &l);
        flow(ui, |ui| {
            section(ui, "This sample", |ui| {
                let start = Layer::default();
                let mut turn = |ui: &mut Ui, n: &str, label: &str, f: fn(f32) -> String| {
                    let full = format!("pad{}.layer{}.{n}", at.1 + 1, i + 1);
                    let first = start.clone().knob(n).map_or(0.0, |k| *k.0);
                    let Some((v, r)) = l.knob(n) else { return };
                    let k = Knob::new(v, r.lo..=r.hi, first, label).auto(Owner::Channel(at.0), &full).fmt(f);
                    ui.add(if r.log { k.log() } else { k });
                };
                for (n, label, f) in [
                    ("level", "Level", level_db as fn(f32) -> String),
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
                ] {
                    turn(ui, n, label, f);
                }
                ui.checkbox(&mut l.reverse, "Backwards");
            });
            section(ui, "All samples of the pad", |ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("When several fit").size(11.0).color(DIM));
                    choose(ui, "pick", &mut p.sound.samples, Pick::ALL, Pick::label);
                });
                knob(ui, at, p, "samples_level", "Level", level_db);
                knob(ui, at, p, "samples_tune", "Pitch", semis);
                knob(ui, at, p, "samples_delay", "Later by", secs);
            });
        });
        p.layers[i] = l;
    }
}

fn route(ui: &mut Ui, id: &str, none: &str, to: &mut Option<usize>, inserts: &[String]) {
    let name = |i: usize| format!("{i}  {}", inserts.get(i).map_or("", |s| s));
    ComboBox::from_id_salt(id).width(118.0).selected_text(to.map_or(none.to_string(), name)).show_ui(ui, |ui| {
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
    flow(ui, |ui| {
        section(ui, "This pad", |ui| {
            Grid::new("pad").num_columns(2).spacing(vec2(8.0, 4.0)).show(ui, |ui| {
                ui.label("Name");
                ui.add(TextEdit::singleline(&mut p.name).hint_text(format!("Pad {}", at.1 + 1)).desired_width(116.0).char_limit(32));
                ui.end_row();
                ui.label("Kind").on_hover_text("Which fader of the kit moves it. A bass can make room for the pads marked Kick");
                choose(ui, "part", &mut p.sound.part, Part::ALL, Part::label);
                ui.end_row();
                ui.label("Key");
                ui.horizontal(|ui| {
                    let k = DragValue::new(&mut p.key).range(0..=127).speed(0.1);
                    ui.add(k.custom_formatter(|v, _| key_name(v as u8)).custom_parser(|t| {
                        crate::tools::parse_key(Some(&serde_json::Value::from(t))).ok().map(f64::from).or_else(|| t.parse().ok())
                    }));
                    ui.toggle_value(learn, "Learn").on_hover_text("Then press a key on the keyboard you play");
                });
                ui.end_row();
                ui.label("");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut p.mute, "Mute");
                    ui.checkbox(&mut p.solo, "Solo");
                });
                ui.end_row();
            });
        });
        section(ui, "How it stops", |ui| {
            Grid::new("cuts").num_columns(2).spacing(vec2(8.0, 4.0)).show(ui, |ui| {
                ui.label("Cuts off group").on_hover_text("Hitting this pad stops the pads that are cut by the same number");
                group(ui, &mut p.cuts);
                ui.end_row();
                ui.label("Is cut by group").on_hover_text("An open hi-hat with the number of the closed one stops when that is hit");
                group(ui, &mut p.cut_by);
                ui.end_row();
                ui.checkbox(&mut p.sound.overlap, "Rings on").on_hover_text("Earlier hits of this pad go on under new ones");
                ui.checkbox(&mut p.sound.gate, "Stops with the note").on_hover_text("Otherwise it rings for as long as the drum does");
                ui.end_row();
            });
        });
        section(ui, "Where it goes", |ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Mixer track").size(11.0).color(DIM)).on_hover_text("A track of its own skips the effects of the kit");
                route(ui, "out", "With the kit", &mut p.output, inserts);
                ui.label(RichText::new("Also to").size(11.0).color(DIM)).on_hover_text("A copy for a shared effect, such as a reverb");
                route(ui, "send", "Nowhere", &mut p.send_to, inserts);
            });
            knob(ui, at, p, "send", "Send", level_db);
            knob(ui, at, p, "pan", "Pan", pan);
            knob(ui, at, p, "level", "Level", dbs);
        });
        section(ui, "Repeats", |ui| {
            let r = knob(ui, at, p, "repeats", "Hits", count);
            round(r, &mut p.sound.repeats);
            knob(ui, at, p, "repeat_rate", "Speed", a_second);
            knob(ui, at, p, "repeat_fade", "Softer by", pct);
            knob(ui, at, p, "delay", "Later by", secs);
        });
        section(ui, "Feel", |ui| {
            knob(ui, at, p, "velocity", "Velocity", pct);
            knob(ui, at, p, "human", "Human", pct);
        });
        section(ui, "Morph into another pad", |ui| {
            knob(ui, at, p, "morph", "Amount", pct);
            let name = |i: usize| d.pads.get(i).map_or(format!("Pad {}", i + 1), |p| p.title(i));
            ComboBox::from_id_salt("morph").width(110.0).selected_text(p.morph_to.map_or("Nothing".into(), name)).show_ui(ui, |ui| {
                ui.selectable_value(&mut p.morph_to, None, "Nothing");
                for i in (0..d.pads.len()).filter(|i| *i != at.1) {
                    ui.selectable_value(&mut p.morph_to, Some(i), name(i));
                }
            });
        });
    });
}

/// A knob of the kit or of how the pattern plays.
fn kit_knob(ui: &mut Ui, ch: usize, d: &mut Drums, name: &str, label: &str, fmt: fn(f32) -> String) -> Response {
    let start = Drums::default().knob(name).map_or(0.0, |k| *k.0);
    let Some((v, r)) = d.knob(name) else { return ui.label(name) };
    let k = Knob::new(v, r.lo..=r.hi, start, label).auto(Owner::Channel(ch), name).fmt(fmt);
    ui.add(if r.log { k.log() } else { k })
}

fn kit(ui: &mut Ui, ch: usize, d: &mut Drums) {
    flow(ui, |ui| {
        section(ui, "Loudness of each kind", |ui| {
            for (n, l) in [("kicks", "Kicks"), ("snares", "Snares"), ("hats", "Hi-hats"), ("cymbals", "Cymbals"), ("toms", "Toms"), ("others", "The rest")] {
                kit_knob(ui, ch, d, n, l, level_db);
            }
        });
        section(ui, "Every pad at once", |ui| {
            for (n, l, f) in [
                ("tune", "Pitch", semis as fn(f32) -> String),
                ("decay", "Length", times),
                ("tone", "Dark / bright", dbs),
                ("drive", "Drive", dbs),
                ("human", "Human", pct),
                ("level", "Level", dbs),
            ] {
                kit_knob(ui, ch, d, n, l, f);
            }
        });
        section(ui, "Limiter", |ui| {
            ui.checkbox(&mut d.sound.limit, "On").on_hover_text("Holds back the loudest moments, so that the kit stays below -1 dB");
            ui.add_enabled_ui(d.sound.limit, |ui| {
                kit_knob(ui, ch, d, "limit_gain", "Push", dbs);
                kit_knob(ui, ch, d, "limit_release", "Lets go in", secs);
            });
        });
    });
}

fn beat(ui: &mut Ui, ch: usize, d: &mut Drums, picked: &mut usize, steps: u32, ask: &mut Option<Ask>) {
    let slot = d.slot();
    flow(ui, |ui| {
        section(ui, "What plays", |ui| {
            choose(ui, "mode", &mut d.line.mode, DrumMode::ALL, DrumMode::label);
            choose(ui, "speed", &mut d.line.speed, crate::bass::Speed::ALL, crate::bass::Speed::label);
            kit_knob(ui, ch, d, "line.swing", "Swing", pct);
            kit_knob(ui, ch, d, "line.own_tempo", "Own tempo", |v| if v < 40.0 { "song's".into() } else { format!("{v:.1} BPM") });
            ui.checkbox(&mut d.line.pick, "Keys pick patterns").on_hover_text("C3 plays pattern 1, the next key pattern 2, and so on");
        });
        section(ui, "Pattern", |ui| {
            for i in 0..PATTERNS {
                let filled = d.beat(i).is_some_and(|b| !b.is_empty());
                let t = RichText::new((i + 1).to_string()).color(if slot == i { INK } else if filled { TEXT } else { DIM });
                let fill = if slot == i { ACCENT } else { RAISED };
                if ui.add(Button::new(t).fill(fill).min_size(vec2(20.0, 20.0))).clicked() {
                    d.line.slot = (i + 1) as f32;
                }
            }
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
            ui.menu_button("...", |ui| {
                let clip = Id::unique("beat clip");
                if ui.button("Clear").clicked() {
                    *d.beat_mut(slot) = Beat::default();
                }
                if ui.button("Copy").clicked() {
                    let b = d.beat(slot).cloned().unwrap_or_default();
                    ui.data_mut(|x| x.insert_temp(clip, b));
                }
                if let Some(b) = ui.data(|x| x.get_temp::<Beat>(clip))
                    && ui.button("Paste").clicked()
                {
                    *d.beat_mut(slot) = b;
                }
                if ui.button("Write it into the song as notes").on_hover_text("Replaces this kit's notes in the open part of the song, to change them there").clicked()
                    && let Some(b) = d.beat(slot)
                {
                    *ask = Some(Ask::Song(b.notes(&d.pads, steps)));
                    d.line.mode = DrumMode::Pads;
                }
            });
        });
    });
    if d.line.mode == DrumMode::Pads {
        let t = "The notes you draw play the pads. Pick \"Step pattern\" to let each long note play this pattern.";
        ui.add(Label::new(RichText::new(t).color(DIM)).wrap());
    }
    step_grid(ui, d, slot, picked, ask);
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
        ui.label(RichText::new("Right-click a hit for its exact loudness and rolls").size(11.0).color(DIM));
    });
    let steps = b.steps;
    ScrollArea::horizontal().id_salt("steps").show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        let (down, pressed) = ui.input(|i| (i.pointer.primary_down() || i.pointer.primary_pressed(), i.pointer.primary_pressed()));
        if !down {
            paint = None;
        }
        let wide = ((ui.available_width() - 116.0) / steps as f32 - 2.0).clamp(14.0, 34.0);
        for i in 0..d.pads.len() {
            let p = &d.pads[i];
            if !p.sounds() && b.row(i).is_none() {
                continue;
            }
            let color = color_of(p);
            ui.horizontal(|ui| {
                let name = Button::selectable(*picked == i, p.title(i)).truncate();
                if ui.add_sized([110.0, 20.0], name).clicked() {
                    *picked = i;
                    *ask = Some(Ask::Hit(p.key, 0.8));
                }
                for s in 0..steps {
                    let (r, c) = ui.allocate_exact_size(vec2(wide, 20.0), Sense::click());
                    let t = b.row(i).map_or(Tap::default(), |r| r[s]);
                    let on = t.vel > 0.0;
                    let base = if s / 4 % 2 == 0 { RAISED } else { LINE };
                    let q = ui.painter();
                    q.rect_filled(r, 2.0, base);
                    if on {
                        let h = (r.height() - 2.0) * (0.25 + 0.75 * t.vel);
                        let bar = Rect::from_min_max(pos2(r.left() + 1.0, r.bottom() - 1.0 - h), r.max - vec2(1.0, 1.0));
                        q.rect_filled(bar, 1.0, color.lerp_to_gamma(TEXT, 0.35 * t.vel));
                        if t.times > 1 {
                            q.text(r.center(), Align2::CENTER_CENTER, t.times.to_string(), FontId::proportional(11.0), TEXT);
                        }
                    }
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
