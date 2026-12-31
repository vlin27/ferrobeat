## Loudness
Gate, punch, compressors, clipper and limiter in one. Its `comp` is on at first; switch the rest on as needed. The curve of a compressor is left out here
FL Studio: Maximus, Fruity Limiter, Transient Processor

aim: A loudness to aim for. Write aim.name of the setting
aim.loud | -36..-5 | -14 | The loudness to reach, in LUFS, the measure of streaming services. -14 is what most of them play, -8 is a loud club song, -20 is calm
aim.most | 0..24 | 12 | It never turns up or down by more than this, in dB
aim.on | true/false | false | Slowly turns the volume so that the song reaches a certain loudness by itself. Needs a few seconds after the start
aim.speed | 0.5..30 log | 4 | How long it takes to get there, in seconds

clip: A soft clipper. Write clip.name of the setting
clip.ceiling | -36..0 | 0 | Nothing gets higher than this, in dB
clip.character | word | Clean | Clean: both halves of the wave alike. Warm: one half sooner. Vintage: gives way more under long loudness. Aggressive: folds the very peaks back
clip.drive | -12..36 | 0 | Volume before it, in dB
clip.gain | -36..24 | 0 | Volume afterwards, in dB
clip.mix | 0..1 | 1 | How much of the rounded sound to use
clip.on | true/false | false | Rounds off the peaks, which makes room for more loudness. Drums stay punchier than with a limiter
clip.shape | 0..1 | 0.3 | How it gets there: 0 soft, 1 straight up and then flat
clip.threshold | -36..0 | -6 | From this volume up it rounds, in dB

comp: The compressor for the whole sound, after the three parts. Write comp.name of the setting
comp.attack | 0.0001..0.4 log | 0.01 | How fast it grips, in seconds: the time for two thirds of the way
comp.attack_curve | 1..8 | 1 | Shape of that: 1 at once and then slower, 8 begins gently
comp.character | word | Clean | Clean: exact. Warm: lets go slowly at the end, as a light-controlled machine does, with a round tone. Vintage: grips harder the louder it gets, as valves do. Aggressive: jumps at peaks and roughens them
comp.gain | -60..30 | 0 | Volume afterwards, in dB. -60 is off
comp.hear | word | On | On, Mute or Solo, to hear one part alone. Set it back to On afterwards
comp.high_cut | 100..20000 log | 20000 | Does not listen above this frequency in Hz. 20000 is off
comp.input | -36..36 | 0 | Volume going into the part, in dB
comp.key | true/false | false | Listens to the insert 'key_from' instead of the sound itself
comp.knee | 0..30 | 6 | How gradually it begins, in dB around the threshold. 0 is sudden
comp.lift | 0..24 | 0 | Up to how many dB what is quiet gets louder: upward compression, for a dense sound
comp.lift_below | -60..0 | -36 | Below this volume it gets louder, in dB
comp.link | 0..1 | 1 | 1 turns both sides down together, so that nothing wanders. 0 treats each by itself
comp.low_cut | 20..5000 log | 20 | Does not listen below this frequency in Hz, so that the bass does not push the rest down. 20 is off
comp.measure | word | Peak | Peak looks at the highest moments, Average at how loud it seems
comp.mix | 0..1 | 1 | How much of the compression to use
comp.most | 0..60 | 60 | Never turns down by more than this, in dB
comp.on | true/false | false | Switches the compressor on or off. The volume, rounding and width of the part work without it
comp.ratio | 0.4..30 log | 3 | How strongly. 3 lets a third of what is above through, 30 nearly nothing. Below 1 makes loud parts louder still
comp.release | 0.001..4 log | 0.12 | How fast it lets go, in seconds: the time for two thirds of the way
comp.release_curve | 1..8 | 1 | Shape of that: 1 at once and then slower, 8 begins gently
comp.release_late | 0..4 | 0 | Makes the second half of letting go take this long, in seconds. 0 is off
comp.rule | word | Knobs | Knobs: threshold, ratio and knee. Drawn: the drawn curve decides how loud comes out
comp.smart | true/false | false | Lets go fast after a short peak and slowly after a long loud part, so that it does not pump
comp.soft | -36..0 | 0 | From this volume up the wave is rounded off, in dB: gentle distortion. 0 is off
comp.sustain | 0..1 | 0 | Peak: holds on this long after each peak. Average: looks at this much of the past, at least 10 ms. In seconds
comp.threshold | -60..0 | -18 | Above this volume it grips, in dB
comp.top | -36..12 | 0 | The rounded wave never gets higher than this, in dB. The closer to 'soft', the harsher
comp.uneven | 0..1 | 0 | 0 rounds both halves of the wave alike, 1 only the upper, which is warmer
comp.width | 0..2 | 1 | Width of the part: 0 is mono, 1 as it is, 2 twice as wide
even | true/false | false | Keeps the result as loud as the sound that comes in, to judge the tone without being fooled by loudness. It then can go over the ceiling of the limiter, so switch it off for the final song
fine | true/false | false | Works out the soft clipping at twice the rate, which is cleaner in the treble and takes more computer power

