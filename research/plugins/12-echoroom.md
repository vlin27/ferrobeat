## EchoRoom
Eight echoes and rooms. **At first only the first echo and the room are on. If you write the list `echo`, give `{"on":false}` for each echo you do not want, because `{}` there is an echo that sounds**
FL Studio: Fruity Delay Bank, Fruity Delay 3, Fruity Reeverb 2, Fruity Convolver, (LuxeVerb)

dry | -60..12 | 0 | Volume of the original, in dB. -60 is off, for an insert that others send to
duck | 0..30 | 0 | How far the echoes and the room step back while the sound itself plays, in dB, so they fill only the gaps
duck_release | 0.02..2 log | 0.25 | How fast they come back afterwards, in seconds

echo1: Echo 1 of 8. Write echo1.steps and so on, up to echo8. At first only the first is on
echo1.bits | 2..24 | 24 | Fewer bits make the repeats rough and digital. 24 is off
echo1.change | word | Keep | When its time changes. Keep: the sound inside keeps its pitch. Slide: it bends, as when a tape speeds up
echo1.character | word | Clean | What each repeat goes through. Clean: nothing at all. Warm: tape, a little duller and rounder each time. Vintage: an old echo pedal, dark and soft. Aggressive: a small overdriven speaker
echo1.cutoff | 20..20000 log | 2500 | Frequency of the filter for the repeats, in Hz
echo1.drive | 0..36 | 0 | Distortion of the repeats in dB
echo1.feedback | 0..1.2 | 0.4 | How loud each repeat is against the one before. 0 is a single echo, 1 never fades, above 1 it grows until it is held at 6 dB over full scale
echo1.first | true/false | true | The first echo is changed too. If false it is a plain copy and only the repeats after it go through the filter, the distortion and the rest
echo1.flip | true/false | false | Turns every repeat upside down against the one before, which thins the bass of short echoes
echo1.flip_out | true/false | false | Turns its whole sound upside down
echo1.gain | -24..24 | 0 | Bell and shelves: how far it raises or lowers, in dB, again with every repeat
echo1.in_cutoff | 20..20000 log | 1000 | Frequency of the filter for what goes in, in Hz
echo1.in_gain | -24..24 | 0 | Bell and shelves: how far it raises or lowers, in dB
echo1.in_kind | word | Off | A filter for what goes in, once: Off, Low, High, Band, Notch, LowShelf, Bell or HighShelf
echo1.in_pan | -1..1 | 0 | What goes in: only the left at -1, only the right at 1
echo1.in_resonance | 0..1 | 0 | Emphasis at that frequency. For Band, Notch and Bell: how narrow
echo1.in_slope | word | S12 | How steep that is: S12, S24, S36 or S48 dB per octave
echo1.input | -60..12 | 0 | Volume going into this echo, in dB. -60 is off, for an echo that only another one feeds
echo1.kind | word | Off | A filter that every repeat goes through again: Off, Low, High, Band, Notch, LowShelf, Bell or HighShelf
echo1.level | -60..12 | -9 | Volume of this echo, in dB. -60 is off, for one that only feeds the next
echo1.next | -1..1 | 0 | How much of its sound also goes into the next echo. Below 0 is upside down
echo1.offset | -0.5..0.5 | 0 | Makes one side later, as a part of the time: above 0 the right, below 0 the left. 0.01 widens, 0.5 gives another rhythm
echo1.on | true/false | false | Switches this echo on or off
echo1.pan | -1..1 | 0 | From left, -1, to right, 1
echo1.piece_shape | 0..1 | 0.5 | Shape of the pieces: 0 swells softly, 1 is hard on and off
echo1.pieces | 0..32 | 0 | Chops each echo into this many pieces. 0 is off. Whole numbers
echo1.rate | 500..48000 log | 48000 | A lower sample rate in Hz makes them dull and metallic. 48000 is off
echo1.resonance | 0..1 | 0 | Emphasis at that frequency. For Band, Notch and Bell: how narrow
echo1.secs | 0.001..8 log | 0.35 | Time between echoes in seconds, without sync
echo1.slide | 0.01..2 log | 0.15 | Seconds it takes to reach another time, with change Slide
echo1.slope | word | S12 | How steep that is: S12, S24, S36 or S48 dB per octave
echo1.smear | 0..1 | 0 | Blurs each repeat more than the one before, until echoes turn into a cloud
echo1.smear_size | 1..100 log | 30 | How long the blur is, in milliseconds
echo1.steps | 0.0625..64 log | 3 | Time between echoes in steps of the song. 4 is a beat, 3 a dotted eighth, 2.6667 a triplet quarter. At most 8 seconds
echo1.sync | true/false | true | Time it by 'steps', in step with the song, instead of by 'secs'
echo1.way | word | Straight | Straight: repeats stay where they are. PingPong: they jump from left to right. Swap: left and right change places each time. Mono: all in the middle
echo1.width | 0..2 | 1 | Its width. 0 is mono, 1 as it is, 2 twice as wide
echo1.wow | 0..20 | 0 | Swings its time by this many milliseconds, which bends the pitch as an old tape does
echo1.wow_filter | 0..4 | 0 | Swings the filter for the repeats along with it, in octaves
echo1.wow_rate | 0.02..20 log | 0.5 | Speed of that in Hz
freeze | 0..1 | 0 | At 1 the echoes and the room take in nothing new and hold what they have without end
high_cut | 500..20000 log | 20000 | Takes what is above this frequency in Hz out of them. 20000 is off
input | -60..12 | 0 | Volume going into the echoes and the room, in dB. -60 is off. What already sounds goes on, so turning it down lets the last echoes ring out
level | -36..24 | 0 | Volume of everything coming out, in dB
low_cut | 20..2000 log | 20 | Takes what is below this frequency in Hz out of the echoes and the room, 12 dB per octave, which keeps the bass clean. 20 is off

