## SuperSynth
Six tones, two filters, a gate and an arpeggiator. All names are plain, with a dot: `"instrument":{"SuperSynth":{"osc1.wave":"Saw","osc1.copies":7,"osc1.spread":20,"filter1.cutoff":5000}}`. Only osc1 is on at first: write `"osc2.on":true` to use the next.

Curves (automation): every setting below that shows a range such as `0..1` accepts one, with `{"channel":{"channel":3,"setting":"filter1.cutoff"}}`. That covers the plain names, osc1 to osc6, over1 and over2, filter1 and filter2, gate, line, lfo1 to lfo6, env1 to env6, macro1 to macro8, pad.x, pad.y, all of these with stack2 to stack4 in front, and effects inside it as `fx`, the slot, a dot and the setting. Settings marked word, list or true/false do not (osc1.wave, filter1.on, gate.steps, chord, links). Most are heard inside a held note. length, release, strum, voices and the key and loudness limits of a stacked synth are not. A setting whose part is off or unused moves without a sound. For a held note that changes: filter1.cutoff or over1.tilt for brightness, over1.sides for width; over1.place does little while the filter or the tilt hides the upper overtones.
FL Studio: Sytrus, Harmor, Harmless, Sawer, Morphine, Toxic Biohazard, (FLEX), (Kepler); also Sylenth1, Nexus, Z3TA+. Unison = osc1.copies and osc1.spread; FM matrix = osc1.fm2; filter = filter1.*; arpeggiator = line.*; trance gate = gate.*

accent | 0..1 | 0.3 | How much louder and brighter accented steps are
alternate | 0..1 | 0 | Puts the notes left and right by turns
attack | 0.001..12 | 0.003 | Fade-in, in seconds
bend_all | 0..4 | 1 | Multiplies all FM amounts at once
brightness | -4..4 | 0 | Moves the cutoff of both filters, in octaves
chord | word | - | What every key plays, in semitones from it: [0, 4, 7] is a major chord. [] is the key alone. At most 8
decay | 0.005..12 log | 0.5 | Time to fall to the sustain level, in seconds
detune | 0..4 | 1 | Multiplies the 'spread' and the 'fine' of all tones at once
drift | 0..1 | 0 | Lets every note wander a little in pitch and brightness, as old machines do. 1 is about 10 cents
drive | 0..48 | 0 | Distortion of each note after the filters, in dB
drive_character | word | Clean | How the distortion is worked out: Clean, Warm, Vintage or Aggressive
filter_character | word | Clean | How the filters are worked out: Clean, Warm, Vintage or Aggressive
gate.steps | word | - | Its rhythm as text, 1 to 64 steps: x is open, - closed, 0 to 1 in between. 
glide | 0..4 | 0 | Time to slide from one note to the next, in seconds
glide_always | true/false | false | Slide between all notes, instead of only between those that overlap
glide_by_distance | 0..1 | 0 | Makes 'glide' the time for an octave: 0 takes the same time for every distance, 1 longer for wider ones
length | 0.05..1 | 1 | How much of its written length each note sounds
level | -36..12 | 0 | Volume of the whole, in dB
over1.frames | word | - | What it is made of: a list of 1 to 64 frames that over1.place and over1.run move through. A frame is a ready-made name, or how loud each overtone is, as '1 0.5 0.33 0 0.2'. Give two or more to blend between them
pattern.1 | word | - | One of the 16 step patterns, pattern.1 to pattern.16, as text with 1 to 64 steps, such as '0! - 12~ 0:0.25@0.5'. A step is semitones from the held notes or - for a rest; then ~ slides into the next step, ! is an accent, ^2 sweeps up over 2 steps of the song and v0.5 down over half a step, /-1 bends down a semitone by its end, :0.25 how much of the step sounds (0.5 otherwise), @0.5 how loud it is. With line.mode Pattern a held chord plays it as a chord; with Arp it gives the rhythm
pitch_start | -48..48 | 0 | Semitones above the note where it starts, sliding to it. For zaps and punch
pitch_time | 0.005..8 log | 0.08 | How long that slide takes, in seconds
punch | 0..1 | 0 | Extra loudness in the first 30 thousandths of a second
release | 0.005..12 log | 0.15 | Fade-out after the note, in seconds
serial | 0..1 | 0 | How much of filter 1 goes on into filter 2 instead of straight out. 0 is side by side, 1 one after the other
stack | word | - | How many synths play together, 1 to 4. The others are written with stack2., stack3. and stack4. in front of any setting here: stack2.osc1.wave. A new one is a plain saw
strum | 0..0.2 | 0 | Seconds between the notes of 'chord', as when a hand strums
sustain | 0..1 | 1 | Level while the note is held
sweep_filter | 0..6 | 2 | How far a note's own sweep moves the filters, in octaves. Notes and steps say with 'sweep' which way and how fast
sweep_pitch | 0..24 | 0 | How far a note's own sweep moves the pitch, in semitones
sweep_round | 0..2 | 0 | Makes each sweep open and close, like a wah. A sweep up then falls back at its end, and a sweep down opens first, over this share of the sweep's own time. 0 is one way only
tone_character | word | Clean | How the tones are worked out: Clean, Warm, Vintage or Aggressive. 'character' sets all three
tune | -24..24 | 0 | Pitch of everything, in semitones
velocity | 0..1 | 0.7 | How much softer notes are also quieter
vibrato | 0..100 | 0 | Wavers the pitch by this many cents
vibrato_delay | 0..4 | 0.3 | Seconds until it comes in
vibrato_rate | 0.1..15 | 5.2 | Speed of that in Hz
voices | 1..32 | 16 | How many notes can sound at once. The oldest gives way. Whole numbers
voicing | word | Poly | Poly (chords), Mono (one note at a time, each with a new start) or Legato (one at a time, overlapping notes flow into each other)
effects | list | - | effects inside the instrument, a list like that of a mixer insert: [{"id":1,"on":true,"effect":{"Chorus":{"chorus_mix":0.3}}}]. Not Limiter or Duck

