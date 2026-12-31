## SuperSampler
Plays recordings. The file cannot carry sound, so use only the built-in recordings below: `{"SuperSampler":{"recs":1,"rec1.path":"ferrobeat:Runaway break","rec1.bpm":172,"play":"Slices"}}`. Never write a path of your own: the sound would be missing.
FL Studio: Slicex, Fruity Slicer, Fruity Granulizer, DirectWave, Sampler channel

alternate | 0..1 | 0 | Puts the notes left and right by turns
attack | 0.001..12 | 0.001 | Fade-in, in seconds
bits | 1..24 | 24 | Fewer steps of loudness: how many bits. 24 is off
brightness | -8..8 | 0 | Moves the cutoff of both filters, in octaves. With both off it still makes the sound darker below 0 and thinner above
decay | 0.005..12 log | 0.5 | Time to fall to the sustain level, in seconds
drift | 0..1 | 0 | Makes each note a little different in pitch, brightness and loudness. 1 is about 20 cents and 2 dB
drive | 0..48 | 0 | Distortion after the filters, in dB
drive_before | 0..48 | 0 | Distortion before the filters, in dB
drive_character | word | Clean | How the distortion is worked out: Clean, Warm, Vintage or Aggressive
evened | true/false | false | Turn layers down when several sound at once, so that all notes are equally loud
filter_character | word | Clean | How the filters are worked out: Clean, Warm, Vintage or Aggressive
glide | 0..10 | 0 | Time to slide from one note to the next, in seconds
glide_always | true/false | false | Slide between all notes, instead of only between those that overlap
glide_by_distance | 0..1 | 0 | Makes 'glide' the time for an octave: 0 takes the same time for every distance, 1 longer for wider ones
hold | 0..12 | 0 | Time at full volume after it, in seconds
later | 0..1 | 0 | Starts every note this much later in its recording or slice. Link it to velocity or chance for variety
length | 0.05..1 | 1 | How much of its written length each note sounds
level | -36..24 | 0 | Volume of the whole, in dB. 0 plays recordings as loud as they are
pan | -1..1 | 0 | Left or right
path1.move | word | - | Where in the recording the needle is over the path's time, as points 'when:where', both 0 to 1: '0:0 0.5:1 1:0' goes there and back. After a point ~ makes the line to the next smooth, | stays and then jumps, < is fast first and > slow first. At most 64 points. Setting it makes the path
path1.volume | word | - | How loud it is over the path's time, the same way: '0:1| 0.4:0| 0.6:1' closes for a moment, as a DJ does with the crossfader
paths | word | - | How many paths there are, 0 to 32
piece | 0.01..0.2 log | 0.04 | Stretch and Free: length of the pieces the sound is put together from, in seconds. Longer suits held chords, shorter suits drums
pitch_start | -48..48 | 0 | Semitones above the note where it starts, sliding to it
pitch_time | 0.005..8 log | 0.08 | How long that slide takes, in seconds
play | word | Whole | What a key does: Whole (the recording at the pitch of the key), Slices (each key one slice), Grains (a cloud of short pieces) or Scratch (like a record under a hand)
rate | 1000..48000 log | 48000 | Fewer steps in time, as an old sampler: how many a second. 48000 is off
read | word | Fine | How the wave is read between its points: Fine (exact), Smooth (a little duller, lighter work) or Raw (steps, as early samplers did, with metallic edges)
rec1.cuts | word | - | Where it is cut into slices, in seconds, as a list: [0, 0.35, 0.71]. An uncut recording plays as 16 equal slices. Setting it takes the settings of the slices away
rec1.marks | word | - | With time Stretch: moves moments of the recording to the beat they belong on, as pairs [second, beat], such as [[0, 0], [0.52, 1], [1.01, 2]]. Between them it is stretched. time_recording finds them. [] uses 'bpm' alone
recs | word | - | How many recordings it has, 0 to 256. Set it before rec1 and so on
release | 0.001..12 log | 0.03 | Fade-out after the note, in seconds
ring | 0..1 | 0 | Multiplies the sound with a tone (ring modulation), for bells and robots. 1 is all the way
ring_hz | 1..8000 log | 200 | The pitch of that tone in Hz
sample_character | word | Clean | What the recording runs through first: Clean (untouched), Warm (tape), Vintage (an old 12-bit sampler) or Aggressive (clipped hard). 'character' sets all three
serial | 0..1 | 1 | How much of filter 1 goes on into filter 2 instead of straight out. 0 is side by side, 1 one after the other
sharp_hits | true/false | true | Stretch and Free: keep drum hits sharp and exactly on time
sustain | 0..1 | 1 | Level while the note is held
sweep_filter | 0..6 | 2 | How far a note's own sweep moves the filters, in octaves. Notes say with 'sweep' which way and how fast
sweep_pitch | 0..24 | 0 | How far a note's own sweep moves the pitch, in semitones
sweep_round | 0..2 | 0 | Makes each sweep open and close, like a wah. 0 is one way only
tune | -36..36 | 0 | Pitch of everything, in semitones
turns | word | Cycle | Which recording of a group plays: Cycle (in turn), Random, Fresh (by chance, never the same twice), Pad (by pad.x) or Bar (the next one with every bar of the song)
velocity | 0..1 | 0.7 | How much softer notes are also quieter
vibrato | 0..200 | 0 | Wavers the pitch by this many cents
vibrato_delay | 0..4 | 0.3 | Seconds until it comes in
vibrato_rate | 0.1..15 | 5.2 | Speed of that in Hz
voices | 1..32 | 16 | How many notes can sound at once. The oldest gives way. Whole numbers
voicing | word | Poly | Poly (chords), Mono (one note at a time, each with a new start) or Legato (one at a time, overlapping notes keep the recording going and only change its pitch)
effects | list | - | effects inside the instrument, a list like that of a mixer insert: [{"id":1,"on":true,"effect":{"Chorus":{"chorus_mix":0.3}}}]. Not Limiter or Duck

