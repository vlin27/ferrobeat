# Ambient
Also: ambient, drone, meditation, sleep, soundscape, relaxing, space. Slow and spacious, with few or no drums.

Defines it: Sound as a place. No beat has to be there. Long notes, long reverb, slow change. Nothing starts or stops suddenly.
Tempo 60 to 90, usual 70. Swing 0 to 0. Scale major or lydian or dorian. Chord rounds: major_soul, minor_soul, minor_dark, 2 bars per chord. Arrangement: drift. Kit: Lo-fi. Aim for about -15 LUFS.
Beat 1: Kick `X---------------` Rim `------------------------x-------` Shaker `--o---o---o---o-`
Beat 2: Shaker `o-o-o-o-o-o-o-o-` Rim `------------------x-----------x-`
Light drums (intro, break): Shaker
Bass: Sub bass, Cello. lowest 33; mono; glide 0.2. `1=============================--`
Chords: Soft piano, Grand piano, Electric piano, Harp. around 66; each note of a chord 1 steps later than the one before. `x===========----` or `x=======----x===`
Pad: Glass pad, Warm pad, Choir pad, Slow strings. around 62. `X===============`
Strings: Slow strings, Strings. around 70. `X===============`
Pluck: Music box, Vibraphone, Kalimba, Harp. around 78. `1-----3-----2---` or `--1-----4---2---`
Lead: Flute, Cello, Violin, French horns. around 72; mono; glide 0.1. `x=======x===x===================` or `--------x===========x===========`
Reverb sends that differ: chords 0.7, pad 0.7, pluck 0.8, lead 0.8
Starting mix: Kick 0.88/0.8; Rim 0.5/0.8 pan -0.2; Shaker 0.578/1.25 pan -0.25; Bass = Sub bass 0.6/0.693; Chords = Harp 0.6/1.13; Pad = Slow strings 0.602/1.25; Strings 0.6/0.768; Pluck = Vibraphone 0.652/1.25; Lead = Flute 0.6/0.838; Crash = Crash cymbal 0.45/0.8; Riser 0.65/0.8; Impact 0.5/0.747; Reverb insert 0.432; master Comp makeup 4.6
Duck (depth/release): Bass 0.55/0.15 s
Tips: Long notes, long reverb, slow filter movement. Remove the drums entirely for sleep or meditation. Cinematic: Slow strings, Epic choir, Impact at the start of sections. Give it time.
Avoid: Loud drums. Short, dry sounds. Compression that makes everything equally loud.

Song types:
- Sleep and meditation (No drums, no surprises, very low contrast): bpm 60; without drums, lead, pluck, effects; pad [Bands: band7 HighCut, band7_freq 2000]
- Space ambient (Cold, vast and slightly frightening): bpm 66; scale minor; sounds pad Glass pad; without drums, chords; pad [Phaser: phaser_rate 0.03, phaser_mix 0.5; Width: width 2]; reverb [Reverb: size 0.98]
- Piano ambient (A close, felt piano in a soft cloud): bpm 72; sounds chords Soft piano, pad Slow strings; without drums, bass, effects; chords [instrument damping 0.35, knock 1.8]; levels chords +4 dB, pad -2 dB. Give the piano rubato: humanize with steps 0.4.
