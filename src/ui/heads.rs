//! What surrounds the timeline: the sections above it, each track's name on its left and its mixer
//! controls on its right.

use super::icons::{self, icon};
use super::playlist::Hand;
use super::widgets::*;
use super::*;
use crate::sections::Change;
use crate::tracks::{ICONS, Look};

pub const HEAD: f32 = 190.0;
pub const MIX: f32 = 424.0;
pub const SECTIONS: f32 = 20.0;
const LOW: f32 = 24.0;
const TALL: f32 = 240.0;

/// A line of the track list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Lane(usize),
    /// A mixer insert that no track plays through directly: the master, and those that others go to.
    Bus(usize),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Row {
    pub kind: Kind,
    /// From the top of the first row.
    pub top: f32,
    pub high: f32,
}

#[derive(Clone, Copy)]
pub enum SectionDrag {
    Length { at: usize, bars: u32 },
    Move { at: usize, to: usize },
}

/// What a look panel was asked for.
#[derive(Clone, Copy, PartialEq)]
pub enum Do {
    Up,
    Down,
    Copy,
    Hide,
    Delete,
}

impl Row {
    /// Where the controls of a row sit: in its middle, or near the top of a tall one.
    fn middle(&self) -> f32 {
        if self.high > 60.0 { 20.0 } else { self.high / 2.0 }
    }
}

/// Ink that can be read on a color.
pub fn ink(c: Color32) -> Color32 {
    let light = 0.3 * c.r() as f32 + 0.59 * c.g() as f32 + 0.11 * c.b() as f32;
    if light > 105.0 { INK } else { TEXT }
}

/// The fields that give a track or section its name, icon and color. True when something changed.
pub fn look_fields(
    ui: &mut Ui,
    now: &Look,
    name: &mut String,
    face: &mut String,
    color: &mut Option<[u8; 3]>,
    focus: bool,
) {
    ui.spacing_mut().item_spacing = vec2(2.0, 6.0);
    let wide = ui.available_width().min(320.0);
    ui.visuals_mut().widgets.inactive.weak_bg_fill = RAISED;
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        ui.close();
    }
    let r = ui.add(TextEdit::singleline(name).hint_text(&now.name).desired_width(f32::INFINITY));
    // Ready to type a new name as soon as it opens.
    let (seen, pass) = (ui.scope_id().with("seen"), ui.ctx().cumulative_pass_nr());
    if focus && ui.data(|d| d.get_temp::<u64>(seen)).is_none_or(|n| n + 2 < pass) {
        r.request_focus();
    }
    ui.data_mut(|d| d.insert_temp(seen, pass));
    Grid::new("icons").spacing(vec2(0.0, 0.0)).show(ui, |ui| {
        for line in ICONS.chunks(7) {
            for (n, d) in line {
                let (r, resp) = ui.allocate_exact_size(vec2(wide / 7.0, 28.0), Sense::click());
                let on = *n == now.icon;
                if on || resp.hovered() {
                    ui.painter().rect_filled(r, 4.0, if on { ACCENT } else { HOVER });
                }
                icon(ui.painter(), r, d, 24.0, 17.0, if on { INK } else { TEXT });
                resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, *n));
                if resp.on_hover_text(*n).clicked() {
                    *face = n.to_string();
                }
            }
            ui.end_row();
        }
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for c in PALETTE {
            let (r, resp) = ui.allocate_exact_size(vec2(wide / 12.0, 20.0), Sense::click());
            let on = c == now.color;
            ui.painter().rect_filled(r.shrink2(vec2(0.5, 0.0)), 0.0, col(c));
            if on || resp.hovered() {
                ui.painter().rect_stroke(r.shrink2(vec2(0.5, 0.0)), 0.0, Stroke::new(2.0, TEXT), StrokeKind::Inside);
            }
            if resp.clicked() {
                *color = Some(c);
            }
        }
    });
}

/// A level fader lying on its side, with the level of both channels under it.
fn fader(ui: &mut Ui, id: Id, r: Rect, v: &mut f32, levels: [f32; 2], name: &str) -> Response {
    let slot = Rect::from_min_size(r.min, vec2(r.width(), 14.0));
    let mut resp = ui.interact(slot.expand2(vec2(0.0, 2.0)), id, Sense::click_and_drag());
    let room = slot.width() - 7.0;
    if resp.dragged() {
        let fine = if ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 };
        *v = (*v + resp.drag_delta().x / room * 1.25 * fine).clamp(0.0, 1.25);
        resp.mark_changed();
    }
    if resp.double_clicked() {
        *v = 0.8;
        resp.mark_changed();
    }
    let p = ui.painter();
    p.rect_filled(Rect::from_center_size(slot.center(), vec2(slot.width(), 3.0)), 1.5, EDGE);
    let zero = slot.left() + 3.5 + room * 0.8;
    p.vline(zero, slot.center().y - 4.0..=slot.center().y + 4.0, Stroke::new(1.0, LINE_BAR));
    let cap = Rect::from_center_size(pos2(slot.left() + 3.5 + room * *v / 1.25, slot.center().y), vec2(8.0, 14.0));
    p.rect_filled(cap, 3.0, if resp.hovered() || resp.dragged() { Color32::WHITE } else { TEXT });
    for (s, l) in levels.into_iter().enumerate() {
        let y = slot.bottom() + 2.0 + s as f32 * 3.0;
        level(p, Rect::from_min_size(pos2(slot.left(), y), vec2(slot.width(), 2.0)), l);
    }
    let value = fader_db(*v);
    resp.widget_info(|| WidgetInfo::slider(true, *v as f64, name));
    resp.on_hover_text(format!("{name}: {value}\nDouble-click to reset, right-click to automate or link a MIDI knob"))
}

