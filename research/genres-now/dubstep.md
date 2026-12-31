# Dubstep
Also: dubstep, riddim, brostep, bass music, midtempo, 140. Half-time drums and a bass that talks.

Defines it: Half-time drums at 140 BPM: kick on 1, snare on 3. The bass talks: its filter, rhythm and pitch change like words. Silence before the snare or the drop hits as hard as a sound.
Tempo 140 to 145, usual 140. Swing 0 to 0.05. Scale minor. Chord rounds: minor_drone, minor_dark, 2 bars per chord. Arrangement: drop or drop_early. Kit: Trap. Aim for about -8.5 LUFS.
Beat 1: Kick `X---------------X-----X---------` Snare `--------X-------` Clap `--------X-------` Hat `x---x-x-x---x-x-`
Beat 2: Kick `X-----X---------X---------X-----` Snare `--------X-------` Hat `x-x-x-x-x-x-x-xx` Open hat `----x-------x---`
Beat 3: Kick `X--X------------X--X------X-----` Snare `--------X-------` Clap `--------X-------` Hat `x-xxx-xxx-xxx-xx`
Light drums (intro, break): Hat. Fills: Snare `--------X---X-X-` Kick `X---------------` / Snare `x---x---x-x-xxxx`
Bass: Wobble bass, Growl bass. lowest 29; mono; add a second channel with Sub bass on the same notes. `1=======--1=1=--1=====--1=1=8=--` or `1===--1=--1=1===1=1=1===--3=1===` or `1=============--1===1===5===n===`
Chords: Dark piano, Supersaw chords. around 62. `X=====----------`
Pad: Dark pad, Choir pad. around 60. `X===============`
Strings: Strings. around 70. `X===============`
Pluck: Bell, Music box. around 76. `1---3---2---4---`
Lead: Dark lead, Saw lead. around 74; mono. `x=======x===x===x===========----`
Starting mix: Kick 0.85/0.8; Snare 0.72/1.07; Clap 0.629/1.25; Hat 0.68/1.16 pan 0.12; Bass = Wobble bass 0.911/1.25; Sub = Sub bass 0.602/1.25; Chords = Dark piano 0.6/1.16; Pad = Dark pad 0.6/1.21; Strings 0.6/0.768; Pluck = Music box 0.6/0.996; Lead = Saw lead 0.6/0.99; Crash = Crash cymbal 0.45/1.09; Riser 0.65/0.791; Impact 0.5/0.738; Reverb insert 0.847; master Comp makeup 8.6
Duck (depth/release): Bass 0.55/0.09 s, Sub 0.55/0.09 s, Pad 0.55/0.09 s
Tips: The bass is the melody: change its lfo_steps, cutoff and rhythm every bar, and leave silence before the snare. Deep and calm: Sub bass and pads only. Heavy: Growl bass with drive.
Avoid: Four on the floor. A bass that holds one note without movement. Melody and bass talking at the same moment.

Song types:
- Deep dubstep (Meditative: sub, space and echoes): bpm 140; sounds bass Wobble bass, chords Dark piano; without lead; bass [Bands: band7 HighCut, band7_freq 500; Drive: drive 3; instrument lfo_sync true, lfo_steps 8, lfo_cutoff 1.2]; Snare [Reverb: reverb_mix 0.25, size 0.7]; levels Hat -3 dB
- Brostep (Loud, screaming bass): bpm 145; sounds bass Wobble bass; bass [Drive: drive 16, drive_hard true; Multi: multi_lift 0.6, multi_mix 0.8; instrument lfo_sync true, lfo_steps 2, lfo_cutoff 3.5]; Snare [Shaper: shaper_attack 0.4; Clipper: clipper_gain 4]; levels bass +2.5 dB, Snare +2 dB. Change lfo_steps between 4, 2, 1.333 and 1 inside each bar with write_automation.
- Riddim (One repetitive, triplet bass figure): bpm 140; sounds bass Wobble bass; without pluck, strings, chords; bass [Drive: drive 12; Multi: multi_lift 0.5; instrument lfo_sync true, lfo_steps 2.667, lfo_cutoff 3]; levels bass +2 dB
- Melodic dubstep beat (Huge chords instead of growls): bpm 142; scale major; sounds chords Supersaw chords, lead Saw lead; chords [Duck: duck_from Kick, duck 0.6; Width: width 1.7]; levels chords +3 dB
