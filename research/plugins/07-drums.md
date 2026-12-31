## Drums
A whole kit in one channel. `"instrument":{"Drums":{"pads":[{"name":"Kick","key":36,"part":"Kick","tone_level":0,"pitch_start":200,"pitch_end":50,"tone_decay":0.3}]}}`. Each pad needs its own `key`; notes on that key play it. **A pad without `tone_level` has a sounding tone**, so give `"tone_level":-60` to pads made only of noise, metal, skin or a real drum. Several Drum channels are easier to mix; use this for detailed drum design. At most 32 pads.
Closed and open hats: give both `"cuts":1,"cut_by":1`, so that each stops the other.
FL Studio: FPC, Drumaxx, Fruity DrumSynth Live, BassDrum

Settings of one pad:
part | word | Other | Which fader of the kit moves this pad: Kick, Snare, Hat, Cymbal, Tom or Other. A Bass set to dip gets out of the way of the pads marked Kick
tone_wave | word | Sine | Wave of the two generated tones: Sine, Triangle, Square or Saw
noise_same | true/false | false | The same noise on every hit, instead of new noise each time
real | word | rock_kick | Which measured real drum plays in the real layer, such as rock_snare
filter | word | Gentle | Filter over the whole pad: Gentle, Steep or Acid low-pass, Band, High or Notch
sound_character | word | Clean | How the tones and the noise are worked out: Clean, Warm, Vintage or Aggressive. 'character' sets all three together
filter_character | word | Clean | How the filter is worked out: Clean, Warm, Vintage or Aggressive
drive_character | word | Clean | How the distortion is worked out: Clean, Warm, Vintage or Aggressive
samples | word | Together | Which samples sound when several fit the hit: Together, InTurn, Random or Shuffle (random, never the same twice in a row)
overlap | true/false | false | Let earlier hits of this pad ring on under new ones, instead of cutting them
gate | true/false | false | Stop when the note ends, instead of ringing for as long as the drum does
tone_level | -60..12 | 0 | Tone: volume in dB. -60 is off
pitch_start | 10..12000 log | 200 | Tone: pitch at the hit, in Hz. It falls (or rises) from here to pitch_end
pitch_end | 10..12000 log | 50 | Tone: pitch it settles on, in Hz. 45 to 60 for most kicks
pitch_time | 0.001..2 log | 0.08 | Tone: how long the slide between the two takes, in seconds. Short is a click, long a boom or a zap
pitch_curve | 0..1 | 0 | Tone: shape of that slide. 0 is fast at first and then slow, 1 is even
tone_attack | 0..0.5 | 0 | Tone: fade-in, in seconds
tone_hold | 0..1 | 0 | Tone: time at full volume before it falls, in seconds
tone_decay | 0.005..8 log | 0.4 | Tone: time to fall to nothing, in seconds
tone_curve | 0..1 | 0 | Tone: shape of that fall. 0 is fast at first and then slow, 1 is even
tone_phase | 0..1 | 0 | Tone: where in its wave it starts. 0.25 starts at the top, which adds a click
harmonics | -1..1 | 0 | Tone: adds overtones, so that it is heard on small speakers. Below 0 even ones, which are warm; above 0 odd ones, which are hollow
tone_delay | 0..0.2 | 0 | Tone: starts this many seconds after the hit
second_level | -60..12 | -60 | Second tone: volume in dB. -60 is off
second_ratio | 0.1..16 log | 1.6 | Second tone: pitch as a multiple of the first tone's pitch_end. 1.6 is a snare or tom skin
second_slide | 0..4 | 1 | Second tone: how far it slides, against the first tone. 0 is not at all, 1 as far
second_time | 0.1..10 log | 1 | Second tone: how long that slide takes, against the first tone
second_attack | 0..0.5 | 0 | Second tone: fade-in, in seconds
second_decay | 0.005..8 log | 0.15 | Second tone: time to fall to nothing, in seconds
second_phase | 0..1 | 0 | Second tone: where in its wave it starts. 0.5 is upside down
ring_mod | 0..1 | 0 | Multiplies the first tone with the second, for bells and metal. The second needs no volume of its own for it
click_level | -60..12 | -60 | Click at the hit: volume in dB. -60 is off
click_noise | 0..1 | 0.5 | Click: from one clean tick to a tiny burst of noise
click_freq | 100..16000 log | 3000 | Click: its pitch in Hz
click_decay | 0.0005..0.05 log | 0.004 | Click: time to fall to nothing, in seconds
click_low_cut | 20..10000 log | 20 | Click: takes away everything below this many Hz. 20 is off
noise_level | -60..12 | -60 | Noise: volume in dB. -60 is off
metal | 0..1 | 0 | Noise: from plain noise to six clashing square waves, the metal of old drum machine cymbals
metal_pitch | 0.25..8 log | 1.6 | Noise: pitch of that metal. 1 is the lowest wave at 205 Hz
noise_low_cut | 20..18000 log | 1000 | Noise: takes away everything below this many Hz. 7000 and up for a thin, soft hi-hat
noise_low_ring | 0..1 | 0 | Noise: emphasis at that frequency
noise_high_cut | 100..20000 log | 20000 | Noise: takes away everything above this many Hz. 20000 is off
noise_attack | 0..0.5 | 0 | Noise: fade-in, in seconds. 0.003 takes the edge off a hi-hat
noise_hold | 0..1 | 0 | Noise: time at full volume before it falls, in seconds
noise_decay | 0.003..8 log | 0.15 | Noise: time to fall to nothing, in seconds. 0.05 is a closed hi-hat, 0.5 an open one
noise_curve | 0..1 | 0 | Noise: shape of that fall. 0 is fast at first and then slow, 1 is even
noise_sweep | -6..6 | 0 | Noise: octaves above its two cuts at which both start, sliding down to them. Below 0 they slide up
noise_sweep_time | 0.005..4 log | 0.1 | Noise: how long that slide takes, in seconds
noise_delay | 0..0.2 | 0 | Noise: starts this many seconds after the hit
claps | 1..8 | 1 | Noise: how many hands clap. 1 is a single burst, 3 or 4 a clap. Whole numbers
clap_gap | 0.002..0.05 log | 0.01 | Noise: seconds between those hands
skin_level | -60..12 | -60 | Modelled drum skin: volume in dB. -60 is off
skin_pitch | 20..2000 log | 110 | Skin: its lowest pitch in Hz. Large drums are low
skin_decay | 0.01..10 log | 0.5 | Skin: how long its lowest pitch takes to fall to nothing, in seconds
tension | 0..24 | 1 | Skin: semitones that a hard hit pulls it up, before it settles
material | 0..1 | 0.4 | Skin: from heavy and dull to light and bright. At 1 it rings like metal
skin_shape | 0..1 | 0 | Skin: from a round drum to a square plate
hit_spot | 0..1 | 0.3 | Skin: where it is hit, from the middle to the rim. The rim is thinner and rings more
mallet | 0..1 | 0.5 | Skin: what hits it, from a soft beater to a hard stick
real_level | -60..24 | -60 | Measured real drum: volume in dB. -60 is off
real_tune | -24..24 | 0 | Real drum: pitch in semitones
real_ring | 0.05..6 log | 1 | Real drum: how long it rings. 1 is the real one, 2 twice as long
real_tone | 0..1 | 0.5 | Real drum: from dull to bright. 0.5 is the real one
real_damp | 0..1 | 0 | Real drum: takes the ring out of the high overtones first, like a hand or tape on the skin
real_knock | 0..4 | 1 | Real drum: noise of the stick or beater. 1 is the real one
samples_level | -60..12 | 0 | All samples of the pad: volume in dB. -60 is off
samples_tune | -24..24 | 0 | All samples of the pad: pitch in semitones, which also changes their speed
samples_delay | 0..0.2 | 0 | All samples of the pad: start this many seconds after the hit
tune | -24..24 | 0 | Pitch of the whole pad, in semitones
delay | 0..0.2 | 0 | The whole pad is late by this many seconds. 0.01 on a snare sounds lazy
repeats | 1..16 | 1 | How many times one hit strikes. 2 is a flam (two hits close together), more a roll. Whole numbers
repeat_rate | 2..100 log | 20 | How many of those strikes fit in a second
repeat_fade | 0..1 | 0.3 | How much softer each strike is than the one before
cutoff | 30..20000 log | 20000 | Filter frequency in Hz. At 20000 the low-passes are off
resonance | 0..1 | 0 | Emphasis at the filter frequency
open | -8..8 | 0 | Octaves above its frequency at which the filter starts, closing to it. Below 0 it opens
open_decay | 0.002..4 log | 0.1 | How long that takes, in seconds
vel_open | 0..6 | 0 | How much softer hits close the filter, in octaves
low_cut | 20..5000 log | 20 | Takes away everything below this many Hz. 20 is off
low_cut_ring | 0..1 | 0 | Emphasis at that frequency
bass | -18..18 | 0 | Raises or lowers everything below 120 Hz, in dB
middle | -18..18 | 0 | Raises or lowers the range around middle_freq, in dB
middle_freq | 80..12000 log | 500 | The middle of that range, in Hz
middle_width | 0.1..4 log | 1.4 | How wide that range is, in octaves
treble | -18..18 | 0 | Raises or lowers everything above 6000 Hz, in dB
boost | 0..18 | 0 | Lifts the lowest part of the drum after the distortion, in dB. It follows the first tone down as it falls
drive | 0..48 | 0 | Distortion, in dB
bits | 2..16 | 16 | Low quality on purpose: how finely loudness is stored. 16 is off, 12 an old sampler, 4 very rough
sample_rate | 1000..48000 log | 48000 | Low quality on purpose: how often a second the sound is measured. 48000 is off
attack | 0..2 | 0 | Fade-in of the whole pad, in seconds
length | 0.005..10 log | 10 | The whole pad fades after this many seconds. 10 is off
release | 0.002..4 log | 0.05 | How long that fade takes, and the one after the note when gate is on
velocity | 0..1 | 1 | How much softer hits are quieter. 0 is always equally loud
human | 0..1 | 0.1 | How much each hit differs a little from the last in loudness and pitch
width | 0..1 | 0 | How far the noise and the real drum spread left and right
morph | 0..1 | 0 | Turns every number of this pad towards those of the pad morph_to names. 1 is that pad
level | -60..12 | 0 | Volume of the pad, in dB
pan | -1..1 | 0 | Left to right
send | -60..6 | -60 | How much also goes to the mixer insert send_to names, in dB. -60 is off
name | text | - | Its name
key | 0..127 | 36 | The key that plays it. Give every pad another
cuts, cut_by | number | 0 | Hitting a pad stops every pad whose cut_by is the same number as its cuts
output | insert number | - | Sends the pad to a mixer insert of its own

