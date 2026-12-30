//! The easy view: the song as a table of sections and instruments, with what is chosen at the right.
//! It edits the same song as the advanced view and can do the same things.

use super::browser::Tab;
use super::heads::{Do, ink, look_fields};
use super::icons::{self, icon};
use super::playlist::{notes_picture, wave_picture};
use super::widgets::*;
use super::*;
use crate::presets;
use crate::sections::{Change, Section, USUAL};
use crate::tracks::{ICONS, Look};
use std::ops::Range;

const HEAD: f32 = 200.0;
const TOP: f32 = 52.0;
const SIDE: f32 = 340.0;

/// What the panel at the right shows.
#[derive(Default, Clone, Copy, PartialEq)]
pub enum Page {
    #[default]
    Part,
    Track,
    Section,
    Song,
    Sounds,
    Effects,
    Over,
    Settings,
}

#[derive(Default)]
pub struct State {
    pub section: usize,
    pub page: Page,
    /// The notes of the chosen part fill the table's place.
    notes: bool,
    /// A change to the notes is made in every section that plays them.
    all: bool,
    scroll: Vec2,
    copied: Option<(usize, Range<u32>)>,
    /// Which setting the sliders of `Page::Over` change.
    over: usize,
}
impl State {
    pub fn big(&self) -> bool {
        self.notes
    }
}

/// A button as wide as asked, with the main one in ivory.
fn wide_button(ui: &mut Ui, text: &str, wide: f32, main: bool) -> Response {
    let t = RichText::new(text).color(if main { INK } else { TEXT });
    let t = if main { t.font(bold(13.5)) } else { t };
    let b = Button::new(t).fill(if main { ACCENT } else { RAISED }).stroke(Stroke::new(1.0, EDGE));
    ui.add_sized([wide, 32.0], b)
}

/// A row that leads to another page.
fn link(ui: &mut Ui, text: &str, more: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(r, 0.0, HOVER);
    }
    p.hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0, EDGE));
    p.text(r.left_center() + vec2(16.0, 0.0), Align2::LEFT_CENTER, text, FontId::proportional(13.5), TEXT);
    let c = r.right_center() - vec2(20.0, 0.0);
    p.line(vec![c + vec2(-2.5, -4.5), c + vec2(2.0, 0.0), c + vec2(-2.5, 4.5)], Stroke::new(1.3, DIM));
    p.text(c - vec2(14.0, 0.0), Align2::RIGHT_CENTER, more, FontId::proportional(12.5), DIM);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    resp
}

/// A setting as a line to slide along. True when it changed.
pub fn slider(ui: &mut Ui, label: &str, v: &mut f32, r: (f32, f32), log: bool, start: f32, text: String) -> Response {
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
    p.hline(line.x_range(), y, Stroke::new(2.0, EDGE));
    let x = line.left() + 4.0 + room * to(*v).clamp(0.0, 1.0);
    let cap = Rect::from_center_size(pos2(x, y), vec2(8.0, 20.0));
    p.rect_filled(cap, 1.0, if resp.hovered() || resp.dragged() { TEXT } else { Color32::from_rgb(190, 186, 179) });
    p.vline(x, cap.y_range(), Stroke::new(1.0, EDGE));
    resp.widget_info(|| WidgetInfo::slider(true, *v as f64, label));
    resp
}

/// A slider for a setting of an instrument, with the range and usual value from its list.
fn slide<S: Settings>(ui: &mut Ui, owner: Owner, s: &mut S, k: &(&'static str, &'static str, fn(f32) -> String)) {
    let start = S::default().knob(k.0).map_or(0.0, |k| *k.0);
    let Some((v, r)) = s.knob(k.0) else { return };
    let text = k.2(*v);
    let resp = slider(ui, k.1, v, (r.lo, r.hi), r.log, start, text);
    type_menu(ui, &resp, v, (r.lo, r.hi), k.2, owner.target(k.0));
}

fn speaker(p: &Painter, r: Rect, mute: bool, color: Color32) {
    let d = if mute {
        "M2 6h3l4-3v10l-4-3H2zM11 6l4 4M15 6l-4 4"
    } else {
        "M2 6h3l4-3v10l-4-3H2zM11 6c1 1.300 1 2.700 0 4M13 4.500c1.800 2 1.800 5 0 7"
    };
    icon(p, r, d, 16.0, 17.0, color);
}

impl App {
    /// Where a section begins and ends.
    fn span(&self, i: usize) -> Range<u32> {
        let all = self.project.all_sections();
        let start = all.iter().take(i).map(Section::len).sum::<u32>();
        start..start + all.get(i).map_or(0, Section::len)
    }
    /// Tracks in the table, from top to bottom. Curves are found under "Change over the song".
    fn table_rows(&self) -> Vec<usize> {
        let p = &self.project;
        (0..LANES).filter(|l| p.lane_used(*l) && !p.lane_hidden(*l) && !p.lane_curves(*l)).collect()
    }
    fn has_part(&self, lane: usize, w: &Range<u32>) -> bool {
        let over = |start: u32, len: u32| start < w.end && start + len > w.start;
        self.project.clips.iter().any(|c| c.lane == lane && over(c.start, c.len))
            || self.project.audio.iter().any(|c| c.lane == lane && over(c.start, c.len))
    }
    fn pick_part(&mut self, lane: usize, section: usize) {
        (self.table.section, self.table.page) = (section, Page::Part);
        self.playlist.track = lane;
        let w = self.span(section);
        let over = |start: u32, len: u32| start < w.end && start + len > w.start;
        if let Some(c) = self.project.clips.iter().find(|c| c.lane == lane && over(c.start, c.len)) {
            let pattern = c.pattern;
            self.pick_pattern(lane, pattern);
        } else if let Some(i) = self.project.audio.iter().position(|c| c.lane == lane && over(c.start, c.len)) {
            self.playlist.chosen = Some(i);
            self.insert = self.project.audio[i].insert;
            self.editor = Editor::Audio;
        } else {
            self.pick_track(lane);
        }
    }

