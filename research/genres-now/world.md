# World
Also: world, world music, arabic, middle eastern, turkish, indian, bollywood, bhangra, asian, japanese, chinese, oriental, tribal, ethnic, flamenco, balkan. Traditional instruments over hand drums and a held drone.

Defines it: Every tradition has its own instruments, scales and drum patterns. Choose one place and stay with it. A held low note, the drone, often replaces changing chords. The melody carries everything and is full of small slides and turns.
Tempo 76 to 112, usual 94. Swing 0 to 0.1. Scale phrygian dominant or minor pentatonic or dorian. Chord rounds: major_hijaz, minor_open, 2 bars per chord. Arrangement: drift or song. Kit: World percussion. Aim for about -12 LUFS.
Beat 1: Djembe low `X-------X-------` Djembe slap `--x---x-----x---` Tabla high `o-o-o-o-o-o-o-o-`
Beat 2: Djembe low `X-----x-X-------` Djembe slap `--x-x-----x-x-x-` Tabla high `xoxxoxxoxoxxoxxo`
Light drums (intro, break): Tabla high
Bass: Sub bass, Cello. lowest 29; mono. `1=======1=======` or `1=====--1=1=====`. fx Comp: threshold -20, ratio 2, comp_attack 0.02, makeup 2
Chords: Oud, Nylon guitar, Koto. around 60; root and fifth only. `x---x-x---x-x---` or `x-----x-x-------`. fx Comp: threshold -20, ratio 2, comp_attack 0.02, makeup 2
Pad: Tanpura, Low string drone, Warm pad. around 55; root and fifth only. `X===============`
Strings: Strings, Harmonium. around 64; root and fifth only. `X=======x=======`. fx Comp: threshold -20, ratio 2, comp_attack 0.02, makeup 2
Pluck: Qanun, Kora, Koto. around 70. `1-2-3-2-1-3-2-3-`
Lead: Ney, Duduk, Oud. around 69; mono; glide 0.06. `x===x-x-x=x=x===x-x-x===x=======` or `x=======x-xxx===x=x=x-x-x=======`. fx Comp: threshold -20, ratio 2, comp_attack 0.02, makeup 2
Leave out: effects
Starting mix: Tabla high 0.65/0.872 pan 0.1; Djembe low 0.825/1.25 pan -0.2; Djembe slap 0.826/1.25 pan -0.2; Bass = Sub bass 0.6/1.09; Chords = Nylon guitar 0.6/0.973; Pad = Tanpura 0.602/1.25; Strings = Harmonium 0.6/0.867; Pluck = Qanun 0.6/1.16; Lead = Ney 0.749/1.25; Reverb insert 0.89; master Comp makeup 6.5
Duck (depth/release): none
Tips: One melody with ornaments over a drone, not chord changes. Pick the instruments of one place and stay there.
Avoid: Mixing instruments of different continents by accident. Western pop chords under a melody with half steps. Drums straight on the grid at one loudness.

Song types:
- Arabic beat (Oud and flute over a deep and a sharp drum hit): bpm 96; scale phrygian dominant; sounds lead Ney, chords Oud, pluck Qanun; Djembe low `X-------X-------`; Djembe slap `--x---x-----x---`; levels lead +1 dB. Decorate long notes with a quick note above. Quarter tones need set_channel tuning on single notes.
- Bollywood beat (Tabla, sitar and strings): bpm 100; scale dorian; sounds lead Bansuri, chords Sitar, pad Tanpura, strings Strings; levels strings +3 dB
- Bhangra beat (Swung, heavy double drum for dancing): bpm 100; scale minor; swing 0.5; sounds lead Harmonium, chords Sitar; Djembe low `X--x--X-X--x--X-`; Djembe slap `-xx-xx-x-xx-xx-x`; Djembe low [Eq: low 4]; levels Djembe low +3 dB
- Japanese calm (Plucked zither and bamboo flute with much silence): bpm 72; scale minor pentatonic; sounds lead Shakuhachi, chords Koto, pluck Koto, pad Warm pad; without drums; reverb [Reverb: size 0.8]; levels lead +1 dB. For China use Guzheng, Erhu and Pipa with a major pentatonic scale.
- Flamenco beat (Fiery nylon guitar and claps): bpm 108; scale phrygian dominant; sounds chords Nylon guitar, lead Nylon guitar, pluck Nylon guitar; without pad, strings; levels chords +2 dB. Add a Hand claps channel on the off-beats.
- Tribal drums (Drums and a drone, almost no melody): bpm 104; sounds pad Didgeridoo; without chords, strings, pluck, lead; levels Djembe low +2 dB. Layer three drum rows of different lengths, such as 12, 16 and 10 steps.
