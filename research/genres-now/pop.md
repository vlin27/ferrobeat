# Pop
Also: pop, dance pop, top 40, radio, kpop, k-pop, hyperpop, happy, upbeat, catchy. Clear, bright and catchy.

Defines it: One idea people remember after one listen, repeated. Clear contrast: thin verse, full hook. Bright, clean and balanced.
Tempo 96 to 128, usual 112. Swing 0 to 0.1. Scale major. Chord rounds: major_pop, minor_pop, 1 bar per chord. Arrangement: song or song_hook_first. Kit: Electro 808. Aim for about -10 LUFS.
Beat 1: Kick `X-----X-X-------` Clap `----X-------X---` Hat `x-x-x-x-x-x-x-x-`
Beat 2: Kick `X---X---X---X---` Clap `----X-------X---` Open hat `--x---x---x---x-` Hat `xoxoxoxoxoxoxoxo`
Beat 3: Kick `X------XX-------` Snap `----X-------X---` Hat `x-xxx-xxx-xxx-x-`
Light drums (intro, break): Snap, Hat
Bass: Synthwave bass, Finger bass, Sub bass. lowest 30; mono. `1-1-1-1-1-1-1-1-` or `1=====1=1=======` or `--1=--1=--1=--1=`
Chords: Grand piano, Soft piano, Steel guitar, Supersaw chords. around 65. `X===X===X===X===` or `X=====x=x=====x=` or `X===============`
Pad: Warm pad, Choir oohs, Choir pad. around 62. `X===============`
Strings: Strings. around 74. `X===============`
Pluck: Harp, Marimba, Pizzicato strings. around 74. `1-3-2-3-1-3-2-4-` or `1--3--2-1--3--4-`
Lead: Vocal chops, Flute, Upright piano, Lead guitar. around 76. `x=x=x===x=x=x===x=x=x=x=x=======` or `x===x=x===x=x===x===x=x=x=======`
Starting mix: Kick 0.88/0.673; Clap 0.623/1.25; Hat 0.599/1.25 pan 0.1; Open hat 0.46/1.22 pan 0.1; Bass = Sub bass 0.602/1.25; Chords = Grand piano 0.671/1.25; Pad = Warm pad 0.6/1.13; Strings 0.6/0.755; Pluck = Harp 0.605/1.25; Lead = Vocal chops 0.6/1.07; Crash = Crash cymbal 0.45/1.1; Riser 0.65/0.786; Impact 0.5/0.747; Reverb insert 0.857; master Comp makeup 8
Duck (depth/release): Bass 0.55/0.11 s, Chords 0.55/0.11 s, Pad 0.55/0.11 s
Tips: One simple hook, repeated. Fewer parts in the verse, everything in the hook. Hyperpop: 150 or faster, Supersaw and heavy drive. Ballad: Grand piano, Strings, about 70 BPM, no hats.
Avoid: Two melodies at once. Long intros. A verse as full as the hook.

Song types:
- Dance pop beat (Club drums under a pop song): bpm 122; sounds chords Supersaw chords, bass Synthwave bass; chords [Duck: duck 0.6, duck_release 0.16]; levels lead +1 dB
- Pop ballad (Piano and strings, emotion first): bpm 70; sounds chords Grand piano, bass Finger bass, strings Strings; without hat, pluck; chords [Width: width 1.4]; reverb [Reverb: size 0.82]; levels chords +2.5 dB, Kick -3 dB, Clap -3 dB
- Hyperpop beat (Everything too much: fast, bright and distorted): bpm 160; sounds chords Supersaw chords, bass Synthwave bass, lead Vocal chops; bass [Drive: drive 18, drive_hard true]; chords [Multi: multi_lift 0.5; Crush: crush_bits 10, crush_mix 0.25]; levels bass +2.5 dB
- Acoustic pop (A guitar, light drums, close and honest): bpm 98; kit Studio drums; sounds chords Steel guitar, bass Finger bass, lead Upright piano; chords [Width: width 1.3; Eq: mid -1.5, mid_freq 300]; levels chords +2.5 dB
