//! The sound of the selected channel. Easy shows families, sounds and a few plain knobs; Advanced shows every setting.
//! Both turn the same settings, so nothing is lost by going back and forth.

use super::widgets::*;
use super::*;
use crate::measured::{Body, Breath};
use crate::presets::{self, Preset};
use crate::super_sampler::Play;

const MINE: &str = "My sounds";

/// Setting, name and how it is written, for the knobs of Easy mode.
pub type Plain = (&'static str, &'static str, fn(f32) -> String);

pub fn plain_knobs(i: &Instrument) -> &'static [Plain] {
    match i {
        Instrument::Struck(s) if !s.body.pitched() => &[
            ("tune", "Pitch", semis),
            ("ring", "Length", times),
            ("tone", "Brightness", pct),
            ("knock", "Stick", times),
            ("human", "Human", pct),
            ("drive", "Drive", pct),
        ],
        Instrument::Struck(_) => &[
            ("tone", "Brightness", pct),
            ("ring", "Ring", times),
            ("damping", "Muted", pct),
            ("knock", "Hit noise", times),
            ("release", "Fade-out", secs),
            ("drive", "Drive", pct),
        ],
        Instrument::Held(_) => &[
            ("dynamics", "Power", pct),
            ("tone", "Brightness", pct),
            ("attack", "Slow start", times),
            ("vibrato", "Vibrato", cents),
            ("players", "Players", whole),
            ("release", "Fade-out", secs),
        ],
        Instrument::Organ(_) => &[
            ("tone", "Brightness", pct),
            ("drive", "Growl", pct),
            ("percussion", "Ping", pct),
            ("rotor", "Speaker", pct),
            ("vibrato", "Vibrato", pct),
            ("release", "Fade-out", secs),
        ],
        Instrument::Bass(_) => &[
            ("sub_level", "Low end", dbs),
            ("body_level", "Body", dbs),
            ("cutoff", "Brightness", hz),
            ("drive", "Growl", dbs),
            ("wobble", "Wobble", octaves),
            ("glide", "Slide", secs),
            ("length", "Length", pct),
            ("dip", "Kick dip", pct),
        ],
        Instrument::SuperSynth(_) => &[
            ("brightness", "Brightness", octaves),
            ("filter1.resonance", "Sharpness", pct),
            ("filter1.env", "Opens by", octaves),
            ("attack", "Slow start", secs),
            ("release", "Fade-out", secs),
            ("detune", "Thickness", times),
            ("bend_all", "Metal", times),
            ("glide", "Slide", secs),
        ],
        // Its screen begins with its main controls.
        Instrument::StringsKeys(_) => &[],
        // What matters depends on how it plays.
        Instrument::SuperSampler(s) => match s.knobs.sound.play {
            Play::Grains => &[
                ("grain.place", "Place", pct),
                ("grain.speed", "Movement", times),
                ("grain.size", "Grain size", secs),
                ("grain.spray", "Scatter", secs),
                ("grain.sides", "Width", pct),
                ("brightness", "Brightness", octaves),
                ("attack", "Slow start", secs),
                ("release", "Fade-out", secs),
            ],
            Play::Scratch => &[
                ("scratch.speed", "Speed", times),
                ("scratch.smooth", "Weight", secs),
                ("tune", "Pitch", semis),
                ("brightness", "Brightness", octaves),
                ("drive", "Drive", dbs),
                ("level", "Volume", dbs),
            ],
            _ => &[
                ("tune", "Pitch", semis),
                ("brightness", "Brightness", octaves),
                ("attack", "Slow start", secs),
                ("release", "Fade-out", secs),
                ("drive", "Drive", dbs),
                ("glide", "Slide", secs),
                ("later", "Start later", pct),
                ("level", "Volume", dbs),
            ],
        },
        Instrument::Drums(_) => &[
            ("kicks", "Kicks", dbs),
            ("snares", "Snares", dbs),
            ("hats", "Hi-hats", dbs),
            ("cymbals", "Cymbals", dbs),
            ("tune", "Pitch", semis),
            ("decay", "Length", times),
            ("tone", "Brightness", dbs),
            ("drive", "Drive", dbs),
        ],
        Instrument::Synth(_) => &[
            ("cutoff", "Brightness", hz),
            ("attack", "Slow start", secs),
            ("release", "Fade-out", secs),
            ("spread", "Thickness", cents),
            ("lfo_cutoff", "Wobble", octaves),
            ("drive", "Drive", pct),
        ],
        Instrument::Fm(_) => &[
            ("amount_a", "Brightness", plain),
            ("attack", "Slow start", secs),
            ("decay", "Ring", secs),
            ("release", "Fade-out", secs),
            ("detune", "Width", cents),
            ("lfo_volume", "Tremolo", pct),
        ],
        Instrument::Pluck(_) => &[
            ("bright", "Brightness", pct),
            ("decay", "Ring", secs),
            ("release", "Fade-out", secs),
            ("body", "Body", pct),
            ("drive", "Drive", pct),
        ],
        Instrument::Drum(_) => &[
            ("tune", "Pitch", semis),
            ("decay", "Length", secs),
            ("tone", "Brightness", pct),
            ("punch", "Punch", pct),
            ("drive", "Drive", pct),
        ],
        Instrument::Sampler(_) | Instrument::Plugin(_) => &[],
    }
}