impl App {
    /// The rows of the track list, from top to bottom.
    pub fn track_rows(&self) -> Vec<Row> {
        let p = &self.project;
        let last = (0..LANES).rev().find(|l| p.lane_used(*l)).map_or(0, |l| l + 1);
        let usual = [32.0, 48.0, 72.0][(self.settings.track_size + 1).clamp(0, 2) as usize];
        let mut rows = vec![];
        let mut top = 0.0;
        // Room below for new tracks. While something is dragged, no row comes or goes under the mouse.
        for l in 0..LANES {
            let spare = !p.lane_used(l);
            let keep = self.playlist.held.contains(&l);
            if p.lane_hidden(l) || spare && !keep && (l < last || l >= last + 2) {
                continue;
            }
            let own = p.lanes.get(l).map_or(0, |l| l.height) as f32;
            let high = if own > 0.0 {
                own.clamp(LOW, TALL)
            } else if p.lane_curves(l) {
                30.0
            } else if spare {
                28.0
            } else {
                usual
            };
            rows.push(Row { kind: Kind::Lane(l), top, high });
            top += high;
        }
        let direct: Vec<usize> = (0..LANES).flat_map(|l| p.lane_inserts(l)).collect();
        let fed = |i: usize| p.inserts.iter().skip(1).any(|x| x.output == i || x.sends.iter().any(|s| s.to == i));
        for i in (1..INSERTS).filter(|i| !direct.contains(i) && fed(*i)).chain([0]) {
            rows.push(Row { kind: Kind::Bus(i), top, high: 34.0 });
            top += 34.0;
        }
        rows
    }

    /// Makes a track the one that the panels below show.
    pub fn pick_track(&mut self, lane: usize) {
        self.playlist.track = lane;
        let p = &self.project;
        let at = self.shared.pos() as u32;
        let here = |c: &&Clip| c.lane == lane && (c.start..c.start + c.len).contains(&at);
        let clip = p.clips.iter().find(here).or(p.clips.iter().find(|c| c.lane == lane));
        if let Some(c) = clip {
            let pattern = c.pattern;
            self.pick_pattern(lane, pattern);
        } else if let Some(i) = p.audio.iter().position(|c| c.lane == lane) {
            self.playlist.chosen = Some(i);
            self.insert = p.audio[i].insert;
            self.editor = Editor::Audio;
        } else if let Some(i) = p.curves.iter().position(|c| c.lane == lane) {
            self.curve.shown = i;
            self.editor = Editor::Curve;
        } else if let Some(c) = p.lanes.get(lane).and_then(|l| l.channel) {
            self.pick_channel(c);
        }
    }
    /// Shows a pattern below, on the channel that matters most in it.
    pub fn pick_pattern(&mut self, lane: usize, pattern: usize) {
        self.pattern = pattern;
        self.playlist.chosen = None;
        self.piano.selection.clear();
        let all = self.project.lane_channels(lane);
        let notes = &self.project.patterns[pattern].notes;
        if !all.contains(&self.channel) || notes[self.channel].is_empty() {
            let c = all.iter().find(|c| !notes[**c].is_empty()).or(all.first());
            self.channel = c.copied().unwrap_or(self.channel);
        }
        if let Some(c) = self.project.channels.get(self.channel) {
            self.insert = c.insert;
        }
        let used: Vec<_> = notes.iter().filter(|n| !n.is_empty()).collect();
        let steps = !used.is_empty() && used.iter().all(|n| is_steps(n));
        let drum = used.is_empty()
            && matches!(self.project.channels.get(self.channel), Some(c) if matches!(c.instrument, Instrument::Drum(_)));
        // These have a screen of their own, which a new one opens.
        let own = |c: &Channel| c.instrument.is_sampler() || c.instrument.is_large();
        let own = used.is_empty() && self.project.channels.get(self.channel).is_some_and(own);
        let large = self.project.channels.get(self.channel).is_some_and(|c| c.instrument.is_large());
        if own && large {
            face::set_apart(&self.ctx, Some(face::Apart::Instrument));
        }
        self.editor = if own && !large {
            Editor::Sampler
        } else if steps || drum {
            Editor::Steps
        } else {
            Editor::Piano
        };
    }

    /// False, with a message, when the song is full. Then nothing was added, and the chosen channel is an older one.
    pub fn new_track(&mut self, name: &str, instrument: Instrument) -> bool {
        let at = self.shared.pos() as u32 / self.project.meter.bar();
        let new = self.project.add_track(name, instrument, at);
        self.show_new(new)
    }
    /// A track that plays a ready-made sound.
    pub fn new_sound(&mut self, p: &crate::presets::Preset) -> bool {
        let at = self.shared.pos() as u32 / self.project.meter.bar();
        let new = self.project.add_sound_track(p, at);
        self.show_new(new)
    }
    fn show_new(&mut self, new: Option<(usize, usize, usize)>) -> bool {
        match new {
            Some((lane, channel, pattern)) => {
                (self.channel, self.pattern) = (channel, pattern);
                self.pick_track(lane);
            }
            None => self.fail("This song has as many tracks as it can hold."),
        }
        new.is_some()
    }

