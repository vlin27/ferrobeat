//! Mixer strips, and the effect chain of the selected insert.

use super::widgets::*;
use super::*;

const FADER: f32 = 112.0;

impl App {
    pub fn mixer(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ScrollArea::horizontal().id_salt("mixer").show(ui, |ui| {
            ui.horizontal_top(|ui| {
                for i in 0..INSERTS {
                    ui.push_id(i, |ui| self.strip(ui, i));
                    if i == 0 {
                        ui.separator();
                    }
                }
                ui.separator();
                self.effects(ui);
            });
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
        ui.vertical(|ui| {
            let ins = &mut self.project.inserts[insert];
            let f = &mut ins.fx;
            let d = Fx::default();
            ui.heading(format!("Effects on {}", ins.name));
            let row = |ui: &mut Ui, on: &mut bool, name: &str, add: &mut dyn FnMut(&mut Ui)| {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.checkbox(on, name);
                        ui.scope(|ui| {
                            if !*on {
                                ui.set_opacity(0.45);
                            }
                            add(ui);
                        });
                    });
                });
            };
            ui.horizontal_top(|ui| {
                row(ui, &mut f.drive_on, "Drive", &mut |ui| {
                    ui.add(Knob::new(&mut f.drive, 0.0..=36.0, d.drive, "Amount").auto(owner, "drive").fmt(dbs));
                });
                row(ui, &mut f.eq_on, "EQ", &mut |ui| {
                    ui.add(Knob::new(&mut f.low, -18.0..=18.0, 0.0, "Low").auto(owner, "low").fmt(dbs));
                    ui.add(Knob::new(&mut f.mid, -18.0..=18.0, 0.0, "Mid").auto(owner, "mid").fmt(dbs));
                    ui.add(
                        Knob::new(&mut f.mid_freq, 100.0..=10000.0, d.mid_freq, "Mid freq")
                            .auto(owner, "mid_freq")
                            .log()
                            .fmt(hz),
                    );
                    ui.add(Knob::new(&mut f.high, -18.0..=18.0, 0.0, "High").auto(owner, "high").fmt(dbs));
                });
                row(ui, &mut f.comp_on, "Compressor", &mut |ui| {
                    ui.add(
                        Knob::new(&mut f.threshold, -60.0..=0.0, d.threshold, "Threshold")
                            .auto(owner, "threshold")
                            .fmt(dbs),
                    );
                    ui.add(
                        Knob::new(&mut f.ratio, 1.0..=20.0, d.ratio, "Ratio")
                            .auto(owner, "ratio")
                            .log()
                            .fmt(|v| format!("{v:.1}:1")),
                    );
                    ui.add(Knob::new(&mut f.makeup, 0.0..=24.0, 0.0, "Makeup").auto(owner, "makeup").fmt(dbs));
                });
            });
            ui.horizontal_top(|ui| {
                row(ui, &mut f.delay_on, "Delay", &mut |ui| {
                    if ui
                        .add(
                            Knob::new(&mut f.delay_steps, 1.0..=16.0, d.delay_steps, "Time")
                                .auto(owner, "delay_steps")
                                .fmt(|v| format!("{v:.0} steps")),
                        )
                        .drag_stopped()
                    {
                        f.delay_steps = f.delay_steps.round();
                    }
                    ui.add(
                        Knob::new(&mut f.feedback, 0.0..=0.95, d.feedback, "Feedback").auto(owner, "feedback").fmt(pct),
                    );
                    ui.add(
                        Knob::new(&mut f.delay_mix, 0.0..=1.0, d.delay_mix, "Mix").auto(owner, "delay_mix").fmt(pct),
                    );
                });
                row(ui, &mut f.reverb_on, "Reverb", &mut |ui| {
                    ui.add(Knob::new(&mut f.size, 0.0..=1.0, d.size, "Size").auto(owner, "size").fmt(pct));
                    ui.add(Knob::new(&mut f.damp, 0.0..=1.0, d.damp, "Damping").auto(owner, "damp").fmt(pct));
                    ui.add(
                        Knob::new(&mut f.reverb_mix, 0.0..=1.0, d.reverb_mix, "Mix").auto(owner, "reverb_mix").fmt(pct),
                    );
                });
            });
            self.plugin_row(ui, insert);
        });
    }
}
