//! Mixer strips, and the effect chain of the selected insert.
//! The chain is drawn as a line that the sound runs along, from left to right.

use super::widgets::*;
use super::*;
use crate::dsp::band_db;

const FADER: f32 = 112.0;

impl App {
    pub fn mixer(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            let room = (ui.available_width() - 640.0).max(220.0);
            ScrollArea::horizontal().id_salt("mixer").max_width(room).auto_shrink([false, true]).show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    for i in 0..INSERTS {
                        ui.push_id(i, |ui| self.strip(ui, i));
                        if i == 0 {
                            ui.separator();
                        }
                    }
                });
            });
            ui.separator();
            ScrollArea::horizontal().id_salt("effects").show(ui, |ui| self.effects(ui));
        });
    }

    fn strip(&mut self, ui: &mut Ui, i: usize) {
        let ins = &mut self.project.inserts[i];
        let selected = self.insert == i;
        let frame = Frame::new()
            .fill(if selected { Color32::from_rgb(58, 64, 75) } else { BG })
            .corner_radius(4.0)
            .inner_margin(5.0);
        let r = frame.show(ui, |ui| {
            ui.allocate_ui_with_layout(vec2(58.0, 190.0), Layout::top_down(Align::Center), |ui| {
                ui.set_width(58.0);
                let name = RichText::new(&ins.name).size(12.0).color(if selected { ACCENT } else { TEXT });
                let r = ui
                    .add(Label::new(name).truncate().sense(Sense::click()))
                    .on_hover_text("Click to edit effects, right-click to rename");
                if r.clicked() {
                    self.insert = i;
                }
                r.context_menu(|ui| {
                    ui.text_edit_singleline(&mut ins.name);
                });
                ui.add(
                    Knob::new(&mut ins.pan, -1.0..=1.0, 0.0, "Pan").auto(Owner::Insert(i), "pan").size(24.0).fmt(pan),
                );
                let (rect, mut f) = ui.allocate_exact_size(vec2(52.0, FADER), Sense::click_and_drag());
                let p = ui.painter();
                for s in 0..2 {
                    let m = Rect::from_min_size(rect.min + vec2(30.0 + s as f32 * 8.0, 0.0), vec2(6.0, FADER));
                    meter(p, m, self.levels[i][s]);
                }
                let track = rect.shrink2(vec2(0.0, 7.0));
                if f.dragged() || f.clicked() {
                    self.insert = i;
                }
                if f.dragged() {
                    let fine = if ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 };
                    ins.volume = (ins.volume - f.drag_delta().y / track.height() * 1.25 * fine).clamp(0.0, 1.25);
                    f.mark_changed();
                }
                if f.double_clicked() {
                    ins.volume = 0.8;
                }
                let x = rect.left() + 13.0;
                p.vline(x, track.y_range(), Stroke::new(3.0, Color32::from_rgb(18, 20, 23)));
                let unity = track.bottom() - track.height() * 0.8;
                p.hline(x - 9.0..=x + 9.0, unity, Stroke::new(1.0, LINE_BAR));
                let y = track.bottom() - ins.volume / 1.25 * track.height();
                let cap = Rect::from_center_size(pos2(x, y), vec2(22.0, 13.0));
                p.rect_filled(cap, 2.0, Color32::from_rgb(120, 129, 143));
                p.hline(cap.x_range(), y, Stroke::new(1.5, if f.dragged() { ACCENT } else { Color32::WHITE }));
                automate_menu(&f, || (Owner::Insert(i).target("volume"), None));
                f.on_hover_text(format!("{}\nDouble-click to reset, right-click to automate", fader_db(ins.volume)));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    toggle(ui, &mut ins.mute, "M", RED, "Mute");
                    if i > 0 {
                        toggle(ui, &mut ins.solo, "S", ACCENT, "Solo");
                    }
                });
            });
        });
        if r.response.interact(Sense::click()).clicked() {
            self.insert = i;
        }
    }

    fn effects(&mut self, ui: &mut Ui) {
        let insert = self.insert;
        let names: Vec<String> =
            self.project.inserts.iter().enumerate().map(|(i, x)| format!("{i}  {}", x.name)).collect();
        ui.vertical(|ui| {
            self.chain(ui, insert);
            ui.separator();
            let ins = &mut self.project.inserts[insert];
            ui.horizontal(|ui| {
                ui.set_height(96.0);
                let Some(s) = ins.fx.iter_mut().find(|s| s.id == self.slot) else {
                    let hint = "The sound runs through the effects from left to right.\nAdd one with the button above, and drag it to where you want it.";
                    ui.label(RichText::new(hint).color(DIM));
                    return;
                };
                if !s.on {
                    ui.set_opacity(0.5);
                }
                ui.push_id(s.id, |ui| effect(ui, Owner::Effect(insert, s.id), &mut s.effect, &names));
            });
            ui.separator();
            self.routing(ui, insert, &names);
            self.plugin_row(ui, insert);
        });
    }

    /// The effects of an insert as a row, in the order the sound runs through them.
    fn chain(&mut self, ui: &mut Ui, insert: usize) {
        enum Do {
            Move(usize, usize),
            Copy(usize),
            Remove(usize),
        }
        let ins = &mut self.project.inserts[insert];
        if !ins.fx.iter().any(|s| s.id == self.slot) {
            self.slot = ins.fx.first().map_or(0, |s| s.id);
        }
        let mut change = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add(Label::new(RichText::new(&ins.name).strong()).truncate());
            let n = ins.fx.len();
            let (mut middles, mut held) = (vec![], None);
            for i in 0..n {
                let name = ins.slot_name(i);
                let s = &mut ins.fx[i];
                let font = FontId::proportional(12.5);
                let text = ui.painter().layout_no_wrap(name, font, if s.on { TEXT } else { DIM });
                let (r, _) = ui.allocate_exact_size(vec2(text.size().x + 32.0, 24.0), Sense::hover());
                let c = ui.interact(r, ui.scope_id().with(("slot", s.id)), Sense::click_and_drag());
                let chosen = self.slot == s.id;
                let fill = if chosen { Color32::from_rgb(72, 80, 94) } else { RAISED };
                let edge = Stroke::new(1.0, if chosen { ACCENT } else { LINE_BAR });
                let p = ui.painter();
                p.rect(r, 12.0, fill, edge, StrokeKind::Inside);
                let dot = r.left_center() + vec2(13.0, 0.0);
                p.circle(dot, 4.5, if s.on { GREEN } else { BG }, Stroke::new(1.0, LINE_BAR));
                p.galley(pos2(r.left() + 22.0, r.center().y - text.size().y / 2.0), text, TEXT);
                if i + 1 < n {
                    p.hline(r.right()..=r.right() + 4.0, r.center().y, Stroke::new(1.0, LINE_BAR));
                }
                if c.clicked() {
                    self.slot = s.id;
                    if c.interact_pointer_pos().is_some_and(|q| q.x < r.left() + 22.0) {
                        s.on = !s.on;
                    }
                }
                if c.dragged() {
                    self.slot = s.id;
                    held = Some((i, c.interact_pointer_pos()));
                }
                middles.push(r.center().x);
                let about = s.effect.kind().about();
                c.context_menu(|ui| {
                    for (text, can, to) in [
                        ("Move earlier", i > 0, Do::Move(i, i.saturating_sub(1))),
                        ("Move later", i + 1 < n, Do::Move(i, i + 1)),
                        ("Duplicate", n < MAX_SLOTS, Do::Copy(i)),
                        ("Remove", true, Do::Remove(i)),
                    ] {
                        if ui.add_enabled(can, Button::new(text)).clicked() {
                            change = Some(to);
                        }
                    }
                });
                c.on_hover_text(format!("{about}\nClick the dot to switch it off or on, drag to move it"));
            }
            if let Some((i, Some(q))) = held {
                let to = middles.iter().enumerate().filter(|(j, x)| *j != i && **x < q.x).count();
                if to != i {
                    change = Some(Do::Move(i, to));
                }
            }
            ui.add_enabled_ui(n < MAX_SLOTS, |ui| {
                ui.menu_button("+ Effect", |ui| {
                    ui.horizontal_top(|ui| {
                        for half in FxKind::ALL.chunks(FxKind::ALL.len().div_ceil(2)) {
                            ui.vertical(|ui| {
                                ui.set_width(130.0);
                                for k in half {
                                    if ui.button(k.label()).on_hover_text(k.about()).clicked() {
                                        self.slot = ins.add_effect(*k).id;
                                        ui.close();
                                    }
                                }
                            });
                        }
                    });
                });
            });
        });
        match change {
            Some(Do::Move(a, b)) => {
                let s = ins.fx.remove(a);
                ins.fx.insert(b, s);
            }
            Some(Do::Copy(i)) => {
                let s = ins.fx[i].clone();
                self.slot = ins.add_effect(s.effect.kind()).id;
                if let Some(mut new) = ins.fx.pop() {
                    (new.effect, new.on) = (s.effect, s.on);
                    ins.fx.insert(i + 1, new);
                }
            }
            Some(Do::Remove(i)) => {
                ins.fx.remove(i);
                self.slot = ins.fx.get(i).or(ins.fx.last()).map_or(0, |s| s.id);
            }
            None => {}
        }
    }

    /// Where the insert's sound goes.
    fn routing(&mut self, ui: &mut Ui, insert: usize, names: &[String]) {
        if insert == 0 {
            ui.label(RichText::new("Everything ends up here, then goes to your speakers.").color(DIM));
            return;
        }
        let mut changed = false;
        ui.horizontal(|ui| {
            let ins = &mut self.project.inserts[insert];
            ui.label("Goes to");
            ComboBox::from_id_salt("output").width(100.0).selected_text(&names[ins.output]).show_ui(ui, |ui| {
                for (i, n) in names.iter().enumerate().filter(|(i, _)| *i != insert) {
                    changed |= ui.selectable_value(&mut ins.output, i, n).changed();
                }
            });
            ui.separator();
            let mut gone = None;
            for (n, s) in ins.sends.iter_mut().enumerate() {
                let r = ui.add(Knob::new(&mut s.amount, 0.0..=1.25, 0.7, "Send level").size(22.0).fmt(fader_db));
                r.context_menu(|ui| {
                    if ui.button("Automate").clicked() {
                        ask(ui.ctx(), Owner::Insert(insert).target(&format!("send_{}", s.to)));
                    }
                    if ui.button("Remove this send").clicked() {
                        gone = Some(n);
                    }
                });
                ui.label(RichText::new(&names[s.to]).color(DIM));
            }
            if let Some(n) = gone {
                ins.sends.remove(n);
            }
            let r = ui.menu_button("+ Send", |ui| {
                ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for (i, n) in names.iter().enumerate().skip(1) {
                        let taken = i == insert || i == ins.output || ins.sends.iter().any(|s| s.to == i);
                        if !taken && ui.button(n).clicked() {
                            ins.sends.push(Feed { to: i, amount: 0.7 });
                            changed = true;
                        }
                    }
                });
            });
            r.response.on_hover_text("Send a copy to another insert, such as one with a shared reverb");
        });
        if changed {
            let (out, sends) = (self.project.inserts[insert].output, self.project.inserts[insert].sends.len());
            self.project.sanitize();
            let now = &self.project.inserts[insert];
            if now.output != out || now.sends.len() != sends {
                self.fail("That would send the sound round in a circle.");
            }
        }
    }
}