Settings of the whole kit, inside `"sound":{}` next to `pads`:
limit | true/false | false | Holds back peaks above -1 dB, so that the kit never clips. It has no delay
kicks | -60..12 | 0 | Fader over all pads marked Kick, in dB
snares | -60..12 | 0 | Fader over all pads marked Snare, in dB
hats | -60..12 | 0 | Fader over all pads marked Hat, in dB
cymbals | -60..12 | 0 | Fader over all pads marked Cymbal, in dB
toms | -60..12 | 0 | Fader over all pads marked Tom, in dB
others | -60..12 | 0 | Fader over all other pads, in dB
tune | -12..12 | 0 | Pitch of the whole kit, in semitones
decay | 0.1..4 log | 1 | How long everything rings: 0.5 is half as long, 2 twice as long
tone | -12..12 | 0 | Tilts the whole kit from dark to bright: dB that the treble rises while the bass falls as much
drive | 0..24 | 0 | Distortion added to every pad, in dB
human | 0..1 | 0 | Added to how much every hit differs from the last
limit_gain | 0..24 | 0 | Pushes the kit into the limiter, in dB, for a dense and loud sound
limit_release | 0.01..1 log | 0.08 | How long the limiter takes to let go, in seconds
level | -36..12 | 0 | Volume of the kit, in dB
fx | list | - | effects on the whole kit, a list like that of a mixer insert: [{"id":1,"on":true,"effect":{"Chorus":{"chorus_mix":0.3}}}]. Not Limiter or Duck. Next to `pads`
