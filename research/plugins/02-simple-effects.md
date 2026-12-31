# C. Plain effects

An effect sits in a mixer insert: `"fx":[{"id":1,"on":true,"effect":{"Comp":{"threshold":-20,"ratio":4}}}]`. They run in the order of the list. Give each a different id. An effect with nothing changed is `{"Eq":{}}`.

## Eq
Bass, middle and treble
FL Studio: Fruity 7 Band EQ, simple use

low | -18..18 | 0 | Bass in dB, below about 150 Hz
mid | -18..18 | 0 | Middle in dB
mid_freq | 100..10000 log | 1000 | Where the middle band sits, in Hz
high | -18..18 | 0 | Treble in dB, above about 5 kHz

## Bands
Seven free bands
FL Studio: Fruity Parametric EQ 2. Its band type, frequency, level and width = band3, band3_freq, band3_gain, band3_q

band1 | word | Off | What band 1 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut
band2 | word | LowShelf | What band 2 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut
band3 | word | Bell | What band 3 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut
band4 | word | Bell | What band 4 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut
band5 | word | Bell | What band 5 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut
band6 | word | Bell | What band 6 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut
band7 | word | HighShelf | What band 7 does: Off, LowCut, LowShelf, Bell, Notch, HighShelf or HighCut
band1_freq | 20..20000 log | 30 | Frequency of band 1 in Hz
band1_gain | -24..24 | 0 | Gain of band 1 in dB. Cuts and notches have none
band1_q | 0.1..12 log | 0.8 | How narrow band 1 is
band2_freq | 20..20000 log | 90 | Frequency of band 2 in Hz
band2_gain | -24..24 | 0 | Gain of band 2 in dB. Cuts and notches have none
band2_q | 0.1..12 log | 0.8 | How narrow band 2 is
band3_freq | 20..20000 log | 250 | Frequency of band 3 in Hz
band3_gain | -24..24 | 0 | Gain of band 3 in dB. Cuts and notches have none
band3_q | 0.1..12 log | 0.8 | How narrow band 3 is
band4_freq | 20..20000 log | 700 | Frequency of band 4 in Hz
band4_gain | -24..24 | 0 | Gain of band 4 in dB. Cuts and notches have none
band4_q | 0.1..12 log | 0.8 | How narrow band 4 is
band5_freq | 20..20000 log | 2000 | Frequency of band 5 in Hz
band5_gain | -24..24 | 0 | Gain of band 5 in dB. Cuts and notches have none
band5_q | 0.1..12 log | 0.8 | How narrow band 5 is
band6_freq | 20..20000 log | 5000 | Frequency of band 6 in Hz
band6_gain | -24..24 | 0 | Gain of band 6 in dB. Cuts and notches have none
band6_q | 0.1..12 log | 0.8 | How narrow band 6 is
band7_freq | 20..20000 log | 10000 | Frequency of band 7 in Hz
band7_gain | -24..24 | 0 | Gain of band 7 in dB. Cuts and notches have none
band7_q | 0.1..12 log | 0.8 | How narrow band 7 is

## Filter
Takes away highs, lows or all but a band
FL Studio: Fruity Free Filter, Fruity Filter

filter | word | Low | Low, Band, High or Notch
filter_steep | true/false | false | 24 dB per octave instead of 12
filter_freq | 20..18000 log | 1000 | Filter frequency in Hz
filter_res | 0..1 | 0.2 | Emphasis at the filter frequency

## Comp
Evens out loud and quiet
FL Studio: Fruity Compressor. Threshold, Ratio, Gain, Attack, Release = threshold, ratio, makeup, comp_attack, comp_release (in seconds here, ms there)

threshold | -60..0 | -18 | Level in dB above which the compressor works
ratio | 1..20 log | 4 | How strongly it holds the level down
makeup | 0..24 | 0 | Gain in dB after the compressor
comp_attack | 0.0002..0.2 log | 0.005 | How fast the compressor reacts, in seconds. Slower lets hits through. 0.0005 or less acts at once, to hold back peaks
comp_release | 0.01..2 log | 0.12 | How fast it lets go, in seconds
comp_mix | 0..1 | 1 | How much of the compressed sound to use. Around 0.5 keeps the punch and lifts the rest

