//! Playlist: pattern clips arranged on lanes.

use super::piano::{grid_lines, ruler_labels};
use super::widgets::*;
use super::*;

const NAMES: f32 = 64.0;
const RULER: f32 = 20.0;
const LANE: f32 = 44.0;

enum Drag {
    Move { i: usize, tick: f32, orig: u32 },
    Resize { i: usize },
    Erase,
    Seek,
}

pub struct State {
    view: View,
    drag: Option<Drag>,
}
impl Default for State {
    fn default() -> Self {
        State { view: View { x: 0.0, y: 0.0, zx: 0.14 }, drag: None }
    }
}

impl App {
    pub fn playlist(&mut self, ui: &mut Ui) {
        let (full, r) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let grid = Rect::from_min_max(full.min + vec2(NAMES, RULER), full.max);
        let song = self.project.song_len();
        self.playlist.view.scroll(
            ui,
            &r,
            grid.left(),
            (song + BAR * 8) as f32,
            LANES as f32 * LANE - grid.height(),
            (0.01, 2.0),
        );
        let (vx, vy, zx) = (self.playlist.view.x, self.playlist.view.y, self.playlist.view.zx);
        let x_of = |t: f32| grid.left() + (t - vx) * zx;
        let y_of = |l: usize| grid.top() + l as f32 * LANE - vy;
        let tick_at = |x: f32| vx + (x - grid.left()) / zx;
        let lane_at = |y: f32| (((y - grid.top() + vy) / LANE).max(0.0) as usize).min(LANES - 1);

        let (pressed, right, down, pos, alt) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.secondary_pressed(),
                i.pointer.any_down(),
                i.pointer.interact_pos(),
                i.modifiers.alt,
            )
        });
        // Clips line up on beats at the finest, unless Alt is held.
        let snap = if alt { STEP } else { self.snap.max(PPQ) } as f32;
        let hit = |clips: &[Clip], p: Pos2| {
            clips.iter().rposition(|c| {
                c.lane == lane_at(p.y) && (x_of(c.start as f32)..x_of((c.start + c.len) as f32)).contains(&p.x)
            })
        };
        let near_edge = |c: &Clip, x: f32| x > x_of((c.start + c.len) as f32) - (c.len as f32 * zx * 0.3).min(8.0);
        let mut drag = self.playlist.drag.take();
        if let Some(p) = pos.filter(|_| (pressed || right) && r.contains_pointer()) {
            if grid.contains(p) && p.y < y_of(LANES) {
                let clips = &mut self.project.clips;
                if right {
                    drag = Some(Drag::Erase);
                } else if let Some(i) = hit(clips, p) {
                    // The clicked clip becomes the current pattern, ready to edit or place again.
                    self.pattern = clips[i].pattern;
                    self.piano.selection.clear();
                    drag = Some(if near_edge(&clips[i], p.x) {
                        Drag::Resize { i }
                    } else {
                        Drag::Move { i, tick: tick_at(p.x), orig: clips[i].start }
                    });
                } else {
                    let coarse = snap.max(BAR as f32);
                    let step = if alt { snap } else { coarse };
                    let start = ((tick_at(p.x) / step).floor() * step) as u32;
                    let len = self.project.patterns[self.pattern].len();
                    clips.push(Clip { pattern: self.pattern, lane: lane_at(p.y), start, len });
                    drag = Some(Drag::Move { i: clips.len() - 1, tick: tick_at(p.x), orig: start });
                }
            } else if p.y < grid.top() && p.x > grid.left() && !right {
                drag = Some(Drag::Seek);
            }
        }
        if let (Some(d), Some(p)) = (&drag, pos) {
            let clips = &mut self.project.clips;
            match *d {
                Drag::Move { i, tick, orig } => {
                    let dt = ((tick_at(p.x) - tick) / snap).round() * snap;
                    clips[i].start = (orig as f32 + dt).max(0.0) as u32;
                    clips[i].lane = lane_at(p.y);
                }
                Drag::Resize { i } => {
                    let end = (tick_at(p.x) / snap).round() * snap;
                    clips[i].len = (end - clips[i].start as f32).max(snap) as u32;
                }
                Drag::Erase => {
                    if let Some(i) = hit(clips, p) {
                        clips.remove(i);
                    }
                }
                Drag::Seek => {
                    let t = ((tick_at(p.x) / PPQ as f32).round() * PPQ as f32).clamp(0.0, song as f32 - 1.0);
                    self.set_song_mode(true);
                    self.send(Cmd::Seek(t as f64));
                }
            }
        }
        if !down {
            drag = None;
        }
        if r.double_clicked() && pos.is_some_and(|p| grid.contains(p)) {
            self.editor = Editor::Piano;
        }

        let p = ui.painter_at(full);
        p.rect_filled(full, 0.0, BG);
        let g = ui.painter_at(grid);
        for l in 0..LANES {
            let row = Rect::from_min_size(pos2(grid.left(), y_of(l)), vec2(grid.width(), LANE));
            g.rect_filled(
                row,
                0.0,
                if l % 2 == 0 { Color32::from_rgb(38, 43, 50) } else { Color32::from_rgb(34, 38, 44) },
            );
        }
        grid_lines(&g, grid, vx, zx, PPQ);
        let side = ui.painter_at(Rect::from_min_max(pos2(full.left(), grid.top()), grid.left_bottom()));
        for l in 0..LANES {
            let row = Rect::from_min_size(pos2(full.left(), y_of(l)), vec2(NAMES - 2.0, LANE - 1.0));
            side.rect_filled(row, 2.0, PANEL);
            side.text(
                row.left_center() + vec2(6.0, 0.0),
                Align2::LEFT_CENTER,
                format!("Track {}", l + 1),
                FontId::proportional(12.0),
                DIM,
            );
        }
        let ruler = ui.painter_at(Rect::from_min_max(pos2(grid.left(), full.top()), pos2(full.right(), grid.top())));
        ruler_labels(&ruler, full.top(), vx, zx, grid);
        for c in &self.project.clips {
            let pat = &self.project.patterns[c.pattern];
            let b = Rect::from_min_max(
                pos2(x_of(c.start as f32), y_of(c.lane) + 1.0),
                pos2(x_of((c.start + c.len) as f32) - 1.0, y_of(c.lane) + LANE - 2.0),
            );
            if !b.intersects(grid) {
                continue;
            }
            let color = col(PALETTE[c.pattern % PALETTE.len()]);
            g.rect_filled(b, 3.0, BG.lerp_to_gamma(color, 0.35));
            let head = Rect::from_min_size(b.min, vec2(b.width(), 14.0));
            g.rect_filled(head, 3.0, color);
            let bp = g.with_clip_rect(b.intersect(grid));
            bp.text(b.min + vec2(4.0, 1.0), Align2::LEFT_TOP, &pat.name, FontId::proportional(11.0), Color32::BLACK);
            // Miniature of the notes, repeated the way the clip plays.
            let body = Rect::from_min_max(pos2(b.left(), b.top() + 16.0), b.max - vec2(0.0, 3.0));
            let all = || pat.notes.iter().enumerate().flat_map(|(ch, v)| v.iter().map(move |n| (ch, n)));
            let drums = all().all(|(_, n)| n.key == STEP_KEY);
            let row = |ch: usize, n: &Note| if drums { -(ch as f32) } else { n.key as f32 };
            let (lo, hi) = all().fold((f32::MAX, f32::MIN), |a, (c, n)| (a.0.min(row(c, n)), a.1.max(row(c, n))));
            let mut at = 0;
            while at < c.len {
                for (ch, n) in all().filter(|(_, n)| n.start < pat.len() && at + n.start < c.len) {
                    let x = x_of((c.start + at + n.start) as f32);
                    let y = body.bottom() - (row(ch, n) - lo) / (hi - lo).max(1.0) * (body.height() - 2.0) - 2.0;
                    let w = (n.len as f32 * zx).max(1.5);
                    bp.rect_filled(Rect::from_min_size(pos2(x, y), vec2(w - 0.5, 2.0)), 0.0, color);
                }
                at += pat.len();
            }
            if c.pattern == self.pattern {
                g.rect_stroke(b, 3.0, Stroke::new(1.0, TEXT), StrokeKind::Inside);
            }
        }
        if self.project.clips.is_empty() {
            g.text(
                grid.center(),
                Align2::CENTER_CENTER,
                "Click here to place the current pattern",
                FontId::proportional(16.0),
                DIM,
            );
        }
        let end = x_of(self.project.song_len() as f32);
        g.vline(end, grid.y_range(), Stroke::new(1.0, RED));
        if self.song_mode {
            let x = x_of(self.shared.pos() as f32);
            p.with_clip_rect(Rect::from_min_max(pos2(grid.left(), full.top()), full.max)).vline(
                x,
                full.y_range(),
                Stroke::new(1.5, Color32::WHITE),
            );
        }
        if let Some(h) = pos.filter(|h| grid.contains(*h) && drag.is_none() && r.contains_pointer())
            && let Some(i) = hit(&self.project.clips, h)
        {
            let e = near_edge(&self.project.clips[i], h.x);
            ui.ctx().set_cursor_icon(if e { CursorIcon::ResizeHorizontal } else { CursorIcon::Grab });
        }
        self.playlist.drag = drag;
    }
}
