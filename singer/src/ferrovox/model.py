"""Sings with SoulX-Singer, an open model that takes a voice from a short clip."""

import sys
import zipfile
from functools import cache

import numpy as np

from . import setup
from .score import Word, phrases

RATE = 24000
FRAME = 0.02
LEAD = 0.3  # silence before and after each phrase, for the breath


def score_of(phrase: list[Word], start: float, shift: int = 0) -> dict:
    """One phrase in the model's format, counted in whole frames so that no rounding adds up."""
    items, at = [], round(start / FRAME)

    def rest_until(frame):
        nonlocal at
        if frame > at:
            items.append(("<SP>", frame - at, 0, 1))
            at = frame

    for w in phrase:
        name = "en_" + "-".join(w.sounds)
        for i, n in enumerate(w.notes):
            a, b = round(n.start / FRAME), round(n.end / FRAME)
            if a - at > 3:
                rest_until(a)
            elif items and a > at:  # too short to be a rest: hold the note before
                p = items[-1]
                items[-1] = (p[0], p[1] + a - at, p[2], p[3])
                at = a
            else:
                rest_until(a)
            if b > at:
                items.append((name, b - at, n.key + shift, 3 if i else 2))
                at = b
    items.append(("<SP>", round(LEAD / FRAME), 0, 1))
    cols = list(zip(*items))
    return {
        "phoneme": " ".join(cols[0]),
        "duration": " ".join(f"{d * FRAME:.2f}" for d in cols[1]),
        "note_pitch": " ".join(map(str, cols[2])),
        "note_type": " ".join(map(str, cols[3])),
    }


def octaves(words: list[Word], voice: dict) -> int:
    """How many octaves to move the melody to suit the voice. Never less, or it would leave the song's key."""
    there = [int(k) for k in voice["note_pitch"].split() if k != "0"]
    here = [n.key for w in words for n in w.notes]
    return round((np.median(there) - np.median(here)) / 12)


def device() -> str:
    import torch

    if torch.cuda.is_available():
        return "cuda"
    return "mps" if torch.backends.mps.is_available() else "cpu"


@cache
def _load(weights: str, where: str):
    import torch

    code = str(setup.code_dir())
    if code not in sys.path:
        sys.path.insert(0, code)
    from omegaconf import OmegaConf
    from soulxsinger.models.soulxsinger import SoulXSinger
    from soulxsinger.utils.data_processor import DataProcessor

    config = OmegaConf.load(f"{code}/soulxsinger/config/soulxsinger.yaml")
    net = SoulXSinger(config)
    # weights_only: a model file must not be able to run code.
    # mmap: reading it straight from disk halves the memory it takes. Older files are not zips and cannot.
    saved = torch.load(weights, map_location="cpu", weights_only=True, mmap=zipfile.is_zipfile(weights))
    net.load_state_dict(saved["state_dict"])
    prep = DataProcessor(480, RATE, f"{code}/soulxsinger/utils/phoneme/phone_set.json", where)
    return net.to(where).eval(), prep, config


def sing(words: list[Word], seconds: float, clip: np.ndarray, voice: dict, shift: int, seed: int, detail: int):
    import torch

    where = device()
    net, prep, config = _load(str(setup.weights_file()), where)
    prompt = prep.process(dict(voice))
    frames = min(prompt["mel2note"].shape[1], len(clip) // 480)
    prompt["mel2note"] = prompt["mel2note"][:, :frames]
    prompt["waveform"] = torch.from_numpy(clip[: frames * 480].copy())[None].to(where)
    out = np.zeros(int(seconds * RATE) + RATE, np.float32)
    parts = phrases(words)
    for i, p in enumerate(parts):
        before = parts[i - 1][-1].end if i else 0.0
        start = round(max(before, p[0].start - LEAD) / FRAME) * FRAME
        torch.manual_seed(seed + i)
        with torch.no_grad():
            target = prep.process(score_of(p, start, shift))
            sound = net.infer(
                {"prompt": prompt, "target": target}, n_steps=detail, cfg=config.infer.cfg, control="score"
            )
        sound = sound.squeeze().float().cpu().numpy()
        fade = np.linspace(0, 1, 240, dtype=np.float32)
        sound[:240] *= fade
        sound[-240:] *= fade[::-1]
        a = round(start * RATE)
        n = min(len(sound), len(out) - a)
        out[a : a + n] += sound[:n]
    return out[: int(seconds * RATE)]