gate: Closes when it is quiet. Comes first. Write gate.name of the setting
gate.attack | 0.0001..0.2 log | 0.001 | How fast it opens, in seconds
gate.back | 0..24 | 4 | It only closes this many dB below where it opens, so that it does not flutter
gate.floor | -60..0 | -60 | How far it turns down when closed, in dB. -60 is silent, 0 is off
gate.high_cut | 100..20000 log | 20000 | Does not listen above this frequency in Hz. 20000 is off
gate.hold | 0..1 | 0.03 | Stays open this long after the last loud moment, in seconds
gate.key | true/false | false | Listens to the insert 'key_from' instead of the sound itself, so that another track opens it
gate.low_cut | 20..5000 log | 20 | Does not listen below this frequency in Hz. 20 is off
gate.on | true/false | false | Turns down what is quiet, such as hiss and bleed between hits
gate.release | 0.005..4 log | 0.1 | How fast it closes, in seconds
gate.threshold | -90..0 | -45 | Below this volume it closes, in dB

high: The treble, if split.on. Write high.name of the setting
high.attack | 0.0001..0.4 log | 0.01 | How fast it grips, in seconds: the time for two thirds of the way
high.attack_curve | 1..8 | 1 | Shape of that: 1 at once and then slower, 8 begins gently
high.character | word | Clean | Clean: exact. Warm: lets go slowly at the end, as a light-controlled machine does, with a round tone. Vintage: grips harder the louder it gets, as valves do. Aggressive: jumps at peaks and roughens them
high.gain | -60..30 | 0 | Volume afterwards, in dB. -60 is off
high.hear | word | On | On, Mute or Solo, to hear one part alone. Set it back to On afterwards
high.high_cut | 100..20000 log | 20000 | Does not listen above this frequency in Hz. 20000 is off
high.input | -36..36 | 0 | Volume going into the part, in dB
high.key | true/false | false | Listens to the insert 'key_from' instead of the sound itself
high.knee | 0..30 | 6 | How gradually it begins, in dB around the threshold. 0 is sudden
high.lift | 0..24 | 0 | Up to how many dB what is quiet gets louder: upward compression, for a dense sound
high.lift_below | -60..0 | -36 | Below this volume it gets louder, in dB
high.link | 0..1 | 1 | 1 turns both sides down together, so that nothing wanders. 0 treats each by itself
high.low_cut | 20..5000 log | 20 | Does not listen below this frequency in Hz, so that the bass does not push the rest down. 20 is off
high.measure | word | Peak | Peak looks at the highest moments, Average at how loud it seems
high.mix | 0..1 | 1 | How much of the compression to use
high.most | 0..60 | 60 | Never turns down by more than this, in dB
high.on | true/false | false | Switches the compressor on or off. The volume, rounding and width of the part work without it
high.ratio | 0.4..30 log | 3 | How strongly. 3 lets a third of what is above through, 30 nearly nothing. Below 1 makes loud parts louder still
high.release | 0.001..4 log | 0.12 | How fast it lets go, in seconds: the time for two thirds of the way
high.release_curve | 1..8 | 1 | Shape of that: 1 at once and then slower, 8 begins gently
high.release_late | 0..4 | 0 | Makes the second half of letting go take this long, in seconds. 0 is off
high.rule | word | Knobs | Knobs: threshold, ratio and knee. Drawn: the drawn curve decides how loud comes out
high.smart | true/false | false | Lets go fast after a short peak and slowly after a long loud part, so that it does not pump
high.soft | -36..0 | 0 | From this volume up the wave is rounded off, in dB: gentle distortion. 0 is off
high.sustain | 0..1 | 0 | Peak: holds on this long after each peak. Average: looks at this much of the past, at least 10 ms. In seconds
high.threshold | -60..0 | -18 | Above this volume it grips, in dB
high.top | -36..12 | 0 | The rounded wave never gets higher than this, in dB. The closer to 'soft', the harsher
high.uneven | 0..1 | 0 | 0 rounds both halves of the wave alike, 1 only the upper, which is warmer
high.width | 0..2 | 1 | Width of the part: 0 is mono, 1 as it is, 2 twice as wide
input | -36..36 | 0 | Volume going in, in dB. More of it reaches the thresholds more often
key_from | word | 0 | The insert that the compressors and the gate with 'key' listen to, for ducking: the number of the kick's insert, for example. 0 is the sound itself
level | -36..24 | 0 | Volume coming out, in dB

