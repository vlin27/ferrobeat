# A. Plain instruments

In a channel: `"instrument":{"Synth":{"wave_a":"Saw","cutoff":900}}`. Write only what differs from the value when left out.

## Synth
Two waves, a filter, an envelope and a wobble (LFO). For subs, 808s, leads, pads, plucks, risers.
FL Studio: 3x Osc, MiniSynth, SimSynth, Wasp. 3x Osc oscillator shape = wave_a, wave_b; coarse pitch = semi_b; fine pitch = detune; filter cutoff and resonance = cutoff, resonance; volume envelope = attack, decay, sustain, release; unison = unison, spread.

attack | 0.001..4 | 0.004 | Fade-in, in seconds
cutoff | 30..18000 log | 2500 | Filter frequency in Hz
decay | 0.01..4 log | 0.25 | Time to fall to the sustain level, in seconds
detune | 0..100 | 9 | How far the two oscillators are out of tune, in cents
drive | 0..1 | 0 | Saturation inside the voice. Makes a sine bass audible on small speakers
env_amount | 0..6 | 1.5 | How far the filter opens at the start of a note, in octaves
env_decay | 0.01..4 log | 0.25 | How fast the filter closes again, in seconds
filter | word | Low | Low, Band, High or Notch
key_track | 0..1 | 0 | How much the filter follows the note
lfo_cutoff | 0..5 | 0 | Wobble of the filter, in octaves. 2 to 4 with lfo_sync is a wobble bass
lfo_pitch | 0..12 | 0 | Wobble of the pitch, in semitones. 0.2 is gentle vibrato
lfo_rate | 0.05..30 log | 5 | Speed of the wobble in Hz
lfo_steps | 0.5..64 log | 4 | Length of one wobble in steps, when lfo_sync is on
lfo_sync | true/false | false | Time the wobble by lfo_steps, in step with the song, instead of lfo_rate
lfo_volume | 0..1 | 0 | Wobble of the volume
lfo_wave | word | Sine | Motion of the slow wobble: Sine, Triangle, Saw or Square
mix | 0..1 | 0.5 | Balance of the oscillators: 0 only the first, 1 only the second
noise | 0..1 | 0 | White noise
pitch_amount | -48..48 | 0 | Semitones above the note where it starts, sliding down to it. For punch and zaps
pitch_decay | 0.005..4 log | 0.06 | How fast that slide is, in seconds
pulse | 0.05..0.95 | 0.5 | Width of the square wave. 0.5 is even, further out is thinner
release | 0.005..6 log | 0.15 | Fade-out after the note, in seconds
resonance | 0..1 | 0.2 | Emphasis at the filter frequency
semi_b | -24..24 | 0 | Pitch of the second oscillator against the first, in semitones
spread | 0..100 | 18 | How far the unison copies are out of tune, in cents
steep | true/false | false | Filter twice as steeply, 24 dB per octave
sub | 0..1 | 0 | Sine wave one octave down
sustain | 0..1 | 0.6 | Level while the note is held
unison | 1..8 | 1 | Copies of each oscillator, for a wide, thick sound. 7 is a supersaw
vel_cutoff | 0..4 | 0 | How much softer notes close the filter, in octaves
wave_a | word | Saw | First oscillator: Sine, Triangle, Saw or Square
wave_b | word | Saw | Second oscillator: Sine, Triangle, Saw or Square
width | 0..1 | 0.7 | How far the unison copies spread left and right

## Fm
One sine bends another. For bells, electric pianos, log drums, metallic basses.
FL Studio: Fruity DX10, or Sytrus used as FM. DX10 Mod 1 coarse = ratio_a, Mod 1 init = amount_a, Mod 1 decay = decay_a, Mod 1 sustain = sustain_a. Mod 2 is the same with _b.

