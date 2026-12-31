# House
Also: house, deep house, chicago, disco house, piano house, french house. Four on the floor, off-beat hats and warm chords.

Defines it: A kick on every beat, open hats between them, 120 to 128 BPM. Chords and bass breathe with the kick: they dip on each hit and swell back. Long sections for dancing. Change comes slowly.
Tempo 120 to 127, usual 124. Swing 0.05 to 0.2. Scale minor. Chord rounds: minor_soul, minor_vamp, major_soul, 1 bar per chord. Arrangement: club or club_slow_burn. Kit: House. Aim for about -10 LUFS.
Beat 1: Kick `X---X---X---X---` Clap `----X-------X---` Open hat `--x---x---x---x-` Hat `x-x-x-x-x-x-x-x-` Shaker `xoxoxoxoxoxoxoxo`
Beat 2: Kick `X---X---X---X---` Clap `----X-------X---` Open hat `--x---x---x---x-` Hat `xo-xxo-xxo-xxo-x` Conga `---x--x----x--x-`
Beat 3: Kick `X---X---X---X---X---X---X---X-x-` Clap `----X-------X---` Open hat `--X---X---X---X-` Shaker `o-xoo-xoo-xoo-xo` Conga `--x----x--x--x--`
Light drums (intro, break): Kick, Hat, Shaker. Fills: Kick `X---X-----------` Clap `----X---x-xxX-X-` / Clap `----X-------X-X-` / Kick `X---X---X-------`
Bass: House bass, Finger bass, Funk bass. lowest 31; mono. `--1=--1=--1=--5=` or `1=-1--1=--1-5=n-` or `--1=-1--8=--1=n=`
Chords: Bright grand, Electric piano, House organ, Suitcase piano. around 64. `x=-x=-x=--x=-x=-` or `X==---x==---x=--` or `--x=--x=-x=---x=`
Pad: Warm pad, Strings. around 62. `X===============`
Strings: Strings, Slow strings. around 72. `X===============`
Pluck: Marimba, Clavinet, Harp. around 72. `1-32-1-3-2-31-4-` or `--1--2--3--1-2--`
Lead: Vocal chops, Vibraphone, Flute, Alto sax. around 72. `x=-x=-x===------x=-x=-x=x===----` or `------x=x=x=--------x=x===x=====`
Starting mix: Kick 0.88/0.734; Clap 0.66/1.18; Hat 0.58/1 pan 0.1; Open hat 0.6/0.898 pan 0.1; Shaker 0.5/0.929 pan -0.2; Conga 0.5/0.973 pan 0.25; Bass = Funk bass 0.695/1.25; Chords = Bright grand 0.609/1.25; Pad = Warm pad 0.6/1.1; Strings 0.6/0.908; Pluck = Marimba 0.6/1.09; Lead = Vocal chops 0.6/1.02; Crash = Crash cymbal 0.45/1.07; Riser 0.65/0.791; Impact 0.5/0.747; Reverb insert 0.908; master Comp makeup 8
Duck (depth/release): Bass 0.55/0.1 s, Chords 0.55/0.1 s, Pad 0.55/0.1 s, Strings 0.55/0.1 s
Tips: Change little and slowly: open filters, add a layer every 8 bars. Duck chords and bass to the kick. Piano house: House piano, major. Deep: Electric piano, minor ninths, softer.
Avoid: A busy bass on the same step as every kick. Trap hat rolls. Changing the chords or drums every 4 bars.

Song types:
- Deep house beat (Warm, soft and hypnotic): bpm 122; arrangement club_slow_burn; sounds chords Electric piano, pad Warm pad, bass House bass; chords [Bands: band7 HighCut, band7_freq 3500; Chorus: chorus_mix 0.3]; bass [Bands: band7 HighCut, band7_freq 900]; levels chords +1 dB, Clap -2 dB. Use min9 and min11 chords.
- Piano house beat (Bright, joyful piano chords in the lead): bpm 125; scale major; sounds chords Bright grand; chords [Eq: mid 2, mid_freq 2500]; levels chords +2.5 dB
- Hard house (Pounding kick, a bass that jumps between the kicks, hoovers and rolling snares): bpm 150; scale minor; swing 0; sounds bass House bass, lead Hoover, chords House piano; without pad, strings, pluck; Kick `X---X---X---X---`; Clap `----X-------X---`; Open hat `--X---X---X---X-`; no Conga; no Shaker; bass `--1---1---1---1-` or `--1---1---1--11-`; Kick [Clipper: clipper_gain 4; Drive: drive 4]; bass [Drive: drive 8; Shaper: shaper_sustain -0.5]; lead [Width: width 1.4]; levels bass +2 dB, lead +2 dB, Kick +1 dB. Add a snare roll of 2 bars before each main part and one shouted sample. Original tracks run 145 to 155 BPM and last 6 minutes or more.
- Tech house (Bass groove and percussion, hardly any chords): bpm 126; sounds bass House bass; without pad, strings, chords; bass [Drive: drive 4; Shaper: shaper_sustain -0.4]; Kick [Shaper: shaper_sustain -0.2]; levels bass +2 dB, Shaker +2 dB. The bass line plays short off-beat notes with one odd note at the end of every two bars.
- French house beat (A filtered disco loop): bpm 123; sounds bass Funk bass, strings Strings, chords Clavinet; chords [Phaser: phaser_rate 0.15, phaser_mix 0.45; Comp: threshold -30]; strings [Duck: duck 0.75, duck_release 0.2]; levels strings +3 dB. Automate a low-pass on the strings from 300 Hz to 12000 Hz over 16 bars.
- Bass house (House drums with a talking, metallic bass hook): bpm 126; sounds bass Growl bass; without pad, strings; bass [Drive: drive 10; Shaper: shaper_sustain -0.4; Width: width 0]; levels bass +2.5 dB, chords -3 dB
- Tropical house (Relaxed and sunny, with a flute or steel drum as the hook): bpm 116; scale major; sounds lead Pan flute, pluck Marimba, chords Soft piano; bass [Bands: band7 HighCut, band7_freq 900]; levels Kick -1.5 dB, lead +2 dB
- Acid house (One squelching bass line, changed by hand for minutes): bpm 122; sounds bass Acid bass; without strings, pad, lead; bass [Drive: drive 8; instrument resonance 0.8, env_amount 3, env_decay 0.3]; levels bass +2 dB. Automate the bass's cutoff between 200 and 2000 Hz over 16 bars, then raise resonance.
- Progressive house (Slow builds, long melodies, wide pads): bpm 123; arrangement club_slow_burn; sounds chords Suitcase piano, pluck Marimba; pad [Width: width 1.8]; pluck [Delay: delay_mix 0.4, feedback 0.5]; levels pluck +2 dB