filter1: Filter 1 of 2. Write filter1.cutoff and so on. Both are off at first; filter 2 starts as a gentle high-pass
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
filter1.on | true/false | false | Whether it filters. Off lets everything through
filter1.pan | -1..1 | 0 | Left or right after it
filter1.release | 0.005..12 log | 0.3 | Its fall after the note, in seconds
filter1.resonance | 0..1 | 0.1 | Emphasis at that frequency
filter1.sustain | 0..1 | 0 | What is left of it while the note is held
filter1.velocity | 0..6 | 0 | How much softer notes close it, in octaves
filter1.vowel | 0..1 | 0 | Vowel: from A over E, I and O to U

grain: The cloud of grains, for play Grains. Write grain.size and so on
grain.backwards | 0..1 | 0 | How many of the grains play backwards
grain.dense | 0.25..16 log | 4 | How many grains sound at once
grain.hit_hold | 0.01..0.5 log | 0.09 | How long a hit is kept whole, in seconds
grain.keep_hits | true/false | false | Play drum hits and other sudden starts whole, for 'hit_hold', so that they stay sharp
grain.key_to | word | Pitch | What the keys change: Pitch, Place (each key from the root starts 1/24 further in) or Hit (each key from the root starts at the next hit)
grain.loops | true/false | true | Start over at the end. Off, the note ends there
grain.octaves | 0..1 | 0 | How many of the grains jump an octave up
grain.pitch | -36..36 | 0 | Pitch of the grains in semitones, without changing the speed
grain.place | 0..1 | 0 | Where in the recording it is, or starts, between its start and end
grain.sides | 0..1 | 0 | Sends the grains to the left and right by turns
grain.size | 0.005..1 log | 0.08 | Length of a grain, in seconds
grain.soft | 0.01..0.5 | 0.5 | How much of a grain is its fade-in, and as much its fade-out. 0.5 is all of it, softest
grain.speed | -4..4 | 1 | How fast it moves through the recording. 1 is as recorded, 0 stands still (freeze), below 0 goes backwards
grain.spray | 0..2 | 0 | Starts each grain up to this many seconds away, by chance
grain.spray_level | 0..1 | 0 | Makes some grains quieter, by chance
grain.spray_pitch | 0..24 | 0 | Moves the pitch of each grain by up to this many semitones, by chance
grain.spray_side | 0..1 | 0 | Puts each grain somewhere from left to right, by chance
grain.steps | 0.125..16 log | 1 | With 'sync': steps of the song from grain to grain
grain.sway | 0..1 | 0 | How far the distance between grains swings, which bends the sound
grain.sway_rate | 0.02..20 log | 0.5 | Speed of that in Hz
grain.sync | true/false | false | Start a grain every 'steps' of the song instead of by 'dense', which stutters in time

