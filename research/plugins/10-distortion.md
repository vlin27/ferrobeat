## Distortion
Three stages of distortion, digital damage, pedals, amplifier and speaker box
FL Studio: Fruity WaveShaper, Hardcore, Fruity Fast Dist, Fruity Squeeze, (Distructor)

after: The last tone controls. Write after.name of the setting
after.high_cut | 200..20000 log | 20000 | Takes out what is above, after everything, in Hz. Lower for less harshness. 20000 is off
after.low_cut | 20..2000 log | 20 | Takes out what is below, after everything, in Hz. 20 is off

amp: An amplifier, after the pedals. Write amp.name of the setting
amp.bass | -15..15 | 0 | Bass in dB, around 100 Hz
amp.character | word | Warm | How its valves are worked out: Clean, Warm, Vintage or Aggressive
amp.gain | 0..60 | 12 | How hard the first valves are pushed, in dB
amp.kind | word | Crunch | Clean, Crunch (breaks up when played hard), Lead (long, singing distortion) or Bass (firm lows)
amp.middle | -15..15 | 0 | Middle in dB, around 650 Hz
amp.on | true/false | false | Switches the amplifier on or off
amp.power | 0..36 | 0 | How hard the power valves are pushed, in dB. Thick, and it gives way when hit
amp.presence | -15..15 | 0 | The edge around 4500 Hz, after the power valves, in dB
amp.treble | -15..15 | 0 | Treble in dB, above 2500 Hz

bands: Which part of the sound gets distorted. Write bands.name of the setting
bands.hear | word | All | All, or only Dirt or Clean, to find the right place. Set it back to All afterwards
bands.high | 200..20000 log | 9000 | Clean above this frequency, in Hz
bands.high_level | -60..12 | 0 | Volume of the clean treble in dB. -60 is off
bands.low | 20..2000 log | 120 | Clean below this frequency, in Hz
bands.low_level | -60..12 | 0 | Volume of the clean bass in dB. -60 is off
bands.on | true/false | false | Distorts only what lies between two frequencies and leaves the rest clean. Keeps a bass solid under the dirt

before: Tone before the distortion, which decides what distorts most. Write before.name of the setting
before.bass | -36..24 | 0 | Raises or lowers the bass before the distortion, in dB
before.bass_from | 40..1000 log | 200 | Where that begins, in Hz
before.high_cut | 200..20000 log | 20000 | Takes out what is above, in Hz. 20000 is off
before.low_cut | 20..2000 log | 20 | Takes out what is below, in Hz, so that bass does not muddy the distortion. 20 is off
before.treble | -36..24 | 0 | Raises or lowers the treble before the distortion, in dB. Less is smoother, more is fizzier
before.treble_from | 300..12000 log | 2000 | Where that begins, in Hz

cabinet: The speaker box after it. Write cabinet.name of the setting
cabinet.distance | 0.01..3 log | 0.03 | How far away the microphone stands, in metres. Near is full in the bass, far is thin with the floor in it
cabinet.edge | 0..1 | 0.3 | Where the microphone points: 0 at the middle, bright, 1 at the edge, dark
cabinet.kind | word | Closed | Small (a small combo), Open (open back, airy), Closed (four in a closed box, heavy), Bass (a large bass box), Radio (a kitchen radio) or Horn (a megaphone). Worked out, not recorded
cabinet.mix | 0..1 | 1 | How much goes through the box
cabinet.on | true/false | false | Switches the speaker box on or off. It takes the harsh top off distortion
cabinet.size | 0.5..2 log | 1 | Size against the real one. 2 is twice as large and deeper
centre | true/false | true | Takes out the constant offset that uneven distortion leaves in the wave

