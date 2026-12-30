# Ferrovox

Sings lyrics to a melody and hands the vocal to Ferrobeat. An AI assistant drives both through MCP: you describe the
song, it writes the words and tune, Ferrovox sings them, Ferrobeat places and mixes them. Everything runs on your
own computer.

## Set up

You need [uv](https://docs.astral.sh/uv/) and git. In this folder:

    uv run --extra model ferrovox setup

It downloads [SoulX-Singer](https://github.com/Soul-AILab/SoulX-Singer) (Apache 2.0), several GB. An NVIDIA card with
8 GB is comfortable. Without one it falls back to the processor, slowly. On Windows, PyPI's `torch` has no NVIDIA
support, so install the CUDA build from pytorch.org into `.venv` first.

Then add it to your assistant, next to Ferrobeat:

    claude mcp add ferrovox -- uv run --project /path/to/ferrobeat/singer --extra model ferrovox mcp

## Use it

Open Ferrobeat, turn on Options, AI control, and ask for what you want:

> Write a sad chorus about leaving Riga over the chords in pattern 2, and sing it with vik-soft from bar 9.

Without a voice you get the draft: a robot that sings the right words, notes and timing in a second. It needs no
download, and is there to check a melody before the real voice sings it.

### Make a voice

The model copies how a short clip sounds, so the clip decides the tone. Sing 5 to 12 seconds with no music, for
example with Mic in Ferrobeat, then say:

> Make a voice called vik-soft from Music/Ferrobeat/Recording 1.wav. The words are "..."

A soft clip gives a soft singer and a loud clip a loud one, so keep several. Use your own voice, or a singer's who
agreed to it.

### Lyrics

- Each syllable takes one note. `love~3` holds a word over three notes, `every~2` squeezes one into two.
- A made-up word needs its sounds: `wengu{W-EH1-NG-G-UW0}`.
- English only for now. The model also knows Mandarin and Cantonese.

## Limits

- Singing style cannot be typed in ("breathier", "more vibrato"). It comes from the voice clip.
- One voice, one note at a time. Sing harmonies as separate takes with their own notes.
- A clip with music, echo or several singers makes a poor voice.

## How the code is laid out

| File | Job |
| --- | --- |
| `words.py` | Pronunciation and syllables, from the CMU dictionary |
| `score.py` | Puts lyrics on notes, with Ferrobeat's timing and swing |
| `draft.py` | The robot voice |
| `align.py` | Finds the words and notes in a voice clip |
| `voices.py` | Saved voices, in `~/.local/share/ferrovox/voices` |
| `model.py` | Singing with SoulX-Singer |
| `studio.py` | Lyrics and notes in, sound file out |
| `server.py` | The MCP server |

Run the tests with `uv run pytest`. To also test against the real model code, with random weights and about 7 GB of
memory: `SOULX_CODE=/path/to/SoulX-Singer uv run --extra model pytest`.