room: A room that is worked out. Write room.decay and so on. It is on at first
room.bass | 0.1..4 log | 1 | How long the bass rings against the middle: 2 is twice as long, 0.5 half
room.character | word | Clean | Clean: exact. Warm: loud parts are rounded off, as in old echo chambers. Vintage: the grain and dull top of the first digital rooms. Aggressive: driven hard, so the tail stays dense and close
room.crossover | 40..2000 log | 250 | Below this frequency in Hz counts as bass
room.damp | 500..20000 log | 6000 | At this frequency in Hz the room fades twice as fast as in the middle, and faster still above, as with curtains and people. 20000 is off
room.decay | 0.1..60 log | 2 | Seconds until the room has faded by 60 dB, for the middle of the sound
room.diffusion | 0..1 | 0.8 | How quickly single reflections blur into an even tail. Low values rattle
room.early | -60..12 | -6 | Volume of the first reflections from the walls, in dB. They tell how big and near the room is. -60 is off
room.echoes | 0..1 | 0.7 | How much of the echoes also goes into the room
room.gate | 0..2 | 0 | Cuts the room off this many seconds after the last loud hit, the sound of 1980s drums. 0 is off
room.high_cut | 500..20000 log | 20000 | Keeps what is above this frequency in Hz out of the room. 20000 is off
room.kind | word | Hall | Room: walls close by. Hall: big and even. Plate: a metal sheet, dense at once, for voices and snares. Spring: the twang of a guitar amplifier. Bloom: swells up slowly behind the sound
room.late | -60..12 | 0 | Volume of the tail, in dB. -60 is off
room.level | -60..12 | -12 | Volume of the room in dB. At 0 it is about as loud as the sound itself. -60 is off
room.low_cut | 20..2000 log | 20 | Keeps what is below this frequency in Hz out of the room. 20 is off
room.on | true/false | true | Switches the room on or off
room.pre_steps | 0..16 | 1 | The same in steps of the song, with sync. At most 2 seconds
room.predelay | 0..1 | 0.02 | Seconds before the room answers. More keeps the sound itself in front
room.shimmer | 0..0.95 | 0 | Sends the tail back in at another pitch, so chords of it build up above or below the sound
room.shimmer_pitch | -24..24 | 12 | That pitch in semitones. 12 is an octave up
room.size | 2..60 log | 22 | Length of the room in metres. Small ones sound boxy, large ones wide
room.sync | true/false | false | Time the gap before the room by 'pre_steps' instead of 'predelay'
room.width | 0..2 | 1 | Width of the room. 0 is mono, 1 as it is, 2 twice as wide
room.wow | 0..4 | 0.3 | Movement in the tail in milliseconds, against a metallic ring. High values waver in pitch
room.wow_rate | 0.02..6 log | 0.4 | Speed of that in Hz
side | word | Both | Which part of the stereo sound gets echoes and a room: Both, Left, Right, Mid or Sides. The original always stays whole

space: A space made from a sound file, or one of a few that are made here. Write space.level and so on.
space.echoes | 0..1 | 0.7 | How much of the echoes also goes into the space
space.high_cut | 500..20000 log | 20000 | Takes what is above this frequency in Hz out of it. 20000 is off
space.in_width | 0..2 | 1 | Width of what goes in. 0 is mono
space.level | -60..12 | -12 | Volume of the space in dB. -60 is off
space.low_cut | 20..2000 log | 20 | Takes what is below this frequency in Hz out of it. 20 is off
space.on | true/false | false | Switches the space on or off
space.pre_steps | 0..16 | 1 | The same in steps of the song, with sync. At most 2 seconds
space.predelay | 0..1 | 0 | Seconds before the space answers
space.room | 0..1 | 0 | How much of the room also goes into the space
space.sync | true/false | false | Time the gap before it by 'pre_steps' instead of 'predelay'
space.width | 0..2 | 1 | Width of what comes out. 0 is mono, 2 twice as wide

make: What the space is made of. `make` is its own object next to `"sound"`: `{"EchoRoom":{"sound":{"space":{"on":true}},"make":{"source":"Burst","length":0.6}}}`. Links and automation cannot turn these. File cannot be used, since the song file carries no sound
make.source | word | Swell | File: a recording of a real space, or any other sound, whose tone and tail the sound takes on; name it in space.file. Swell: rises, then stops. Burst: dense, then cut off. Tube: a metal pipe. Box: a small speaker box. Dust: scattered specks
make.length | 0.02..8 log | 1.2 | Length in seconds of the ones that are not from a file
make.start | 0..1 | 0 | Where in the file it begins, as a part of its length
make.end | 0..1 | 1 | Where it ends
make.even | true/false | true | Makes every file equally loud
make.fall | 0..60 | 0 | Fades it by this many dB more until its end
make.reverse | true/false | false | Plays it backwards, so that it swells up to each hit
make.stretch | 0.25..4 log | 1 | Longer and deeper above 1, shorter and brighter below
make.blur | 0..3 | 0 | Puts the space inside itself this many times, which makes it longer, softer and duller. Whole numbers
make.tone_mix | -1..1 | 1 | Strength of space.tone, its drawn tone. Below 0 turns it upside down
tone | -12..12 | 0 | Tips the tone of the echoes and the room around 1000 Hz, in dB from the lowest to the highest: above 0 is brighter, below 0 darker
wet | -60..12 | 0 | Volume of the echoes, the room and the space together, in dB. -60 is off
width | 0..2 | 1 | Width of the echoes and the room. 0 is mono, 1 as they are, 2 twice as wide
