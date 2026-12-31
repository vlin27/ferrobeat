# Bossa nova
Also: bossa, bossa nova, samba, brazilian jazz, lounge, mpb. Whispering nylon guitar over a soft rim pattern.

Defines it: A nylon guitar plays soft, broken chords and carries the song. The side of the snare taps a pattern like the clave, very quietly. Chords have sevenths and ninths and move by small steps.
Tempo 60 to 74, usual 66. Swing 0 to 0.08. Scale major or minor. Chord rounds: major_bossa, minor_jazz, 1 bar per chord. Arrangement: jazz. Kit: Jazz drums. Aim for about -15 LUFS.
Beat 1: Kick `x--xx--xx--xx--x` Rim `x--x--x---x--x--` Hat `oooooooooooooooo`
Beat 2: Kick `x--xx--xx--xx--x` Rim `--x--x--x--x--x-` Hat `xoxoxoxoxoxoxoxo` Shaker `o-ooo-ooo-ooo-oo`
Light drums (intro, break): Hat, Shaker
Bass: Upright bass, Fretless bass. lowest 31; mono. `1==55==11==55==1`. fx Comp: threshold -20, ratio 2, comp_attack 0.02, makeup 2
Chords: Nylon guitar, Jazz guitar. around 62; each note of a chord 0.08 steps later than the one before. `x--x--x---x--x--` or `x--x-x----x--x--`. fx Comp: threshold -20, ratio 2, comp_attack 0.02, makeup 2
Strings: Slow strings, Flugelhorn. around 66. `X===============`. fx Comp: threshold -20, ratio 2, comp_attack 0.02, makeup 2
Pluck: Vibraphone, Soft piano. around 74. `--1---3---2-----` or `----2--3--1-----`
Lead: Flute, Flugelhorn, Tenor sax. around 72. `x===--x=x=====--x=x=x=======----` or `----x=x=x=====x=x===------------`. fx Comp: threshold -20, ratio 2, comp_attack 0.02, makeup 2
Leave out: effects
Starting mix: Kick 0.88/0.514; Side stick 0.821/1.25 pan 0.05; Hat 0.472/1.25 pan 0.25; Shaker 0.6/0.919; Bass = Upright bass 0.88/1.25; Chords = Jazz guitar 0.6/1.22; Strings = Slow strings 0.6/0.805; Pluck = Vibraphone 0.6/0.8; Lead = Flute 0.749/1.25; Reverb insert 0.855; master Comp makeup 3.4
Duck (depth/release): Bass 0.55/0.15 s
Tips: The tempo here is half of the usual count, unless the song type says otherwise: 66 is felt as 132. Everything is played softly. Samba: 50 here, much louder percussion.
Avoid: Loud drums. Triads without a seventh. Large reverb.

Song types:
- Classic bossa (Intimate and sunny): bpm 64; without strings; chords [Width: width 0.6]; levels chords +1.5 dB
- Lounge bossa (Polished, with vibraphone and strings): bpm 68; sounds lead Vibraphone, pluck Soft piano; levels lead +1 dB
- Samba beat (Loud, fast, many drums): bpm 104; scale major; Kick `x---X---x---X---`; Shaker `XxxXXxxXXxxXXxxX`; levels Kick +6 dB, Shaker +5 dB. Here the tempo is the normal count. Add Conga and Tambourine channels.
- Electronic bossa (Bossa guitar over a soft programmed beat): bpm 62; kit Lo-fi; sounds bass Sub bass; levels Kick +3 dB
