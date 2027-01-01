//! The sampler's screen: the recording as a wave to cut, trim and loop, and ways to get a recording into it.

use super::widgets::*;
use super::*;
use crate::sampling::{self, Grab, Part};
use crate::stretch::{self, Cuts};

/// What of the wave is being dragged.
#[derive(Clone, Copy, PartialEq)]
enum Handle {
    Start,
    End,
    Loop,
    Cut(usize),
}

pub struct State {
    /// The file on screen, and the part of it that shows, from 0 to 1.
    file: String,
    view: (f32, f32),
    held: Option<Handle>,
    /// The slice whose settings show.
    slice: usize,
    sensitivity: f32,
    /// A recording from the microphone, and the channel it is for.
    pub take: Option<(usize, record::Take)>,
    /// What of the song to sample: from which bar, and how many.
    bars: (u32, u32),
    /// A SoundFont to pick a sound from: for which channel, the file and its sounds.
    pub bank: Option<(usize, PathBuf, Vec<(u16, u16, String)>)>,
}
impl Default for State {
    fn default() -> Self {
        State {
            file: String::new(),
            view: (0.0, 1.0),
            held: None,
            slice: 0,
            sensitivity: 0.5,
            take: None,
            bars: (1, 4),
            bank: None,
        }
    }
}

/// What a click in the sampler asks for that needs more than its settings.
enum Ask {
    File,
    Record,
    Cut(Cuts),
    Notes,
    Trim,
    Level,
    Key,
    Fit,
    Upgrade,
}

