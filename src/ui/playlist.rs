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

/// A copied item.
#[derive(Clone)]
enum Copied {
    Pattern(Clip),
    Curve(auto::Curve),
    Audio(AudioClip),
}
impl Copied {
    fn of(i: Item, p: &Project) -> Copied {
        match i {
            Item::Pattern(i) => Copied::Pattern(p.clips[i]),
            Item::Curve(i) => Copied::Curve(p.curves[i].clone()),
            Item::Audio(i) => Copied::Audio(p.audio[i].clone()),
        }
    }
    fn paste(self, p: &mut Project) -> Item {
        match self {
            Copied::Pattern(c) => {
                p.clips.push(c);
                Item::Pattern(p.clips.len() - 1)
            }
            Copied::Curve(c) => {
                p.curves.push(c);
                Item::Curve(p.curves.len() - 1)
            }
            Copied::Audio(c) => {
                p.audio.push(c);
                Item::Audio(p.audio.len() - 1)
            }
        }
    }
    fn start(&mut self) -> &mut u32 {
        match self {
            Copied::Pattern(c) => &mut c.start,
            Copied::Curve(c) => &mut c.start,
            Copied::Audio(c) => &mut c.start,
        }
    }
}

enum Drag {
    /// The items with where they were, and the lane and tick where the drag began.
    Move {
        all: Vec<(Item, usize, u32)>,
        tick: f32,
        lane: usize,
    },
    Select(Pos2),
    Resize {
        i: Item,
    },
    /// The fade at the start of an audio clip, or the one at its end.
    Fade(usize, bool),
    Erase,
    Seek,
}

pub struct State {
    view: View,
    drag: Option<Drag>,
    /// The audio clip whose settings show above.
    pub chosen: Option<usize>,
    pub area: Option<Rect>,
    selection: Vec<Item>,
    clipboard: Vec<Copied>,
}
impl Default for State {
    fn default() -> Self {
        State {
            view: View { x: 0.0, y: 0.0, zx: 0.14 },
            drag: None,
            chosen: None,
            area: None,
            selection: vec![],
            clipboard: vec![],
        }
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
        let secs =
            self.samples.get(&c.path).and_then(|s| s.as_ref().ok()).map(|s| s.frames.len() as f64 / s.rate as f64);
        let mut pitch = c.pitch;
        let v = DragValue::new(&mut pitch).range(-24.0..=24.0).speed(0.05).max_decimals(2).prefix("Pitch ");
        if ui.add(v).on_hover_text("Semitones up or down").changed() {
            c.keep_part(&tempo, |c| c.pitch = pitch);
        }
        if c.bpm <= 0.0 {
            let mut tape = c.tape;
            let tip = "Let the pitch change the speed too, as on a record player";
            if toggle(ui, &mut tape, "Tape", ACCENT, tip).clicked() {
                c.keep_part(&tempo, |c| c.tape = tape);
            }
        }
        let mut back = c.reverse;
        if toggle(ui, &mut back, "Reverse", ACCENT, "Play it backwards").clicked() {
            c.turn(secs.unwrap_or(0.0), &tempo);
        }
        if c.bpm > 0.0 {
            let mut bpm = c.bpm;
            let v = DragValue::new(&mut bpm).range(20.0..=400.0).speed(0.1).max_decimals(2).suffix(" BPM");
            if ui.add(v).on_hover_text("The recording's own tempo").changed() {
                c.fit(bpm, &tempo);
            }
        }
        let mut sampler = None;
        ui.menu_button("More", |ui| {
            ui.label(RichText::new(&c.name).color(DIM));
            let tip = "How much to leave out where the clip begins";
            let secs = |ui: &mut Ui, v: &mut f32, most: f32, name: &str, tip: &str| {
                let d = DragValue::new(v).range(0.0..=most).speed(0.01).max_decimals(3).prefix(name).suffix(" s");
                ui.add(d).on_hover_text(tip);
            };
            secs(ui, &mut c.offset, 36000.0, "Skip ", tip);
            let tip = "Or drag the handles at the top corners of the clip";
            secs(ui, &mut c.fade_in, 600.0, "Fade in ", tip);
            secs(ui, &mut c.fade_out, 600.0, "Fade out ", tip);
            let tip = "Play this part of the recording from the keys, or slice it";
            sampler = ui.button("Make a sampler of it").on_hover_text(tip).clicked().then(|| c.clone());
        });
        if let Some(c) = sampler
            && self.project.channels.len() < MAX_CHANNELS
            && let Some(x) = self.sound(&c.path)
        {
            let s = crate::sampling::of_clip(&c, &x, &tempo);
            self.channel = self.project.add_channel(&c.name, Instrument::Sampler(s));
            self.say(format!("Added the sampler {}.", c.name));
        }
        true
    }

