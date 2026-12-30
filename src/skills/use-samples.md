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

Use only recordings the person owns or may use. You cannot record from a microphone. That is left to the person.
