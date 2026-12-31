# Ferrobeat genres: what to play, with which sounds and settings

Part 4 of the Ferrobeat files. Every song is instrumental. Find the nearest genre, take its tempo, drums, bass, chords, sounds and starting mix, then write your own notes. A song type changes only what it lists. If a genre is missing, start from the nearest and change what differs.

## How to read the rows

One character is one step; 16 steps are a bar. A shorter row repeats.
- **Drums:** X loud (velocity 0.92 to 1), x normal (0.76), o soft (0.4 to 0.5), - nothing, 2 to 8 a quick repeat of that many hits inside the step. Drum notes are on key 60 and 24 ticks long.
- **Bass:** 1 is the root of the chord, 3, 5, 7 the third, fifth and seventh of the chord, 8 the octave. = holds the note. n is the root of the next chord, a the half step below it, s slides to the next root, S slides up an octave (as slide notes). `lowest` is the lowest key the root may have.
- **Chords, pad, strings:** x or X plays the whole chord, = holds it. `around` is the middle key of the chord. Move to the next chord with the smallest steps.
- **Pluck:** 1, 2, 3, 4 are the notes of the chord from low to high, played one after another.
- **Lead:** the rhythm of the tune; choose the notes yourself, around the key given.
- **Chord rounds:** `0 min9` is a minor ninth chord on the key's first note, `8 maj7` a major seventh chord 8 semitones above it. For F minor (F is key 53 or 65), 8 is C sharp. Part 1 lists the notes of each chord name.

## How to read the starting mix

These numbers come from songs that Ferrobeat 0.10 made and balanced by measuring, so begin with them. They fit the sound named there. With another sound the same volume can be several dB too loud or too quiet, so prefer the named sounds, or for a different one start at 0.6 / 1. `track = sound, channel volume / insert volume`. "std" in part 1 is the usual effect chain for that kind of track; `fx` here replaces or adds to it. Drums marked `kit` come from the kit in part 3. "Duck" means: give that insert the Duck effect with duck_from set to the kick's insert.
A change of +1 dB is the volume times 1.06, +3 dB times 1.19, -1 dB times 0.94, -3 dB times 0.84. The most a volume can be is 1.25.


**Skip what cannot be in the file.** Some lines mention vocals, a voice, a spoken phrase, a sample or resampling, because the genre often has them. These songs are instrumental and carry no sound files: leave it out or give its role to an instrument.

**Cleaner basses:** these sounds are used with the following changes, unless the song type is built on growl (dubstep, neurofunk, bass house): Reese bass: cutoff 330, env_amount 0.4, lfo_cutoff 0.5, drive 0.12; Wobble bass: cutoff 240, lfo_cutoff 1.7, resonance 0.25, mix 0.2, drive 0.12; House bass: cutoff 220, env_amount 1, drive 0.05; Synthwave bass: cutoff 280, env_amount 1.2, resonance 0.12; 808 distorted: drive 0.5; 808 short: drive 0.2.

## Chord rounds by name