filter1: Filter 1 of 2. Write filter1.cutoff and so on. Filter 1 is on at first with its cutoff at 6000 Hz, filter 2 is off
filter1.attack | 0.001..8 log | 0.001 | The envelope's rise, in seconds
filter1.cutoff | 20..20000 log | 2000 | Where it filters, in Hz
filter1.decay | 0.005..12 log | 0.3 | Its fall to 'sustain', in seconds
filter1.drive | 0..48 | 0 | Distortion before it, in dB
filter1.env | -8..8 | 0 | How far its envelope opens it, in octaves. Below 0 it closes
filter1.gap | 0..4 | 1 | Notches: octaves between the two
filter1.key | -1..1 | 0 | How much it follows the note. 1 is exactly
filter1.kind | word | Low24 | Low12, Low24 or Low36 (low-pass: takes the highs away, more and more steeply), Acid (the squelching low-pass of acid machines), High12 or High24 (takes the lows away), Band12 or Band24 (keeps a band), Notch or Notches (cuts one or two gaps), Peak (raises a band), Comb (a row of peaks, like a tube) or Vowel (a mouth)
filter1.level | -36..12 | 0 | Volume after it, in dB
filter1.mix | 0..1 | 1 | How much of the filtered sound against the unfiltered
filter1.on | true/false | true | Whether it filters. Off lets everything through
filter1.pan | -1..1 | 0 | Left or right after it
filter1.release | 0.005..12 log | 0.3 | Its fall after the note, in seconds
filter1.resonance | 0..1 | 0.1 | Emphasis at that frequency
filter1.sustain | 0..1 | 0 | What is left of it while the note is held
filter1.velocity | 0..6 | 0 | How much softer notes close it, in octaves
filter1.vowel | 0..1 | 0 | Vowel: from A over E, I and O to U

gate: A rhythm that opens and closes the volume (trance gate). Write gate.on and so on
gate.depth | 0..1 | 1 | How far it closes
gate.fade | 0..8 | 0 | Seconds until it is at full depth
gate.free | true/false | false | Keep running, instead of starting over with the first note after a pause
gate.length | 0.05..1 | 0.6 | How much of each step is open
gate.on | true/false | false | Whether the rhythm gate runs
gate.side | 0..8 | 0 | How many steps the right side is behind the left
gate.smooth | 0..1 | 0.15 | From hard cuts to soft swells
gate.speed | word | S16 | Length of a step: S32, T16, S16, T8, S8, D8, S4, S2 or S1. T is a triplet, D dotted, S1 a bar
gate.swing | 0..1 | 0 | Holds back every second step
gate.wait | 0..8 | 0 | Seconds after the first note before it begins

