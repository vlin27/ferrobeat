"""The voices it can sing with. Each is a short clip and its score."""

import json
import re
from pathlib import Path

import numpy as np

from . import Problem, setup

RATE = 24000


def _dir() -> Path:
    return setup.home() / "voices"


def slug(name: str) -> str:
    s = re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")
    if not s:
        raise Problem("A voice needs a name with letters or numbers.")
    return s


def names() -> list[str]:
    return sorted(p.parent.name for p in _dir().glob("*/voice.json"))


def load(name: str) -> tuple[np.ndarray, dict]:
    import soundfile

    d = _dir() / slug(name)
    if not (d / "voice.json").is_file():
        have = ", ".join(names()) or "none yet"
        raise Problem(f"There is no voice called '{name}'. Voices: {have}. Make one with add_voice.")
    return soundfile.read(d / "clip.wav", dtype="float32")[0], json.loads((d / "voice.json").read_text("utf-8"))


def read_clip(path: str, start: float, seconds: float | None) -> np.ndarray:
    import soundfile
    from scipy.signal import resample_poly

    try:
        audio, rate = soundfile.read(path, dtype="float32", always_2d=True)
    except (OSError, RuntimeError) as e:
        raise Problem(f"Could not read the clip: {e}") from None
    a = int(start * rate)
    audio = audio[a : a + int(seconds * rate) if seconds else None].mean(axis=1)
    if not 3 <= len(audio) / rate <= 20:
        raise Problem(
            f"That part is {len(audio) / rate:.1f} seconds long. A voice needs 3 to 20 seconds; "
            "choose a part with 'start' and 'seconds'."
        )
    if (top := np.abs(audio).max()) < 0.01:
        raise Problem("The clip is silent.")
    g = np.gcd(rate, RATE)
    return (resample_poly(audio, RATE // g, rate // g) / top * 0.8).astype(np.float32)


def add(name: str, path: str, lyrics: str, start: float = 0.0, seconds: float | None = None) -> dict:
    import soundfile
    from scipy.signal import resample_poly

    from . import align

    d = _dir() / slug(name)
    if d.exists():
        raise Problem(f"There is already a voice called '{d.name}'. Choose another name.")
    if why := setup.missing():
        raise Problem(why)
    clip = read_clip(path, start, seconds)
    clip = clip[: len(clip) // 480 * 480]
    words = align.find_words(resample_poly(clip, 2, 3), lyrics)
    meta = align.describe(words, align.find_pitch(clip))
    d.mkdir(parents=True)
    soundfile.write(d / "clip.wav", clip, RATE)
    (d / "voice.json").write_text(json.dumps(meta, indent=1), "utf-8")
    keys = [int(k) for k in meta["note_pitch"].split() if k != "0"]
    return {"voice": d.name, "lowest_key": min(keys), "highest_key": max(keys)}