impl App {
    /// The recording over the whole space, for the panels where notes otherwise are.
    pub fn sampler_page(&mut self, ui: &mut Ui) {
        Frame::new().inner_margin(8.0).show(ui, |ui| {
            if self.project.channels.get(self.channel).is_some_and(|c| c.instrument.is_large()) {
                if large::apart(ui.ctx()) == Some(large::Apart::Instrument) {
                    ui.label(RichText::new("This plugin is open in its own window.").color(DIM));
                    if ui.button("Bring it back").clicked() {
                        large::set_apart(ui.ctx(), None);
                    }
                    return;
                }
                if ui.button("Window").on_hover_text("Opens it in a larger window of its own").clicked() {
                    self.open_instrument();
                }
                ScrollArea::vertical().id_salt("large").auto_shrink([false, false]).show(ui, |ui| self.large(ui));
                return;
            }
            if !self.project.channels.get(self.channel).is_some_and(|c| c.instrument.is_sampler()) {
                let t = "This instrument is not a sampler. Make one of it with Sample it, in its sound settings.";
                ui.label(RichText::new(t).color(DIM));
                return;
            }
            let high = (ui.available_height() - 72.0).clamp(64.0, 360.0);
            ScrollArea::vertical().id_salt("sampler").show(ui, |ui| self.sampler_wave(ui, high));
        });
    }
    /// The recording of the selected sampler as a wave `high` points tall, over the whole width, with what can be
    /// done to it above. Draws nothing for other channels.
    pub fn sampler_wave(&mut self, ui: &mut Ui, high: f32) {
        let mut ask = None;
        let mut play = None;
        let Instrument::Sampler(s) = &mut self.project.channels[self.channel].instrument else { return };
        let smp = self.samples.get(&s.path);
        let x = smp.and_then(|r| r.as_ref().ok()).filter(|x| !x.frames.is_empty()).cloned();
        let st = &mut self.sampler;
        if st.file != s.path {
            (st.file, st.view, st.slice) = (s.path.clone(), (0.0, 1.0), 0);
        }
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                if ui.button("Choose file...").clicked() {
                    ask = Some(Ask::File);
                }
                let mut on = st.take.is_some();
                let tip = "Record a microphone or instrument straight into this sampler. The input is under Options, Audio settings";
                if toggle(ui, &mut on, if st.take.is_some() { "Stop" } else { "Record" }, RED, tip).clicked() {
                    ask = Some(Ask::Record);
                }
                ui.add_enabled_ui(x.is_some(), |ui| {
                    ui.menu_button("Slice", |ui| {
                        ui.label("Cut it into pieces, one per key from C5 upwards");
                        ui.horizontal(|ui| {
                            if ui.button("At every hit").clicked() {
                                ask = Some(Ask::Cut(Cuts::Hits(st.sensitivity)));
                            }
                            ui.add(Slider::new(&mut st.sensitivity, 0.0..=1.0).show_value(false))
                                .on_hover_text("Further right also finds faint hits");
                        });
                        for (n, name) in [(1.0, "Every beat"), (2.0, "Every half bar"), (4.0, "Every bar")] {
                            if ui.button(name).clicked() {
                                // Turned from beats into seconds once the tempo is known.
                                ask = Some(Ask::Cut(Cuts::Every(n)));
                                ui.close();
                            }
                        }
                        for n in [4, 8, 16, 32] {
                            if ui.button(format!("Into {n} equal parts")).clicked() {
                                ask = Some(Ask::Cut(Cuts::Parts(n)));
                            }
                        }
                        if !s.slices.is_empty() {
                            ui.separator();
                            if ui.button("Write the slices as notes in this pattern").clicked() {
                                ask = Some(Ask::Notes);
                            }
                            if ui.button("Remove the slices").clicked() {
                                s.slices.clear();
                                s.pads.clear();
                            }
                        }
                    });
                    ui.menu_button("Tidy", |ui| {
                        for (a, name, tip) in [
                            (Ask::Trim, "Trim the silence", "Moves the start and end to where the sound is"),
                            (Ask::Level, "Make it full level", "Turns it up until its loudest point is nearly full"),
                            (Ask::Key, "Find its note", "So that every key plays its own note. It needs one clear note"),
                            (Ask::Fit, "Fit the tempo", "Stretches it to the song's tempo at the same pitch"),
                        ] {
                            if ui.button(name).on_hover_text(tip).clicked() {
                                ask = Some(a);
                            }
                        }
                    });
                });
                let tip = "Turns it into the large Sampler, which can also stretch, scatter, scratch and hold many recordings. It sounds nearly the same";
                if ui.button("More...").on_hover_text(tip).clicked() {
                    ask = Some(Ask::Upgrade);
                }
                match smp {
                    Some(Err(e)) => ui.colored_label(RED, e),
                    _ if s.path.is_empty() => ui.label(RichText::new("Choose a file or record one").color(DIM)),
                    _ => ui.add(Label::new(RichText::new(&s.path).color(DIM)).truncate()),
                };
            });
            if let Some(k) = wave(ui, st, s, x.as_deref(), high) {
                play = Some(k);
            }
        });
        if let Some(k) = play {
            self.test_key(ui, k);
        }
        if let Some(a) = ask {
            self.sampler_ask(ui, a);
        }
    }

    /// Every setting of the selected sampler, and of the slice that was clicked in its wave.
    pub fn sampler_settings(&mut self, ui: &mut Ui) {
        let owner = Owner::Channel(self.channel);
        let mut ask = None;
        let Instrument::Sampler(s) = &mut self.project.channels[self.channel].instrument else { return };
        let st = &mut self.sampler;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            if !s.slices.is_empty() {
                st.slice = st.slice.min(s.slices.len() - 1);
                let i = st.slice;
                let key = (s.root as usize + i).min(127) as u8;
                let mut remove = false;
                let mut d = s.pad(i);
                section(ui, &format!("Slice {} on {}", i + 1, key_name(key)), |ui| {
                    ui.add(Knob::new(&mut d.level, 0.0..=4.0, 1.0, "Level").fmt(times));
                    ui.add(Knob::new(&mut d.pan, -1.0..=1.0, 0.0, "Pan").fmt(pan));
                    ui.add(Knob::new(&mut d.tune, -24.0..=24.0, 0.0, "Tune").fmt(semis));
                    ui.vertical(|ui| {
                        ui.checkbox(&mut d.reverse, "Reverse");
                        let b = Button::new("Join to the last");
                        remove = ui.add_enabled(i > 0, b).on_hover_text("Takes away the cut before it").clicked();
                    });
                });
                if d != s.pad(i) {
                    *s.pad_mut(i) = d;
                }
                if remove {
                    s.join(i);
                }
            }
            section(ui, "Playback", |ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(if s.slices.is_empty() { "Original key" } else { "First key" });
                        let v = DragValue::new(&mut s.root).range(0..=127).speed(0.1);
                        ui.add(v.custom_formatter(|v, _| key_name(v as u8)));
                    });
                    ui.checkbox(&mut s.one_shot, "Always play to the end");
                });
                ui.checkbox(&mut s.reverse, "Reverse");
                dial(ui, owner, s, "start", "Start", pct);
                dial(ui, owner, s, "end", "End", pct);
                dial(ui, owner, s, "level", "Level", times);
                dial(ui, owner, s, "tune", "Tune", semis);
            });
            section(ui, "Loop", |ui| {
                let tip = "Repeat while the key is held. Needs \"Always play to the end\" off";
                ui.add_enabled(!s.one_shot, Checkbox::new(&mut s.looped, "On")).on_hover_text(tip);
                ui.add_enabled_ui(s.looped && !s.one_shot, |ui| {
                    dial(ui, owner, s, "loop_from", "Back to", pct);
                    dial(ui, owner, s, "loop_fade", "Blend", secs);
                });
            });
            section(ui, "Time", |ui| {
                ui.vertical(|ui| {
                    let mut on = s.file_bpm > 0.0;
                    let tip = "Stretch it to the song's tempo, without changing its pitch";
                    if ui.checkbox(&mut on, "Fit tempo").on_hover_text(tip).clicked() {
                        s.file_bpm = 0.0;
                        if on {
                            ask = Some(Ask::Fit);
                        }
                    }
                    if s.file_bpm > 0.0 {
                        let v = DragValue::new(&mut s.file_bpm).range(20.0..=400.0).speed(0.1).max_decimals(2);
                        ui.add(v.suffix(" BPM")).on_hover_text("The recording's own tempo");
                    }
                });
                ui.add(Knob::new(&mut s.shift, -24.0..=24.0, 0.0, "Pitch only").fmt(semis))
                    .on_hover_text("Moves the pitch and leaves the speed alone");
            });
            shape::panel(ui, owner, s);
        });
        if let Some(a) = ask {
            self.sampler_ask(ui, a);
        }
    }

    fn sampler_ask(&mut self, ui: &Ui, a: Ask) {
        let ch = self.channel;
        match a {
            Ask::File => {
                return self.dialog(ui.ctx(), move |d| {
                    d.add_filter("Sound files", &files::AUDIO).pick_file().map(|p| Job::Relink(ch, p))
                });
            }
            Ask::Record => return self.sampler_record(),
            Ask::Upgrade => {
                let i = &mut self.project.channels[ch].instrument;
                if let Instrument::Sampler(s) = i {
                    *i = Instrument::SuperSampler(Box::new(crate::super_sampler::SuperSampler::from_old(s)));
                }
                return self.say("This is the large Sampler now. Ctrl+Z goes back.");
            }
            _ => {}
        }
        let Instrument::Sampler(s) = &self.project.channels[ch].instrument else { return };
        let path = s.path.clone();
        let Some(x) = self.sound(&path) else { return };
        let (bpm, pattern) = (self.project.bpm, self.pattern);
        let Instrument::Sampler(s) = &mut self.project.channels[ch].instrument else { return };
        match a {
            Ask::Cut(c) => {
                let c = match c {
                    Cuts::Every(beats) => {
                        let own = s.follows().unwrap_or_else(|| tools::own_tempo(s, &x, bpm));
                        Cuts::Every(beats * 60.0 / own)
                    }
                    c => c,
                };
                let n = self.project.slice(ch, &x, c);
                self.say(format!("Cut into {n} slices. Play them from C5 upwards."));
            }
            Ask::Notes => {
                self.project.play_slices(ch, pattern, &x, None);
                self.editor = Editor::Piano;
            }
            Ask::Trim => sampling::trim(s, &x),
            Ask::Level => s.level = sampling::full_level(s, &x),
            Ask::Key => {
                if !s.slices.is_empty() {
                    self.fail("Slices each play at their own pitch. Remove them to tune the whole recording.");
                } else if sampling::find_key(s, &x) {
                    let k = key_name(s.root);
                    self.say(format!("It is a {k}. Every key now plays its own note."));
                } else {
                    self.fail("It has no single clear note. Set the original key by ear.");
                }
            }
            Ask::Fit => {
                s.file_bpm = tools::own_tempo(s, &x, bpm);
                let own = s.file_bpm;
                self.say(format!("Its own tempo looks like {own:.1} BPM. Correct it if that is wrong."));
            }
            Ask::File | Ask::Record | Ask::Upgrade => {}
        }
    }

    /// Starts recording into the selected sampler, or ends it and puts the recording there.
    pub fn sampler_record(&mut self) {
        let Some((ch, mut t)) = self.sampler.take.take() else {
            if self.take.is_some() {
                return self.fail("Stop the other recording first.");
            }
            match record::Take::start(&self.settings.input, "Samples") {
                Ok(t) => {
                    self.sampler.take = Some((self.channel, t));
                    self.say("Recording. Press Stop when you are done.");
                }
                Err(e) => self.fail(e),
            }
            return;
        };
        let r = t.finish();
        if t.first().is_none() {
            let _ = std::fs::remove_file(&t.path); // it holds nothing
            return self.fail("No sound came from the input. Check the microphone and its permission.");
        }
        match r.and_then(|whole| Ok((whole, files::load_audio(&t.path)?))) {
            Ok((whole, x)) => {
                let path = t.path.to_string_lossy().into_owned();
                let mut s = Sampler { path: path.clone(), ..Sampler::default() };
                sampling::trim(&mut s, &x);
                self.samples.insert(path, Ok(Arc::new(x)));
                match self.project.channels.get_mut(ch).map(|c| &mut c.instrument) {
                    // Keeps the filter, envelopes and so on, but not what belonged to the old recording.
                    Some(Instrument::Sampler(old)) => {
                        *old = Sampler {
                            path: s.path,
                            start: s.start,
                            end: s.end,
                            slices: vec![],
                            pads: vec![],
                            loop_from: 0.0,
                            file_bpm: 0.0,
                            ..old.clone()
                        }
                    }
                    Some(Instrument::SuperSampler(old)) => {
                        let added = crate::recordings::add(old, &[t.path.clone()], None, STEP_KEY);
                        if let (Ok(_), Some(r)) = (added, old.recs.last_mut()) {
                            (r.set.start, r.set.end) = (s.start, s.end);
                        }
                    }
                    _ => _ = self.new_track("Recording", Instrument::Sampler(s)),
                }
                if whole {
                    self.say(format!("Recorded to {}.", t.path.display()));
                } else {
                    self.fail("Recorded, but some sound was lost because the computer could not keep up.");
                }
            }
            Err(e) => self.fail(format!("The recording failed: {e}")),
        }
    }

    /// Ways to make a sample of the selected channel.
    pub fn grab_menu(&mut self, ui: &mut Ui) {
        let (ch, pattern) = (self.channel, self.pattern);
        let c = &self.project.channels[ch];
        let name = format!("{} sample", c.name);
        let key = c.instrument.range().map_or(STEP_KEY, |(lo, hi)| STEP_KEY.clamp(lo.min(hi), hi));
        let full = self.project.channels.len() >= MAX_CHANNELS || self.exporting;
        ui.add_enabled_ui(!full, |ui| {
            ui.menu_button("Sample it", |ui| {
                ui.label("Turn its sound into a recording to slice, reverse and stretch");
                let mut from = None;
                if ui.button("What it plays in this pattern").clicked() {
                    from = Some((Part::Pattern(pattern), true));
                }
                if ui.button("The same without the mixer's effects").clicked() {
                    from = Some((Part::Pattern(pattern), false));
                }
                if ui.button(format!("One note, {}", key_name(key))).clicked() {
                    from = Some((Part::Keys(vec![key], BAR / 2), true));
                }
                if let Some((from, effects)) = from {
                    self.grab(Grab { from, channel: Some(ch), insert: None, effects, tail: false, name }, None);
                }
            });
        });
    }
    /// The same for a part of the whole song.
    pub fn grab_song_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("Sample of the song", |ui| {
            let end = self.project.song_len() / self.project.meter.bar();
            let b = &mut self.sampler.bars;
            ui.horizontal(|ui| {
                ui.label("From bar");
                ui.add(DragValue::new(&mut b.0).range(1..=end).speed(0.05));
                ui.label("for");
                ui.add(DragValue::new(&mut b.1).range(1..=64).speed(0.05).suffix(" bars"));
            });
            let (from, n) = ((b.0 - 1) as f64, b.1.min(end + 1 - b.0) as f64);
            if ui.add_enabled(!self.exporting, Button::new("Make it")).clicked() {
                let name = format!("Bars {} to {}", b.0, b.0 + n as u32 - 1);
                let g =
                    Grab { from: Part::Song(from, n), channel: None, insert: None, effects: true, tail: false, name };
                self.grab(g, None);
                ui.close();
            }
        });
    }

    /// Renders a part of the song's own sound into a file. `grabbed` makes the channel for it.
    pub fn grab(&mut self, g: Grab, reply: Option<Sender<mcp::Reply>>) {
        let (song, song_mode, part) = {
            let old = (self.project.clone(), self.pattern);
            let i = g.prepare(&mut self.project);
            let part = g.part(&self.project);
            self.pattern = i.unwrap_or(self.pattern);
            let song = self.compile(true);
            (self.project, self.pattern) = old;
            (song, i.is_none(), part)
        };
        let rate = self.export_rate();
        self.exporting = true;
        self.say("Making a sample...");
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let r = engine::render_part(song, song_mode, rate, part, !g.effects);
            let bare = g.channel.filter(|_| !g.effects).and_then(|i| r.taps.channels.into_iter().nth(i));
            let mut x = bare.unwrap_or(r.master);
            let made = g.finish(&mut x, rate as f32).and_then(|_| {
                let path = record::new_file("Samples", &g.name).map_err(|e| format!("Could not make a file: {e}"))?;
                files::write_wav(&path, &x, rate)?;
                Ok((path, x.len() as f64 / rate as f64))
            });
            let _ = tx.send(Job::Grabbed(g, made, reply));
            ctx.request_repaint();
        });
    }
    pub fn grabbed(&mut self, g: Grab, made: Result<(PathBuf, f64), String>, reply: Option<Sender<mcp::Reply>>) {
        self.exporting = false;
        self.balancing &= reply.is_none();
        let full = self.project.channels.len() >= MAX_CHANNELS;
        let made = made.and_then(|m| if full { Err(format!("The limit is {MAX_CHANNELS} channels.")) } else { Ok(m) });
        let r = match made {
            Ok((path, secs)) => {
                self.commit(); // the person's own work so far stays a separate undo step
                let s = g.sampler(path.to_string_lossy().into_owned(), &self.project);
                let (key, bpm) = (s.root, s.file_bpm);
                // An assistant writes its own parts; a person gets a track to play it on.
                let track = reply.is_none() && self.project.next_lane().is_some();
                let ch = if track {
                    self.new_track(&g.name, Instrument::Sampler(s));
                    self.channel
                } else {
                    self.project.add_channel(&g.name, Instrument::Sampler(s))
                };
                self.commit();
                let who = if reply.is_some() { "AI: made" } else { "Made" };
                self.say(format!("{who} the sample {}. Ctrl+Z takes it out again.", g.name));
                Ok(serde_json::json!({"done": format!("Made the sample {}", g.name), "channel": ch,
                    "insert": self.project.channels[ch].insert, "path": path, "seconds": (secs * 1000.0).round() / 1000.0,
                    "original_key": key_name(key), "file_bpm": bpm}))
            }
            Err(e) => {
                self.fail(e.clone());
                Err(e)
            }
        };
        if let Some(reply) = reply {
            let _ = reply.send(r);
        }
    }
}