path1 (write `"paths":1` as well, or how many you use): Path 1 of up to 32, for play Scratch by Paths: what the hand does when a key is pressed. The key 'root' of the recording plays path 1, the next key path 2. Write path1.steps and so on
path1.again | true/false | false | Start over for as long as the key is held
path1.name | word | - | What it is called
path1.secs | 0.02..30 log | 0.5 | Its length in seconds, when 'sync' is off
path1.steps | 0.25..64 log | 4 | Its length in steps. 4 is a beat, 16 a bar
path1.sync | true/false | true | Its length is in steps of the song, instead of seconds

rec1 (write `"recs":1` as well, or how many you use): Recording 1. Write rec1.root and so on, up to rec256. To have several react to how hard a key is hit, give each its own 'soft' and 'hard'; to have them take turns, the same 'group'
rec1.bpm | 0..400 | 0 | The recording's own tempo, for Tempo and Stretch. 0 is not known, so it plays at its own speed
rec1.cut | 0..16 | 0 | A note of the same cut group stops it, like a closed hi-hat an open one. 0 is none. Whole numbers
rec1.cutoff | -8..8 | 0 | Moves both filters for this recording, in octaves
rec1.end | 0..1 | 1 | Where it stops, as a part of the file
rec1.fade_in | 0..10 | 0 | Fade-in from where it starts, in seconds of the recording
rec1.fade_keys | 0..24 | 0 | Keys over which it fades out beyond its lowest and highest, to blend with its neighbours. Whole numbers
rec1.fade_out | 0..10 | 0 | Fade-out before where it stops, in seconds of the recording
rec1.fade_touch | 0..0.5 | 0 | The same for how hard the note is
rec1.fine | -100..100 | 0 | Cents above or below that. 100 cents are a semitone
rec1.group | 0..99 | 0 | Of all recordings in the same group that fit a note, only one plays; 'turns' says which. 0 always plays. Whole numbers
rec1.hard | 0..1 | 1 | Plays only notes at most this hard
rec1.high | 0..127 | 127 | The highest key it plays. Whole numbers
rec1.leaves | true/false | false | Leave the loop when the note ends and play the rest, instead of looping while it fades
rec1.length | 0.1..10 log | 1 | Free: how many times as long as the recording
rec1.level | -60..24 | 0 | Volume in dB. 0 is the recording as it is
rec1.loop_fade | 0..2 | 0.01 | Seconds over which the end of the loop blends into its beginning, to hide the seam
rec1.loop_from | 0..1 | 0 | Where the loop begins, as a part of the file
rec1.loop_to | 0..1 | 1 | Where the loop ends, as a part of the file
rec1.looped | word | Off | While the key is held: Off, Around (from loop_to back to loop_from) or Bounce (there and back)
rec1.low | 0..127 | 0 | The lowest key it plays. Whole numbers
rec1.name | word | - | What it is called
rec1.on | true/false | true | Whether it plays at all
rec1.pan | -1..1 | 0 | Left or right
rec1.path | word | - | One of the built-in recordings listed below, written ferrobeat:Name
rec1.reverse | true/false | false | Play it backwards
rec1.root | 0..127 | 60 | The key that plays it at its own pitch. 60 is C5. With slices, the key of the first. Whole numbers
rec1.row | word | Every | Which keys the slices lie on, from 'root' up: Every, White or Black
rec1.run_on | true/false | false | Slices: a held key plays on past the next cut, up to the end
rec1.semi | -36..36 | 0 | Semitones above or below
rec1.soft | 0..1 | 0 | Plays only notes at least this hard
rec1.stand_in | true/false | false | Only there until a recording of the person's own is loaded, which takes its place
rec1.start | 0..1 | 0 | Where it starts, as a part of the file
rec1.time | word | Tape | What decides how long it takes: Tape (higher keys are also faster), Tempo (fits 'bpm' to the song and moves the pitch, like a record), Stretch (fits 'bpm' or the marks to the song and keeps the pitch) or Free ('length' says how long, and keeps the pitch)
rec1.track | -1..1 | 1 | How much its pitch follows the keys. 0 is the same on every key
rec1.whole | true/false | false | Play to the end, even if the note is shorter

