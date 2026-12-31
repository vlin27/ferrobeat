## Movement
Chopped volume, half speed, tape stops, stutters, chorus, flanger, phaser
FL Studio: Gross Beat (tape, stutter, chop), Fruity Flanger, Fruity Flangus, Fruity Chorus, Fruity Phaser, Effector (touch)

chop: Volume along a drawn pattern. Comes after the stutter. Write chop.name of the setting
chop.again | true/false | false | Begin a new pattern at its start, instead of where the song is in its bar
chop.apart | 0..1 | 0 | The right side plays the pattern this much later, as a part of its length
chop.attack | 0..0.5 | 0.002 | How softly the volume rises, in seconds
chop.hits | true/false | false | Begin the pattern with every loud hit in the sound
chop.link | true/false | false | The time patterns use this slot number too, so both change together
chop.mix | 0..1 | 1 | Strength of the pattern. 0 leaves the volume alone
chop.on | true/false | false | Moves the volume along a drawn pattern: gates, pumping, tremolo
chop.release | 0..1 | 0.006 | How softly the volume falls, in seconds
chop.slot | 1..36 | 1 | Which of the 36 volume patterns plays. Whole numbers. 1 changes nothing unless it was redrawn
chop.start | word | Now | When another volume pattern begins after 'slot' was changed: Now, Quarter, Half, Beat, Two (beats) or Bar
chop.steps | 0.5..128 log | 16 | Length of the pattern in steps of the song. 16 is a bar, and what the ready-made ones are made for
chop.tension | -1..1 | 0 | Bends the pattern: above 0 it stays quiet for longer, below 0 loud
chop.then | word | Repeat | At the end of the pattern: Repeat, Stay, Next or First. All but Repeat need 'again' or 'hits'

chorus: Chorus, after the chop. Write chorus.name of the setting
chorus.amount2 | 0..1 | 0 | How strong the second wobble is, beside the first
chorus.amount3 | 0..1 | 0 | How strong the third wobble is, beside the first
chorus.character | word | Clean | Clean: exact copies. Warm: rounder copies, as from old delay chips. Vintage: unsteady and duller. Aggressive: driven and wide
chorus.delay | 0..0.05 | 0.012 | Shortest gap between the sound and its copies, in seconds
chorus.depth | 0..0.03 | 0.004 | How far the gap wobbles, in seconds. 0 is still
chorus.feedback | 0..0.9 | 0 | How much of the copies goes round again
chorus.mix | 0..1 | 0.5 | From only the original, 0, to only the copies, 1
chorus.on | true/false | false | Thickens with wavering copies
chorus.only | word | All | All, or only the Lows or Highs of the sound, parted at 'split'. Highs keeps a bass firm
chorus.rate1 | 0.01..20 log | 0.6 | Speed of the first wobble in Hz
chorus.rate2 | 0.01..20 log | 1.7 | Speed of the second wobble in Hz
chorus.rate3 | 0.01..20 log | 5 | Speed of the third wobble in Hz
chorus.split | 40..8000 log | 400 | Where the lows end and the highs begin, in Hz
chorus.steps | 0.25..128 log | 16 | Length of the first wobble in steps of the song, with 'sync'
chorus.stereo | 0..360 | 90 | How far the right side's wobble is ahead of the left, in degrees. 180 is the widest
chorus.sync | true/false | false | Time the first wobble by 'steps', in step with the song, instead of by 'rate1'
chorus.voices | 1..8 | 3 | How many copies for each side. Whole numbers
chorus.wave1 | word | Sine | Shape of the first wobble: Sine, Triangle, Rise, Fall, Square, Steps or Drift
chorus.wave2 | word | Sine | Shape of the second wobble
chorus.wave3 | word | Drift | Shape of the third wobble
chorus.width | 0..1 | 0.7 | How far the copies are spread between left and right

