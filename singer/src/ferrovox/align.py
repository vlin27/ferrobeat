"""Works out when each word of a voice clip is sung, and on which notes. The singing model needs that
to learn a voice from the clip."""

import re

import numpy as np

from . import Problem
from .words import sounds, tokens

HOP = 0.02  # the model's own frame, in seconds


def best_path(scores: np.ndarray, tokens: list[int], blank: int) -> list[tuple[int, int]]:
    """CTC forced alignment. `scores` holds log probabilities, frames by symbols.
    Gives the first and last frame of each token."""
    marks = [blank]
    for t in tokens:
        marks += [t, blank]
    frames, states = len(scores), len(marks)
    if frames < len(tokens):
        raise Problem("The clip is too short for those lyrics.")
    best = np.full(states, -np.inf)
    best[:2] = scores[0, marks[:2]]
    back = np.zeros((frames, states), np.int8)
    m = np.array(marks)
    skip = np.zeros(states, bool)  # a blank can be skipped between two different symbols
    skip[3::2] = m[3::2] != m[1:-2:2]
    for i in range(1, frames):
        one = np.concatenate([[-np.inf], best[:-1]])
        two = np.where(skip, np.concatenate([[-np.inf] * 2, best[:-2]]), -np.inf)
        ways = np.stack([best, one, two])
        back[i] = ways.argmax(0)
        best = ways.max(0) + scores[i, m]
    s = states - 1 if best[-1] >= best[-2] else states - 2
    if not np.isfinite(best[s]):
        raise Problem("The lyrics could not be matched to the clip.")
    spans = [[frames, -1] for _ in tokens]
    for i in range(frames - 1, -1, -1):
        if s % 2:
            spans[s // 2][0] = i
            spans[s // 2][1] = max(spans[s // 2][1], i)
        s -= back[i, s]
    return [(a, b) for a, b in spans]


def runs(keys: np.ndarray, shortest: int = 5) -> list[tuple[int, int, int]]:
    """Splits one word's pitch into steady notes: key, first frame, end frame. Unvoiced frames are NaN."""
    voiced = np.flatnonzero(~np.isnan(keys))
    if not len(voiced):
        return []
    filled = np.interp(np.arange(len(keys)), voiced, keys[voiced])
    wide = np.pad(filled, 4, mode="edge")
    calm = np.median(np.lib.stride_tricks.sliding_window_view(wide, 9), axis=1)
    out, start = [], 0
    for i in range(1, len(calm) + 1):
        # Vibrato stays within a semitone of the note's middle; a new note does not.
        if i == len(calm) or abs(calm[i] - np.median(calm[start:i])) > 0.8:
            out.append([start, i])
            start = i
    while len(out) > 1 and (short := next((k for k, (a, b) in enumerate(out) if b - a < shortest), None)) is not None:
        k = short - 1 if short else 0
        out[k : k + 2] = [[out[k][0], out[k + 1][1]]]
    return [(int(round(float(np.median(calm[a:b])))), a, b) for a, b in out]


def describe(words: list[tuple[str, float, float]], keys: np.ndarray) -> dict:
    """The clip's score in the singing model's own format. `keys` is the pitch of every 20 ms frame."""
    total = len(keys)
    voiced = keys[~np.isnan(keys)]
    if len(voiced) < 25:
        raise Problem("No clear singing was found in the clip. Use one voice alone, without music.")
    middle = int(round(float(np.median(voiced))))
    edges = []
    for i, (text, a, b) in enumerate(words):
        a, b = round(a / HOP), max(round(b / HOP), round(a / HOP) + 2)
        limit = round(words[i + 1][1] / HOP) if i + 1 < len(words) else total
        while b < limit and not np.isnan(keys[b]):  # the aligner lets go of held vowels early
            b += 1
        edges.append((text, a, limit if limit - b < 6 else b))
    items, at = [], 0
    for text, a, b in edges:
        if a > at:
            items.append(("<SP>", a - at, 0, 1))
        name = "en_" + "-".join(sounds(text))
        for i, (key, x, y) in enumerate(runs(keys[a:b]) or [(middle, 0, b - a)]):
            items.append((name, y - x, key, 3 if i else 2))
        at = b
    if total > at:
        items.append(("<SP>", total - at, 0, 1))
    return {
        "phoneme": " ".join(i[0] for i in items),
        "duration": " ".join(f"{i[1] * HOP:.2f}" for i in items),
        "note_pitch": " ".join(str(i[2]) for i in items),
        "note_type": " ".join(str(i[3]) for i in items),
    }


def find_words(audio16k: np.ndarray, lyrics: str) -> list[tuple[str, float, float]]:
    import torch
    from transformers import Wav2Vec2ForCTC, Wav2Vec2Processor

    from .setup import ALIGNER

    words = tokens(lyrics)
    for w in words:
        sounds(w)  # an unknown word is reported before the slow part
    prep, model = Wav2Vec2Processor.from_pretrained(ALIGNER), Wav2Vec2ForCTC.from_pretrained(ALIGNER)
    ids = prep.tokenizer.get_vocab()
    wanted, owner = [], []
    for i, w in enumerate(words):
        spelled = re.sub(r"[^A-Z']", "", re.sub(r"\{.*", "", w).upper().replace("’", "'"))
        if not spelled:
            raise Problem(f"'{w}' needs letters, not only sounds.")
        for c in (["|"] if i else []) + list(spelled):
            wanted.append(ids[c])
            owner.append(-1 if c == "|" else i)
    with torch.no_grad():
        x = prep(audio16k, sampling_rate=16000, return_tensors="pt").input_values
        scores = model(x).logits[0].log_softmax(-1).numpy()
    hop = len(audio16k) / 16000 / len(scores)
    spans = best_path(scores, wanted, prep.tokenizer.pad_token_id)
    out = []
    for i, w in enumerate(words):
        mine = [s for s, o in zip(spans, owner) if o == i]
        out.append((w, mine[0][0] * hop, (mine[-1][1] + 1) * hop))
    return out


def find_pitch(audio24k: np.ndarray) -> np.ndarray:
    import librosa

    hz, voiced, _ = librosa.pyin(audio24k, fmin=65, fmax=1050, sr=24000, frame_length=1920, hop_length=480)
    frames = len(audio24k) // 480
    return np.where(voiced, librosa.hz_to_midi(hz), np.nan)[:frames]
