"""The whole job, from lyrics and notes to a sound file."""

import re
from pathlib import Path

import numpy as np

from . import Problem, draft, model, score, setup, voices


def vocals_dir() -> Path:
    return Path.home() / "Music" / "Ferrobeat" / "Vocals"  # beside Ferrobeat's own recordings


def _new_file(name: str) -> Path:
    base = re.sub(r"[^\w .-]", "", name).strip(" .") or "Vocal"
    d = vocals_dir()
    d.mkdir(parents=True, exist_ok=True)
    for n in range(1, 100_000):
        p = d / f"{base} {n}.wav"
        try:
            p.open("xb").close()  # claims the name, so nothing is ever overwritten
            return p
        except FileExistsError:
            pass
    raise Problem("The vocals folder is full.")


def sing(lyrics, notes, bpm, voice=None, swing=0.0, bar=0.0, name="Vocal", octave=None, seed=0, detail=32) -> dict:
    import soundfile

    if not 1 <= detail <= 100:
        raise Problem("'detail' must be from 1 to 100.")
    words = score.fit(lyrics, score.read_notes(notes, bpm, swing))
    seconds = words[-1].end + 0.4
    if seconds > 600:
        raise Problem("That is over 10 minutes. Sing it in parts.")
    moved = 0
    if voice is None:
        sound = draft.sing(words, seconds, seed)
    else:
        clip, meta = voices.load(voice)
        if why := setup.missing():
            raise Problem(why)
        moved = model.octaves(words, meta) if octave is None else octave
        keys = [n.key + 12 * moved for w in words for n in w.notes]
        if min(keys) < 24 or max(keys) > 108:
            raise Problem("That octave is outside what a voice can sing.")
        sound = model.sing(words, seconds, clip, meta, 12 * moved, seed, detail)
        if not np.isfinite(sound).all():
            raise Problem("The model gave no usable sound. Try another seed.")
    path = _new_file(name)
    soundfile.write(path, np.clip(sound, -1, 1), draft.RATE, subtype="PCM_24")
    return {
        "path": str(path),
        "seconds": round(seconds, 2),
        "voice": voice or "draft",
        "octaves_moved": moved,
        "warnings": score.rushed(words),
        "add_audio_clip": {"path": str(path), "bar": bar},
    }
