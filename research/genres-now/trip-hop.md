# Trip-hop
Also: trip hop, trip-hop, triphop, downtempo, bristol, chillout, downbeat. Slow, dusty drums under a smoky, cinematic mood.

Defines it: Hip-hop drums slowed down and made dusty. A mood from film music: strings, minor chords, one lonely instrument. Few parts, heard through haze.
Tempo 72 to 96, usual 84. Swing 0.2 to 0.4. Scale minor or dorian. Chord rounds: minor_dark, minor_vamp, 2 bars per chord. Arrangement: song or song_hook_first. Kit: Boom bap. Aim for about -12 LUFS.
Beat 1: Kick `X-----X---X-----` Snare `----X-------X---` Hat `x-x-x-xox-x-x-x-`
Beat 2: Kick `X--x------X--x--` Snare `----X--o-o--X---` Hat `xox-xox-xox-xox-` Ride `x-------x-------`
Beat 3: Kick `X-------X-X-----` Snare `----X-------X--o` Hat `x-xxx-x-x-xxx-x-`
Light drums (intro, break): Hat. Fills: Snare `----X--o-oxoX-x-` / Kick `X---------------` Snare `----X-----------`
Bass: Upright bass, Sub bass, Muted bass. lowest 28; mono; glide 0.05. `1=====--5=1=----` or `1==-1=------3=5=`
Chords: Reed electric piano, Suitcase piano, Dark piano. around 62; each note of a chord 0.2 steps later than the one before. `X=======x=======` or `--x=====----x===`
Pad: Dark pad, Choir pad. around 60. `X===============`
Strings: Strings, Tremolo strings. around 68. `X=======x=======`
Pluck: Vibraphone, Celesta. around 74. `1-------3---2---` or `----1-----4-----`
Lead: Jazz mute trumpet, Cello, Slide guitar. around 67. `x=====--x===x===--------x=======` or `--------x=x=x===x=========------`
Starting mix: Kick 0.92/0.705; Snare 0.75/0.782; Hat 0.62/0.734 pan 0.1; Ride 0.42/1.09 pan -0.2; Bass = Upright bass 0.88/1.25; Chords = Reed electric piano 0.6/1.06; Pad = Choir pad 0.6/0.867; Strings 0.6/0.782; Pluck = Vibraphone 0.619/1.25; Lead = Cello 0.6/0.913; Crash = Crash cymbal 0.45/1.1; Riser 0.65/0.782; Impact 0.5/0.751; Reverb insert 0.956; master Comp makeup 6
Duck (depth/release): Bass 0.55/0.13 s
Tips: Slower and darker than boom bap, with film strings and one lonely sound. Leave long gaps.
Avoid: Bright, clean drums. Busy melodies. Tempo above 100.

Song types:
- Dark trip-hop (Tense and smoky): bpm 78; scale minor; sounds pad Dark pad, strings Tremolo strings; drums [Crush: crush_bits 12, crush_mix 0.3]; strings [Bands: band1 LowCut, band1_freq 400, band7 HighCut, band7_freq 4500]; levels strings +2 dB
- Chillout lounge (Warm and soft, for evenings): bpm 88; scale dorian; sounds chords Suitcase piano, lead Flute; chords [Tremolo: trem_pan true, trem_depth 0.35, trem_steps 8]; levels pad +2 dB
- Heavy downtempo (Bass first, everything else in the distance): bpm 74; sounds bass Sub bass; bass [Drive: drive 4]; Snare [Delay: delay_mix 0.2, feedback 0.5]; levels bass +2 dB, chords -2 dB