amount_a | 0..12 | 1.5 | How strongly A bends the sound: more is brighter
amount_b | 0..12 | 0 | How strongly B bends the sound
attack | 0.001..4 | 0.002 | Fade-in, in seconds
decay | 0.01..10 log | 1.2 | Time to fall to the sustain level, in seconds
decay_a | 0.01..8 log | 0.5 | How fast A fades, in seconds
decay_b | 0.01..8 log | 0.08 | How fast B fades, in seconds
detune | 0..50 | 0 | A second copy out of tune by this many cents, one on each side
feedback | 0..1 | 0 | B bends itself, towards a saw wave and then noise
lfo_pitch | 0..2 | 0 | Vibrato in semitones
lfo_rate | 0.05..30 log | 5 | Speed of the wobble in Hz
lfo_volume | 0..1 | 0 | Tremolo, swinging left and right when detune is used
ratio_a | 0.25..16 | 1 | Pitch of modulator A as a multiple of the note. Whole numbers sound tuned, others like bells
ratio_b | 0.25..16 | 14 | Pitch of modulator B as a multiple of the note
release | 0.005..6 log | 0.25 | Fade-out after the note, in seconds
stack | true/false | false | Let B bend A, which bends the sound. Otherwise A and B both bend the sound directly
sustain | 0..1 | 0 | Level while the note is held
sustain_a | 0..1 | 0.2 | What is left of A while the note is held
sustain_b | 0..1 | 0 | What is left of B while the note is held
velocity | 0..1 | 0.6 | How much softer notes are also duller

## Pluck
A plucked string: simple guitars, harps, kotos.
FL Studio: Plucked!. Decay = decay, Color = bright.

body | 0..1 | 0.3 | Resonance of a wooden body
bright | 0..1 | 0.5 | From soft nylon to bright steel
decay | 0.05..12 log | 2.5 | How long the string rings, in seconds
drive | 0..1 | 0 | Amplifier distortion
noise | 0..1 | 0 | Sound of the pick or finger
position | 0.02..0.5 | 0.2 | Where it is plucked. Near 0 is thin and nasal, 0.5 is hollow
release | 0.005..4 log | 0.12 | How fast it is muted after the note, in seconds

## Drum
One generated drum. Play it on key 60. The value when left out for decay is 0.35, which is far too long for a hat, so always give decay. Good lengths: Kick 0.25 to 0.4, Snare 0.15 to 0.25, Clap 0.2, Hat 0.03 to 0.06, OpenHat 0.25 to 0.4 with metal 0.4, Ride 0.9 with metal 0.8, Crash 1.4 with metal 0.4, Tom 0.3, Conga 0.18, Rim 0.03, Snap 0.12, Cowbell 0.25, Shaker 0.06, Vinyl 1.
FL Studio: BassDrum, Fruit Kick, Drumaxx, Drumpad. Fruit Kick decay = decay, its frequency fall = punch, its click = tone; BassDrum drive = drive.

decay | 0.01..3 log | 0.35 | How long it rings, in seconds
drive | 0..1 | 0 | Distortion, for hard and lo-fi drums
kind | word | Kick | Kick, Snare, Clap, Hat, OpenHat, Ride, Crash, Tom, Conga, Rim, Snap, Cowbell, Shaker or Vinyl
metal | 0..1 | 0 | Hats and cymbals: from noise to the ringing metal of an 808
punch | 0..1 | 0.5 | Kick, snare and toms: how far the pitch drops at the start. 0 is a round 808, 1 a hard techno kick
tone | 0..1 | 0.5 | From dull to bright
tune | -24..24 | 0 | Pitch in semitones. Notes above or below C5 change it too

## Struck
Real things that are hit or plucked: pianos, guitars, basses, mallets, bells, acoustic drums. Give `level` from part 3, so that sounds are equally loud. Drums and cymbals need `"let_ring":true`.
FL Studio: FL Keys, or DirectWave with real pianos, guitars, mallets and drums. FL Keys Hardness and Muffle = tone and damping, Tremolo = trem_depth, Overdrive = drive.

