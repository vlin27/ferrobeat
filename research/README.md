# Genre, mood and tone research for Ferrobeat

Goal: Ferrobeat's genre templates should be built on how producers really work in FL Studio, with the settings carried over to Ferrobeat's own plugins. The templates also need better modifiers: mood, tone, energy, era, space, mix character and structure.

## What is here

| Path | What |
|---|---|
| `plugins/00-fl-studio-equivalents.md` | Which Ferrobeat plugin stands for which FL Studio plugin. Start here |
| `plugins/01` to `14` | Every Ferrobeat plugin: exact setting name, range, default, meaning |
| `plugins/20-ready-made-sounds.md` | Presets of the large plugins. Long; look up by heading |
| `genres-now/00-how-to-read.md` | How to read the genre files, chord rounds and arrangements |
| `genres-now/<genre>.md` | What the template of each genre says today |
| `modifiers-now.md` | The mood and tone words that exist today, with their settings |

## Stages. One small message each

1. **Ferrobeat plugins**: read `plugins/00` to `02`, then the large ones, a few files per message.
2. **FL Studio plugins**: what each stock instrument and effect does, its real controls and ranges, what it is used for. 2a synths, 2b drums and samplers, 2c EQ, compression, limiting, 2d distortion, modulation, delay, reverb, stereo.
3. **Genre map**: genre, subgenre, and what is missing or in the wrong place.
4. **How producers make each genre in FL Studio**: one family per message, every subgenre: which plugin on which part, which settings, which chain.
5. **Modifiers**: 5a mood, 5b tone, 5c energy and groove, 5d era, space and mix character, 5e structure.
6. **Translation**: the findings as Ferrobeat settings, one family per message, in the format below.

## Rules

- A mood or tone is a modifier, never a genre or subgenre. Liquid is a subgenre of drum and bass; dark is a mood that can be put on it.
- Every factual claim about FL Studio or a genre has a source link that was opened. No source: write `untested` next to it. Never invent a link, a preset, a knob or a value.
- Prefer Image-Line's manual for plugins, and producers' own tutorials, interviews and project walkthroughs for practice.
- Give values in Hz, ms, dB, semitones, percent or ratio. A knob position without a unit is only useful with the plugin's own scale.
- If sources disagree, give the range and say so.
- Ferrobeat ignores a misspelled setting without warning. Copy names from `plugins/` exactly and stay inside the range.
- Instrumental music only. No artist's melody or preset is copied.

## Format of stage 6

One JSON object per subgenre or modifier:

```json
{"name": "Neurofunk", "of": "Drum and bass", "also": ["neuro", "techstep"],
 "means": "one plain line",
 "start": {"bpm": 174, "energy": 0.85, "brightness": 0.4, "sounds": {"bass": "Reese bass"}, "without": ["strings"]},
 "turn": [{"track": "bass", "sound": {"lfo_steps": 3}, "fx": {"drive": 14}, "why": "one plain line"}],
 "levels": {"bass": 4}, "then": "what is left to do by hand",
 "sources": ["https://..."], "untested": ["bass.fx.drive"]}
```

- `sound` takes settings of the simple instruments (`plugins/01`), `fx` those of the simple effects (`plugins/02`). For a large plugin add `"large": {"plugin": "SuperSynth", "settings": {}}` to the turn; it is kept apart until the app can use it here.
- `track` is a drum or part name from the genre file, or one of `drums`, `music`, `reverb`, `master`.
- `levels` are dB above or below the genre's starting mix.
