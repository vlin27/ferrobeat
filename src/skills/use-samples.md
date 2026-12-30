---
name: use-samples
description: How to record parts of a song into new samples, chop them, stretch them and play them in Ferrobeat, and how to use the person's own sound files.
---
# Use samples

A sample is a recording that is played like an instrument. A chop is a piece cut out of it.

1. Get one: `resample` turns the song's own sound into a sample, such as a chord of one channel (`channel` with `keys`), a pattern, or bars of the song. `find_samples` searches the person's folders, and `add_channel` with kind "sample" and `path` loads a file.
2. Look at it with `get_sample`: length, hits, tempo and note.
3. `tidy_sample` cuts silence, finds its key and fits it to the tempo.
4. `slice_sample` cuts it at each hit, or into equal `parts`. The slices lie on the keys from C5 (60) upwards.
5. Play the slices in a new order with `write_notes`. Leave gaps, repeat one slice, and start some of them late.
6. `set_slice` turns single slices backwards or changes their pitch.

Good first uses:
- A flipped chord loop for hip-hop: resample 2 bars of the chords, pitch it 3 semitones up or down, cut it into 8 parts, play 5 of them.
- A chopped choir or voice for drill, garage and future bass: resample one held note, slice it into 4 parts, play it as a rhythm.
- A reversed swell before a drop: resample a chord, set `reverse`, end it on the first beat.

## The large Sampler

Kind "sample" plays one recording simply. Kind "super_sampler" does much more. `upgrade_sampler` turns the first into the second and keeps its sound.

- Load: `load_recording` takes sound files, a SoundFont (.sf2) or an SFZ instrument (sets of recordings), and spreads them over the keys. For a SoundFont with several sounds it first lists them: call it again with `patch` and `bank`. Without files, take one that Ferrobeat makes, from the list made_recordings in get_sounds, such as "ferrobeat:Cellar break".
- `play` says what the keys do: "Whole" (the recording at the pitch of the key), "Slices" (a piece on each key), "Grains" (a cloud of tiny pieces) or "Scratch" (like a record under a hand).
- Slices: `slice_sample` with `rec` cuts, and with `order` also writes the notes. Turn one piece with names such as `rec1.slice3.tune`.
- Time: `rec1.time` "Stretch" with `rec1.bpm` keeps a loop on the song's tempo. If the playing speeds up and slows down, `time_recording` finds every beat first.
- Freeze a moment into a pad: `play` "Grains", `grain.speed` 0, `grain.place` where, `grain.size` near 0.2, `attack` near 0.5.
- Slow a phrase down without changing its pitch: `play` "Grains", `grain.speed` near 0.2.
- Dusty old sampler: `character` "Vintage", `rate` near 26000, `bits` 12.
- Several takes of one sound: load them with `spread` "Turns", so that repeated notes differ, or "Touch", from soft to hard.
- Clean or cut the recording itself with `edit_recording`. It writes a new file and never touches the old one.
- The presets under "Sampler: ways to play yours" keep the person's recording and only change how it is played.

Use only recordings the person owns or may use. You cannot record from a microphone. That is left to the person.
