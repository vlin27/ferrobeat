## Bass
A clean low layer under a body that can be rough. Plays one note at a time. Its own name for the first oscillator is "body". Notes can carry `sweep` and `bend` (part 1).
FL Studio: Transistor Bass (body Acid), BooBass (body Guitar), 3x Osc with a Reese or 808, Harmor and Sytrus for growls and wobbles.

accent | 0..1 | 0 | How much louder and brighter accented notes are: marked steps, and notes harder than 0.9
accent_decay | 0.01..1 log | 0.12 | How fast the filter closes on accented notes, in seconds
attack | 0.001..4 | 0.002 | Fade-in, in seconds
bass | -18..18 | 0 | Raises or lowers the body below 150 Hz, in dB
blend | 0..1 | 0 | Wave of the body: 0 is a saw, 1 a square
body | word | Tones | What the body is made of: Tones (two tones), Acid (one tone), Fm (metallic) or Guitar (a played bass guitar)
body_character | word | Clean | How the body is worked out: Clean, Warm, Vintage or Aggressive. Set all three characters alike to change the whole sound
body_level | -60..6 | 0 | Volume of the body in dB. -60 is off
copies | 1..8 | 1 | Copies of the tones, for a wide, thick sound. Whole numbers
cutoff | 30..18000 log | 900 | Filter frequency in Hz
decay | 0.005..8 log | 0.5 | Time to fall to the sustain level, in seconds
detune | 0..100 | 0 | How far the two tones are out of tune, in cents. 15 to 40 is a Reese bass
dip | 0..1 | 0 | How far the bass gets out of the way when the kick hits
dip_release | 0.02..1 log | 0.18 | How long it takes to come back, in seconds
drive | 0..48 | 0 | Distortion after the filter, in dB
drive_before | 0..48 | 0 | Distortion before the filter, in dB
drive_character | word | Clean | How the distortion is worked out: Clean, Warm, Vintage or Aggressive
filter | word | Steep | Gentle, Steep or Acid low-pass, Band, High or Notch
filter_character | word | Clean | How the filter is worked out: Clean, Warm, Vintage or Aggressive
fm_amount | 0..12 | 3 | Body Fm: how strongly it bends the sound. More is brighter
fm_decay | 0.01..8 log | 0.4 | Body Fm: how fast that fades, in seconds
fm_feedback | 0..1 | 0 | Body Fm: the hidden tone bends itself, towards roughness
fm_ratio | 0.25..16 log | 1 | Body Fm: pitch of the hidden tone as a multiple of the note
fm_sustain | 0..1 | 0.4 | Body Fm: what is left of it while the note is held
fx_sub | true/false | false | Send the low layer through the effects too
glide | 0..2 | 0.06 | Time to slide from one note to the next, in seconds
glide_always | true/false | false | Slide between all notes, instead of only between those that overlap
guitar | word | bass | Which bass guitar, for body Guitar: bass, pick_bass or upright_bass
guitar_mute | 0..1 | 0 | Body Guitar: a hand on the strings
guitar_pick | 0..4 | 1 | Body Guitar: noise of the finger or pick
guitar_tone | 0..1 | 0.5 | Body Guitar: from dull to bright
key_follow | -1..1 | 0 | How much the filter follows the note. 1 is exactly
length | 0.05..1 | 1 | How much of its written length each note sounds
level | -36..12 | 0 | Volume of the whole, in dB
low_cut | 20..500 log | 20 | Takes everything below this frequency in Hz out of the body. 20 is off
middle | -18..18 | 0 | Raises or lowers the body around 700 Hz, in dB
mix | 0..1 | 0.5 | Balance of the two tones: 0 only the first, 1 only the second
noise | -60..0 | -60 | White noise in dB. -60 is off
old_square | true/false | false | The square of an old acid machine, rounder on one side, instead of an even one
open | 0..6 | 0 | How far the filter opens at the start of a note, in octaves
open_decay | 0.01..4 log | 0.25 | How fast it closes again, in seconds
pulse | 0.05..0.95 | 0.5 | Width of the square wave. 0.5 is even, further out is thinner
release | 0.005..6 log | 0.06 | Fade-out after the note, in seconds
resonance | 0..1 | 0.1 | Emphasis at the filter frequency
restart | true/false | false | Start every note afresh, even when it overlaps the last one. Off, overlapping notes flow into each other
semi_b | -24..24 | 0 | Pitch of the second tone against the first, in semitones
split | 40..300 log | 100 | Below this frequency in Hz only the low layer sounds
spread | 0..100 | 15 | How far the copies are out of tune, in cents
sub | true/false | true | The low layer: a plain, clean tone in the middle that skips the filter, the distortion and the effects
sub_level | -60..6 | 0 | Volume of the low layer in dB. -60 is off
sub_octave | -2..0 | 0 | How many octaves the low layer is below the note. Whole numbers
sub_wave | word | Sine | Sine or Triangle
sustain | 0..1 | 1 | Level while the note is held
sweep_filter | 0..6 | 2 | How far a note's own sweep moves the filter, in octaves above the cutoff. Notes and steps say with 'sweep' which way and how fast
sweep_low | true/false | true | The low layer follows the pitch of sweeps and bends too. Off, it stays firmly on its note while the body moves
sweep_pitch | 0..24 | 0 | How far a note's own sweep moves the pitch, in semitones above the note
sweep_round | 0..2 | 0 | Makes each sweep open and close, like a wah. A sweep up then falls back at its end, and a sweep down opens first, over this share of the sweep's own time. 0 is one way only
treble | -18..18 | 0 | Raises or lowers the body above 3000 Hz, in dB
tune | -12..12 | 0 | Pitch of everything, in semitones
vel_open | 0..4 | 0 | How much softer notes close the filter, in octaves
warmth | 0..1 | 0 | Adds overtones to the low layer, so that small speakers show it
width | 0..1 | 0.5 | How far the copies spread left and right
wobble | 0..6 | 0 | How far wobble 1 moves the filter up and down, in octaves. Its speed is lfo1.steps
fx | list | - | effects on the body, a list like that of a mixer insert: [{"id":1,"on":true,"effect":{"Chorus":{"chorus_mix":0.3}}}]. Not Limiter or Duck
dip_from | channel number | first kick | The channel whose hits push the bass down by dip
line | object | - | Its own step pattern or arpeggiator. Leave it out and write notes instead. If used: mode (Notes (your notes), Pattern (a held note plays the step pattern, moved to its pitch) or Arp (the held notes one after another, in the rhythm of the pattern)); octaves (Arp: over how many octaves it runs. Whole numbers); order (Arp: Up, Down, UpDown, DownUp, Twice (up and down, with the ends twice), Played or Random); own_tempo (Tempo of its own in BPM. Below 40 it follows the song); pick (Pattern: the key chooses the pattern instead of its pitch. C3 is pattern 1, the next key pattern 2); slot (Which of the 16 patterns plays. Whole numbers); speed (Length of a step: S32, T16, S16, T8, S8, D8, S4, S2 or S1. T is a triplet, D dotted, S1 a bar); swing (Holds back every second step)
patterns | list | - | For line.mode Pattern: [{"steps":[{"pitch":0},{"pitch":12,"slide":true},{"rest":true}]}]. Each step can have pitch (semitones), length 0.05..1, rest, slide, accent, sweep, bend, loud