digital: Digital damage, after the three stages. Write digital.name of the setting
digital.bits | 1..24 | 24 | How many bits each value has. 24 is untouched, 12 an old sampler, 8 an old game, 4 is rough, 1 only up, down or nothing
digital.errors | 0..1 | 0 | Broken data: how often a value is wrong. Crackles, then roars
digital.jitter | 0..1 | 0 | How unevenly those values are taken, which adds hiss around each tone
digital.mix | 0..1 | 1 | How much of the damaged sound to use
digital.on | true/false | false | Switches digital damage on: the sound of early samplers, phones and broken files
digital.punch | 0..1 | 0 | How strongly those parts are held. 0 is off
digital.punch_hold | 0.0005..1 log | 0.05 | The sound is held at one value for this many seconds
digital.punch_keep | 0.0005..1 log | 0.05 | The sound passes for this many seconds, before a part of it is held
digital.punch_link | word | Free | Ties the length of the held part to the length of the untouched one: Free, Equal, Double or Half
digital.rate | 100..48000 log | 48000 | How many values a second, in Hz. 48000 is untouched, 11025 dull and gritty, 2000 broken
digital.steps | word | Even | Even, or Fine: smaller steps for quiet sound, as in old samplers and telephones, so that tails stay clean

drive1: A stage of distortion, number 1 of 3. Write drive1.name of the setting, up to drive3
drive1.bias | -1..1 | 0 | Pushes the wave off its middle, so that one half distorts sooner. Adds even overtones
drive1.boost | true/false | false | Pushes 40 dB, a hundred times, harder. For a single, thin sound
drive1.character | word | Clean | How it is worked out. Clean: only the shape. Warm: with the octave above and a softer top. Vintage: gives way under loud sound and comes back slowly. Aggressive: the treble bites first
drive1.drive | 0..60 | 0 | How hard the sound is pushed, in dB. 0 is no distortion, except for Drawn
drive1.kind | word | Soft | Soft (rounds off), Hard (cuts flat), Valve (uneven, as an old amplifier), Tape (rounds off and dulls what is loud), Diode (gives way early, as an overdrive pedal), Fuzz (nearly a square), Fold (peaks turn back down, metallic), Sine (folds round, like glass), Rectify (adds the octave above) or Drawn (the curve that is drawn)
drive1.level | -60..24 | 0 | Volume of the stage in dB. -60 is off
drive1.mix | 0..1 | 1 | How much of the distorted sound to use
drive1.on | true/false | false | Switches the stage on or off
drive1.threshold | -48..0 | 0 | The volume the sound cannot go over, in dB. Distortion begins below it, so lower means more
drive1.tone | 200..20000 log | 20000 | Takes out what is above, after this stage, in Hz. 20000 is off
drive1.way | word | Row | Row: works on what the stage before gives. Side: works on the sound that comes in, and is added to the others
even | true/false | true | Keeps the result as loud as the sound that comes in, whatever is turned, so that only the tone changes. Off gives the raw volume

filter: A filter before or after the digital damage. Write filter.name of the setting
filter.cutoff | 20..20000 log | 2500 | Filter frequency in Hz
filter.kind | word | Low | Low, Band, High or Notch
filter.on | true/false | false | Switches the filter on or off
filter.place | word | After | Before or After the digital damage
filter.resonance | 0..1 | 0 | Emphasis at the filter frequency
filter.steep | true/false | false | Twice as steep, 24 dB per octave
input | -36..36 | 0 | Volume going in, in dB. More of it is more distortion
level | -36..24 | 0 | Volume coming out, in dB

lift: Overtones of the low bass. Write lift.name of the setting
lift.amount | -60..12 | -6 | Volume of the overtones in dB. -60 is off
lift.colour | 0..1 | 0.4 | 0 is an octave above, round. 1 is an octave and a fifth above, more nasal
lift.from | 40..400 log | 120 | Overtones are made of what is below this frequency, in Hz
lift.keep | -60..0 | 0 | What stays of the low bass itself, in dB. -60 takes it out
lift.on | true/false | false | Makes overtones of the low bass, so that small speakers and phones let you hear it
lift.top | 200..8000 log | 1200 | No overtones above this frequency, in Hz
mix | 0..1 | 1 | How much of the distorted sound to use. 0 is only the original