/// Whether Easy mode has something to show for it. Sound files and plugins look the same in both.
pub fn has_easy(i: &Instrument) -> bool {
    !plain_knobs(i).is_empty()
}

fn mix(e: &mut Effect) -> Option<&mut f32> {
    match e {
        Effect::Reverb(r) => Some(&mut r.reverb_mix),
        Effect::Delay(d) => Some(&mut d.delay_mix),
        _ => None,
    }
}
/// How much of a reverb or echo a chain of effects has.
pub fn wet(fx: &mut Vec<Slot>, k: FxKind) -> f32 {
    let found = fx.iter_mut().find(|s| s.effect.kind() == k).filter(|s| s.on);
    found.and_then(|s| mix(&mut s.effect).copied()).unwrap_or(0.0)
}
/// Turning it up from nothing adds the effect or switches it on.
pub fn set_wet(fx: &mut Vec<Slot>, k: FxKind, v: f32) {
    if fx.len() >= MAX_SLOTS && !fx.iter().any(|s| s.effect.kind() == k) {
        return;
    }
    let s = slot_of(fx, k);
    s.on = v > 0.0;
    if let Some(m) = mix(&mut s.effect).filter(|_| v > 0.0) {
        *m = v;
    }
}
/// An effect of a chain as a single knob.
pub fn wet_knob(ui: &mut Ui, fx: &mut Vec<Slot>, k: FxKind, name: &str, size: f32) {
    let mut v = wet(fx, k);
    let room = fx.len() < MAX_SLOTS || fx.iter().any(|s| s.effect.kind() == k);
    if ui.add_enabled(room, Knob::new(&mut v, 0.0..=0.7, 0.0, name).size(size).fmt(pct)).changed() {
        set_wet(fx, k, v);
    }
}

fn row(ui: &mut Ui, on: bool, text: &str) -> Response {
    let t = RichText::new(text).color(if on { INK } else { TEXT });
    let b = Button::new(t).fill(if on { ACCENT } else { Color32::TRANSPARENT }).stroke(Stroke::NONE).truncate();
    ui.add(b)
}