minor_soul: 0 min9, 8 maj7, 5 min9, 7 min7 / 5 min9, 10 9, 3 maj9, 0 min9 / 8 maj9, 7 min7, 5 min9, 0 min9 / 0 min9, 3 maj7, 8 maj7, 7 7#9 / 8 maj7, 10 6, 7 min7, 0 min7
minor_dark: 0 min, 8 maj, 5 min, 7 min / 0 minadd9, 1 maj7, 0 minadd9, 8 maj7 / 0 min, 0 min, 8 maj, 7 maj / 0 min, 5 min, 8 maj, 7 min / 0 min, 3 maj, 1 maj, 0 min / 0 min9, 0 min9, 8 maj7, 8 maj7
minor_cold: 0 min, 8 maj, 0 min, 7 min / 0 min, 0 min, 5 min, 7 min / 0 min, 5 min, 0 min, 8 maj
minor_pop: 0 min, 8 maj, 3 maj, 10 maj / 8 maj, 10 maj, 0 min, 0 min / 0 min, 10 maj, 8 maj, 10 maj / 0 min, 5 min, 8 maj, 10 maj / 8 maj7, 3 maj, 10 maj, 0 min
minor_vamp: 0 min9, 0 min9, 5 min9, 0 min9 / 0 min7, 10 6, 0 min7, 5 min7 / 0 min11, 0 min11, 3 maj7, 10 6 / 0 min9, 7 min7, 0 min9, 8 maj7
minor_drone: 0 min, 0 min, 0 min, 0 min / 0 min, 0 min, 0 min, 1 maj / 0 min, 0 min, 0 min, 10 maj
major_pop: 0 maj, 7 maj, 9 min, 5 maj / 5 maj, 0 maj, 7 maj, 9 min / 9 min, 5 maj, 0 maj, 7 maj / 0 add9, 4 min, 5 maj, 7 sus4
major_soul: 5 maj9, 4 min7, 2 min9, 0 maj9 / 0 maj9, 9 min9, 2 min9, 7 9 / 5 maj7, 7 6, 4 min7, 9 min9 / 2 min9, 7 9, 0 maj9, 9 min7
major_groove: 0 maj, 5 maj, 9 min, 7 maj / 9 min, 7 maj, 5 maj, 7 maj / 2 min7, 7 maj, 0 maj, 9 min
major_jazz: 2 min9, 7 9, 0 maj9, 9 7 / 0 maj7, 9 min7, 2 min7, 7 7 / 0 6, 5 9, 2 min9, 7 9
minor_jazz: 2 min7b5, 7 7#9, 0 min9, 0 min6 / 0 min6, 5 min7, 7 7#9, 0 min6 / 0 min9, 0 min9, 5 min9, 7 7#9
major_blues: 0 7, 0 7, 5 7, 0 7, 7 7, 0 7 / 0 7, 0 7, 5 9, 0 7, 7 9, 0 7
minor_blues: 0 min7, 0 min7, 5 min7, 0 min7, 7 7, 0 min7
major_country: 0 maj, 5 maj, 0 maj, 7 maj / 0 maj, 0 maj, 5 maj, 7 maj / 0 maj, 9 min, 5 maj, 7 maj
major_bossa: 0 maj9, 2 9, 2 min9, 7 9 / 0 maj7, 9 min9, 2 min9, 7 9
minor_latin: 0 min, 5 min, 7 7, 0 min / 0 min7, 5 min7, 7 7, 7 7 / 0 min, 10 maj, 8 maj, 7 7
major_reggae: 0 maj, 5 maj, 0 maj, 5 maj / 0 maj, 7 maj, 2 min, 5 maj
minor_reggae: 0 min, 5 min, 0 min, 5 min / 0 min, 10 maj, 0 min, 10 maj
major_hijaz: 0 maj, 1 maj, 0 maj, 10 min / 0 maj, 0 maj, 1 maj, 0 maj
minor_open: 0 5, 0 5, 10 5, 0 5 / 0 5, 7 5, 5 5, 0 5

## Arrangements by name

Section, bars, drums (none, light, full), parts that play, and in brackets parts that join halfway.