osc1: Tone 1 of 6. Write osc1.wave and so on, up to osc6. Only osc1 is on at first
osc1.attack | 0.001..8 log | 0.001 | Its own fade-in, in seconds, on top of the volume of the whole
osc1.copies | 1..16 | 1 | Copies slightly out of tune with each other (unison), for a wide, thick sound. 7 is a supersaw. Whole numbers
osc1.crush | 0..1 | 0 | Fewer steps of loudness, for the grit of old samplers
osc1.decay | 0.005..12 log | 0.5 | Its own time to fall to 'sustain', in seconds
osc1.delay | 0..4 | 0 | Seconds before this tone comes in
osc1.drive | 0..36 | 0 | Distortion of this tone alone, in dB
osc1.dry | 0..1 | 0 | How much of it goes past the filters
osc1.fine | -100..100 | 0 | Cents above or below that. 100 cents are a semitone
osc1.fixed | true/false | false | Every key gives the same pitch, the one in 'hz'
osc1.fm1 | 0..12 | 0 | How strongly tone 1 bends this tone (frequency modulation, FM). More is brighter. A tone's own number is feedback, which makes it rough. Noise and overtones cannot be bent
osc1.fm2 | 0..12 | 0 | How strongly tone 2 bends this tone
osc1.fm3 | 0..12 | 0 | How strongly tone 3 bends this tone
osc1.fm4 | 0..12 | 0 | How strongly tone 4 bends this tone
osc1.fm5 | 0..12 | 0 | How strongly tone 5 bends this tone
osc1.fm6 | 0..12 | 0 | How strongly tone 6 bends this tone
osc1.fold | 0..1 | 0 | Folds the peaks of the wave back, which adds bright overtones
osc1.free | true/false | false | Start anywhere in the wave, as analog synths do, instead of always at 'phase'
osc1.hold | 0..1 | 0 | Fewer steps in time, for metallic low-fi noise
osc1.hz | 0.1..18000 log | 440 | The pitch in Hz when 'fixed' is on
osc1.invert | true/false | false | Turn the wave upside down, which takes sound away from other tones instead of adding
osc1.lean | -1..1 | 0 | Bends the wave to one side: a sine becomes more like a saw
osc1.level | -60..6 | 0 | Volume in dB. -60 is unheard, but it still bends other tones
osc1.octave | -4..4 | 0 | Octaves above or below the note. Whole numbers
osc1.on | true/false | true | Whether this tone runs at all
osc1.pan | -1..1 | 0 | Left or right
osc1.phase | 0..1 | 0 | Where in its wave it starts
osc1.pulse | 0.02..0.98 | 0.5 | Width of the square wave. 0.5 is even, further out is thinner
osc1.ratio | 0.125..32 log | 1 | Multiplies the pitch. For tones that bend others: whole numbers sound tuned, others like bells
osc1.ring | 0..1 | 0 | Multiplies it with the tone in ring_with (ring modulation), for bells and robots. 1 is all the way
osc1.ring_with | word | Tone1 | Which tone 'ring' multiplies it with: Tone1 to Tone6
osc1.semi | -24..24 | 0 | Semitones above or below that
osc1.shift | -200..200 | 0 | Hz added to the pitch, the same for every key, so low and high notes beat equally fast
osc1.sides | 0..1 | 1 | How loud the outer copies are against the middle ones
osc1.soften | 0..1 | 0 | Takes the edge off this tone alone
osc1.spread | 0..100 | 18 | How far the outer copies are out of tune, in cents
osc1.still | true/false | false | Stays on its note while sweeps and bends of the note move the other tones. For a low layer that holds still
osc1.sustain | 0..1 | 1 | What is left of it while the note is held. 1 is a steady tone
osc1.sync | 1..16 log | 1 | Runs the wave this many times faster but starts it over with every cycle of the note (hard sync), for screaming sounds. 1 is off
osc1.to | 0..1 | 0 | Which filter it goes to: 0 is filter 1, 1 is filter 2, between them both
osc1.velocity | 0..1 | 0 | How much softer notes make this tone quieter, and bend others less
osc1.wave | word | Saw | Sine, Triangle, Saw, Square, Soft (a rounded square), Half (half a sine, hollow), Hump (a row of humps, soft but with all overtones), White or Pink (noise), or Over1 or Over2: the overtones made with over1 and over2
osc1.width | 0..1 | 0.7 | How far the copies spread left and right