    /// A track with a channel for each drum of a kit.
    pub fn new_kit(&mut self, k: crate::presets::Kit) {
        let first = self.project.channels.len();
        self.new_track(k.name, Instrument::Drum(Drum::new(DrumKind::ALL[0])));
        if self.project.channels.len() > first {
            // The kit brings its own channels, so the first one only held the place.
            self.project.remove_channel(first);
            let name = k.name.to_string();
            self.channel = self.project.add_kit(k).start;
            let lane = self.playlist.track;
            let l = self.project.lane_mut(lane);
            (l.name, l.channel, l.icon) = (name, Some(self.channel), "drum".into());
            self.editor = Editor::Steps;
            self.all_steps = true;
        }
    }

    /// The menu that adds a track.
    pub fn track_menu(&mut self, ui: &mut Ui, title: &str) {
        ui.menu_button(title, |ui| {
            if let Some(p) = App::sound_menu(ui) {
                self.new_sound(&p);
            }
            ui.separator();
            ui.menu_button("Drum kit", |ui| {
                for k in crate::presets::kits() {
                    if ui.button(k.name).on_hover_text(k.about).clicked() {
                        self.new_kit(k);
                    }
                }
            });
            ui.menu_button("Empty synth", |ui| {
                for (name, _, i) in open::own_instruments() {
                    if ui.button(name).clicked() {
                        self.new_track(name, i);
                    }
                }
            });
            ui.menu_button("Sampler", |ui| {
                if ui.button("Empty sampler").on_hover_text("To record or load a sound into").clicked() {
                    self.new_track("Sampler", Instrument::SuperSampler(Box::default()));
                }
                self.grab_song_menu(ui);
            });
            let has = |c| (0..LANES).any(|l| self.project.lane_channels(l).contains(&c));
            let idle: Vec<usize> = (0..self.project.channels.len()).filter(|c| !has(*c)).collect();
            if !idle.is_empty() {
                ui.menu_button("Instruments without a track", |ui| {
                    for c in idle {
                        if ui.button(&self.project.channels[c].name).clicked()
                            && let Some(lane) = self.project.next_lane()
                        {
                            let at = self.shared.pos() as u32 / self.project.meter.bar();
                            self.project.place_channel(c, lane, at);
                            self.pick_track(lane);
                        }
                    }
                });
            }
            if ui.button("VST3 instrument...").clicked() {
                self.open_picker(plugins::Pick::Instrument);
            }
            if ui.button("Sound file on the timeline...").clicked() {
                self.dialog(ui.ctx(), |d| d.add_filter("Sound files", &files::AUDIO).pick_files().map(Job::Audio));
            }
            if ui.button("Sound file to play with notes...").clicked() {
                self.dialog(ui.ctx(), |d| d.add_filter("Sound files", &files::AUDIO).pick_files().map(Job::Samples));
            }
        });
    }

