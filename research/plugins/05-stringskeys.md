## StringsKeys
Played strings, keys, winds and organs, with playing styles, body, pickup, amplifier and turning speaker. Choose `engine` first; then only the settings of that engine matter, plus those of the amplifier and so on.
FL Studio: FL Slayer (guitars and amplifiers), Sakura (strings), FL Keys (pianos). Slayer cabinet = amp.cabinet, its Drive = amp.drive, Damp = struck.damping or play.mute; Sakura Str decay = string.decay

accent | 0..1 | 0.3 | How much louder accented steps of a pattern are
attack | 0.001..8 log | 0.001 | Fade-in of each note on top of the instrument's own, in seconds
decay | 0.005..20 log | 2 | Time to fall to 'sustain', in seconds
drive_character | word | Clean | How the amplifier distorts: Clean, Warm, Vintage or Aggressive
engine | word | Struck | What makes the sound: Struck (pianos, guitars, basses, harps, mallets, from measurements, see struck.body), Held (bowed, blown and sung, from measurements, see held.body), Organ (see organ.bar_8 and so on) or String (a string worked out from scratch, see string.decay and so on)
filter_character | word | Clean | How the pickup and the wah are worked out: Clean, Warm, Vintage or Aggressive
glide | 0..4 | 0 | Time to slide from one note to the next, in seconds
glide_always | true/false | false | Slide between all notes, instead of only between those that overlap
glide_by_distance | 0..1 | 0 | Makes 'glide' the time for an octave: 0 takes the same time for every distance, 1 longer for wider ones
glide_touch | 0..1 | 0 | How much faster hard notes slide than soft ones
key_even | 0..1 | 0 | Lets high keys ring as long as low ones. 0 is natural
key_mistune | 0..100 | 0 | Puts every key out of tune by up to this many cents, always the same for the same key
key_soften | 0..1 | 0 | Makes high keys quieter, so that melodies do not pierce. 1 is 12 dB less four octaves up
key_spread | 0..1 | 0 | Puts low keys on the left and high keys on the right, as they sound to a pianist
key_stretch | -50..50 | 0 | Tunes the highest key this many cents higher and the lowest that much lower, as piano tuners do. 0 is exact
length | 0.05..1 | 1 | How much of its written length each note sounds
level | -36..24 | 0 | Volume of the whole, in dB, after the amplifier and the effects. What a link adds to it comes before the amplifier and drives it
pattern.1 | word | - | One of the 16 step patterns, pattern.1 to pattern.16, as text with 1 to 64 steps, such as '0! - 0:0.25@0.6 12~'. A step is semitones from the held notes or - for a rest; then ~ slides into the next step, ! is an accent, ^2 sweeps up over 2 steps of the song and v0.5 down over half a step, /-1 bends down a semitone by its end, :0.25 how much of the step sounds (0.5 otherwise), @0.5 how loud it is. With line.mode Pattern held chords are strummed in its rhythm; with Arp the notes are picked one after another, and with play.style Guitar that is every string of the chord
pedal | 0..1 | 0 | The sustain pedal: from 0.5 on it is down, and notes ring on until it comes up. Automate it
sustain | 0..1 | 1 | What is left while the note is held. 1 leaves the instrument as it is
sweep_pitch | 0..24 | 0 | How far a note's own sweep moves the pitch, in semitones. For whammy bar dives
sweep_round | 0..2 | 0 | Makes each sweep go and come back. 0 is one way only
tone_character | word | Clean | How the sound of each note is worked out: Clean, Warm, Vintage or Aggressive. 'character' sets all three
tune | -36..36 | 0 | Pitch of everything, in semitones. 0.01 is a cent, 12 an octave
velocity | 0..1 | 1 | How much softer notes are also quieter. 1 is as on the real instrument, 0 makes all equally loud
vibrato | 0..100 | 0 | Wavers the pitch by this many cents, as a finger on a string does
vibrato_delay | 0..4 | 0.35 | Seconds until it comes in
vibrato_rate | 0.1..15 | 5.2 | Speed of that in Hz
voices | 1..32 | 24 | How many notes can sound at once. The oldest gives way. Whole numbers
voicing | word | Poly | Poly (chords), Mono (one note at a time, each with a new start) or Legato (one at a time, overlapping notes flow into each other, as hammer-ons do)
effects | list | - | effects inside the instrument, a list like that of a mixer insert: [{"id":1,"on":true,"effect":{"Chorus":{"chorus_mix":0.3}}}]. Not Limiter or Duck

