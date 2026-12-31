# Orchestral
Also: orchestra, orchestral, classical, symphony, symphonic, film score, film music, soundtrack, score, cinematic, film, trailer, string quartet, fantasy. Strings, brass and percussion that grow from one line to everything.

Defines it: Many players of a few families: strings, woodwinds, brass, percussion. Loudness changes all the time, and that is what moves the listener. One theme returns in different instruments.
Tempo 60 to 120, usual 84. Swing 0 to 0. Scale minor or harmonic minor or major. Chord rounds: minor_dark, minor_pop, major_soul, 2 bars per chord. Arrangement: score or drift. Kit: Orchestral percussion. Aim for about -16 LUFS.
Beat 1: Timpani `X-------X-----x-` Bass drum `X---------------`
Beat 2: Timpani `X-----x-X-----xx` Bass drum `X-------x-------` Taiko `X--x--x-X--x--x-`
Light drums (intro, break): Timpani
Bass: Double basses, Cellos, Cello. lowest 29. `1===============` or `1=======5=======`. fx Comp: threshold -20, ratio 2, comp_attack 0.02, makeup 2
Chords: French horns, Soft brass, Epic brass. around 58. `X===============` or `X=======x=======`. fx Comp: threshold -20, ratio 2, comp_attack 0.02, makeup 2
Pad: Slow strings, Choir oohs. around 62. `X===============`
Strings: Marcato strings, Violas. around 62. `x-xxx-xxx-xxx-xx` or `xxxxxxxxxxxxxxxx`. fx Comp: threshold -20, ratio 2, comp_attack 0.02, makeup 2
Pluck: Harp, Pizzicato strings, Celesta. around 72. `1-2-3-4-5-4-3-2-` or `1---3---2---4---`
Lead: Violins, French horns, Flute, Trumpet. around 74. `x=======x===x===x===============` or `x===x===x=======x===x===========`. fx Comp: threshold -20, ratio 2, comp_attack 0.02, makeup 2
Reverb sends that differ: chords 0.6, pad 0.6, strings 0.55, pluck 0.7, lead 0.6
Leave out: effects
Starting mix: Bass drum 0.924/1.25; Taiko 0.976/1.25; Timpani 0.683/1.25; Bass = Double basses 0.6/1; Chords = Soft brass 0.6/0.913; Pad = Slow strings 0.6/1.24; Strings = Marcato strings 0.6/1.14; Pluck = Harp 0.623/1.25; Lead = Violins 0.711/1.25; Reverb insert 0.614; master Comp makeup 2.5
Duck (depth/release): none
Tips: No steady drum beat. Loudness is the arrangement: automate it so that phrases swell and fade. Give each family its own range, with basses low and flutes high.
Avoid: A steady pop drum beat. Everybody playing all the time. Side-chain pumping and hard limiting.

Song types:
- Epic trailer (Huge drums, brass and choir): bpm 90; scale minor; sounds chords Epic brass, pad Epic choir, strings Marcato strings; Taiko `X--X--X-X--XX-X-`; Bass drum `X-------X-------`; reverb [Reverb: size 0.92]; Taiko [Eq: low 3]; levels Taiko +4 dB, chords +2 dB, strings +2 dB. Put Big impact on the first beat of each climax and leave half a bar of silence before it.
- Film score (Quiet, emotional, grows slowly): bpm 68; sounds chords Soft piano, pad Slow strings, lead Cello; chords [Eq: high -3]; levels chords +2 dB. Automate the volume of the strings over 16 bars, from almost nothing.
- Classical chamber (Few players, clear lines, no modern lows): bpm 96; scale major; sounds bass Cello, chords String quartet, pad Violas, lead Violin, pluck Harpsichord; without drums; reverb [Reverb: size 0.6]. Write the inner voices by hand, so each instrument has a tune of its own.
- Fantasy adventure (Bright brass, harp and bells): bpm 108; scale lydian; sounds lead French horns, pluck Celesta; levels pluck +3 dB, lead +1.5 dB
- Horror score (No clear key, sudden sounds, silence): bpm 60; scale locrian; sounds pad Tremolo strings, strings Bowed glass, lead Whispering choir, pluck Music box; without chords; strings [Reverb: reverb_mix 0.5]; levels pad -3 dB. Add notes a half step apart in the high strings. Use Big impact twice in the song, after silence.
