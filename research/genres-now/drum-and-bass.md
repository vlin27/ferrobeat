# Drum and bass
Also: dnb, drum n bass, drum & bass, d&b, roller, rollers, jump up. Fast two-step breaks over a heavy rolling bass.

Defines it: Fast broken drums, around 174 BPM, with the snare on beats 2 and 4, so the drums run while the harmony moves at half that speed. The bass is the main character: a clean sub nobody notices and a moving, gritty layer above it. Tension comes from sections: a sparse intro, a build, then everything at once at the drop.
Tempo 172 to 176, usual 174. Swing 0 to 0.1. Scale minor. Chord rounds: minor_dark, minor_vamp, 2 bars per chord. Arrangement: drop or drop_early. Kit: Drum and bass. Aim for about -10 LUFS.
Beat 1: Kick `X---------X-----` Snare `----X-------X---` Hat `x-x-x-x-x-x-x-xo` Ride `--x---x---x---x-`
Beat 2: Kick `X---------X-----X--x------X-----` Snare `----X-------X---` Ghost snare `-------o-o------o------o-o----o-` Hat `xoxoxoxoxoxoxoxo`
Beat 3: Kick `X-----X---X-----X---------X--x--` Snare `----X-------X---` Ghost snare `-------o-------o-o-----o-o------` Hat `x-xox-x-x-xox-xx` Ride `x---x---x---x---`
Light drums (intro, break): Hat, Ride. Fills: Snare `----X--X--X-X-xX` / Snare `----X-----xxXxXX` Kick `X---------------` / Snare `----X-------X---` Kick `X-----X---X-----` Hat `--------x-x-xxxx`
Bass: Reese bass, Growl bass, Wobble bass. lowest 29; mono; add a second channel with Sub bass on the same notes; glide 0.05. `1=====1=--1=1===1===--8=1===n===` or `1==1==1=--1==1==1==3==1=--5==n==` or `1=======--1=====1=====5=--1==n==`. fx Eq: high -6
Chords: Dark piano, Suitcase piano, Soft piano. around 62. `X-----x---------` or `x---------X-----`
Pad: Dark pad, Choir pad, Glass pad. around 60. `X===============`
Pluck: Harp, Vibraphone, Music box. around 72. `1--3--2--4--3-2-` or `1-3-2-4-1-3-2-5-`
Lead: Upright piano, Cello, Dark lead. around 70. `x===--x=--x=====----x=x=--x=====` or `x=====x===x===--x=====x=x=======`
Starting mix: Kick 0.88/0.643; Snare 0.8/0.677; Ghost snare 0.5/1.02; Hat 0.62/0.847 pan 0.12; Ride 0.52/0.625 pan -0.2; Bass = Reese bass 0.816/1.25; Sub = Sub bass 0.663/1.25; Chords = Dark piano 0.6/1.14; Pad = Choir pad 0.6/0.828; Pluck = Music box 0.6/0.967; Lead = Upright piano 0.6/1.01; Crash = Crash cymbal 0.45/1.12; Riser 0.65/0.8; Impact 0.5/0.725; Reverb insert 0.852; master Comp makeup 7.3
Duck (depth/release): Bass 0.55/0.08 s, Sub 0.55/0.09 s
Tips: Darker and heavier: Reese or Growl bass, no major chords, fewer pads. Lighter: use the subgenre Liquid drum and bass below. Keep the snare on beats 2 and 4 and the bass below 100 Hz in mono.
Avoid: A kick on every beat. That is house or techno at the wrong speed. Stereo or reverb below 100 Hz: it makes the low end weak on big speakers. Ride and crash cymbals as loud as the snare. They turn into noise at this speed. Long low piano chords under the bass: both sit at 100 to 400 Hz and blur.

