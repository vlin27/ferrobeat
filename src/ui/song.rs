//! What works on a whole section or the whole song at once: the part a track plays in a section, and one slider
//! for each section to change a setting over the song.

use super::widgets::*;
use super::*;
use std::ops::Range;

/// A setting as a line to slide along. True when it changed.
fn slider(ui: &mut Ui, label: &str, v: &mut f32, r: (f32, f32), log: bool, start: f32, text: String) -> Response {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    let p = ui.painter();
    let y = row.center().y;
    p.text(pos2(row.left(), y), Align2::LEFT_CENTER, label, FontId::proportional(13.0), TEXT);
    p.text(pos2(row.right(), y), Align2::RIGHT_CENTER, &text, FontId::proportional(12.5), DIM);
    let line = Rect::from_min_max(pos2(row.left() + 100.0, y - 10.0), pos2(row.right() - 64.0, y + 10.0));
    let mut resp =
        ui.interact(line.expand2(vec2(6.0, 2.0)), ui.scope_id().with(("slide", label)), Sense::click_and_drag());
    let to = |v: f32| if log { (v / r.0).ln() / (r.1 / r.0).ln() } else { (v - r.0) / (r.1 - r.0) };
    let from = |t: f32| if log { r.0 * (r.1 / r.0).powf(t) } else { r.0 + (r.1 - r.0) * t };
    let room = line.width() - 8.0;
    if resp.double_clicked() {
        *v = start;
        resp.mark_changed();
    } else if resp.dragged()
        && let Some(q) = resp.interact_pointer_pos()
    {
        let new = if ui.input(|i| i.modifiers.shift) {
            to(*v) + resp.drag_delta().x / room * 0.2
        } else {
            (q.x - line.left() - 4.0) / room
        };
        *v = from(new.clamp(0.0, 1.0));
        resp.mark_changed();
    }
    p.hline(line.x_range(), y, Stroke::new(3.0, EDGE));
    let x = line.left() + 4.0 + room * to(*v).clamp(0.0, 1.0);
    let cap = Rect::from_center_size(pos2(x, y), vec2(8.0, 18.0));
    p.rect_filled(cap, 3.0, if resp.hovered() || resp.dragged() { Color32::WHITE } else { TEXT });
    resp.widget_info(|| WidgetInfo::slider(true, *v as f64, label));
    resp
}

impl App {
    /// Where a section begins and ends.
    fn span(&self, i: usize) -> Range<u32> {
        let all = self.project.all_sections();
        let start = all.iter().take(i).map(|s| s.len(self.project.meter)).sum::<u32>();
        start..start + all.get(i).map_or(0, |s| s.len(self.project.meter))
    }
    fn has_part(&self, lane: usize, w: &Range<u32>) -> bool {
        let over = |start: u32, len: u32| start < w.end && start + len > w.start;
        self.project.clips.iter().any(|c| c.lane == lane && over(c.start, c.len))
            || self.project.audio.iter().any(|c| c.lane == lane && over(c.start, c.len))
    }

