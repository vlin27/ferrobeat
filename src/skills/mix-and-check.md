---
name: mix-and-check
description: How to judge and correct a mix in Ferrobeat by measuring, since an AI cannot hear it. Levels, loudness, mud, harshness and a checklist.
---
# Mix and check

You cannot hear the song. Say so when you judge a sound, and rely on `listen`. It renders the song and reports peak, loudness, energy per frequency band, stereo width, every track's level, loudness bar by bar, and warnings.

1. `listen` to the busiest part: 8 or 16 bars of the drop or hook.
2. Correct what `warnings` says.
3. Compare the levels, from loudest to quietest. This is for beats and bands with a strong kick. In jazz, bossa nova, folk, ambient and orchestral music the melody leads and drums sit far lower: there the genre's skill decides.
   - kick and bass within 3 dB of each other
   - snare or clap 2 to 6 dB below the kick
   - lead or main chords 4 to 9 dB below
   - pads 8 to 14 dB below
   - hats and percussion 10 to 18 dB below. People notice loud cymbals and bells first
4. `balance` sets these levels by itself. Give it the `style`, or your own `levels`.
5. Check the genre's own list in its skill. Where it differs from this page or from a warning, the genre's list wins.
6. `listen` again. Two or three rounds are enough.

| What you see | What to do |
| --- | --- |
| Most energy at 150 to 500 Hz | `apply_recipe` "too muddy" |
| Strong 2 to 5 kHz | `apply_recipe` "too harsh" |
| A wide bass | `set_mixer` on the bass with fx {"width_on": true, "width": 0} |
| `limiter_reduction_db` over 3 | Lower the loudest tracks or the master |
| Kick and bass fight | Duck the bass: fx {"duck_on": true, "duck_from": the kick's insert, "duck": 0.6} |
| Every bar equally loud in `level_by_bar_db` | Take parts out of the verse or the intro, or play the first section softer with `change_notes` |
| `stereo_width` near 0 | The number is small in most songs, since the bass is in the middle. Under 0.02 with synths: `apply_recipe` "wide" on the music |

Loudness is measured in LUFS. A finished song is usually between -14 and -8. The genre's skill gives its own number.

Faders are not decibels: a change is 40*log10(new/old) dB, so multiply `volume` by 0.89 for 2 dB quieter, 0.84 for 3 and 0.71 for 6. A number closer to 0 is louder.

## Keep the bass clean

A new song starts with a clean bass, except in song types built on growl, such as neurofunk or bass house. Add distortion only when the person or the genre asks for it, and a little at a time: `drive` 2 to 4 gives warmth, over 8 is plain distortion. A bass that is hard to hear on small speakers needs a little drive, not a lot. If someone calls it noisy or buzzy, use the recipe "Too buzzy".