over1: Overtones 1 of 2, a sound built from single overtones. Heard when a tone has the wave Over1. Write over1.tilt and so on
over1.blur | 0..1 | 0 | Smooths the differences between neighbouring overtones
over1.comb | 0..1 | 0 | How far it takes those out
over1.comb_every | 2..16 | 3 | Which overtones 'comb' takes out: every 3rd, for example. Whole numbers
over1.count | 1..256 | 128 | How many overtones there are at most. Whole numbers
over1.formant | -24..24 | 0 | Moves the character of the sound up or down without its pitch, in semitones, like a smaller or larger mouth
over1.lag | 0..4 | 0 | Smooths changes over time, in seconds
over1.odd_even | -1..1 | 0 | Below 0 the even overtones go, which is hollow; above 0 the odd ones do
over1.place | 0..1 | 0 | Where in its frames it is, or starts: 0 is the first, 1 the last, in between is a blend
over1.ring_out | 0.02..30 log | 30 | Seconds until the tenth overtone has died away; higher ones go sooner, as on a plucked string. 30 is off
over1.rise | 0..8 | 0 | Seconds for the higher overtones to come in, one after another
over1.run | word | Still | How it moves through its frames: Still (stays at 'place'), Once, Loop (round and round) or Sway (back and forth)
over1.scatter | 0..1 | 0 | Moves every overtone somewhere else by chance, for metal and glass
over1.scattered | true/false | false | The overtones start anywhere in their waves instead of together, which is softer
over1.seed | 1..9999 | 1 | Which chance: every whole number is another metal
over1.sides | 0..1 | 0 | Sends the overtones to the left and right by turns
over1.stretch | -0.3..0.3 | 0 | Moves the overtones apart, towards bells, or together, towards gongs
over1.swirl | 0..1 | 0 | A slow wave of quiet that wanders through the overtones, like a phaser
over1.swirl_rate | 0.02..10 log | 0.3 | Speed of that in Hz
over1.swirl_size | 1..64 log | 6 | Width of that wave in overtones
over1.tilt | -24..24 | 0 | Makes it darker below 0 or brighter above, in dB per octave
over1.time | 0.05..60 log | 2 | Seconds to go through all frames, when 'run' is not Still
over1.voice | 0..1 | 0 | How much the character stays where it is when the note moves, as in voices and real instruments

stack2 to stack4 (write `"stack":2` as well; the names below end in _): How many synths play together, 1 to 4. The others are written with stack2., stack3. and stack4. in front of any setting here: stack2.osc1.wave. A new one is a plain saw
stack2.hard_ | 0..1 | 1 | Plays only notes at most this hard
stack2.high_ | 0..127 | 127 | The highest key it plays
stack2.low_ | 0..127 | 0 | The lowest key it plays. 60 is C5. Whole numbers
stack2.on_ | true/false | true | Whether this layer sounds
stack2.pan_ | -1..1 | 0 | Left or right
stack2.shift_ | -36..36 | 0 | Semitones above or below the first synth
stack2.soft_ | 0..1 | 0 | Plays only notes at least this hard
stack2.volume_ | -60..6 | 0 | Volume of this layer in dB

Arpeggiator and step pattern (leave out when you write the notes yourself):
line.mode | word | Notes | Notes (your notes), Pattern (a held note plays the step pattern, moved to its pitch) or Arp (the held notes one after another, in the rhythm of the pattern)
line.octaves | 1..4 | 1 | Arp: over how many octaves it runs. Whole numbers
line.order | word | Up | Arp: Up, Down, UpDown, DownUp, Twice (up and down, with the ends twice), Played or Random
line.own_tempo | 0..240 | 0 | Tempo of its own in BPM. Below 40 it follows the song
line.pick | true/false | false | Pattern: the key chooses the pattern instead of its pitch. C3 is pattern 1, the next key pattern 2
line.slot | 1..16 | 1 | Which of the 16 patterns plays. Whole numbers
line.speed | word | S16 | Length of a step: S32, T16, S16, T8, S8, D8, S4, S2 or S1. T is a triplet, D dotted, S1 a bar
line.swing | 0..1 | 0 | Holds back every second step