drop: Intro 8, none: pad chords / Build 8, light: pad chords (pluck) / Drop 1 32, full: bass chords pad (lead) / Breakdown 16, none: pad strings chords (lead) / Drop 2 32, full: bass chords pad pluck strings lead / Outro 8, light: bass pad
drop_early: Intro 16, light: pad pluck (chords) / Drop 1 16, full: bass chords (pluck) / Drop 1, second half 16, full: bass chords pad lead / Breakdown 8, none: pad chords strings / Build 8, light: pad chords strings lead / Drop 2 32, full: bass chords pad strings lead (pluck) / Outro 8, none: pad chords
song: Intro 4, none: chords pad / Verse 1 16, full: bass chords (pluck) / Hook 1 8, full: bass chords pad strings lead / Verse 2 16, full: bass chords pluck / Hook 2 8, full: bass chords pad strings lead / Bridge 4, light: chords pad / Hook 3 8, full: bass chords pad strings lead pluck / Outro 4, none: chords pad
song_hook_first: Intro 8, none: chords lead (pad) / Hook 1 8, full: bass chords lead / Verse 1 16, full: bass pluck (chords) / Hook 2 8, full: bass chords pad lead strings / Break 8, light: pad chords (bass) / Hook 3 16, full: bass chords pad lead strings (pluck) / Outro 4, none: chords
club: Intro 16, light: drums only (pad) / Groove 16, full: bass (chords) / Break 8, none: pad chords strings / Main 1 32, full: bass chords pad (lead) / Breakdown 16, none: pad chords strings (lead) / Main 2 32, full: bass chords pad pluck strings lead / Outro 16, light: bass
club_slow_burn: Intro 8, light: pluck / Groove 24, full: bass pluck (pad) / Break 16, none: pad chords (strings) / Main 1 32, full: bass chords pluck (lead) / Break 2 8, light: pad lead / Main 2 32, full: bass chords pad strings lead (pluck) / Outro 8, light: pluck
drift: Opening 16, none: pad (strings) / First part 16, none: pad chords (pluck) / Middle 24, light: pad chords strings bass (lead) / Turn 8, none: pad pluck / Last part 24, light: pad chords strings bass pluck lead / Ending 16, none: pad chords
jazz: Theme 8, full: bass chords lead / Theme again 8, full: bass chords lead (strings) / Solo 16, full: bass chords lead (pluck) / Bass and drums 8, light: bass / Theme out 8, full: bass chords strings lead / Ending 4, light: chords
twelve_bar: Intro 12, light: bass chords / Verse 1 12, full: bass chords (lead) / Verse 2 12, full: bass chords lead / Solo 12, full: bass chords lead pluck / Last verse 12, full: bass chords strings lead
score: Opening 8, none: pad (pluck) / Theme 16, none: pad strings chords (lead) / Rising 16, light: bass strings pluck (chords) / Full orchestra 16, full: bass chords pad strings pluck lead / Quiet 8, none: pad chords / Last climax 16, full: bass chords pad strings pluck lead / Ending 8, none: pad strings

## Genres in this file

Drum and bass (172 to 176 BPM), with the subgenre Liquid drum and bass (172 to 175 BPM), which also has a dark mood; Jungle (160 to 172 BPM); Trap (130 to 156 BPM); Drill (138 to 145 BPM); Boom bap (84 to 96 BPM); Lo-fi (70 to 86 BPM); Phonk (120 to 160 BPM); House (120 to 127 BPM); Techno (130 to 145 BPM); Trance (132 to 142 BPM); Dubstep (140 to 145 BPM); Future bass (140 to 160 BPM); Synthwave (84 to 118 BPM); Amapiano (110 to 115 BPM); Afrobeats (98 to 112 BPM); Reggaeton (88 to 100 BPM); R&B (62 to 92 BPM); UK garage (128 to 136 BPM); Ambient (60 to 90 BPM); Rock (90 to 160 BPM); Hardstyle (150 to 170 BPM); Funk and disco (104 to 122 BPM); Pop (96 to 128 BPM); Reggae and dub (68 to 86 BPM); Salsa and Latin (88 to 108 BPM); Bossa nova (60 to 74 BPM); Jazz (54 to 96 BPM); Blues (42 to 76 BPM); Country and folk (76 to 126 BPM); Orchestral (60 to 120 BPM); Trip-hop (72 to 96 BPM); Breakbeat (120 to 138 BPM); Jersey club (132 to 144 BPM); Grime (138 to 144 BPM); Chiptune (120 to 172 BPM); World (76 to 112 BPM)
