//! Channel rack with step buttons, and the editor for the selected instrument.

use super::widgets::*;
use super::*;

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
                        if ui.button("Synth").clicked() {
                            self.channel = self.project.add_channel("Synth", Instrument::Synth(Synth::default()));
                        }
                        for k in DrumKind::ALL {
                            if ui.button(format!("{k:?}")).clicked() {
                                self.channel =
                                    self.project.add_channel(&format!("{k:?}"), Instrument::Drum(Drum::new(k)));
                            }
                        }
                        if ui.button("VST3 instrument...").clicked() {
                            self.open_picker(plugins::Pick::Instrument, ui.ctx());
                        }
                        if ui.button("Sound files...").clicked() {
                            self.dialog(ui.ctx(), |d| {
                                d.add_filter("WAV audio", &["wav", "WAV"]).pick_files().map(Job::Samples)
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
                let n = self.project.add_channel(&c.name, c.instrument.clone());
                self.project.channels[n] = c;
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
                    notes.push(Note { start, len: STEP, key: STEP_KEY, vel: 0.8 });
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

    fn instrument(&mut self, ui: &mut Ui) {
        let Some(c) = self.project.channels.get_mut(self.channel) else {
            ui.label("Add a channel to start.");
            return;
        };
        let mut preview = false;
        let mut relink = false;
        ui.horizontal(|ui| {
            ui.heading(RichText::new(&c.name).color(col(c.color)));
            preview = ui.button("Test sound").clicked();
            ui.label("Mixer");
            ComboBox::from_id_salt("route").selected_text(self.project.inserts[c.insert].name.clone()).show_ui(
                ui,
                |ui| {
                    for (i, ins) in self.project.inserts.iter().enumerate() {
                        ui.selectable_value(&mut c.insert, i, &ins.name);
                    }
                },
            );
            ui.label("Keyboard octave");
            ui.add(DragValue::new(&mut self.octave).range(0..=8).speed(0.05));
        });
        let mut plugin = None;
        let owner = Owner::Channel(self.channel);
        match &mut c.instrument {
            Instrument::Plugin(p) => plugin = Some(p.id),
            Instrument::Synth(s) => {
                let d = Synth::default();
                let wave = |ui: &mut Ui, label: &str, w: &mut Wave| {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        for v in Wave::ALL {
                            ui.selectable_value(w, v, format!("{v:?}"));
                        }
                    });
                };
                wave(ui, "Oscillator 1", &mut s.wave_a);
                wave(ui, "Oscillator 2", &mut s.wave_b);
                ui.horizontal(|ui| {
                    ui.add(Knob::new(&mut s.mix, 0.0..=1.0, d.mix, "Osc 1 / 2").auto(owner, "mix").fmt(pct));
                    if ui
                        .add(
                            Knob::new(&mut s.semi_b, -24.0..=24.0, 0.0, "Osc 2 pitch")
                                .auto(owner, "semi_b")
                                .fmt(|v| format!("{v:+.0} st")),
                        )
                        .drag_stopped()
                    {
                        s.semi_b = s.semi_b.round();
                    }
                    ui.add(
                        Knob::new(&mut s.detune, 0.0..=100.0, d.detune, "Detune")
                            .auto(owner, "detune")
                            .fmt(|v| format!("{v:.0} ct")),
                    );
                    ui.add(Knob::new(&mut s.noise, 0.0..=1.0, 0.0, "Noise").auto(owner, "noise").fmt(pct));
                    ui.separator();
                    ui.add(
                        Knob::new(&mut s.attack, 0.001..=4.0, d.attack, "Attack").auto(owner, "attack").log().fmt(secs),
                    );
                    ui.add(Knob::new(&mut s.decay, 0.01..=4.0, d.decay, "Decay").auto(owner, "decay").log().fmt(secs));
                    ui.add(Knob::new(&mut s.sustain, 0.0..=1.0, d.sustain, "Sustain").auto(owner, "sustain").fmt(pct));
                    ui.add(
                        Knob::new(&mut s.release, 0.005..=6.0, d.release, "Release")
                            .auto(owner, "release")
                            .log()
                            .fmt(secs),
                    );
                });
                ui.horizontal(|ui| {
                    ui.add(
                        Knob::new(&mut s.cutoff, 30.0..=18000.0, d.cutoff, "Cutoff")
                            .auto(owner, "cutoff")
                            .log()
                            .fmt(hz),
                    );
                    ui.add(
                        Knob::new(&mut s.resonance, 0.0..=1.0, d.resonance, "Resonance")
                            .auto(owner, "resonance")
                            .fmt(pct),
                    );
                    ui.add(
                        Knob::new(&mut s.env_amount, 0.0..=6.0, d.env_amount, "Env amount")
                            .auto(owner, "env_amount")
                            .fmt(|v| format!("{v:.1} oct")),
                    );
                    ui.add(
                        Knob::new(&mut s.env_decay, 0.01..=4.0, d.env_decay, "Env decay")
                            .auto(owner, "env_decay")
                            .log()
                            .fmt(secs),
                    );
                });
            }
            Instrument::Drum(d) => {
                let def = Drum::new(d.kind);
                ui.horizontal(|ui| {
                    for k in DrumKind::ALL {
                        if ui.selectable_label(d.kind == k, format!("{k:?}")).clicked() {
                            *d = Drum::new(k);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(
                        Knob::new(&mut d.tune, -24.0..=24.0, 0.0, "Tune")
                            .auto(owner, "tune")
                            .fmt(|v| format!("{v:+.1} st")),
                    );
                    ui.add(
                        Knob::new(&mut d.decay, 0.01..=3.0, def.decay, "Decay").auto(owner, "decay").log().fmt(secs),
                    );
                    ui.add(Knob::new(&mut d.tone, 0.0..=1.0, 0.5, "Tone").auto(owner, "tone").fmt(pct));
                });
            }
            Instrument::Sampler(s) => {
                let smp = self.samples.get(&s.path);
                ui.horizontal(|ui| {
                    relink = ui.button("Choose file...").clicked();
                    match smp {
                        Some(Err(e)) => ui.colored_label(RED, e),
                        _ => ui.label(RichText::new(&s.path).color(DIM)),
                    };
                });
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(520.0), 60.0), Sense::hover());
                ui.painter().rect_filled(r, 3.0, BG);
                if let Some(Ok(x)) = smp
                    && !x.frames.is_empty()
                {
                    let w = r.width() as usize;
                    let per = (x.frames.len() / w).max(1);
                    for px in 0..w {
                        let from = px * x.frames.len() / w;
                        // Look at a few dozen points per column so long files stay quick to draw.
                        let pk = x.frames[from..(from + per).min(x.frames.len())]
                            .iter()
                            .step_by((per / 32).max(1))
                            .fold(0.0f32, |m, f| m.max(f[0].abs()));
                        let h = pk.min(1.0) * r.height() / 2.0;
                        let c = r.center().y;
                        ui.painter().vline(r.left() + px as f32, c - h..=c + h + 0.5, Stroke::new(1.0, ACCENT));
                    }
                }
                ui.horizontal(|ui| {
                    ui.label("Original key");
                    ui.add(
                        DragValue::new(&mut s.root)
                            .range(0..=127)
                            .speed(0.1)
                            .custom_formatter(|v, _| key_name(v as u8)),
                    );
                    ui.checkbox(&mut s.one_shot, "Always play to the end");
                    ui.add(Knob::new(&mut s.attack, 0.0..=2.0, 0.0, "Attack").auto(owner, "attack").fmt(secs));
                    ui.add(
                        Knob::new(&mut s.release, 0.001..=4.0, 0.05, "Release").auto(owner, "release").log().fmt(secs),
                    );
                });
            }
        }
        if let Some(id) = plugin {
            self.plugin_panel(ui, id);
        }
        if preview {
            // On and off together would cancel out, so let the note ring for a moment.
            let ch = self.channel;
            self.note_on(ch, STEP_KEY, 0.8);
            self.piano.pending_off = Some((ch, STEP_KEY, ui.input(|i| i.time) + 0.3));
        }
        if let Some((ch, k, at)) = self.piano.pending_off {
            if ui.input(|i| i.time) > at {
                self.note_off(ch, k);
                self.piano.pending_off = None;
            }
        }
        if relink {
            let ch = self.channel;
            self.dialog(ui.ctx(), move |d| {
                d.add_filter("WAV audio", &["wav", "WAV"]).pick_file().map(|p| Job::Relink(ch, p))
            });
        }
    }
}
