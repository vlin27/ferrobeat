# Synthwave
Also: synthwave, retrowave, outrun, vaporwave, new wave. Eighties neon: steady bass, big snare, bright lead.

Defines it: The sound of eighties films: steady bass, big snare with a long tail, bright synth lead. Simple minor chords, a clear melody. Everything has chorus and reverb.
Tempo 84 to 118, usual 100. Swing 0 to 0. Scale minor. Chord rounds: minor_pop, 2 bars per chord. Arrangement: song or song_hook_first. Kit: Rock. Aim for about -10 LUFS.
Beat 1: Kick `X---X---X---X---` Snare `----X-------X---` Hat `x-x-x-x-x-x-x-x-`
Beat 2: Kick `X-------X-------X-----X-X-------` Snare `----X-------X---` Hat `xxxxxxxxxxxxxxxx` Open hat `--------------x-`
Light drums (intro, break): Hat, Kick. Fills: Tom `--------x-x-x-xx` Snare `----X-----------` / Tom `x-x-x-x-xxxxxxxx`
Bass: Synthwave bass. lowest 31; mono. `1-1-1-1-1-1-1-1-` or `1111111111111111` or `1-1-1-8-1-1-1-8-`
Chords: Synth brass, Brass, Glassy electric piano, Synth strings. around 64. `X===========----` or `X=====x=========` or `--x=--x=--x=--x=`
Pad: Warm pad, Synth strings, Strings. around 62. `X===============`
Pluck: Synth pluck, Thin pulse lead. around 74. `1-2-3-4-3-2-1-2-` or `1234432112344321`
Lead: Saw lead, Square lead, G-funk whistle. around 76; mono; glide 0.06. `x=======x===x===x=========x=x===` or `x===x===x=======x===x=x=x=======`
Reverb sends that differ: Snare 0.4, Tom 0.35
Starting mix: Kick 0.85/0.768; Snare 0.76/0.773; Hat 0.48/1.19 pan 0.2; Open hat 0.473/1.25 pan 0.2; Tom 0.62/0.786 pan -0.2; Bass = Synthwave bass 0.719/1.25; Chords = Synth brass 0.6/1.12; Pad = Synth strings 0.6/1.11; Pluck = Thin pulse lead 0.6/0.742; Lead = Square lead 0.6/0.701; Crash = Crash cymbal 0.45/1.09; Riser 0.65/0.782; Impact 0.5/0.747; Reverb insert 0.791; master Comp makeup 7.6
Duck (depth/release): Bass 0.55/0.12 s, Pad 0.55/0.12 s
Tips: Bass in steady eighths or sixteenths. Large reverb on the snare. Lead with glide and vibrato. Dark: slower, minor, Dark pad. Vaporwave: about 75 BPM and lots of chorus.
Avoid: Trap hats or 808s. Dry drums. Complicated jazz chords.

Song types:
- Outrun (Fast night driving): bpm 108; sounds bass Synthwave bass, lead Saw lead; bass [Duck: duck 0.6; Drive: drive 4]; Snare [Reverb: size 0.75, reverb_mix 0.35]; levels bass +1.5 dB
- Darksynth (Distorted and threatening): bpm 124; sounds pad Warm pad, lead Square lead; bass [Drive: drive 15, drive_hard true]; lead [Drive: drive 8]; levels bass +2.5 dB
- Vaporwave beat (Slow, dreamy and drowned): bpm 84; sounds chords Glassy electric piano, lead G-funk whistle; chords [Chorus: chorus_rate 0.5, chorus_depth 0.8, chorus_mix 0.5]; reverb [Reverb: size 0.93]; levels pad +2 dB
- Dreamwave (Soft and nostalgic): bpm 92; scale major; lead [Delay: feedback 0.45; instrument lfo_pitch 0.15, attack 0.03]; levels pad +2 dB, Snare -1.5 dB