amp | 0..1 | 0 | Sound through a guitar amplifier's speaker, which takes off the harsh top
attack | 0..1 | 0 | Extra fade-in, in seconds, which hides the hit
bend | -24..24 | 0 | Semitones above the note where it starts, sliding to it. For drums, tabla and sitar
bend_time | 0.005..1 log | 0.05 | How long that slide takes, in seconds
body | body name | grand | What is hit or plucked.
damping | 0..1 | 0 | Takes the ring out of the high overtones first, like a hand or felt on the strings
detune | 0..50 | 0 | Two strings for every note, out of tune by this many cents
drive | 0..1 | 0 | Amplifier distortion
human | 0..1 | 0.3 | How much each hit differs a little from the last
knock | 0..4 | 1 | Noise of the hammer, pick, stick or finger. 1 is the real instrument
let_ring | true/false | false | Ring on after the note ends, as drums and bells do
level | 0..8 | 1 | Volume. Each preset sets it so that all are about equally loud
octave | 0..1 | 0 | A second string one octave higher, as on a 12-string guitar
position | 0..0.5 | 0 | Where it is hit or plucked: near 0 is thin, 0.5 hollow. Exactly 0 is where the real one is
release | 0.01..6 log | 0.18 | How fast it stops after the note, in seconds
ring | 0.05..6 log | 1 | How long it rings. 1 is the real instrument, 2 twice as long
roll | 0..30 | 0 | Hits again this many times a second while the note is held: drum rolls, mandolin tremolo. 0 is off
stretch | -0.3..0.3 | 0 | Moves the overtones apart or together: towards bells and gongs
tone | 0..1 | 0.5 | From dull to bright. 0.5 is the real instrument
trem_depth | 0..1 | 0 | Swings the sound left and right, as on electric pianos and vibraphones
trem_rate | 0.5..12 | 5 | Speed of that swing in Hz
tune | -24..24 | 0 | Pitch in semitones
velocity | 0..1 | 0.7 | How much softer notes are also duller
vib_rate | 0.5..12 | 5 | Speed of the vibrato in Hz
vibrato | 0..100 | 0 | Bends the pitch up and down by this many cents
wah | 0..1 | 0 | A filter that opens with every note, as in funk
width | 0..1 | 0.5 | How far the sound spreads left and right

body is one of: grand, grand2, upright, cp80, wurli, pianet, rhodes, harpsichord, lute_stop, nylon, steel, eguitar, jazz, ukulele, banjo, bass, pick_bass, upright_bass, harp, folk_harp, strumstick, zither, sitar, kalimba, mbira, marimba, vibes, vibes_hard, xylophone, glock, bells, balafon, chimes, pan, hang, timpani, pizz_violins, pizz_violas, pizz_cellos, spic_violins, spic_violas, spic_cellos, jazz_kick, jazz_snare, rimshot, cross_stick, jazz_tom_low, jazz_tom_high, jazz_crash, jazz_ride, ride_bell, jazz_hat, jazz_hat_open, jazz_hat_pedal, rock_kick, rock_snare, rock_hat, rock_hat_open, rock_crash, rock_ride, china, rock_tom_1, rock_tom_2, rock_tom_3, rock_tom_4, castanets, maracas, egg_shaker, darbuka_doum, darbuka_tek, conga_muted, bass_drum, field_snare, conga, tumba, bongo_high, bongo_low, frame_drum, tom_mallet, cajon, cajon_slap, claps, solo_clap, claves, cowbell, agogo_high, agogo_low, guiro, shaker, cabasa, woodblock, vibraslap, sleigh_bells, gong, triangle, tambourine, sus_cymbal, clash, finger_cymbals, bell_tree, anvil, slit_drum, ocean_drum, strings_short, strings_pizz

## Held
Real things that are bowed, blown or sung. The choir is an instrument sound without words, so it is allowed in an instrumental.
FL Studio: DirectWave or Soundfont Player with strings, brass, woodwind, choir.

