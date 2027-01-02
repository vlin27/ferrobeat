//! Automation: starting a curve from a knob, and drawing it.

use super::widgets::*;
use super::*;
use crate::auto::{Curve, Point};

#[derive(Default)]
pub struct State {
    pub shown: usize,
    drag: Option<usize>,
}

/// Draws a curve inside `r`, which spans the whole clip.
/// With `full` it also gets a fill and shows its points.
pub fn draw(p: &Painter, r: Rect, c: &Curve, color: Color32, full: bool) {
    let x = |t: u32| r.left() + t as f32 / c.len as f32 * r.width();
    let y = |v: f32| r.bottom() - v * r.height();
    let mut line = vec![pos2(r.left(), y(c.at(0.0)))];
    let mut before = c.at(0.0);
    let mut hold = false;
    for q in c.points.iter().filter(|q| q.tick <= c.len) {
        if hold {
            line.push(pos2(x(q.tick), y(before)));
        }
        line.push(pos2(x(q.tick), y(q.value)));
        (before, hold) = (q.value, q.hold);
    }
    line.push(pos2(r.right(), y(c.at(c.len as f64))));
    if full {
        let mut m = Mesh::default();
        for q in &line {
            let i = m.vertices.len() as u32;
            m.colored_vertex(*q, color.gamma_multiply(0.18));
            m.colored_vertex(pos2(q.x, r.bottom() + 5.0), color.gamma_multiply(0.18));
            if i > 0 {
                m.add_triangle(i - 2, i - 1, i);
                m.add_triangle(i - 1, i, i + 1);
            }
        }
        p.add(m);
    }
    p.add(Shape::line(line, Stroke::new(1.5, color)));
    if full {
        for q in c.points.iter().filter(|q| q.tick <= c.len) {
            p.circle(pos2(x(q.tick), y(q.value)), 3.0, BG, Stroke::new(1.0, color));
        }
    }
}

impl App {
    /// Acts on "Automate" from a knob's menu, and tells the knobs what is automated.
    pub fn knob_news(&mut self, ctx: &Context) {
        if let Some((t, v)) = take_request(ctx) {
            self.curve.shown = match self.project.curves.iter().position(|c| c.target == t) {
                Some(i) => i,
                None => {
                    // Plugins report their own value; the rest is looked up.
                    let v = v.or_else(|| auto::setting(&mut self.project, &t).map(|s| s.range.height(*s.value)));
                    self.project.add_curve(t, v.unwrap_or(0.5))
                }
            };
            self.editor = Editor::Curve;
        }
        let live = self.playing && self.song_mode;
        let pos = self.shared.pos();
        let mut now: Vec<(Target, Option<f32>)> = vec![];
        for c in &self.project.curves {
            if !now.iter().any(|n| n.0 == c.target) {
                let same = self.project.curves.iter().filter(|x| x.target == c.target);
                now.push((c.target.clone(), auto::height(same, pos).filter(|_| live)));
            }
        }
        tell_knobs(ctx, now);
    }

    /// The value of a setting at a height of its curve.
    pub fn setting_text(&mut self, target: &Target, v: f32) -> String {
        match auto::setting(&mut self.project, target) {
            Some(s) => {
                let v = s.range.real(v);
                match target {
                    Target::Insert { setting, .. } | Target::Channel { setting, .. } if setting == "volume" => {
                        return fader_db(v);
                    }
                    Target::Insert { setting, .. } | Target::Channel { setting, .. } if setting == "pan" => {
                        return pan(v);
                    }
                    _ => {}
                }
                if v.abs() < 100.0 { format!("{}", (v * 100.0).round() / 100.0) } else { format!("{v:.0}") }
            }
            None => self.param_text(target, v),
        }
    }

    pub fn curve_header(&mut self, ui: &mut Ui) {
        if self.project.curves.is_empty() {
            return;
        }
        self.curve.shown = self.curve.shown.min(self.project.curves.len() - 1);
        let names: Vec<String> = (self.project.curves.iter())
            .map(|c| format!("{}, bar {}", self.project.target_name(&c.target), c.start / self.project.meter.bar() + 1))
            .collect();
        ComboBox::from_id_salt("curve").width(230.0).selected_text(&names[self.curve.shown]).show_ui(ui, |ui| {
            for (i, n) in names.iter().enumerate() {
                ui.selectable_value(&mut self.curve.shown, i, n);
            }
        });
        if ui.button("Delete").clicked() {
            self.project.curves.remove(self.curve.shown);
        }
    }