    pub fn easy_top(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_space(10.0);
            let name =
                self.path.as_ref().and_then(|p| p.file_stem()).map_or("New song".into(), |s| s.to_string_lossy());
            let b = Button::new(RichText::new(name).font(bold(15.0))).frame(false);
            if ui.add(b).on_hover_text("Volume, tempo and swing of the whole song").clicked() {
                self.table.page = Page::Song;
            }
            ui.add_space(12.0);
            self.menus(ui);
            if ui.add_enabled(!self.undo.is_empty(), Button::new("Undo")).clicked() {
                self.undo(true);
            }
            if ui.add_enabled(!self.redo.is_empty(), Button::new("Redo")).clicked() {
                self.undo(false);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                self.view_switch(ui);
                if self.ai.is_some()
                    && ui
                        .button("AI on")
                        .on_hover_text("An AI assistant can edit this song. Click for settings")
                        .clicked()
                {
                    self.show_ai = true;
                }
            });
        });
    }

    pub fn easy_view(&mut self, ui: &mut Ui) {
        let count = self.project.all_sections().len();
        self.table.section = self.table.section.min(count.saturating_sub(1));
        let flat = |c| Frame::new().fill(c);
        Panel::bottom("transport").exact_size(84.0).frame(flat(PANEL)).show(ui, |ui| self.easy_transport(ui));
        Panel::right("chosen").exact_size(SIDE).resizable(false).frame(flat(PANEL)).show(ui, |ui| self.easy_side(ui));
        let audio = self.editor == Editor::Audio || self.playlist.track >= LANES;
        if self.table.notes && !audio && !self.project.channels.is_empty() {
            CentralPanel::default().frame(flat(PANEL)).show(ui, |ui| self.easy_notes(ui));
            return;
        }
        self.table.notes = false;
        Panel::bottom("add").exact_size(44.0).frame(flat(PANEL)).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(8.0);
                self.track_menu(ui, "+ Instrument");
                if ui.button("+ Record").on_hover_text("Record a microphone or an instrument onto a track").clicked() {
                    self.begin_take();
                }
                if ui.button("+ Sound file").on_hover_text("Place sound files where the song is now").clicked() {
                    self.dialog(ui.ctx(), |d| d.add_filter("Sound files", &files::AUDIO).pick_files().map(Job::Audio));
                }
                let hidden: Vec<usize> = (0..LANES).filter(|l| self.project.lane_hidden(*l)).collect();
                if !hidden.is_empty() {
                    ui.menu_button(format!("{} hidden", hidden.len()), |ui| {
                        for l in hidden {
                            if ui.button(format!("Show {}", self.project.lane_look(l).name)).clicked() {
                                self.project.lane_mut(l).hidden = false;
                            }
                        }
                    });
                }
            });
        });
        CentralPanel::default().frame(flat(BG)).show(ui, |ui| self.table(ui));
    }

    fn table(&mut self, ui: &mut Ui) {
        let (full, back) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let p = ui.painter_at(full);
        let sections = self.project.all_sections();
        let rows = self.table_rows();
        let grid = Rect::from_min_max(full.min + vec2(HEAD, TOP), full.max);
        self.playlist.area = Some(grid);
        let wide = (grid.width() / sections.len().max(1) as f32).max(96.0).floor();
        let high = (grid.height() / rows.len().max(1) as f32).clamp(60.0, 96.0).floor();
        let whole = vec2(wide * sections.len() as f32, high * rows.len() as f32);
        if back.contains_pointer() {
            let d = ui.input(|i| i.smooth_scroll_delta());
            self.table.scroll -= d;
        }
        self.table.scroll = self.table.scroll.clamp(Vec2::ZERO, (whole - grid.size()).max(Vec2::ZERO));
        let off = grid.min - self.table.scroll;
        let now = self.shared.pos();
        let mut change = None;

        // ---- parts ----
        let g = ui.painter_at(grid);
        let tempo = auto::Tempo::new(&self.project);
        let mut pick = None;
        for (y, &lane) in rows.iter().enumerate() {
            let look = self.project.lane_look(lane);
            let faint = if self.project.lane_mute(lane) { 0.35 } else { 1.0 };
            let color = BG.lerp_to_gamma(col(look.color), faint);
            let mut start = 0;
            for (x, s) in sections.iter().enumerate() {
                let w = start..start + s.len();
                start = w.end;
                let r = Rect::from_min_size(off + vec2(x as f32 * wide, y as f32 * high), vec2(wide, high));
                let seen = r.intersect(grid);
                if !seen.is_positive() {
                    continue;
                }
                let inner = Rect::from_min_max(r.min, r.max - vec2(1.0, 1.0));
                let bp = g.with_clip_rect(inner.intersect(grid));
                let resp = ui.interact(seen, ui.scope_id().with(("part", lane, x)), Sense::click());
                let filled = self.has_part(lane, &w);
                resp.widget_info(|| {
                    let what = if filled { "" } else { ", silent" };
                    WidgetInfo::labeled(Role::Button, true, format!("{} in {}{what}", look.name, s.name))
                });
                if filled {
                    bp.rect_filled(inner, 0.0, BG.lerp_to_gamma(color, if resp.hovered() { 0.38 } else { 0.3 }));
                    let zx = inner.width() / s.len() as f32;
                    let band = inner.shrink2(vec2(0.0, high * 0.18));
                    for c in self.project.clips.iter().filter(|c| c.lane == lane) {
                        let (a, b) = (c.start.max(w.start), (c.start + c.len).min(w.end));
                        if a >= b {
                            continue;
                        }
                        let at = |t: u32| inner.left() + (t - w.start) as f32 * zx;
                        let body = Rect::from_x_y_ranges(at(a)..=at(b), band.y_range());
                        let pat = &self.project.patterns[c.pattern];
                        let part = ((c.offset + a - c.start) % pat.len(), b - a);
                        notes_picture(&bp, body, body.intersect(grid), pat, part, zx, color);
                    }
                    for c in self.project.audio.iter().filter(|c| c.lane == lane) {
                        let left = inner.left() + (c.start as f32 - w.start as f32) * zx;
                        let body = Rect::from_x_y_ranges(left..=left + c.len as f32 * zx, band.y_range());
                        if let Some(Ok(s)) = self.samples.get(&c.path) {
                            wave_picture(
                                &bp,
                                body,
                                body.intersect(inner).intersect(grid),
                                s,
                                c,
                                zx,
                                &tempo,
                                |_| 1.0,
                                color,
                            );
                        }
                    }
                } else {
                    let c = if resp.hovered() { TEXT } else { LINE_BAR };
                    icon(&bp, inner, icons::PLUS, 16.0, 16.0, c);
                }
                g.vline(r.right() - 0.5, r.y_range(), Stroke::new(1.0, EDGE));
                g.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, EDGE));
                if self.playlist.track == lane && self.table.section == x && self.table.page != Page::Section {
                    g.rect_stroke(inner, 0.0, Stroke::new(2.0, TEXT), StrokeKind::Inside);
                }
                if resp.clicked() {
                    pick = Some((lane, x, w.clone(), !filled));
                }
                if resp.double_clicked() {
                    self.table.notes = true;
                }
                resp.context_menu(|ui| {
                    if ui.add_enabled(filled, Button::new("Copy")).clicked() {
                        self.table.copied = Some((lane, w.clone()));
                    }
                    let from = self.table.copied.clone().filter(|c| c.0 == lane && c.1 != w);
                    let tip = "Copy another part of the same track first";
                    if ui.add_enabled(from.is_some(), Button::new("Paste here")).on_disabled_hover_text(tip).clicked()
                        && let Some((_, from)) = from
                    {
                        self.project.copy_part(lane, &from, &w);
                        pick = Some((lane, x, w.clone(), false));
                    }
                    if ui.add_enabled(filled, Button::new("Clear")).clicked() {
                        self.project.clear_part(lane, &w);
                    }
                });
            }
        }
        if let Some((lane, x, w, empty)) = pick {
            if empty && !self.project.fill_part(lane, &w) {
                // A track that was emptied starts afresh with a pattern of its own.
                if let Some(c) = self.project.lanes.get(lane).and_then(|l| l.channel) {
                    self.project.place_channel(c, lane, w.start / BAR);
                    self.project.clear_part(lane, &(w.end..w.end + 4 * BAR));
                }
            }
            self.pick_part(lane, x);
        }
        if rows.is_empty() {
            let t = "Add an instrument below to start";
            g.text(grid.center(), Align2::CENTER_CENTER, t, FontId::proportional(16.0), DIM);
        }

        // ---- sections ----
        let top = Rect::from_min_max(pos2(grid.left(), full.top()), grid.right_top());
        let t = ui.painter_at(top);
        t.rect_filled(top, 0.0, PANEL);
        let mut start = 0;
        for (i, s) in sections.iter().enumerate() {
            let r = Rect::from_min_size(pos2(off.x + i as f32 * wide, top.top()), vec2(wide, TOP));
            let seen = r.intersect(top);
            let len = s.len();
            if seen.width() > 0.0 {
                let resp = ui.interact(seen, ui.scope_id().with(("section", i)), Sense::click_and_drag());
                let on = self.table.section == i;
                let own = s.color.map(|c| PANEL.lerp_to_gamma(col(c), 0.45));
                let fill = if on {
                    ACCENT
                } else if resp.hovered() {
                    HOVER
                } else {
                    own.unwrap_or(PANEL)
                };
                let c = t.with_clip_rect(seen);
                c.rect_filled(r, 0.0, fill);
                let (name, bars) = if on { (INK, INK.lerp_to_gamma(ACCENT, 0.3)) } else { (TEXT, DIM) };
                let mut x = r.left() + 12.0;
                if let Some(d) = ICONS.iter().find(|n| n.0 == s.icon) {
                    icon(
                        &c,
                        Rect::from_min_size(pos2(x - 2.0, r.top() + 9.0), Vec2::splat(18.0)),
                        d.1,
                        24.0,
                        17.0,
                        name,
                    );
                    x += 22.0;
                }
                c.text(pos2(x, r.top() + 18.0), Align2::LEFT_CENTER, &s.name, bold(13.5), name);
                let n = format!("{} bar{}", s.bars, if s.bars == 1 { "" } else { "s" });
                c.text(pos2(r.left() + 12.0, r.top() + 36.0), Align2::LEFT_CENTER, n, FontId::proportional(12.0), bars);
                t.vline(r.right() - 0.5, r.y_range(), Stroke::new(1.0, EDGE));
                // How far the song has come in it.
                let done = (now - start as f64) / len as f64;
                if (0.0..1.0).contains(&done) && now > 0.0 {
                    let x = r.left() + done as f32 * wide;
                    t.rect_filled(Rect::from_x_y_ranges(r.left()..=x, r.bottom() - 4.0..=r.bottom() - 1.0), 0.0, DIM);
                }
                if resp.clicked() {
                    (self.table.section, self.table.page) = (i, Page::Section);
                    if !self.playing {
                        self.set_song_mode(true);
                        self.send(Cmd::Seek(start as f64));
                    }
                }
                if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.drag_stopped()) {
                    let to = (((q.x - off.x) / wide).max(0.0) as usize).min(sections.len() - 1);
                    if to != i {
                        let x = off.x + to as f32 * wide;
                        let r = Rect::from_min_size(pos2(x, top.top()), vec2(wide, TOP));
                        t.rect_stroke(r, 0.0, Stroke::new(2.0, TEXT), StrokeKind::Inside);
                        if resp.drag_stopped() {
                            change = Some(Change::Move { at: i, to });
                            self.table.section = to;
                        }
                    }
                }
                resp.on_hover_text("Click to change it, drag to move it with its music");
            }
            start += len;
        }
        let corner = Rect::from_min_max(full.min, grid.left_top());
        p.rect_filled(corner, 0.0, PANEL);
        let b = ui.put(corner.shrink2(vec2(8.0, 12.0)), Button::new("+ Section"));
        if b.on_hover_text("Add a part to the song after the chosen section, such as another verse").clicked() {
            let at = (self.table.section + 1).min(sections.len());
            change = Some(Change::Add { at, name: "New section".into(), bars: USUAL });
            (self.table.section, self.table.page) = (at, Page::Section);
        }

        // ---- tracks ----
        let side = Rect::from_min_max(pos2(full.left(), grid.top()), grid.left_bottom());
        let h = ui.painter_at(side);
        h.rect_filled(side, 0.0, PANEL);
        for (y, &lane) in rows.iter().enumerate() {
            let r = Rect::from_min_size(pos2(side.left(), off.y + y as f32 * high), vec2(HEAD, high));
            let seen = r.intersect(side);
            if !seen.is_positive() {
                continue;
            }
            let look = self.project.lane_look(lane);
            let color = col(look.color);
            let resp = ui.interact(seen, ui.scope_id().with(("track", lane)), Sense::click_and_drag());
            let on = self.playlist.track == lane && self.table.page == Page::Track;
            h.rect_filled(r, 0.0, if on || resp.hovered() { HOVER } else { PANEL });
            let face = Rect::from_min_size(r.min, vec2(44.0, high - 1.0));
            h.rect_filled(face, 0.0, color);
            if let Some(d) = ICONS.iter().find(|i| i.0 == look.icon) {
                icon(&h, face, d.1, 24.0, 24.0, ink(color));
            }
            let mute = self.project.lane_mute(lane);
            let names = h.with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 46.0, r.bottom())).intersect(side));
            let at = pos2(r.left() + 56.0, r.center().y);
            names.text(at, Align2::LEFT_CENTER, &look.name, bold(13.5), if mute { DIM } else { TEXT });
            h.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, EDGE));
            let b = Rect::from_center_size(pos2(r.right() - 32.0, r.center().y), vec2(26.0, 26.0));
            let m = ui.interact(b.intersect(side), ui.scope_id().with(("mute", lane)), Sense::click());
            speaker(&h, b, mute, if m.hovered() { TEXT } else { DIM });
            m.widget_info(|| WidgetInfo::selected(Role::Button, true, mute, format!("Silence {}", look.name)));
            if m.on_hover_text(if mute { "Silent. Click to hear it" } else { "Click to silence it" }).clicked() {
                self.project.lane_mut(lane).mute = !mute;
            }
            let mut lv = [0.0f32; 2];
            for i in self.project.lane_inserts(lane) {
                (0..2).for_each(|s| lv[s] = lv[s].max(self.levels[i][s]));
            }
            for (s, l) in lv.into_iter().enumerate() {
                let x = r.right() - 12.0 + s as f32 * 5.0;
                let bar = Rect::from_x_y_ranges(x..=x + 3.0, r.top() + 8.0..=r.bottom() - 9.0);
                let t = ((20.0 * l.max(1e-6).log10() + 54.0) / 54.0).clamp(0.0, 1.0);
                h.rect_filled(bar, 0.0, EDGE);
                let c = if l > 0.97 { RED } else { DIM };
                h.rect_filled(Rect::from_min_max(pos2(x, bar.bottom() - bar.height() * t), bar.max), 0.0, c);
            }
            if resp.clicked() {
                self.pick_part(lane, self.table.section);
                self.table.page = Page::Track;
            }
            if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.drag_stopped()) {
                let to = (((q.y - off.y) / high).max(0.0) as usize).min(rows.len() - 1);
                if to != y {
                    let r = Rect::from_min_size(pos2(side.left(), off.y + to as f32 * high), vec2(HEAD, high));
                    h.rect_stroke(r, 0.0, Stroke::new(2.0, TEXT), StrokeKind::Inside);
                    if resp.drag_stopped() {
                        self.project.move_lane(lane, rows[to]);
                        self.playlist.track = rows[to];
                    }
                }
            }
            resp.on_hover_text("Click for its name, icon and color. Drag to move it");
        }
        p.vline(grid.left() - 0.5, full.y_range(), Stroke::new(1.0, EDGE));
        p.hline(full.x_range(), grid.top() - 0.5, Stroke::new(1.0, EDGE));
        // Sounds dragged in from the browser or another window land in the chosen section.
        if let Some(c) = change {
            self.section_change(c);
        }
    }

    /// The notes of the chosen part, in place of the table.
    fn easy_notes(&mut self, ui: &mut Ui) {
        let w = self.span(self.table.section);
        let lane = self.playlist.track;
        let name = self.project.lane_look(lane).name;
        let place = self.project.all_sections().get(self.table.section).map(|s| s.name.clone()).unwrap_or_default();
        ui.spacing_mut().item_spacing.y = 0.0;
        Frame::new().inner_margin(Margin::symmetric(8, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("< Song").on_hover_text("Back to the table").clicked() {
                    self.table.notes = false;
                }
                ui.label(RichText::new(format!("{name} in {place}")).font(bold(14.0)));
                ui.add_space(8.0);
                ui.selectable_value(&mut self.editor, Editor::Steps, "Steps")
                    .on_hover_text("A grid to click drum hits into");
                ui.selectable_value(&mut self.editor, Editor::Piano, "Notes")
                    .on_hover_text("Notes with their pitch and length");
                if self.project.channels[self.channel].instrument.is_sampler() {
                    ui.selectable_value(&mut self.editor, Editor::Sampler, "Sample")
                        .on_hover_text("The recording it plays, to trim, loop and slice");
                } else if self.project.channels[self.channel].instrument.is_bass() {
                    ui.selectable_value(&mut self.editor, Editor::Sampler, "Bass")
                        .on_hover_text("Everything the bass can do: its sound, movement, patterns and effects");
                } else if self.project.channels[self.channel].instrument.is_drums() {
                    ui.selectable_value(&mut self.editor, Editor::Sampler, "Drums")
                        .on_hover_text("Everything the drums can do: pads, sounds, samples, movement, beats and effects");
                } else if matches!(self.project.channels[self.channel].instrument, Instrument::StringsKeys(_)) {
                    ui.selectable_value(&mut self.editor, Editor::Sampler, "Instrument")
                        .on_hover_text("Everything it can do: its sound, playing, body, amplifier, movement, patterns and effects");
                } else if self.project.channels[self.channel].instrument.is_large() {
                    ui.selectable_value(&mut self.editor, Editor::Sampler, "Synth")
                        .on_hover_text("Everything the synth can do: its tones, filters, movement, notes, layers and effects");
                } else if self.editor == Editor::Sampler {
                    self.editor = Editor::Piano;
                }
                ui.add_space(8.0);
                self.snap_menu(ui);
                if self.editor == Editor::Piano {
                    self.channel_menu(ui);
                }
                let used = self.project.clips.iter().filter(|c| c.pattern == self.pattern).count();
                if used > 1 {
                    let tip = "On: a change is heard wherever this part plays. Off: only in this section";
                    ui.checkbox(&mut self.table.all, "Change every section").on_hover_text(tip);
                }
            });
        });
        let before = self.project.patterns[self.pattern].clone();
        let shown = self.pattern;
        match self.editor {
            Editor::Piano => self.piano(ui),
            Editor::Sampler => self.sampler_page(ui),
            _ => {
                Frame::new().inner_margin(8.0).show(ui, |ui| {
                    let pat = &mut self.project.patterns[self.pattern];
                    let bars = pat.steps.div_ceil(16);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Repeats every").color(DIM));
                        for n in [1, 2, 4, 8] {
                            let t = if n == 1 { "1 bar".into() } else { format!("{n} bars") };
                            if ui.selectable_label(bars == n && pat.steps.is_multiple_of(16), t).clicked() {
                                pat.steps = n * 16;
                            }
                        }
                    });
                    ui.add_space(8.0);
                    self.steps(ui);
                });
            }
        }
        if self.pattern == shown && !self.table.all && self.project.patterns[shown] != before {
            let new = std::mem::replace(&mut self.project.patterns[shown], before);
            let own = self.project.own_part(lane, &w, shown, new);
            if own != shown {
                self.pattern = own;
                // The same notes, so the view stays where it is.
                self.piano.shown = Some((self.channel, own));
            }
        }
    }

    fn easy_side(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let r = ui.max_rect();
        ui.painter().vline(r.left() + 0.5, r.y_range(), Stroke::new(1.0, EDGE));
        let page = self.table.page;
        let some = self.playlist.track < LANES && self.project.lane_used(self.playlist.track);
        let page = if some || matches!(page, Page::Section | Page::Song) { page } else { Page::Song };
        match page {
            Page::Part | Page::Track | Page::Section | Page::Song => {}
            _ => {
                Frame::new().inner_margin(Margin::symmetric(10, 10)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("< Back").clicked() {
                            self.table.page = Page::Part;
                        }
                        let what = match page {
                            Page::Sounds => "Sounds for",
                            Page::Effects => "Effects on",
                            Page::Over => "Over the song:",
                            _ => "All settings of",
                        };
                        let name = self.project.lane_look(self.playlist.track).name;
                        ui.add(Label::new(RichText::new(format!("{what} {name}")).font(bold(13.5))).truncate());
                    });
                });
                ui.painter().hline(r.x_range(), ui.cursor().top(), Stroke::new(1.0, EDGE));
            }
        }
        let pad = Frame::new().inner_margin(Margin::symmetric(16, 12));
        match page {
            Page::Part => self.side_part(ui),
            Page::Track => {
                pad.show(ui, |ui| self.side_track(ui));
            }
            Page::Section => {
                pad.show(ui, |ui| self.side_section(ui));
            }
            Page::Song => {
                pad.show(ui, |ui| self.side_song(ui));
            }
            Page::Sounds => {
                self.browser.tab = Tab::Sounds;
                Frame::new().inner_margin(8.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    self.sound_list(ui);
                });
            }
            Page::Effects => {
                pad.show(ui, |ui| {
                    ScrollArea::vertical().id_salt("easy fx").auto_shrink([false, false]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        self.effects(ui);
                    });
                });
            }
            Page::Over => {
                pad.show(ui, |ui| self.side_over(ui));
            }
            Page::Settings => {
                pad.show(ui, |ui| {
                    ScrollArea::both().id_salt("easy all").auto_shrink([false, false]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        if self.editor == Editor::Audio {
                            ui.horizontal_wrapped(|ui| self.audio_header(ui));
                        } else {
                            let was = std::mem::replace(&mut self.settings.advanced, true);
                            self.instrument(ui);
                            self.settings.advanced = was;
                        }
                    });
                });
            }
        }
    }

    fn side_part(&mut self, ui: &mut Ui) {
        let lane = self.playlist.track;
        let look = self.project.lane_look(lane);
        let w = self.span(self.table.section);
        let place = self.project.all_sections().get(self.table.section).map(|s| s.name.clone()).unwrap_or_default();
        let color = col(look.color);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), TOP), Sense::hover());
        let p = ui.painter_at(r);
        let face = Rect::from_min_size(r.min + vec2(1.0, 0.0), vec2(52.0, TOP - 1.0));
        p.rect_filled(face, 0.0, color);
        if let Some(d) = ICONS.iter().find(|i| i.0 == look.icon) {
            icon(&p, face, d.1, 24.0, 24.0, ink(color));
        }
        p.text(pos2(r.left() + 65.0, r.top() + 18.0), Align2::LEFT_CENTER, &look.name, bold(14.5), TEXT);
        let bars = format!("{place}, bars {} to {}", w.start / BAR + 1, w.end / BAR);
        p.text(pos2(r.left() + 65.0, r.top() + 36.0), Align2::LEFT_CENTER, bars, FontId::proportional(12.0), DIM);
        p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, EDGE));
        let filled = self.has_part(lane, &w);
        let audio = self.editor == Editor::Audio;
        let links = Rect::from_min_max(pos2(r.left(), ui.max_rect().bottom() - 126.0), ui.max_rect().max);
        let body = Rect::from_min_max(r.left_bottom(), links.right_top());
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            Frame::new().inner_margin(Margin::symmetric(16, 14)).show(ui, |ui| {
                ScrollArea::vertical().id_salt("part").auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                    self.part_controls(ui, lane, &w, filled, audio);
                });
            });
        });
        ui.scope_builder(UiBuilder::new().max_rect(links), |ui| {
            let n = self.project.inserts[self.insert].fx.len();
            if link(ui, "Effects", &if n > 0 { n.to_string() } else { String::new() }).clicked() {
                self.table.page = Page::Effects;
            }
            if link(ui, "Change over the song", "").clicked() {
                self.table.page = Page::Over;
            }
            if link(ui, "All settings", "").clicked() {
                self.table.page = Page::Settings;
            }
        });
    }

    fn part_controls(&mut self, ui: &mut Ui, lane: usize, w: &Range<u32>, filled: bool, audio: bool) {
        let wide = ui.available_width();
        ui.horizontal(|ui| {
            if !filled {
                if wide_button(ui, "Play here too", wide, true).clicked() && self.project.fill_part(lane, w) {
                    self.pick_part(lane, self.table.section);
                }
                return;
            }
            let main = if self.table.notes { "Done" } else { "Edit notes" };
            if !audio && wide_button(ui, main, wide - 78.0, true).clicked() {
                self.table.notes = !self.table.notes;
            }
            let tip = "Take it out of this section only";
            if wide_button(ui, "Clear", if audio { wide } else { 70.0 }, false).on_hover_text(tip).clicked() {
                self.project.clear_part(lane, w);
                self.playlist.chosen = None;
                self.table.notes = false;
            }
        });
        ui.add_space(8.0);
        if !audio && self.channel < self.project.channels.len() {
            if self.project.lane_channels(lane).len() > 1 {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Instrument").color(DIM));
                    self.channel_menu(ui);
                });
            }
            self.sound_steps(ui);
            if self.project.channels[self.channel].instrument.is_sampler()
                && wide_button(ui, "Edit the sample", wide, false).on_hover_text("Trim, loop and slice it").clicked()
            {
                (self.table.notes, self.editor) = (true, Editor::Sampler);
            }
            let open = match &self.project.channels[self.channel].instrument {
                Instrument::Bass(_) => Some("Open the bass"),
                Instrument::Drums(_) => Some("Open the drums"),
                Instrument::SuperSynth(_) => Some("Open the synth"),
                Instrument::StringsKeys(_) => Some("Open the instrument"),
                _ => None,
            };
            if let Some(name) = open
                && wide_button(ui, name, wide, false).on_hover_text("Everything it can do: all its knobs, movement, patterns and effects").clicked()
            {
                (self.table.notes, self.editor) = (true, Editor::Sampler);
            }
            ui.add_space(6.0);
            let owner = Owner::Channel(self.channel);
            let c = &mut self.project.channels[self.channel];
            if let Instrument::Drums(d) = &mut c.instrument {
                ui.horizontal(|ui| {
                    ui.label("Character");
                    super::drums::all_character(ui, d);
                });
            }
            if let Instrument::Bass(b) = &mut c.instrument {
                ui.horizontal(|ui| {
                    ui.label("Character");
                    super::bass::all_character(ui, b);
                });
            }
            if let Instrument::SuperSynth(s) = &mut c.instrument {
                ui.horizontal(|ui| {
                    ui.label("Character");
                    super::super_synth::all_character(ui, &mut s.core);
                });
            }
            for k in sound::plain_knobs(&c.instrument) {
                match &mut c.instrument {
                    Instrument::Struck(s) => slide(ui, owner, s, k),
                    Instrument::Held(s) => slide(ui, owner, s, k),
                    Instrument::Organ(s) => slide(ui, owner, s, k),
                    Instrument::Synth(s) => slide(ui, owner, s, k),
                    Instrument::Bass(s) => slide(ui, owner, &mut **s, k),
                    Instrument::SuperSynth(s) => slide(ui, owner, &mut **s, k),
                    Instrument::Drums(s) => slide(ui, owner, &mut **s, k),
                    Instrument::Fm(s) => slide(ui, owner, s, k),
                    Instrument::Pluck(s) => slide(ui, owner, s, k),
                    Instrument::Drum(s) => slide(ui, owner, s, k),
                    _ => {}
                }
            }
        }
        let own = self.insert;
        if own > 0 {
            for (kind, name) in [(FxKind::Reverb, "Reverb"), (FxKind::Delay, "Echo")] {
                let bass = !audio && self.project.channels.get(self.channel).is_some_and(|c| c.instrument.is_large());
                let fx = match self.project.channels.get_mut(self.channel).map(|c| &mut c.instrument) {
                    // It has effects of its own, which leave its low layer clean.
                    Some(Instrument::Bass(b)) if bass => &mut b.fx,
                    Some(Instrument::SuperSynth(s)) if bass => &mut s.core.fx,
                    Some(Instrument::Drums(d)) if bass => &mut d.fx,
                    _ => &mut self.project.inserts[own].fx,
                };
                let mut v = sound::wet(fx, kind);
                let text = pct(v);
                if slider(ui, name, &mut v, (0.0, 0.7), false, 0.0, text).changed() {
                    sound::set_wet(fx, kind, v);
                }
            }
        }
        let ins = &mut self.project.inserts[own];
        let text = pan(ins.pan);
        let r = slider(ui, "Left or right", &mut ins.pan, (-1.0, 1.0), false, 0.0, text);
        automate_menu(&r, || (Owner::Insert(own).target("pan"), None));
        let text = fader_db(ins.volume);
        let r = slider(ui, "Volume", &mut ins.volume, (0.0, 1.25), false, 0.8, text);
        automate_menu(&r, || (Owner::Insert(own).target("volume"), None));
    }

    /// The sound's name between two arrows that try its neighbors.
    fn sound_steps(&mut self, ui: &mut Ui) {
        let now = self.project.channels[self.channel].sound.clone();
        let all = presets::all();
        let at = all.iter().position(|p| p.name == now);
        let wide = ui.available_width();
        let mut to = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let next = |by: isize| at.map(|i| (i as isize + by).rem_euclid(all.len() as isize) as usize);
            if wide_button(ui, "<", 38.0, false).on_hover_text("The sound before it").clicked() {
                to = next(-1).or(Some(0));
            }
            let name = if now.is_empty() { "Choose a sound" } else { &now };
            if wide_button(ui, name, wide - 76.0, false).on_hover_text("See all sounds").clicked() {
                self.table.page = Page::Sounds;
            }
            if wide_button(ui, ">", 38.0, false).on_hover_text("The next sound").clicked() {
                to = next(1).or(Some(0));
            }
        });
        if let Some(i) = to {
            self.use_sound(&all[i]);
        }
        self.test_sound(ui, to.is_some());
    }

    fn side_track(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let l = self.playlist.track;
        let look = self.project.lane_look(l);
        let mut new = self.project.lanes.get(l).cloned().unwrap_or_default();
        let old = new.clone();
        ui.label(RichText::new("Track").color(DIM));
        look_fields(ui, &look, &mut new.name, &mut new.icon, &mut new.color, false);
        if new != old {
            *self.project.lane_mut(l) = new;
        }
        ui.add_space(4.0);
        let half = (ui.available_width() - 8.0) / 2.0;
        let mut act = None;
        for pair in [[("Move up", Do::Up), ("Move down", Do::Down)], [("Copy", Do::Copy), ("Hide", Do::Hide)]] {
            ui.horizontal(|ui| {
                for (t, d) in pair {
                    if wide_button(ui, t, half, false).clicked() {
                        act = Some(d);
                    }
                }
            });
        }
        let mut solo = {
            let i = self.project.lane_inserts(l);
            !i.is_empty() && i.iter().all(|i| self.project.inserts[*i].solo)
        };
        if ui.checkbox(&mut solo, "Hear only this").changed() {
            for i in self.project.lane_inserts(l) {
                self.project.inserts[i].solo = solo;
            }
        }
        ui.add_space(12.0);
        if wide_button(ui, "Change its sound", ui.available_width(), true).clicked() {
            self.table.page = Page::Part;
        }
        if wide_button(ui, "Delete track", ui.available_width(), false).clicked() {
            act = Some(Do::Delete);
        }
        if let Some(d) = act {
            let lanes = self.table_rows();
            self.track_do(l, d, &lanes);
            if matches!(d, Do::Delete | Do::Hide) {
                self.table.page = Page::Song;
            }
        }
    }

    fn side_section(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let all = self.project.all_sections();
        let i = self.table.section;
        let Some(s) = all.get(i) else { return };
        ui.label(RichText::new("Section").color(DIM));
        let mut new = s.clone();
        let look = Look {
            name: s.name.clone(),
            icon: crate::tracks::icon(&s.icon).unwrap_or(""),
            color: s.color.unwrap_or_default(),
        };
        look_fields(ui, &look, &mut new.name, &mut new.icon, &mut new.color, false);
        let wide = ui.available_width();
        let mut change = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if wide_button(ui, "-", 44.0, false).clicked() && s.bars > 1 {
                change = Some(Change::Resize {
                    at: i,
                    bars: if s.bars % 4 == 0 && s.bars > 4 { s.bars - 4 } else { s.bars - 1 },
                });
            }
            let mut bars = s.bars;
            let d = DragValue::new(&mut bars).range(1..=256).speed(0.05).suffix(" bars").update_while_editing(false);
            if ui
                .add_sized([wide - 88.0, 32.0], d)
                .on_hover_text("How long it is. Made longer, its music repeats")
                .changed()
            {
                change = Some(Change::Resize { at: i, bars });
            }
            if wide_button(ui, "+", 44.0, false).clicked() {
                change = Some(Change::Resize { at: i, bars: if s.bars % 4 == 0 { s.bars + 4 } else { s.bars + 1 } });
            }
        });
        let half = (wide - 8.0) / 2.0;
        ui.horizontal(|ui| {
            if ui.add_enabled_ui(i > 0, |ui| wide_button(ui, "Move earlier", half, false)).inner.clicked() {
                change = Some(Change::Move { at: i, to: i - 1 });
                self.table.section = i - 1;
            }
            if ui.add_enabled_ui(i + 1 < all.len(), |ui| wide_button(ui, "Move later", half, false)).inner.clicked() {
                change = Some(Change::Move { at: i, to: i + 1 });
                self.table.section = i + 1;
            }
        });
        ui.horizontal(|ui| {
            if wide_button(ui, "Copy", half, false).clicked() {
                change = Some(Change::Copy { at: i, to: i + 1 });
                self.table.section = i + 1;
            }
            if wide_button(ui, "Play from here", half, false).clicked() {
                let start = self.span(i).start;
                self.set_song_mode(true);
                self.send(Cmd::Seek(start as f64));
                self.set_playing(true);
            }
        });
        ui.add_space(12.0);
        if ui.add_enabled_ui(all.len() > 1, |ui| wide_button(ui, "Delete with its music", wide, false)).inner.clicked()
        {
            change = Some(Change::Remove { at: i });
        }
        if new != *s {
            let mut all = all.clone();
            all[i] = new;
            if let Err(e) = self.project.set_sections(all) {
                self.fail(e);
            }
        }
        if let Some(c) = change {
            self.section_change(c);
        }
    }

    fn side_song(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        ui.label(RichText::new("Whole song").font(bold(14.5)));
        ui.add_space(6.0);
        let v = &mut self.project.inserts[0].volume;
        let text = fader_db(*v);
        let r = slider(ui, "Volume", v, (0.0, 1.25), false, 0.8, text);
        automate_menu(&r, || (Owner::Insert(0).target("volume"), None));
        let v = &mut self.project.bpm;
        let text = format!("{v:.0} BPM");
        let r = slider(ui, "Speed", v, (60.0, 200.0), false, 120.0, text);
        automate_menu(&r, || (Target::Tempo, None));
        let v = &mut self.project.swing;
        let text = pct(*v);
        slider(ui, "Swing", v, (0.0, 1.0), false, 0.0, text)
            .on_hover_text("Plays every second step late, for a looser feel");
        ui.add_space(6.0);
        if ui.checkbox(&mut self.metronome, "Tick on every beat to play along to").changed() {
            self.send(Cmd::Metronome(self.metronome));
        }
        ui.add_space(6.0);
        if wide_button(ui, "Effects on the whole song", ui.available_width(), false).clicked() {
            self.insert = 0;
            let rows = self.table_rows();
            if self.playlist.track >= LANES || !self.project.lane_used(self.playlist.track) {
                self.playlist.track = rows.first().copied().unwrap_or(0);
            }
            self.table.page = Page::Effects;
        }
    }

    /// One slider for each section, which together make a curve.
    fn side_over(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        let own = self.insert;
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
        self.table.over = self.table.over.min(all.len() - 1);
        ui.horizontal(|ui| {
            for (i, (name, _)) in all.iter().enumerate() {
                if ui.selectable_label(self.table.over == i, *name).clicked() {
                    self.table.over = i;
                }
            }
        });
        ui.add_space(6.0);
        let target = all[self.table.over].1.clone();
        let Some(s) = auto::setting(&mut self.project, &target) else { return };
        let still = s.range.height(*s.value);
        let sections = self.project.all_sections();
        let curve = self.project.curves.iter().find(|c| c.target == target);
        let (mut at, mut values, mut spots) = (0, vec![], vec![]);
        for s in &sections {
            let mid = at + s.len() / 2;
            let now = curve.filter(|c| c.start <= mid).map(|c| c.at((mid - c.start).min(c.len) as f64));
            values.push(now.unwrap_or(still));
            spots.push((at, mid));
            at += s.len();
        }
        let mut slides = curve.is_some_and(|c| c.points.iter().any(|p| !p.hold));
        let mut changed = false;
        ScrollArea::vertical().id_salt("over").max_height((ui.available_height() - 90.0).max(80.0)).show(ui, |ui| {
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

    fn easy_transport(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        ui.painter().hline(full.x_range(), full.top() + 0.5, Stroke::new(1.0, EDGE));
        let y = full.center().y;
        let at = |x: f32, w: f32| Rect::from_min_size(pos2(full.left() + x, y - 25.0), vec2(w, 50.0));
        let key = |ui: &mut Ui, r: Rect, name: &str, fill: Color32| {
            let resp = ui.interact(r, ui.scope_id().with(name), Sense::click());
            let fill = if resp.hovered() && fill == RAISED { HOVER } else { fill };
            ui.painter().rect(r, 2.0, fill, Stroke::new(1.0, EDGE), StrokeKind::Inside);
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
            resp
        };
        let play = at(16.0, 56.0);
        let resp = key(ui, play, "Play", if self.playing { ACCENT } else { RAISED });
        let c = play.center();
        if self.playing {
            ui.painter().rect_filled(Rect::from_center_size(c, vec2(14.0, 14.0)), 0.0, INK);
        } else {
            let tri = vec![c + vec2(-6.0, -8.0), c + vec2(8.0, 0.0), c + vec2(-6.0, 8.0)];
            ui.painter().add(Shape::convex_polygon(tri, TEXT, Stroke::NONE));
        }
        if resp.on_hover_text("Play or stop (Space)").clicked() {
            if !self.playing && !self.recording {
                self.set_song_mode(true);
            }
            self.set_playing(!self.playing);
        }
        let rec = at(72.0, 50.0);
        let busy = self.recording || self.take.is_some();
        let resp = key(ui, rec, "Record", if busy { RED } else { RAISED });
        ui.painter().circle_filled(rec.center(), 7.0, if busy { INK } else { RED });
        let tip = "Record what you play on the keyboard into the chosen part. For a microphone, use + Record above";
        if resp.on_hover_text(tip).clicked() {
            if self.take.is_some() {
                self.set_playing(false);
            } else {
                let (lane, w) = (self.playlist.track, self.span(self.table.section));
                if !self.recording && !self.table.all && lane < LANES {
                    // What is played goes into this section and not wherever its notes are used.
                    let same = self.project.patterns[self.pattern].clone();
                    self.pattern = self.project.own_part(lane, &w, self.pattern, same);
                }
                self.arm(!self.recording);
            }
        }
        if self.recording && self.song_mode {
            self.arm(false);
        }
        let pos = self.shared.pos();
        let tempo = auto::Tempo::new(&self.project);
        let secs = tempo.secs(pos);
        let t = format!("{}:{:04.1}", (secs / 60.0) as u32, secs % 60.0);
        let p = ui.painter();
        p.text(pos2(full.left() + 140.0, y - 8.0), Align2::LEFT_CENTER, t, FontId::monospace(20.0), TEXT);
        let bar = format!("Bar {}", (pos / BAR as f64) as u32 + 1);
        p.text(pos2(full.left() + 140.0, y + 14.0), Align2::LEFT_CENTER, bar, FontId::proportional(12.5), DIM);

        // ---- the whole song in small ----
        let map = Rect::from_min_max(pos2(full.left() + 240.0, y - 30.0), pos2(full.right() - 176.0, y + 30.0));
        if map.width() > 60.0 {
            let p = ui.painter_at(map);
            p.rect_filled(map, 2.0, EDGE);
            let sections = self.project.all_sections();
            let end = sections.iter().map(Section::len).sum::<u32>().max(BAR);
            let zx = map.width() / end as f32;
            let x_of = |t: f64| map.left() + t as f32 * zx;
            let rows = self.table_rows();
            let gap = (36.0 / rows.len().max(1) as f32).min(5.0);
            for (i, l) in rows.iter().enumerate() {
                let c = col(self.project.lane_look(*l).color);
                let y = map.top() + 20.0 + i as f32 * gap;
                let clips = self.project.clips.iter().filter(|c| c.lane == *l).map(|c| (c.start, c.len));
                for (s, n) in clips.chain(self.project.audio.iter().filter(|c| c.lane == *l).map(|c| (c.start, c.len)))
                {
                    let r = Rect::from_x_y_ranges(x_of(s as f64)..=x_of((s + n) as f64), y..=y + (gap - 2.0).max(1.0));
                    p.rect_filled(r, 0.0, c);
                }
            }
            let mut start = 0;
            for s in &sections {
                let r = Rect::from_x_y_ranges(x_of(start as f64)..=x_of((start + s.len()) as f64), map.y_range());
                let here = (start as f64..(start + s.len()) as f64).contains(&pos);
                let q = p.with_clip_rect(r.intersect(map));
                let c = if here { TEXT } else { DIM };
                q.text(
                    pos2(r.left() + 6.0, map.top() + 10.0),
                    Align2::LEFT_CENTER,
                    &s.name,
                    FontId::proportional(12.0),
                    c,
                );
                p.vline(r.right() - 0.5, map.y_range(), Stroke::new(1.0, LINE_BAR));
                start += s.len();
            }
            p.vline(x_of(pos), map.y_range(), Stroke::new(1.0, Color32::WHITE));
            let resp = ui.interact(map, ui.scope_id().with("map"), Sense::click_and_drag());
            if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.clicked() || resp.dragged()) {
                let t = ((q.x - map.left()) / zx / PPQ as f32).round() * PPQ as f32;
                self.set_song_mode(true);
                self.send(Cmd::Seek(t.clamp(0.0, end as f32 - 1.0) as f64));
            }
            resp.on_hover_text("The whole song. Click to go somewhere");
        }

        // ---- tempo ----
        let right = full.width() - 160.0;
        for (x, name, by) in [(right, "-", -1.0), (right + 104.0, "+", 1.0)] {
            let r = at(x, 40.0);
            let resp = key(ui, r, if by < 0.0 { "Slower" } else { "Faster" }, RAISED);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, name, FontId::proportional(18.0), TEXT);
            if resp.clicked() {
                self.project.bpm = (self.project.bpm.round() + by).clamp(20.0, 400.0);
            }
        }
        let r = at(right + 40.0, 64.0);
        ui.painter().rect_filled(r, 0.0, EDGE);
        let field = Rect::from_min_max(r.min + vec2(2.0, 4.0), pos2(r.right() - 2.0, r.center().y + 6.0));
        ui.scope(|ui| {
            ui.visuals_mut().widgets.inactive.weak_bg_fill = EDGE;
            let d = DragValue::new(&mut self.project.bpm)
                .range(20.0..=400.0)
                .speed(0.2)
                .custom_formatter(|v, _| format!("{}", (v * 100.0).round() / 100.0));
            let resp = ui.put(field, d);
            automate_menu(&resp, || (Target::Tempo, None));
            resp.on_hover_text("Speed in beats per minute. Drag, or click to type");
        });
        ui.painter().text(
            pos2(r.center().x, r.bottom() - 12.0),
            Align2::CENTER_CENTER,
            "BPM",
            FontId::proportional(11.0),
            DIM,
        );
    }
}
