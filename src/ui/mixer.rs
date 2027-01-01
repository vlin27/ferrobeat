//! The effect chain of the selected insert, and where its sound goes.
//! The chain is drawn as a line that the sound runs along, from left to right.

use super::widgets::*;
use super::*;
use crate::dsp::band_db;

impl App {
    pub fn effects(&mut self, ui: &mut Ui) {
        let insert = self.insert;
        let names: Vec<String> =
            self.project.inserts.iter().enumerate().map(|(i, x)| format!("{i}  {}", x.name)).collect();
        ui.vertical(|ui| {
            chain(ui, &mut self.project.inserts[insert].fx, &mut self.slot, |_| true);
            ui.separator();
            let ins = &mut self.project.inserts[insert];
            let window = large::apart(ui.ctx()) == Some((insert, self.slot));
            ui.horizontal_wrapped(|ui| {
                if window {
                    ui.label(RichText::new("This effect is open in its own window.").color(DIM));
                    if ui.button("Bring it back").clicked() {
                        large::set_apart(ui.ctx(), None);
                    }
                    return;
                }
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

    /// The large effect that has a window of its own.
    pub fn effect_window(&mut self, ctx: &Context) {
        let Some((insert, slot)) = large::apart(ctx) else { return };
        let ins = &mut self.project.inserts[insert];
        let Some(s) = ins.fx.iter_mut().find(|s| s.id == slot && s.effect.kind().large()) else {
            return large::set_apart(ctx, None);
        };
        let title = format!("{} on {}", s.effect.kind().label(), ins.name);
        let mut open = true;
        Window::new(title).id(Id::unique("effect window")).open(&mut open).default_size([620.0, 560.0]).min_width(330.0).show(ctx, |ui| {
            ScrollArea::vertical().show(ui, |ui| effect(ui, Owner::Effect(insert, slot), &mut s.effect, &[]));
        });
        if !open {
            large::set_apart(ctx, None);
        }
    }

    /// Where the insert's sound goes.
    fn routing(&mut self, ui: &mut Ui, insert: usize, names: &[String]) {
        if insert == 0 {
            ui.label(RichText::new("Everything ends up here, then goes to your speakers.").color(DIM));
            return;
        }
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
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

/// Effects as a row, in the order the sound runs through them.
pub fn chain(ui: &mut Ui, fx: &mut Vec<Slot>, chosen: &mut u32, fits: fn(FxKind) -> bool) {
    enum Do {
        Move(usize, usize),
        Copy(usize),
        Remove(usize),
    }
    if !fx.iter().any(|s| s.id == *chosen) {
        *chosen = fx.first().map_or(0, |s| s.id);
    }
    let mut change = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
        let n = fx.len();
        let (mut middles, mut held) = (vec![], None);
        for i in 0..n {
            let name = slot_name(fx, i);
            let s = &mut fx[i];
            let font = FontId::proportional(12.5);
            let text = ui.painter().layout_no_wrap(name, font, if s.on { TEXT } else { DIM });
            let (r, _) = ui.allocate_exact_size(vec2(text.size().x + 32.0, 24.0), Sense::hover());
            let c = ui.interact(r, ui.scope_id().with(("slot", s.id)), Sense::click_and_drag());
            let lit = *chosen == s.id;
            let fill = if lit { HOVER } else { RAISED };
            let edge = Stroke::new(1.0, if lit { ACCENT } else { LINE_BAR });
            let p = ui.painter();
            p.rect(r, 2.0, fill, edge, StrokeKind::Inside);
            let dot = r.left_center() + vec2(13.0, 0.0);
            p.circle(dot, 4.5, if s.on { ACCENT } else { BG }, Stroke::new(1.0, LINE_BAR));
            p.galley(pos2(r.left() + 22.0, r.center().y - text.size().y / 2.0), text, TEXT);
            if i + 1 < n {
                p.hline(r.right()..=r.right() + 4.0, r.center().y, Stroke::new(1.0, LINE_BAR));
            }
            if c.clicked() {
                *chosen = s.id;
                if c.interact_pointer_pos().is_some_and(|q| q.x < r.left() + 22.0) {
                    s.on = !s.on;
                }
            }
            if c.dragged() {
                *chosen = s.id;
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
            if let Some(id) = ui.menu_button("+ Effect", |ui| fx_menu(ui, fx, fits)).inner.flatten() {
                *chosen = id;
            }
        });
    });
    match change {
        Some(Do::Move(a, b)) => {
            let s = fx.remove(a);
            fx.insert(b, s);
        }
        Some(Do::Copy(i)) => {
            let s = fx[i].clone();
            *chosen = {
                let at = fx.len();
                put_slot(fx, at, s.effect.kind()).id
            };
            if let Some(mut new) = fx.pop() {
                (new.effect, new.on) = (s.effect, s.on);
                fx.insert(i + 1, new);
            }
        }
        Some(Do::Remove(i)) => {
            fx.remove(i);
            *chosen = fx.get(i).or(fx.last()).map_or(0, |s| s.id);
        }
        None => {}
    }
}

/// The list of effects to add. Gives the new one.
pub fn fx_menu(ui: &mut Ui, fx: &mut Vec<Slot>, fits: fn(FxKind) -> bool) -> Option<u32> {
    let mut new = None;
    ui.horizontal_top(|ui| {
        let all: Vec<_> = FxKind::ALL.iter().filter(|k| fits(**k)).collect();
        for half in all.chunks(all.len().div_ceil(2)) {
            ui.vertical(|ui| {
                ui.set_width(130.0);
                for k in half {
                    if ui.button(k.label()).on_hover_text(k.about()).clicked() {
                        let at = fx.len();
                        new = Some(put_slot(fx, at, **k).id);
                        ui.close();
                    }
                }
            });
        }
    });
    new
}

pub fn effect(ui: &mut Ui, owner: Owner, e: &mut Effect, names: &[String]) {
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
            dials!(ui, f, "drive" "Amount" dbs, "drive_low_cut" "Low cut" hz, "drive_tone" "High cut" hz, "drive_mix" "Mix" pct,
                "drive_level" "Level" dbs);
            ui.checkbox(&mut f.drive_hard, "Hard");
        }
        Effect::Eq(f) => dials!(ui, f, "low" "Low" dbs, "mid" "Mid" dbs, "mid_freq" "Mid freq" hz, "high" "High" dbs),
        Effect::Bands(f) => eq_curve(ui, owner, f),
        Effect::EqFilter(x) => eqfilter::show(ui, owner, x),
        Effect::Distortion(x) => distortion::show(ui, owner, x),
        Effect::Movement(x) => movement::show(ui, owner, x),
        Effect::Stereo(x) => stereo::show(ui, owner, x),
        Effect::Voice(x) => voice::show(ui, owner, x, names),
        Effect::EchoRoom(x) => echoroom::show(ui, owner, x),
        Effect::Loudness(x) => loudness::show(ui, owner, x, names),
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
            let free = |v: f32| if v == 0.0 { "by steps".into() } else { secs(v) };
            dials!(ui, f, "delay_secs" "Free time" free, "delay_right" "Right side" times, "delay_stereo" "Bounce" pct,
                "feedback" "Feedback" pct, "delay_tone" "Tone" pct, "delay_low_cut" "Low cut" hz, "delay_mix" "Mix" pct);
        }
        Effect::BandDelay(f) => band_echoes(ui, owner, f),
        Effect::Pitch(f) => {
            ui.vertical(|ui| {
                choose(ui, "way", &mut f.shifter_way, ShiftWay::ALL, ShiftWay::label);
                ui.add_enabled(f.shifter_way == ShiftWay::Smooth, Checkbox::new(&mut f.shifter_keep, "Keep the body"))
                    .on_hover_text("Keeps the size of the throat or body, so that a voice moved up does not sound like a cartoon");
            });
            let half = |v: f32| format!("{v:+.1} st");
            if dial(ui, owner, f, "shifter_semitones", "Pitch", half).drag_stopped() {
                f.shifter_semitones = f.shifter_semitones.round();
            }
            dials!(ui, f, "shifter_cents" "Fine" |v| format!("{v:+.0} ct"));
            ui.add_enabled_ui(f.shifter_way == ShiftWay::Smooth, |ui| dial(ui, owner, f, "shifter_formant", "Body size", half));
            dials!(ui, f, "shifter_mix" "Mix" pct, "shifter_level" "Level" dbs);
        }
        Effect::Sub(f) => dials!(ui, f, "sub_amount" "Amount" dbs, "sub_from" "Follow below" hz, "sub_drive" "Warmth" dbs, "sub_keep" "Old bass" dbs),
        Effect::Reverb(f) => dials!(ui, f, "size" "Size" pct, "damp" "Damping" pct, "predelay" "Pre-delay" secs,
            "reverb_repeat" "Repeat" pct, "reverb_early" "First echoes" pct, "reverb_diffusion" "Smoothness" pct,
            "reverb_low_cut" "Low cut" hz, "reverb_high_cut" "High cut" hz, "reverb_width" "Width" pct,
            "reverb_mix" "Mix" pct, "reverb_dry" "Dry" pct),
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
        let ink = if i == now || b.works() { INK } else { DIM };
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
/// The multiband delay: a bar for each band that is dragged up or down, and the knobs of the chosen one.
fn band_echoes(ui: &mut Ui, owner: Owner, f: &mut BandDelayFx) {
    const ROWS: [&str; 4] = ["Time", "Repeats", "Volume", "Left, right"];
    const PARTS: [&str; ECHO_BANDS] = ["Bass", "150", "300", "600", "1.2k", "2.4k", "4.8k", "9.6k"];
    let id = ui.scope_id().with("echo band");
    let (mut now, mut row) = ui.data(|d| d.get_temp::<(usize, usize)>(id)).unwrap_or((0, 0));
    let (r, g) = ui.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (i, name) in ROWS.iter().enumerate() {
                ui.selectable_value(&mut row, i, *name);
            }
        });
        ui.allocate_exact_size(vec2(ui.available_width().clamp(200.0, 300.0), 96.0), Sense::click_and_drag())
    }).inner;
    let bars = r.with_max_y(r.bottom() - 14.0);
    let wide = r.width() / ECHO_BANDS as f32;
    let at = |p: Pos2| (((p.x - r.left()) / wide) as usize).min(ECHO_BANDS - 1);
    if let Some(q) = g.interact_pointer_pos().filter(|_| g.dragged() || g.clicked()) {
        now = at(q);
        if let Some((v, range)) = f.knob(ECHO_NAMES[now][row]) {
            let t = ((bars.bottom() - q.y) / bars.height()).clamp(0.0, 1.0);
            let x = range.lo + t * (range.hi - range.lo);
            // Times fall on half steps. Hold Shift for anything between.
            *v = if row == 0 && !ui.input(|i| i.modifiers.shift) { (x * 2.0).round() / 2.0 } else { x };
        }
    }
    let p = ui.painter_at(r);
    p.rect_filled(r, 3.0, BG);
    for i in 1..4 {
        p.hline(r.x_range(), bars.bottom() - bars.height() * i as f32 / 4.0, Stroke::new(1.0, LINE));
    }
    for (b, name) in PARTS.iter().enumerate() {
        let x = r.left() + wide * b as f32;
        if let Some((v, range)) = f.knob(ECHO_NAMES[b][row]) {
            let y = |v: f32| bars.bottom() - (v - range.lo) / (range.hi - range.lo) * bars.height();
            let from = if row == 3 { 0.0 } else { range.lo };
            let bar = Rect::from_two_pos(pos2(x + 3.0, y(from)), pos2(x + wide - 3.0, y(*v)));
            p.rect_filled(bar.expand2(vec2(0.0, 1.0)), 2.0, if b == now { ACCENT } else { RAISED });
        }
        p.text(pos2(x + wide / 2.0, r.bottom()), Align2::CENTER_BOTTOM, name, FontId::proportional(9.5), DIM);
    }
    g.on_hover_text("Each bar is a part of the sound, from bass to treble. Drag it up or down, or draw across them all.\nTimes fall on half steps. Hold Shift for anything between");
    ui.add_space(6.0);
    let [steps_, feedback, level, pan] = ECHO_NAMES[now];
    let part = if now == 0 { "Bass band".into() } else { format!("From {} Hz", PARTS[now]) };
    section(ui, &part, |ui| {
        ui.push_id(now, |ui| {
            dial(ui, owner, f, steps_, "Time", steps);
            dial(ui, owner, f, feedback, "Repeats", pct);
            dial(ui, owner, f, level, "Volume", dbs);
            dial(ui, owner, f, pan, "Left, right", |v| format!("{:+.0}", v * 100.0));
        });
    });
    section(ui, "All bands", |ui| {
        dial(ui, owner, f, "banddelay_stretch", "Stretch", times);
        dial(ui, owner, f, "banddelay_feedback", "Repeats", pct);
        dial(ui, owner, f, "banddelay_mix", "Echoes", pct);
        dial(ui, owner, f, "banddelay_dry", "Original", pct);
        ui.checkbox(&mut f.banddelay_bounce, "Bounce");
    });
    ui.data_mut(|d| d.insert_temp(id, (now, row)));
}
fn has_gain(k: Band) -> bool {
    matches!(k, Band::Bell | Band::LowShelf | Band::HighShelf)
}