fn effect(ui: &mut Ui, owner: Owner, e: &mut Effect, names: &[String]) {
    ui.spacing_mut().item_spacing.x = 1.0;
    macro_rules! dials {
        ($ui:ident, $f:expr, $($name:literal $label:literal $fmt:expr),* $(,)?) => {{ $(dial($ui, owner, $f, $name, $label, $fmt);)* }};
    }
    let to_one = |v: f32| format!("{v:.1}:1");
    match e {
        Effect::Filter(f) => {
            ui.vertical(|ui| {
                choose(ui, "fx filter", &mut f.filter, Filter::ALL, Filter::label);
                ui.checkbox(&mut f.filter_steep, "Steep");
            });
            dials!(ui, f, "filter_freq" "Frequency" hz, "filter_res" "Resonance" pct);
        }
        Effect::Crush(f) => dials!(ui, f, "crush_bits" "Bits" plain, "crush_rate" "Hold" times, "crush_mix" "Mix" pct),
        Effect::Drive(f) => {
            dials!(ui, f, "drive" "Amount" dbs, "drive_mix" "Mix" pct);
            ui.checkbox(&mut f.drive_hard, "Hard");
        }
        Effect::Eq(f) => dials!(ui, f, "low" "Low" dbs, "mid" "Mid" dbs, "mid_freq" "Mid freq" hz, "high" "High" dbs),
        Effect::Bands(f) => eq_curve(ui, owner, f),
        Effect::Comp(f) => {
            dials!(ui, f, "threshold" "Threshold" dbs, "ratio" "Ratio" to_one, "comp_attack" "Attack" secs,
            "comp_release" "Release" secs, "makeup" "Makeup" dbs, "comp_mix" "Mix" pct)
        }
        Effect::Shaper(f) => {
            dials!(ui, f, "shaper_attack" "Attack" pct, "shaper_sustain" "Sustain" pct, "shaper_gain" "Gain" dbs)
        }
        Effect::Chorus(f) => {
            dials!(ui, f, "chorus_rate" "Speed" hz2, "chorus_depth" "Depth" pct, "chorus_mix" "Mix" pct)
        }
        Effect::Phaser(f) => {
            dials!(ui, f, "phaser_rate" "Speed" hz2, "phaser_feedback" "Sharpness" pct, "phaser_mix" "Mix" pct)
        }
        Effect::Tremolo(f) => {
            dials!(ui, f, "trem_steps" "Length" steps, "trem_depth" "Depth" pct);
            ui.vertical(|ui| {
                ui.checkbox(&mut f.trem_pan, "Left and right");
                ui.checkbox(&mut f.trem_hard, "Gate");
            });
        }
        Effect::Delay(f) => {
            if dial(ui, owner, f, "delay_steps", "Time", |v| format!("{v:.0} steps")).drag_stopped() {
                f.delay_steps = f.delay_steps.round();
            }
            dials!(ui, f, "feedback" "Feedback" pct, "delay_tone" "Tone" pct, "delay_mix" "Mix" pct);
        }
        Effect::Reverb(f) => dials!(ui, f, "size" "Size" pct, "damp" "Damping" pct, "predelay" "Pre-delay" secs,
            "reverb_low_cut" "Low cut" hz, "reverb_mix" "Mix" pct),
        Effect::Width(f) => dials!(ui, f, "width" "Width" pct),
        Effect::Duck(f) => {
            ui.vertical(|ui| {
                ui.label(RichText::new("Pushed down by").color(DIM));
                ComboBox::from_id_salt("duck").width(100.0).selected_text(&names[f.duck_from]).show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate().skip(1) {
                        ui.selectable_value(&mut f.duck_from, i, n);
                    }
                });
            });
            dials!(ui, f, "duck" "Depth" pct, "duck_release" "Recovery" secs);
        }
        Effect::Multi(f) => {
            section(
                ui,
                "Bass",
                |ui| dials!(ui, f, "multi_low_threshold" "Threshold" dbs, "multi_low_ratio" "Ratio" to_one, "multi_low_gain" "Gain" dbs),
            );
            section(ui, "Split", |ui| dials!(ui, f, "multi_low_freq" "At" hz));
            section(
                ui,
                "Middle",
                |ui| dials!(ui, f, "multi_mid_threshold" "Threshold" dbs, "multi_mid_ratio" "Ratio" to_one, "multi_mid_gain" "Gain" dbs),
            );
            section(ui, "Split", |ui| dials!(ui, f, "multi_high_freq" "At" hz));
            section(
                ui,
                "Treble",
                |ui| dials!(ui, f, "multi_high_threshold" "Threshold" dbs, "multi_high_ratio" "Ratio" to_one, "multi_high_gain" "Gain" dbs),
            );
            section(
                ui,
                "All",
                |ui| dials!(ui, f, "multi_attack" "Attack" secs, "multi_release" "Release" secs, "multi_lift" "Lift" pct, "multi_mix" "Mix" pct),
            );
        }
        Effect::Clipper(f) => {
            dials!(ui, f, "clipper_gain" "Gain" dbs, "clipper_ceiling" "Ceiling" dbs, "clipper_soft" "Softness" pct)
        }
        Effect::Limiter(f) => {
            dials!(ui, f, "limiter_gain" "Gain" dbs, "limiter_ceiling" "Ceiling" dbs, "limiter_release" "Release" secs)
        }
    }
}

