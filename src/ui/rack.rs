//! Channel rack with step buttons, and the editor for the selected instrument.

use super::widgets::*;
use super::*;
use crate::presets::{self, Preset};

const CELL: f32 = 21.0;
const ROW: f32 = 27.0;

enum Act {
    Remove(usize),
    Duplicate(usize),
}

impl App {
    pub fn rack(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.heading("Channel rack");
            ui.separator();
            let pat = &mut self.project.patterns[self.pattern];
            ui.label("Steps");
            ui.add(DragValue::new(&mut pat.steps).range(1..=256).speed(0.1))
                .on_hover_text("Pattern length; 16 steps is one bar");
            for n in [16, 32, 64] {
                if ui.selectable_label(pat.steps == n, n.to_string()).clicked() {
                    pat.steps = n;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let full = self.project.channels.len() >= MAX_CHANNELS;
                ui.add_enabled_ui(!full, |ui| {
                    ui.menu_button("Add channel", |ui| {
                        if let Some(p) = App::sound_menu(ui) {
                            self.channel = self.project.add_channel(&p.name, p.instrument.clone());
                            p.put_on(&mut self.project.channels[self.channel]);
                        }
                        ui.separator();
                        ui.menu_button("Drum kit", |ui| {
                            for k in presets::kits() {
                                if ui.button(k.name).on_hover_text(k.about).clicked() {
                                    self.channel = self.project.add_kit(k).start;
                                }
                            }
                        });
                        ui.menu_button("Start from scratch", |ui| {
                            for (name, i) in [
                                ("Synth", Instrument::Synth(Synth::default())),
                                ("FM synth", Instrument::Fm(Fm::default())),
                                ("Plucked string", Instrument::Pluck(Pluck::default())),
                                ("Struck or plucked", Instrument::Struck(Struck::default())),
                                ("Bowed, blown or sung", Instrument::Held(Held::default())),
                                ("Organ", Instrument::Organ(Organ::default())),
                            ] {
                                if ui.button(name).clicked() {
                                    self.channel = self.project.add_channel(name, i);
                                }
                            }
                        });
                        if ui.button("VST3 instrument...").clicked() {
                            self.open_picker(plugins::Pick::Instrument);
                        }
                        if ui.button("Sound files...").clicked() {
                            self.dialog(ui.ctx(), |d| {
                                d.add_filter("Sound files", &files::AUDIO).pick_files().map(Job::Samples)
                            });
                        }
                    });
                });
            });
        });
        ui.separator();

        let editor_h = 250.0;
        let mut act = None;
        ScrollArea::both()
            .id_salt("rack")
            .max_height((ui.available_height() - editor_h).max(80.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 2.0);
                for i in 0..self.project.channels.len() {
                    ui.push_id(i, |ui| ui.horizontal(|ui| self.rack_row(ui, i, &mut act)));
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
        ui.separator();
        ScrollArea::vertical().id_salt("inst").auto_shrink([false, false]).show(ui, |ui| self.instrument(ui));
    }

    fn rack_row(&mut self, ui: &mut Ui, i: usize, act: &mut Option<Act>) {
        let c = &mut self.project.channels[i];
        if led(ui, !c.mute, GREEN, "On or muted. Right-click for solo").clicked() {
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
        let b = Button::new(RichText::new(&c.name).color(if selected { Color32::BLACK } else { TEXT }))
            .truncate()
            .fill(if selected { col(c.color) } else { RAISED })
            .stroke(Stroke::new(1.0, col(c.color)));
        let r = ui.add_sized([88.0, 21.0], b).on_hover_text("Click to select, double-click for the piano roll");
        if r.clicked() || r.secondary_clicked() {
            self.channel = i;
            self.piano.selection.clear();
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
            if ui.button("Open in piano roll").clicked() {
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
        let pat = &mut self.project.patterns[self.pattern];
        let steps = pat.steps;
        let len = pat.len();
        let notes = &mut pat.notes[i];
        let plain = is_steps(notes);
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
                let base =
                    if (s / 4) % 2 == 0 { Color32::from_rgb(80, 88, 101) } else { Color32::from_rgb(61, 67, 77) };
                let on = notes.iter().find(|n| n.start == s * STEP);
                let fill = on.map_or(base, |n| base.lerp_to_gamma(color, 0.45 + 0.55 * n.vel));
                p.rect_filled(q, 3.0, fill);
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
            r.on_hover_text_at_pointer("Click for a hit. Set its loudness and pitch in the piano roll");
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
            if r.on_hover_text("Click to edit in the piano roll").clicked() {
                self.channel = i;
                self.piano.selection.clear();
                self.editor = Editor::Piano;
            }
        }
    }

    /// The menu of ready-made sounds.
    fn preset_menu(&mut self, ui: &mut Ui) -> Option<Preset> {
        let mut chosen = None;
        ui.menu_button("Presets", |ui| {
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

    fn instrument(&mut self, ui: &mut Ui) {
        if self.channel >= self.project.channels.len() {
            ui.label("Add a channel to start.");
            return;
        }
        let mut preview = false;
        let mut relink = false;
        let mut slice = None;
        let mut spread = false;
        let mut preset = None;
        let mut easy = false;
        ui.horizontal(|ui| {
            let c = &self.project.channels[self.channel];
            ui.heading(RichText::new(&c.name).color(col(c.color)));
            let both = sound::has_easy(&c.instrument);
            easy = both && !self.settings.advanced;
            if both {
                for (on, name, tip) in [
                    (false, "Easy", "Pick a sound and turn a few knobs"),
                    (true, "Advanced", "Every setting of the same sound"),
                ] {
                    if ui.selectable_label(self.settings.advanced == on, name).on_hover_text(tip).clicked() {
                        self.settings.advanced = on;
                    }
                }
            }
            if !easy {
                preset = self.preset_menu(ui);
            }
            preview = ui.button("Test sound").clicked();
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
                        self.browsing.1.clear();
                    }
                });
            }
        });
        if let Some(p) = preset {
            self.use_sound(&p);
        }
        if easy {
            preview |= self.easy(ui);
            self.test_sound(ui, preview);
            return;
        }
        let c = &mut self.project.channels[self.channel];
        let owner = Owner::Channel(self.channel);
        ui.horizontal(|ui| {
            let dim = |ui: &mut Ui, t: &str| ui.label(RichText::new(t).color(DIM));
            ui.add(Knob::new(&mut c.pitch, -24.0..=24.0, 0.0, "Pitch").auto(owner, "pitch").size(22.0).fmt(semis));
            dim(ui, "Pitch");
            toggle(ui, &mut c.mono, "Mono", ACCENT, "One note at a time, for basses and leads");
            ui.add_enabled_ui(c.mono, |ui| {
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
        let mut plugin = None;
        let wave = |ui: &mut Ui, id: &str, w: &mut Wave| choose(ui, id, w, Wave::ALL, Wave::label);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            match &mut c.instrument {
                Instrument::Plugin(p) => plugin = Some(p.id),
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
                Instrument::Sampler(s) => {
                    let smp = self.samples.get(&s.path);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            relink = ui.button("Choose file...").clicked();
                            ui.menu_button("Slice", |ui| {
                                ui.label("One slice per key, from C5 upwards");
                                if ui.button("At every hit").clicked() {
                                    slice = Some(None);
                                }
                                for n in [4, 8, 16, 32] {
                                    if ui.button(format!("Into {n} equal parts")).clicked() {
                                        slice = Some(Some(n));
                                    }
                                }
                                if !s.slices.is_empty() {
                                    ui.separator();
                                    spread = ui.button("Write the slices as notes in this pattern").clicked();
                                    if ui.button("Remove the slices").clicked() {
                                        s.slices.clear();
                                    }
                                }
                            });
                            match smp {
                                Some(Err(e)) => ui.colored_label(RED, e),
                                _ => ui.add(Label::new(RichText::new(&s.path).color(DIM)).truncate()),
                            };
                        });
                        let size = vec2(ui.available_width().min(560.0), 56.0);
                        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                        let p = ui.painter_at(r);
                        p.rect_filled(r, 3.0, BG);
                        if let Some(Ok(x)) = smp
                            && !x.frames.is_empty()
                        {
                            let (n, w, y) = (x.frames.len(), r.width() as usize, r.center().y);
                            for px in 0..w {
                                let h = x.peak(px * n / w, (n / w).max(1)).min(1.0) * r.height() / 2.0;
                                let used = !s.slices.is_empty() || (s.start..=s.end).contains(&(px as f32 / w as f32));
                                let c = if used { ACCENT } else { LINE_BAR };
                                p.vline(r.left() + px as f32, y - h..=y + h + 0.5, Stroke::new(1.0, c));
                            }
                            for t in &s.slices {
                                let x = r.left() + t * x.rate / n as f32 * r.width();
                                p.vline(x, r.y_range(), Stroke::new(1.0, TEXT));
                            }
                        }
                    });
                    section(ui, "Playback", |ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label("Original key");
                                let v = DragValue::new(&mut s.root).range(0..=127).speed(0.1);
                                ui.add(v.custom_formatter(|v, _| key_name(v as u8)));
                            });
                            ui.checkbox(&mut s.one_shot, "Always play to the end");
                        });
                        ui.vertical(|ui| {
                            ui.checkbox(&mut s.reverse, "Reverse");
                            ui.add_enabled(!s.one_shot, Checkbox::new(&mut s.looped, "Loop"));
                        });
                        dial(ui, owner, s, "start", "Start", pct);
                        dial(ui, owner, s, "end", "End", pct);
                        dial(ui, owner, s, "tune", "Tune", semis);
                        dial(ui, owner, s, "attack", "Attack", secs);
                        dial(ui, owner, s, "release", "Release", secs);
                    });
                }
            }
        });
        if slice.is_some() || spread {
            let path = match &self.project.channels[self.channel].instrument {
                Instrument::Sampler(s) => s.path.clone(),
                _ => String::new(),
            };
            if let Some(x) = self.sound(&path) {
                if let Some(parts) = slice {
                    let n = self.project.slice(self.channel, &x, parts);
                    self.say(format!("Cut into {n} slices. Play them from C5 upwards."));
                }
                if spread {
                    self.project.play_slices(self.channel, self.pattern, &x, None);
                    self.editor = Editor::Piano;
                }
            }
        }
        if let Some(id) = plugin {
            self.plugin_panel(ui, id);
        }
        self.test_sound(ui, preview);
        if relink {
            let ch = self.channel;
            self.dialog(ui.ctx(), move |d| {
                d.add_filter("Sound files", &files::AUDIO).pick_file().map(|p| Job::Relink(ch, p))
            });
        }
    }

    /// Plays one short note when asked to, and ends it in time.
    fn test_sound(&mut self, ui: &Ui, preview: bool) {
        if preview {
            // On and off together would cancel out, so let the note ring for a moment.
            let ch = self.channel;
            if let Some((c, k, _)) = self.piano.pending_off.take() {
                self.note_off(c, k);
            }
            // A key that the real instrument has, as near to the middle as it gets.
            let c = &self.project.channels[ch];
            let key = c.instrument.range().map_or(STEP_KEY, |(lo, hi)| STEP_KEY.clamp(lo.min(hi), hi));
            self.note_on(ch, key, 0.8);
            self.piano.pending_off = Some((ch, key, ui.input(|i| i.time) + 0.6));
        }
        if let Some((ch, k, at)) = self.piano.pending_off {
            if ui.input(|i| i.time) > at {
                self.note_off(ch, k);
                self.piano.pending_off = None;
            }
        }
    }
}