    /// What can be done with the part that the chosen track plays in a section.
    pub fn part_menu(&mut self, ui: &mut Ui, section: usize) {
        let (lane, w) = (self.playlist.track, self.span(section));
        if lane >= LANES || !self.project.lane_used(lane) || self.project.lane_curves(lane) {
            return;
        }
        let filled = self.has_part(lane, &w);
        let name = self.project.lane_look(lane).name;
        ui.separator();
        ui.label(RichText::new(format!("{name} in this section")).color(DIM));
        let mut done = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let mut key = |ui: &mut Ui, on: bool, text: &str, tip: &str| {
                let hit = ui.add_enabled(on, Button::new(text)).on_hover_text(tip).on_disabled_hover_text(tip).clicked();
                done |= hit;
                hit
            };
            if key(ui, !filled, "Play here too", "Plays what it plays in the nearest other place") {
                self.project.fill_part(lane, &w);
            }
            if key(ui, filled, "Copy part", "To paste into another section") {
                self.part = Some((lane, w.clone()));
            }
            let from = self.part.clone().filter(|p| p.0 == lane && p.1 != w);
            if key(ui, from.is_some(), "Paste part", "Copy a part of the same track in another section first")
                && let Some((_, from)) = from
            {
                self.project.copy_part(lane, &from, &w);
            }
            if key(ui, filled, "Clear part", "Takes it out of this section only") {
                self.project.clear_part(lane, &w);
            }
            let clip = self.project.clips.iter().find(|c| c.lane == lane && c.start < w.end && c.start + c.len > w.start);
            let clip = clip.map(|c| c.pattern);
            let tip = "Gives it notes of its own here, so changing them leaves the other sections as they are";
            if key(ui, clip.is_some(), "Own notes here", tip)
                && let Some(pattern) = clip
            {
                self.project.cut_part(lane, &w);
                let same = self.project.patterns[pattern].clone();
                let own = self.project.own_part(lane, &w, pattern, same);
                self.pick_pattern(lane, own);
            }
        });
        if done {
            // Clips have other numbers now.
            self.playlist.selection.clear();
            (self.playlist.chosen, self.playlist.picked) = (None, None);
            ui.close();
        }
    }

    pub fn play_section(&mut self, section: usize) {
        let start = self.span(section).start;
        self.set_song_mode(true);
        self.send(Cmd::Seek(start as f64));
        self.set_playing(true);
    }

    pub fn over_menu(&mut self, ui: &mut Ui) {
        let keep = containers::menu::MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        let b = containers::menu::MenuButton::new("By section").config(keep);
        let (r, _) = b.ui(ui, |ui| {
            ui.set_width(330.0);
            self.over_song(ui);
        });
        r.on_hover_text("Volume, pan, brightness and reverb of the chosen track, with one slider for each section");
    }

    /// One slider for each section, which together make a curve.
    fn over_song(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        let own = self.insert;
        ui.label(RichText::new(&self.project.inserts[own].name).font(bold(13.5)));
        let mut all = vec![("Volume", Owner::Insert(own).target("volume")), ("Pan", Owner::Insert(own).target("pan"))];
        if self.editor != Editor::Audio
            && let Some(c) = self.project.channels.get(self.channel)
            && let Some(k) = sound::plain_knobs(&c.instrument).iter().find(|k| k.1 == "Brightness")
        {
            all.insert(1, ("Brightness", Owner::Channel(self.channel).target(k.0)));
        }
        if let Some(s) = self.project.inserts[own].fx.iter().find(|s| s.effect.kind() == FxKind::Reverb) {
            all.push(("Reverb", Owner::Effect(own, s.id).target("reverb_mix")));
        }
        self.over = self.over.min(all.len() - 1);
        ui.horizontal(|ui| {
            for (i, (name, _)) in all.iter().enumerate() {
                if ui.selectable_label(self.over == i, *name).clicked() {
                    self.over = i;
                }
            }
        });
        ui.add_space(6.0);
        let target = all[self.over].1.clone();
        let Some(s) = auto::setting(&mut self.project, &target) else { return };
        let still = s.range.height(*s.value);
        let (sections, meter) = (self.project.all_sections(), self.project.meter);
        let curve = self.project.curves.iter().find(|c| c.target == target);
        let (mut at, mut values, mut spots) = (0, vec![], vec![]);
        for s in &sections {
            let mid = at + s.len(meter) / 2;
            let now = curve.filter(|c| c.start <= mid).map(|c| c.at((mid - c.start).min(c.len) as f64));
            values.push(now.unwrap_or(still));
            spots.push((at, mid));
            at += s.len(meter);
        }
        let mut slides = curve.is_some_and(|c| c.points.iter().any(|p| !p.hold));
        let mut changed = false;
        ScrollArea::vertical().id_salt("over").max_height(400.0).show(ui, |ui| {
            for (i, s) in sections.iter().enumerate() {
                let text = self.setting_text(&target, values[i]);
                ui.push_id(i, |ui| {
                    changed |= slider(ui, &s.name, &mut values[i], (0.0, 1.0), false, still, text).changed()
                });
            }
        });
        let has = self.project.curves.iter().any(|c| c.target == target);
        ui.add_space(6.0);
        let tip = "On: it moves slowly from one section to the next. Off: it jumps";
        let turned = ui.add_enabled(has, Checkbox::new(&mut slides, "Slide between them")).on_hover_text(tip).changed();
        if changed || turned {
            let mut points: Vec<auto::Point> = (spots.iter().zip(&values))
                .map(|((start, mid), v)| auto::Point {
                    tick: if slides { *mid } else { *start },
                    value: *v,
                    hold: !slides,
                })
                .collect();
            if slides && let (Some(a), Some(z)) = (points.first().copied(), points.last().copied()) {
                points.insert(0, auto::Point { tick: 0, ..a });
                points.push(auto::Point { tick: at, ..z });
            }
            let i = match self.project.curves.iter().position(|c| c.target == target) {
                Some(i) => i,
                None => self.project.add_curve(target.clone(), still),
            };
            let c = &mut self.project.curves[i];
            (c.start, c.len, c.points) = (0, at, points);
            // These sliders speak for the whole song, so no second curve may argue with them.
            let mut first = true;
            self.project.curves.retain(|c| c.target != target || std::mem::take(&mut first));
        }
        if has && ui.button("Stop changing it").on_hover_text("Back to one setting for the whole song").clicked() {
            self.project.curves.retain(|c| c.target != target);
        }
    }
}