flanger: Flanger, after the chorus. Write flanger.name of the setting
flanger.character | word | Clean | Clean: exact. Warm: rounds the ring off. Vintage: unsteady and duller. Aggressive: sharper and driven
flanger.cross | -1..1 | 0 | Volume of the effect with left and right exchanged. Below 0 is upside down
flanger.damp | 500..20000 log | 20000 | Takes the highs out of the effect above this, in Hz. 20000 is off
flanger.delay | 0..0.02 | 0.001 | Shortest gap, in seconds
flanger.depth | 0..0.02 | 0.004 | How far it sweeps, in seconds. 0 is still
flanger.dry | -1..1 | 1 | Volume of the original. Below 0 is upside down
flanger.feedback | -0.97..0.97 | 0.4 | How much goes round again, for a sharper ring. Below 0 is upside down and hollow
flanger.layers | 1..8 | 1 | How many flangers at once. Whole numbers
flanger.on | true/false | false | A copy that runs very close behind, which sweeps through the sound like a jet
flanger.rate | 0..20 | 0.2 | Speed of the sweep in Hz
flanger.shape | 0..1 | 0 | From a round sweep, 0, to an even one, 1
flanger.spread | 0..1 | 0.5 | How different the layers are in speed and gap
flanger.steps | 0.25..128 log | 32 | Length of the sweep in steps of the song, with 'sync'
flanger.stereo | 0..360 | 60 | How far the right side's sweep is ahead of the left, in degrees
flanger.sync | true/false | false | Time the sweep by 'steps', in step with the song, instead of by 'rate'
flanger.wet | -1..1 | 0.7 | Volume of the effect. Below 0 is upside down
input | -36..24 | 0 | Volume going in, in dB
level | -36..24 | 0 | Volume coming out, in dB
mix | 0..1 | 1 | How much of the changed sound to use. 0 is only the original

phaser: Phaser, after the flanger. Write phaser.name of the setting
phaser.character | word | Clean | Clean: exact. Warm: rounds the ring off. Vintage: uneven stages and an uneven sweep, like a pedal with a lamp. Aggressive: driven, with a sharper ring
phaser.feedback | -0.97..0.97 | 0.4 | How much goes round again, for a sharper ring
phaser.high | 20..18000 log | 2200 | Highest point of the sweep, in Hz
phaser.level | -24..24 | 0 | Volume of the phaser's result in dB
phaser.low | 20..10000 log | 250 | Lowest point of the sweep, in Hz
phaser.mix | 0..1 | 0.5 | From only the original, 0, to only the effect, 1. The notches are deepest in the middle
phaser.on | true/false | false | Notches that wander through the sound, a slow swirl
phaser.rate | 0..10 | 0.3 | Speed of the sweep in Hz
phaser.shape | word | Sine | Shape of the sweep: Sine, Triangle, Rise, Fall, Square, Steps or Drift
phaser.spread | 0..1 | 0 | How far apart the stages lie, which moves the notches apart
phaser.stages | 1..24 | 6 | How many stages, two for each notch. Whole numbers. 4 is thin, 12 is rich
phaser.steps | 0.25..128 log | 32 | Length of the sweep in steps of the song, with 'sync'
phaser.stereo | 0..360 | 60 | How far the right side's sweep is ahead of the left, in degrees
phaser.sync | true/false | false | Time the sweep by 'steps', in step with the song, instead of by 'rate'

shift: Frequency shifter, after the phaser. Write shift.name of the setting
shift.amount | 0.01..5000 log | 5 | By how many Hz. Below 5 it swirls, above 50 it clangs
shift.character | word | Clean | Clean: exact. Warm: rounded. Vintage: the pitch drifts a little. Aggressive: driven
shift.delay | 0.001..1 log | 0.02 | How late what goes round comes again, in seconds
shift.feedback | 0..0.95 | 0 | How much goes round again, shifted once more each time. Long spirals
shift.kind | word | Up | Up, Down, Apart (left up, right down) or Ring (up and down at once, classic ring modulation)
shift.low_cut | 20..2000 log | 20 | Leaves alone what is below, in Hz. 20 shifts everything
shift.mix | 0..1 | 1 | From only the original, 0, to only the shifted sound, 1
shift.on | true/false | false | Moves every frequency by the same number of Hz, which takes a sound out of tune with itself: metal, bells, slow barber poles

stutter: Repeats slices. Comes after the tape. Write stutter.name of the setting
stutter.chance | 0..1 | 1 | How likely each round is to happen
stutter.climb | -12..12 | 0 | How much higher each repeat is than the one before, in semitones
stutter.every | 0.5..64 log | 16 | A new round begins every so many steps
stutter.fade | -24..0 | 0 | How much quieter each repeat is than the one before, in dB
stutter.hits | true/false | false | Begin with every loud hit in the sound, instead of every 'every' steps
stutter.length | 0.05..1 | 1 | How much of each repeat is heard. Below 1 leaves gaps
stutter.mix | 0..1 | 1 | How much of the repeats to use in place of the sound
stutter.on | true/false | false | Repeats short slices of the sound, in rhythm or when something hits
stutter.pitch | -24..24 | 0 | Pitch of the repeats in semitones
stutter.repeats | 1..64 | 8 | How often the slice comes at most. Whole numbers. The round ends it too
stutter.reverse | true/false | false | The repeats run backwards
stutter.steps | 0.0313..16 log | 1 | Length of a slice in steps of the song. 1 is a sixteenth note. Below 0.25 it hums
stutter.wait | 0..64 | 8 | The sound passes for this many steps of each round before the slice is taken. Not used with 'hits'