    fn erase(&mut self, items: Vec<Item>) {
        let gone = |i: Item| items.contains(&i);
        let mut n = 0..;
        self.project.clips.retain(|_| !gone(Item::Pattern(n.next().unwrap_or(0))));
        let mut n = 0..;
        self.project.curves.retain(|_| !gone(Item::Curve(n.next().unwrap_or(0))));
        let mut n = 0..;
        self.project.audio.retain(|_| !gone(Item::Audio(n.next().unwrap_or(0))));
        self.playlist.selection.clear();
        self.playlist.chosen = None;
    }

    /// Cuts a clip in two at a tick.
    fn cut_clip(&mut self, i: Item, at: u32) {
        let (_, start, len) = i.place(&mut self.project);
        let (start, end) = (*start, *start + *len);
        if at <= start || at >= end {
            return;
        }
        let mut part = Copied::of(i, &self.project);
        match &mut part {
            Copied::Pattern(c) => {
                c.offset = (c.offset + at - start) % self.project.patterns[c.pattern].len();
                (c.start, c.len) = (at, end - at);
            }
            Copied::Audio(c) => {
                let tempo = auto::Tempo::new(&self.project);
                c.offset = c.file_secs((at - start) as f64, &tempo) as f32;
                (c.start, c.len) = (at, end - at);
                c.fade_in = 0.0;
                if let Item::Audio(i) = i {
                    self.project.audio[i].fade_out = 0.0;
                }
            }
            Copied::Curve(_) => return self.say("Automation cannot be cut. Add points to it instead."),
        }
        *i.place(&mut self.project).2 = at - start;
        part.paste(&mut self.project);
    }

