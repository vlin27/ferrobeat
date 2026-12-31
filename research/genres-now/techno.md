# Techno
Also: techno, hard techno, acid, warehouse, minimal, industrial. Relentless kick, rumble and one hypnotic line.

Defines it: A heavy kick on every beat and a low rumble under it. Rhythm and texture instead of chords. One line repeats and slowly changes. Dark, mechanical and long.
Tempo 130 to 145, usual 136. Swing 0 to 0.05. Scale phrygian or minor. Chord rounds: minor_drone, 2 bars per chord. Arrangement: club_slow_burn or club. Kit: Techno. Aim for about -9 LUFS.
Beat 1: Kick `X---X---X---X---` Hat `xoxoxoxoxoxoxoxo` Open hat `--x---x---x---x-` Clap `----x-------x---`
Beat 2: Kick `X---X---X---X---` Open hat `--X---X---X---X-` Ride `x-x-x-x-x-x-x-x-` Rim `---x--x---x--x--`
Beat 3: Kick `X---X---X---X---` Hat `--x---x---x---xx` Rim `-x--x--x--x--x--` Clap `------------x---`
Light drums (intro, break): Kick, Hat. Fills: Kick `X---X---X-------` / Kick `X---X-----------` Clap `--------x-x-xxxx`
Bass: Techno rumble, Acid bass, Sub bass. lowest 29; mono. `--1=--1=--1=--1=` or `-111-111-111-111` or `-1-1-11--1-1-131`
Chords: Synth pluck, Supersaw chords, Glassy electric piano. around 62. `---x------x-----` or `x-----------x---`. fx Delay: delay_steps 3, delay_mix 0.35, feedback 0.55
Pad: Dark pad. around 58. `X===============`
Pluck: Acid bass, Bell, Synth pluck. around 60. `1-1311-21-13-1-2` or `11-1-31-1-12-1-3`
Lead: Acid bass, Hoover, Thin pulse lead. around 60; mono; glide 0.04. `x=x=--x=x=x=--x=` or `x=--x=x=--x=x=--`
Starting mix: Kick 0.85/0.596; Clap 0.679/1.25; Hat 0.58/0.94 pan 0.1; Open hat 0.6/0.669; Ride 0.45/0.628 pan -0.15; Rim 0.525/1.25 pan 0.3; Bass = Acid bass 0.775/1.25; Chords = Supersaw chords 0.634/1.25; Pad = Dark pad 0.719/1.25; Pluck = Bell 0.6/0.898; Lead = Thin pulse lead 0.6/0.882; Crash = Crash cymbal 0.45/1.12; Riser 0.65/0.791; Impact 0.5/0.742; Reverb insert 0.908; master Comp makeup 9.4
Duck (depth/release): Bass 0.55/0.1 s, Chords 0.55/0.1 s, Pad 0.55/0.1 s
Tips: No chord changes needed. Movement comes from automating filters over 16 to 32 bars. Acid: Acid bass with high resonance. Hard: faster, more drive on the kick. Minimal: fewer parts, quieter.
Avoid: Chord progressions that sound like a pop song. Bright major melodies. Snare fills every 4 bars.

Song types:
- Hard techno beat (Fast, distorted and physical): bpm 148; without strings, pad; Kick [Drive: drive 10; Clipper: clipper_gain 4, clipper_ceiling -3]; bass [Drive: drive 4; Duck: duck 0.85, duck_release 0.14]; levels Kick +1 dB
- Acid techno (A squelching bass line that opens and closes): bpm 136; sounds lead Acid bass, bass Techno rumble; without chords; lead [Drive: drive 12; instrument resonance 0.8, env_amount 3.5, env_decay 0.18]; levels lead +3 dB. Automate the lead's cutoff from 200 to 3000 over 16 bars. That movement is the song.
- Minimal techno beat (Few, small, precise sounds): bpm 128; without pad, lead, strings; Kick [Shaper: shaper_sustain -0.4]; pluck [Delay: delay_mix 0.2; Width: width 1.2]; levels Kick -1 dB
- Melodic techno (Techno drums under a dark, moving synth line): bpm 125; scale minor; sounds pluck Synth pluck, lead Dark lead; pluck [Delay: delay_mix 0.35, feedback 0.5]; pad [Duck: duck_from Kick, duck 0.45, duck_release 0.2]; levels pluck +3 dB, pad +1.5 dB. Open the line's filter through the whole breakdown, 24 bars or more.
- Dub techno (Chords drowned in echo, like weather): bpm 126; sounds chords Synth pluck, bass Sub bass; without lead, pluck; chords [Delay: delay_mix 0.6, feedback 0.72, delay_tone 0.4; Bands: band7 HighCut, band7_freq 2200]; reverb [Reverb: size 0.9, damp 0.7]; levels chords +3 dB. Play one minor chord every bar or two and change only its filter.
- Industrial techno (Metal, noise and machines): bpm 140; without strings; Kick [Drive: drive 14, drive_hard true]; pluck [Crush: crush_bits 7, crush_rate 6, crush_mix 0.5]