limit: The limiter. Comes last. Write limit.name of the setting
limit.attack | 0.0001..0.0045 log | 0.0015 | How early it begins to turn down before a peak, in seconds. Shorter is louder and rougher
limit.attack_curve | 1..8 | 4 | Shape of that: 1 straight down, 8 begins and ends gently
limit.between | true/false | true | Also catches peaks between the samples, which players and MP3 files would bring out
limit.ceiling | -36..12 | -1 | The highest peak that comes out, in dB. -1 is safe for streaming, 12 is off
limit.character | word | Clean | Clean: exact. Warm: lets go slowly at the end. Vintage: also rounds what comes close to the ceiling. Aggressive: lets go fast, dense and loud
limit.gain | -12..36 | 0 | Volume before the limiter, in dB. This is what makes a song louder
limit.link | 0..1 | 1 | 1 turns both sides down together. 0 treats each by itself
limit.on | true/false | false | The last thing in a loud song: nothing passes the ceiling. The sound comes out 5 ms later, which the app evens out
limit.release | 0.001..2 log | 0.08 | How fast it comes back, in seconds: the time for two thirds of the way
limit.release_curve | 1..8 | 1 | Shape of that: 1 at once and then slower, 8 begins gently
limit.smart | true/false | true | Lets go fast after a short peak and slowly after a long loud part
limit.soft | -24..0 | 0 | From this many dB below the ceiling the wave is rounded off first. 0 is off
limit.sustain | 0..1 | 0 | Stays down this long after each peak, in seconds. Less distortion of a bass, but less loud
look | word | Off | Lets every compressor act before a peak arrives: Off, Short (2 ms) or Long (10 ms). The sound comes out later by that, which the app evens out

