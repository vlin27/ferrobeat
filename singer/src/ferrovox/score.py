"""Puts lyrics on a melody. Notes use Ferrobeat's own terms, so they can come straight from `get_pattern`."""

import re
from dataclasses import dataclass, field

from . import Problem
from .words import is_vowel, sounds, syllables, tokens

STEPS_PER_BEAT = 4
LOWEST, HIGHEST = 36, 96  # past these no voice can follow


@dataclass
class Note:
    start: float  # seconds
    end: float
    key: int
    velocity: float = 0.8


@dataclass
class Word:
    text: str
    sounds: list[str]
    notes: list[Note]
    parts: list[list[str]] = field(default_factory=list)  # the sounds sung on each note

    @property
    def start(self):
        return self.notes[0].start

    @property
    def end(self):
        return self.notes[-1].end


def parse_key(k) -> int:
    """A MIDI number, or a name as Ferrobeat writes it, where C5 is 60."""
    if isinstance(k, str) and (m := re.fullmatch(r"([A-Ga-g])([#b]?)(\d+)", k.strip())):
        base = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}[m[1].upper()]
        k = int(m[3]) * 12 + base + {"#": 1, "b": -1, "": 0}[m[2]]
    if not isinstance(k, int) or isinstance(k, bool) or not LOWEST <= k <= HIGHEST:
        raise Problem(f"'{k}' is not a key a voice can sing. Use {LOWEST} to {HIGHEST}, or a name such as C5 (60).")
    return k


def read_notes(notes: list[dict], bpm: float, swing: float = 0.0) -> list[Note]:
    if not 20 <= bpm <= 400:
        raise Problem("'bpm' must be from 20 to 400.")
    if not 0 <= swing <= 1:
        raise Problem("'swing' must be from 0 to 1.")
    if not notes:
        raise Problem("The melody has no notes.")
    step = 60 / bpm / STEPS_PER_BEAT
    out = []
    for n in notes:
        at, length = float(n["step"]), float(n.get("length", 1))
        if at < 0 or length <= 0:
            raise Problem("Every note needs a 'step' of 0 or more and a 'length' above 0.")
        late = swing * 0.5 if int(at) % 2 else 0.0  # the same swing Ferrobeat plays
        begin = (at + late) * step
        out.append(Note(begin, begin + length * step, parse_key(n["key"]), float(n.get("velocity", 0.8))))
    out.sort(key=lambda n: n.start)
    for a, b in zip(out, out[1:]):
        if b.start - a.start < 0.02:
            raise Problem(f"Two notes start together at {a.start / step:.2f} steps. A voice sings one note at a time.")
        a.end = min(a.end, b.start)
    return out


def read_words(lyrics: str) -> list[tuple[str, list[str], int]]:
    """Text, sounds and number of notes of each word. `love~3` holds a word over three notes."""
    out = []
    for token in tokens(lyrics):
        text, _, count = token.partition("~")
        s = sounds(text)
        count = re.sub(r"\W+$", "", count)
        if count and not (count.isdigit() and 1 <= int(count) <= 32):
            raise Problem(f"'{token}': write a number of notes from 1 to 32 after '~'.")
        out.append((re.sub(r"\{.*", "", text), s, int(count) if count else len(syllables(s))))
    if not out:
        raise Problem("The lyrics have no words.")
    return out


def spread(word: list[str], count: int) -> list[list[str]]:
    """Shares a word's sounds between its notes. Extra notes hold the last vowel."""
    parts = syllables(word)
    while len(parts) > count:
        i = min(range(len(parts) - 1), key=lambda i: len(parts[i]) + len(parts[i + 1]))
        parts[i : i + 2] = [parts[i] + parts[i + 1]]
    if extra := count - len(parts):
        last = parts.pop()
        v = max(i for i, s in enumerate(last) if is_vowel(s))
        parts += [last[: v + 1]] + [[last[v]] for _ in range(extra - 1)] + [last[v:]]
    return parts


def fit(lyrics: str, notes: list[Note]) -> list[Word]:
    words = read_words(lyrics)
    need = sum(c for _, _, c in words)
    if need != len(notes):
        table = " ".join(f"{t}({c})" for t, _, c in words)
        raise Problem(
            f"The lyrics need {need} notes but the melody has {len(notes)}. Notes per word: {table}. "
            "Change the words or notes, or write word~N to sing a word over N notes."
        )
    out, at = [], 0
    for text, s, count in words:
        out.append(Word(text, s, [Note(**vars(n)) for n in notes[at : at + count]], spread(s, count)))
        at += count
    # Singers put the vowel on the beat, so opening consonants come a little early.
    for i, w in enumerate(out):
        opening = next(k for k, s in enumerate(w.sounds) if is_vowel(s))
        early = min(0.05 * opening, 0.12)
        if i and (before := out[i - 1].notes[-1]):
            room = w.start - before.start
            early = min(early, room * 0.3)
            before.end = min(before.end, w.start - early)
        w.notes[0].start = max(0.0, w.start - early)
    return out


def rushed(words: list[Word]) -> list[str]:
    """Words with too little time to be understood."""
    tight = [w.text for w in words if (w.end - w.start) / (len(w.sounds) + 1) < 0.045]
    return [f"Too fast to sing clearly: {', '.join(tight)}. Give them longer notes."] if tight else []


def phrases(words: list[Word], most: float = 12.0) -> list[list[Word]]:
    """Splits a song where a singer would breathe, into pieces the model handles well."""
    out = [[words[0]]]
    for a, b in zip(words, words[1:]):
        gap, length = b.start - a.end, a.end - out[-1][0].start
        too_long = b.end - out[-1][0].start > most
        if gap > 0.6 or (gap > 0.12 and length > 5) or too_long:
            out.append([])
        out[-1].append(b)
    return out