## Multi
A compressor for bass, middle and treble apart
FL Studio: Fruity Multiband Compressor, Maximus, Soundgoodizer (multi_lift)

multi_low_freq | 40..800 log | 150 | Where bass ends and the middle begins, in Hz
multi_high_freq | 1000..12000 log | 3000 | Where the middle ends and treble begins, in Hz
multi_low_threshold | -60..0 | -18 | Level in dB above which the bass is held down
multi_mid_threshold | -60..0 | -20 | The same for the middle
multi_high_threshold | -60..0 | -24 | The same for the treble
multi_low_ratio | 1..20 log | 3 | How strongly the bass is held down. 1 is not at all
multi_mid_ratio | 1..20 log | 2.5 | The same for the middle
multi_high_ratio | 1..20 log | 2.5 | The same for the treble
multi_low_gain | -24..24 | 0 | Bass afterwards, in dB
multi_mid_gain | -24..24 | 0 | Middle afterwards, in dB
multi_high_gain | -24..24 | 0 | Treble afterwards, in dB
multi_attack | 0.0005..0.2 log | 0.01 | How fast it reacts, in seconds
multi_release | 0.01..2 log | 0.12 | How fast it lets go, in seconds
multi_lift | 0..1 | 0 | Also pulls quiet parts up towards the threshold. High settings give a dense, hyped sound
multi_mix | 0..1 | 1 | How much of the compressed sound to use

## Limiter
Nothing gets louder than its ceiling. Last on the master
FL Studio: Fruity Limiter in LIMIT mode. Gain, Ceiling, Release = limiter_gain, limiter_ceiling, limiter_release

limiter_gain | 0..24 | 0 | Gain in dB before the limiter. More makes the song louder and flatter
limiter_ceiling | -12..0 | -0.3 | The loudest the sound can get, in dB. -1 is safe for streaming services
limiter_release | 0.01..1 log | 0.1 | How fast it lets go after a peak, in seconds

## Clipper
Rounds off peaks
FL Studio: Fruity Soft Clipper

clipper_gain | 0..24 | 0 | Gain in dB before the clipper. More pushes more peaks into it
clipper_ceiling | -24..0 | -0.3 | The loudest a peak can get, in dB
clipper_soft | 0..1 | 0.5 | 0 cuts peaks off flat, 1 bends them over from early on

## Shaper
Harder or softer hits
FL Studio: Transient Processor. Attack, Release = shaper_attack, shaper_sustain

shaper_attack | -1..1 | 0 | The start of each hit: above 0 is harder, below 0 softer
shaper_sustain | -1..1 | 0 | What comes after the start: above 0 is longer and roomier, below 0 shorter and drier
shaper_gain | -12..12 | 0 | Gain in dB afterwards

## Duck
Another insert, usually the kick, pushes this one down (sidechain). duck_from is the number of the kick's INSERT, not its channel
FL Studio: Fruity Limiter with sidechain, or Peak Controller on volume

duck_from | word | 1 | The insert that does the pushing. It works even while that insert is muted
duck | 0..1 | 0.7 | How far ducking pushes this insert down. 1 is silence
duck_release | 0.02..1 log | 0.15 | How long it takes to come back, in seconds

## Drive
Distortion. 2 to 4 is warmth, over 8 plainly rough
FL Studio: Fruity Fast Dist, Fruity Blood Overdrive

drive_hard | true/false | false | Clip sharply instead of saturating softly
drive | 0..36 | 6 | Distortion in dB
drive_mix | 0..1 | 1 | How much of the distorted sound to use
drive_low_cut | 20..1000 log | 20 | Only distorts what is above this frequency in Hz, which keeps the bass clean. 20 distorts everything
drive_tone | 200..20000 log | 20000 | Takes the treble above this frequency in Hz out of the distorted sound. 20000 is off
drive_level | -24..12 | 0 | Volume afterwards, in dB

