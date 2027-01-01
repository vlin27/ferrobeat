---
name: change-a-song
description: How to change a song that is already open in Ferrobeat, for exact requests such as "snare 2 dB quieter" and loose ones such as "make it darker". Also lists what each tool is for.
---
# Change a song

First call `get_song`. It gives the numbers of channels (instruments), inserts (mixer tracks), patterns and clips. All of them count from 0.

## What kind of request is it?
Tell from the words, not by asking how much the person knows. The kind can change with every message.

| Kind | Sounds like | What to do |
| --- | --- | --- |
| Exact | "cut the bass at 80 Hz", "ratio 4 to 1", "snare 2 dB quieter" | Do that and nothing else, without questions. If the value is out of range or does nothing, say so and give the nearest |
| By feel | "darker", "more punch", "it sounds cheap" | `apply_recipe`, or your own settings |
| By imitation or picture | "ts, not tsu", "like a cloth on a window", "boom, not bok" | Translate it with the table below. Say the proper term once, so they can use it next time |
| A question | "why is it muddy?", "what does ducking do?", "which chords are these?" | Look with `get_song`, `get_pattern` or `listen` and answer about this song. Change nothing. Offer the change in one sentence |
| A new song | "make me a 90s hard house song" | The skill `make-a-song` |

Answer in their language. To someone who writes "the boomy thing", say "the low drum, called the kick". To someone who writes "sidechain release", give milliseconds and leave out the explanation. A message with several wishes gets every one of them, each handled as its own kind.

## An exact wish
Change that one setting and nothing else. Say what it was and what it is now.

| They say | Use |
| --- | --- |
| Louder, quieter, left, right | `set_mixer` with volume or pan. From volume a to b is 40*log10(b/a) dB: for 2 dB quieter multiply by 0.89, for 3 dB by 0.84, for 6 dB by 0.71 |
| Cut the highs, add echo, distortion, room | `set_mixer` with `fx`. `get_sounds` with settings "effects" lists every knob and its range |
| "High-pass at 300 Hz", "low-pass at 2 kHz" | These are cuts below or above a point. `fx` changes the first filter that is there, which may already do another job. To add one, send the whole chain in `effects` with a new Filter. Look first if `automation` in `get_song` moves a filter on that track, since both together can leave nothing |
| Stutter, repeat a slice, half speed, tape stop, rewind, chopped volume | `set_mixer` with fx {"Movement": {...}}: `stutter.`, `tape.` and `chop.`. For one moment of the song, leave it on and put `write_automation` on its `mix` |
| A whole sound or recording higher or lower, a harmony, a deeper or smaller voice | fx with `shifter_on` true, `shifter_semitones`, `shifter_mix`, `shifter_formant`, `shifter_keep`. For notes made in the app, move the notes instead: it is cleaner |
| Echoes that spread from bass to treble, a hit that falls apart | fx with `banddelay_on` true and `banddelay_steps1` (bass) to `banddelay_steps8` (treble). Keep `banddelay_level1` at -60 if the bass gets muddy |
| A deeper bass or kick | fx with `sub_on` true and `sub_amount`. It adds a tone an octave below. For a bass that small speakers can play, use Distortion with `lift.on` |
| Another sound, longer notes, more attack | `set_channel` with `preset` or `settings` |
| Some notes of a track louder or quieter | `change_notes` for velocity. On a track with a strong compressor that hardly helps: use `write_automation` on its volume for those bars |
| Other notes, rhythm, chords | `get_pattern`, then `write_notes` or `change_notes` |
| Longer, shorter, another order, a break | `change_section` and `write_clips` |
| A filter that opens, a fade | `write_automation`, see "Settings that move" below |
| Tempo or swing | `set_song` |

## Settings that move
`write_automation` takes values in the setting's own units: volume 0 to 1.25, pan -1 to 1, pitch -24 to 24, tempo 20 to 400.
- Before the first point the setting keeps its own value. After the last point it stays at the last value for the rest of the song. To lower a volume for 4 bars only, add a point that brings it back.
- A song file (.fbeat) holds heights from 0 to 1 of the range instead. There a volume of 0.84 is 0.84 / 1.25 = 0.672.

On a Super Synth, every setting that `get_sounds` with settings "super_synth" lists with 'from' and 'to' accepts a curve:
- The plain names, such as level, tune, attack, brightness, drive, vibrato.
- osc1. to osc6., over1. and over2., filter1. and filter2., gate., line., lfo1. to lfo6., env1. to env6., macro1 to macro8, pad.x and pad.y. The same with stack2. to stack4. in front, and stack2.volume_ and its like.
- An effect inside it: fx, its slot, a dot and the setting, such as fx1.reverb_mix.

Words, switches and lists do not: osc1.wave, filter1.on, gate.steps, chord, links. To move how much a wobble does, link a macro as its `by` and automate the macro.
Most are heard inside a held note. length, release, strum, voices and the key and loudness limits of a stacked synth are not: they change later notes or the note's end. A setting whose part is off or unused moves without a sound, such as over1.swirl_rate while over1.swirl is 0.
For a held note that changes: filter1.cutoff or over1.tilt for brightness, over1.sides for width. over1.place blends between frames and does little while the filter or the tilt hides the upper overtones.

