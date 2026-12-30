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
    Audio(usize),
}
impl Item {
    /// Lane, start and length.
    fn place(self, p: &mut Project) -> (&mut usize, &mut u32, &mut u32) {
        match self {
            Item::Pattern(i) => {
                let c = &mut p.clips[i];
                (&mut c.lane, &mut c.start, &mut c.len)
            }
            Item::Audio(i) => {
                let c = &mut p.audio[i];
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
        let c = c.or_else(|| p.audio.iter().rposition(|c| at(c.lane, c.start, c.start + c.len)).map(Item::Audio));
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
    /// The audio clip whose settings show above.
    pub chosen: Option<usize>,
    pub area: Option<Rect>,
}
impl Default for State {
    fn default() -> Self {
        State { view: View { x: 0.0, y: 0.0, zx: 0.14 }, drag: None, chosen: None, area: None }
    }
}

impl App {
    /// Settings of the chosen audio clip, or the button to add one. True if a clip is chosen.
    pub fn audio_header(&mut self, ui: &mut Ui) -> bool {
        let tempo = auto::Tempo::new(&self.project);
        let Some(c) = self.playlist.chosen.and_then(|i| self.project.audio.get_mut(i)) else {
            if ui.button("Add audio...").on_hover_text("Place sound files on the playlist").clicked() {
                self.dialog(ui.ctx(), |d| d.add_filter("Sound files", &files::AUDIO).pick_files().map(Job::Audio));
            }
            return false;
        };
        ui.add(Knob::new(&mut c.volume, 0.0..=1.25, 1.0, "Clip volume").size(22.0).fmt(fader_db));
        let route = self.project.inserts[c.insert].name.clone();
        ComboBox::from_id_salt("clip route").width(90.0).selected_text(route).show_ui(ui, |ui| {
            for (i, ins) in self.project.inserts.iter().enumerate() {
                ui.selectable_value(&mut c.insert, i, &ins.name);
            }
        });
        ui.add(
            DragValue::new(&mut c.offset).range(0.0..=36000.0).speed(0.01).max_decimals(3).prefix("Skip ").suffix(" s"),
        )
        .on_hover_text("How much of the file's start to leave out");
        let mut on = c.bpm > 0.0;
        let tip = "Stretch the recording to the song's tempo, without changing its pitch";
        if toggle(ui, &mut on, "Fit tempo", ACCENT, tip).clicked() {
            let secs = self
                .samples
                .get(&c.path)
                .and_then(|s| s.as_ref().ok())
                .map_or(1.0, |s| s.frames.len() as f64 / s.rate as f64);
            let bpm = if on { crate::stretch::guess(&c.name, secs, self.project.bpm) } else { 0.0 };
            c.fit(bpm, &tempo);
        }
        if c.bpm > 0.0 {
            let mut bpm = c.bpm;
            let v = DragValue::new(&mut bpm).range(20.0..=400.0).speed(0.1).max_decimals(2).suffix(" BPM");
            if ui.add(v).on_hover_text("The recording's own tempo").changed() {
                c.fit(bpm, &tempo);
            }
        }
        ui.label(RichText::new(&c.name).color(DIM));
        true
    }

    pub fn playlist(&mut self, ui: &mut Ui) {
        let (full, r) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let grid = Rect::from_min_max(full.min + vec2(NAMES, RULER), full.max);
        self.playlist.area = Some(full);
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
                    self.playlist.chosen = None;
                    match i {
                        Item::Audio(i) => self.playlist.chosen = Some(i),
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
                    self.playlist.chosen = None;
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
                    Some(Item::Audio(i)) => {
                        self.project.audio.remove(i);
                        self.playlist.chosen = None;
                    }
                    None => {}
                },
                Drag::Seek => {
                    let t = ((tick_at(p.x) / PPQ as f32).round() * PPQ as f32).clamp(0.0, song as f32 - 1.0);
                    self.set_song_mode(true);
                    self.send(Cmd::Seek(t as f64));
                }
            }
        }
        // Sounds dragged in from the browser.
        if let (Some(f), Some(q)) = (r.dnd_release_payload::<browser::Dragged>(), pos.filter(|q| grid.contains(*q))) {
            let start = ((tick_at(q.x) / snap).floor() * snap).max(0.0) as u32;
            self.add_audio(&f.0, Some(lane_at(q.y)), start);
        }
        if !down {
            drag = None;
        }
        if r.double_clicked()
            && let Some(q) = pos.filter(|p| grid.contains(*p))
        {
            self.editor = match hit(&self.project, q) {
                Some(Item::Curve(_)) => Editor::Curve,
                Some(Item::Audio(_)) => Editor::Playlist,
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
            // Mark the pixels that notes cover, then draw each unbroken run once. A dense pattern has
            // far more notes than this small picture can show.
            let seen = body.intersect(grid);
            let (cols, rows) = (seen.width().max(0.0) as usize + 1, body.height() as usize + 1);
            let mut on = vec![false; cols * rows];
            let mut at = 0;
            while at < c.len {
                if x_of((c.start + at + pat.len()) as f32) < seen.left() {
                    at += pat.len();
                    continue;
                }
                if x_of((c.start + at) as f32) > seen.right() {
                    break;
                }
                for (ch, n) in all().filter(|(_, n)| n.start < pat.len() && at + n.start < c.len) {
                    let x = x_of((c.start + at + n.start) as f32);
                    let y = body.bottom() - (row(ch, n) - lo) / (hi - lo).max(1.0) * (body.height() - 2.0) - 2.0;
                    // One pixel short, so that notes in a row stay apart.
                    let from = (x - seen.left()).round();
                    let to = (from + (n.len as f32 * zx - 1.0).round().max(1.0)).clamp(0.0, cols as f32) as usize;
                    let from = (from.max(0.0) as usize).min(to);
                    let row = ((y - body.top()).max(0.0) as usize).min(rows - 1) * cols;
                    on[row + from..row + to].fill(true);
                }
                at += pat.len();
            }
            for (y, line) in on.chunks(cols).enumerate() {
                let mut x = 0;
                for run in line.chunk_by(|a, b| a == b) {
                    if run[0] {
                        let at = pos2(seen.left() + x as f32, body.top() + y as f32);
                        bp.rect_filled(Rect::from_min_size(at, vec2(run.len() as f32, 2.0)), 0.0, color);
                    }
                    x += run.len();
                }
            }
            if c.pattern == self.pattern {
                g.rect_stroke(b, 3.0, Stroke::new(1.0, TEXT), StrokeKind::Inside);
            }
        }
        let tempo = auto::Tempo::new(&self.project);
        for (i, c) in self.project.audio.iter().enumerate() {
            let b = Rect::from_min_max(
                pos2(x_of(c.start as f32), y_of(c.lane) + 1.0),
                pos2(x_of((c.start + c.len) as f32) - 1.0, y_of(c.lane) + LANE - 2.0),
            );
            if !b.intersects(grid) {
                continue;
            }
            let color = Color32::from_rgb(122, 176, 214);
            g.rect_filled(b, 3.0, BG.lerp_to_gamma(color, 0.3));
            g.rect_filled(Rect::from_min_size(b.min, vec2(b.width(), 14.0)), 3.0, color);
            let seen = b.intersect(grid);
            let bp = g.with_clip_rect(seen);
            bp.text(b.min + vec2(4.0, 1.0), Align2::LEFT_TOP, &c.name, FontId::proportional(11.0), Color32::BLACK);
            let mid = b.top() + 15.0 + (b.height() - 16.0) / 2.0;
            match self.samples.get(&c.path) {
                Some(Ok(s)) => {
                    let begin = tempo.secs(c.start as f64);
                    let frame = |x: f32| {
                        let ticks = ((x - b.left()) / zx) as f64;
                        let secs = match c.bpm > 0.0 {
                            true => c.file_secs(ticks),
                            false => tempo.secs(c.start as f64 + ticks) - begin + c.offset as f64,
                        };
                        (secs * s.rate as f64).max(0.0) as usize
                    };
                    for px in seen.left() as i32..seen.right() as i32 {
                        let from = frame(px as f32);
                        let pk = s.peak(from, (frame(px as f32 + 1.0) - from).max(1)) * c.volume * c.volume;
                        let h = pk.min(1.0) * (b.height() - 18.0) / 2.0;
                        bp.vline(px as f32 + 0.5, mid - h..=mid + h + 0.5, Stroke::new(1.0, color));
                    }
                }
                Some(Err(_)) => {
                    let t = "File missing";
                    bp.text(pos2(b.left() + 4.0, mid), Align2::LEFT_CENTER, t, FontId::proportional(11.0), RED);
                }
                None => {}
            }
            if self.playlist.chosen == Some(i) {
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
        if self.project.clips.is_empty() && self.project.audio.is_empty() {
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