low: The bass, if split.on. Write low.name of the setting
low.attack | 0.0001..0.4 log | 0.01 | How fast it grips, in seconds: the time for two thirds of the way
low.attack_curve | 1..8 | 1 | Shape of that: 1 at once and then slower, 8 begins gently
low.character | word | Clean | Clean: exact. Warm: lets go slowly at the end, as a light-controlled machine does, with a round tone. Vintage: grips harder the louder it gets, as valves do. Aggressive: jumps at peaks and roughens them
low.gain | -60..30 | 0 | Volume afterwards, in dB. -60 is off
low.hear | word | On | On, Mute or Solo, to hear one part alone. Set it back to On afterwards
low.high_cut | 100..20000 log | 20000 | Does not listen above this frequency in Hz. 20000 is off
low.input | -36..36 | 0 | Volume going into the part, in dB
low.key | true/false | false | Listens to the insert 'key_from' instead of the sound itself
low.knee | 0..30 | 6 | How gradually it begins, in dB around the threshold. 0 is sudden
low.lift | 0..24 | 0 | Up to how many dB what is quiet gets louder: upward compression, for a dense sound
low.lift_below | -60..0 | -36 | Below this volume it gets louder, in dB
low.link | 0..1 | 1 | 1 turns both sides down together, so that nothing wanders. 0 treats each by itself
low.low_cut | 20..5000 log | 20 | Does not listen below this frequency in Hz, so that the bass does not push the rest down. 20 is off
low.measure | word | Peak | Peak looks at the highest moments, Average at how loud it seems
low.mix | 0..1 | 1 | How much of the compression to use
low.most | 0..60 | 60 | Never turns down by more than this, in dB
low.on | true/false | false | Switches the compressor on or off. The volume, rounding and width of the part work without it
low.ratio | 0.4..30 log | 3 | How strongly. 3 lets a third of what is above through, 30 nearly nothing. Below 1 makes loud parts louder still
low.release | 0.001..4 log | 0.12 | How fast it lets go, in seconds: the time for two thirds of the way
low.release_curve | 1..8 | 1 | Shape of that: 1 at once and then slower, 8 begins gently
low.release_late | 0..4 | 0 | Makes the second half of letting go take this long, in seconds. 0 is off
low.rule | word | Knobs | Knobs: threshold, ratio and knee. Drawn: the drawn curve decides how loud comes out
low.smart | true/false | false | Lets go fast after a short peak and slowly after a long loud part, so that it does not pump
low.soft | -36..0 | 0 | From this volume up the wave is rounded off, in dB: gentle distortion. 0 is off
low.sustain | 0..1 | 0 | Peak: holds on this long after each peak. Average: looks at this much of the past, at least 10 ms. In seconds
low.threshold | -60..0 | -18 | Above this volume it grips, in dB
low.top | -36..12 | 0 | The rounded wave never gets higher than this, in dB. The closer to 'soft', the harsher
low.uneven | 0..1 | 0 | 0 rounds both halves of the wave alike, 1 only the upper, which is warmer
low.width | 0..2 | 1 | Width of the part: 0 is mono, 1 as it is, 2 twice as wide
low_cut | 10..200 log | 10 | Takes out rumble below this frequency in Hz, 12 dB per octave, because it uses up loudness that nobody hears. 10 is off

