# Chiptune
Also: chiptune, 8-bit, 8 bit, 8bit, video game, game music, game boy, retro game, arcade, pixel. Music made of four plain waves, as on old game consoles.

Defines it: Only plain waves: two squares, one triangle, one noise. Chords are played as very fast broken notes. A strong, quick melody.
Tempo 120 to 172, usual 144. Swing 0 to 0. Scale major or minor. Chord rounds: major_pop, minor_pop, major_groove, 1 bar per chord. Arrangement: song_hook_first or song. Kit: Electro 808. Aim for about -11 LUFS.
Beat 1: Kick `X---X---X---X---` Snare `----X-------X---` Hat `x-x-x-x-x-x-x-x-`
Beat 2: Kick `X-----X-X-----X-` Snare `----X-------X--x` Hat `xxx-xxx-xxx-xxx-`
Light drums (intro, break): Hat. Fills: Snare `----X---X-X-XxXx` / Snare `X-X-XxXxXXXX----`
Bass: Square lead, Sub bass. lowest 36; mono. `1-1-8-1-1-1-8-1-` or `1-1-1-1-5-5-n-n-`
Chords: Thin pulse lead. around 64. `x-x---x-x---x---` or `x---x---x---x-x-`
Pluck: Thin pulse lead, Square lead. around 72. `1231231231231231` or `1234123412341234`. fx Delay: delay_mix 0.15
Lead: Square lead. around 79; mono. `x-x-x=x=x===x-x-x-x-x=x=x=======` or `x=x=x-x-x===x===x=x=x-x-x=======`
Reverb sends that differ: chords 0.08, pluck 0.12, lead 0.12, Snare 0.05
Leave out: effects
Starting mix: Kick 0.88/0.621; Snare 0.62/1.04; Hat 0.549/1.25 pan 0.1; Bass = Sub bass 0.6/1.06; Chords = Thin pulse lead 0.683/1.25; Pluck = Square lead 0.6/0.734; Lead = Square lead 0.6/0.795; Reverb insert 1.25; master Comp makeup 6.5
Duck (depth/release): none
Tips: Fast broken chords replace held chords. No reverb on the original machines; a little echo is enough. It must loop cleanly.
Avoid: Real instruments and large reverbs. More than four or five parts at once. Held full chords.

Song types:
- Action level (Fast and urgent): bpm 166; scale minor; levels bass +2 dB
- Cute adventure (Bouncy and cheerful): bpm 138; scale major; levels lead +1 dB
- Calm menu (Soft and looping, never tiring): bpm 104; scale major; without drums; music [Bands: band7 HighCut, band7_freq 5000]; levels lead -1 dB. End on the chord that leads back to the first bar.
- Dirty 8-bit (Grainy, as from a hand-held console): bpm 150; music [Crush: crush_bits 5, crush_mix 0.6]; drums [Crush: crush_bits 5, crush_mix 0.7]
