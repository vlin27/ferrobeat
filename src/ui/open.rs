//! Opening plugins: from a track on the timeline, from the list of plugins, and the window that shows an instrument.

use super::face::{self, Apart, apart, set_apart};
use super::widgets::*;
use super::*;

/// The plugin that an instrument is, in a few letters.
pub fn plugin_name(i: &Instrument) -> &str {
    match i {
        Instrument::Synth(_) => "Simple synth",
        Instrument::Bass(_) => "Bass",
        Instrument::SuperSynth(_) => "Synth",
        Instrument::StringsKeys(_) => "Strings and keys",
        Instrument::SuperSampler(_) => "Sampler",
        Instrument::Drums(_) => "Drums",
        Instrument::Fm(_) => "FM synth",
        Instrument::Pluck(_) => "Plucked string",
        Instrument::Drum(_) => "Single drum",
        Instrument::Struck(_) => "Struck",
        Instrument::Held(_) => "Bowed or blown",
        Instrument::Organ(_) => "Organ",
        Instrument::Sampler(_) => "Simple sampler",
        Instrument::Plugin(p) => &p.name,
    }
}

/// Ferrobeat's own instruments as they are when new, with what each is for. The large ones come first.
pub fn own_instruments() -> Vec<(&'static str, &'static str, Instrument)> {
    vec![
        ("Synth", "Electronic sounds: leads, pads, plucks", Instrument::SuperSynth(Box::default())),
        ("Bass", "Low sounds, from a plain sub to a growl that wobbles", Instrument::Bass(Box::default())),
        ("Drums", "A whole drum kit on pads", Instrument::Drums(Box::default())),
        ("Strings, guitar and keys", "Guitars, pianos, organs and bowed strings", Instrument::StringsKeys(Box::default())),
        ("Sampler", "Plays recordings across the keys, whole or in slices", Instrument::SuperSampler(Box::default())),
        ("Simple synth", "Two tones and a filter", Instrument::Synth(Synth::default())),
        ("FM synth", "Bells and glassy sounds, made by tones that bend each other", Instrument::Fm(Fm::default())),
        ("Plucked string", "One plucked string", Instrument::Pluck(Pluck::default())),
        ("Struck or plucked", "Pianos, mallets, bells and real drums", Instrument::Struck(Struck::default())),
        ("Bowed, blown or sung", "Violins, flutes, brass and choirs", Instrument::Held(Held::default())),
        ("Organ", "An organ with a turning speaker", Instrument::Organ(Organ::default())),
        ("Single drum", "One electronic drum hit", Instrument::Drum(Drum::new(DrumKind::ALL[0]))),
    ]
}

/// A line of a list: a name, and something paler at its right if there is room.
fn line(ui: &mut Ui, name: &str, side: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 21.0), Sense::click());
    let p = ui.painter_at(r);
    if resp.hovered() {
        p.rect_filled(r, 4.0, HOVER);
    }
    let text = p.layout_no_wrap(name.into(), FontId::proportional(12.5), TEXT);
    let side = p.layout_no_wrap(side.into(), FontId::proportional(11.0), DIM);
    let end = r.left() + 8.0 + text.size().x;
    p.galley(pos2(r.left() + 8.0, r.center().y - text.size().y / 2.0), text, TEXT);
    let x = (r.right() - 6.0 - side.size().x).max(end + 10.0);
    p.galley(pos2(x, r.center().y - side.size().y / 2.0), side, DIM);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    resp
}

impl App {
    /// Opens the plugin of the chosen channel in a window.
    pub fn open_instrument(&mut self) {
        let ctx = self.ctx.clone();
        match self.project.channels.get(self.channel).map(|c| &c.instrument) {
            Some(Instrument::Plugin(p)) => {
                let id = p.id;
                // Without a window of its own, its settings are shown in one of ours.
                if !self.show_plugin_window(id) {
                    set_apart(&ctx, Some(Apart::Instrument));
                }
            }
            Some(_) => set_apart(&ctx, Some(Apart::Instrument)),
            None => {}
        }
    }
    pub fn open_channel(&mut self, c: usize) {
        if let Some(l) = (0..LANES).find(|l| self.project.lane_channels(*l).contains(&c)) {
            self.playlist.track = l;
        }
        self.pick_channel(c);
        self.open_instrument();
    }
    /// Opens the plugin that plays a track.
    pub fn open_track(&mut self, lane: usize) {
        self.pick_track(lane);
        let all = self.project.lane_channels(lane);
        if let Some(&first) = all.first() {
            if !all.contains(&self.channel) {
                self.pick_channel(first);
            }
            self.open_instrument();
        }
    }
    pub fn open_effect(&mut self, insert: usize, slot: u32) {
        (self.insert, self.slot) = (insert, slot);
        set_apart(&self.ctx, Some(Apart::Effect(insert, slot)));
    }
    /// What plays a track, in a few letters. None for recordings and curves.
    pub fn track_plugin(&self, lane: usize) -> Option<String> {
        let all = self.project.lane_channels(lane);
        let c = all.iter().find(|c| **c == self.channel).or(all.first())?;
        let name = plugin_name(&self.project.channels.get(*c)?.instrument);
        Some(if all.len() > 1 { format!("{name} x{}", all.len()) } else { name.into() })
    }

