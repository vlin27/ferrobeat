# UK garage
Also: uk garage, ukg, 2-step, 2 step, garage, speed garage, bassline. Skippy shuffled drums, warm organ and bouncy bass.

Defines it: Shuffled hats and skipping kicks: the swing is the style. Bouncy bass that answers the drums. Organ stabs and chopped voices.
Tempo 128 to 136, usual 132. Swing 0.35 to 0.55. Scale minor. Chord rounds: minor_soul, minor_vamp, 1 bar per chord. Arrangement: club or drop_early. Kit: House. Aim for about -10 LUFS.
Beat 1: Kick `X---------X-----` Clap `----X-------X---` Hat `x-xxx-x-x-xxx-xx` Open hat `--x-------x-----` Shaker `-x-x-x-x-x-x-x-x`
Beat 2: Kick `X-----x---X----x` Clap `----X-------X---` Hat `--x-x-xx--x-x-xx` Conga `---x---x-x-----x`
Beat 3: Kick `X---X---X---X---` Clap `----X-------X---` Hat `xxoxxxoxxxoxxxox` Open hat `--X---X---X---X-`
Light drums (intro, break): Hat, Shaker
Bass: House bass, 808 short, Reese bass, Sub bass. lowest 30; mono. `1=-1---5=-1--n--` or `--1=-1--1=---5n-` or `1===--1=--8=1===`
Chords: House organ, Electric piano, Organ. around 64. `x--x--x---x--x--` or `--x=--x=-x----x=`
Pad: Warm pad, Strings. around 62. `X===============`
Pluck: Marimba, Vibraphone. around 74. `1--3--2-1--4--2-`
Lead: Vocal chops, Flute, Alto sax. around 74. `x=-x=--x=x==----x=-x=--x==x=----`
Starting mix: Kick 0.88/0.658; Clap 0.66/1.17; Hat 0.58/0.99 pan 0.1; Open hat 0.6/0.823 pan 0.1; Conga 0.5/0.94 pan 0.25; Bass = 808 short 0.793/1.25; Chords = House organ 0.6/1.16; Pad = Strings 0.6/1.06; Pluck = Marimba 0.6/1.1; Lead = Vocal chops 0.6/1.05; Crash = Crash cymbal 0.45/1.09; Riser 0.65/0.786; Impact 0.5/0.738; Reverb insert 0.843; master Comp makeup 7.4
Duck (depth/release): Bass 0.55/0.1 s, Pad 0.55/0.1 s
Tips: Swing makes it: keep it high. Two-step leaves out kicks 2 and 4 of the bar. Speed garage: four on the floor and a warped bass. Chopped voices suit it.
Avoid: Straight, unswung hats. Long held bass notes. A heavy clap on every beat.

Song types:
- 2-step garage (Kicks go missing, everything skips): bpm 131; swing 0.5; sounds chords House organ, bass House bass; Kick `X---------X-----`; chords [Shaper: shaper_sustain -0.3]; levels Hat +1.5 dB. Chop a voice into the gaps, pitched 3 to 5 semitones up.
- Speed garage beat (Four on the floor and a warping bass): bpm 134; sounds bass Reese bass; Kick `X---X---X---X---`; bass [Drive: drive 4; instrument lfo_sync true, lfo_steps 6, lfo_cutoff 2]; levels bass +2 dB
- Bassline house (Loud, cheeky bass melodies): bpm 136; sounds bass Reese bass; without pad, strings; bass [Drive: drive 12; Multi: multi_lift 0.3; instrument lfo_sync true, lfo_steps 2, lfo_cutoff 2.5]; levels bass +2.5 dB
- Future garage (Lonely, blurred and rainy): bpm 130; swing 0.5; sounds bass Sub bass, chords Electric piano, lead Vocal chops; Vinyl `X===============`; lead [Bands: band7 HighCut, band7_freq 2200; Delay: feedback 0.5]; reverb [Reverb: size 0.92, damp 0.7]; levels Vinyl +2 dB, pad +3 dB, Kick -1.5 dB
