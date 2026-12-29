//! Playlist: pattern clips arranged on lanes.

use super::piano::{grid_lines, ruler_labels};
use super::widgets::*;
use super::*;

const NAMES: f32 = 64.0;
const RULER: f32 = 20.0;
const LANE: f32 = 44.0;

/// Something on a playlist track.
#[derive(Clone, Copy, PartialEq)]
enum Item {
    Pattern(usize),
    Curve(usize),
}
impl Item {
    /// Lane, start and length.
    fn place(self, p: &mut Project) -> (&mut usize, &mut u32, &mut u32) {
        match self {
            Item::Pattern(i) => {
                let c = &mut p.clips[i];
                (&mut c.lane, &mut c.start, &mut c.len)
            }
            Item::Curve(i) => {
                let c = &mut p.curves[i];
                (&mut c.lane, &mut c.start, &mut c.len)
            }
        }
    }
    /// The topmost item for which `at` holds, given its lane, start and end.
    fn find(p: &Project, at: impl Fn(usize, u32, u32) -> bool) -> Option<Item> {
        let c = p.curves.iter().rposition(|c| at(c.lane, c.start, c.start + c.len)).map(Item::Curve);
        c.or_else(|| p.clips.iter().rposition(|c| at(c.lane, c.start, c.start + c.len)).map(Item::Pattern))
    }
}

enum Drag {
    Move { i: Item, tick: f32, orig: u32 },
    Resize { i: Item },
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
        let hit = |project: &Project, p: Pos2| {
            Item::find(project, |lane, start, end| {
                lane == lane_at(p.y) && (x_of(start as f32)..x_of(end as f32)).contains(&p.x)
            })
        };
        let near_edge =
            |start: u32, len: u32, x: f32| x > x_of((start + len) as f32) - (len as f32 * zx * 0.3).min(8.0);
        let mut drag = self.playlist.drag.take();
        if let Some(p) = pos.filter(|_| (pressed || right) && r.contains_pointer()) {
            if grid.contains(p) && p.y < y_of(LANES) {
                if right {
                    drag = Some(Drag::Erase);
                } else if let Some(i) = hit(&self.project, p) {
                    match i {
                        // The clicked clip becomes the current pattern, ready to edit or place again.
                        Item::Pattern(i) => {
                            self.pattern = self.project.clips[i].pattern;
                            self.piano.selection.clear();
                        }
                        Item::Curve(i) => self.curve.shown = i,
                    }
                    let (_, start, len) = i.place(&mut self.project);
                    drag = Some(if near_edge(*start, *len, p.x) {
                        Drag::Resize { i }
                    } else {
                        Drag::Move { i, tick: tick_at(p.x), orig: *start }
                    });
                } else {
                    let coarse = snap.max(BAR as f32);
                    let step = if alt { snap } else { coarse };
                    let start = ((tick_at(p.x) / step).floor() * step) as u32;
                    let len = self.project.patterns[self.pattern].len();
                    let clips = &mut self.project.clips;
                    clips.push(Clip { pattern: self.pattern, lane: lane_at(p.y), start, len });
                    drag = Some(Drag::Move { i: Item::Pattern(clips.len() - 1), tick: tick_at(p.x), orig: start });
                }
            } else if p.y < grid.top() && p.x > grid.left() && !right {
                drag = Some(Drag::Seek);
            }
        }
        if let (Some(d), Some(p)) = (&drag, pos) {
            match *d {
                Drag::Move { i, tick, orig } => {
                    let dt = ((tick_at(p.x) - tick) / snap).round() * snap;
                    let (lane, start, _) = i.place(&mut self.project);
                    *start = (orig as f32 + dt).max(0.0) as u32;
                    *lane = lane_at(p.y);
                }
                Drag::Resize { i } => {
                    let end = (tick_at(p.x) / snap).round() * snap;
                    let (_, start, len) = i.place(&mut self.project);
                    *len = (end - *start as f32).max(snap) as u32;
                }
                Drag::Erase => match hit(&self.project, p) {
                    Some(Item::Pattern(i)) => drop(self.project.clips.remove(i)),
                    Some(Item::Curve(i)) => drop(self.project.curves.remove(i)),
                    None => {}
                },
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
        if r.double_clicked()
            && let Some(q) = pos.filter(|p| grid.contains(*p))
        {
            self.editor = match hit(&self.project, q) {
                Some(Item::Curve(_)) => Editor::Curve,
                _ => Editor::Piano,
            };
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
        for (i, c) in self.project.curves.iter().enumerate() {
            let b = Rect::from_min_max(
                pos2(x_of(c.start as f32), y_of(c.lane) + 1.0),
                pos2(x_of((c.start + c.len) as f32) - 1.0, y_of(c.lane) + LANE - 2.0),
            );
            if !b.intersects(grid) {
                continue;
            }
            g.rect_filled(b, 3.0, BG.lerp_to_gamma(GREEN, 0.16));
            let name = self.project.target_name(&c.target);
            let bp = g.with_clip_rect(b.intersect(grid));
            bp.text(b.min + vec2(4.0, 1.0), Align2::LEFT_TOP, name, FontId::proportional(11.0), GREEN);
            curve::draw(&bp, Rect::from_min_max(b.min + vec2(0.0, 16.0), b.max - vec2(0.0, 3.0)), c, GREEN);
            let edge = if i == self.curve.shown { TEXT } else { GREEN.gamma_multiply(0.5) };
            g.rect_stroke(b, 3.0, Stroke::new(1.0, edge), StrokeKind::Inside);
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
            && let Some(i) = hit(&self.project, h)
        {
            let (_, start, len) = i.place(&mut self.project);
            let e = near_edge(*start, *len, h.x);
            ui.ctx().set_cursor_icon(if e { CursorIcon::ResizeHorizontal } else { CursorIcon::Grab });
        }
        self.playlist.drag = drag;
    }
}