    /// Tools, the grid and what can be added to the song.
    pub fn timeline_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (h, d, tip) in [
                (
                    Hand::Draw,
                    icons::DRAW,
                    "Draw. Click to place a part, drag to move it, drag its right edge to resize it",
                ),
                (Hand::Select, icons::PICK, "Select. Drag a box round some parts, or hold Ctrl with any tool"),
                (Hand::Cut, icons::CUT, "Cut. Click a part to split it, or hold Shift with any tool"),
                (Hand::Erase, icons::ERASE, "Erase. Click a part to delete it, or right-click with any tool"),
            ] {
                if icons::button(ui, d, self.playlist.hand == h, vec2(28.0, 22.0), &key_names(tip)).clicked() {
                    self.playlist.hand = h;
                }
            }
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new("Snap").color(DIM));
            self.snap_menu(ui);
            ui.add_space(6.0);
            self.track_menu(ui, "Add track");
            if ui.button("Add section").clicked() {
                let at = self.project.all_sections().len();
                let c = Change::Add { at, name: "New section".into(), bars: crate::sections::USUAL };
                let start = self.project.all_sections().iter().map(|s| s.len(self.project.meter)).sum::<u32>();
                self.section_change(c);
                self.playlist.view.x = (start as f32 - (self.project.meter.bar() * 4) as f32).max(0.0);
            }
            ui.menu_button("Add curve", |ui| {
                ui.label(RichText::new("Change over the song").color(DIM));
                let i = self.insert;
                let who = self.project.inserts[i].name.clone();
                for (name, target) in [
                    (format!("{who}: volume"), Owner::Insert(i).target("volume")),
                    (format!("{who}: pan"), Owner::Insert(i).target("pan")),
                    ("Tempo".into(), Target::Tempo),
                ] {
                    if ui.button(name).clicked() {
                        ask(ui.ctx(), target);
                    }
                }
                ui.label(RichText::new("Right-click any knob for the rest").color(DIM));
            });
            self.over_menu(ui);
            if ui.button("Fit").on_hover_text("Show the whole song at once").clicked()
                && let Some(area) = self.playlist.area
            {
                let mix = if self.show_mixer && area.width() > HEAD + MIX + 200.0 { MIX } else { 0.0 };
                let v = &mut self.playlist.view;
                v.zx = ((area.width() - HEAD - mix - 16.0) / self.project.song_len() as f32).clamp(0.01, 2.0);
                (v.x, v.y) = (0.0, 0.0);
            }
            let hidden: Vec<usize> = (0..LANES).filter(|l| self.project.lane_hidden(*l)).collect();
            if !hidden.is_empty() {
                ui.menu_button(format!("{} hidden", hidden.len()), |ui| {
                    for l in &hidden {
                        if ui.button(format!("Show {}", self.project.lane_look(*l).name)).clicked() {
                            self.project.lane_mut(*l).hidden = false;
                        }
                    }
                });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // From right to left.
                for (on, name, tip) in [
                    (&mut self.show_sound, "Sound", "Show or hide the settings of the instrument"),
                    (&mut self.show_fx, "Effects", "Show or hide the effects on the track, and where its sound goes"),
                    (&mut self.show_mixer, "Mixer", "Show or hide volume, pan and effects beside each track (F9)"),
                ] {
                    if ui.selectable_label(*on, name).on_hover_text(tip).clicked() {
                        *on = !*on;
                    }
                }
                // In a small window it would cover the buttons at the left.
                if ui.available_width() < 170.0 {
                    return;
                }
                ui.add_space(6.0);
                ui.spacing_mut().item_spacing.x = 0.0;
                for (i, n) in ["S", "M", "L"].into_iter().enumerate().rev() {
                    let tip = ["Low tracks", "Medium tracks", "Tall tracks"][i];
                    let size = i as i32 - 1;
                    if ui.selectable_label(self.settings.track_size == size, n).on_hover_text(tip).clicked() {
                        self.settings.track_size = size;
                        self.project.lanes.iter_mut().for_each(|l| l.height = 0);
                    }
                }
                ui.label(RichText::new("Track size  ").color(DIM));
            });
        });
    }

    pub fn section_change(&mut self, c: Change) {
        if let Err(e) = self.project.change_sections(c) {
            self.fail(e);
        }
        self.playlist.selection.clear();
        self.playlist.chosen = None;
    }

    /// The sections, above the bar numbers. Drag one to move it, or its right edge to change its length.
    pub fn section_band(&mut self, ui: &mut Ui, r: Rect, vx: f32, zx: f32) {
        let all = self.project.all_sections();
        let p = ui.painter_at(r);
        p.rect_filled(r, 0.0, BAR_FILL);
        let x_of = |t: u32| r.left() + (t as f32 - vx) * zx;
        let now = self.shared.pos() as u32;
        let mut change = None;
        let mut start = 0;
        let mut drag = self.playlist.section.take();
        let pos = ui.input(|i| i.pointer.interact_pos());
        let meter = self.project.meter;
        for (i, s) in all.iter().enumerate() {
            let bars = match drag {
                Some(SectionDrag::Length { at, bars }) if at == i => bars,
                _ => s.bars,
            };
            let b = Rect::from_min_max(pos2(x_of(start), r.top()), pos2(x_of(start + bars * meter.bar()), r.bottom()));
            let here = (start..start + s.len(meter)).contains(&now);
            let color = s.color.map(col);
            let seen = b.intersect(r);
            if seen.width() > 1.0 {
                let fill = if here { ACCENT } else { color.map_or(RAISED, |c| PANEL.lerp_to_gamma(c, 0.45)) };
                p.rect_filled(Rect::from_min_max(b.min + vec2(0.0, 1.0), b.max - vec2(2.0, 1.0)), 4.0, fill);
                let ink = if here { INK } else { TEXT };
                let q = p.with_clip_rect(seen.shrink2(vec2(3.0, 0.0)));
                let mut x = b.left() + 6.0;
                if let Some(d) = ICONS.iter().find(|i| i.0 == s.icon) {
                    icon(&q, Rect::from_min_size(pos2(x, r.top()), vec2(14.0, SECTIONS)), d.1, 24.0, 14.0, ink);
                    x += 18.0;
                }
                q.text(pos2(x, r.center().y), Align2::LEFT_CENTER, &s.name, bold(12.0), ink);
                let resp = ui.interact(seen, r_id(ui, "section", i), Sense::click_and_drag());
                let edge = Rect::from_min_max(pos2(b.right() - 6.0, r.top()), b.max).intersect(r);
                let end = ui.interact(edge, r_id(ui, "section end", i), Sense::drag());
                if end.hovered() || end.dragged() {
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                }
                if let (true, Some(q)) = (end.dragged() || end.drag_stopped(), pos) {
                    let bars = (((q.x - x_of(start)) / zx / meter.bar() as f32).round().max(1.0)) as u32;
                    drag = Some(SectionDrag::Length { at: i, bars });
                    if end.drag_stopped() {
                        drag = None;
                        if bars != s.bars {
                            change = Some(Change::Resize { at: i, bars });
                        }
                    }
                }
                if resp.clicked() {
                    self.set_song_mode(true);
                    self.send(Cmd::Seek(start as f64));
                }
                if let (true, Some(q)) = (resp.dragged() || resp.drag_stopped(), pos) {
                    let mut edge = 0;
                    let to = all.iter().take_while(|s| {
                        edge += s.len(meter);
                        x_of(edge) < q.x
                    });
                    let to = to.count().min(all.len() - 1);
                    drag = Some(SectionDrag::Move { at: i, to });
                    if resp.drag_stopped() {
                        drag = None;
                        if to != i {
                            change = Some(Change::Move { at: i, to });
                        }
                    }
                }
                if matches!(drag, Some(SectionDrag::Move { to, at }) if to == i && at != i) {
                    p.rect_stroke(b, 4.0, Stroke::new(2.0, TEXT), StrokeKind::Inside);
                }
                Popup::context_menu(&resp).close_behavior(PopupCloseBehavior::CloseOnClickOutside).width(264.0).show(
                    |ui| {
                        let mut new = s.clone();
                        let look = Look {
                            name: s.name.clone(),
                            icon: crate::tracks::icon(&s.icon).unwrap_or(""),
                            color: s.color.unwrap_or_default(),
                        };
                        look_fields(ui, &look, &mut new.name, &mut new.icon, &mut new.color, true);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Bars").color(DIM));
                            let mut bars = s.bars;
                            let d = ui
                                .add(DragValue::new(&mut bars).range(1..=256).speed(0.05).update_while_editing(false));
                            if d.changed() {
                                change = Some(Change::Resize { at: i, bars });
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if ui.button("Play from here").clicked() {
                                self.play_section(i);
                                ui.close();
                            }
                            if ui.button("Copy").clicked() {
                                change = Some(Change::Copy { at: i, to: i + 1 });
                                ui.close();
                            }
                            if ui.add_enabled(all.len() > 1, Button::new("Delete with its music")).clicked() {
                                change = Some(Change::Remove { at: i });
                                ui.close();
                            }
                        });
                        self.part_menu(ui, i);
                        if new != *s {
                            let mut all = all.clone();
                            all[i] = new;
                            if let Err(e) = self.project.set_sections(all) {
                                self.fail(e);
                            }
                        }
                    },
                );
                resp.on_hover_text("Click to go there, drag to move it, right-click to change it");
            }
            start += bars * meter.bar();
        }
        self.playlist.section = drag;
        if let Some(c) = change {
            self.section_change(c);
        }
    }

    /// The names of the tracks. `y` gives the top of the first row on screen.
    pub fn track_heads(&mut self, ui: &mut Ui, area: Rect, y: f32, rows: &[Row]) {
        let p = ui.painter_at(area);
        p.rect_filled(area, 0.0, PANEL);
        let mut ask = None;
        for row in rows {
            let r = Rect::from_min_size(pos2(area.left(), y + row.top), vec2(area.width(), row.high));
            let seen = r.intersect(area);
            if seen.height() <= 0.0 {
                continue;
            }
            let Kind::Lane(l) = row.kind else {
                let Kind::Bus(i) = row.kind else { continue };
                let on = self.insert == i && self.playlist.track == LANES;
                p.rect_filled(r, 0.0, if on { HOVER } else { PANEL });
                p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, EDGE));
                let at = pos2(r.left() + 38.0, r.center().y);
                p.text(at, Align2::LEFT_CENTER, &self.project.inserts[i].name, bold(12.5), TEXT);
                if ui.interact(seen, r_id(ui, "bus", i), Sense::click()).clicked() {
                    (self.insert, self.playlist.track) = (i, LANES);
                }
                self.switches(ui, r, row);
                continue;
            };
            let used = self.project.lane_used(l);
            let look = self.project.lane_look(l);
            let curves = self.project.lane_curves(l);
            let on = self.playlist.track == l && used;
            p.rect_filled(r, 0.0, if on { HOVER } else { PANEL });
            p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, EDGE));
            let body = ui.interact(seen, r_id(ui, "track", l), Sense::click_and_drag());
            let face = Rect::from_min_size(r.min, vec2(30.0, r.height() - 1.0)).shrink(2.0);
            let color = col(look.color);
            if !used {
                let at = pos2(r.left() + 38.0, r.center().y);
                p.text(at, Align2::LEFT_CENTER, "Empty track", FontId::proportional(12.0), LINE_BAR);
                continue;
            }
            if curves {
                icon(&p, face, icons::CURVE_LANE, 16.0, 16.0, color);
            } else {
                p.rect_filled(face, 4.0, color);
                let d = ICONS.iter().find(|i| i.0 == look.icon).map_or("", |i| i.1);
                if !d.is_empty() {
                    icon(&p, face, d, 24.0, 17.0, ink(color));
                }
            }
            let wide = if curves { 8.0 } else { 72.0 };
            let q = p
                .with_clip_rect(Rect::from_min_max(pos2(r.left() + 38.0, r.top()), pos2(r.right() - wide, r.bottom())));
            let mute = self.project.lane_mute(l);
            let (font, c) =
                if curves { (FontId::proportional(12.0), DIM) } else { (bold(13.0), if mute { DIM } else { TEXT }) };
            let middle = r.top() + row.middle();
            let plugin = self.track_plugin(l).filter(|_| !curves);
            // The plugin stands under the name, if the row has room for two lines.
            let two = plugin.is_some() && row.high >= 40.0;
            let (up, down) = if row.high > 60.0 { (0.0, 20.0) } else { (8.0, 9.0) };
            let at = middle - if two { up } else { 0.0 };
            q.text(pos2(r.left() + 38.0, at), Align2::LEFT_CENTER, &look.name, font, c);
            if body.clicked() {
                self.pick_track(l);
            }
            if body.double_clicked() && plugin.is_some() {
                self.open_track(l);
            }
            if let Some(name) = plugin.as_ref().filter(|_| two) {
                let text = q.layout_no_wrap(name.clone(), FontId::proportional(11.0), TEXT);
                let wide = (text.size().x + 12.0).min(r.width() - 38.0 - 72.0 + 4.0);
                let b = Rect::from_min_size(pos2(r.left() + 34.0, middle + down - 8.0), vec2(wide, 16.0));
                let open = ui.interact(b.intersect(area), r_id(ui, "plugin", l), Sense::click());
                q.rect_filled(b, 4.0, if open.hovered() { CAP } else { RAISED });
                q.with_clip_rect(b.shrink2(vec2(4.0, 0.0)).intersect(q.clip_rect())).galley(
                    pos2(b.left() + 6.0, b.center().y - text.size().y / 2.0),
                    text,
                    TEXT,
                );
                open.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Open {name}")));
                if open.on_hover_text(format!("Open {name}, the plugin that plays this track")).clicked() {
                    self.open_track(l);
                }
            }
            // Drag a track over another to take its place.
            if let (true, Some(at)) = (body.dragged(), ui.input(|i| i.pointer.interact_pos())) {
                let over = rows.iter().find(|w| (y + w.top..y + w.top + w.high).contains(&at.y));
                // Past its middle, or two tracks of different heights would keep changing places.
                let past = |w: &Row| {
                    if w.top > row.top {
                        at.y > y + w.top + w.high - row.high.min(w.high)
                    } else {
                        at.y < y + w.top + row.high.min(w.high)
                    }
                };
                if let Some(Row { kind: Kind::Lane(to), .. }) = over.filter(|w| past(w))
                    && *to != l
                    && self.project.lane_used(*to)
                {
                    self.project.move_lane(l, *to);
                    self.pick_track(*to);
                    self.playlist.selection.clear();
                    ui.ctx().set_dragged_id(r_id(ui, "track", *to));
                    return;
                }
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            }
            let press = ui.interact(face.intersect(area), r_id(ui, "look", l), Sense::click());
            press.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Name and look of {}", look.name)));
            for popup in [Popup::menu(&press), Popup::context_menu(&body)] {
                popup.close_behavior(PopupCloseBehavior::CloseOnClickOutside).width(264.0).show(|ui| {
                    let mut new = self.project.lanes.get(l).cloned().unwrap_or_default();
                    let old = new.clone();
                    look_fields(ui, &look, &mut new.name, &mut new.icon, &mut new.color, true);
                    if new != old {
                        *self.project.lane_mut(l) = new;
                    }
                    if let Some(name) = &plugin
                        && ui.button(format!("Open {name}")).clicked()
                    {
                        self.open_track(l);
                        ui.close();
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                        for (t, d) in [
                            ("Move up", Do::Up),
                            ("Move down", Do::Down),
                            ("Copy", Do::Copy),
                            ("Hide", Do::Hide),
                            ("Delete", Do::Delete),
                        ] {
                            if ui.button(t).clicked() {
                                ask = Some((l, d));
                                ui.close();
                            }
                        }
                    });
                });
            }
            press.on_hover_text("Change the name, icon and color");
            body.on_hover_text("Click to edit it below, double-click to open its plugin, drag to move it, right-click for more");
            if !curves {
                self.switches(ui, r, row);
            }
            let edge = Rect::from_min_max(pos2(r.left(), r.bottom() - 4.0), pos2(r.right(), r.bottom() + 2.0));
            let e = ui.interact(edge.intersect(area), r_id(ui, "height", l), Sense::click_and_drag());
            if e.hovered() || e.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
            }
            if let (true, Some(at)) = (e.dragged(), ui.input(|i| i.pointer.interact_pos())) {
                self.project.lane_mut(l).height = (at.y - r.top()).clamp(LOW, TALL).round() as u32;
            }
            if e.double_clicked() {
                self.project.lane_mut(l).height = 0;
            }
        }
        if let Some((l, what)) = ask {
            let lane = |r: &Row| if let Kind::Lane(l) = r.kind { Some(l) } else { None };
            let lanes: Vec<usize> = rows.iter().filter_map(lane).filter(|l| self.project.lane_used(*l)).collect();
            self.track_do(l, what, &lanes);
        }
    }

    pub fn track_do(&mut self, l: usize, what: Do, lanes: &[usize]) {
        let at = lanes.iter().position(|x| *x == l).unwrap_or(0);
        match what {
            Do::Up | Do::Down => {
                let to = if what == Do::Up { at.checked_sub(1).map(|i| lanes[i]) } else { lanes.get(at + 1).copied() };
                if let Some(to) = to {
                    self.project.move_lane(l, to);
                    self.playlist.track = to;
                }
            }
            Do::Copy => match self.project.copy_track(l) {
                Some(new) => self.pick_track(new),
                None => self.fail("There is no room for another track."),
            },
            Do::Hide => {
                self.project.lane_mut(l).hidden = true;
                self.say("Hidden. It still plays; bring it back with the button above the tracks.");
            }
            Do::Delete => {
                self.project.clear_lane(l);
                self.say("Deleted the track. Ctrl+Z brings it back.");
            }
        }
        self.playlist.selection.clear();
    }

    /// Mute, solo and record, or only the first two for a bus.
    fn switches(&mut self, ui: &mut Ui, r: Rect, row: &Row) {
        let kind = row.kind;
        let clip = ui.clip_rect();
        let mut at = Rect::from_min_size(pos2(r.right() - 66.0, r.top() + row.middle() - 9.0), vec2(20.0, 18.0));
        if !clip.contains_rect(at) {
            return;
        }
        let inserts = match kind {
            Kind::Lane(l) => self.project.lane_inserts(l),
            Kind::Bus(i) => vec![i],
        };
        let n = match kind {
            Kind::Lane(l) => l,
            Kind::Bus(i) => LANES + i,
        };
        let channels = if let Kind::Lane(l) = kind { self.project.lane_channels(l) } else { vec![] };
        let p = ui.painter().clone();
        let all = match kind {
            Kind::Bus(0) => 1,
            Kind::Bus(_) => 2,
            Kind::Lane(_) if channels.is_empty() => 2,
            _ => 3,
        };
        p.rect_filled(Rect::from_min_size(at.min, vec2(all as f32 * 21.0 - 1.0, 18.0)), 4.0, EDGE);
        for (i, (t, tip)) in [("M", "Mute"), ("S", "Solo: hear only this"), ("R", "Record notes into this track")]
            .into_iter()
            .enumerate()
            .take(all)
        {
            let resp = ui.interact(at, r_id(ui, t, n), Sense::click());
            let on = match i {
                0 => match kind {
                    Kind::Lane(l) => self.project.lane_mute(l),
                    Kind::Bus(i) => self.project.inserts[i].mute,
                },
                1 if inserts.is_empty() => channels.iter().any(|c| self.project.channels[*c].solo),
                1 => inserts.iter().all(|i| self.project.inserts[*i].solo),
                _ => self.recording && matches!(kind, Kind::Lane(l) if l == self.playlist.track),
            };
            let fill = match (on, i) {
                (true, 2) => RED,
                (true, _) => ACCENT,
                _ if resp.hovered() => HOVER,
                _ => RAISED,
            };
            p.rect_filled(at.shrink(1.0), 3.0, fill);
            p.text(at.center(), Align2::CENTER_CENTER, t, FontId::proportional(11.5), if on { INK } else { TEXT });
            resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, tip));
            if resp.clicked() {
                match (i, kind) {
                    (0, Kind::Lane(l)) => self.project.lane_mut(l).mute = !on,
                    (0, Kind::Bus(i)) => self.project.inserts[i].mute = !on,
                    (1, _) if inserts.is_empty() => channels.iter().for_each(|c| self.project.channels[*c].solo = !on),
                    (1, _) => inserts.iter().for_each(|i| self.project.inserts[*i].solo = !on),
                    (_, Kind::Lane(l)) => {
                        self.pick_track(l);
                        self.arm(!on);
                    }
                    _ => {}
                }
            }
            resp.on_hover_text(tip);
            at = at.translate(vec2(21.0, 0.0));
        }
    }

    /// Volume, pan and effects at the end of each track.
    pub fn track_mix(&mut self, ui: &mut Ui, area: Rect, y: f32, rows: &[Row]) {
        let p = ui.painter_at(area);
        p.rect_filled(area, 0.0, PANEL);
        p.vline(area.left() + 0.5, area.y_range(), Stroke::new(1.0, EDGE));
        let mut opened = None;
        for row in rows {
            let r = Rect::from_min_size(pos2(area.left(), y + row.top), vec2(area.width(), row.high));
            if r.intersect(area).height() <= 0.0 {
                continue;
            }
            p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, EDGE));
            let (inserts, n) = match row.kind {
                Kind::Lane(l) => (self.project.lane_inserts(l), l),
                Kind::Bus(i) => (vec![i], LANES + i),
            };
            if let Kind::Lane(l) = row.kind
                && self.project.lane_curves(l)
            {
                if let Some(c) = self.project.curves.iter().find(|c| c.lane == l) {
                    let (target, now) =
                        (c.target.clone(), c.at((self.shared.pos() - c.start as f64).clamp(0.0, c.len as f64)));
                    let t = format!("{} now", self.setting_text(&target, now));
                    p.text(
                        pos2(r.left() + 10.0, r.center().y),
                        Align2::LEFT_CENTER,
                        t,
                        FontId::proportional(11.5),
                        DIM,
                    );
                }
                continue;
            }
            let Some(&main) = inserts.iter().find(|i| **i == self.insert).or(inserts.first()) else { continue };
            let mid = r.top() + row.middle();
            let mut child = ui.new_child(UiBuilder::new().id_salt(("mix", n)).max_rect(r));
            child.set_clip_rect(area.intersect(ui.clip_rect()));
            let ui = &mut child;
            if let Kind::Lane(l) = row.kind {
                tint(ui, col(self.project.lane_look(l).color));
            }
            // One fader moves everything the track plays through and keeps the balance between.
            let mut v = inserts.iter().map(|i| self.project.inserts[*i].volume).fold(0.0, f32::max);
            let old = v;
            let mut lv = [0.0f32; 2];
            for i in &inserts {
                (0..2).for_each(|s| lv[s] = lv[s].max(self.levels[*i][s]));
            }
            let at = Rect::from_min_size(pos2(r.left() + 10.0, mid - 10.0), vec2(104.0, 20.0));
            let f = fader(ui, r_id(ui, "volume", n), at, &mut v, lv, "Volume");
            if f.changed() {
                for i in &inserts {
                    let x = &mut self.project.inserts[*i].volume;
                    *x = if old > 0.001 { (*x * v / old).clamp(0.0, 1.25) } else { v };
                }
            }
            if f.dragged() || f.clicked() {
                self.insert = main;
            }
            automate_menu(&f, || (Owner::Insert(main).target("volume"), None));
            let db = fader_db(v);
            p.text(
                pos2(r.left() + 154.0, mid),
                Align2::RIGHT_CENTER,
                db.trim_end_matches(" dB"),
                FontId::proportional(11.5),
                TEXT,
            );
            let ins = &mut self.project.inserts[main];
            let k = |x: f32| Rect::from_center_size(pos2(r.left() + x, mid), Vec2::splat(22.0));
            ui.put(
                k(174.0),
                Knob::new(&mut ins.pan, -1.0..=1.0, 0.0, "Pan").auto(Owner::Insert(main), "pan").size(22.0).fmt(pan),
            );
            if main > 0 {
                let mut wet = |x: f32, kind: FxKind, name: &str| {
                    let mut c = ui.new_child(UiBuilder::new().id_salt(name).max_rect(k(x)));
                    sound::wet_knob(&mut c, &mut ins.fx, kind, name, 22.0);
                };
                wet(MIX - 62.0, FxKind::Reverb, "Reverb");
                wet(MIX - 24.0, FxKind::Delay, "Echo");
            }
            // The effects by name, as many as fit.
            let mut x = r.left() + 194.0;
            let end = r.right() - 116.0;
            let count = ins.fx.len();
            for i in 0..count {
                let name = ins.slot_name(i);
                let s = &ins.fx[i];
                let chosen = self.insert == main && self.slot == s.id;
                let color = if !s.on {
                    LINE_BAR
                } else if chosen {
                    TEXT
                } else {
                    Color32::from_rgb(226, 220, 214)
                };
                let left = count - i;
                let mut text = p.layout_no_wrap(name, FontId::proportional(12.0), color);
                let more = x + text.size().x + 12.0 > end;
                if more {
                    text = p.layout_no_wrap(format!("+{left}"), FontId::proportional(12.0), DIM);
                }
                let b = Rect::from_min_size(pos2(x, mid - 9.0), vec2(text.size().x + 12.0, 18.0));
                let resp = ui.interact(b.intersect(area), r_id(ui, "fx", n * 64 + i), Sense::click());
                if resp.hovered() || chosen {
                    p.rect_filled(b, 4.0, if chosen { CAP } else { HOVER });
                }
                p.galley(pos2(x + 6.0, mid - text.size().y / 2.0), text, color);
                if resp.on_hover_text("Click to open it").clicked() {
                    opened = Some((main, s.id));
                }
                x = b.right();
                if more {
                    break;
                }
                p.vline(x, mid - 6.0..=mid + 6.0, Stroke::new(1.0, LINE_BEAT));
            }
            let mut c = ui.new_child(
                UiBuilder::new()
                    .id_salt("add")
                    .max_rect(Rect::from_min_size(pos2(x + 2.0, mid - 10.0), vec2(22.0, 20.0))),
            );
            c.spacing_mut().button_padding = vec2(5.0, 0.0);
            c.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            let new = c
                .add_enabled_ui(count < MAX_SLOTS, |ui| {
                    ui.menu_button(RichText::new("+").color(DIM), |ui| mixer::fx_menu(ui, &mut ins.fx, |_| true)).inner.flatten()
                })
                .inner;
            if let Some(id) = new {
                opened = Some((main, id));
            }
            if row.high > 60.0 {
                let ins = &self.project.inserts[main];
                let to = &self.project.inserts[ins.output].name;
                let mut t = if main == 0 { "To your speakers".into() } else { format!("To {to}") };
                for s in &ins.sends {
                    t += &format!(",  and {} to {}", fader_db(s.amount), self.project.inserts[s.to].name);
                }
                p.text(pos2(r.left() + 10.0, mid + 24.0), Align2::LEFT_CENTER, t, FontId::proportional(11.5), DIM);
            }
        }
        if let Some((insert, slot)) = opened {
            self.open_effect(insert, slot);
        }
    }
}

fn r_id(ui: &Ui, what: &str, n: usize) -> Id {
    ui.scope_id().with((what, n))
}
