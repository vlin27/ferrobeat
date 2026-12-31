## EqFilter
EQ with eight bands plus eight filters that can move
FL Studio: Fruity Parametric EQ 2, EQUO, Fruity Love Philter

curve1: Band 1 of 8 of the tone curve. Write curve1.freq and so on, up to curve8. At first 1 is a low cut that is off, 2 a low shelf, 3 to 6 bells, 7 a high shelf and 8 a high cut that is off, none of them changing anything
curve1.freq | 10..20000 log | 1000 | Frequency in Hz
curve1.gain | -24..24 | 0 | How far it raises or lowers, in dB. For Bell and the shelves
curve1.kind | word | Bell | LowCut, LowShelf, Bell, Band (only what is around the frequency), Notch, HighShelf, HighCut or Phase (changes the timing, not the loudness)
curve1.on | true/false | true | Switches the band on or off
curve1.q | 0.1..40 log | 0.7071 | How narrow it is. 0.7 is wide, 1.4 is an octave, 4.3 a third of an octave. For cuts and shelves, above 0.71 adds a peak at the edge
curve1.side | word | Both | Which part of the stereo sound it changes: Both, Left, Right, Mid or Sides
curve1.slope | word | S12 | How steep: S12, S24, S36 or S48 dB per octave. A steep bell has a flat top
curve_character | word | Clean | How bands that raise something are worked out: Clean is exact, Warm, Vintage and Aggressive colour what they add when it is loud. 'character' sets this and every filter's together

draw: How the drawn curves work. Write draw.bank and so on
draw.bank | 1..8 | 1 | Which of the 8 drawn curves works. Between two whole numbers it is a blend of both, so moving it changes one curve into the next
draw.mix | -1..1 | 1 | Strength of the drawn curve. 0 is flat, below 0 turns it upside down
draw.shift | -15..15 | 0 | Moves the drawn curve up or down in frequency, in thirds of an octave
draw.smooth | 0..4 | 0.01 | How slowly it moves to another curve, in seconds
draw.width | 0..1 | 0 | Rounds the curve off across neighbouring points. 0 meets every point exactly

filter1: Filter 1 of 8. Write filter1.cutoff and so on, up to filter8
filter1.band | -1..1 | 0 | Mix: how much of what is around the frequency
filter1.character | word | Clean | How it is worked out: Clean, Warm, Vintage or Aggressive
filter1.cutoff | 20..20000 log | 1000 | Filter frequency in Hz. For Vowel, 1000 is a natural voice and more is a smaller one
filter1.drive | 0..48 | 0 | Distortion in dB
filter1.drive_after | true/false | false | Distort after the filter instead of before
filter1.drive_mix | 0..1 | 1 | How much of the distorted sound to use
filter1.gain | -24..24 | 0 | Bell and shelves: how far it raises or lowers, in dB
filter1.high | -1..1 | 0 | Mix: how much of what is above the frequency
filter1.input | -60..24 | 0 | Volume going in, in dB. -60 is off
filter1.kind | word | Low | Low, High, Band, Notch, LowShelf, HighShelf, Bell, Phase, Ladder (the low-pass of old acid machines), Mix (set by low, band and high), Comb (rings at a pitch) or Vowel (sings a, e, i, o, u)
filter1.level | -60..12 | 0 | Volume coming out, in dB. -60 is off
filter1.low | -1..1 | 1 | Mix: how much of what is below the frequency. Below 0 is upside down
filter1.next | -1..1 | 0 | How much of its sound also goes into the next filter. Below 0 is upside down
filter1.on | true/false | false | Switches the filter on or off
filter1.pan | -1..1 | 0 | From left, -1, to right, 1
filter1.resonance | 0..1 | 0 | Emphasis at the filter frequency. For Band, Notch and Bell: how narrow. For Comb: how long it rings
filter1.route | word | Row | Row: works on what the filters before it give. Side: works on the sound that comes in, and is added to the others. Fed: hears only what 'next' of the filter before sends
filter1.slope | word | S12 | How steep: S12, S24, S36 or S48 dB per octave. Ladder is always 24
filter1.vowel | 0..4 | 0 | Vowel: 0 is a, 1 e, 2 i, 3 o, 4 u, with everything in between
fine | true/false | false | Works at twice the sample rate: truer shapes above 10 kHz and cleaner distortion. Uses about twice the computer power
input | -36..24 | 0 | Volume going in, in dB
level | -36..24 | 0 | Volume coming out, in dB
linear | true/false | false | Works out the curve, the split and the drawn curve without shifting the timing of any frequency, for finished mixes. Makes the sound 4096 samples late, about 0.09 seconds, which the app evens out. Narrow bands below 100 Hz come out blurred
mix | 0..1 | 1 | How much of the changed sound to use. 0 is only the original

split: Bass, middle and treble apart from each other. Write split.low and so on
split.high | 500..18000 log | 3000 | Where the middle ends and treble begins, in Hz
split.high_level | -60..12 | 0 | Volume of the treble in dB. -60 is off
split.listen | word | All | All, or only Low, Middle or High, to hear what is there. Set it back to All afterwards
split.low | 20..2000 log | 200 | Where bass ends and the middle begins, in Hz
split.low_level | -60..12 | 0 | Volume of the bass in dB. -60 is off
split.middle_level | -60..12 | 0 | Volume of the middle in dB. -60 is off
split.on | true/false | false | Splits the sound into bass, middle and treble, each with a volume