amp: The amplifier and its loudspeaker. Write amp.on and so on
amp.bass | -18..18 | 0 | Below 200 Hz, in dB
amp.cabinet | word | Open1 | The loudspeaker box: Off, Tiny, Open1, Open2, Closed4 (rock), Bass8, Bass15 or Horn
amp.drive | 0..60 | 12 | How far the first stage is driven, in dB. The volume stays about the same
amp.fx_before | 0..8 | 0 | How many of the effects come before the amplifier. The rest comes after. Whole numbers
amp.gate | -80..-20 | -80 | Mutes everything quieter than this many dB before the distortion (noise gate), for tight stops. -80 is off
amp.howl | 0..1 | 0 | Feedback: held notes begin to howl, as when a guitarist stands close to a loud amplifier
amp.howl_overtone | 1..8 | 2 | Which overtone howls. 2 is the octave, 3 a fifth above that. Whole numbers
amp.howl_rise | 0.05..6 log | 1 | Seconds until the howl has grown
amp.kind | word | Glass | Glass (clean), Tweed (warm), Stack (classic rock), Lead (singing), Modern (tight and heavy), Bass, Solid (transistor), Fuzz or Radio
amp.level | -24..12 | 0 | Volume after it, in dB
amp.microphone | 0..1 | 0.3 | Where the microphone stands: 0 is the middle of the speaker, bright, 1 its edge, dark
amp.middle | -18..18 | 0 | Around 1000 Hz, in dB
amp.on | true/false | false | Whether there is an amplifier
amp.power | 0..24 | 0 | How far the last stage is driven too, in dB
amp.presence | 0..12 | 0 | More edge around 4000 Hz from the last stage, in dB
amp.sag | 0..1 | 0 | The supply gives way under loud notes, which squeezes them and then lets them bloom
amp.treble | -18..18 | 0 | Above 2500 Hz, in dB

