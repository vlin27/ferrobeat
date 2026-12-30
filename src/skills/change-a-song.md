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
| Another sound, longer notes, more attack | `set_channel` with `preset` or `settings` |
| Some notes of a track louder or quieter | `change_notes` for velocity. On a track with a strong compressor that hardly helps: use `write_automation` on its volume for those bars |
| Other notes, rhythm, chords | `get_pattern`, then `write_notes` or `change_notes` |
| Longer, shorter, another order, a break | `change_section` and `write_clips` |
| A filter that opens, a fade | `write_automation` |
| Tempo or swing | `set_song` |

## A loose wish
"Darker", "more punch", "too muddy", "it sounds cheap": use `apply_recipe` with that word. It turns the right knobs on the right tracks and reports each one, before and after. Give `tracks` to limit it, such as ["bass"]. The skill `sound-words` lists all words. If a word can mean two things, ask which.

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
| "buzzy", "like a bee" | Much distortion or a saw wave | Less drive, a high cut near 3 kHz |
| "hollow", "like in a tube" | Few middles, or a square wave | Fill or cut around 300 to 800 Hz |
| "far away", "behind a wall" | Little treble, much reverb | A high cut near 1 to 2 kHz, more reverb send |

`decay` is for drums made by the synth. A measured drum, such as those of Studio drums, has `damping` instead: more is shorter. `get_sounds` lists the settings of each kind.

If a picture fits two different sounds, name both in one question: "Do you mean the sharp start or the long ring?"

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