impl App {
    /// The list of families as menus, for adding a channel.
    pub fn sound_menu(ui: &mut Ui) -> Option<Preset> {
        let mut chosen = None;
        for g in presets::all().chunk_by(|a, b| a.group == b.group) {
            ui.menu_button(&g[0].group, |ui| {
                ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                    for p in g {
                        let r = ui.button(&p.name);
                        if if p.about.is_empty() { r } else { r.on_hover_text(&p.about) }.clicked() {
                            chosen = Some(p.clone());
                            ui.close();
                        }
                    }
                });
            });
        }
        chosen
    }

    /// Puts a sound on the selected channel, and the sound's name too if the old name was only that of the old sound.
    pub fn use_sound(&mut self, p: &Preset) {
        let c = &mut self.project.channels[self.channel];
        let plain = c.name == c.sound || ["Synth", "FM synth", "Plucked string"].contains(&c.name.as_str());
        if plain {
            let insert = &mut self.project.inserts[c.insert];
            if insert.name == c.name && c.insert > 0 {
                insert.name = p.name.clone();
            }
            c.name = p.name.clone();
        }
        p.put_on(c);
    }

    /// Families, sounds, and the few knobs that matter most. True when a sound was picked and should be heard.
    pub fn easy(&mut self, ui: &mut Ui) -> bool {
        let now = self.project.channels[self.channel].sound.clone();
        let all = presets::all();
        // Show the family of the channel's sound until the person looks at another.
        if self.browsing.0 != self.channel || self.browsing.1.is_empty() {
            let family = if self.settings.presets.iter().any(|p| p.name == now) {
                MINE.to_string()
            } else {
                let start = match self.project.channels[self.channel].instrument {
                    Instrument::Drum(_) => "Drum machines",
                    Instrument::Synth(_) => "Synth leads",
                    Instrument::Bass(_) => "Bass: held low",
                    Instrument::SuperSynth(_) => "Synth: leads",
                    Instrument::StringsKeys(_) => "Played: guitars",
                    Instrument::SuperSampler(_) => crate::super_samplers::WAYS,
                    Instrument::Drums(_) => "Drum kits in one",
                    Instrument::Fm(_) => "Synth keys",
                    Instrument::Pluck(_) => "Synth plucks",
                    _ => all[0].group.as_str(),
                };
                all.iter().find(|p| p.name == now).map_or(start, |p| p.group.as_str()).to_string()
            };
            self.browsing = (self.channel, family);
        }
        let mut pick: Option<Preset> = None;
        let mut gone = None;
        ui.horizontal_top(|ui| {
            let high = 172.0;
            let list = |ui: &mut Ui, id: &str, wide: f32, add: &mut dyn FnMut(&mut Ui)| {
                Frame::new().fill(BG).corner_radius(4.0).inner_margin(3.0).show(ui, |ui| {
                    ui.set_width(wide);
                    ScrollArea::vertical().id_salt(id).max_height(high).auto_shrink([false, false]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| add(ui));
                    });
                });
            };
            // The browser at the left lists the same sounds.
            let lists = !self.browser.open || self.browser.tab != browser::Tab::Sounds;
            if lists {
                list(ui, "families", 148.0, &mut |ui| {
                    if !self.settings.presets.is_empty() && row(ui, self.browsing.1 == MINE, MINE).clicked() {
                        self.browsing.1 = MINE.into();
                    }
                    for g in all.chunk_by(|a, b| a.group == b.group) {
                        if row(ui, self.browsing.1 == g[0].group, &g[0].group).clicked() {
                            self.browsing.1 = g[0].group.clone();
                        }
                    }
                });
                list(ui, "sounds", 146.0, &mut |ui| {
                    if self.browsing.1 == MINE {
                        for (i, p) in self.settings.presets.iter().enumerate() {
                            let r = row(ui, p.name == now, &p.name).on_hover_text("Right-click to delete");
                            if r.clicked() {
                                pick = Some(p.clone());
                            }
                            r.context_menu(|ui| {
                                if ui.button("Delete this sound").clicked() {
                                    gone = Some(i);
                                }
                            });
                        }
                    }
                    for p in all.iter().filter(|p| p.group == self.browsing.1) {
                        let r = row(ui, p.name == now, &p.name);
                        let r = if p.about.is_empty() { r } else { r.on_hover_text(&p.about) };
                        if r.clicked() {
                            pick = Some(p.clone());
                        }
                    }
                });
            }
            ui.vertical(|ui| {
                let about = all.iter().find(|p| p.name == now).map_or("", |p| &p.about);
                let c = &mut self.project.channels[self.channel];
                let title = if now.is_empty() { "Pick a sound, or shape this one" } else { &now };
                ui.label(RichText::new(title).size(16.0).strong());
                let range = c.instrument.range().map(|(lo, hi)| {
                    let shift = |k: u8| (k as f32 - c.pitch).round().clamp(0.0, 127.0) as u8;
                    format!("Most real from {} to {}.", key_name(shift(lo)), key_name(shift(hi)))
                });
                let line = [about.to_string(), range.unwrap_or_default()]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .collect::<Vec<_>>();
                let line = line.iter().map(|s| s.trim_end_matches('.')).collect::<Vec<_>>().join(". ");
                ui.label(RichText::new(line).color(DIM));
                ui.add_space(4.0);
                let owner = Owner::Channel(self.channel);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                    for (name, label, fmt) in plain_knobs(&c.instrument) {
                        let mut turn = |ui: &mut Ui| match &mut c.instrument {
                            Instrument::Struck(s) => big_dial(ui, owner, s, name, label, *fmt),
                            Instrument::Held(s) => big_dial(ui, owner, s, name, label, *fmt),
                            Instrument::Organ(s) => big_dial(ui, owner, s, name, label, *fmt),
                            Instrument::Synth(s) => big_dial(ui, owner, s, name, label, *fmt),
                            Instrument::Bass(s) => big_dial(ui, owner, &mut **s, name, label, *fmt),
                            Instrument::SuperSynth(s) => big_dial(ui, owner, &mut **s, name, label, *fmt),
                            Instrument::SuperSampler(s) => big_dial(ui, owner, &mut **s, name, label, *fmt),
                            Instrument::Drums(s) => big_dial(ui, owner, &mut **s, name, label, *fmt),
                            Instrument::Fm(s) => big_dial(ui, owner, s, name, label, *fmt),
                            Instrument::Pluck(s) => big_dial(ui, owner, s, name, label, *fmt),
                            Instrument::Drum(s) => big_dial(ui, owner, s, name, label, *fmt),
                            _ => ui.label(""),
                        };
                        turn(ui);
                    }
                    // A bass has effects of its own, which leave its low layer clean.
                    let fx = match &mut c.instrument {
                        Instrument::Bass(b) => Some(&mut b.fx),
                        Instrument::SuperSynth(s) => Some(&mut s.core.fx),
                        Instrument::SuperSampler(s) => Some(&mut s.fx),
                        Instrument::Drums(d) => Some(&mut d.fx),
                        _ if c.insert > 0 => Some(&mut self.project.inserts[c.insert].fx),
                        _ => None,
                    };
                    if let Some(fx) = fx {
                        wet_knob(ui, fx, FxKind::Reverb, "Reverb", 36.0);
                        wet_knob(ui, fx, FxKind::Delay, "Echo", 36.0);
                    }
                });
                if let Instrument::Organ(s) = &mut c.instrument {
                    ui.checkbox(&mut s.fast, "Spin the speaker fast");
                }
            });
        });
        if let Some(i) = gone {
            self.settings.presets.remove(i);
            self.browsing.1.clear();
        }
        if let Some(p) = &pick {
            self.use_sound(p);
        }
        pick.is_some()
    }
}

