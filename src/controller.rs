//! MIDI controllers: what their keys, pedal and wheel do, and which knob turns what in the app.

use crate::auto::Target;
use crate::engine::Cmd;
use crate::model::Project;
use serde::{Deserialize, Serialize};

/// How a knob tells where it is. Most say how far they are turned. Knobs without an end say only which way they
/// went, and there are four customs for that. Some send a 0 between two steps, which means nothing.
#[derive(Clone, Copy, PartialEq, Default, Debug, Serialize, Deserialize)]
pub enum Turn {
    #[default]
    Whole,
    /// 1 is a step up and 127 a step down.
    Endless,
    /// 65 is a step up and 63 a step down.
    EndlessMiddle,
    /// 1 is a step up and 65 a step down.
    EndlessSign,
    /// 17 is a step up and 15 a step down.
    EndlessSixteen,
}
impl Turn {
    pub const ALL: [Turn; 5] = [Turn::Whole, Turn::Endless, Turn::EndlessMiddle, Turn::EndlessSign, Turn::EndlessSixteen];
    pub fn label(self) -> &'static str {
        match self {
            Turn::Whole => "Position, the usual",
            Turn::Endless => "Steps, 1 up and 127 down",
            Turn::EndlessMiddle => "Steps, 65 up and 63 down",
            Turn::EndlessSign => "Steps, 1 up and 65 down",
            Turn::EndlessSixteen => "Steps, 17 up and 15 down",
        }
    }
    /// Where the setting goes, from 0 to 1, when it is at `now` and the knob sends `v`.
    pub fn to(self, now: f32, v: u8) -> f32 {
        let v = v.min(127) as i32;
        let steps = match self {
            Turn::Whole => return v as f32 / 127.0,
            _ if v == 0 => 0,
            Turn::Endless => v - (v >= 64) as i32 * 128,
            Turn::EndlessMiddle => v - 64,
            Turn::EndlessSixteen => v - 16,
            Turn::EndlessSign => if v >= 64 { 64 - v } else { v },
        };
        (now + steps as f32 / 127.0).clamp(0.0, 1.0)
    }
    /// Finds out from two messages in a row that a knob is endless. One with ends never sends the same twice, as
    /// it has to move to send anything. Zeros in between do not count. Takes no notice of 127, which buttons repeat.
    pub fn guess(self, last: u8, v: u8) -> Turn {
        match (self, v) {
            // 1 and 65 up to here looked like 1 and 127.
            (Turn::Endless, 65..=67) => Turn::EndlessSign,
            (Turn::Whole, _) if last != v => Turn::Whole,
            (Turn::Whole, 1..=3) => Turn::Endless,
            (Turn::Whole, 13..=15 | 17..=19) => Turn::EndlessSixteen,
            (Turn::Whole, 61..=63 | 65..=67) => Turn::EndlessMiddle,
            _ => self,
        }
    }
}

/// A knob or slider of a controller and the setting it turns. Any controller that sends this number turns it, so
/// that it still works in another socket.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Link {
    /// Its number, from 0 to 119. MIDI calls it a control change, or CC.
    pub control: u8,
    /// The MIDI channel it sends on, from 0 to 15. People count them from 1.
    pub channel: u8,
    #[serde(default)]
    pub turn: Turn,
    pub target: Target,
}
impl Link {
    pub fn name(&self) -> String {
        control_name(self.channel, self.control)
    }
}
pub fn control_name(channel: u8, control: u8) -> String {
    if channel == 0 { format!("knob {control}") } else { format!("knob {control} on channel {}", channel + 1) }
}

/// The sustain pedal. It holds notes, so it turns nothing.
pub const PEDAL: u8 = 64;
/// From here on the numbers are orders to the whole instrument, such as silence.
pub const CONTROLS: u8 = 120;
/// How far the pitch bend wheel bends, in semitones.
const BEND: f32 = 2.0;

impl Project {
    /// Links a knob to a setting. Each knob turns one thing, and each thing is turned by one knob. Gives back what
    /// the knob turned before.
    pub fn link_knob(&mut self, l: Link) -> Option<Target> {
        let mine = |x: &Link| (x.channel, x.control) == (l.channel, l.control);
        let old = self.midi_links.iter().find(|x| mine(x) && x.target != l.target).map(|x| x.target.clone());
        self.midi_links.retain(|x| !mine(x) && x.target != l.target);
        self.midi_links.push(l);
        old
    }
}

