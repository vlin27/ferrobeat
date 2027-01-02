//! The panels under and beside the timeline: the notes, effects and sound of the chosen track, and
//! what can be added to the song.

use super::browser::Tab;
use super::widgets::*;
use super::*;
use crate::genre_sounds::{self, Branch};
use crate::presets;
use crate::presets::Preset;

const MINE: &str = "My sounds";
const KITS: &str = "Drum kits";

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

/// A line with the name of a family of sounds, or the sounds of that family.
struct Row<'a> {
    depth: usize,
    head: bool,
    title: &'a str,
    group: &'a str,
    all: &'a [Preset],
    /// The families that lie inside it.
    more: Vec<(&'a str, &'a [Preset])>,
}
/// A genre's name, then its subgenres and moods, and then its own sounds.
fn genre_rows<'a>(b: &'a Branch<Preset>, depth: usize, rows: &mut Vec<Row<'a>>) {
    fn inside<'a>(b: &'a Branch<Preset>, all: &mut Vec<(&'a str, &'a [Preset])>) {
        for x in &b.inner {
            all.push((x.group, x.own));
            inside(x, all);
        }
    }
    let mut more = vec![];
    inside(b, &mut more);
    let title = if depth == 0 { b.group } else { b.title() };
    rows.push(Row { depth, head: true, title, group: b.group, all: b.own, more });
    b.inner.iter().for_each(|x| genre_rows(x, depth + 1, rows));
    rows.push(Row { depth, head: false, title, group: b.group, all: b.own, more: vec![] });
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

    /// Every ready-made sound, by family.
    pub fn sound_list(&mut self, ui: &mut Ui) {
        let find =
            TextEdit::singleline(&mut self.browser.sound).hint_text("Search sounds").desired_width(f32::INFINITY);
        ui.add(find);
        let q = self.browser.sound.trim().to_lowercase();
        let now = self.project.channels.get(self.channel).map(|c| c.sound.clone()).unwrap_or_default();
        let (mut put, mut new, mut gone) = (None, None, None);
        let kits = kit_list();
        ScrollArea::vertical().id_salt("sounds").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let own = &self.settings.presets;
            let groups = std::iter::once((MINE, &own[..]))
                .filter(|g| !g.1.is_empty())
                .chain((!kits.is_empty()).then_some((KITS, &kits[..])))
                .chain(presets::all().chunk_by(|a, b| a.group == b.group).map(|g| (g[0].group.as_str(), g)))
                .filter(|g| !genre_sounds::is_genre(g.0))
                .flat_map(|(group, all)| {
                    [true, false].map(|head| Row { depth: 0, head, title: group, group, all, more: vec![] })
                });
            let genres = genre_sounds::tree(presets::all(), |p| &p.group);
            let mut rows: Vec<Row> = groups.collect();
            genres.iter().for_each(|b| genre_rows(b, 0, &mut rows));
            for Row { depth, head, title, group, all, more } in rows {
                // The name of a family finds all of it, so "drum" shows the kits.
                let whole = group.to_lowercase().contains(&q);
                let hit = |p: &&Preset| whole || p.name.to_lowercase().contains(&q);
                let hits: Vec<_> = all.iter().filter(hit).collect();
                let family = self.browser.family.as_str();
                let opened = |g: &str| !q.is_empty() || family == g || genre_sounds::within(family, g);
                let open = opened(group);
                // A subgenre only shows inside its open genre.
                if depth > 0 && !opened(genre_sounds::around(group)) {
                    continue;
                }
                let left = 20.0 + 12.0 * depth as f32;
                if head {
                    // A genre also counts what lies inside it.
                    let inside = more.iter().flat_map(|(g, all)| {
                        let whole = g.to_lowercase().contains(&q);
                        all.iter().filter(move |p| whole || hit(p))
                    });
                    let found: Vec<_> = hits.iter().copied().chain(inside).collect();
                    if found.is_empty() {
                        continue;
                    }
                    let has = found.iter().any(|p| p.name == now);
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    let p = ui.painter();
                    if resp.hovered() {
                        p.rect_filled(r, 4.0, HOVER);
                    }
                    let c = pos2(r.left() + left - 11.0, r.center().y);
                    let tri = if open {
                        vec![c + vec2(-3.5, -2.0), c + vec2(3.5, -2.0), c + vec2(0.0, 2.5)]
                    } else {
                        vec![c + vec2(-2.0, -3.5), c + vec2(2.5, 0.0), c + vec2(-2.0, 3.5)]
                    };
                    p.add(Shape::convex_polygon(tri, DIM, Stroke::NONE));
                    let font = if has { bold(13.0) } else { FontId::proportional(13.0) };
                    p.text(pos2(r.left() + left, c.y), Align2::LEFT_CENTER, title, font, TEXT);
                    p.text(
                        pos2(r.right() - 6.0, c.y),
                        Align2::RIGHT_CENTER,
                        found.len(),
                        FontId::proportional(11.5),
                        DIM,
                    );
                    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, group));
                    if resp.clicked() {
                        self.browser.family = if open { genre_sounds::around(group) } else { group }.into();
                    }
                    continue;
                }
                if !open {
                    continue;
                }
                for s in hits {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 21.0), Sense::click());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let on = s.name == now;
                    let plus = Rect::from_min_max(pos2(r.right() - 24.0, r.top()), r.max);
                    let over = resp.hovered();
                    let p = ui.painter_at(r);
                    if on || over {
                        p.rect_filled(r, 4.0, if on { ACCENT } else { HOVER });
                    }
                    let ink = if on { INK } else { TEXT };
                    p.text(
                        pos2(r.left() + left, r.center().y),
                        Align2::LEFT_CENTER,
                        &s.name,
                        FontId::proportional(12.5),
                        ink,
                    );
                    // Which plugin plays it, where there is room.
                    let name = p.layout_no_wrap(s.name.clone(), FontId::proportional(12.5), ink);
                    let by = open::plugin_name(&s.instrument);
                    let side = p.layout_no_wrap(by.into(), FontId::proportional(10.5), if on { INK } else { DIM });
                    let x = plus.left() - side.size().x;
                    if x > r.left() + left + 8.0 + name.size().x {
                        p.galley(pos2(x, r.center().y - side.size().y / 2.0), side, DIM);
                    }
                    icons::icon(&p, plus, icons::PLUS, 16.0, 14.0, if on || over { ink } else { DIM });
                    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &s.name));
                    if resp.clicked() {
                        let at = resp.interact_pointer_pos().is_some_and(|q| plus.contains(q));
                        *(if at || group == KITS { &mut new } else { &mut put }) = Some(s.clone());
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Add as a new track").clicked() {
                            new = Some(s.clone());
                        }
                        if group == MINE && ui.button("Delete this sound").clicked() {
                            gone = Some(s.name.clone());
                        }
                    });
                    let what = if group == KITS {
                        "Click to add it as a new track, with a channel for each drum"
                    } else {
                        "Click to put it on the chosen track. The plus adds a new track"
                    };
                    let about = if s.about.is_empty() { String::new() } else { format!("{}\n", s.about) };
                    resp.on_hover_text(format!("{about}Plugin: {by}\n{what}"));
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