/// Every setting of something struck or plucked.
pub fn struck(ui: &mut Ui, owner: Owner, s: &mut Struck) {
    section(ui, "What is hit", |ui| {
        ui.vertical(|ui| {
            ComboBox::from_id_salt("body").width(112.0).selected_text(s.body.name().replace('_', " ")).show_ui(
                ui,
                |ui| {
                    for b in Body::all() {
                        ui.selectable_value(&mut s.body, b, b.name().replace('_', " "));
                    }
                },
            );
            ui.checkbox(&mut s.let_ring, "Rings on")
                .on_hover_text("Goes on after the note ends, as drums and bells do");
        });
        dial(ui, owner, s, "tone", "Brightness", pct);
        dial(ui, owner, s, "knock", "Hit noise", times);
        dial(ui, owner, s, "position", "Position", |v| if v == 0.0 { "as it is".into() } else { pct(v) });
        dial(ui, owner, s, "velocity", "Velocity", pct);
        dial(ui, owner, s, "human", "Human", pct);
    });
    section(ui, "Ringing", |ui| {
        dial(ui, owner, s, "attack", "Fade-in", secs);
        dial(ui, owner, s, "ring", "Ring", times);
        dial(ui, owner, s, "damping", "Muted", pct);
        dial(ui, owner, s, "release", "Fade-out", secs);
        dial(ui, owner, s, "roll", "Roll", hz2);
    });
    section(ui, "Strings", |ui| {
        dial(ui, owner, s, "tune", "Tune", semis);
        dial(ui, owner, s, "detune", "Doubled", cents);
        dial(ui, owner, s, "octave", "Octave", pct);
        dial(ui, owner, s, "stretch", "Metal", plain);
        dial(ui, owner, s, "width", "Width", pct);
    });
    section(ui, "Movement", |ui| {
        dial(ui, owner, s, "vibrato", "Vibrato", cents);
        dial(ui, owner, s, "vib_rate", "Its speed", hz2);
        dial(ui, owner, s, "trem_depth", "Swing", pct);
        dial(ui, owner, s, "trem_rate", "Its speed", hz2);
        dial(ui, owner, s, "bend", "Bend", semis);
        dial(ui, owner, s, "bend_time", "Its time", secs);
    });
    section(ui, "Amplifier", |ui| {
        dial(ui, owner, s, "wah", "Wah", pct);
        dial(ui, owner, s, "drive", "Drive", pct);
        dial(ui, owner, s, "amp", "Speaker", pct);
        dial(ui, owner, s, "level", "Level", times);
    });
}

