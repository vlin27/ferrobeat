//! Mixer strips, and the effect chain of the selected insert.

use super::widgets::*;
use super::*;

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
        let owner = Owner::Insert(insert);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(282.0);
                let title = format!("Effects on {}, in this order", self.project.inserts[insert].name);
                ui.add(Label::new(RichText::new(title).strong()).truncate());
                let f = &mut self.project.inserts[insert].fx;
                let order = f.order.clone();
                let mut swap = None;
                ui.horizontal_top(|ui| {
                    for (c, half) in order.chunks(order.len().div_ceil(2)).enumerate() {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            for (r, k) in half.iter().enumerate() {
                                let n = c * order.len().div_ceil(2) + r;
                                if let Some(m) = effect_row(ui, f, *k, &mut self.fx_shown, n, order.len()) {
                                    swap = Some((n, m));
                                }
                            }
                        });
                    }
                });
                if let Some((a, b)) = swap {
                    f.order.swap(a, b);
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                let names: Vec<String> =
                    self.project.inserts.iter().enumerate().map(|(i, x)| format!("{i}  {}", x.name)).collect();
                let k = self.fx_shown;
                let f = &mut self.project.inserts[insert].fx;
                ui.checkbox(f.on(k), RichText::new(k.label()).strong());
                ui.horizontal(|ui| {
                    ui.set_height(62.0);
                    if !*f.on(k) {
                        ui.set_opacity(0.5);
                    }
                    effect(ui, owner, k, f, &names);
                });
                ui.separator();
                self.routing(ui, insert, &names);
                self.plugin_row(ui, insert);
            });
        });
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

/// One line of the effect list. Returns the place it should move to.
fn effect_row(ui: &mut Ui, f: &mut Fx, k: FxKind, shown: &mut FxKind, n: usize, len: usize) -> Option<usize> {
    let mut to = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        let on = f.on(k);
        let (r, dot) = ui.allocate_exact_size(vec2(18.0, 22.0), Sense::click());
        ui.painter().circle(r.center(), 5.0, if *on { GREEN } else { BG }, Stroke::new(1.0, LINE_BAR));
        if dot.on_hover_text("On or off").clicked() {
            *on = !*on;
            *shown = k;
        }
        let text = RichText::new(k.label()).size(12.0).color(if *on { TEXT } else { DIM });
        if ui.add_sized([84.0, 22.0], Button::selectable(*shown == k, text)).clicked() {
            *shown = k;
        }
        for (up, tip) in [(true, "Run earlier"), (false, "Run later")] {
            let can = if up { n > 0 } else { n + 1 < len };
            let (r, a) = ui.allocate_exact_size(vec2(13.0, 22.0), Sense::click());
            let c = if !can {
                LINE
            } else if a.hovered() {
                ACCENT
            } else {
                DIM
            };
            let (m, y) = (r.center(), if up { -3.0 } else { 3.0 });
            let tri = vec![m + vec2(0.0, y), m + vec2(4.0, -y), m + vec2(-4.0, -y)];
            ui.painter().add(Shape::convex_polygon(tri, c, Stroke::NONE));
            if a.on_hover_text(tip).clicked() && can {
                to = Some(if up { n - 1 } else { n + 1 });
            }
        }
    });
    to
}

fn effect(ui: &mut Ui, owner: Owner, k: FxKind, f: &mut Fx, names: &[String]) {
    ui.spacing_mut().item_spacing.x = 1.0;
    let d = |ui: &mut Ui, f: &mut Fx, name, label: &str, fmt| dial(ui, owner, f, name, label, fmt);
    match k {
        FxKind::Filter => {
            ui.vertical(|ui| {
                choose(ui, "fx filter", &mut f.filter, Filter::ALL, Filter::label);
                ui.checkbox(&mut f.filter_steep, "Steep");
            });
            d(ui, f, "filter_freq", "Frequency", hz);
            d(ui, f, "filter_res", "Resonance", pct);
        }
        FxKind::Crush => {
            d(ui, f, "crush_bits", "Bits", plain);
            d(ui, f, "crush_rate", "Hold", times);
        }
        FxKind::Drive => {
            d(ui, f, "drive", "Amount", dbs);
            d(ui, f, "drive_mix", "Mix", pct);
            ui.checkbox(&mut f.drive_hard, "Hard");
        }
        FxKind::Eq => {
            d(ui, f, "low", "Low", dbs);
            d(ui, f, "mid", "Mid", dbs);
            d(ui, f, "mid_freq", "Mid freq", hz);
            d(ui, f, "high", "High", dbs);
        }
        FxKind::Comp => {
            d(ui, f, "threshold", "Threshold", dbs);
            d(ui, f, "ratio", "Ratio", |v| format!("{v:.1}:1"));
            d(ui, f, "comp_attack", "Attack", secs);
            d(ui, f, "comp_release", "Release", secs);
            d(ui, f, "makeup", "Makeup", dbs);
        }
        FxKind::Chorus => {
            d(ui, f, "chorus_rate", "Speed", hz2);
            d(ui, f, "chorus_depth", "Depth", pct);
            d(ui, f, "chorus_mix", "Mix", pct);
        }
        FxKind::Phaser => {
            d(ui, f, "phaser_rate", "Speed", hz2);
            d(ui, f, "phaser_feedback", "Sharpness", pct);
            d(ui, f, "phaser_mix", "Mix", pct);
        }
        FxKind::Tremolo => {
            d(ui, f, "trem_steps", "Length", steps);
            d(ui, f, "trem_depth", "Depth", pct);
            ui.vertical(|ui| {
                ui.checkbox(&mut f.trem_pan, "Left and right");
                ui.checkbox(&mut f.trem_hard, "Gate");
            });
        }
        FxKind::Delay => {
            if d(ui, f, "delay_steps", "Time", |v| format!("{v:.0} steps")).drag_stopped() {
                f.delay_steps = f.delay_steps.round();
            }
            d(ui, f, "feedback", "Feedback", pct);
            d(ui, f, "delay_tone", "Tone", pct);
            d(ui, f, "delay_mix", "Mix", pct);
        }
        FxKind::Reverb => {
            d(ui, f, "size", "Size", pct);
            d(ui, f, "damp", "Damping", pct);
            d(ui, f, "predelay", "Pre-delay", secs);
            d(ui, f, "reverb_low_cut", "Low cut", hz);
            d(ui, f, "reverb_mix", "Mix", pct);
        }
        FxKind::Width => {
            d(ui, f, "width", "Width", pct);
        }
        FxKind::Duck => {
            ui.vertical(|ui| {
                ui.label(RichText::new("Pushed down by").color(DIM));
                ComboBox::from_id_salt("duck").width(100.0).selected_text(&names[f.duck_from]).show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate().skip(1) {
                        ui.selectable_value(&mut f.duck_from, i, n);
                    }
                });
            });
            d(ui, f, "duck", "Depth", pct);
            d(ui, f, "duck_release", "Recovery", secs);
        }
    }
}
