---
name: write-by-hand
description: How time, notes, volumes and the order of work function in Ferrobeat, for building or rewriting parts note by note.
---
# Write by hand

- Time in a pattern is in steps: 4 steps are one quarter note and 16 steps one bar of 4/4. Fractions such as 0.5 or 1.333 are fine.
- `set_song` with time_signature changes the bars: 3/4 and 6/8 have 12 steps, 7/8 has 14, 5/4 has 20. Set it first, and make patterns a whole number of bars. In 3/4 the beats are steps 0, 4 and 8. 6/8 is felt as two groups: steps 0 and 6. 7/8 is often felt as 2+2+3: steps 0, 4 and 8. `start_song`, the genre rows and the ready-made beats are in 4/4.
- Middle C is key 60, written C5. A bass sits around C2 to C4, chords around C4 to C6.
- A song is made of patterns, which are placed as clips on the playlist.
- Volumes run from 0 to 1.25. 1 is unchanged and 0.7 is about -6 dB.
- Drum rows in `hits`: x hit, X loud, o soft, - rest, 2 to 8 for quick repeats. "X---X---X---X---" is a kick on every beat.

Order of work: `clear_song` only when starting over, `set_song`, `add_kit` and `add_channel`, `write_notes`, `write_clips`, `set_sections`, `set_mixer`, `balance`, `write_automation`, `listen`.

To make notes sound played:
- Vary the velocity. Ghost notes are 0.3 to 0.5, normal hits 0.7 to 0.8, accents 0.9 and more.
- `change_notes` with humanize: amount 0.15 and steps 0.05 to 0.1. With strum: 0.1 to 0.2.
- Move between chords by the smallest steps, so that the hand hardly moves.

To write a tune people remember: take a rhythm of 3 to 6 notes. Repeat it, change its end the third time, and come home to the key's first note. Use notes of the chord on strong beats. Leave a rest at least every two bars.

`get_style` gives chord progressions, drum rows and bass rhythms of a genre to start from. Measured instruments (kinds struck and held) sound most real near the keys that `get_sounds` lists.