accent | 0..1 | 0 | Starts louder and then settles, for short and marked notes
attack | 0.1..20 log | 1 | How slowly the note starts. 1 is the real instrument, 4 four times as slow
body | body name | violins | What is bowed, blown or sung.
breath | 0..6 | 1 | Noise of the breath or the bow. 1 is the real instrument
chiff | 0..6 | 1 | Extra noise at the start of each note
drive | 0..1 | 0 | Distortion
dynamics | 0..1 | 0.5 | How hard it is played, on top of the velocity: soft and round to loud and bright. For choirs, from oo to ah. Automate it for swells
growl | 0..1 | 0 | Roughness, as when a saxophone player hums along
human | 0..1 | 0.4 | How unsteady the pitch and loudness are
level | 0..8 | 1 | Volume. Each preset sets it so that all are about equally loud
octave | 0..1 | 0 | The same an octave lower, mixed in
players | 1..12 | 1 | How many play together. 1 is a soloist, 8 a section
release | 0.02..6 log | 0.2 | Fade-out after the note, in seconds
scoop | -12..12 | 0 | Semitones below the note where it starts, sliding up to it. Less than 0 slides down
scoop_time | 0.01..1 log | 0.08 | How long that slide takes, in seconds
spread | 0..40 | 9 | How far the players are out of tune with each other, in cents
swell | 0..8 | 0 | Seconds to grow from soft to loud while the note is held
tone | 0..1 | 0.5 | From dull to bright. 0.5 is the real instrument
trem_rate | 1..30 | 11 | Speed of that in Hz
tremolo | 0..1 | 0 | Quick back and forth of the bow, or flutter of the tongue
tune | -24..24 | 0 | Pitch in semitones
vib_delay | 0..3 | 0.35 | Seconds until the vibrato comes in
vib_rate | 0.5..10 | 5.4 | Speed of the vibrato in Hz
vibrato | 0..100 | 12 | How far the pitch wavers, in cents
width | 0..1 | 0.7 | How far the players sit left and right

body is one of: violin, violins, violas, cellos, basses, erhu, trumpet, trumpet_mute, trumpet_harmon, trombone, horn, horn_mute, tuba, flute, piccolo, oboe, clarinet, bassoon, tenor_sax, soprano_sax, alto_sax, bari_sax, recorder, ocarina, harmonica, accordion, bagpipe, organ_full, organ_soft, organ_small, shehnai, strings, brass, woodwinds, choir, choir_high, choir_low

## Organ
A tone wheel organ with a turning speaker.
FL Studio: Sytrus: Hammond; Harmless: Hammond Organ.

attack | 0.001..1 | 0.005 | Fade-in, in seconds
bar_1 | 0..8 | 0 | Drawbar 1': three octaves above
bar_16 | 0..8 | 8 | Drawbar 16': one octave below the note
bar_1_13 | 0..8 | 0 | Drawbar 1 1/3': two octaves and a fifth above
bar_1_35 | 0..8 | 0 | Drawbar 1 3/5': two octaves and a third above
bar_2 | 0..8 | 0 | Drawbar 2': two octaves above
bar_2_23 | 0..8 | 0 | Drawbar 2 2/3': an octave and a fifth above
bar_4 | 0..8 | 0 | Drawbar 4': one octave above
bar_5 | 0..8 | 8 | Drawbar 5 1/3': a fifth above
bar_8 | 0..8 | 8 | Drawbar 8': the note itself
click | 0..1 | 0.3 | Click of the keys
drive | 0..1 | 0.15 | Growl of the overdriven amplifier
fast | true/false | false | The speaker turns fast instead of slow
fast_rate | 3..10 | 6.6 | Turns per second when fast
level | 0..8 | 1 | Volume. Each preset sets it so that all are about equally loud
perc_decay | 0.05..2 log | 0.35 | How long the ping lasts, in seconds
percussion | 0..1 | 0 | A short ping at the start of each note
release | 0.005..2 log | 0.04 | Fade-out, in seconds
rotor | 0..1 | 0.6 | How much the turning speaker is heard
slow_rate | 0.1..3 | 0.8 | Turns per second when slow
third | true/false | true | The percussion plays the third harmonic instead of the second
tone | 0..1 | 0.7 | From dull to bright
vibrato | 0..1 | 0 | The organ's own vibrato and chorus
