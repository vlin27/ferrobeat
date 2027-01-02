//! The panels under and beside the timeline: the notes, effects and sound of the chosen track, and
//! what can be added to the song.

use super::browser::Tab;
use super::widgets::*;
use super::*;
use crate::genre_sounds::{self, INSIDE};
use crate::presets;

const MINE: &str = "My sounds";
const KITS: &str = "Drum kits";
const GENRES: &str = "By genre";

/// The kits as sounds, to list them. Each stands for several channels.
fn kit_list() -> &'static [presets::Preset] {
    static ALL: std::sync::OnceLock<Vec<presets::Preset>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let of = |k: presets::Kit| presets::Preset {
            name: k.name.into(),
            group: KITS.into(),
            about: k.about.into(),
            instrument: k.parts[0].1.clone(),
            mono: false,
            glide: 0.0,
        };
        presets::kits().into_iter().map(of).collect()
    })
}

/// The sounds of one family that one plugin plays.
#[derive(Clone)]
struct Family<'a> {
    name: String,
    /// Its name after those of the families it lies in.
    path: String,
    /// The subgenres and moods of a genre.
    inner: Vec<Family<'a>>,
    sounds: Vec<&'a presets::Preset>,
}
impl Family<'_> {
    fn new(path: &str) -> Self {
        let name = path.rsplit(INSIDE).next().unwrap_or(path).into();
        Family { name, path: path.into(), inner: vec![], sounds: vec![] }
    }
}
/// A plugin and all its sounds.
#[derive(Clone)]
struct Maker<'a> {
    name: String,
    /// What kind of instrument it is, for the plugins of Ferrobeat.
    kind: Option<std::mem::Discriminant<Instrument>>,
    about: &'static str,
    /// Its mark, and its own color if it is a large one.
    face: Option<face::Face>,
    large: bool,
    families: Vec<Family<'a>>,
}
impl<'a> Maker<'a> {
    fn add(&mut self, family: &str, p: &'a presets::Preset) {
        fn put<'a>(list: &mut Vec<Family<'a>>, family: &str, from: usize, p: &'a presets::Preset) {
            let end = family[from..].find(INSIDE).map(|i| from + i);
            let path = &family[..end.unwrap_or(family.len())];
            let at = list.iter().position(|f| f.path == path).unwrap_or_else(|| {
                list.push(Family::new(path));
                list.len() - 1
            });
            match end {
                Some(e) => put(&mut list[at].inner, family, e + INSIDE.len(), p),
                None => list[at].sounds.push(p),
            }
        }
        put(&mut self.families, family, 0, p);
    }
}
/// What a search leaves of a family.
struct Found<'f, 'a> {
    family: &'f Family<'a>,
    inner: Vec<Found<'f, 'a>>,
    sounds: Vec<&'a presets::Preset>,
    /// How many sounds there are, with those of the families inside it.
    count: usize,
    /// Whether one of them is on the chosen track.
    has: bool,
}
/// The families with sounds that fit the search. The name of a family finds all of it.
fn search<'f, 'a>(list: &'f [Family<'a>], q: &str, all: bool, now: &str) -> Vec<Found<'f, 'a>> {
    let one = |f: &'f Family<'a>| {
        let all = all || begins(&f.name, q);
        let inner = search(&f.inner, q, all, now);
        let sounds: Vec<_> = f.sounds.iter().copied().filter(|p| all || p.name.to_lowercase().contains(q)).collect();
        let count = sounds.len() + inner.iter().map(|x| x.count).sum::<usize>();
        let has = !now.is_empty() && sounds.iter().any(|p| p.name == now) || inner.iter().any(|x| x.has);
        Found { family: f, inner, sounds, count, has }
    };
    list.iter().map(one).filter(|f| f.count > 0).collect()
}
/// A line under a plugin: a family that opens, or a sound. The number is how many families it lies in.
enum Line<'f, 'a> {
    Family(&'f Found<'f, 'a>, bool, usize),
    Sound(&'f Family<'a>, &'a presets::Preset, usize),
}
/// The lines to show. `family` is the open one, and `all` opens every one.
fn lines<'f, 'a>(list: &'f [Found<'f, 'a>], family: &str, all: bool, depth: usize, to: &mut Vec<Line<'f, 'a>>) {
    for f in list {
        let path = &f.family.path;
        let open = all || family.strip_prefix(path.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with(INSIDE));
        to.push(Line::Family(f, open, depth));
        if open {
            lines(&f.inner, family, all, depth + 1, to);
            to.extend(f.sounds.iter().map(|s| Line::Sound(f.family, s, depth)));
        }
    }
}
/// A family without the plugin in front of it: "Bass: wobble" is "Wobble" when it stands under Bass. The genres lie
/// together in a family of their own.
fn family_name(group: &str) -> String {
    match group.split_once(": ") {
        Some((_, rest)) if genre_sounds::is_genre(group) => return format!("{GENRES}{INSIDE}{rest}"),
        _ => {}
    }
    match group.split_once(": ") {
        Some((_, rest)) => {
            let mut c = rest.chars();
            c.next().map_or(String::new(), |a| a.to_uppercase().chain(c).collect())
        }
        None => group.into(),
    }
}
/// Whether a word of a name begins like this, so that "piano" finds "Pianos" but not "Amapiano".
fn begins(name: &str, q: &str) -> bool {
    let name = name.to_lowercase();
    name.match_indices(q).any(|(i, _)| !name[..i].ends_with(char::is_alphanumeric))
}
/// The mark of the plugin that an instrument is. The small ones borrow that of the large one nearest to them.
fn face_of(i: &Instrument) -> Option<face::Face> {
    Some(match i {
        Instrument::Bass(_) => face::BASS,
        Instrument::Synth(_) | Instrument::SuperSynth(_) | Instrument::Fm(_) => face::SYNTH,
        Instrument::Drums(_) | Instrument::Drum(_) => face::DRUMS,
        Instrument::SuperSampler(_) | Instrument::Sampler(_) => face::SAMPLER,
        Instrument::StringsKeys(_) | Instrument::Pluck(_) | Instrument::Struck(_) | Instrument::Held(_) | Instrument::Organ(_) => face::STRINGS,
        Instrument::Plugin(_) => return None,
    })
}
/// All sounds of Ferrobeat by the plugin that plays them, in the order of the list of plugins. Each stands in one place only.
fn sorted() -> Vec<Maker<'static>> {
    let mut list = vec![];
    for (name, about, i) in open::own_instruments() {
        list.push(Maker { name: name.into(), kind: Some(std::mem::discriminant(&i)), about, face: face_of(&i), large: i.is_large(), families: vec![] });
        if i.is_drums() {
            let about = "Kits that lie on several channels, one for each drum, so that each has steps and a volume of its own";
            let mut kits = Maker { name: KITS.into(), kind: None, about, face: Some(face::DRUMS), large: false, families: vec![] };
            kit_list().iter().for_each(|k| kits.add(KITS, k));
            list.push(kits);
        }
    }
    for p in presets::all() {
        let at = maker_of(&mut list, &p.instrument);
        list[at].add(&family_name(&p.group), p);
    }
    list
}
fn maker_of(list: &mut Vec<Maker>, i: &Instrument) -> usize {
    let other = matches!(i, Instrument::Plugin(_));
    let (name, kind) = (open::plugin_name(i), (!other).then(|| std::mem::discriminant(i)));
    list.iter().position(|m| if other { m.kind.is_none() && m.name == name } else { m.kind == kind }).unwrap_or_else(|| {
        // Plugins from other makers, and the small sampler, are there only if the person kept a sound of them.
        let about = if other { "A plugin from another maker" } else { "Plays one recording" };
        list.push(Maker { name: name.into(), kind, about, face: face_of(i), large: false, families: vec![] });
        list.len() - 1
    })
}
/// The sounds sorted, the person's own first in each plugin. Those of Ferrobeat stay the same, so they are sorted only once.
fn makers(own: &[presets::Preset]) -> Vec<Maker<'_>> {
    static ALL: std::sync::OnceLock<Vec<Maker<'static>>> = std::sync::OnceLock::new();
    let mut list: Vec<Maker> = ALL.get_or_init(sorted).clone();
    for p in own {
        let at = maker_of(&mut list, &p.instrument);
        let m = &mut list[at];
        if m.families.first().is_none_or(|f| f.name != MINE) {
            m.families.insert(0, Family::new(MINE));
        }
        m.families[0].sounds.push(p);
    }
    list
}
/// Text on one line that ends in dots where there is no more room.
fn short(p: &Painter, text: &str, font: FontId, c: Color32, wide: f32) -> Arc<Galley> {
    let mut job = epaint::text::LayoutJob::simple_singleline(text.into(), font, c);
    job.wrap = epaint::text::TextWrapping::truncate_at_width(wide.max(10.0));
    p.layout_job(job)
}
/// How far a line moves to the right for each family it lies in.
const INDENT: f32 = 12.0;
/// A line of the sounds that opens and closes: a plugin with its mark, or a family under it, which can lie in others.
fn fold(ui: &mut Ui, name: &str, count: usize, open: bool, has: bool, maker: Option<&Maker>, depth: usize) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), if maker.is_some() { 26.0 } else { 22.0 }), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let p = ui.painter_at(r);
    if resp.hovered() {
        p.rect_filled(r, 4.0, HOVER);
    }
    let c = pos2(r.left() + if maker.is_some() { 9.0 } else { 37.0 + depth as f32 * INDENT }, r.center().y);
    let tri = if open {
        vec![c + vec2(-3.5, -2.0), c + vec2(3.5, -2.0), c + vec2(0.0, 2.5)]
    } else {
        vec![c + vec2(-2.0, -3.5), c + vec2(2.5, 0.0), c + vec2(-2.0, 3.5)]
    };
    p.add(Shape::convex_polygon(tri, if has { TEXT } else { DIM }, Stroke::NONE));
    let mut left = c.x + 9.0;
    if let Some(m) = maker {
        let b = Rect::from_center_size(pos2(c.x + 19.0, c.y), vec2(18.0, 18.0));
        let (fill, ink) = (m.face.filter(|_| m.large).map_or(RAISED, |f| f.color), if m.large { INK } else { TEXT });
        p.rect_filled(b, 4.0, fill);
        icons::icon(&p, b, m.face.map_or(icons::PLUS, |f| f.mark), 24.0, 13.0, ink);
        left = b.right() + 7.0;
    }
    let n = p.text(pos2(r.right() - 6.0, c.y), Align2::RIGHT_CENTER, count, FontId::proportional(11.5), DIM);
    let font = if has || maker.is_some() { bold(13.0) } else { FontId::proportional(13.0) };
    let text = short(&p, name, font, TEXT, n.left() - 6.0 - left);
    let cut = text.elided;
    p.galley(pos2(left, c.y - text.size().y / 2.0), text, TEXT);
    if cut { resp.on_hover_text(name) } else { resp }
}