/// Draws the recording and lets the pointer change it. Returns the key of a slice that was clicked.
fn wave(ui: &mut Ui, st: &mut State, s: &mut Sampler, x: Option<&Sample>, high: f32) -> Option<u8> {
    let size = vec2(ui.available_width().max(100.0), high);
    let (r, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(r);
    p.rect_filled(r, 3.0, BG);
    let x = x?;
    let (n, secs) = (x.frames.len(), x.frames.len() as f32 / x.rate);
    // Ctrl and the wheel zoom in on the pointer; the wheel alone moves along.
    if let Some(at) = resp.hover_pos() {
        let (zoom, d) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta()));
        let (a, b) = st.view;
        let wide = ((b - a) / zoom).clamp((0.01 / secs).min(1.0), 1.0);
        let t = (at.x - r.left()) / r.width();
        let from = a + (b - a) * t - wide * t - d.x / r.width() * wide;
        let from = from.clamp(0.0, 1.0 - wide);
        st.view = (from, from + wide);
    }
    let (a, b) = st.view;
    let to_x = |t: f32| r.left() + (t - a) / (b - a) * r.width();
    let from_x = |px: f32| (a + (px - r.left()) / r.width() * (b - a)).clamp(0.0, 1.0);
    let sliced = !s.slices.is_empty();
    let looping = s.looped && !s.one_shot && !sliced;

    // What the pointer is on. Cuts come first, because the start and end can lie under them.
    let near = |px: f32| {
        let mut all: Vec<(Handle, f32)> = vec![];
        if sliced {
            all.extend(s.slices.iter().enumerate().map(|(i, t)| (Handle::Cut(i), to_x(t / secs))));
        } else {
            all.extend([(Handle::Start, to_x(s.start)), (Handle::End, to_x(s.end))]);
            if looping {
                all.push((Handle::Loop, to_x(s.loop_from.clamp(s.start, s.end))));
            }
        }
        all.retain(|h| (h.1 - px).abs() < 6.0);
        all.into_iter().min_by(|a, b| (a.1 - px).abs().total_cmp(&(b.1 - px).abs())).map(|h| h.0)
    };
    let on = resp.hover_pos().and_then(|q| near(q.x));
    if resp.drag_started() {
        st.held = ui.input(|i| i.pointer.press_origin()).and_then(|q| near(q.x));
    }
    if let (Some(h), Some(q)) = (st.held, resp.interact_pointer_pos().filter(|_| resp.dragged())) {
        let t = from_x(q.x);
        match h {
            Handle::Start => s.start = t.min(s.end - 0.001).max(0.0),
            Handle::End => s.end = t.max(s.start + 0.001).min(1.0),
            Handle::Loop => s.loop_from = t.clamp(s.start, s.end),
            Handle::Cut(i) if i < s.slices.len() => {
                s.move_cut(i, (t * secs).min(secs - SHORTEST));
                st.slice = i;
            }
            Handle::Cut(_) => {}
        }
    }
    if !ui.input(|i| i.pointer.any_down()) {
        st.held = None;
    }
    if on.is_some() || st.held.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    let mut play = None;
    if let Some(q) = resp.interact_pointer_pos() {
        let t = from_x(q.x) * secs;
        if resp.double_clicked() && on.is_none() {
            s.cut_first(x);
            // Right on a hit, if there is one next to the pointer.
            let mono: Vec<f32> = x.frames.iter().map(|f| f[0] + f[1]).collect();
            let hits = stretch::starts(&mono, x.rate, 0.8).into_iter().map(|h| h as f32 / x.rate);
            let reach = 8.0 / r.width() * (b - a) * secs;
            let hit = hits.min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs())).filter(|h| (h - t).abs() < reach);
            if let Some(i) = s.cut(hit.unwrap_or(t)) {
                st.slice = i;
            }
        } else if resp.clicked() && sliced {
            let i = s.slices.partition_point(|c| *c <= t).saturating_sub(1);
            st.slice = i;
            play = Some((s.root as usize + i).min(127) as u8);
        } else if resp.secondary_clicked()
            && let Some(Handle::Cut(i)) = on
        {
            s.join(i);
        }
    }
    let tip = if sliced {
        "Click a slice to hear it. Double-click to cut. Drag a cut to move it, right-click to remove it.\nCtrl and the wheel zoom"
    } else {
        "Drag the edges to trim. Double-click to cut it into slices.\nCtrl and the wheel zoom"
    };
    if on.is_none() && st.held.is_none() {
        resp.on_hover_text_at_pointer(tip);
    }

    let (w, y) = (r.width() as usize, r.center().y);
    let mark = |i: usize| s.slices.get(i).copied().unwrap_or(secs);
    if sliced {
        let (from, to) = (to_x(mark(st.slice) / secs), to_x(mark(st.slice + 1) / secs));
        p.rect_filled(Rect::from_x_y_ranges(from..=to, r.y_range()), 0.0, RAISED);
    }
    for px in 0..w {
        let at = |px: usize| ((a + (b - a) * px as f32 / w as f32) as f64 * n as f64) as usize;
        let h = (x.peak(at(px), (at(px + 1) - at(px)).max(1)) * s.level).min(1.0) * r.height() / 2.0;
        let t = from_x(r.left() + px as f32);
        let c = if (s.start..=s.end).contains(&t)
            || sliced && t * secs >= s.slices[0] && s.end * secs <= mark(s.slices.len() - 1)
        {
            ACCENT
        } else {
            LINE_BAR
        };
        p.vline(r.left() + px as f32, y - h..=y + h + 0.5, Stroke::new(1.0, c));
    }
    let line = |t: f32, c: Color32| {
        if (a..=b).contains(&t) {
            p.vline(to_x(t), r.y_range(), Stroke::new(1.5, c));
        }
    };
    for (i, t) in s.slices.iter().enumerate() {
        line(t / secs, TEXT);
        let next = to_x(mark(i + 1) / secs);
        let left = to_x(t / secs);
        if next - left > 26.0 && (r.left() - 20.0..r.right()).contains(&left) {
            let name = key_name((s.root as usize + i).min(127) as u8);
            p.text(pos2(left + 3.0, r.top() + 2.0), Align2::LEFT_TOP, name, FontId::proportional(11.0), TEXT);
        }
    }
    if !sliced {
        line(s.start, TEXT);
        line(s.end, TEXT);
        if looping {
            line(s.loop_from.clamp(s.start, s.end), ACCENT);
        }
    }
    play
}
