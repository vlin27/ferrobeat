"""A plain robot voice made from sine waves and noise. It needs no model and no graphics card, so a
melody and its words can be checked in a second before the real voice sings them."""

import numpy as np

from .score import Word
from .words import is_vowel

RATE = 24000
HOP = 120  # 5 ms

# First three resonances of the mouth, in Hz. Two rows make a glide.
V = {
    "AA": [(730, 1090, 2440)], "AE": [(660, 1720, 2410)], "AH": [(640, 1190, 2390)], "AO": [(570, 840, 2410)],
    "AW": [(730, 1200, 2440), (400, 900, 2300)], "AY": [(730, 1150, 2440), (350, 2100, 2800)],
    "EH": [(530, 1840, 2480)], "ER": [(490, 1350, 1690)], "EY": [(480, 1950, 2550), (320, 2250, 2900)],
    "IH": [(390, 1990, 2550)], "IY": [(290, 2290, 3010)], "OW": [(520, 950, 2400), (370, 850, 2300)],
    "OY": [(550, 850, 2400), (350, 2050, 2700)], "UH": [(440, 1020, 2240)], "UW": [(310, 900, 2240)],
}  # fmt: skip
# Seconds, resonances, loudness of the voice, then loudness, centre and width of the hiss.
C = {
    "M": (0.07, (270, 1000, 2200), 0.35, 0, 0, 1), "N": (0.06, (270, 1500, 2500), 0.35, 0, 0, 1),
    "NG": (0.07, (270, 2000, 2600), 0.35, 0, 0, 1), "L": (0.06, (360, 1200, 2700), 0.5, 0, 0, 1),
    "R": (0.06, (330, 1150, 1550), 0.5, 0, 0, 1), "W": (0.06, (300, 700, 2200), 0.45, 0, 0, 1),
    "Y": (0.05, (280, 2250, 3000), 0.45, 0, 0, 1), "HH": (0.06, (500, 1500, 2500), 0, 0.12, 1600, 1500),
    "F": (0.08, (350, 1200, 2400), 0, 0.10, 6500, 4000), "V": (0.06, (300, 1200, 2400), 0.3, 0.05, 6000, 4000),
    "TH": (0.07, (350, 1400, 2500), 0, 0.08, 6500, 4000), "DH": (0.05, (300, 1400, 2500), 0.35, 0.04, 6000, 4000),
    "S": (0.09, (350, 1700, 2600), 0, 0.30, 7000, 1800), "Z": (0.07, (300, 1700, 2600), 0.25, 0.18, 7000, 1800),
    "SH": (0.09, (350, 1800, 2500), 0, 0.30, 3600, 1300), "ZH": (0.07, (300, 1800, 2500), 0.25, 0.18, 3600, 1300),
    "CH": (0.09, (350, 1800, 2500), 0, 0.32, 3800, 1500), "JH": (0.07, (300, 1800, 2500), 0.2, 0.2, 3600, 1500),
    "P": (0.06, (350, 900, 2200), 0, 0.22, 1000, 1200), "B": (0.05, (300, 900, 2200), 0.12, 0.12, 900, 1000),
    "T": (0.06, (350, 1750, 2600), 0, 0.28, 4500, 2200), "D": (0.05, (300, 1750, 2600), 0.12, 0.15, 4000, 2000),
    "K": (0.06, (350, 1900, 2500), 0, 0.26, 2300, 1100), "G": (0.05, (300, 1900, 2500), 0.12, 0.14, 2200, 1000),
}  # fmt: skip
STOPS = {"P", "B", "T", "D", "K", "G", "CH", "JH"}


def _smooth(x: np.ndarray, frames: int) -> np.ndarray:
    if frames < 2:
        return x
    w = np.hanning(frames + 2)[1:-1]
    pad = np.pad(x, (frames, frames), mode="edge")
    return np.convolve(pad, w / w.sum(), "same")[frames:-frames]