/// Every setting of something bowed, blown or sung.
pub fn held(ui: &mut Ui, owner: Owner, s: &mut Held) {
    section(ui, "What is played", |ui| {
        ComboBox::from_id_salt("breath").width(112.0).selected_text(s.body.name().replace('_', " ")).show_ui(
            ui,
            |ui| {
                for b in Breath::all() {
                    ui.selectable_value(&mut s.body, b, b.name().replace('_', " "));
                }
            },
        );
        dial(ui, owner, s, "dynamics", "Power", pct);
        dial(ui, owner, s, "tone", "Brightness", pct);
        dial(ui, owner, s, "breath", "Breath", times);
        dial(ui, owner, s, "chiff", "Chiff", times);
        dial(ui, owner, s, "growl", "Growl", pct);
        dial(ui, owner, s, "octave", "Octave", pct);
    });
    section(ui, "Each note", |ui| {
        dial(ui, owner, s, "attack", "Slow start", times);
        dial(ui, owner, s, "accent", "Accent", pct);
        dial(ui, owner, s, "swell", "Swell", secs);
        dial(ui, owner, s, "release", "Fade-out", secs);
        dial(ui, owner, s, "scoop", "Scoop", semis);
        dial(ui, owner, s, "scoop_time", "Its time", secs);
    });
    section(ui, "Movement", |ui| {
        dial(ui, owner, s, "vibrato", "Vibrato", cents);
        dial(ui, owner, s, "vib_rate", "Its speed", hz2);
        dial(ui, owner, s, "vib_delay", "Its delay", secs);
        dial(ui, owner, s, "tremolo", "Tremolo", pct);
        dial(ui, owner, s, "trem_rate", "Its speed", hz2);
        dial(ui, owner, s, "human", "Human", pct);
    });
    section(ui, "Players", |ui| {
        if dial(ui, owner, s, "players", "Players", whole).drag_stopped() {
            s.players = s.players.round();
        }
        dial(ui, owner, s, "spread", "Spread", cents);
        dial(ui, owner, s, "width", "Width", pct);
    });
    section(ui, "Output", |ui| {
        dial(ui, owner, s, "tune", "Tune", semis);
        dial(ui, owner, s, "drive", "Drive", pct);
        dial(ui, owner, s, "level", "Level", times);
    });
}

/// Every setting of the organ.
pub fn organ(ui: &mut Ui, owner: Owner, s: &mut Organ) {
    section(ui, "Drawbars", |ui| {
        for (name, label) in [
            ("bar_16", "16'"),
            ("bar_5", "5 1/3'"),
            ("bar_8", "8'"),
            ("bar_4", "4'"),
            ("bar_2_23", "2 2/3'"),
            ("bar_2", "2'"),
            ("bar_1_35", "1 3/5'"),
            ("bar_1_13", "1 1/3'"),
            ("bar_1", "1'"),
        ] {
            dial(ui, owner, s, name, label, whole);
        }
    });
    section(ui, "Keys", |ui| {
        dial(ui, owner, s, "percussion", "Ping", pct);
        dial(ui, owner, s, "perc_decay", "Its length", secs);
        ui.checkbox(&mut s.third, "Third harmonic");
        dial(ui, owner, s, "click", "Click", pct);
        dial(ui, owner, s, "attack", "Fade-in", secs);
        dial(ui, owner, s, "release", "Fade-out", secs);
    });
    section(ui, "Speaker", |ui| {
        ui.checkbox(&mut s.fast, "Fast");
        dial(ui, owner, s, "rotor", "Amount", pct);
        dial(ui, owner, s, "slow_rate", "Slow speed", hz2);
        dial(ui, owner, s, "fast_rate", "Fast speed", hz2);
        dial(ui, owner, s, "vibrato", "Vibrato", pct);
        dial(ui, owner, s, "tone", "Brightness", pct);
        dial(ui, owner, s, "drive", "Growl", pct);
        dial(ui, owner, s, "level", "Level", times);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sounds::Settings;

    #[test]
    fn every_easy_knob_turns_a_real_setting() {
        for p in presets::all() {
            // Strings, guitar and keys has one screen only, which begins with its main controls.
            assert!(has_easy(&p.instrument) || matches!(p.instrument, Instrument::StringsKeys(_)), "{}", p.name);
            for (name, ..) in plain_knobs(&p.instrument) {
                let found = match &mut p.instrument.clone() {
                    Instrument::Struck(s) => s.knob(name).is_some(),
                    Instrument::Held(s) => s.knob(name).is_some(),
                    Instrument::Organ(s) => s.knob(name).is_some(),
                    Instrument::Synth(s) => s.knob(name).is_some(),
                    Instrument::Bass(s) => s.knob(name).is_some(),
                    Instrument::SuperSynth(s) => s.knob(name).is_some(),
                    Instrument::SuperSampler(s) => s.knob(name).is_some(),
                    Instrument::Drums(s) => s.knob(name).is_some(),
                    Instrument::Fm(s) => s.knob(name).is_some(),
                    Instrument::Pluck(s) => s.knob(name).is_some(),
                    Instrument::Drum(s) => s.knob(name).is_some(),
                    _ => false,
                };
                assert!(found, "{} has no {name}", p.name);
            }
        }
    }
}
