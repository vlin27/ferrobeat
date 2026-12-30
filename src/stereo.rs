//! Stereo and volume: how loud a sound is, where it is between left and right, and how wide.

use crate::bass::Character;
use crate::motion::Shape;
use crate::moves::Moves;
use crate::parts::{Extra, Parts, large, parts};
use crate::sounds::{Range, Settings, choices, round, settings, tame};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

choices!(Ear { None "Neither", Left "Left", Right "Right", Both "Both" });
impl Ear {
    pub fn is(self, side: usize) -> bool {
        self == Ear::Both || self as usize == side + 1
    }
}
choices!(
    /// What turning to one side does with the other.
    Law { Balance "Make the other side quieter", Turn "Move the other side over" }
);
choices!(Hear { All "The result", Middle "Only the middle", Sides "Only the sides", Changed "Only what was changed" });
choices!(When { First "Before the mixing", Mixed "After the mixing", Last "After everything" });
choices!(Aim { Pan "Left and right", Volume "Volume", Width "Width" });

settings!(
    #[derive(Copy)]
    Whole {
        law: Law = Law::Balance, "What 'pan' does: Balance makes the other side quieter, Turn moves its sound over, so that nothing gets lost";
        mute: Ear = Ear::None, "Silences None, Left, Right or Both";
        flip: Ear = Ear::None, "Turns the wave of None, Left, Right or Both upside down. For repairing a recording that cancels itself out";
        swap: bool = false, "Exchanges left and right, first of all";
        centre: bool = false, "Removes a constant shift of the wave, which cannot be heard but wastes loudness";
        hear: Hear = Hear::All, "All, or only the Middle, the Sides, or what was Changed, to check what is there. Set it back to All afterwards";
        ---
        level = 0.0 in -60.0, 24.0, "Volume in dB. -60 is silent";
        pan = 0.0 in -1.0, 1.0, "Left, -1, to right, 1";
        mix = 1.0 in 0.0, 1.0, "How much of the changed sound to use. 0 is only the original";
    }
);
settings!(
    #[derive(Copy)]
    Wide {
        bands: bool = false, "Bass, middle and treble each get a width of their own, on top of 'width'";
        character: Character = Character::Clean, "How width above 1 is worked out. Clean is exact. Warm, Vintage and Aggressive colour what is added at the sides when it is loud";
        ---
        width = 1.0 in 0.0, 2.0, "0 is one point in the centre, 1 leaves it as it is, 2 doubles what differs between left and right. A sound that is the same on both sides needs 'spread' instead";
        middle = 0.0 in -60.0, 12.0, "Volume of what both sides share, in dB. -60 is silent";
        sides = 0.0 in -60.0, 12.0, "Volume of what differs between the sides, in dB. -60 is silent";
        centre_below = 20.0 in 20.0, 500.0 log, "Everything below this many Hz goes to the centre, so that the bass stays firm. 20 is off";
        low = 200.0 in 40.0, 2000.0 log, "Where bass ends, in Hz, with 'bands'";
        high = 3000.0 in 500.0, 16000.0 log, "Where treble begins, in Hz, with 'bands'";
        low_width = 1.0 in 0.0, 2.0, "Width of the bass, with 'bands'";
        middle_width = 1.0 in 0.0, 2.0, "Width between bass and treble, with 'bands'";
        high_width = 1.0 in 0.0, 2.0, "Width of the treble, with 'bands'";
    }
);
settings!(
    #[derive(Copy)]
    Spread {
        on: bool = false, "Makes a wide sound out of a narrow one. On one speaker it sounds exactly as before";
        character: Character = Character::Clean, "Clean: blurs only the timing. Warm: the same, with darker sides. Vintage: two wavering copies, like an ensemble. Aggressive: driven, bright sides";
        ---
        amount = 0.5 in 0.0, 1.0, "How much is added at the sides. At 1 they are as loud as the centre";
        size = 0.012 in 0.002, 0.04 log, "How far apart the sides are in time, in seconds. Short is tight, long is roomy";
        from = 200.0 in 20.0, 5000.0 log, "Leaves alone what is below, in Hz";
    }
);
settings!(
    #[derive(Copy)]
    Cross {
        when: When = When::Mixed, "When the delays and the phase come: First, before the sides are mixed into each other, Mixed, right after that, or Last, after the width";
        ---
        right_into_left = 0.0 in -1.0, 1.0, "How much of the right side is added to the left. Below 0 it is taken away";
        left_into_right = 0.0 in -1.0, 1.0, "How much of the left side is added to the right. Below 0 it is taken away";
        left_level = 0.0 in -60.0, 12.0, "Volume of the left side in dB. -60 is silent";
        right_level = 0.0 in -60.0, 12.0, "Volume of the right side in dB. -60 is silent";
        left_delay = 0.0 in 0.0, 0.5, "Makes the left side later, in seconds. Up to 0.03 it sounds wide, above that like an echo";
        right_delay = 0.0 in 0.0, 0.5, "Makes the right side later, in seconds";
        left_phase = 22000.0 in 10.0, 22000.0 log, "Turns the timing of the left side around this many Hz, for a hollow, wide sound. 22000 is off";
        right_phase = 22000.0 in 10.0, 22000.0 log, "The same for the right side. 22000 is off";
    }
);
settings!(
    #[derive(Copy)]
    Swing {
        on: bool = false, "Moves the sound by itself";
        to: Aim = Aim::Pan, "What moves: Pan, Volume or Width";
        shape: Shape = Shape::Sine, "Sine, Triangle, Rise, Fall, Square, Steps (random steps) or Drift (random, smooth)";
        sync: bool = true, "Time it by 'steps', in step with the song, instead of by 'rate'";
        ---
        amount = 0.5 in 0.0, 1.0, "How far it moves";
        steps = 16.0 in 0.25, 128.0 log, "Length of one movement in steps of the song. 4 is a beat, 16 a bar";
        rate = 0.5 in 0.02, 50.0 log, "Speed in Hz, without 'sync'";
        phase = 0.0 in 0.0, 1.0, "Where in its movement it starts";
        smooth = 0.004 in 0.0, 0.5, "Rounds off its jumps, in seconds";
    }
);
settings!(
    #[derive(Copy)]
    Guard {
        on: bool = false, "Narrows the sound at moments where left and right would cancel each other out on one speaker, such as a phone";
        ---
        least = 0.0 in -0.9, 0.9, "How alike the sides must stay: 1 is the same, 0 is unrelated, below 0 they begin to cancel out";
        release = 0.3 in 0.02, 3.0 log, "How slowly it opens again, in seconds";
    }
);
parts!(
    /// Every number that can be turned, linked and automated.
    StereoSound {
        whole: Whole;
        one {
            cross: Cross, "Mixes, delays and turns the two sides by hand. Comes first";
            wide: Wide, "Width, for all or for bass, middle and treble apart. Always on, changes nothing at first";
            spread: Spread, "Makes a narrow sound wide";
            guard: Guard, "Watches that it still works on one speaker";
            swing: Swing, "Moves place, volume or width in time with the song";
        }
        many {}
    }
);
impl Default for StereoSound {
    fn default() -> Self {
        StereoSound {
            whole: Whole::default(),
            cross: Cross::default(),
            wide: Wide::default(),
            spread: Spread::default(),
            guard: Guard::default(),
            swing: Swing::default(),
        }
    }
}
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stereo {
    pub sound: StereoSound,
    pub motion: Moves,
}
pub fn linkable(name: &str) -> bool {
    StereoSound::default().knob(name).is_some()
}

impl Extra for Stereo {
    fn characters(&mut self) -> Vec<&mut Character> {
        vec![&mut self.sound.wide.character, &mut self.sound.spread.character]
    }
}
large!(Stereo, StereoSound, "Sets wide.character and spread.character together: Clean, Warm, Vintage or Aggressive");
