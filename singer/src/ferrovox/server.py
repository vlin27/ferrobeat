"""The MCP server: what an AI assistant can ask the singer to do."""

import contextlib
import sys
from typing import Annotated, Any, NotRequired, TypedDict

from mcp.server.mcpserver import MCPServer
from mcp.server.mcpserver.exceptions import ToolError
from pydantic import Field

from . import Problem, setup, studio, voices

INSTRUCTIONS = """\
Sings lyrics to a melody and gives a vocal file for Ferrobeat, the music studio. When the person describes a song, \
write original lyrics and a melody that suit it, then sing them.

With Ferrobeat connected:
1. get_song for the tempo, swing and what is there; get_pattern for the chords or melody to follow.
2. Write the lyrics and one note per syllable. Leave rests between lines, keep most notes within an octave, and put \
stressed syllables on strong beats.
3. sing without a voice first: a robot draft in a second or two, to check the words fit. Then sing with a voice.
4. Pass the result's 'add_audio_clip' to Ferrobeat's tool of that name. Give the clip its own mixer insert, and add \
a little reverb and compression there with set_mixer.

Notes work as in Ferrobeat: 16 steps is one bar, C5 is key 60. Step 0 is the start of the file, so 'bar' is where the \
melody's first bar sits in the song. Sing a verse or chorus at a time, and use the same seed to change one word and \
keep the rest similar. How it sounds (soft, belted, raspy) comes from the voice clip, so a singer can have several \
voices, such as vik-soft and vik-loud."""


class Note(TypedDict):
    step: float
    length: NotRequired[float]
    key: int | str
    velocity: NotRequired[float]


server = MCPServer("ferrovox", title="Ferrovox", version="0.1.0", instructions=INSTRUCTIONS, log_level="WARNING")


def _run(job, *a, **k) -> dict[str, Any]:
    # The model prints to stdout, which belongs to MCP.
    with contextlib.redirect_stdout(sys.stderr):
        try:
            return job(*a, **k)
        except Problem as e:
            raise ToolError(str(e)) from None  # the only kind whose text reaches the assistant


@server.tool()
def get_singer() -> dict[str, Any]:
    """The voices there are, and whether the singing model is ready."""
    why = setup.missing()
    return {
        "voices": voices.names(),
        "model_ready": why is None,
        "to_fix": why,
        "vocals_folder": str(studio.vocals_dir()),
    }


@server.tool()
def sing(
    lyrics: Annotated[
        str,
        Field(
            description="English words. Each syllable takes one note. word~3 sings a word over 3 notes. An unknown word needs its sounds: wengu{W-EH1-NG-G-UW0}"
        ),
    ],
    notes: Annotated[
        list[Note],
        Field(
            description="The melody, one note at a time, as Ferrobeat's get_pattern gives it. 'step' counts from the start of the file and can pass 256"
        ),
    ],
    bpm: Annotated[float, Field(description="The song's tempo")],
    voice: Annotated[
        str | None, Field(description="A voice from get_singer. Leave out for the quick robot draft")
    ] = None,
    swing: Annotated[float, Field(description="The song's swing, 0 to 1")] = 0.0,
    bar: Annotated[float, Field(description="The bar of the song where step 0 belongs, from 0")] = 0.0,
    name: Annotated[str, Field(description="What to call the file, such as Chorus")] = "Vocal",
    octave: Annotated[
        int | None, Field(description="Octaves to move the melody. Left out, it moves to suit the voice")
    ] = None,
    seed: Annotated[int, Field(description="Another number gives another take")] = 0,
    detail: Annotated[int, Field(description="1 to 100. Fewer is faster and rougher")] = 32,
) -> dict[str, Any]:
    """Sing lyrics to a melody. Writes a new WAV file and gives what Ferrobeat's add_audio_clip needs to place it."""
    return _run(studio.sing, lyrics, notes, bpm, voice, swing, bar, name, octave, seed, detail)


@server.tool()
def add_voice(
    name: Annotated[str, Field(description="Such as vik-soft")],
    path: Annotated[str, Field(description="A WAV, FLAC, OGG or MP3 of one voice singing in English, with no music")],
    lyrics: Annotated[str, Field(description="Exactly the words sung in that part of the clip")],
    start: Annotated[float, Field(description="Seconds to skip")] = 0.0,
    seconds: Annotated[float | None, Field(description="Length to use, 3 to 20. Around 5 to 12 works best")] = None,
) -> dict[str, Any]:
    """Make a voice from a short clip of the person singing, or of a singer who agreed to it. Ferrobeat's
    recordings are in Music/Ferrobeat."""
    return _run(voices.add, name, path, lyrics, start, seconds)
