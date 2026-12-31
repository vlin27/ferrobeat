# Rock
Also: rock, indie, punk, metal, alternative, grunge, band. Live-sounding drums, guitars and bass.

Defines it: Real drums, bass guitar and guitars in a room. The verse holds back and the chorus opens up, by loudness and cymbals. Guitars play roots and fifths, called power chords, when distorted.
Tempo 90 to 160, usual 120. Swing 0 to 0.05. Scale minor. Chord rounds: minor_pop, major_pop, major_groove, 1 bar per chord. Arrangement: song. Kit: Studio drums. Aim for about -10 LUFS.
Beat 1: Kick `X-------X-X-----` Snare `----X-------X---` Hat `x-x-x-x-x-x-x-x-`
Beat 2: Kick `X-----X-X-------X--X----X-X-----` Snare `----X-------X---` Ride `x-x-x-x-x-x-x-x-`
Beat 3: Kick `X-X---X-X-X---X-` Snare `----X-------X---` Open hat `x---x---x---x---`
Light drums (intro, break): Hat. Fills: Snare `----X-xxX-xx----` Tom `------------x-xx` / Tom `--------xxxxxxxx` Snare `----X-xx--------`
Bass: Picked bass, Finger bass. lowest 28; mono. `1-1-1-1-1-1-1-1-` or `1===--1=1===5===`
Chords: Distorted guitar, Clean electric guitar, Steel guitar. around 52; root and fifth only. `X=-xx=-xX=-xx=x=` or `X===============` or `x-x-x-x-x-x-x-x-`
Strings: Organ, Strings. around 66. `X===============`
Pluck: Clean electric guitar, Steel guitar. around 66. `1-2-3-2-4-2-3-2-`
Lead: Lead guitar, Distorted guitar. around 70. `x===x===x=x=x===x===x===x=======`
Starting mix: Kick 1/1.25; Snare 0.8/1.21; Hat 0.556/1.25 pan 0.25; Low tom 0.75/0.8 pan -0.15; Ride 0.42/0.828 pan -0.3; Bass = Picked bass 0.6/1.2; Chords = Steel guitar 0.616/1.25; Strings = Organ 0.6/0.777; Pluck = Clean electric guitar 0.6/1.05; Lead = Lead guitar 0.6/0.887; Crash = Studio crash 0.568/1.25; Riser 0.65/0.786; Impact 0.5/0.747; Reverb insert 0.882; master Comp makeup 7.8
Duck (depth/release): Bass 0.55/0.1 s
Tips: Guitars play power chords, chord '5'. Drums get louder in the hook: ride or open hats instead of closed. Metal: fast kicks, minor or phrygian. Indie: Clean electric guitar.
Avoid: Programmed-sounding drums: vary loudness and humanize. Thirds in distorted chords. They turn to mud. Sidechain pumping.

Song types:
- Metal (Tight, low and very distorted): bpm 150; scale phrygian; sounds chords Chugging guitar, bass Distorted bass, lead Lead guitar; chords [Bands: band1 LowCut, band1_freq 90, band4 Bell, band4_freq 500, band4_gain -4, band6 Bell, band6_freq 4500, band6_gain 3]; Kick [Shaper: shaper_attack 0.6]; levels chords +3 dB, Kick +1 dB. Copy the guitar to a second channel, change its notes slightly, and pan them -0.9 and 0.9.
- Punk rock (Fast, loud and simple): bpm 168; scale major; sounds chords Distorted guitar, bass Picked bass; without strings; bass `1-1-1-1-1-1-1-1-`; chords `x-x-x-x-x-x-x-x-`; bass [Drive: drive 7]; levels chords +2.5 dB. Two guitar takes, far left and far right.
- Indie rock (Clean, jangly guitars and a lively bass): bpm 124; scale major; sounds chords Clean electric guitar, pluck Clean electric guitar, bass Finger bass; chords [Chorus: chorus_mix 0.3]; levels pluck +2 dB
- Rock ballad (Starts with one acoustic guitar and grows): bpm 76; sounds chords Steel guitar, strings Strings; chords [Width: width 1.4]; levels strings +2 dB
- Grunge beat (Quiet verse, wall of noise in the chorus): bpm 112; sounds chords Distorted guitar; chords [Chorus: chorus_mix 0.35, chorus_rate 0.4]; levels chords +3 dB