def pitch(words: list[Word], frames: int, hop: float) -> np.ndarray:
    """The sung pitch in fractional MIDI keys, with slides between notes and vibrato on long ones."""
    key = np.full(frames, np.nan)
    wobble = np.zeros(frames)
    for n in (n for w in words for n in w.notes):
        a, b = round(n.start / hop), min(round(n.end / hop), frames)
        key[a:b] = n.key
        t = np.arange(b - a) * hop
        if n.end - n.start > 0.45:
            wobble[a:b] = 0.3 * np.clip((t - 0.25) / 0.3, 0, 1) * np.sin(2 * np.pi * 5.5 * t)
    known = np.flatnonzero(~np.isnan(key))
    key = key[known[np.clip(np.searchsorted(known, np.arange(frames), "right") - 1, 0, None)]]
    return _smooth(key, round(0.07 / hop)) + wobble


def sing(words: list[Word], seconds: float, seed: int = 0) -> np.ndarray:
    frames = int(seconds * RATE / HOP) + 1
    hop = HOP / RATE
    f = np.tile(np.array([[500.0], [1500.0], [2500.0]]), frames)
    loud, hiss, centre, width = np.zeros(frames), np.zeros(frames), np.full(frames, 4000.0), np.full(frames, 2000.0)
    for w in words:
        for note, part in zip(w.notes, w.parts):
            total = note.end - note.start
            fixed = [C[s][0] if not is_vowel(s) else 0.0 for s in part]
            squeeze = min(1.0, total * 0.6 / max(sum(fixed), 1e-9))
            vowels = sum(map(is_vowel, part))
            held = (total - sum(fixed) * squeeze) / max(vowels, 1)
            t = note.start
            for s, d in zip(part, fixed):
                a = round(t / hop)
                t += held if is_vowel(s) else d * squeeze
                b = min(max(round(t / hop), a + 1), frames)
                if a >= b:
                    continue
                if is_vowel(s):
                    rows = V[s.rstrip("012")]
                    x = np.linspace(0, 1, b - a)
                    glide = np.clip((x - 0.55) / 0.4, 0, 1)
                    for i in range(3):
                        f[i, a:b] = rows[0][i] + (rows[-1][i] - rows[0][i]) * glide
                    loud[a:b] = 0.4 + 0.75 * note.velocity
                else:
                    _, res, voice, noise, mid, wide = C[s]
                    f[:, a:b] = np.array(res)[:, None]
                    loud[a:b] = voice
                    if s in STOPS:  # closed lips first, then the burst
                        a += round((b - a) * 0.5)
                    hiss[a:b], centre[a:b], width[a:b] = noise, mid, wide
    loud, f = _smooth(loud, 6), np.array([_smooth(r, 9) for r in f])
    hiss = _smooth(hiss, 3)

    hz = 440 * 2 ** ((pitch(words, frames, hop) - 69) / 12)
    at, x = np.arange(frames * HOP) / HOP, np.arange(frames)
    phase = 2 * np.pi * np.cumsum(np.interp(at, x, hz)) / RATE
    out = np.zeros(frames * HOP)
    bands = np.array([80.0, 110.0, 160.0])[:, None]
    for k in range(1, int(9000 / hz.min()) + 1):
        h = hz * k
        shape = sum(g / (1 + ((h - c) / b) ** 2) for g, c, b in zip((1, 0.6, 0.35), f, bands * 1.3))
        shape += 0.12 / (1 + ((h - 3500) / 300) ** 2)
        amp = loud * (shape + 0.01) * k**-0.35 * (h < 9500)
        out += np.interp(at, x, amp) * np.sin(k * phase)
    out *= 0.35

    from scipy.signal import istft, stft

    raw = np.random.default_rng(seed).normal(size=out.size)
    freq, when, z = stft(raw, RATE, nperseg=480, noverlap=360)
    col = np.clip((when / hop).astype(int), 0, frames - 1)
    z *= hiss[col] * np.exp(-0.5 * ((freq[:, None] - centre[col]) / width[col]) ** 2)
    out += istft(z, RATE, nperseg=480, noverlap=360)[1][: out.size]
    return (out / max(1.0, np.abs(out).max() / 0.8)).astype(np.float32)