body: The wooden or metal body that all notes shake. Write body.shape and so on
body.mix | 0..1 | 0 | How much of the sound comes from the body. The measured instruments already have theirs, so 0 is right for them
body.ring | 0.1..8 log | 1 | How long the resonances ring. 1 is as given
body.shape | word | Large | Own (body1 to body8), Large, Small or Classical guitar, Violin, Cello, Upright (double bass), Board (a piano's soundboard), Drum (banjo skin), Gourd or Tin (metal cone)
body.size | 0.4..2.5 log | 1 | Size of the body: 2 is twice as large and an octave deeper

body1: Resonance 1 of 8, up to body8, for body.shape Own. Write body1.hz and so on. At first they are those of Large
body1.hz | 20..12000 log | 200 | Its frequency in Hz
body1.level | -36..12 | 0 | Its volume in dB
body1.on | true/false | true | Whether it resonates
body1.ring | 0.002..8 log | 0.1 | Seconds until it has faded by 60 dB. Long ones sing

held: Engine Held: the measured instruments that are bowed, blown or sung. Write held.body and so on
held.accent | 0..1 | 0 | Starts louder and then settles, for short and marked notes
held.attack | 0.1..20 log | 1 | How slowly the note starts. 1 is the real instrument, 4 four times as slow
held.body | body name | violins | See body of Held above
held.breath | 0..6 | 1 | Noise of the breath or the bow. 1 is the real instrument
held.chiff | 0..6 | 1 | Extra noise at the start of each note
held.drive | 0..1 | 0 | Distortion
held.dynamics | 0..1 | 0.5 | How hard it is played, on top of the velocity: soft and round to loud and bright. For choirs, from oo to ah. Automate it for swells
held.growl | 0..1 | 0 | Roughness, as when a saxophone player hums along
held.human | 0..1 | 0.4 | How unsteady the pitch and loudness are
held.level | 0..8 | 1 | Volume. Each preset sets it so that all are about equally loud
held.octave | 0..1 | 0 | The same an octave lower, mixed in
held.players | 1..12 | 1 | How many play together. 1 is a soloist, 8 a section
held.release | 0.02..6 log | 0.2 | Fade-out after the note, in seconds
held.scoop | -12..12 | 0 | Semitones below the note where it starts, sliding up to it. Less than 0 slides down
held.scoop_time | 0.01..1 log | 0.08 | How long that slide takes, in seconds
held.spread | 0..40 | 9 | How far the players are out of tune with each other, in cents
held.swell | 0..8 | 0 | Seconds to grow from soft to loud while the note is held
held.tone | 0..1 | 0.5 | From dull to bright. 0.5 is the real instrument
held.trem_rate | 1..30 | 11 | Speed of that in Hz
held.tremolo | 0..1 | 0 | Quick back and forth of the bow, or flutter of the tongue
held.tune | -24..24 | 0 | Pitch in semitones
held.vib_delay | 0..3 | 0.35 | Seconds until the vibrato comes in
held.vib_rate | 0.5..10 | 5.4 | Speed of the vibrato in Hz
held.vibrato | 0..100 | 12 | How far the pitch wavers, in cents
held.width | 0..1 | 0.7 | How far the players sit left and right

organ: Engine Organ. Write organ.bar_8 and so on
organ.attack | 0.001..1 | 0.005 | Fade-in, in seconds
organ.bar_1 | 0..8 | 0 | Drawbar 1': three octaves above
organ.bar_16 | 0..8 | 8 | Drawbar 16': one octave below the note
organ.bar_1_13 | 0..8 | 0 | Drawbar 1 1/3': two octaves and a fifth above
organ.bar_1_35 | 0..8 | 0 | Drawbar 1 3/5': two octaves and a third above
organ.bar_2 | 0..8 | 0 | Drawbar 2': two octaves above
organ.bar_2_23 | 0..8 | 0 | Drawbar 2 2/3': an octave and a fifth above
organ.bar_4 | 0..8 | 0 | Drawbar 4': one octave above
organ.bar_5 | 0..8 | 8 | Drawbar 5 1/3': a fifth above
organ.bar_8 | 0..8 | 8 | Drawbar 8': the note itself
organ.click | 0..1 | 0.3 | Click of the keys
organ.drive | 0..1 | 0.15 | Growl of the overdriven amplifier
organ.fast | true/false | false | The speaker turns fast instead of slow
organ.fast_rate | 3..10 | 6.6 | Turns per second when fast
organ.level | 0..8 | 1 | Volume. Each preset sets it so that all are about equally loud
organ.perc_decay | 0.05..2 log | 0.35 | How long the ping lasts, in seconds
organ.percussion | 0..1 | 0 | A short ping at the start of each note
organ.release | 0.005..2 log | 0.04 | Fade-out, in seconds
organ.rotor | 0..1 | 0.6 | How much the turning speaker is heard
organ.slow_rate | 0.1..3 | 0.8 | Turns per second when slow
organ.third | true/false | true | The percussion plays the third harmonic instead of the second
organ.tone | 0..1 | 0.7 | From dull to bright
organ.vibrato | 0..1 | 0 | The organ's own vibrato and chorus

pickup: The pickup of an electric instrument, for every engine. Write pickup.coil and so on
pickup.coil | word | None | None, Single (bright, as on many country and funk guitars) or Double (round and strong, as in rock)
pickup.feedback | -0.95..0.95 | 0 | Sends it round again, which rings like a tube
pickup.fixed | true/false | true | The pickup stays where it is while the finger shortens the string, as on a real guitar. Off, it moves along and every key has the same colour
pickup.mix | -1..1 | 0 | How much the position is heard. Above 0 it hollows the sound out as pickups do, below 0 it does the opposite
pickup.position | 0.01..0.5 | 0.12 | Where it sits, as a part of the open string from the bridge. 0.06 is the bridge pickup, 0.25 the neck pickup
pickup.tone | 0..1 | 1 | The tone knob of a guitar: down takes the treble away. Needs a coil

play: How it is played: strumming, chords, tuning, articulations, the noises of the hands, a second player. Write play.style and so on
play.articulation | word | Plain | How notes are played: Plain, Muted (palm on the strings), Dead (no pitch), Harmonic, Slap, Tap, Short, Marked, Tremolo, Swell, SlideIn or Fall
play.chord | word | Keys | What one key plays: Keys (itself), Power, Octave, Major, Minor, Sus2, Sus4, Seven, Major7, Minor7, Add9, Dim or Scale (major or minor, whichever fits the key of play.home)
play.double_level | -60..0 | -60 | Plays every note a second time, as a second guitarist would, in dB. -60 is off
play.double_pitch | 0..50 | 6 | How many cents the second one is out of tune
play.double_time | 0..0.05 | 0.018 | How many seconds the second one is late
play.double_width | 0..1 | 1 | How far the two are apart: 1 is hard left and right
play.fall_by | 0..24 | 7 | Articulation Fall: how many semitones the note drops after it ends
play.fret | 0..12 | 0 | Style Guitar: the lowest fret the hand reaches. 0 is open chords. Whole numbers
play.fret_noise | -60..0 | -60 | Knock of the string on the frets when a note begins, in dB. -60 is off
play.hard_articulation | word | Plain | How notes at least as hard as play.hard_from are played instead
play.hard_from | 0..1 | 1 | From how hard on play.hard_articulation takes over
play.harmonic | 2..8 | 2 | Articulation Harmonic: which one. 2 is at the 12th fret, 3 at the 7th, 4 at the 5th. Whole numbers
play.harmony | -24..24 | 7 | Semitones from the note to a second voice that plays along
play.harmony_level | -60..0 | -60 | Volume of that voice in dB. -60 is off
play.home | 0..11 | 0 | Chord Scale: the major key the song is in. 0 is C, 1 C sharp, 2 D and so on. For a minor key take the one 3 semitones above. Whole numbers
play.human_loud | 0..1 | 0 | Every note differs in strength. 1 is up to 6 dB
play.human_pitch | 0..30 | 0 | Every note is off by up to this many cents
play.human_time | 0..0.05 | 0 | Every note is late by a random part of this many seconds
play.latch | true/false | false | Notes go on after the keys are let go, until the next ones begin
play.mute | 0..1 | 0.5 | Articulation Muted: how firmly the palm lies on the strings
play.one_per_string | true/false | false | A string sounds one note at a time, so a new note on it stops the last. Style Guitar always works like this
play.pick_noise | -60..0 | -60 | Extra click of the pick or finger, in dB. -60 is off
play.release_noise | -60..0 | -60 | Noise when a note is let go: a finger, a damper or a key, in dB. -60 is off
play.slide_from | -12..12 | -3 | Articulation SlideIn: semitones from the note where the slide begins
play.slide_noise | -60..0 | -60 | Squeak of the finger while a note slides, in dB. -60 is off
play.stroke | word | Down | Strum: Down (from the low string), Up, or Alternate. In a pattern, Alternate goes down on even steps and up on odd ones
play.strum | 0..0.25 | 0.018 | Seconds from one string to the next
play.strum_even | -1..1 | 0 | Above 0 the strum slows down towards its end, below 0 it speeds up
play.style | word | AsPlayed | AsPlayed (notes as they are written), Strum (notes that begin together are strummed) or Guitar (a chord is laid over the strings of 'tuning' as a guitarist holds it, then strummed)
play.swell_time | 0.05..8 log | 0.6 | Articulation Swell: seconds until it is loud
play.switch_key | 0..115 | 0 | The first of the keys that choose the articulation. Whole numbers
play.switches | true/false | false | Keys choose the articulation: the 12 keys from play.switch_key up are Plain, Muted, Dead and so on in this order, and make no sound themselves
play.tremolo_rate | 2..25 | 11 | Articulation Tremolo: strokes per second
play.tuning | word | Guitar | The open strings: Guitar, DropD, HalfDown, OpenG, Seven, Baritone, Bass, Bass5, Ukulele, Banjo, Mandolin, Sitar, Violin or Cello
play.up_softer | 0..1 | 0.25 | How much quieter strokes upwards are. They also leave out the two lowest strings of a chord with five or more

rotary: A turning speaker, after the amplifier. Write rotary.on and so on
rotary.depth | 0..1 | 0.7 | How much the turning is heard
rotary.fast | true/false | false | Turns fast instead of slowly
rotary.fast_rate | 3..10 | 6.6 | Turns per second when fast
rotary.mix | 0..1 | 1 | How much of the turning sound against the plain one
rotary.on | true/false | false | Whether the sound goes through it
rotary.ramp | 0.05..8 log | 1.2 | Seconds it takes to change speed. The low half takes three times as long
rotary.slow_rate | 0.1..3 | 0.8 | Turns per second when slow
rotary.speed | 0..1 | 0 | 0 leaves it to rotary.fast, 1 is fast. Above 0.5 counts as fast, so that it can be automated
rotary.split | 200..3000 log | 800 | Below this frequency in Hz the sound comes from the slow-moving low half
rotary.width | 0..1 | 0.8 | How far apart the microphones stand

string: Engine String: two strings worked out from scratch. Write string.decay and so on
string.apart | 0..1 | 0 | Puts the first string on the left and the second on the right
string.at | 0.01..0.5 | 0.18 | Where it is plucked, as a part of its length. Near 0 is thin and nasal, 0.5 hollow
string.buzz | 0..1 | 0 | The string hits the frets, or a buzzing bridge as on a sitar
string.couple | 0..1 | 0 | How much the two strings shake each other through the bridge
string.decay | 0.02..60 log | 4 | Seconds until the first string has faded by 60 dB, on C5. Lower keys ring longer and higher ones shorter unless key_even is up
string.decay_2 | 0.02..60 log | 4 | Decay of the second string, in seconds
string.detune_2 | -100..100 | 4 | Cents by which the second string is out of tune, which makes it beat
string.high_cut | 30..20000 log | 4500 | Takes the treble above this frequency in Hz out of what drives the string: a soft thumb is low, a hard pick high
string.high_cut_attack | 0.001..8 log | 0.001 | The rise of that envelope, in seconds
string.high_cut_decay | 0.005..12 log | 0.2 | Its fall, in seconds
string.high_cut_env | -8..8 | 0 | How far an envelope moves that frequency, in octaves
string.high_cut_ring | 0..1 | 0 | Emphasis at that frequency
string.high_cut_sustain | 0..1 | 0 | What is left of it while the note is held
string.high_cut_velocity | 0..6 | 1.5 | How much softer notes lower that frequency, in octaves
string.high_decay | 0.01..30 log | 0.7 | The same for its high overtones, at the frequency of string.high_from. Shorter is duller, like nylon
string.high_decay_2 | 0.01..30 log | 0.7 | The same for its high overtones
string.high_from | 500..12000 log | 4000 | The frequency in Hz that string.high_decay speaks of
string.level | -36..12 | 0 | Volume of the string, in dB
string.low_cut | 20..8000 log | 20 | Takes everything below this frequency in Hz out of what drives the string
string.low_cut_ring | 0..1 | 0 | Emphasis at that frequency
string.mix | 0..1 | 0 | 0 is only the first string, 1 only the second
string.noise | -60..6 | -60 | Noise that drives the string in dB: a bow, breath or brush. -60 is off
string.noise_rate | 50..20000 log | 20000 | How fast that noise changes, in Hz. Low is a grainy rattle
string.odd | true/false | false | The first string has only odd overtones, which is hollow, like a clarinet or a closed pipe
string.odd_2 | true/false | false | The same for the second string
string.pluck | -60..6 | 0 | Strength of the pluck in dB: a sharp push. -60 is off
string.push_attack | 0.0005..8 log | 0.001 | Fade-in of the noise, in seconds
string.push_decay | 0.001..8 log | 0.03 | Its fall to string.push_sustain, in seconds
string.push_drive | 0..36 | 0 | Distortion of what drives the string, in dB
string.push_sustain | 0..1 | 0 | What is left of the noise while the note is held. Above 0 the string is bowed or blown
string.ratio_2 | 0.25..4 log | 1 | Pitch of the second string as a multiple of the first. 2 is an octave above
string.release | 0.005..12 log | 0.12 | Seconds until it is silent after the note
string.steep | 0..1 | 0 | How abruptly the overtones above that die
string.stiff | 0..200 | 0 | How many cents sharp the tenth overtone is, because the string is stiff. A piano has about 10 to 40, bells far more
string.tension | 0..100 | 0 | How many cents sharp a hard note begins, because the string is stretched

struck: Engine Struck: the measured instruments that are hit or plucked. Write struck.body and so on
struck.amp | 0..1 | 0 | Sound through a guitar amplifier's speaker, which takes off the harsh top
struck.attack | 0..1 | 0 | Extra fade-in, in seconds, which hides the hit
struck.bend | -24..24 | 0 | Semitones above the note where it starts, sliding to it. For drums, tabla and sitar
struck.bend_time | 0.005..1 log | 0.05 | How long that slide takes, in seconds
struck.body | body name | grand | See body of Struck above
struck.damping | 0..1 | 0 | Takes the ring out of the high overtones first, like a hand or felt on the strings
struck.detune | 0..50 | 0 | Two strings for every note, out of tune by this many cents
struck.drive | 0..1 | 0 | Amplifier distortion
struck.human | 0..1 | 0.3 | How much each hit differs a little from the last
struck.knock | 0..4 | 1 | Noise of the hammer, pick, stick or finger. 1 is the real instrument
struck.let_ring | true/false | false | Ring on after the note ends, as drums and bells do
struck.level | 0..8 | 1 | Volume. Each preset sets it so that all are about equally loud
struck.octave | 0..1 | 0 | A second string one octave higher, as on a 12-string guitar
struck.position | 0..0.5 | 0 | Where it is hit or plucked: near 0 is thin, 0.5 hollow. Exactly 0 is where the real one is
struck.release | 0.01..6 log | 0.18 | How fast it stops after the note, in seconds
struck.ring | 0.05..6 log | 1 | How long it rings. 1 is the real instrument, 2 twice as long
struck.roll | 0..30 | 0 | Hits again this many times a second while the note is held: drum rolls, mandolin tremolo. 0 is off
struck.stretch | -0.3..0.3 | 0 | Moves the overtones apart or together: towards bells and gongs
struck.tone | 0..1 | 0.5 | From dull to bright. 0.5 is the real instrument
struck.trem_depth | 0..1 | 0 | Swings the sound left and right, as on electric pianos and vibraphones
struck.trem_rate | 0.5..12 | 5 | Speed of that swing in Hz
struck.tune | -24..24 | 0 | Pitch in semitones
struck.velocity | 0..1 | 0.7 | How much softer notes are also duller
struck.vib_rate | 0.5..12 | 5 | Speed of the vibrato in Hz
struck.vibrato | 0..100 | 0 | Bends the pitch up and down by this many cents
struck.wah | 0..1 | 0 | A filter that opens with every note, as in funk
struck.width | 0..1 | 0.5 | How far the sound spreads left and right

sympathy: Strings that ring along. Write sympathy.level and so on
sympathy.bright | 0..1 | 0.5 | From dull to bright
sympathy.decay | 0.1..20 log | 3 | How long they ring, in seconds
sympathy.level | -60..6 | -60 | How loud they are, in dB. -60 is off
sympathy.strings | word | Notes | Notes (all twelve, as in a piano with the pedal down) or Open (the open strings of play.tuning)
sympathy.with_pedal | true/false | false | Only while the pedal is down, as in a piano

talk: A talk box and a ring modulator, before the amplifier. Write talk.on and so on
talk.mouth | 0..1 | 0 | How much a mouth shapes the sound (talk box)
talk.on | true/false | false | Whether they work
talk.ring | 0..1 | 0 | How much the sound is multiplied with a tone (ring modulation), for bells and robots
talk.ring_hz | 1..6000 log | 440 | The pitch of that tone in Hz
talk.vowel | 0..1 | 0 | From A over E, I and O to U. Link a wobble or automate it to make it talk

wah: The wah pedal, before the amplifier. Write wah.on and so on
wah.mix | 0..1 | 1 | How much of the filtered sound against the unfiltered
wah.on | true/false | false | Whether it filters
wah.position | 0..1 | 0.3 | Where the foot stands: 0 is 350 Hz, 1 is 2500 Hz. Automate it, or link a wobble to it
wah.rate | 0.05..12 log | 2 | Speed of that wobble in Hz
wah.sharp | 0..1 | 0.5 | How narrow the peak is
wah.touch | -1..1 | 0 | How far loud playing opens it, or below 0 closes it (auto-wah)
wah.wave | 0..1 | 0 | How far a wobble moves it

Arpeggiator and step pattern (leave out when you write the notes yourself):
line.mode | word | Notes | Notes (your notes), Pattern (a held note plays the step pattern, moved to its pitch) or Arp (the held notes one after another, in the rhythm of the pattern)
line.octaves | 1..4 | 1 | Arp: over how many octaves it runs. Whole numbers
line.order | word | Up | Arp: Up, Down, UpDown, DownUp, Twice (up and down, with the ends twice), Played or Random
line.own_tempo | 0..240 | 0 | Tempo of its own in BPM. Below 40 it follows the song
line.pick | true/false | false | Pattern: the key chooses the pattern instead of its pitch. C3 is pattern 1, the next key pattern 2
line.slot | 1..16 | 1 | Which of the 16 patterns plays. Whole numbers
line.speed | word | S16 | Length of a step: S32, T16, S16, T8, S8, D8, S4, S2 or S1. T is a triplet, D dotted, S1 a bar
line.swing | 0..1 | 0 | Holds back every second step