### Movement inside Bass and Drums
`"motion"` holds envelopes, wobbles, macro knobs and links. **In Bass and Drums, `env` and `lfo` are lists of exactly 6, and `macros` and `names` lists of exactly 8**: write `{}` for the ones you do not use. Leave `motion` out if you use none.
`"motion":{"lfo":[{"shape":"Sine","steps":8},{},{},{},{},{}],"links":[{"from":"Lfo1","to":"cutoff","amount":0.3}]}`
In SuperSynth, StringsKeys and SuperSampler the same things are plain names instead: `"lfo1.steps":8`, `"env2.attack":0.5`, `"macro1":0.3`, `"links":[...]`.
A link: `from` a source, `to` a knob with a range of this instrument, `amount` -1 to 1 as a part of the knob's whole way, and if wanted `by`, a second source that scales it. At most 32.
Sources: Always, Volume, Filter, Env1 to Env6, Lfo1 to Lfo6, Macro1 to Macro8, PadX, PadY, Velocity, Key, Accent, Random, Sweep.

A wobble (LFO), here as lfo1:

lfo1.free | true/false | false | Keep running, instead of starting over with every note
lfo1.phase | 0..1 | 0 | Where in its movement it starts
lfo1.rate | 0.02..50 log | 4 | Speed in Hz
lfo1.rise | 0..8 | 0 | Seconds until it is at full strength
lfo1.shape | word | Sine | Sine, Triangle, Rise, Fall, Square, Steps (random steps) or Drift (random, smooth)
lfo1.steps | 0.25..128 log | 4 | Length in steps of the song. 4 is a beat, 16 a bar
lfo1.sync | true/false | true | Time it by 'steps', in step with the song, instead of by 'rate'
lfo1.up | true/false | false | Only push upwards, instead of up and down

An envelope, here as env1:

env1.again | true/false | false | Start over for as long as the note is held
env1.attack | 0.001..8 log | 0.01 | Time to rise to the top, in seconds
env1.decay | 0.005..8 log | 0.3 | Time to fall to its sustain level, in seconds
env1.delay | 0..4 | 0 | Wait before it begins, in seconds
env1.hold | 0..4 | 0 | Time at the top, in seconds
env1.release | 0.005..8 log | 0.2 | Time to fall to nothing after the note, in seconds
env1.sustain | 0..1 | 0 | What is left of it while the note is held