middle: The middle, if split.on. Write middle.name of the setting
middle.attack | 0.0001..0.4 log | 0.01 | How fast it grips, in seconds: the time for two thirds of the way
middle.attack_curve | 1..8 | 1 | Shape of that: 1 at once and then slower, 8 begins gently
middle.character | word | Clean | Clean: exact. Warm: lets go slowly at the end, as a light-controlled machine does, with a round tone. Vintage: grips harder the louder it gets, as valves do. Aggressive: jumps at peaks and roughens them
middle.gain | -60..30 | 0 | Volume afterwards, in dB. -60 is off
middle.hear | word | On | On, Mute or Solo, to hear one part alone. Set it back to On afterwards
middle.high_cut | 100..20000 log | 20000 | Does not listen above this frequency in Hz. 20000 is off
middle.input | -36..36 | 0 | Volume going into the part, in dB
middle.key | true/false | false | Listens to the insert 'key_from' instead of the sound itself
middle.knee | 0..30 | 6 | How gradually it begins, in dB around the threshold. 0 is sudden
middle.lift | 0..24 | 0 | Up to how many dB what is quiet gets louder: upward compression, for a dense sound
middle.lift_below | -60..0 | -36 | Below this volume it gets louder, in dB
middle.link | 0..1 | 1 | 1 turns both sides down together, so that nothing wanders. 0 treats each by itself
middle.low_cut | 20..5000 log | 20 | Does not listen below this frequency in Hz, so that the bass does not push the rest down. 20 is off
middle.measure | word | Peak | Peak looks at the highest moments, Average at how loud it seems
middle.mix | 0..1 | 1 | How much of the compression to use
middle.most | 0..60 | 60 | Never turns down by more than this, in dB
middle.on | true/false | false | Switches the compressor on or off. The volume, rounding and width of the part work without it
middle.ratio | 0.4..30 log | 3 | How strongly. 3 lets a third of what is above through, 30 nearly nothing. Below 1 makes loud parts louder still
middle.release | 0.001..4 log | 0.12 | How fast it lets go, in seconds: the time for two thirds of the way
middle.release_curve | 1..8 | 1 | Shape of that: 1 at once and then slower, 8 begins gently
middle.release_late | 0..4 | 0 | Makes the second half of letting go take this long, in seconds. 0 is off
middle.rule | word | Knobs | Knobs: threshold, ratio and knee. Drawn: the drawn curve decides how loud comes out
middle.smart | true/false | false | Lets go fast after a short peak and slowly after a long loud part, so that it does not pump
middle.soft | -36..0 | 0 | From this volume up the wave is rounded off, in dB: gentle distortion. 0 is off
middle.sustain | 0..1 | 0 | Peak: holds on this long after each peak. Average: looks at this much of the past, at least 10 ms. In seconds
middle.threshold | -60..0 | -18 | Above this volume it grips, in dB
middle.top | -36..12 | 0 | The rounded wave never gets higher than this, in dB. The closer to 'soft', the harsher
middle.uneven | 0..1 | 0 | 0 rounds both halves of the wave alike, 1 only the upper, which is warmer
middle.width | 0..2 | 1 | Width of the part: 0 is mono, 1 as it is, 2 twice as wide
mix | 0..1 | 1 | How much of the result to use. Below 1 the original comes along, which keeps its punch: parallel compression. The limiter still holds both

punch: The start and the tail of each hit. Write punch.name of the setting
punch.attack | -24..24 | 0 | Up to how many dB the start of each hit gets louder, or quieter below 0
punch.attack_shape | word | Medium | How long a start is: Sharp (only the click), Medium or Soft (the whole body of the hit)
punch.drive | 0..24 | 0 | Warm distortion of the changed part, in dB
punch.high_level | -60..12 | 0 | Volume of the part that is changed, in dB
punch.low_level | -60..12 | 0 | Volume of the part that is left alone, in dB
punch.on | true/false | false | Changes the start and the tail of each hit, however loud it is
punch.release | -24..24 | 0 | Up to how many dB the tail gets louder, or quieter below 0
punch.release_shape | word | Medium | How long a tail is: Sharp (right after the hit), Medium or Soft (long into the room)
punch.split | 20..1000 log | 20 | Leaves what is below this frequency in Hz alone, such as a sub bass. 20 works on everything

split: Where bass, middle and treble are parted. Write split.name of the setting
split.high | 200..16000 log | 2500 | Where the treble begins, in Hz
split.high_slope | word | S24 | The same for middle and treble
split.linear | true/false | false | Parts them without shifting anything in time, always sharply. For a finished song. The sound comes out 11 ms later, which the app evens out
split.low | 20..2000 log | 120 | Where the bass ends, in Hz
split.low_slope | word | S24 | How sharply bass and middle are parted: S12 or S24 dB per octave
split.mix | 0..1 | 1 | How much of the three parts' work to use, before the rest of the effect
split.on | true/false | false | Works on bass, middle and treble apart, with 'low', 'middle' and 'high'