Song types:
- Neurofunk (Cold, technical and aggressive, with a bass that changes shape every bar): bpm 174; sounds bass Reese bass, chords Dark piano; without pluck, strings; bass [Drive: drive 14, drive_hard true; Phaser: phaser_rate 0.12, phaser_feedback 0.6, phaser_mix 0.35; Multi: multi_lift 0.4, multi_mix 0.6; instrument lfo_sync true, lfo_steps 3, lfo_cutoff 2.5]; Snare [Shaper: shaper_attack 0.4, shaper_sustain -0.2; Clipper: clipper_gain 3, clipper_ceiling -6]; levels bass +4 dB, Sub -2 dB, pad -4 dB, chords -3 dB. Automate the bass's cutoff or lfo_steps so no two bars growl the same way. Leave short holes before the snare.
- Jump up (Playful and bouncy, with a loud, simple bass riff that answers itself): bpm 175; sounds bass Wobble bass; without strings, pluck, pad; bass [Drive: drive 10; instrument lfo_sync true, lfo_steps 2, lfo_cutoff 3, resonance 0.4]; Kick [Shaper: shaper_attack 0.3]; levels bass +2 dB, chords -4 dB. Write the bass as question and answer: one bar low, one bar an octave up. Repeat it exactly.
- Roller (Steady and hypnotic: one bass phrase that keeps rolling, small changes only): bpm 174; sounds bass Reese bass; without strings; bass [Drive: drive 3; Bands: band7 HighCut, band7_freq 900; Duck: duck 0.6; instrument detune 14, cutoff 420]; Hat [Eq: high -3]; levels lead -3 dB, chords -2 dB. Ghost snares carry the roll. Change one thing every 8 bars and never the bass rhythm.
- Dancefloor drum and bass (Big, bright and melodic, made for large rooms): bpm 174; sounds bass Reese bass, chords Supersaw chords, lead Supersaw; chords [Duck: duck_from Kick, duck 0.55, duck_release 0.14; Width: width 1.6]; lead [Eq: mid 2, mid_freq 3000]; levels lead +1.5 dB. The melody in the breakdown returns in the drop, one octave up.

## Liquid drum and bass
A subgenre of drum and bass, with its own drums, chords and sounds. For any liquid request use this section, not the numbers above.
Also: liquid, liquid dnb, liquid drum and bass, soulful dnb, atmospheric dnb, intelligent dnb. Smooth, musical drum and bass: rolling breaks, warm sub, piano and pads.