/// The full EQ: a curve with a handle for each band, and the knobs of the chosen one.
fn eq_curve(ui: &mut Ui, owner: Owner, f: &mut BandsFx) {
    const TOP: f32 = 24.0;
    let id = ui.scope_id().with("band");
    let mut now = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(3);
    let (r, g) = ui.allocate_exact_size(vec2(360.0, 94.0), Sense::click_and_drag());
    let x_of = |hz: f32| r.left() + (hz / 20.0).ln() / 1000f32.ln() * r.width();
    let hz_at = |x: f32| 20.0 * 1000f32.powf(((x - r.left()) / r.width()).clamp(0.0, 1.0));
    let y_of = |db: f32| r.center().y - db / TOP * r.height() / 2.0;
    let place = |b: &EqBand| pos2(x_of(b.freq), if has_gain(b.kind) { y_of(b.gain) } else { y_of(0.0) });
    let near = |f: &BandsFx, p: Pos2| {
        let far = |i: &usize| place(&f.band(*i)).distance(p);
        (0..7).min_by(|a, b| far(a).total_cmp(&far(b))).filter(|i| far(i) < 16.0)
    };
    if ui.input(|i| i.pointer.primary_pressed())
        && g.contains_pointer()
        && let Some(i) = g.interact_pointer_pos().and_then(|p| near(f, p))
    {
        now = i;
        if f.band(i).kind == Band::Off {
            *f.kind_mut(i) = Band::Bell;
        }
    }
    let [_, freq, gain, q] = BANDS[now];
    let set = |f: &mut BandsFx, name: &str, v: f32| {
        if let Some((x, r)) = f.knob(name) {
            *x = v.clamp(r.lo, r.hi);
        }
    };
    if g.dragged()
        && let Some(p) = g.interact_pointer_pos()
    {
        set(f, freq, hz_at(p.x));
        if has_gain(f.band(now).kind) {
            set(f, gain, (r.center().y - p.y) / r.height() * 2.0 * TOP);
        }
    }
    if g.double_clicked() {
        set(f, gain, 0.0);
    }
    let turn = ui.input(|i| i.smooth_scroll_delta().y);
    if g.hovered() && turn != 0.0 {
        let v = f.band(now).q * (turn * 0.01).exp();
        set(f, q, v);
    }
    let p = ui.painter_at(r);
    p.rect_filled(r, 3.0, BG);
    for (hz, name) in [(50.0, ""), (100.0, "100"), (500.0, ""), (1000.0, "1k"), (5000.0, ""), (10000.0, "10k")] {
        p.vline(x_of(hz), r.y_range(), Stroke::new(1.0, LINE));
        p.text(pos2(x_of(hz) + 2.0, r.bottom()), Align2::LEFT_BOTTOM, name, FontId::proportional(9.0), DIM);
    }
    for db in [-12.0, 0.0, 12.0] {
        p.hline(r.x_range(), y_of(db), Stroke::new(1.0, if db == 0.0 { LINE_BAR } else { LINE }));
    }
    let bands: Vec<EqBand> = (0..7).map(|i| f.band(i)).collect();
    let line: Vec<Pos2> = (0..=(r.width() / 2.0) as usize)
        .map(|i| {
            let x = r.left() + i as f32 * 2.0;
            pos2(x, y_of(bands.iter().map(|b| band_db(b, hz_at(x))).sum::<f32>()))
        })
        .collect();
    p.add(Shape::line(line, Stroke::new(2.0, ACCENT)));
    for (i, b) in bands.iter().enumerate() {
        let c = place(b);
        let fill = if i == now {
            ACCENT
        } else if b.works() {
            TEXT
        } else {
            RAISED
        };
        p.circle(c, 7.0, fill, Stroke::new(1.0, LINE_BAR));
        let ink = if i == now || b.works() { Color32::BLACK } else { DIM };
        p.text(c, Align2::CENTER_CENTER, i + 1, FontId::proportional(10.0), ink);
    }
    g.on_hover_text("Drag a number to move its band. Scroll to make it wider or narrower, double-click to flatten it");
    ui.add_space(6.0);
    ui.vertical(|ui| {
        ui.label(RichText::new(format!("Band {}", now + 1)).color(DIM));
        ui.push_id(now, |ui| choose(ui, "kind", f.kind_mut(now), Band::ALL, Band::label));
    });
    dial(ui, owner, f, freq, "Frequency", hz);
    ui.add_enabled_ui(has_gain(f.band(now).kind), |ui| dial(ui, owner, f, gain, "Gain", dbs));
    dial(ui, owner, f, q, "Narrow", |v| format!("Q {v:.2}"));
    ui.data_mut(|d| d.insert_temp(id, now));
}
fn has_gain(k: Band) -> bool {
    matches!(k, Band::Bell | Band::LowShelf | Band::HighShelf)
}