## Crush
Rough digital sound
FL Studio: Fruity Squeeze

crush_bits | 1..16 | 8 | Bits per sample: fewer is rougher
crush_rate | 1..40 log | 1 | Samples to hold: more is duller and more metallic
crush_mix | 0..1 | 1 | How much of the crushed sound to use

## Reverb
A room. Best on one insert that others send to, with reverb_mix 1 and reverb_dry 0
FL Studio: Fruity Reeverb 2. Decay = size, High damping = damp, Predelay = predelay, Low cut = reverb_low_cut, Wet = reverb_mix

size | 0..1 | 0.6 | Length of the reverb
damp | 0..1 | 0.4 | How fast the reverb loses its treble
reverb_mix | 0..1 | 0.25 | How much reverb to mix in. Use 1 on an insert that only receives sends
predelay | 0..0.2 | 0 | Seconds before the reverb starts, to keep the sound itself clear
reverb_low_cut | 20..1000 log | 20 | Keeps bass below this frequency out of the reverb, in Hz
reverb_high_cut | 500..20000 log | 20000 | Keeps treble above this frequency out of the reverb, in Hz. 20000 is off
reverb_early | 0..1 | 0 | The first few single echoes off the walls, which say how near they are
reverb_diffusion | 0..0.7 | 0.5 | How smooth it is: low is grainy, with single echoes to be heard
reverb_width | 0..1 | 1 | How wide the reverb is. 0 is in the middle
reverb_repeat | 0..0.9 | 0 | Repeats the wait before the reverb, so that it comes in waves. Needs predelay
reverb_dry | 0..1 | 1 | How much of the sound itself to keep. 0 leaves only the reverb

## Delay
Echo in time with the song. 3 steps is a dotted eighth, 4 a quarter note
FL Studio: Fruity Delay 3, Fruity Delay 2. Time in steps = delay_steps, Feedback = feedback, Wet = delay_mix

delay_steps | 1..16 | 3 | Time between echoes in steps
feedback | 0..0.95 | 0.35 | How much of each echo repeats
delay_mix | 0..1 | 0.25 | Level of the echoes
delay_tone | 0..1 | 1 | Echoes get duller each time below 1
delay_secs | 0..2 | 0 | Time between echoes in seconds, whatever the tempo. 0 goes by delay_steps
delay_right | 0.25..2 | 1 | Time of the right side as a part of the left. 1 is the same, 0.75 a dotted feel
delay_stereo | 0..1 | 1 | 1 bounces the echoes between left and right, 0 keeps them where the sound is
delay_low_cut | 20..1000 log | 20 | Keeps bass below this frequency out of the echoes, in Hz

## Chorus
Thickens with wavering copies
FL Studio: Fruity Chorus

chorus_rate | 0.05..8 log | 0.8 | Speed of the chorus in Hz
chorus_depth | 0..1 | 0.5 | How far it bends the pitch
chorus_mix | 0..1 | 0.5 | How much chorus to mix in

## Phaser
Sweeping, hollow movement
FL Studio: Fruity Phaser

phaser_rate | 0.02..8 log | 0.3 | Speed of the phaser in Hz
phaser_feedback | 0..0.95 | 0.5 | Sharpness of the phaser
phaser_mix | 0..1 | 0.5 | How much phaser to mix in

## Tremolo
Swings the volume or the side
FL Studio: Fruity PanOMatic

trem_pan | true/false | false | Swing between left and right instead of loud and quiet
trem_hard | true/false | false | Jump between the two, like a gate
trem_steps | 0.25..64 log | 2 | Length of one swing in steps
trem_depth | 0..1 | 0.5 | How deep it swings

## Width
Narrower or wider. 0 makes bass mono
FL Studio: Fruity Stereo Enhancer

width | 0..2 | 1 | 0 is mono, 1 unchanged, 2 very wide