Defines it: The speed of drum and bass with the feeling of soul or jazz: real-sounding keys, warm sub, soft pads. Drums roll but stay behind the music. Ghost notes, very quiet snare hits between the main ones, make the roll. Chords are rich, with sevenths and ninths, and change slowly.
Tempo 172 to 175, usual 174. Swing 0.05 to 0.14. Scale minor. Chord rounds: minor_soul, minor_vamp, major_soul, 2 bars per chord. Arrangement: drop or drop_early. Kit: Studio drums. Aim for about -10 LUFS.
Beat 1: Kick `X---------X-----` Snare `----X-------X---` Ghost snare `-------o-o-------------o-o----o-` Hat `xoxoxoxoxoxoxoxo` Shaker `x-x-x-xox-x-x-xo`
Beat 2: Kick `X---------X-----X--x------X-----` Snare `----X-------X---` Ghost snare `--o----o-o---o----o----o-oo---o-` Hat `xoXoxoXoxoXoxoXo` Ride `--o---o---o---o-`
Beat 3: Kick `X---------X-----` Snare `----X-------X---` Ghost snare `-------o-o------` Hat `X-o-x-o-X-o-x-ox` Shaker `x-o-x-oxoxo-x-o-` Rim `---------------------------x--x-`
Light drums (intro, break): Hat, Shaker. Fills: Snare `----X--X--X-X-xX` / Snare `----X-----xxXxXX` Kick `X---------------` / Snare `----X-------X---` Kick `X-----X---X-----` Hat `--------x-x-xxxx`
Bass: Sub bass. lowest 28; mono; glide 0.05. `1========-1====-1======-1==-n===` or `1=======--1===5-1=====-8-1===n==` or `1=========1=====1=======1===5===`
Chords: Grand piano, Soft piano, Electric piano, Suitcase piano, Dark piano. around 64; each note of a chord 0.12 steps later than the one before. `X=====-x==--x====-x==-x====-----` or `X=========--x===----x=====------` or `x===============--x=====x=======`
Pad: Warm pad, Choir pad, Glass pad, Dark pad. around 60. `X===============`
Strings: Slow strings, Strings. around 70. `X===============`
Pluck: Harp, Music box, Vibraphone. around 76. `1-23-14-2-31-4-2` or `1--2--3--4--3-2-`
Lead: Flute, Alto sax, Trumpet, Vocal chops, Upright piano. around 74; mono; glide 0.05. `x=====x=x=====x=x===========----` or `----x===x=x=====x=======x=======` or `x=======--x===x=x=============--`
Starting mix: Kick 1.07/1.25; Snare 0.8/1.18; Hat 0.5/1.15 pan 0.25; Ride 0.42/1.06 pan -0.3; Ghost snare = Studio snare 0.6/1.16; Shaker 0.6/0.697; Bass = Sub bass 0.6/1.14; Chords = Grand piano 0.6/1.15; Pad = Glass pad 0.6/0.755; Strings = Slow strings 0.6/0.773; Pluck = Harp 0.6/0.99; Lead = Alto sax 0.6/0.919; Crash = Studio crash 0.634/1.25; Riser 0.65/0.795; Impact 0.5/0.725; Reverb insert 0.76; master Comp makeup 7.7
Duck (depth/release): Bass 0.55/0.08 s, Pad 0.55/0.08 s
Tips: For a dark, cold track use the dark mood below. Warm liquid: electric piano, strings and flute, brighter filters. Vary the ghost snares; they make the break roll.
Avoid: Gritty Reese or growl basses as the main bass. Shiny detuned synth chords when the person asked for something serious: they sound cheap here. Prefer measured pianos. A loud ride or shaker running through the whole song.

Song types:
- Soulful liquid (Warm and hopeful, with electric piano and room for a voice): bpm 174; sounds chords Suitcase piano, pad Warm pad; chords [Eq: mid 1.5, mid_freq 400; Chorus: chorus_mix 0.25, chorus_depth 0.3]; bass [Drive: drive 3]; levels lead -1 dB
- Jazzy liquid (A small jazz band at double speed): bpm 172; kit Jazz drums; sounds chords Grand piano, lead Alto sax, bass Upright bass; lead [Delay: feedback 0.1; Width: width 0.8]; Hat [Eq: high -3]; levels Hat -2 dB. Humanize the piano and sax: loudness 0.15, time 0.1.
- Atmospheric drum and bass (Wide pads and distance, drums as a pulse underneath): bpm 170; sounds pad Glass pad, lead Flute; reverb [Reverb: size 0.92, predelay 0.04]; pad [Phaser: phaser_rate 0.05, phaser_mix 0.3; Width: width 1.8]; levels pad +3 dB, lead -2 dB, Snare -1.5 dB. Let the intro last 16 bars or more without drums.

### Dark mood of liquid drum and bass
Not a genre: this is liquid drum and bass played dark. Use it when the person asks for dark, cold, deep or minimal liquid ("dark liquid"). Use these lists instead of those of the liquid section. There is no pluck, shaker or ride here. Cold, sparse drum and bass: a long, very low bass note, few drums, piano far away.