/// A knob that moved: its MIDI channel, its number and what it sent.
pub type Moved = (u8, u8, u8);

/// What to do about a message.
pub enum Act {
    Play(Cmd),
    Knob(Moved),
}

/// The keys of all controllers together, and the pedal under them.
pub struct Hands {
    /// The channel that each key that sounds was played on. It may no longer be the chosen one.
    on: [Option<usize>; 128],
    /// Keys that are up, but whose notes the pedal holds.
    waiting: [bool; 128],
    pedal: bool,
}
impl Default for Hands {
    fn default() -> Self {
        Hands { on: [None; 128], waiting: [false; 128], pedal: false }
    }
}
impl Hands {
    /// Takes in one MIDI message. `channel` is the instrument that is chosen in the app.
    pub fn hear(&mut self, m: &[u8], channel: usize, act: &mut impl FnMut(Act)) {
        let &[kind, a, b, ..] = m else { return };
        let (a, b) = (a & 127, b & 127);
        match kind & 0xF0 {
            0x90 if b > 0 => {
                // The pedal may still hold the last one.
                self.let_go(a, act);
                self.on[a as usize] = Some(channel);
                act(Act::Play(Cmd::NoteOn { channel, key: a, vel: b as f32 / 127.0 }));
            }
            0x80 | 0x90 if self.pedal => self.waiting[a as usize] = self.on[a as usize].is_some(),
            0x80 | 0x90 => self.let_go(a, act),
            0xB0 if a >= CONTROLS => {
                // Sound off and notes off, which controllers send from a panic button.
                if matches!(a, 120 | 123..) {
                    self.pedal = false;
                    (0..128).for_each(|k| self.let_go(k, act));
                }
            }
            0xB0 => {
                if a == PEDAL {
                    self.pedal = b >= 64;
                    if !self.pedal {
                        for k in 0..128 {
                            if self.waiting[k as usize] {
                                self.let_go(k, act);
                            }
                        }
                    }
                }
                act(Act::Knob((kind & 15, a, b)));
            }
            0xE0 => {
                let v = (b as i32) << 7 | a as i32;
                act(Act::Play(Cmd::Bend { channel, by: (v - 8192) as f32 / 8192.0 * BEND }));
            }
            _ => {}
        }
    }
    fn let_go(&mut self, key: u8, act: &mut impl FnMut(Act)) {
        self.waiting[key as usize] = false;
        if let Some(channel) = self.on[key as usize].take() {
            act(Act::Play(Cmd::NoteOff { channel, key }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auto::Owner;

    /// What comes out, in short: +60 and -60 for notes with their channel, ~ for the wheel, k for a knob.
    fn heard(h: &mut Hands, m: &[u8], channel: usize) -> String {
        let mut out = vec![];
        h.hear(m, channel, &mut |a| {
            out.push(match a {
                Act::Play(Cmd::NoteOn { channel, key, .. }) => format!("+{key}@{channel}"),
                Act::Play(Cmd::NoteOff { channel, key }) => format!("-{key}@{channel}"),
                Act::Play(Cmd::Bend { channel, by }) => format!("~{by:.2}@{channel}"),
                Act::Knob((ch, n, v)) => format!("k{ch}.{n}={v}"),
                _ => "?".into(),
            })
        });
        out.join(" ")
    }

    #[test]
    fn the_pedal_holds_notes_until_it_comes_up() {
        let mut h = Hands::default();
        assert_eq!(heard(&mut h, &[0x90, 60, 100], 2), "+60@2");
        assert_eq!(heard(&mut h, &[0xB0, 64, 127], 2), "k0.64=127");
        assert_eq!(heard(&mut h, &[0x80, 60, 0], 2), "");
        assert_eq!(heard(&mut h, &[0x90, 64, 90], 2), "+64@2");
        // Struck again under the pedal, the first one ends.
        assert_eq!(heard(&mut h, &[0x90, 60, 100], 2), "-60@2 +60@2");
        assert_eq!(heard(&mut h, &[0x90, 60, 0], 2), "");
        // 64 is still held by its finger.
        assert_eq!(heard(&mut h, &[0xB0, 64, 0], 2), "-60@2 k0.64=0");
        assert_eq!(heard(&mut h, &[0x80, 64, 0], 2), "-64@2");
        assert_eq!(heard(&mut h, &[0x80, 64, 0], 2), "");
    }

    #[test]
    fn a_note_ends_on_the_channel_it_began_on() {
        let mut h = Hands::default();
        assert_eq!(heard(&mut h, &[0x95, 50, 1], 0), "+50@0");
        assert_eq!(heard(&mut h, &[0x85, 50, 1], 3), "-50@0");
        heard(&mut h, &[0x90, 51, 1], 1);
        assert_eq!(heard(&mut h, &[0xB0, 123, 0], 3), "-51@1");
        assert_eq!(heard(&mut h, &[0xB0, 121, 0], 3), "");
    }

    #[test]
    fn the_wheel_and_knobs_are_read() {
        let mut h = Hands::default();
        assert_eq!(heard(&mut h, &[0xE0, 0, 64], 1), "~0.00@1");
        assert_eq!(heard(&mut h, &[0xE0, 0, 0], 1), "~-2.00@1");
        assert_eq!(heard(&mut h, &[0xE0, 127, 127], 1), "~2.00@1");
        assert_eq!(heard(&mut h, &[0xB3, 0, 5], 1), "k3.0=5");
        // The pads of an Arturia MiniLab mkII: eight play notes, and eight are switches that can be linked.
        assert_eq!(heard(&mut h, &[0x99, 36, 90], 1), "+36@1");
        assert_eq!(heard(&mut h, &[0xA9, 36, 50], 1), "");
        assert_eq!(heard(&mut h, &[0x89, 36, 0], 1), "-36@1");
        assert_eq!(heard(&mut h, &[0xB0, 22, 127], 1), "k0.22=127");
        // A program change and a cut-off message.
        assert_eq!(heard(&mut h, &[0xC0, 5], 1), "");
        assert_eq!(heard(&mut h, &[], 1), "");
    }

    #[test]
    fn endless_knobs_move_by_steps() {
        let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-5, "{a} {b}");
        let step = 1.0 / 127.0;
        near(Turn::Whole.to(0.3, 127), 1.0);
        near(Turn::Whole.to(0.3, 0), 0.0);
        for (t, up, down) in [(Turn::Endless, 1, 127), (Turn::EndlessMiddle, 65, 63), (Turn::EndlessSign, 1, 65), (Turn::EndlessSixteen, 17, 15)] {
            near(t.to(0.5, 0), 0.5);
            let first = if up == 1 { Turn::Endless } else { t };
            assert_eq!(Turn::Whole.guess(up, up), first);
            assert!(first.guess(up, down) == t || t == Turn::EndlessSign);
            near(t.to(0.5, up), 0.5 + step);
            near(t.to(0.5, down), 0.5 - step);
            near(t.to(0.0, down), 0.0);
            near(t.to(1.0, up), 1.0);
        }
        assert_eq!(Turn::Endless.guess(1, 65), Turn::EndlessSign);
        // A usual knob on its way, and a button.
        assert_eq!(Turn::Whole.guess(64, 65), Turn::Whole);
        assert_eq!(Turn::Whole.guess(127, 127), Turn::Whole);
    }

    #[test]
    fn a_knob_turns_one_thing() {
        let mut p = Project::demo();
        let l = |control, t: &str, c| Link { control, channel: 0, turn: Turn::Whole, target: Owner::Channel(c).target(t) };
        assert!(p.link_knob(l(21, "volume", 0)).is_none());
        assert_eq!(p.link_knob(l(21, "pan", 1)), Some(Owner::Channel(0).target("volume")));
        assert!(p.link_knob(l(22, "pan", 1)).is_none(), "the same setting, with another knob");
        assert_eq!(p.midi_links.len(), 1);
        p.link_knob(l(23, "volume", 3));
        // Links stay with their channel, survive a save, and go when what they turn is gone.
        p.remove_channel(2);
        assert_eq!(p.midi_links[1].target, Owner::Channel(2).target("volume"));
        let mut q: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        q.sanitize();
        assert!(q == p);
        q.midi_links.push(l(24, "no such thing", 0));
        q.midi_links.push(l(200, "volume", 0));
        q.sanitize();
        assert!(q.midi_links == p.midi_links);
        q.remove_channel(1);
        assert_eq!(q.midi_links.len(), 1);
    }
}
