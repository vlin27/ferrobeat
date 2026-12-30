---
name: change-a-song
description: How to change a song that is already open in Ferrobeat, for exact requests such as "snare 2 dB quieter" and loose ones such as "make it darker". Also lists what each tool is for.
---
# Change a song

First call `get_song`. It gives the numbers of channels (instruments), inserts (mixer tracks), patterns and clips. All of them count from 0.

## An exact wish
Change that one setting and nothing else. Say what it was and what it is now.

| They say | Use |
| --- | --- |
| Louder, quieter, left, right | `set_mixer` with volume or pan. From volume a to b is 40*log10(b/a) dB: for 2 dB quieter multiply by 0.89, for 3 dB by 0.84, for 6 dB by 0.71 |
| Cut the highs, add echo, distortion, room | `set_mixer` with `fx`. `get_sounds` with settings "effects" lists every knob and its range |
| Another sound, longer notes, more attack | `set_channel` with `preset` or `settings` |
| Other notes, rhythm, chords | `get_pattern`, then `write_notes` or `change_notes` |
| Longer, shorter, another order, a break | `change_section` and `write_clips` |
| A filter that opens, a fade | `write_automation` |
| Tempo or swing | `set_song` |

## A loose wish
"Darker", "more punch", "too muddy", "it sounds cheap": use `apply_recipe` with that word. It turns the right knobs on the right tracks and reports each one, before and after. Give `tracks` to limit it, such as ["bass"]. The skill `sound-words` lists all words. If a word can mean two things, ask which.

`apply_recipe` also takes a song type, such as "Neurofunk", to pull an open song towards it.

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
