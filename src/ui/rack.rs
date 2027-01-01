//! Rows of step buttons, and the editor for the selected instrument.

use super::widgets::*;
use super::*;
use crate::presets::Preset;

const CELL: f32 = 21.0;
const ROW: f32 = 27.0;

enum Act {
    Remove(usize),
    Duplicate(usize),
}

/// How the steps show where beats and bars are.
#[derive(Clone, Copy)]
struct Shade {
    beat: u32,
    bar: u32,
}
impl Shade {
    fn of(m: Meter) -> Shade {
        Shade { beat: (m.beat() / STEP).max(1), bar: m.steps() }
    }
    /// The shade changes with every beat, and begins anew with every bar.
    fn light(self, s: u32) -> bool {
        (s % self.bar / self.beat).is_multiple_of(2)
    }
    /// In a bar with an odd number of beats, such as 3/4, two beats of one shade meet, so a line parts them.
    fn line(self, p: &Painter, s: u32, q: Rect) {
        let odd = !self.bar.div_ceil(self.beat).is_multiple_of(2);
        if odd && s > 0 && s.is_multiple_of(self.bar) {
            p.vline(q.left() - 1.5, q.y_range(), Stroke::new(1.5, ACCENT));
        }
    }
}

impl App {
    /// The steps of the track's channels, or of all of them.
    pub fn steps(&mut self, ui: &mut Ui) {
        let mut some = self.project.lane_channels(self.playlist.track.min(LANES - 1));
        if self.all_steps || !some.contains(&self.channel) {
            some = (0..self.project.channels.len()).collect();
        }
        let mut act = None;
        ScrollArea::both().id_salt("rack").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 2.0);
            for i in some {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| self.rack_row(ui, i, &mut act));
                    if i == self.channel {
                        self.pad_rows(ui, i);
                    }
                });
            }
        });
        if !ui.input(|i| i.pointer.any_down()) {
            self.rack_paint = None;
        }
        match act {
            Some(Act::Remove(i)) => {
                self.project.remove_channel(i);
                self.piano.selection.clear();
                self.clamp();
            }
            Some(Act::Duplicate(i)) => {
                self.pull_states();
                let mut c = self.project.channels[i].clone();
                if let Instrument::Plugin(p) = &mut c.instrument {
                    p.id = new_id();
                }
                let inserts = self.project.inserts.clone();
                let n = self.project.add_channel(&c.name, c.instrument.clone());
                self.project.channels[n] = c; // it shares the insert of the first
                self.project.inserts = inserts;
                self.channel = n;
            }
            None => {}
        }
    }

    fn rack_row(&mut self, ui: &mut Ui, i: usize, act: &mut Option<Act>) {
        let c = &mut self.project.channels[i];
        if led(ui, !c.mute, ACCENT, "On or muted. Right-click for solo").clicked() {
            c.mute = !c.mute;
        }
        let (lr, lresp) = ui.allocate_exact_size(vec2(14.0, 20.0), Sense::click());
        ui.painter().text(
            lr.center(),
            Align2::CENTER_CENTER,
            "S",
            FontId::proportional(12.0),
            if c.solo { ACCENT } else { DIM },
        );
        if lresp.on_hover_text("Solo").clicked() {
            c.solo = !c.solo;
        }
        ui.add(Knob::new(&mut c.pan, -1.0..=1.0, 0.0, "Pan").auto(Owner::Channel(i), "pan").size(22.0).fmt(pan));
        ui.add(
            Knob::new(&mut c.volume, 0.0..=1.25, 0.75, "Volume")
                .auto(Owner::Channel(i), "volume")
                .size(22.0)
                .fmt(fader_db),
        );
        let selected = self.channel == i;
        let b = Button::new(RichText::new(&c.name).color(if selected { INK } else { TEXT }))
            .truncate()
            .fill(if selected { col(c.color) } else { RAISED })
            .stroke(Stroke::new(1.0, col(c.color)));
        let r = ui.add_sized([88.0, 21.0], b).on_hover_text("Click to select, double-click for its notes");
        if r.clicked() || r.secondary_clicked() {
            self.pick_channel(i);
        }
        if r.double_clicked() {
            self.editor = Editor::Piano;
        }
        r.context_menu(|ui| {
            let c = &mut self.project.channels[i];
            ui.text_edit_singleline(&mut c.name);
            ui.horizontal(|ui| {
                for p in PALETTE {
                    let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                    ui.painter().rect_filled(r, 3.0, col(p));
                    if resp.clicked() {
                        c.color = p;
                    }
                }
            });
            if ui.button("Open its notes").clicked() {
                self.editor = Editor::Piano;
            }
            if ui.button("Clear its notes in this pattern").clicked() {
                self.project.patterns[self.pattern].notes[i].clear();
                self.piano.selection.clear();
            }
            let room = self.project.channels.len() < MAX_CHANNELS;
            if ui.add_enabled(room, Button::new("Duplicate channel")).clicked() {
                *act = Some(Act::Duplicate(i));
            }
            if ui.button("Delete channel").clicked() {
                *act = Some(Act::Remove(i));
            }
        });

        let color = col(self.project.channels[i].color);
        let shade = Shade::of(self.project.meter);
        let pat = &mut self.project.patterns[self.pattern];
        let steps = pat.steps;
        let len = pat.len();
        let notes = &mut pat.notes[i];
        let plain = is_steps(notes) && !self.project.channels[i].instrument.is_drums();
        let (rect, r) = ui.allocate_exact_size(vec2(steps as f32 * CELL, ROW), Sense::click_and_drag());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let p = ui.painter_at(rect);
        let play = (self.playing && !self.song_mode).then(|| (self.shared.pos() / STEP as f64) as u32);
        if plain {
            for s in 0..steps {
                let q = Rect::from_min_size(
                    pos2(rect.left() + s as f32 * CELL, rect.top() + 2.0),
                    vec2(CELL - 3.0, ROW - 4.0),
                );
                if !ui.is_rect_visible(q) {
                    continue;
                }
                let base = if shade.light(s) { CAP } else { RAISED };
                let on = notes.iter().find(|n| n.start == s * STEP);
                let fill = on.map_or(base, |n| base.lerp_to_gamma(color, 0.45 + 0.55 * n.vel));
                p.rect_filled(q, 3.0, fill);
                shade.line(&p, s, q);
                if play == Some(s) {
                    p.rect_stroke(q, 3.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
                }
            }
            // A quick tap can press and release within one frame, so look at presses too.
            let (down, pressed) = ui.input(|i| {
                let (l, r) = (i.pointer.primary_pressed(), i.pointer.secondary_pressed());
                ((i.pointer.primary_down() || l, i.pointer.secondary_down() || r), l || r)
            });
            let over = ui.input(|i| i.pointer.interact_pos()).filter(|q| rect.contains(*q));
            if (down.0 || down.1)
                && r.contains_pointer()
                && (pressed || self.rack_paint.is_some())
                && let Some(q) = over
            {
                let start = ((q.x - rect.left()) / CELL) as u32 * STEP;
                let has = notes.iter().any(|n| n.start == start);
                let add = *self.rack_paint.get_or_insert(down.0 && !has);
                if add && !has {
                    notes.push(Note::new(start, STEP, STEP_KEY, 0.8));
                } else if !add && has {
                    notes.retain(|n| n.start != start);
                }
            }
            r.on_hover_text_at_pointer("Click for a hit. Set its loudness and pitch under Notes");
        } else {
            p.rect_filled(rect.shrink(1.0), 3.0, BG);
            let lo = notes.iter().map(|n| n.key).min().unwrap_or(0) as f32 - 1.0;
            let hi = notes.iter().map(|n| n.key).max().unwrap_or(0) as f32 + 1.0;
            for n in notes.iter() {
                let x = |t: u32| rect.left() + t as f32 / len as f32 * rect.width();
                let y = rect.bottom() - 3.0 - (n.key as f32 - lo) / (hi - lo) * (rect.height() - 6.0);
                p.rect_filled(
                    Rect::from_min_max(pos2(x(n.start), y - 1.5), pos2(x(n.start + n.len) - 1.0, y + 1.5)),
                    0.0,
                    color,
                );
            }
            if let Some(s) = play {
                p.vline(rect.left() + s as f32 * CELL, rect.y_range(), Stroke::new(1.0, Color32::WHITE));
            }
            if r.on_hover_text("Click to edit these under Notes").clicked() {
                self.channel = i;
                self.piano.selection.clear();
                self.editor = Editor::Piano;
            }
        }
    }

    /// A row of steps for each pad of a Drums channel.
    fn pad_rows(&mut self, ui: &mut Ui, ch: usize) {
        let Instrument::Drums(d) = &self.project.channels[ch].instrument else { return };
        let used = &self.project.patterns[self.pattern].notes[ch];
        let pads: Vec<_> = (d.pads.iter().enumerate())
            .filter(|(_, p)| p.sounds() || used.iter().any(|n| n.key == p.key))
            .map(|(i, p)| (i, p.title(i), p.key))
            .collect();
        let color = col(self.project.channels[ch].color);
        let play = (self.playing && !self.song_mode).then(|| (self.shared.pos() / STEP as f64) as u32);
        let shade = Shade::of(self.project.meter);
        let mut hit = None;
        for (i, name, key) in pads {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    // As wide as what stands before the steps of a channel.
                    ui.add_space(74.0);
                    let b = Button::selectable(self.pad == i, RichText::new(name).size(12.0)).truncate();
                    if ui.add_sized([110.0, 18.0], b).on_hover_text("Click to hear it").clicked() {
                        self.pad = i;
                        hit = Some(key);
                    }
                    let pat = &mut self.project.patterns[self.pattern];
                    let steps = pat.steps;
                    let notes = &mut pat.notes[ch];
                    let (rect, r) = ui.allocate_exact_size(vec2(steps as f32 * CELL, 20.0), Sense::click_and_drag());
                    if !ui.is_rect_visible(rect) {
                        return;
                    }
                    let within = |n: &Note, s: u32| n.key == key && n.start / STEP == s;
                    let p = ui.painter_at(rect);
                    for s in 0..steps {
                        let q = Rect::from_min_size(rect.min + vec2(s as f32 * CELL, 1.0), vec2(CELL - 3.0, 18.0));
                        let base = if shade.light(s) { CAP } else { RAISED };
                        let on = notes.iter().filter(|n| within(n, s)).map(|n| n.vel).fold(None, |a: Option<f32>, v| Some(a.unwrap_or(0.0).max(v)));
                        p.rect_filled(q, 3.0, on.map_or(base, |v| base.lerp_to_gamma(color, 0.45 + 0.55 * v)));
                        shade.line(&p, s, q);
                        let many = notes.iter().filter(|n| within(n, s)).count();
                        if many > 1 {
                            p.text(q.center(), Align2::CENTER_CENTER, many.to_string(), FontId::proportional(11.0), INK);
                        }
                        if play == Some(s) {
                            p.rect_stroke(q, 3.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
                        }
                    }
                    let (down, pressed) = ui.input(|i| (i.pointer.primary_down() || i.pointer.primary_pressed(), i.pointer.primary_pressed()));
                    let over = ui.input(|i| i.pointer.interact_pos()).filter(|q| rect.contains(*q));
                    if down
                        && r.contains_pointer()
                        && (pressed || self.rack_paint.is_some())
                        && let Some(q) = over
                    {
                        let s = ((q.x - rect.left()) / CELL) as u32;
                        let has = notes.iter().any(|n| within(n, s));
                        let add = *self.rack_paint.get_or_insert(!has);
                        if add && !has {
                            notes.push(Note::new(s * STEP, STEP, key, 0.8));
                        } else if !add && has {
                            notes.retain(|n| !within(n, s));
                        }
                    }
                });
            });
        }
        if let Some(k) = hit {
            self.test_key(ui, k);
        }
    }

    /// The menu of ready-made sounds.
    fn preset_menu(&mut self, ui: &mut Ui) -> Option<Preset> {
        let mut chosen = None;
        let now = self.project.channels.get(self.channel).map_or("", |c| &c.sound);
        let name = if now.is_empty() { "Choose a sound" } else { now }.to_string();
        ui.menu_button(name, |ui| {
            let own = &mut self.settings.presets;
            if !own.is_empty() {
                ui.menu_button("My presets", |ui| {
                    let mut gone = None;
                    for (i, p) in own.iter().enumerate() {
                        let r = ui.button(&p.name).on_hover_text("Right-click to delete");
                        if r.clicked() {
                            chosen = Some(p.clone());
                        }
                        r.context_menu(|ui| {
                            if ui.button("Delete this preset").clicked() {
                                gone = Some(i);
                            }
                        });
                    }
                    if let Some(i) = gone {
                        own.remove(i);
                    }
                });
            }
            if let Some(p) = App::sound_menu(ui) {
                chosen = Some(p);
            }
        });
        chosen
    }

    pub fn instrument(&mut self, ui: &mut Ui) {
        if self.channel >= self.project.channels.len() {
            ui.label("Add a channel to start.");
            return;
        }
        let mut preview = false;
        let mut preset = None;
        ui.horizontal_wrapped(|ui| {
            let by = self.sound_steps(ui, |app, ui| preset = app.preset_menu(ui));
            preset = preset.take().or(by);
            preview = ui.button("Test sound").clicked();
            self.grab_menu(ui);
            let c = &mut self.project.channels[self.channel];
            ui.label("Mixer");
            let now = self.project.inserts[c.insert].name.clone();
            ComboBox::from_id_salt("route").width(90.0).selected_text(now).show_ui(ui, |ui| {
                for (i, ins) in self.project.inserts.iter().enumerate() {
                    ui.selectable_value(&mut c.insert, i, format!("{i}  {}", ins.name));
                }
            });
            if !matches!(c.instrument, Instrument::Plugin(_)) {
                ui.menu_button("Save sound", |ui| {
                    ui.label("Save this sound for any song, named");
                    ui.text_edit_singleline(&mut self.preset_name);
                    let name = self.preset_name.trim().to_string();
                    if ui.add_enabled(!name.is_empty(), Button::new("Save")).clicked() {
                        self.settings.presets.retain(|p| p.name != name);
                        self.settings.presets.push(Preset {
                            name,
                            group: String::new(),
                            about: String::new(),
                            instrument: c.instrument.clone(),
                            mono: c.mono,
                            glide: c.glide,
                        });
                        c.sound = self.preset_name.trim().into();
                        self.preset_name.clear();
                    }
                });
            }
        });
        if let Some(p) = &preset {
            self.use_sound(p);
        }
        preview |= preset.is_some();
        self.about_sound(ui);
        let large = self.project.channels[self.channel].instrument.is_large();
        let open = self.editor == Editor::Sampler;
        if self.project.channels[self.channel].instrument.is_sampler() {
            self.channel_row(ui);
            // The large one is open already.
            if !open {
                self.sampler_wave(ui, 64.0);
            }
            self.sampler_settings(ui);
            self.test_sound(ui, preview);
            return;
        }
        self.channel_row(ui);
        if large {
            // The large one is open already.
            if open {
                let apart = large::apart(ui.ctx()) == Some(large::Apart::Instrument);
                let t = if apart { "All of its knobs are in its window." } else { "All of its knobs are on the left." };
                ui.label(RichText::new(t).color(DIM));
            } else {
                self.main_knobs(ui);
                let name = match self.project.channels[self.channel].instrument {
                    Instrument::Bass(_) => "Open the bass",
                    Instrument::Drums(_) => "Open the drums",
                    Instrument::StringsKeys(_) => "Open the instrument",
                    Instrument::SuperSampler(_) => "Open the Sampler",
                    _ => "Open the synth",
                };
                if ui.button(name).on_hover_text("Every knob it has, at the left").clicked() {
                    self.editor = Editor::Sampler;
                }
            }
            self.test_sound(ui, preview);
            return;
        }
        let c = &mut self.project.channels[self.channel];
        let owner = Owner::Channel(self.channel);
        let mut plugin = None;
        let wave = |ui: &mut Ui, id: &str, w: &mut Wave| choose(ui, id, w, Wave::ALL, Wave::label);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            match &mut c.instrument {
                Instrument::Plugin(p) => plugin = Some(p.id),
                Instrument::Bass(_) | Instrument::SuperSynth(_) | Instrument::Drums(_) | Instrument::StringsKeys(_) | Instrument::SuperSampler(_) => {}
                Instrument::Synth(s) => {
                    section(ui, "Oscillators", |ui| {
                        ui.vertical(|ui| {
                            wave(ui, "a", &mut s.wave_a);
                            wave(ui, "b", &mut s.wave_b);
                        });
                        dial(ui, owner, s, "mix", "Osc 1 / 2", pct);
                        if dial(ui, owner, s, "semi_b", "Osc 2 pitch", semis).drag_stopped() {
                            s.semi_b = s.semi_b.round();
                        }
                        dial(ui, owner, s, "detune", "Detune", cents);
                        dial(ui, owner, s, "pulse", "Pulse", pct);
                        dial(ui, owner, s, "sub", "Sub", pct);
                        dial(ui, owner, s, "noise", "Noise", pct);
                    });
                    section(ui, "Unison", |ui| {
                        if dial(ui, owner, s, "unison", "Voices", whole).drag_stopped() {
                            s.unison = s.unison.round();
                        }
                        dial(ui, owner, s, "spread", "Spread", cents);
                        dial(ui, owner, s, "width", "Width", pct);
                    });
                    section(ui, "Volume", |ui| {
                        dial(ui, owner, s, "attack", "Attack", secs);
                        dial(ui, owner, s, "decay", "Decay", secs);
                        dial(ui, owner, s, "sustain", "Sustain", pct);
                        dial(ui, owner, s, "release", "Release", secs);
                    });
                    section(ui, "Filter", |ui| {
                        ui.vertical(|ui| {
                            choose(ui, "filter", &mut s.filter, Filter::ALL, Filter::label);
                            ui.checkbox(&mut s.steep, "Steep");
                        });
                        dial(ui, owner, s, "cutoff", "Cutoff", hz);
                        dial(ui, owner, s, "resonance", "Resonance", pct);
                        dial(ui, owner, s, "env_amount", "Env amount", octaves);
                        dial(ui, owner, s, "env_decay", "Env decay", secs);
                        dial(ui, owner, s, "key_track", "Key track", pct);
                        dial(ui, owner, s, "vel_cutoff", "Velocity", octaves);
                    });
                    section(ui, "Punch", |ui| {
                        dial(ui, owner, s, "pitch_amount", "Pitch drop", semis);
                        dial(ui, owner, s, "pitch_decay", "Drop time", secs);
                        dial(ui, owner, s, "drive", "Drive", pct);
                    });
                    section(ui, "Wobble", |ui| {
                        ui.vertical(|ui| {
                            wave(ui, "lfo", &mut s.lfo_wave);
                            ui.checkbox(&mut s.lfo_sync, "In time");
                        });
                        if s.lfo_sync {
                            dial(ui, owner, s, "lfo_steps", "Length", steps);
                        } else {
                            dial(ui, owner, s, "lfo_rate", "Speed", hz2);
                        }
                        dial(ui, owner, s, "lfo_pitch", "Pitch", semis);
                        dial(ui, owner, s, "lfo_cutoff", "Filter", octaves);
                        dial(ui, owner, s, "lfo_volume", "Volume", pct);
                    });
                }
                Instrument::Fm(s) => {
                    section(ui, "Modulator A", |ui| {
                        dial(ui, owner, s, "ratio_a", "Ratio", times);
                        dial(ui, owner, s, "amount_a", "Amount", plain);
                        dial(ui, owner, s, "decay_a", "Decay", secs);
                        dial(ui, owner, s, "sustain_a", "Sustain", pct);
                    });
                    section(ui, "Modulator B", |ui| {
                        dial(ui, owner, s, "ratio_b", "Ratio", times);
                        dial(ui, owner, s, "amount_b", "Amount", plain);
                        dial(ui, owner, s, "decay_b", "Decay", secs);
                        dial(ui, owner, s, "sustain_b", "Sustain", pct);
                        dial(ui, owner, s, "feedback", "Feedback", pct);
                        ui.checkbox(&mut s.stack, "B bends A");
                    });
                    section(ui, "Volume", |ui| {
                        dial(ui, owner, s, "attack", "Attack", secs);
                        dial(ui, owner, s, "decay", "Decay", secs);
                        dial(ui, owner, s, "sustain", "Sustain", pct);
                        dial(ui, owner, s, "release", "Release", secs);
                    });
                    section(ui, "Character", |ui| {
                        dial(ui, owner, s, "velocity", "Velocity", pct);
                        dial(ui, owner, s, "detune", "Detune", cents);
                        dial(ui, owner, s, "lfo_rate", "Wobble", hz2);
                        dial(ui, owner, s, "lfo_pitch", "Vibrato", semis);
                        dial(ui, owner, s, "lfo_volume", "Tremolo", pct);
                    });
                }
                Instrument::Pluck(s) => section(ui, "String", |ui| {
                    dial(ui, owner, s, "decay", "Ring", secs);
                    dial(ui, owner, s, "bright", "Brightness", pct);
                    dial(ui, owner, s, "position", "Position", pct);
                    dial(ui, owner, s, "release", "Mute", secs);
                    dial(ui, owner, s, "body", "Body", pct);
                    dial(ui, owner, s, "noise", "Pick", pct);
                    dial(ui, owner, s, "drive", "Drive", pct);
                }),
                Instrument::Struck(s) => {
                    ui.push_id("struck", |ui| sound::struck(ui, owner, s));
                }
                Instrument::Held(s) => {
                    ui.push_id("held", |ui| sound::held(ui, owner, s));
                }
                Instrument::Organ(s) => {
                    ui.push_id("organ", |ui| sound::organ(ui, owner, s));
                }
                Instrument::Drum(d) => section(ui, "Drum", |ui| {
                    ComboBox::from_id_salt("drum").width(90.0).selected_text(d.kind.label()).show_ui(ui, |ui| {
                        for k in DrumKind::ALL {
                            if ui.selectable_label(d.kind == *k, k.label()).clicked() {
                                *d = Drum::new(*k);
                            }
                        }
                    });
                    dial(ui, owner, d, "tune", "Tune", semis);
                    dial(ui, owner, d, "decay", "Decay", secs);
                    dial(ui, owner, d, "tone", "Tone", pct);
                    dial(ui, owner, d, "punch", "Punch", pct);
                    dial(ui, owner, d, "metal", "Metal", pct);
                    dial(ui, owner, d, "drive", "Drive", pct);
                }),
                Instrument::Sampler(_) => {}
            }
        });
        if let Some(id) = plugin {
            self.plugin_panel(ui, id);
        }
        self.test_sound(ui, preview);
    }

    /// Plays one short note when asked to, and ends it in time.
    pub fn test_sound(&mut self, ui: &Ui, preview: bool) {
        if preview {
            // A key that the real instrument has, as near to the middle as it gets.
            let c = &self.project.channels[self.channel];
            let key = match &c.instrument {
                Instrument::Sampler(s) if !s.slices.is_empty() => s.root,
                Instrument::Bass(_) => 36,
                Instrument::Drums(d) => d.pads.get(self.pad).map_or(36, |p| p.key),
                i => i.range().map_or(STEP_KEY, |(lo, hi)| STEP_KEY.clamp(lo.min(hi), hi)),
            };
            self.test_key(ui, key);
        }
        if let Some((ch, k, at)) = self.piano.pending_off {
            if ui.input(|i| i.time) > at {
                self.note_off(ch, k);
                self.piano.pending_off = None;
            }
        }
    }
    pub fn test_key(&mut self, ui: &Ui, key: u8) {
        self.test_hit(ui, key, 0.8);
    }
    /// The page of an instrument that has one of its own.
    pub fn large(&mut self, ui: &mut Ui) {
        // Something wider above it must not make it wider than what can be seen.
        let seen = ui.clip_rect().right() - ui.cursor().left() - 6.0;
        let mut space = ui.available_rect_before_wrap();
        space.set_width(space.width().min(seen.max(240.0)));
        ui.scope_builder(UiBuilder::new().max_rect(space), |ui| {
            self.bass(ui);
            self.super_synth(ui);
            self.drums(ui);
            self.strings_keys(ui);
            self.super_sampler(ui);
        });
    }
    pub fn test_hit(&mut self, ui: &Ui, key: u8, vel: f32) {
        // On and off together would cancel out, so let the note ring for a moment.
        let ch = self.channel;
        if let Some((c, k, _)) = self.piano.pending_off.take() {
            self.note_off(c, k);
        }
        self.note_on(ch, key, vel);
        self.piano.pending_off = Some((ch, key, ui.input(|i| i.time) + 0.6));
    }

    /// What every channel has, whatever plays it.
    fn channel_row(&mut self, ui: &mut Ui) {
        let c = &mut self.project.channels[self.channel];
        let owner = Owner::Channel(self.channel);
        ui.horizontal_wrapped(|ui| {
            let dim = |ui: &mut Ui, t: &str| ui.label(RichText::new(t).color(DIM));
            ui.add(Knob::new(&mut c.pitch, -24.0..=24.0, 0.0, "Pitch").auto(owner, "pitch").size(22.0).fmt(semis));
            dim(ui, "Pitch");
            // These have knobs of their own for it.
            let free = !c.instrument.is_large();
            ui.add_enabled_ui(free, |ui| toggle(ui, &mut c.mono, "Mono", ACCENT, "One note at a time, for basses and leads"));
            ui.add_enabled_ui(c.mono && free, |ui| {
                ui.add(Knob::new(&mut c.glide, 0.0..=2.0, 0.0, "Glide between notes").size(22.0).fmt(secs));
                dim(ui, "Glide");
            });
            ui.add(Knob::new(&mut c.swing, 0.0..=1.0, 1.0, "Share of the song's swing").size(22.0).fmt(pct));
            dim(ui, "Swing");
            dim(ui, "Cut group");
            let v = DragValue::new(&mut c.cut).range(0..=99).speed(0.05);
            ui.add(v.custom_formatter(|v, _| if v == 0.0 { "off".into() } else { format!("{v:.0}") }))
                .on_hover_text("Channels in the same group silence each other, such as closed and open hats");
            dim(ui, "Octave");
            ui.add(DragValue::new(&mut self.octave).range(0..=8).speed(0.05))
                .on_hover_text("What the computer keyboard plays");
        });
    }
}