Defines it: Drum and bass by what is left out: a long, very low note, dry and quiet drums, and a piano that sounds far away. The bass is one long held note at a time, with rests. The silence is part of the line. Cold, not warm: plain minor chords, few notes, hardly any treble.
Tempo 172 to 175, usual 174. Swing 0.04 to 0.08. Scale minor. Chord rounds: minor_cold, 2 bars per chord. Arrangement: drop or drop_early. Kit: Studio drums. Aim for about -11 LUFS.
Beat 1: Kick `X---------X-----` Snare `----X-------X---` Hat `x-o-x-o-x-o-x-o-`
Beat 2: Kick `X---------X-----` Snare `----X-------X---` Ghost snare `---------o-------------o-o------` Hat `x-o-x-o-x-o-x-o-`
Beat 3: Kick `X---------X-----` Snare `----X-------X---` Hat `x-o-x-o-x-o-x-oo` Rim `--------------------------x-----`
Light drums (intro, break): Hat. Fills: Snare `----X-----------` Kick `X---------X-----` Hat `x-o-x-----------` / Snare `----X-------X---` Kick `X---------------`
Bass: Sub bass. lowest 25; mono; glide 0.05. `1===============1===============` or `1=======================1=======` or `1=========1=====1=========1=====`. fx Drive: drive 2.5
Chords: Dark piano, Soft piano, Upright piano. around 58; each note of a chord 0.4 steps later than the one before. `--x=========----` or `x=============------x=======----` or `----x=======----------x=====----`. fx Filter: filter_freq 2600
Pad: Dark pad, Choir pad. around 56. `X===============`. fx Filter: filter Low, filter_freq 800
Strings: Slow strings. around 62. `X===============`
Lead: Dark lead, Cello. around 64; mono; glide 0.07. `----x=======x=======------------` or `x===========--------x=======----`
Leave out: riser
Starting mix: Kick 1.06/1.25; Snare 0.8/1.08; Hat 0.543/1.25 pan 0.25; Ghost snare = Studio snare 0.6/0.898; Bass = Sub bass 0.6/1.06; Chords = Dark piano 0.6/0.924; Pad = Choir pad 0.648/1.25; Strings = Slow strings 0.6/0.583; Lead = Dark lead 0.6/0.764; Crash = Studio crash 0.45/1.24; Impact 0.5/0.725; Reverb insert 1.13; master Comp makeup 8.4
Duck (depth/release): Bass 0.55/0.08 s, Pad 0.55/0.08 s
Tips: Darkness comes from what is left out. One long sub note per chord, about 35 to 60 Hz, dipping at every kick and snare, and little between 120 and 500 Hz to hide it. Minor chords that change slowly, low piano notes with space between them. No shaker, ride, harp, riser or busy fills. For more movement in the bass use Reese bass, or Wobble bass with lfo_steps 8.
Avoid: Shaker, ride, harp, risers and busy drum fills: they make it sound cheerful or busy. Major chords or bright plucks. Much sound between 120 and 500 Hz. It hides the sub and warms the track. Loud, long kicks: a short kick leaves the low note alone.

Song types:
- Deep and minimal (Almost nothing: sub, drums and one distant sound): bpm 172; without lead, strings, ride, shaker; bass [Drive: drive 2; Bands: band7 HighCut, band7_freq 180; Duck: duck 0.65, duck_release 0.12]; chords [Bands: band7 HighCut, band7_freq 1800; Width: width 1.2]; levels bass +1 dB, Snare -2 dB, Hat -3 dB, chords -2 dB. Take notes away until it feels too empty, then put one back.
- Melancholic piano (A lonely piano leads and the drums follow): bpm 174; sounds chords Soft piano; without pluck; chords [Bands: band7 HighCut, band7_freq 3200; instrument damping 0.4, knock 1.4]; reverb [Reverb: size 0.85, damp 0.65, predelay 0.035]; levels chords +2 dB, Snare -1.5 dB, Hat -2 dB. Keep the chords low, around C3 to C5, two or three notes at a time.
- Dark roller (The same mood with a moving bass that pushes forward): bpm 174; sounds bass Reese bass; without strings; bass [Bands: band7 HighCut, band7_freq 700; Drive: drive 4; instrument detune 12, lfo_rate 0.15, lfo_cutoff 0.6]; levels pad -2 dB. Put clean Sub bass under the Reese on its own channel and cut the Reese below 95 Hz.
