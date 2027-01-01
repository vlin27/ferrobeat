//! Playlist: pattern clips arranged on lanes.

use super::heads::{HEAD, Kind, MIX, SECTIONS, SectionDrag, ink};
use super::piano::{grid_lines, ruler_labels};
use super::widgets::*;
use super::*;

const RULER: f32 = 40.0;

/// What a click on the timeline does. Ctrl, Shift and the right button do the other jobs with any tool.
#[derive(Clone, Copy, PartialEq)]
pub enum Hand {
    Draw,
    Select,
    Cut,
    Erase,
}

/// Something on a playlist track.
#[derive(Clone, Copy, PartialEq)]
pub enum Item {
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
    /// The pattern or setting it is about, by name, to find it again: its number may mean another by the time it is pasted.
    fn about(&self, p: &Project) -> String {
        match self {
            Copied::Pattern(c) => p.patterns.get(c.pattern).map_or(String::new(), |x| x.name.clone()),
            Copied::Curve(c) => p.target_name(&c.target),
            Copied::Audio(_) => String::new(),
        }
    }
    /// The same item for the song as it is now. None when what it is about is gone, or it would begin past the last bar.
    fn still(mut self, about: &str, p: &mut Project) -> Option<Copied> {
        if self.about(p) != about {
            let Copied::Pattern(c) = &mut self else { return None };
            c.pattern = p.patterns.iter().position(|x| x.name == about)?;
        }
        let real = match &mut self {
            Copied::Pattern(c) => {
                c.offset %= p.patterns.get(c.pattern)?.len();
                true
            }
            Copied::Curve(c) => matches!(c.target, Target::Plugin { .. }) || auto::setting(p, &c.target).is_some(),
            Copied::Audio(_) => true,
        };
        (real && *self.start() <= MAX_TICK).then_some(self)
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
    pub view: View,
    drag: Option<Drag>,
    /// The audio clip whose settings show above.
    pub chosen: Option<usize>,
    pub area: Option<Rect>,
    pub selection: Vec<Item>,
    /// With the names of what they are about.
    clipboard: Vec<(Copied, String)>,
    pub hand: Hand,
    /// The track that the panels below show, or `LANES` for a bus.
    pub track: usize,
    /// Tracks that keep their row while something is dragged, even when they are left empty.
    pub held: Vec<usize>,
    pub section: Option<SectionDrag>,
    /// The clip that was clicked last.
    pub picked: Option<usize>,
}
impl State {
    /// Forgets which clips are selected. Their numbers can mean others after an undo or an edit by an AI.
    pub fn let_go(&mut self) {
        self.selection.clear();
    }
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
            hand: Hand::Draw,
            track: 0,
            held: vec![],
            section: None,
            picked: None,
        }
    }
}