pedal1: A pedal. They run from 1 to 5, after the digital damage and before the amplifier, number 1 of 5. Write pedal1.name of the setting, up to pedal5
pedal1.attack | 0.0001..0.5 log | 0.005 | Gate, Compressor: how fast it opens or grips, in seconds
pedal1.decay | 0.1..10 log | 1.2 | Room: seconds until it is silent
pedal1.depth | 0..1 | 0.5 | Chorus, Flanger, Phaser: how far it moves
pedal1.drive | 0..60 | 18 | Overdrive, Tube: how hard it is pushed, in dB
pedal1.feedback | -0.95..0.95 | 0.3 | Flanger, Phaser, Echo: how much comes round again. For Echo, how many repeats
pedal1.freq | 50..8000 log | 700 | Phaser: the middle of its movement, in Hz
pedal1.high | -18..18 | 0 | Tone, Overdrive: above 5000 Hz, in dB
pedal1.high_cut | 500..20000 log | 20000 | Overdrive, Tube, Room, Echo, Flanger: takes out what is above, in Hz. 20000 is off
pedal1.kind | word | Overdrive | Overdrive, Tube, Chorus, Flanger, Phaser, Room, Echo, Gate, Tone (an equalizer), Compressor or Wobble. Each uses only some of the settings, named in their descriptions
pedal1.level | -60..24 | 0 | Volume of the pedal in dB. -60 is off
pedal1.low | -18..18 | 0 | Tone, Overdrive: below 200 Hz, in dB
pedal1.low_cut | 20..2000 log | 20 | Overdrive, Tube, Room, Echo: takes out what is below, in Hz. 20 is off
pedal1.middle | -18..18 | 0 | Tone, Overdrive: around 600 Hz, in dB. Below 0 is hollow
pedal1.mix | 0..1 | 0.5 | Chorus, Flanger, Phaser, Room, Echo: how much of it
pedal1.on | true/false | false | The switch of the pedal
pedal1.pitch | 0..100 | 0 | Wobble: of the pitch, in cents. 100 is a semitone
pedal1.rate | 0.02..20 log | 0.8 | Chorus, Flanger, Phaser, Wobble: speed in Hz
pedal1.ratio | 1..20 | 4 | Compressor: how strongly. 4 lets a quarter of what is above through
pedal1.release | 0.005..4 log | 0.12 | Gate, Compressor: how fast it closes or lets go, in seconds
pedal1.shake | 0..1 | 0 | Wobble: of the volume
pedal1.swing | 0..1 | 0 | Wobble: from left to right
pedal1.threshold | -80..0 | -40 | Gate: silent below this volume, in dB. Compressor: holds down what is above
pedal1.time | 0.01..1 log | 0.3 | Echo: seconds between the repeats
pedal1.treble | -18..18 | 0 | Tone, Overdrive: around 1800 Hz, in dB
quality | word | Twice | Plain, Twice, Four or Eight: how much finer than the song the distortion is worked out. More is cleaner in the treble and takes more computer power. Twice and more make the sound 31 to 55 samples late, which the app evens out

sliders: Eight sliders for the tone of the result. Write sliders.name of the setting
sliders.b1 | -18..18 | 0 | 60 Hz, in dB
sliders.b2 | -18..18 | 0 | 125 Hz, in dB
sliders.b3 | -18..18 | 0 | 250 Hz, in dB
sliders.b4 | -18..18 | 0 | 500 Hz, in dB
sliders.b5 | -18..18 | 0 | 1000 Hz, in dB
sliders.b6 | -18..18 | 0 | 2000 Hz, in dB
sliders.b7 | -18..18 | 0 | 4000 Hz, in dB
sliders.b8 | -18..18 | 0 | 8000 Hz, in dB
sliders.on | true/false | false | Switches the eight sliders on or off
