---
name: make-a-song
description: How to turn any request for music into a finished song in Ferrobeat, from the first question to the last check. Read this first when someone wants a new beat or song.
---
# Make a song

1. **Find the genre.** Call `get_skill` with the words the person used, such as "neurofunk" or "sad piano beat". It returns that genre's skill: what defines it, its song types, ready-made knob settings, what to avoid and how to check. If nothing fits, it lists what there is. Start from the nearest and change what differs.
   Sort their words: the genre, an era such as "90s" (a word in `words`, and it also decides which instruments you pick), feelings, and exact details. **Every detail they gave is fixed**: pass it as an argument or set it by hand, and check at the end that it is there.
2. **Ask before you build.** The genre's skill ends with questions. Leave out what the person already told you. Send the rest in one short message with example answers, in their language, and say they can skip any. Do not build until they answer. If they say "just make it", build at once and use what is typical.
   The more they told you, the less you ask. With genre, mood and length known, build at once. To someone who gives a tempo, a key and plugin-style settings, ask nothing they would find basic.
3. **Turn the answers into arguments of `start_song`.**
   - `style`: the genre. `kind`: one of its song types. `words`: words for the feeling, such as ["dark", "sparse"]. Each of these sets many knobs at once.
   - `brief`: what they asked for, in a sentence or two.
   - `key`, `chords`, `bpm`, `minutes`, `sounds`, `without`: only what they asked for or what the brief clearly needs. Your own arguments win over the song type and the words.
4. **Read what came back.** `turned` lists the knobs that were set, `by_hand` what still has to be written by hand, and `channels` the track numbers.
5. **Make it theirs.** The first version is typical, not special. Do what `by_hand` says. Then rewrite the main melody or riff with `get_pattern` and `write_notes`, so that it has one idea people remember. Change something every 4 or 8 bars. Take out what the brief does not need.
6. **Check it** as the skill `mix-and-check` describes: `listen`, fix what it warns about, `listen` again.
7. **Tell the person** in two or three lines what you made and which choices you made for them, and ask what to change. Explain any music term in plain words. Play it with `transport` if they want to hear it.

When they answer with a change, follow the skill `change-a-song`: one question at a time and only if something is missing, one change, and a note of what they said, what you changed and how they liked it. Do not start over for a small wish.

If a song is open with unsaved changes (`get_app` tells), say once that `start_song` replaces it and that Ctrl+Z brings it back.

## If the genre is not there

Say plainly that Ferrobeat has no guide for it, and which genre you start from and why. Then use what you know about the real genre: tempo, drums, bass, instruments, era. Read its skill, call `start_song` with your own `bpm`, `scale`, `chords`, `kit` and `sounds`, then rewrite the drums and the bass: they define a genre more than anything else.