tape: Time: replays the last bars along a drawn pattern. It comes first. Write tape.name of the setting
tape.again | true/false | false | Begin a new pattern at its start, instead of where the song is in its bar
tape.back | 0..64 | 0 | How far back it plays on top of that, in steps. Turn or automate it to scratch by hand
tape.hold | true/false | false | While on, repeats the latest 'hold_steps' of the sound over and over, and the pattern waits
tape.hold_steps | 0.25..32 log | 16 | Length of what 'hold' repeats, in steps
tape.mix | 0..1 | 1 | How much of the replayed sound to use
tape.on | true/false | false | Replays the last bars along a drawn time pattern: half speed, stops, rewinds, repeats, scratches
tape.reach | 1..64 log | 32 | How far back the bottom of the drawing is, in steps. 32 is two bars, and what the ready-made ones are made for. The sound is remembered for 16 seconds
tape.slot | 1..36 | 1 | Which of the 36 time patterns plays. Whole numbers. 1 changes nothing unless it was redrawn
tape.smooth | 0..0.1 | 0.003 | Blends over jumps in time, in seconds. Short is punchy, long is soft. 0 clicks
tape.start | word | Now | When another time pattern begins after 'slot' was changed: Now, Quarter, Half, Beat, Two (beats) or Bar
tape.steps | 1..128 log | 16 | Length of the pattern in steps of the song. 16 is a bar, and what the ready-made ones are made for
tape.then | word | Repeat | At the end of the pattern: Repeat, Stay (hold its last point), Next (play the next slot) or First (back to slot 1). All but Repeat need 'again'

Ready-made volume patterns for chop.slot, 1 to 36: 1 Always open; 2 Eighths; 3 Quarters; 4 Off the beat; 5 Thirty-seconds; 6 Long and short; 7 Pump; 8 Deep pump; 9 Half-time pump; 10 Plucks; 11 Quick plucks; 12 Backwards plucks; 13 Threes; 14 Threes, held; 15 Heartbeat; 16 Morse; 17 Staircase down; 18 Staircase up; 19 One long breath; 20 Two breaths; 21 Fade away; 22 Rise; 23 Rise and cut; 24 Only the first half; 25 Only the second half; 26 Last beat out; 27 Answer; 28 Faster and faster; 29 Limping; 30 Broken fan; 31 Ghosts; 32 Soft swing; 33 Triplets; 34 Five in four; 35 Shiver; 36 Drop out

Ready-made time patterns for tape.slot, 1 to 36: 1 As it is; 2 Half pace; 3 Half pace, twice; 4 Heavy beats; 5 Slow giant; 6 Last beat rolls; 7 Second half in eighths; 8 Snare drill; 9 First beat only; 10 Half a bar again; 11 All the way back; 12 Turn around; 13 Backwards beats; 14 Power cut; 15 Long power cut; 16 Switched on; 17 Dive and catch; 18 Two flicks; 19 Hand on the record; 20 In a hurry; 21 In a hurry, twice; 22 Flams; 23 Gallop; 24 Cards shuffled; 25 Cards shuffled again; 26 Rolling threes; 27 Closer and closer; 28 Further and further; 29 A bar behind; 30 Buzz; 31 Roll downstairs; 32 Roll upstairs; 33 Stand still; 34 Down and back; 35 The needle skips; 36 Loose wire

touch: The pad with twelve effects, which comes last. Write touch.name of the setting
touch.kind | word | Filter | What the pad does: Distort, LoFi, Flanger, Phaser, Filter, Echo, Room, Stereo, Trance, Grain, Vowel or Ring
touch.mix | 0..1 | 1 | How much of the effect
touch.on | true/false | false | Switches the pad's effect on. For playing it by hand or by automation
touch.smooth | 0..1 | 0.02 | How slowly it follows the pad, in seconds
touch.steps | 0.125..128 log | 4 | Speed of what moves by itself, in steps of the song: the sweep, the repeats, the chops, the largest grain
touch.x | 0..1 | 0.5 | Left to right. Distort: amount. LoFi: roughness. Flanger, Phaser: depth. Filter: below 0.5 takes highs away, above lows. Echo: repeats. Room: length. Stereo: left or right. Trance: how softly each chop ends. Grain: size. Vowel: a, e, i, o, u. Ring: pitch, 20 to 5000 Hz
touch.y | 0..1 | 0.5 | Bottom to top. Distort: tone. LoFi: takes highs off. Flanger, Phaser: feedback. Filter: resonance. Echo: tone. Room: amount. Stereo: low or high on headphones. Trance: how deep. Grain: pitch, an octave down to an octave up. Vowel: size of the throat. Ring: amount
