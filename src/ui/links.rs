//! MIDI controllers: linking a knob of one to a setting, and turning the setting when it moves.

use super::widgets::*;
use super::*;
use crate::controller::{Link, Moved, PEDAL, Turn, control_name};
use std::time::{Duration, Instant};

/// A knob that is being turned is one undo step. It ends after this long without a move.
const STILL: Duration = Duration::from_millis(600);

#[derive(Default)]
pub struct State {
    pub show: bool,
    /// The setting that waits for a knob to be turned.
    waits: Option<Target>,
    /// The knob that moved last.
    pub last: Option<Moved>,
    turned: Option<Instant>,
    fresh: Option<Fresh>,
}
/// A knob that was linked just now, while it is still being found out how it sends.
struct Fresh {
    knob: (u8, u8),
    /// Where its setting was, from 0 to 1.
    at: f32,
    last: u8,
    /// How many more messages to look at.
    more: u32,
}
impl State {
    pub fn waiting(&self) -> bool {
        self.waits.is_some()
    }
    pub fn turning(&self) -> bool {
        self.turned.is_some_and(|t| t.elapsed() < STILL)
    }
}

impl App {
    /// Takes in what the knobs of MIDI controllers did since the last time.
    pub fn midi_knobs(&mut self, ctx: &Context) {
        match take_midi(ctx) {
            Some(MidiRequest::Link(t)) => self.links.waits = Some(t),
            Some(MidiRequest::Unlink(t)) => {
                self.project.midi_links.retain(|l| l.target != t);
                self.say(format!("No MIDI knob turns {} now.", self.project.target_name(&t)));
            }
            None => {}
        }
        for k @ (channel, control, v) in self.shared.take_turned() {
            self.links.last = Some(k);
            if control != PEDAL
                && let Some(target) = self.links.waits.take()
            {
                let name = self.project.target_name(&target);
                let old = self.project.link_knob(Link { control, channel, turn: Turn::Whole, target });
                let mut text = format!("MIDI {} now turns {name}.", control_name(channel, control));
                if let Some(t) = old {
                    text += &format!(" It no longer turns {}.", self.project.target_name(&t));
                }
                self.say(text);
                // The link is a step of its own, apart from what turning the knob does next.
                self.commit();
                let at = self.project.midi_links.last().map(|l| l.target.clone()).and_then(|t| self.height(&t));
                self.links.fresh = at.map(|at| Fresh { knob: (channel, control), at, last: v, more: 24 });
                continue;
            }
            let Some(i) = self.project.midi_links.iter().position(|l| (l.channel, l.control) == (channel, control)) else { continue };
            let Link { mut turn, target, .. } = self.project.midi_links[i].clone();
            let Some(mut from) = self.height(&target) else { continue };
            if let Some(f) = self.links.fresh.as_mut().filter(|f| f.knob == (channel, control) && v > 0) {
                let found = turn.guess(f.last, v);
                if found != turn {
                    // Until now its steps were taken for places, so go back to where the setting was.
                    (turn, from) = (found, f.at);
                    self.project.midi_links[i].turn = found;
                }
                (f.last, f.more) = (v, f.more - 1);
                if f.more == 0 {
                    self.links.fresh = None;
                }
            }
            self.set_height(&target, turn.to(from, v));
            self.links.turned = Some(Instant::now());
        }
        let now = self.project.midi_links.iter().map(|l| (l.target.clone(), l.name())).collect();
        tell_midi(ctx, now);
    }

    /// Where a setting is, from 0 to 1.
    fn height(&mut self, t: &Target) -> Option<f32> {
        match t {
            Target::Plugin { id, param, .. } => Some(self.plug.live.get(id)?.as_ref().ok()?.param(*param) as f32),
            t => auto::setting(&mut self.project, t).map(|s| s.range.height(*s.value)),
        }
    }
    fn set_height(&mut self, t: &Target, v: f32) {
        if let Target::Plugin { id, param, .. } = t {
            if let Some(Ok(l)) = self.plug.live.get(id) {
                l.set_param(*param, v as f64);
                self.plug.touched = true;
            }
        } else if let Some(s) = auto::setting(&mut self.project, t) {
            *s.value = s.range.real(v);
        }
    }

    /// The controllers that are there, in words.
    pub fn midi_found(&self) -> String {
        let Ok(a) = &self.audio else { return "None, because there is no sound device".into() };
        let busy = a.midi_busy.iter().map(|n| format!("{n} (another program is using it)"));
        let all: Vec<String> = a.midi_ports.iter().cloned().chain(busy).collect();
        if all.is_empty() { "None found".into() } else { all.join(", ") }
    }

    pub fn midi_windows(&mut self, ctx: &Context) {
        if let Some(t) = self.links.waits.clone() {
            let mut stop = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
            Window::new("Link to a MIDI knob").resizable(false).collapsible(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label(RichText::new("Turn a knob or move a slider on your controller now.").font(bold(14.0)));
                ui.label(format!("It will turn {}.", self.project.target_name(&t)));
                ui.add_space(4.0);
                ui.label(RichText::new(format!("Controllers: {}", self.midi_found())).color(DIM));
                ui.horizontal(|ui| {
                    stop |= ui.button("Cancel").clicked();
                    self.find_controllers(ui);
                });
            });
            if stop {
                self.links.waits = None;
            }
        }
        let mut open = self.links.show;
        Window::new("MIDI controller").open(&mut open).resizable(false).collapsible(false).default_width(520.0).show(ctx, |ui| {
            Grid::new("controllers").num_columns(2).show(ui, |ui| {
                ui.label("Found");
                ui.label(self.midi_found());
                ui.end_row();
                ui.label("Moved last");
                ui.label(match self.links.last {
                    Some((c, n, v)) => format!("{}, at {v} of 127", if n == PEDAL { "sustain pedal".into() } else { control_name(c, n) }),
                    None => "Nothing yet. Turn a knob to test it".into(),
                });
                ui.end_row();
            });
            self.find_controllers(ui);
            ui.separator();
            let links = &self.project.midi_links;
            if links.is_empty() {
                ui.label("No knob is linked yet. Right-click a knob or fader in Ferrobeat and choose Link to a MIDI knob.");
            }
            let names: Vec<String> = links.iter().map(|l| self.project.target_name(&l.target)).collect();
            let mut gone = None;
            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                Grid::new("links").num_columns(4).striped(true).show(ui, |ui| {
                    for (i, (l, name)) in self.project.midi_links.iter_mut().zip(&names).enumerate() {
                        ui.label(format!("MIDI {}", l.name()));
                        ui.label(name);
                        ComboBox::from_id_salt(("turn", i)).width(170.0).selected_text(l.turn.label()).show_ui(ui, |ui| {
                            for t in Turn::ALL {
                                ui.selectable_value(&mut l.turn, t, t.label());
                            }
                        }).response.on_hover_text("How the knob sends. This is found out when it is linked. Change it only if the setting jumps about while you turn");
                        if ui.button("Unlink").clicked() {
                            gone = Some(i);
                        }
                        ui.end_row();
                    }
                });
            });
            if let Some(i) = gone {
                self.project.midi_links.remove(i);
            }
            ui.label(RichText::new("Links are saved with the song.").color(DIM));
        });
        self.links.show = open;
    }
    fn find_controllers(&mut self, ui: &mut Ui) {
        let r = ui.button("Look for controllers again");
        if r.on_hover_text("For one that was plugged in after Ferrobeat started. Stops the song").clicked() {
            self.connect();
        }
    }
}