## A loose wish
"Darker", "more punch", "too muddy", "it sounds cheap": use `apply_recipe` with that word. It turns the right knobs on the right tracks and reports each one, before and after. Give `tracks` to limit it, such as ["bass"]. The skills `mood-words`, `sound-words`, `groove-words`, `era-and-space-words` and `structure-words` list all words. If a word can mean two things, ask which.

`apply_recipe` also takes a song type, such as "Neurofunk", to pull an open song towards it.

## Sounds people imitate
Hear the sound in your head: how it starts, how long it lasts, how bright it is. Then set those three things.

| They say | It means | Settings |
| --- | --- | --- |
| "ts" | A short, bright, closed hat | Drum `decay` down to 0.03 to 0.06. No reverb |
| "tss", "tsu", "tshh" | An open hat or cymbal that rings | Drum `decay` up to 0.2 to 0.5, or the sound Open hat |
| "tk", "tick", "clicky" | Only the start of a hit | Very short decay, shaper_attack up, shaper_sustain down |
| "boom", "doom" | A long, low kick or 808 | Longer decay, lower pitch, eq low up |
| "bok", "tok", "knock" | A short, woody hit | Short decay, more 200 to 800 Hz, less below 60 Hz |
| "pah", "clap-like", "crack" | A snare with a hard start | shaper_attack up, high up at 3 to 6 kHz |
| "psh", "like a cloth", "whoosh", "rustle" | Noise with a soft start and little pitch | Shaker or a filtered noise, attack slower, a high cut near 5 kHz, quiet |
| "wub", "wow-wow" | A bass whose filter opens and closes | lfo_cutoff with lfo_sync, or `write_automation` |
| "plink", "ping", "like a bell" | A short, high, ringing note | Turn it down, cut 2 to 5 kHz, or play it an octave lower |
| "The bass is too noisy", "too buzzy" | Distortion or an open filter on the bass, not its level | `apply_recipe` with "Too buzzy" and `tracks` ["bass"]. Turning it down only hides it |
| "buzzy", "like a bee" | Much distortion or a saw wave | Less drive, a high cut near 3 kHz |
| "hollow", "like in a tube" | Few middles, or a square wave | Fill or cut around 300 to 800 Hz |
| "far away", "behind a wall" | Little treble, much reverb | A high cut near 1 to 2 kHz, more reverb send |

`decay` is for drums made by the synth. A measured drum, such as those of Studio drums, has `ring` instead: less is shorter and just as bright. Its `damping` makes it duller too. `get_sounds` lists the settings of each kind.

If a picture fits two different sounds, name both in one question: "Do you mean the sharp start or the long ring?"

Words about a tune are about its notes, not its knobs. "Jumpy", "restless": keep the rhythm and bring each note within 4 half steps of the one before. "Boring": keep the start, change the ending. "Too busy": take out notes. `get_pattern`, then `write_notes`.

If two tracks fit the words, such as two pianos, change both and say so, or ask which when it matters.

## When they can't find the words

"Something is wrong with the bass, I can't describe it": do not guess, and do not ask an open question again. Offer pairs of opposites for that sound, and let them mark each row or say "fine". What they call fine, leave alone.

| Listen for | One way | The other way | Name | Knobs |
|---|---|---|---|---|
| How strong | too weak | too heavy | level | `volume` |
| How long each note lasts | stops too soon | drags on | length | note `length`, `release`, `ring` |
| How it starts | thumps in | fades in | attack | `attack`, `shaper_attack` |
| How clean | pure, like a hum | buzzy, like a growl | distortion | `drive`, a softer sound |
| How bright | dull | sharp, hissing | tone | `cutoff`, `damping`, a High cut or shelf in the EQ |
| How high the note | too low | too high | pitch | octave of the notes |
| How steady | stays level | swells and drops | movement | LFO, `automation` |
| How close | in your ear | far away | room | `reverb_mix`, `delay_mix` |
| When the kick hits | dips away | fights with it | ducking | `duck` |

Show only the first four columns, and only rows that suit the sound: ducking for a bass or a chord, not for a hi-hat. They can also type the noise, such as "mmmm" against "mm-mm-mm". A low bass is hardly heard on a phone or laptop, so ask what they listen on before you make one louder. An answer of "not sure" means leave it and compare again after the other changes.

## Feedback, round by round
When the person listens and comments, polish in small rounds:

1. **Ask only for what is missing.** You need to know which part, where in the song, and in which direction. "The bell from 0:33 is too loud" has all three, so change it at once. "Something sounds off" has none. Ask one question, wait for the answer, then ask the next if you still need it. Never send a list.
2. **Change one thing**, or the few settings that belong to that one comment. Then the person can hear what it did.
3. **Say what you did** in a line or two: the setting, before and after, and where to listen, such as "0:33 to 0:50".
4. **Write it down.** Keep a list in the conversation, or in your notes if you have any, with four things for every change: what they said in their own words, what you changed from what to what, whether they liked it, and what to do next time. Read it before every new change, so you never undo something they liked or try again what they turned down.
5. If they do not like it, go back with `undo` and try another cause of the same complaint. Do not turn the same knob further.

## Rules
- The song on screen may be the person's own work. Never call `start_song` or `clear_song` on it unless they want a new song.
- Every edit is one undo step. Put edits that belong together into one `batch`.
- Setting `balance` again brings the usual levels back, so do not use it after someone asked for a louder or quieter track.
- Save, open or export only when they ask.