    /// Select all, copy, cut, paste, duplicate and delete.
    fn clip_keys(&mut self, ui: &mut Ui) {
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
            let p = &self.project;
            let all = (0..p.clips.len()).map(Item::Pattern).chain((0..p.curves.len()).map(Item::Curve));
            self.playlist.selection = all.chain((0..p.audio.len()).map(Item::Audio)).collect();
        }
        let some = self.playlist.selection.clone();
        let copy = |p: &Project| some.iter().map(|i| Copied::of(*i, p)).collect::<Vec<_>>();
        if ui.input_mut(|i| {
            i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace)
        }) {
            self.erase(some.clone());
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::B)) && !some.is_empty() {
            let v = copy(&self.project);
            self.paste_clips(v);
        }
        for e in ui.input(|i| i.events.clone()) {
            match e {
                Event::Copy | Event::Cut if !some.is_empty() => {
                    self.playlist.clipboard = copy(&self.project);
                    // The clipboard needs some text, or the system sends no paste event later.
                    ui.ctx().copy_text(format!("{} clips", some.len()));
                    if matches!(e, Event::Cut) {
                        self.erase(some.clone());
                    }
                }
                Event::Paste(_) if !self.playlist.clipboard.is_empty() => {
                    let v = self.playlist.clipboard.clone();
                    self.paste_clips(v);
                }
                _ => {}
            }
        }
    }

    /// Puts clips straight after the place they were copied from, on a bar line, and selects them.
    fn paste_clips(&mut self, mut v: Vec<Copied>) {
        let end = |c: &Copied| match c {
            Copied::Pattern(c) => c.start + c.len,
            Copied::Curve(c) => c.start + c.len,
            Copied::Audio(c) => c.start + c.len,
        };
        let from = v.iter_mut().map(|c| *c.start()).min().unwrap_or(0);
        let shift = (v.iter().map(end).max().unwrap_or(0) - from).div_ceil(BAR) * BAR;
        // A curve is never doubled over itself, because only the later one would count.
        v.iter_mut().for_each(|c| *c.start() += shift);
        self.playlist.selection = v.iter().map(|c| c.clone().paste(&mut self.project)).collect();
        self.playlist.clipboard = v;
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

        let n = (self.project.clips.len(), self.project.curves.len(), self.project.audio.len());
        self.playlist.selection.retain(|i| match i {
            Item::Pattern(i) => *i < n.0,
            Item::Curve(i) => *i < n.1,
            Item::Audio(i) => *i < n.2,
        });
        let (pressed, right, down, pos, mods) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.secondary_pressed(),
                i.pointer.any_down(),
                i.pointer.interact_pos(),
                i.modifiers,
            )
        });
        let alt = mods.alt;
        // Clips line up on beats at the finest, unless Alt is held.
        let snap = if alt { STEP } else { self.snap.max(PPQ) } as f32;
        let hit = |project: &Project, p: Pos2| {
            Item::find(project, |lane, start, end| {
                lane == lane_at(p.y) && (x_of(start as f32)..x_of(end as f32)).contains(&p.x)
            })
        };
        let near_edge =
            |start: u32, len: u32, x: f32| x > x_of((start + len) as f32) - (len as f32 * zx * 0.3).min(8.0);
        // The handles of an audio clip's fades, at the top of the clip.
        let tempo = auto::Tempo::new(&self.project);
        let fades = |c: &AudioClip| {
            let (start, end) = (c.start as f64, (c.start + c.len) as f64);
            let into = tempo.after(start, c.fade_in as f64).min(end);
            let out = tempo.tick((tempo.secs(end) - c.fade_out as f64).max(0.0)).max(start);
            [into, out].map(|t| x_of(t as f32))
        };
        let fade_at = |project: &Project, i: Item, p: Pos2| {
            let Item::Audio(i) = i else { return None };
            let c = &project.audio[i];
            if p.y > y_of(c.lane) + 14.0 || c.len as f32 * zx < 40.0 {
                return None;
            }
            let near = fades(c).map(|x| (x - p.x).abs() < 9.0);
            near[0].then_some(Drag::Fade(i, true)).or(near[1].then_some(Drag::Fade(i, false)))
        };
        let mut drag = self.playlist.drag.take();
        if let Some(p) = pos.filter(|_| (pressed || right) && r.contains_pointer()) {
            if grid.contains(p) && p.y < y_of(LANES) {
                if right {
                    drag = Some(Drag::Erase);
                } else if mods.command {
                    drag = Some(Drag::Select(p));
                } else if let Some(i) = hit(&self.project, p).filter(|_| mods.shift) {
                    self.playlist.selection.clear();
                    self.cut_clip(i, ((tick_at(p.x) / snap).round() * snap) as u32);
                } else if let Some(i) = hit(&self.project, p) {
                    if !self.playlist.selection.contains(&i) {
                        self.playlist.selection.clear();
                    }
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
                    let fade = fade_at(&self.project, i, p);
                    let (_, start, len) = i.place(&mut self.project);
                    drag = Some(if let Some(f) = fade {
                        f
                    } else if near_edge(*start, *len, p.x) {
                        Drag::Resize { i }
                    } else {
                        let some = self.playlist.selection.clone();
                        let all = if some.is_empty() { vec![i] } else { some };
                        let place = |i: Item| {
                            let (lane, start, _) = i.place(&mut self.project);
                            (i, *lane, *start)
                        };
                        Drag::Move { all: all.into_iter().map(place).collect(), tick: tick_at(p.x), lane: lane_at(p.y) }
                    });
                } else if !self.playlist.selection.is_empty() {
                    self.playlist.selection.clear(); // a click beside the selection only lets go of it
                } else {
                    self.playlist.chosen = None;
                    let coarse = snap.max(BAR as f32);
                    let step = if alt { snap } else { coarse };
                    let start = ((tick_at(p.x) / step).floor() * step) as u32;
                    let len = self.project.patterns[self.pattern].len();
                    let clips = &mut self.project.clips;
                    clips.push(Clip::new(self.pattern, lane_at(p.y), start, len));
                    let all = vec![(Item::Pattern(clips.len() - 1), lane_at(p.y), start)];
                    drag = Some(Drag::Move { all, tick: tick_at(p.x), lane: lane_at(p.y) });
                }
            } else if p.y < grid.top() && p.x > grid.left() && !right {
                drag = Some(Drag::Seek);
            }
        }
        if let (Some(d), Some(p)) = (&drag, pos) {
            match d {
                Drag::Move { all, tick, lane } => {
                    let first = all.iter().map(|a| a.2).min().unwrap_or(0) as f32;
                    let (top, low) = all.iter().fold((LANES, 0), |a, b| (a.0.min(b.1), a.1.max(b.1)));
                    let dt = (((tick_at(p.x) - tick) / snap).round() * snap).max(-first);
                    let dl = lane_at(p.y) as i64 - *lane as i64;
                    let dl = dl.clamp(-(top as i64), (LANES - 1 - low) as i64);
                    for (i, l, s) in all {
                        let (lane, start, _) = i.place(&mut self.project);
                        *start = (*s as f32 + dt) as u32;
                        *lane = (*l as i64 + dl) as usize;
                    }
                }
                Drag::Select(from) => {
                    let b = Rect::from_two_pos(*from, p);
                    let inside = |i: Item, p: &mut Project| {
                        let (lane, start, len) = i.place(p);
                        let y = y_of(*lane);
                        let r = pos2(x_of(*start as f32), y)..=pos2(x_of((*start + *len) as f32), y + LANE);
                        b.intersects(Rect::from_min_max(*r.start(), *r.end()))
                    };
                    let all = (0..n.0).map(Item::Pattern).chain((0..n.1).map(Item::Curve));
                    let all = all.chain((0..n.2).map(Item::Audio));
                    self.playlist.selection = all.filter(|i| inside(*i, &mut self.project)).collect();
                }
                Drag::Resize { i } => {
                    let end = (tick_at(p.x) / snap).round() * snap;
                    let (_, start, len) = i.place(&mut self.project);
                    *len = (end - *start as f32).max(snap) as u32;
                }
                Drag::Fade(i, first) => {
                    let c = &mut self.project.audio[*i];
                    let (start, end) = (c.start as f64, (c.start + c.len) as f64);
                    let t = (tick_at(p.x) as f64).clamp(start, end);
                    match first {
                        true => c.fade_in = (tempo.secs(t) - tempo.secs(start)) as f32,
                        false => c.fade_out = (tempo.secs(end) - tempo.secs(t)) as f32,
                    }
                }
                Drag::Erase => {
                    if let Some(i) = hit(&self.project, p) {
                        self.erase(vec![i]);
                    }
                }
                Drag::Seek => {
                    let t = ((tick_at(p.x) / PPQ as f32).round() * PPQ as f32).clamp(0.0, song as f32 - 1.0);
                    self.set_song_mode(true);
                    self.send(Cmd::Seek(t as f64));
                }
            }
        }
        if !down && !ui.ctx().egui_wants_keyboard_input() {
            self.clip_keys(ui);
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
            let mute = self.project.lane_mute(l);
            side.rect_filled(row, 2.0, PANEL);
            side.circle_filled(row.left_bottom() + vec2(10.0, -10.0), 4.0, if mute { BG } else { GREEN });
            let c = if mute { LINE_BAR } else { DIM };
            side.with_clip_rect(row.intersect(side.clip_rect())).text(
                row.left_top() + vec2(5.0, 5.0),
                Align2::LEFT_TOP,
                self.project.lane_name(l),
                FontId::proportional(12.0),
                c,
            );
            let r = ui.interact(row.intersect(side.clip_rect()), r.id.with(("lane", l)), Sense::click());
            if r.clicked() {
                self.project.lane_mut(l).mute = !mute;
            }
            r.on_hover_text("Click to mute this track, right-click to name it").context_menu(|ui| {
                let mut name = self.project.lane_name(l);
                let t = ui.text_edit_singleline(&mut name);
                if ui.memory(|m| m.focused().is_none()) {
                    t.request_focus();
                }
                if t.changed() {
                    self.project.lane_mut(l).name = name;
                }
            });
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
            let faint = if self.project.lane_mute(c.lane) { 0.35 } else { 1.0 };
            let color = BG.lerp_to_gamma(col(PALETTE[c.pattern % PALETTE.len()]), faint);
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
            let (start, len, plen) = (c.start as i64, c.len as i64, pat.len() as i64);
            let mut at = -(c.offset as i64);
            while at < len {
                if x_of((start + at + plen) as f32) < seen.left() {
                    at += plen;
                    continue;
                }
                if x_of((start + at) as f32) > seen.right() {
                    break;
                }
                for (ch, n) in all() {
                    let t = at + n.start as i64;
                    if n.start >= pat.len() || !(0..len).contains(&t) {
                        continue;
                    }
                    let x = x_of((start + t) as f32);
                    let y = body.bottom() - (row(ch, n) - lo) / (hi - lo).max(1.0) * (body.height() - 2.0) - 2.0;
                    // One pixel short, so that notes in a row stay apart.
                    let from = (x - seen.left()).round();
                    let to = (from + (n.len as f32 * zx - 1.0).round().max(1.0)).clamp(0.0, cols as f32) as usize;
                    let from = (from.max(0.0) as usize).min(to);
                    let row = ((y - body.top()).max(0.0) as usize).min(rows - 1) * cols;
                    on[row + from..row + to].fill(true);
                }
                at += plen;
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
                    let all = s.frames.len() as f64;
                    let frame = |x: f32| {
                        let at = c.file_secs(((x - b.left()) / zx) as f64, &tempo) * s.rate as f64;
                        (if c.reverse { all - at } else { at }).max(0.0) as usize
                    };
                    let [into, out] = fades(c);
                    let half = std::f32::consts::FRAC_PI_2;
                    let faded = |x: f32| {
                        let a = if x < into { ((x - b.left()) / (into - b.left())).max(0.0) } else { 1.0 };
                        let z = if x > out { ((b.right() - x) / (b.right() - out)).max(0.0) } else { 1.0 };
                        (a * half).sin() * (z * half).sin()
                    };
                    for px in seen.left() as i32..seen.right() as i32 {
                        let (from, to) = (frame(px as f32), frame(px as f32 + 1.0));
                        let pk = s.peak(from.min(to), from.abs_diff(to).max(1)) * c.volume * c.volume;
                        let pk = pk * faded(px as f32);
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
            let near = pos.is_some_and(|p| b.contains(p));
            for (x, on) in fades(c).into_iter().zip([c.fade_in > 0.0, c.fade_out > 0.0]) {
                if (near || on) && b.width() > 40.0 {
                    let at = pos2(x.clamp(b.left() + 4.0, b.right() - 4.0), b.top() + 7.0);
                    bp.circle(at, 4.0, Color32::WHITE, Stroke::new(1.0, Color32::BLACK));
                }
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
        for i in self.playlist.selection.clone() {
            let (lane, start, len) = i.place(&mut self.project);
            let (x, y) = (x_of(*start as f32)..=x_of((*start + *len) as f32) - 1.0, y_of(*lane));
            g.rect_stroke(
                Rect::from_x_y_ranges(x, y + 1.0..=y + LANE - 2.0),
                3.0,
                Stroke::new(2.0, Color32::WHITE),
                StrokeKind::Inside,
            );
        }
        if let (Some(Drag::Select(from)), Some(at)) = (&drag, pos) {
            g.rect_stroke(Rect::from_two_pos(*from, at), 0.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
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
            let fade = fade_at(&self.project, i, h).is_some();
            let (_, start, len) = i.place(&mut self.project);
            let e = fade || near_edge(*start, *len, h.x);
            ui.ctx().set_cursor_icon(if e { CursorIcon::ResizeHorizontal } else { CursorIcon::Grab });
        }
        self.playlist.drag = drag;
    }
}