impl App {
    /// Settings of the chosen audio clip.
    pub fn audio_header(&mut self, ui: &mut Ui) {
        let tempo = auto::Tempo::new(&self.project);
        let Some(c) = self.playlist.chosen.and_then(|i| self.project.audio.get_mut(i)) else {
            return;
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
            if self.new_track(&c.name, Instrument::Sampler(s)) {
                self.say(format!("Added the sampler {}.", c.name));
            }
        }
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
        let copy = |p: &Project| some.iter().map(|i| Copied::of(*i, p)).map(|c| (c.clone(), c.about(p))).collect::<Vec<_>>();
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
    fn paste_clips(&mut self, mut v: Vec<(Copied, String)>) {
        let end = |c: &Copied| match c {
            Copied::Pattern(c) => c.start + c.len,
            Copied::Curve(c) => c.start + c.len,
            Copied::Audio(c) => c.start + c.len,
        };
        let from = v.iter_mut().map(|c| *c.0.start()).min().unwrap_or(0);
        let bar = self.project.meter.bar();
        let shift = (v.iter().map(|c| end(&c.0)).max().unwrap_or(0) - from).div_ceil(bar) * bar;
        // A curve is never doubled over itself, because only the later one would count.
        v.iter_mut().for_each(|c| *c.0.start() += shift);
        let all = v.len();
        v = v.into_iter().filter_map(|(c, about)| Some((c.still(&about, &mut self.project)?, about))).collect();
        if v.len() < all {
            self.say("Not everything could be pasted: its pattern, track or setting is gone, or the song is at its longest.");
        }
        self.playlist.selection = v.iter().map(|c| c.0.clone().paste(&mut self.project)).collect();
        if !v.is_empty() {
            self.playlist.clipboard = v;
        }
    }

    pub fn playlist(&mut self, ui: &mut Ui) {
        let (full, r) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let mix = if self.show_mixer && full.width() > HEAD + MIX + 200.0 { MIX } else { 0.0 };
        let grid = Rect::from_min_max(full.min + vec2(HEAD, RULER), full.max - vec2(mix, 0.0));
        self.playlist.area = Some(full);
        let song = self.project.song_len();
        if self.playlist.drag.is_none() {
            self.playlist.held.clear();
        }
        let rows = self.track_rows();
        let whole = rows.last().map_or(0.0, |r| r.top + r.high);
        let song_x = (song + self.project.meter.bar() * 8) as f32;
        self.playlist.view.scroll(ui, &r, grid.left(), song_x, whole - grid.height(), (0.01, 2.0));
        let (vx, vy, zx) = (self.playlist.view.x, self.playlist.view.y, self.playlist.view.zx);
        let x_of = |t: f32| grid.left() + (t - vx) * zx;
        // Tracks on screen, in order. One that is hidden is nowhere.
        let lanes: Vec<(usize, f32, f32)> = (rows.iter())
            .filter_map(|r| match r.kind {
                Kind::Lane(l) => Some((l, grid.top() + r.top - vy, r.high)),
                Kind::Bus(_) => None,
            })
            .collect();
        let (mut tops, mut highs) = ([f32::NAN; LANES], [0.0; LANES]);
        lanes.iter().for_each(|(l, y, h)| (tops[*l], highs[*l]) = (*y, *h));
        let y_of = |l: usize| tops[l];
        let h_of = |l: usize| highs[l];
        let bottom = lanes.last().map_or(grid.top(), |l| l.1 + l.2);
        let tick_at = |x: f32| vx + (x - grid.left()) / zx;
        let row_at = |y: f32| lanes.iter().take_while(|l| l.1 + l.2 <= y).count().min(lanes.len().saturating_sub(1));
        let lane_at = |y: f32| lanes.get(row_at(y)).map_or(0, |l| l.0);
        let row_of = |lane: usize| lanes.iter().position(|l| l.0 == lane).unwrap_or(0);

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
        let snap = if alt { STEP } else { self.snap.max(self.project.meter.beat()) } as f32;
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
            if grid.contains(p) && p.y < bottom {
                let hand = self.playlist.hand;
                if right || hand == Hand::Erase {
                    drag = Some(Drag::Erase);
                } else if mods.command || hand == Hand::Select && hit(&self.project, p).is_none() {
                    drag = Some(Drag::Select(p));
                } else if let Some(i) = hit(&self.project, p).filter(|_| mods.shift || hand == Hand::Cut) {
                    self.playlist.selection.clear();
                    self.cut_clip(i, ((tick_at(p.x) / snap).round() * snap) as u32);
                } else if let Some(i) = hit(&self.project, p) {
                    if !self.playlist.selection.contains(&i) {
                        self.playlist.selection.clear();
                    }
                    self.playlist.chosen = None;
                    self.playlist.track = lane_at(p.y);
                    match i {
                        Item::Audio(i) => {
                            self.playlist.chosen = Some(i);
                            self.insert = self.project.audio[i].insert;
                            self.editor = Editor::Audio;
                        }
                        // The clicked clip becomes the current pattern, ready to edit or place again.
                        Item::Pattern(i) => {
                            self.pick_pattern(lane_at(p.y), self.project.clips[i].pattern);
                            self.playlist.picked = Some(i);
                        }
                        Item::Curve(i) => {
                            self.curve.shown = i;
                            self.editor = Editor::Curve;
                        }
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
                } else if let Some(pattern) = self.next_part(lane_at(p.y), tick_at(p.x)).filter(|_| hand == Hand::Draw)
                {
                    self.playlist.track = lane_at(p.y);
                    self.pick_pattern(lane_at(p.y), pattern);
                    let coarse = snap.max(self.project.meter.bar() as f32);
                    let step = if alt { snap } else { coarse };
                    let start = ((tick_at(p.x) / step).floor() * step) as u32;
                    let len = self.project.patterns[self.pattern].len();
                    let clips = &mut self.project.clips;
                    clips.push(Clip::new(self.pattern, lane_at(p.y), start, len));
                    let all = vec![(Item::Pattern(clips.len() - 1), lane_at(p.y), start)];
                    drag = Some(Drag::Move { all, tick: tick_at(p.x), lane: lane_at(p.y) });
                }
            } else if (full.top() + SECTIONS..grid.top()).contains(&p.y) && grid.x_range().contains(p.x) && !right {
                drag = Some(Drag::Seek);
            }
        }
        if let (Some(d), Some(p)) = (&drag, pos) {
            match d {
                Drag::Move { all, tick, lane } => {
                    let first = all.iter().map(|a| a.2).min().unwrap_or(0) as f32;
                    let (top, low) = all.iter().fold((LANES, 0), |a, b| (a.0.min(row_of(b.1)), a.1.max(row_of(b.1))));
                    let dt = (((tick_at(p.x) - tick) / snap).round() * snap).max(-first);
                    let dl = row_at(p.y) as i64 - row_of(*lane) as i64;
                    let dl = dl.clamp(-(top as i64), (lanes.len() - 1 - low) as i64);
                    self.playlist.held = lanes.iter().map(|l| l.0).collect();
                    for (i, l, s) in all {
                        let (lane, start, _) = i.place(&mut self.project);
                        *start = (*s as f32 + dt) as u32;
                        *lane = lanes[(row_of(*l) as i64 + dl) as usize].0;
                    }
                }
                Drag::Select(from) => {
                    let b = Rect::from_two_pos(*from, p);
                    let inside = |i: Item, p: &mut Project| {
                        let (lane, start, len) = i.place(p);
                        let (y, high) = (y_of(*lane), h_of(*lane));
                        let r = pos2(x_of(*start as f32), y)..=pos2(x_of((*start + *len) as f32), y + high);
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
                    let beat = self.project.meter.beat() as f32;
                    let t = ((tick_at(p.x) / beat).round() * beat).clamp(0.0, song as f32 - 1.0);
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
                Some(Item::Audio(_)) => Editor::Audio,
                _ => Editor::Piano,
            };
        }

        let p = ui.painter_at(full);
        p.rect_filled(full, 0.0, BG);
        let g = ui.painter_at(grid);
        let meter = self.project.meter;
        grid_lines(&g, grid, vx, zx, meter.beat(), meter);
        for r in &rows {
            let y = grid.top() + r.top - vy + r.high - 0.5;
            g.hline(grid.x_range(), y, Stroke::new(1.0, EDGE));
        }
        let ruler = ui.painter_at(Rect::from_min_max(pos2(grid.left(), full.top() + SECTIONS), grid.right_top()));
        ruler_labels(&ruler, full.top() + SECTIONS, vx, zx, grid, meter);
        let looks: Vec<Color32> = (0..LANES).map(|l| col(self.project.lane_look(l).color)).collect();
        for c in &self.project.clips {
            let pat = &self.project.patterns[c.pattern];
            let b = Rect::from_min_max(
                pos2(x_of(c.start as f32), y_of(c.lane)),
                pos2(x_of((c.start + c.len) as f32) - 1.0, y_of(c.lane) + h_of(c.lane) - 1.0),
            );
            if !b.intersects(grid) {
                continue;
            }
            let faint = if self.project.lane_mute(c.lane) { 0.35 } else { 1.0 };
            let color = BG.lerp_to_gamma(looks[c.lane], faint);
            let bp = g.with_clip_rect(b.intersect(grid));
            // A low track has no room for names on its clips.
            let strip = if h_of(c.lane) >= 34.0 { 15.0 } else { 0.0 };
            let b = Rect::from_min_max(b.min + vec2(0.0, 1.0), b.max - vec2(1.0, 1.0));
            g.rect_filled(b, 4.0, color);
            if strip > 0.0 {
                bp.text(b.min + vec2(4.0, 7.5), Align2::LEFT_CENTER, &pat.name, bold(11.5), ink(color));
            }
            // Miniature of the notes, repeated the way the clip plays.
            let body = Rect::from_min_max(pos2(b.left(), b.top() + strip + 3.0), b.max - vec2(0.0, 3.0));
            notes_picture(&bp, body, body.intersect(grid), pat, (c.offset, c.len), zx, ink(color));
            if c.pattern == self.pattern && self.playlist.track == c.lane {
                g.rect_stroke(b, 4.0, Stroke::new(1.5, TEXT), StrokeKind::Inside);
            }
        }
        for (i, c) in self.project.audio.iter().enumerate() {
            let b = Rect::from_min_max(
                pos2(x_of(c.start as f32), y_of(c.lane)),
                pos2(x_of((c.start + c.len) as f32) - 1.0, y_of(c.lane) + h_of(c.lane) - 1.0),
            );
            if !b.intersects(grid) {
                continue;
            }
            let faint = if self.project.lane_mute(c.lane) { 0.35 } else { 1.0 };
            let color = BG.lerp_to_gamma(looks[c.lane], faint);
            let b = Rect::from_min_max(b.min + vec2(0.0, 1.0), b.max - vec2(1.0, 1.0));
            g.rect_filled(b, 4.0, color);
            let seen = b.intersect(grid);
            let bp = g.with_clip_rect(seen);
            bp.text(b.min + vec2(4.0, 7.5), Align2::LEFT_CENTER, &c.name, bold(11.5), ink(color));
            let mid = b.top() + 15.0 + (b.height() - 15.0) / 2.0;
            match self.samples.get(&c.path) {
                Some(Ok(s)) => {
                    let body = Rect::from_min_max(b.min + vec2(0.0, 15.0), b.max);
                    let [into, out] = fades(c);
                    let half = std::f32::consts::FRAC_PI_2;
                    let faded = |x: f32| {
                        let a = if x < into { ((x - b.left()) / (into - b.left())).max(0.0) } else { 1.0 };
                        let z = if x > out { ((b.right() - x) / (b.right() - out)).max(0.0) } else { 1.0 };
                        (a * half).sin() * (z * half).sin()
                    };
                    wave_picture(&bp, body, seen, s, c, zx, &tempo, faded, ink(color));
                }
                Some(Err(_)) => {
                    let t = "File missing";
                    bp.text(pos2(b.left() + 4.0, mid), Align2::LEFT_CENTER, t, bold(11.0), ink(color));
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
                g.rect_stroke(b, 4.0, Stroke::new(1.5, TEXT), StrokeKind::Inside);
            }
        }
        for (i, c) in self.project.curves.iter().enumerate() {
            let b = Rect::from_min_max(
                pos2(x_of(c.start as f32), y_of(c.lane)),
                pos2(x_of((c.start + c.len) as f32) - 1.0, y_of(c.lane) + h_of(c.lane) - 1.0),
            );
            if !b.intersects(grid) {
                continue;
            }
            // Alone on its track it needs no frame. Over clips it stays see-through.
            let alone = self.project.lane_curves(c.lane);
            let color = if alone { looks[c.lane] } else { CURVE };
            let bp = g.with_clip_rect(b.intersect(grid));
            curve::draw(&bp, b.shrink2(vec2(0.0, 5.0)), c, color, alone);
            if i == self.curve.shown && self.editor == Editor::Curve {
                g.rect_stroke(b, 0.0, Stroke::new(1.0, TEXT), StrokeKind::Inside);
            }
        }
        for i in self.playlist.selection.clone() {
            let (lane, start, len) = i.place(&mut self.project);
            let (x, y) = (x_of(*start as f32)..=x_of((*start + *len) as f32) - 1.0, y_of(*lane));
            let high = h_of(*lane);
            g.rect_stroke(
                Rect::from_x_y_ranges(x, y..=y + high - 1.0),
                4.0,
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
                "Add a track above, or drop sound files here",
                FontId::proportional(16.0),
                DIM,
            );
        }
        let end = x_of(self.project.song_len() as f32);
        g.vline(end, grid.y_range(), Stroke::new(1.0, DIM));
        if self.song_mode {
            let x = x_of(self.shared.pos() as f32);
            let top = full.top() + SECTIONS;
            p.with_clip_rect(Rect::from_min_max(pos2(grid.left(), top), grid.max)).vline(
                x,
                top..=full.bottom(),
                Stroke::new(1.0, Color32::WHITE),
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

        let corner = Rect::from_min_max(full.min, grid.left_top());
        p.rect_filled(corner, 0.0, BAR_FILL);
        let bars = format!("{} bars", song / meter.bar());
        p.text(corner.left_bottom() + vec2(10.0, -10.0), Align2::LEFT_CENTER, bars, FontId::proportional(11.5), DIM);
        self.section_band(
            ui,
            Rect::from_min_max(pos2(grid.left(), full.top()), pos2(grid.right(), full.top() + SECTIONS)),
            vx,
            zx,
        );
        let y = grid.top() - vy;
        let mut child = ui.new_child(UiBuilder::new().id_salt("heads").max_rect(full));
        let heads = Rect::from_min_max(corner.left_bottom(), grid.left_bottom());
        child.set_clip_rect(heads.intersect(ui.clip_rect()));
        self.track_heads(&mut child, heads, y, &rows);
        if mix > 0.0 {
            let area = Rect::from_min_max(grid.right_top(), full.max);
            let top = Rect::from_min_max(pos2(area.left(), full.top()), area.right_top());
            p.rect_filled(top, 0.0, BAR_FILL);
            for (x, t, a) in [
                (10.0, "Volume", Align2::LEFT_CENTER),
                (154.0, "dB", Align2::RIGHT_CENTER),
                (174.0, "Pan", Align2::CENTER_CENTER),
                (200.0, "Effects", Align2::LEFT_CENTER),
                (MIX - 62.0, "Reverb", Align2::CENTER_CENTER),
                (MIX - 24.0, "Echo", Align2::CENTER_CENTER),
            ] {
                p.text(pos2(area.left() + x, area.top() - 10.0), a, t, FontId::proportional(11.5), DIM);
            }
            let mut child = ui.new_child(UiBuilder::new().id_salt("mix").max_rect(area));
            child.set_clip_rect(area.intersect(ui.clip_rect()));
            self.track_mix(&mut child, area, y, &rows);
        }
        p.hline(full.x_range(), grid.top() - 0.5, Stroke::new(1.0, EDGE));
        p.vline(grid.left() - 0.5, full.y_range(), Stroke::new(1.0, EDGE));
    }

    /// The pattern that a click on an empty spot of a track places: the one before it, or its first.
    fn next_part(&self, lane: usize, at: f32) -> Option<usize> {
        let p = &self.project;
        let mine = || p.clips.iter().filter(|c| c.lane == lane);
        let before = mine().filter(|c| c.start as f32 <= at).max_by_key(|c| c.start);
        let made = p.lanes.get(lane).and_then(|l| l.channel);
        (before.or(mine().min_by_key(|c| c.start)).map(|c| c.pattern))
            .or_else(|| p.patterns.iter().position(|x| made.is_some_and(|c| !x.notes[c].is_empty())))
            .or((!p.lane_used(lane)).then_some(self.pattern))
    }
}

/// A pattern in miniature, repeated the way a clip of it plays. `part` is how far into the pattern it
/// begins and how long it goes on, and `seen` what of the picture is on screen.
pub fn notes_picture(p: &Painter, body: Rect, seen: Rect, pat: &Pattern, part: (u32, u32), zx: f32, color: Color32) {
    let all = || pat.notes.iter().enumerate().flat_map(|(ch, v)| v.iter().map(move |n| (ch, n)));
    let drums = all().all(|(_, n)| n.key == STEP_KEY);
    let row = |ch: usize, n: &Note| if drums { -(ch as f32) } else { n.key as f32 };
    let (lo, hi) = all().fold((f32::MAX, f32::MIN), |a, (c, n)| (a.0.min(row(c, n)), a.1.max(row(c, n))));
    if seen.width() <= 0.0 || body.height() <= 0.0 {
        return;
    }
    // Mark the pixels that notes cover, then draw each unbroken run once. A dense pattern has
    // far more notes than this small picture can show.
    let (cols, rows) = (seen.width() as usize + 1, body.height() as usize + 1);
    let mut on = vec![false; cols * rows];
    let (len, plen) = (part.1 as i64, pat.len() as i64);
    let x_of = |t: i64| body.left() + t as f32 * zx;
    let mut at = -(part.0 as i64);
    while at < len {
        if x_of(at + plen) < seen.left() {
            at += plen;
            continue;
        }
        if x_of(at) > seen.right() {
            break;
        }
        for (ch, n) in all() {
            let t = at + n.start as i64;
            if n.start >= pat.len() || !(0..len).contains(&t) {
                continue;
            }
            // One note or one pitch sits in the middle.
            let up = if hi > lo { (row(ch, n) - lo) / (hi - lo) } else { 0.5 };
            let y = body.bottom() - up * (body.height() - 2.0) - 2.0;
            // One pixel short, so that notes in a row stay apart.
            let from = (x_of(t) - seen.left()).round();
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
                p.rect_filled(Rect::from_min_size(at, vec2(run.len() as f32, 2.0)), 0.0, color);
            }
            x += run.len();
        }
    }
}

/// The sound of an audio clip that starts at the left of `body`.
#[expect(clippy::too_many_arguments, reason = "all of it is plain drawing input")]
pub fn wave_picture(
    p: &Painter,
    body: Rect,
    seen: Rect,
    s: &Sample,
    c: &AudioClip,
    zx: f32,
    tempo: &auto::Tempo,
    faded: impl Fn(f32) -> f32,
    color: Color32,
) {
    let all = s.frames.len() as f64;
    let mid = body.center().y;
    let frame = |x: f32| {
        let at = c.file_secs(((x - body.left()) / zx) as f64, tempo) * s.rate as f64;
        (if c.reverse { all - at } else { at }).max(0.0) as usize
    };
    for px in seen.left() as i32..seen.right() as i32 {
        let (from, to) = (frame(px as f32), frame(px as f32 + 1.0));
        let pk = s.peak(from.min(to), from.abs_diff(to).max(1)) * c.volume * c.volume * faded(px as f32);
        let h = pk.min(1.0) * (body.height() - 3.0) / 2.0;
        p.vline(px as f32 + 0.5, mid - h..=mid + h + 0.5, Stroke::new(1.0, color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copied_clip_finds_its_pattern_or_is_left_out() {
        let mut p = Project::demo(); // Beat, Bass and chords, Melody
        let of = |p: &Project, pattern: usize| {
            let c = Copied::Pattern(Clip::new(pattern, 0, 0, BAR));
            (c.clone(), c.about(p))
        };
        let (chords, melody) = (of(&p, 1), of(&p, 2));
        let at = |c: Option<Copied>| c.map(|c| if let Copied::Pattern(c) = c { c.pattern } else { 99 });
        assert_eq!(at(melody.0.clone().still(&melody.1, &mut p)), Some(2));
        p.remove_pattern(1);
        assert_eq!(at(melody.0.still(&melody.1, &mut p)), Some(1), "it has another number now");
        assert_eq!(at(chords.0.still(&chords.1, &mut p)), None, "it is gone");
        let late = Copied::Pattern(Clip::new(0, 0, MAX_TICK + BAR, BAR));
        assert!(late.still("Beat", &mut p).is_none());
        // A curve of a track that was removed.
        let i = p.add_curve(Owner::Channel(6).target("volume"), 0.5);
        let c = Copied::Curve(p.curves[i].clone());
        let about = c.about(&p);
        p.remove_channel(6);
        assert!(c.still(&about, &mut p).is_none());
    }
}
