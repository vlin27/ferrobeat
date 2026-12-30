//! How a sample moves while it plays: an envelope and a wobble for its volume, panning, filter and pitch.

use super::widgets::*;
use super::*;

/// The names of the settings of one kind of movement.
struct Names {
    env: Option<&'static str>,
    /// Delay, attack, hold, decay, sustain and release.
    steps: [&'static str; 6],
    lfo: &'static str,
    rate: &'static str,
    rise: &'static str,
}
fn names(m: Moves) -> Names {
    macro_rules! all {
        ($p:literal) => {
            Names {
                env: Some(concat!($p, "_env")),
                steps: [
                    concat!($p, "_delay"),
                    concat!($p, "_attack"),
                    concat!($p, "_hold"),
                    concat!($p, "_decay"),
                    concat!($p, "_sustain"),
                    concat!($p, "_release"),
                ],
                lfo: concat!($p, "_lfo"),
                rate: concat!($p, "_lfo_rate"),
                rise: concat!($p, "_lfo_rise"),
            }
        };
    }
    match m {
        Moves::Volume => Names {
            env: None,
            steps: ["delay", "attack", "hold", "decay", "sustain", "release"],
            lfo: "vol_lfo",
            rate: "vol_lfo_rate",
            rise: "vol_lfo_rise",
        },
        Moves::Pan => all!("pan"),
        Moves::Filter => all!("cut"),
        Moves::Pitch => all!("pitch"),
    }
}

pub fn panel(ui: &mut Ui, owner: Owner, s: &mut Sampler) {
    let id = ui.scope_id().with("moves");
    let mut m = ui.data(|d| d.get_temp::<Moves>(id)).unwrap_or(Moves::Volume);
    section(ui, "Filter", |ui| {
        ui.vertical(|ui| {
            ui.checkbox(&mut s.filter_on, "On");
            choose(ui, "sample filter", &mut s.filter, Filter::ALL, Filter::label);
            ui.checkbox(&mut s.steep, "Steep");
        });
        ui.add_enabled_ui(s.filter_on, |ui| {
            dial(ui, owner, s, "cutoff", "Cutoff", hz);
            dial(ui, owner, s, "resonance", "Resonance", pct);
            dial(ui, owner, s, "key_track", "Follow key", pct);
            dial(ui, owner, s, "vel_cutoff", "Velocity", octaves);
        });
    });
    section(ui, "Movement", |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (k, name) in
                [(Moves::Volume, "Volume"), (Moves::Pan, "Pan"), (Moves::Filter, "Filter"), (Moves::Pitch, "Pitch")]
            {
                let l = s.motion(k);
                let moves = l.lfo > 0.0
                    || if k == Moves::Volume { l.attack + l.delay > 0.0 || l.sustain < 1.0 } else { l.amount != 0.0 };
                let c = if moves { ACCENT } else { TEXT };
                if ui.selectable_label(m == k, RichText::new(name).size(12.0).color(c)).clicked() {
                    m = k;
                }
            }
        });
        let n = names(m);
        let (r, _) = ui.allocate_exact_size(vec2(120.0, 58.0), Sense::hover());
        draw(ui, r, &s.motion(m), s.lfo_sync, m == Moves::Volume);
        ui.push_id(n.lfo, |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    if let Some(env) = n.env {
                        let fmt = match m {
                            Moves::Filter => |v: f32| format!("{v:+.1} oct"),
                            Moves::Pitch => semis,
                            _ => pan,
                        };
                        dial(ui, owner, s, env, "Envelope", fmt);
                    }
                    let labels = ["Delay", "Attack", "Hold", "Decay", "Sustain", "Release"];
                    for (i, (name, label)) in n.steps.into_iter().zip(labels).enumerate() {
                        dial(ui, owner, s, name, label, if i == 4 { pct } else { secs });
                    }
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    let fmt = match m {
                        Moves::Filter => octaves,
                        Moves::Pitch => semis,
                        _ => pct,
                    };
                    dial(ui, owner, s, n.lfo, "Wobble", fmt);
                    dial(ui, owner, s, n.rate, "Speed", if s.lfo_sync { steps } else { hz2 });
                    dial(ui, owner, s, n.rise, "Rise", secs);
                    ui.vertical(|ui| {
                        let wave = match m {
                            Moves::Volume => &mut s.vol_lfo_wave,
                            Moves::Pan => &mut s.pan_lfo_wave,
                            Moves::Filter => &mut s.cut_lfo_wave,
                            Moves::Pitch => &mut s.pitch_lfo_wave,
                        };
                        choose(ui, "wave", wave, Wave::ALL, Wave::label);
                        ui.checkbox(&mut s.lfo_sync, "In steps");
                    });
                    if m == Moves::Filter && !s.filter_on {
                        ui.label(RichText::new("Switch the filter on to hear this").color(DIM));
                    }
                    if m == Moves::Volume && s.one_shot {
                        ui.label(RichText::new("Release needs \"Always play to the end\" off").color(DIM));
                    }
                });
            });
        });
    });
    ui.data_mut(|d| d.insert_temp(id, m));
}

/// The envelope with its wobble, for a note that is let go two thirds of the way along.
fn draw(ui: &Ui, r: Rect, l: &Motion, sync: bool, volume: bool) {
    let p = ui.painter_at(r);
    p.rect_filled(r, 3.0, BG);
    let long = (l.delay + l.attack + l.hold + l.decay).max(0.25) * 1.2;
    let off = long;
    let all = long + (l.release * 1.2).max(long * 0.2);
    let biggest = l.amount.abs().max(l.lfo).max(1e-3);
    let line: Vec<Pos2> = (0..=60)
        .map(|i| {
            let t = all * i as f32 / 60.0;
            let rise = if l.rise > 0.0 { ((t - l.delay).max(0.0) / l.rise).min(1.0) } else { 1.0 };
            let turns = if sync { t * 8.0 / l.rate } else { t * l.rate };
            let w = (turns * std::f32::consts::TAU).sin() * rise;
            let y = if volume {
                l.at(t, Some(off)) * (1.0 - l.lfo * (0.5 - 0.5 * w))
            } else {
                0.5 + (l.amount * l.at(t, Some(off)) + l.lfo * w) / biggest * 0.25
            };
            pos2(r.left() + r.width() * i as f32 / 60.0, r.bottom() - 3.0 - y * (r.height() - 6.0))
        })
        .collect();
    if !volume {
        p.hline(r.x_range(), r.center().y, Stroke::new(1.0, LINE_BAR));
    }
    p.vline(r.left() + r.width() * off / all, r.y_range(), Stroke::new(1.0, LINE));
    p.add(Shape::line(line, Stroke::new(1.5, ACCENT)));
}