    pub fn curve(&mut self, ui: &mut Ui) {
        let (full, r) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let p = ui.painter_at(full);
        p.rect_filled(full, 0.0, BG);
        if self.project.curves.is_empty() {
            let t = "Right-click a knob, a fader or the tempo and choose Automate";
            p.text(full.center(), Align2::CENTER_CENTER, t, FontId::proportional(16.0), DIM);
            return;
        }
        self.curve.shown = self.curve.shown.min(self.project.curves.len() - 1);
        let area = Rect::from_min_max(full.min + vec2(64.0, 30.0), full.max - vec2(16.0, 40.0));
        let target = self.project.curves[self.curve.shown].target.clone();
        let label = |app: &mut App, v: f32| app.setting_text(&target, v);
        let c = &self.project.curves[self.curve.shown];
        let (start, len) = (c.start, c.len);
        let zx = area.width() / len as f32;
        let x_of = |t: u32| area.left() + t as f32 * zx;
        let y_of = |v: f32| area.bottom() - v * area.height();
        for i in 0..=4 {
            let v = i as f32 / 4.0;
            p.hline(area.x_range(), y_of(v), Stroke::new(1.0, if i % 4 == 0 { LINE_BAR } else { LINE }));
            let t = label(self, v);
            p.text(pos2(area.left() - 6.0, y_of(v)), Align2::RIGHT_CENTER, t, FontId::proportional(11.0), DIM);
        }
        let (beat, bar) = (self.project.meter.beat(), self.project.meter.bar());
        let every = [beat, bar, bar * 4, bar * 16].into_iter().find(|u| *u as f32 * zx > 26.0).unwrap_or(bar * 64);
        for t in (start.next_multiple_of(every)..=start + len).step_by(every as usize) {
            let x = x_of(t - start);
            p.vline(x, area.y_range(), Stroke::new(1.0, if t % bar == 0 { LINE_BAR } else { LINE }));
            if t % bar == 0 {
                let at = pos2(x, area.top() - 6.0);
                p.text(at, Align2::CENTER_BOTTOM, t / bar + 1, FontId::proportional(11.0), DIM);
            }
        }

        let (pressed, right, down, pos, m) = ui.input(|i| {
            let q = &i.pointer;
            (q.primary_pressed(), q.secondary_pressed(), q.primary_down(), q.interact_pos(), i.modifiers)
        });
        let points = &mut self.project.curves[self.curve.shown].points;
        let near = |points: &[Point], q: Pos2| {
            let d = |a: &Point| pos2(x_of(a.tick), y_of(a.value)).distance(q);
            (0..points.len()).filter(|i| d(&points[*i]) < 9.0).min_by(|a, b| d(&points[*a]).total_cmp(&d(&points[*b])))
        };
        let snap = if m.alt { 1.0 } else { self.snap as f32 };
        let place = |q: Pos2| {
            let t = (((q.x - area.left()) / zx + start as f32) / snap).round() * snap - start as f32;
            let mut v = ((area.bottom() - q.y) / area.height()).clamp(0.0, 1.0);
            if target == Target::Tempo && !m.alt {
                // Whole BPM, or a tempo could not be hit exactly.
                v = ((v * 380.0).round() / 380.0).clamp(0.0, 1.0);
            }
            (t.clamp(0.0, len as f32) as u32, v)
        };
        if let Some(q) = pos.filter(|q| (pressed || right) && r.contains_pointer() && area.expand(12.0).contains(*q)) {
            match near(points, q) {
                Some(i) if right => {
                    if points.len() > 1 {
                        points.remove(i);
                    }
                }
                Some(i) if m.command => points[i].hold = !points[i].hold,
                Some(i) => self.curve.drag = Some(i),
                None if !right => {
                    let (tick, value) = place(q);
                    let i = points.partition_point(|a| a.tick <= tick);
                    points.insert(i, Point { tick, value, hold: false });
                    self.curve.drag = Some(i);
                }
                None => {}
            }
        }
        if let (Some(i), Some(q)) = (self.curve.drag.filter(|i| *i < points.len() && !pressed), pos) {
            let (t, v) = place(q);
            // Points keep their order, so one cannot be dragged past its neighbour.
            let lo = i.checked_sub(1).map_or(0, |j| points[j].tick);
            let hi = points.get(i + 1).map_or(len, |b| b.tick);
            points[i].tick = t.clamp(lo.min(hi), hi);
            points[i].value = v;
        }
        if !down {
            self.curve.drag = None;
        }

        let c = &self.project.curves[self.curve.shown];
        draw(&p, area, c, ACCENT, false);
        let hot = self.curve.drag.or_else(|| pos.and_then(|q| near(&c.points, q)));
        let mut tip = None;
        for (i, a) in c.points.iter().enumerate().filter(|a| a.1.tick <= len) {
            let q = pos2(x_of(a.tick), y_of(a.value));
            p.circle_filled(q, if hot == Some(i) { 6.0 } else { 4.5 }, if a.hold { TEXT } else { ACCENT });
            if hot == Some(i) {
                tip = Some((q, a.value));
            }
        }
        if let Some((q, v)) = tip {
            let t = label(self, v);
            p.text(q - vec2(0.0, 9.0), Align2::CENTER_BOTTOM, t, FontId::proportional(12.0), TEXT);
        }
        let now = self.shared.pos() - start as f64;
        if self.song_mode && (0.0..=len as f64).contains(&now) {
            p.vline(x_of(now as u32), area.y_range(), Stroke::new(1.5, Color32::WHITE));
        }
        let t = key_names("Click to add a point, drag to move, right-click to delete, Ctrl+click to hold until the next point");
        p.text(full.center_bottom() - vec2(0.0, 10.0), Align2::CENTER_BOTTOM, t, FontId::proportional(12.0), DIM);
    }
}
