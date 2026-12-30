"""How words are pronounced, in the ARPAbet sounds the singing model was trained on."""

import gzip
import re
from functools import cache
from importlib.resources import files

from . import Problem

VOWELS = {"AA", "AE", "AH", "AO", "AW", "AY", "EH", "ER", "EY", "IH", "IY", "OW", "OY", "UH", "UW"}
CONSONANTS = {
    "B", "CH", "D", "DH", "F", "G", "HH", "JH", "K", "L", "M", "N",
    "NG", "P", "R", "S", "SH", "T", "TH", "V", "W", "Y", "Z", "ZH",
}  # fmt: skip
# Groups of consonants that can start a syllable, so "ho-ping" and "a-gain" split where a singer splits them.
STARTS = {tuple(s.split("-")) for s in (
    "B-L B-R D-R F-L F-R G-L G-R K-L K-R K-W P-L P-R S-K S-L S-M S-N S-P S-T S-W SH-R T-R T-W TH-R "
    "B-Y F-Y HH-Y K-Y M-Y P-Y V-Y S-K-R S-K-W S-P-L S-P-R S-T-R"
).split()}  # fmt: skip


def is_vowel(sound: str) -> bool:
    return sound.rstrip("012") in VOWELS


@cache
def _dictionary() -> dict[str, list[str]]:
    out = {}
    with gzip.open(str(files("ferrovox") / "data" / "cmudict.gz"), "rt", encoding="utf-8") as f:
        for line in f:
            word, _, sounds = line.partition("#")[0].strip().partition(" ")
            if sounds and not word.endswith(")"):  # "(2)" marks a second way to say it
                out[word] = sounds.split()
    return out


def sounds(word: str) -> list[str]:
    """`word` may spell out its own sounds: wengu{W-EH1-NG-G-UW0}."""
    m = re.fullmatch(r"[^{}]*\{([^{}]+)\}\W*", word)
    if m:
        given = m[1].upper().replace(" ", "-").split("-")
        # A vowel needs a stress mark, a consonant cannot have one.
        given = [s + "1" if s in VOWELS else s for s in given if s]
        for s in given:
            if s not in CONSONANTS and not (s[-1] in "012" and s[:-1] in VOWELS):
                raise Problem(f"'{s}' in '{word}' is not an ARPAbet sound.")
        if not any(map(is_vowel, given)):
            raise Problem(f"'{word}' has no vowel to sing.")
        return given
    plain = re.sub(r"[^a-z']", "", word.lower().replace("’", "'"))
    known = _dictionary()
    for w in (plain, plain.strip("'")):
        if w in known and any(map(is_vowel, known[w])):
            return known[w]
    bare = plain.strip("'")
    if bare.endswith("in") and bare + "g" in known:  # singin', runnin'
        return known[bare + "g"][:-1] + ["N"]
    if m := re.fullmatch(r"(o+)h*|(a+)h*|(m+)|(l+a+)|(n+a+)|(y+e+a+h+)", bare):
        made = [
            ["OW1"] if len(m[1] or "") < 2 else ["UW1"],
            ["AA1"],
            ["AH1", "M"],
            ["L", "AA1"],
            ["N", "AA1"],
            ["Y", "AE1"],
        ]
        return made[m.lastindex - 1]
    raise Problem(
        f"No pronunciation is known for '{word}'. Spell out its sounds in ARPAbet after it, "
        "such as wengu{W-EH1-NG-G-UW0}."
    )


def tokens(lyrics: str) -> list[str]:
    """The words of a lyric. Hyphens may split a word for singing (a-gain) or join two (la-la)."""
    out = []
    for w in re.findall(r"(?:[^\s{}]|\{[^}]*\})+", lyrics):
        text, brace, rest = w.partition("{")
        joined = text.replace("-", "")
        if brace or re.sub(r"[^a-z']", "", joined.partition("~")[0].lower()) in _dictionary():
            out.append(joined + brace + rest)
        else:
            out += text.split("-")
    return [w for w in out if re.search(r"\w", w)]


def syllables(word: list[str]) -> list[list[str]]:
    at = [i for i, s in enumerate(word) if is_vowel(s)]
    cuts = [0]
    for a, b in zip(at, at[1:]):
        cut = b
        while cut - 1 > a and (cut == b or tuple(word[cut - 1 : b]) in STARTS) and word[cut - 1] != "NG":
            cut -= 1
        cuts.append(cut)
    return [word[a:b] for a, b in zip(cuts, [*cuts[1:], len(word)])]