rec1.slice1: Slice 1 of recording 1. Write rec1.slice1.tune and so on. Only slices made by cuts have settings
rec1.slice1.attack | 0..2 | 0 | Extra fade-in, in seconds
rec1.slice1.begin | 0..0.95 | 0 | Starts this much later, as a part of the slice
rec1.slice1.cut | 0..16 | 0 | Its own cut group. 0 uses that of the recording. Whole numbers
rec1.slice1.cutoff | -8..8 | 0 | Moves both filters for this slice, in octaves
rec1.slice1.drive | 0..36 | 0 | Extra distortion for this slice, in dB
rec1.slice1.fade | 0..4 | 0 | Dies away over this many seconds. 0 is off
rec1.slice1.length | 0.05..1 | 1 | How much of it plays
rec1.slice1.level | -60..24 | 0 | Volume in dB
rec1.slice1.name | word | - | What it is called
rec1.slice1.on | true/false | true | Whether it plays
rec1.slice1.pan | -1..1 | 0 | Left or right
rec1.slice1.resonance | 0..1 | 0 | Extra resonance for this slice
rec1.slice1.reverse | true/false | false | Play it backwards
rec1.slice1.tune | -48..48 | 0 | Pitch in semitones

scratch: The record under a hand, for play Scratch. Write scratch.speed and so on
scratch.by | word | Paths | Who moves the record: Hand (the 'hand' knob, which a curve can move) or Paths (each key from the root plays one drawn path)
scratch.grip | 0..1 | 0 | How much the hand holds the record back. 1 stops the motor's pull
scratch.hand | -8..8 | 0 | Where the hand has moved the record, in seconds of the recording
scratch.smooth | 0.001..0.5 log | 0.01 | How heavily the record follows, in seconds
scratch.speed | -4..4 | 1 | Speed of the motor, or of all paths. 1 is normal, below 0 runs backwards
scratch.spin_down | 0..5 | 0 | Seconds for it to run down after the note, like switching the power off
scratch.spin_up | 0..5 | 0 | Seconds for the motor to get up to speed

Built-in recordings (rec1.path):
ferrobeat:Cellar break | Two bars of a dry drum kit at an easy walk, with soft extra snare hits | rec1.bpm 92
ferrobeat:Runaway break | Two bars of quick rolling drums, for drum and bass and jungle | rec1.bpm 172
ferrobeat:Night shift beat | One bar of a steady club beat from drum machines | rec1.bpm 126
ferrobeat:Hand circle | Two bars of hand drums and shaker | rec1.bpm 104
ferrobeat:Late table | Two bars of electric piano, four soft chords | rec1.bpm 84
ferrobeat:Four strings down | Two bars of picked guitar, one note after the other | rec1.bpm 96
ferrobeat:Felt chord | A soft piano chord, C minor with an added ninth | rec1.root 60
ferrobeat:Piano note | One note of a grand piano | rec1.root 60
ferrobeat:Open vowel | Singers holding one note | rec1.root 60
ferrobeat:One voice | A single high voice holding a note | rec1.root 72
ferrobeat:Bow | A string section on one note | rec1.root 60
ferrobeat:Horn shout | A short brass chord, C minor | rec1.root 60
ferrobeat:Tine | One note of a thumb piano | rec1.root 72
ferrobeat:Wooden breath | A flute with a lot of air | rec1.root 72
ferrobeat:Temple bowl | A singing bowl, struck once | rec1.root 60
ferrobeat:Wide crash | A cymbal that rings out
ferrobeat:Dust | The crackle of an old record
ferrobeat:Hey, ah | Two short sung sounds, one low and one high, made for scratching | rec1.root 60
