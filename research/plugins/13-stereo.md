## Stereo
Place, width and level
FL Studio: Fruity Stereo Shaper, Fruity Stereo Enhancer, Fruity PanOMatic, Fruity Balance

centre | true/false | false | Removes a constant shift of the wave, which cannot be heard but wastes loudness

cross: Mixes, delays and turns the two sides by hand. Comes first. Write cross.name of the setting
cross.left_delay | 0..0.5 | 0 | Makes the left side later, in seconds. Up to 0.03 it sounds wide, above that like an echo
cross.left_into_right | -1..1 | 0 | How much of the left side is added to the right. Below 0 it is taken away
cross.left_level | -60..12 | 0 | Volume of the left side in dB. -60 is silent
cross.left_phase | 10..22000 log | 22000 | Turns the timing of the left side around this many Hz, for a hollow, wide sound. 22000 is off
cross.right_delay | 0..0.5 | 0 | Makes the right side later, in seconds
cross.right_into_left | -1..1 | 0 | How much of the right side is added to the left. Below 0 it is taken away
cross.right_level | -60..12 | 0 | Volume of the right side in dB. -60 is silent
cross.right_phase | 10..22000 log | 22000 | The same for the right side. 22000 is off
cross.when | word | Mixed | When the delays and the phase come: First, before the sides are mixed into each other, Mixed, right after that, or Last, after the width
flip | word | None | Turns the wave of None, Left, Right or Both upside down. For repairing a recording that cancels itself out

guard: Watches that it still works on one speaker. Write guard.name of the setting
guard.least | -0.9..0.9 | 0 | How alike the sides must stay: 1 is the same, 0 is unrelated, below 0 they begin to cancel out
guard.on | true/false | false | Narrows the sound at moments where left and right would cancel each other out on one speaker, such as a phone
guard.release | 0.02..3 log | 0.3 | How slowly it opens again, in seconds
hear | word | All | All, or only the Middle, the Sides, or what was Changed, to check what is there. Set it back to All afterwards
law | word | Balance | What 'pan' does: Balance makes the other side quieter, Turn moves its sound over, so that nothing gets lost
level | -60..24 | 0 | Volume in dB. -60 is silent
mix | 0..1 | 1 | How much of the changed sound to use. 0 is only the original
mute | word | None | Silences None, Left, Right or Both
pan | -1..1 | 0 | Left, -1, to right, 1

spread: Makes a narrow sound wide. Write spread.name of the setting
spread.amount | 0..1 | 0.5 | How much is added at the sides. At 1 they are as loud as the centre
spread.character | word | Clean | Clean: blurs only the timing. Warm: the same, with darker sides. Vintage: two wavering copies, like an ensemble. Aggressive: driven, bright sides
spread.from | 20..5000 log | 200 | Leaves alone what is below, in Hz
spread.on | true/false | false | Makes a wide sound out of a narrow one. On one speaker it sounds exactly as before
spread.size | 0.002..0.04 log | 0.012 | How far apart the sides are in time, in seconds. Short is tight, long is roomy
swap | true/false | false | Exchanges left and right, first of all

swing: Moves place, volume or width in time with the song. Write swing.name of the setting
swing.amount | 0..1 | 0.5 | How far it moves
swing.on | true/false | false | Moves the sound by itself
swing.phase | 0..1 | 0 | Where in its movement it starts
swing.rate | 0.02..50 log | 0.5 | Speed in Hz, without 'sync'
swing.shape | word | Sine | Sine, Triangle, Rise, Fall, Square, Steps (random steps) or Drift (random, smooth)
swing.smooth | 0..0.5 | 0.004 | Rounds off its jumps, in seconds
swing.steps | 0.25..128 log | 16 | Length of one movement in steps of the song. 4 is a beat, 16 a bar
swing.sync | true/false | true | Time it by 'steps', in step with the song, instead of by 'rate'
swing.to | word | Pan | What moves: Pan, Volume or Width

wide: Width, for all or for bass, middle and treble apart. Always on, changes nothing at first. Write wide.name of the setting
wide.bands | true/false | false | Bass, middle and treble each get a width of their own, on top of 'width'
wide.centre_below | 20..500 log | 20 | Everything below this many Hz goes to the centre, so that the bass stays firm. 20 is off
wide.character | word | Clean | How width above 1 is worked out. Clean is exact. Warm, Vintage and Aggressive colour what is added at the sides when it is loud
wide.high | 500..16000 log | 3000 | Where treble begins, in Hz, with 'bands'
wide.high_width | 0..2 | 1 | Width of the treble, with 'bands'
wide.low | 40..2000 log | 200 | Where bass ends, in Hz, with 'bands'
wide.low_width | 0..2 | 1 | Width of the bass, with 'bands'
wide.middle | -60..12 | 0 | Volume of what both sides share, in dB. -60 is silent
wide.middle_width | 0..2 | 1 | Width between bass and treble, with 'bands'
wide.sides | -60..12 | 0 | Volume of what differs between the sides, in dB. -60 is silent
wide.width | 0..2 | 1 | 0 is one point in the centre, 1 leaves it as it is, 2 doubles what differs between left and right. A sound that is the same on both sides needs 'spread' instead