/// A panel's bar of tabs and tools.
fn bar(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let r = Frame::new().fill(BAR_FILL).inner_margin(Margin::symmetric(6, 3)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        // Never wrap: a second row would shift what is under the mouse in mid-click.
        ui.horizontal(|ui| {
            ui.set_height(22.0);
            add(ui);
        });
    });
    let r = r.response.rect;
    ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, EDGE));
}

/// The room around a panel: left, right, top and bottom.
fn around(left: i8, right: i8, top: i8, bottom: i8) -> Frame {
    Frame::new().fill(BASE).inner_margin(Margin { left, right, top, bottom })
}

impl App {
    /// How large the person left a panel.
    fn size_of(&self, name: &str, usual: f32) -> f32 {
        self.settings.panels.get(name).copied().unwrap_or(usual)
    }
    fn keep_size(&mut self, ui: &Ui, name: &str, size: f32) {
        // Only what the person dragged, not what a small window did to it.
        let held = ui.input(|i| i.pointer.primary_down());
        if held && self.sized.as_ref().is_some_and(|s| s.0 == name && (s.1 - size).abs() > 0.5) {
            self.settings.panels.insert(name.into(), size.round());
        }
        if !held || self.sized.as_ref().is_none_or(|s| s.0 == name) {
            self.sized = Some((name.into(), size));
        }
    }