    /// The plugin that is open in a window of its own.
    pub fn plugin_window(&mut self, ctx: &Context) {
        let mut open = true;
        // Beside the names of the tracks, so that the next plugin can be opened from there.
        let place = pos2(if self.browser.open { 424.0 } else { 210.0 }, 110.0);
        match apart(ctx) {
            Some(Apart::Effect(insert, slot)) => {
                let names: Vec<String> =
                    self.project.inserts.iter().enumerate().map(|(i, x)| format!("{i}  {}", x.name)).collect();
                let found = self.project.inserts.get_mut(insert).and_then(|x| x.fx.iter_mut().find(|s| s.id == slot));
                let Some(s) = found else { return set_apart(ctx, None) };
                let kind = s.effect.kind();
                if kind.large() {
                    ctx.data_mut(|d| d.insert_temp(Id::unique("on"), names[insert].split_once("  ").map_or("", |n| n.1).to_string()));
                    return face::window(ctx, Id::unique("effect window"), |ui| {
                        if !s.on {
                            ui.set_opacity(0.6);
                        }
                        ui.push_id(slot, |ui| mixer::whole(ui, Owner::Effect(insert, slot), &mut s.effect, &names));
                    });
                }
                let title = format!("{} on {}", kind.label(), names[insert].split_once("  ").map_or("", |n| n.1));
                Window::new(title)
                    .id(Id::unique("small effect window"))
                    .default_pos(place)
                    .open(&mut open)
                    .default_size([420.0, 200.0])
                    .min_width(330.0)
                    .show(ctx, |ui| {
                        ui.checkbox(&mut s.on, "On");
                        ScrollArea::vertical().show(ui, |ui| {
                            ui.push_id(slot, |ui| {
                                ui.horizontal_wrapped(|ui| mixer::effect(ui, Owner::Effect(insert, slot), &mut s.effect, &names));
                            });
                        });
                    });
            }
            Some(Apart::Instrument) => {
                let Some(c) = self.project.channels.get(self.channel) else { return set_apart(ctx, None) };
                if c.instrument.is_large() {
                    return face::window(ctx, Id::unique("instrument window"), |ui| self.large(ui));
                }
                let name = plugin_name(&c.instrument);
                let title = if c.name == name { name.to_string() } else { format!("{name} on {}", c.name) };
                Window::new(title)
                    .id(Id::unique("small instrument window"))
                    .default_pos(place)
                    .open(&mut open)
                    .default_size([520.0, 420.0])
                    .min_width(360.0)
                    .show(ctx, |ui| {
                        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            ui.push_id(self.channel, |ui| self.instrument(ui));
                        });
                    });
            }
            None => return,
        }
        if !open {
            set_apart(ctx, None);
        }
    }

    /// Every plugin there is: Ferrobeat's own, those on this computer, and those that the song uses.
    pub fn plugin_list(&mut self, ui: &mut Ui) {
        let (mut track, mut effect, mut channel, mut slot) = (None, None, None, None);
        let to = self.project.inserts[self.insert].name.clone();
        ScrollArea::vertical().id_salt("plugins").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let head = |t: &str| CollapsingHeader::new(RichText::new(t).font(bold(13.0))).default_open(true);
            head("Instruments").show_unindented(ui, |ui| {
                for (name, about, i) in own_instruments() {
                    if line(ui, name, "").on_hover_text(format!("{about}\nClick to add it on a new track and open it")).clicked() {
                        track = Some((name, i));
                    }
                }
                if ui.button("VST3 instrument...").on_hover_text("From another maker, installed on this computer").clicked() {
                    self.open_picker(plugins::Pick::Instrument);
                }
            });
            head("Effects").show_unindented(ui, |ui| {
                ui.label(RichText::new(format!("Goes on: {to}")).color(DIM))
                    .on_hover_text("The track you have chosen. Click another track to change it");
                let (big, small): (Vec<FxKind>, Vec<FxKind>) = FxKind::ALL.iter().partition(|k| k.large());
                for k in big.into_iter().chain(small) {
                    if line(ui, k.label(), "").on_hover_text(format!("{}\nClick to add it to {to} and open it", k.about())).clicked() {
                        effect = Some(k);
                    }
                }
                if ui.button("VST3 effect...").on_hover_text("From another maker, installed on this computer").clicked() {
                    self.open_picker(plugins::Pick::Effect(self.insert));
                }
            });
            head("In this song").show_unindented(ui, |ui| {
                for (i, c) in self.project.channels.iter().enumerate() {
                    if line(ui, plugin_name(&c.instrument), &c.name).on_hover_text("Click to open it").clicked() {
                        channel = Some(i);
                    }
                }
                for (i, x) in self.project.inserts.iter().enumerate() {
                    for s in &x.fx {
                        if line(ui, s.effect.kind().label(), &x.name).on_hover_text("Click to open it").clicked() {
                            slot = Some((i, s.id));
                        }
                    }
                }
            });
        });
        if let Some((name, i)) = track {
            let before = self.project.channels.len();
            self.new_track(name, i);
            if self.project.channels.len() > before {
                self.open_instrument();
            }
        }
        if let Some(k) = effect {
            let fx = &mut self.project.inserts[self.insert].fx;
            if fx.len() < MAX_SLOTS {
                let at = fx.len();
                let id = put_slot(fx, at, k).id;
                self.open_effect(self.insert, id);
            } else {
                self.fail(format!("{to} has as many effects as it can hold."));
            }
        }
        if let Some(c) = channel {
            self.open_channel(c);
        }
        if let Some((i, id)) = slot {
            self.open_effect(i, id);
        }
    }
}