    pub fn snap_menu(&mut self, ui: &mut Ui) {
        let (beat, bar) = (self.project.meter.beat(), self.project.meter.bar());
        let mut names = vec![
            (bar, "Bar"),
            (beat, "Beat"),
            (STEP * 2, "1/8"),
            (STEP, "1/16"),
            (STEP / 2, "1/32"),
            (32, "1/8 triplet"),
            (16, "1/16 triplet"),
        ];
        // A beat can be as long as one of the others, as in 7/8.
        let mut seen = std::collections::HashSet::new();
        names.retain(|n| seen.insert(n.0));
        if !seen.contains(&self.snap) {
            // It was a bar or a beat of another time signature.
            self.snap = if self.snap > BAR * 3 / 8 { bar } else { beat };
        }
        let cur = names.iter().find(|n| n.0 == self.snap).map_or("", |n| n.1);
        let r = ComboBox::from_id_salt("snap").width(84.0).selected_text(cur).show_ui(ui, |ui| {
            for &(v, n) in &names {
                ui.selectable_value(&mut self.snap, v, n);
            }
        });
        r.response.on_hover_text(key_names("What notes and parts line up with. Hold Alt to ignore it"));
    }

    /// Everything between the top bar and the status line.
    pub fn main_view(&mut self, ui: &mut Ui) {
        let most = (ui.available_height() - 160.0).max(200.0);
        let r = Panel::bottom("lower")
            .default_size(self.size_of("lower", 300.0).min(most))
            .size_range(160.0..=most)
            .resizable(true)
            .show_separator_line(false)
            .frame(around(GAP, GAP, GAP, 0))
            .show(ui, |ui| self.lower(ui));
        self.keep_size(ui, "lower", r.response.rect.height());
        if self.browser.open {
            let r = Panel::left("browser")
                .default_size(self.size_of("browser", 220.0))
                .size_range(170.0..=420.0)
                .show_separator_line(false)
                .frame(around(GAP, GAP, 0, 0))
                .show(ui, |ui| card(ui, |ui| self.library(ui)));
            self.keep_size(ui, "browser", r.response.rect.width());
        }
        let left = if self.browser.open { 0 } else { GAP };
        CentralPanel::default().frame(around(left, GAP, 0, 0)).show(ui, |ui| {
            card(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                bar(ui, |ui| self.timeline_bar(ui));
                self.playlist(ui);
            });
        });
    }

    fn lower(&mut self, ui: &mut Ui) {
        let wide = ui.available_width();
        let track = self.playlist.track.min(LANES - 1);
        let color = col(self.project.lane_look(track).color);
        if self.show_sound {
            let r = Panel::right("sound")
                .default_size(self.size_of("sound", 370.0))
                .size_range(240.0..=(wide * 0.45).max(260.0))
                .show_separator_line(false)
                .frame(around(GAP, 0, 0, 0))
                .show(ui, |ui| {
                    card(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        bar(ui, |ui| self.sound_bar(ui));
                        Frame::new().inner_margin(8.0).show(ui, |ui| {
                            tint(ui, color);
                            ScrollArea::both().id_salt("inst").auto_shrink([false, false]).show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 5.0;
                                self.instrument(ui);
                            });
                        });
                    });
                });
            self.keep_size(ui, "sound", r.response.rect.width());
        }
        if self.show_fx {
            let r = Panel::right("effects")
                .default_size(self.size_of("effects", 310.0))
                .size_range(240.0..=(wide * 0.45).max(260.0))
                .show_separator_line(false)
                .frame(around(GAP, 0, 0, 0))
                .show(ui, |ui| {
                    card(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        bar(ui, |ui| self.effects_bar(ui));
                        Frame::new().inner_margin(8.0).show(ui, |ui| {
                            if track == self.playlist.track {
                                tint(ui, color);
                            }
                            ScrollArea::vertical().id_salt("fx").auto_shrink([false, false]).show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 6.0;
                                self.effects(ui);
                            });
                        });
                    });
                });
            self.keep_size(ui, "effects", r.response.rect.width());
        }
        CentralPanel::default().frame(around(0, 0, 0, 0)).show(ui, |ui| {
            card(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                bar(ui, |ui| self.editor_bar(ui));
                self.editor(ui);
            });
        });
    }

    fn editor(&mut self, ui: &mut Ui) {
        match self.editor {
            Editor::Steps => {
                Frame::new().inner_margin(8.0).show(ui, |ui| self.steps(ui));
            }
            Editor::Piano => self.piano(ui),
            Editor::Curve => {
                bar(ui, |ui| self.curve_header(ui));
                self.curve(ui);
            }
            Editor::Sampler => self.sampler_page(ui),
            Editor::Audio => {
                Frame::new().inner_margin(8.0).show(ui, |ui| {
                    if self.playlist.chosen.is_none() {
                        let t = "Click a recording or sound file on the timeline to change it here.";
                        ui.label(RichText::new(t).color(DIM));
                    }
                    ScrollArea::horizontal().show(ui, |ui| ui.horizontal(|ui| self.audio_header(ui)));
                });
            }
        }
    }

    fn editor_bar(&mut self, ui: &mut Ui) {
        let large = self.project.channels.get(self.channel).is_some_and(|c| c.instrument.is_large());
        for (e, name, tip) in [
            (Editor::Steps, "Steps", "A grid to click drum hits into (F5)"),
            (Editor::Piano, "Notes", "A piano on its side, to draw notes with their pitch and length (F7)"),
            (Editor::Curve, "Curve", "How a setting changes during the song (F8)"),
            (Editor::Audio, "Audio", "Pitch, speed and fades of a recording"),
            (Editor::Sampler, "Sampler", "The recording a sampler plays, to trim, loop and slice"),
        ] {
            // Those have a window of their own.
            if e != Editor::Sampler || !large {
                ui.selectable_value(&mut self.editor, e, name).on_hover_text(tip);
            }
        }
        if large {
            self.open_button(ui);
        }
        ui.separator();
        if matches!(self.editor, Editor::Steps | Editor::Piano) {
            self.pattern_menu(ui);
        }
        if matches!(self.editor, Editor::Piano | Editor::Sampler) {
            self.channel_menu(ui);
        }
        if self.editor == Editor::Steps {
            let bar = self.project.meter.steps() as f32;
            let pat = &mut self.project.patterns[self.pattern];
            let mut bars = pat.steps as f32 / bar;
            let most = (PATTERN_STEPS as f32 / bar).floor();
            let d = DragValue::new(&mut bars).range(1.0 / bar..=most).speed(0.02).max_decimals(4).suffix(" bars");
            if ui.add(d).on_hover_text("How long the pattern is before it repeats").changed() {
                pat.steps = ((bars * bar).round() as u32).clamp(1, PATTERN_STEPS);
            }
            ui.checkbox(&mut self.all_steps, "All")
                .on_hover_text("Show every instrument, also those that other tracks play");
        }
    }

    /// Which of the track's instruments the notes are for, when it has several.
    pub fn channel_menu(&mut self, ui: &mut Ui) {
        let lane = self.playlist.track.min(LANES - 1);
        let mut some = self.project.lane_channels(lane);
        if !some.contains(&self.channel) {
            some = (0..self.project.channels.len()).collect();
        }
        if some.len() > 1
            && let Some(c) = self.project.channels.get(self.channel)
        {
            ComboBox::from_id_salt("channel").width(110.0).selected_text(c.name.clone()).show_ui(ui, |ui| {
                for i in some {
                    if ui.selectable_label(i == self.channel, &self.project.channels[i].name).clicked() {
                        self.pick_channel(i);
                    }
                }
            });
        }
    }

    pub fn pick_channel(&mut self, i: usize) {
        self.channel = i;
        self.insert = self.project.channels[i].insert;
        self.piano.selection.clear();
    }

    fn pattern_menu(&mut self, ui: &mut Ui) {
        ComboBox::from_id_salt("pattern")
            .width(120.0)
            .selected_text(self.project.patterns[self.pattern].name.clone())
            .show_ui(ui, |ui| {
                for (i, p) in self.project.patterns.iter().enumerate() {
                    if ui.selectable_label(i == self.pattern, &p.name).clicked() {
                        self.pattern = i;
                        self.piano.selection.clear();
                    }
                }
            })
            .response
            .on_hover_text("The pattern: notes that any number of parts on the timeline can play");
        let used = self.project.clips.iter().filter(|c| c.pattern == self.pattern).count();
        ui.menu_button("...", |ui| {
            ui.text_edit_singleline(&mut self.project.patterns[self.pattern].name);
            let picked =
                self.playlist.picked.filter(|i| self.project.clips.get(*i).is_some_and(|c| c.pattern == self.pattern));
            let tip = "This part gets notes of its own, so a change here leaves the others as they are";
            let b = Button::new("Make this part unique");
            if ui.add_enabled(used > 1 && picked.is_some(), b).on_hover_text(tip).clicked()
                && let Some(i) = picked
            {
                self.copy_pattern();
                self.project.clips[i].pattern = self.pattern;
            }
            if ui.button("New pattern").clicked() {
                self.pattern = self.project.add_pattern();
                self.piano.selection.clear();
            }
            if ui.button("Duplicate").clicked() {
                self.copy_pattern();
            }
            if ui.add_enabled(self.project.patterns.len() > 1, Button::new("Delete, with its parts")).clicked() {
                self.project.remove_pattern(self.pattern);
                self.piano.selection.clear();
                self.clamp();
            }
        });
        if used > 1 && ui.available_width() > 320.0 {
            ui.label(RichText::new(format!("used {used} times")).color(DIM))
                .on_hover_text("A change to these notes is heard in all of those parts");
        }
    }
    fn copy_pattern(&mut self) {
        let mut p = self.project.patterns[self.pattern].clone();
        p.name += " copy";
        self.project.patterns.push(p);
        self.pattern = self.project.patterns.len() - 1;
    }

    fn sound_bar(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Sound").color(DIM));
        if let Some(c) = self.project.channels.get(self.channel) {
            ui.add(Label::new(RichText::new(&c.name).font(bold(13.0))).truncate());
        }
    }
    fn effects_bar(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Effects").color(DIM));
        ComboBox::from_id_salt("insert")
            .width(130.0)
            .selected_text(RichText::new(&self.project.inserts[self.insert].name).font(bold(13.0)))
            .show_ui(ui, |ui| {
                for (i, x) in self.project.inserts.iter().enumerate() {
                    ui.selectable_value(&mut self.insert, i, format!("{i}  {}", x.name));
                }
            })
            .response
            .on_hover_text("The mixer channel. Several tracks can share one");
        ui.menu_button("...", |ui| {
            ui.label(RichText::new("Name of this mixer channel").color(DIM));
            ui.text_edit_singleline(&mut self.project.inserts[self.insert].name);
        });
    }

    // ---- what can be added ----

    fn library(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        bar(ui, |ui| {
            for (t, name) in [(Tab::Sounds, "Sounds"), (Tab::Files, "Files"), (Tab::Plugins, "Plugins")] {
                ui.selectable_value(&mut self.browser.tab, t, name);
            }
        });
        Frame::new().inner_margin(6.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            match self.browser.tab {
                Tab::Sounds => self.sound_list(ui),
                Tab::Files => self.browser(ui),
                Tab::Plugins => self.plugin_list(ui),
            }
        });
    }

    /// Every ready-made sound, under the plugin that plays it, and there by family.
    pub fn sound_list(&mut self, ui: &mut Ui) {
        let find =
            TextEdit::singleline(&mut self.browser.sound).hint_text("Search sounds").desired_width(f32::INFINITY);
        ui.add(find);
        let q = self.browser.sound.trim().to_lowercase();
        let now = self.project.channels.get(self.channel).map(|c| c.sound.clone()).unwrap_or_default();
        let (mut put, mut new, mut gone) = (None, None, None);
        ScrollArea::vertical().id_salt("sounds").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let mut list = makers(&self.settings.presets);
            if !q.is_empty() {
                // A plugin that is called so comes before those that only have such a sound.
                list.sort_by_key(|m| !begins(&m.name, &q));
            }
            for maker in &list {
                // The name of a plugin or a family finds all of it, so "drum" shows the kits.
                let all = begins(&maker.name, &q);
                let found = search(&maker.families, &q, all, &now);
                if found.is_empty() {
                    continue;
                }
                let open = !q.is_empty() || self.browser.maker == maker.name;
                let count = found.iter().map(|f| f.count).sum();
                let row = fold(ui, &maker.name, count, open, found.iter().any(|f| f.has), Some(maker), 0);
                if row.on_hover_text(maker.about).clicked() {
                    self.browser.maker = if open { String::new() } else { maker.name.clone() };
                    self.browser.family.clear();
                }
                if !open {
                    continue;
                }
                let only = maker.families.len() == 1 && maker.families[0].inner.is_empty();
                let mut all = vec![];
                lines(&found, &self.browser.family, only || !q.is_empty(), 0, &mut all);
                for line in all {
                    let (family, s, depth) = match line {
                        Line::Family(f, open, depth) => {
                            let path = &f.family.path;
                            if !only && fold(ui, &f.family.name, f.count, open, f.has, None, depth).clicked() {
                                // Closing a subgenre leaves its genre open.
                                let outer = path.rsplit_once(INSIDE).map_or("", |x| x.0);
                                self.browser.family = if open { outer } else { path }.into();
                            }
                            continue;
                        }
                        Line::Sound(family, s, depth) => (family, s, depth),
                    };
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 21.0), Sense::click());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let kit = s.group == KITS;
                    let on = s.name == now;
                    let plus = Rect::from_min_max(pos2(r.right() - 24.0, r.top()), r.max);
                    let over = resp.hovered();
                    let p = ui.painter_at(r);
                    if on || over {
                        p.rect_filled(r, 4.0, if on { ACCENT } else { HOVER });
                    }
                    let ink = if on { INK } else { TEXT };
                    let left = if only { 30.0 } else { 46.0 + depth as f32 * INDENT };
                    let name = short(&p, &s.name, FontId::proportional(12.5), ink, plus.left() - r.left() - left);
                    p.galley(pos2(r.left() + left, r.center().y - name.size().y / 2.0), name, ink);
                    icons::icon(&p, plus, icons::PLUS, 16.0, 14.0, if on || over { ink } else { DIM });
                    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &s.name));
                    if resp.clicked() {
                        let at = resp.interact_pointer_pos().is_some_and(|q| plus.contains(q));
                        *(if at || kit { &mut new } else { &mut put }) = Some(s.clone());
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Add as a new track").clicked() {
                            new = Some(s.clone());
                        }
                        if family.name == MINE && ui.button("Delete this sound").clicked() {
                            gone = Some(s.name.clone());
                        }
                    });
                    let what = if kit {
                        "Click to add it as a new track, with a channel for each drum"
                    } else {
                        "Click to put it on the chosen track. The plus adds a new track"
                    };
                    let about = if s.about.is_empty() { String::new() } else { format!("{}\n", s.about) };
                    let by = if kit { String::new() } else { format!("Plugin: {}\n", maker.name) };
                    resp.on_hover_text(format!("{about}{by}{what}"));
                }
            }
        });
        if let Some(name) = gone {
            self.settings.presets.retain(|p| p.name != name);
        }
        if let Some(k) = new.as_ref().filter(|p| p.group == KITS) {
            if let Some(k) = presets::kits().into_iter().find(|x| x.name == k.name) {
                self.new_kit(k);
            }
        } else if let Some(p) = &new {
            self.new_sound(p);
        } else if let Some(p) = &put {
            if self.project.channels.is_empty() {
                self.new_sound(p);
            }
            self.use_sound(p);
        }
        if new.is_some() || put.is_some() {
            self.test_sound(ui, true);
        }
    }

    /// Records played notes into the chosen track, or stops doing so.
    pub fn arm(&mut self, on: bool) {
        self.recording = on;
        self.send(Cmd::Record(on));
        if on {
            self.set_song_mode(false);
            self.say("Recording is armed. Press Space, then play notes on your keyboard.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_stands_under_its_plugin_once() {
        let mut mine = presets::all()[0].clone();
        mine.name = "Mine".into();
        let own = [mine];
        let list = makers(&own);
        let mut names: Vec<&str> = vec![];
        for m in &list {
            let (found, mut all) = (search(&m.families, "", true, ""), vec![]);
            lines(&found, "", true, 0, &mut all);
            let sounds = all.iter().filter_map(|l| if let Line::Sound(_, s, _) = l { Some(*s) } else { None });
            for s in sounds.filter(|_| m.name != KITS) {
                let of = open::own_instruments().into_iter().find(|x| x.0 == m.name).expect("a plugin of Ferrobeat").2;
                assert_eq!(std::mem::discriminant(&of), std::mem::discriminant(&s.instrument), "{} under {}", s.name, m.name);
                names.push(&s.name);
            }
        }
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!((count, names.len()), (presets::all().len() + 1, presets::all().len() + 1));
        assert!(list.iter().any(|m| m.name == KITS) && list[0].large);
        assert_eq!((family_name("Bass: wobble"), family_name("Pianos")), ("Wobble".into(), "Pianos".into()));
        assert!(begins("Electric pianos", "piano") && begins("Pianos", "") && !begins("Amapiano", "piano"));
    }

    #[test]
    fn subgenres_lie_inside_their_genre_under_a_plugin() {
        let list = makers(&[]);
        let bass = list.iter().find(|m| m.families.iter().any(|f| f.name == "Wobble")).expect("the bass");
        let shown = |q: &str, family: &str| {
            let (found, mut all) = (search(&bass.families, q, false, ""), vec![]);
            lines(&found, family, !q.is_empty(), 0, &mut all);
            let name = |l: &Line| if let Line::Family(f, _, depth) = l { Some((f.family.name.clone(), *depth)) } else { None };
            all.iter().filter_map(name).collect::<Vec<_>>()
        };
        let liquid = ("Liquid drum and bass".to_string(), 2);
        assert!(!shown("", "").contains(&("Drum and bass".into(), 1)), "the genres are closed at first");
        let genres = shown("", GENRES);
        assert!(genres.contains(&("Drum and bass".into(), 1)) && !genres.contains(&liquid));
        assert!(shown("", "By genre > Drum and bass").contains(&liquid));
        assert!(shown("", "By genre > Drum and bass > Liquid drum and bass").contains(&("Dark mood".into(), 3)));
        assert_eq!(shown("trap", "")[..3], [("By genre".into(), 0), ("Hip-hop".into(), 1), ("Trap".into(), 2)]);
    }
}
