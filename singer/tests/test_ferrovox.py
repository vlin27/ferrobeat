import json

import numpy as np
import pytest

from ferrovox import Problem, align, draft, model, score, setup, studio, voices, words

TUNE = [{"step": s, "length": 3, "key": k} for s, k in [(0, "C5"), (4, 62), (8, "E5"), (12, 65), (24, 64), (28, 60)]]


@pytest.fixture(autouse=True)
def own_home(tmp_path, monkeypatch):
    monkeypatch.setenv("FERROVOX_HOME", str(tmp_path / "home"))
    monkeypatch.setattr(studio, "vocals_dir", lambda: tmp_path / "vocals")


def heard(sound):
    import librosa

    hz, voiced, _ = librosa.pyin(sound, fmin=65, fmax=1050, sr=24000, frame_length=1920, hop_length=480)
    return np.where(voiced, librosa.hz_to_midi(hz), np.nan)


def test_words():
    assert words.sounds("Light,") == ["L", "AY1", "T"]
    assert words.sounds("singin'")[-1] == "N"
    assert words.sounds("wengu{W-EH1-NG-G-UW0}") == ["W", "EH1", "NG", "G", "UW0"]
    assert words.syllables(words.sounds("again")) == [["AH0"], ["G", "EH1", "N"]]
    assert words.syllables(words.sounds("singing")) == [["S", "IH1", "NG"], ["IH0", "NG"]]
    assert words.syllables(words.sounds("electric"))[1:] == [["L", "EH1", "K"], ["T", "R", "IH0", "K"]]
    for bad in ("wengu", "x{QQ}", "x{S-T}"):
        with pytest.raises(Problem):
            words.sounds(bad)


def test_every_sound_can_be_drafted():
    used = {s.rstrip("012") for v in words._dictionary().values() for s in v}
    assert used == words.VOWELS | words.CONSONANTS == set(draft.V) | set(draft.C)


def test_lyrics_land_on_the_notes():
    w = score.fit("City lights a-gain~3", score.read_notes(TUNE, 120))
    assert [len(x.notes) for x in w] == [2, 1, 3]
    assert w[2].parts == [["AH0"], ["G", "EH1"], ["EH1", "N"]]
    assert w[1].notes[0].start == pytest.approx(1.0 - 0.05)  # L comes before the beat
    with pytest.raises(Problem, match=r"need 2 notes but the melody has 6.*City\(2\)"):
        score.fit("City", score.read_notes(TUNE, 120))
    every = score.read_words("every~2 bye-now - wengu{W-EH1 NG-G-UW0}~3")
    assert [(t, c) for t, _, c in every] == [("every", 2), ("bye", 1), ("now", 1), ("wengu", 3)]


def test_timing_matches_ferrobeat():
    n = score.read_notes([{"step": 1, "key": "A5"}, {"step": 16, "length": 4, "key": 60}], 120, swing=0.5)
    assert (n[0].start, n[0].key) == (pytest.approx(1.25 * 0.125), 69)
    assert (n[1].start, n[1].end) == (2.0, 2.5)
    with pytest.raises(Problem, match="one note at a time"):
        score.read_notes([{"step": 1, "key": 60}, {"step": 1, "key": 64}], 120)


def test_draft_is_in_tune_and_in_time():
    r = studio.sing("Sing it to me now yeah", TUNE, 100, bar=4)
    import soundfile

    sound, rate = soundfile.read(r["path"], dtype="float32")
    keys = heard(sound)
    step = 60 / 100 / 4
    for n in TUNE:
        a, b = (int((n["step"] + x) * step / 0.02) for x in (1, 2.2))
        assert abs(np.nanmedian(keys[a:b]) - score.parse_key(n["key"])) < 0.3
    rest = sound[int(16.5 * step * rate) : int(22.5 * step * rate)]
    assert np.abs(rest).max() < 0.02
    assert r["add_audio_clip"] == {"path": r["path"], "bar": 4}
    assert studio.sing("Sing it to me now yeah", TUNE, 100)["path"] != r["path"]


def test_aligner_finds_the_best_path():
    truth = [0, 1, 1, 0, 2, 0, 2, 2, 3, 0]  # 0 is the blank; "2" is sung twice
    scores = np.log(np.full((10, 4), 0.02) + np.eye(4)[truth])
    assert align.best_path(scores, [1, 2, 2, 3], 0) == [(1, 2), (4, 4), (6, 7), (8, 8)]
    with pytest.raises(Problem):
        align.best_path(scores[:3], [1, 2, 2, 3], 0)


def test_a_clip_is_described_from_its_sound():
    sung = score.fit(
        "Hold me now~2",
        score.read_notes([{"step": 4 * i, "length": 4, "key": k} for i, k in enumerate([60, 64, 67, 62])], 80),
    )
    keys = align.find_pitch(draft.sing(sung, 3.4))
    meta = align.describe([(w.text, w.start, w.end) for w in sung], keys)
    kinds = list(zip(meta["phoneme"].split(), meta["note_pitch"].split(), meta["note_type"].split()))
    assert [k for k in kinds if k[0] != "<SP>"] == [
        ("en_HH-OW1-L-D", "60", "2"), ("en_M-IY1", "64", "2"), ("en_N-AW1", "67", "2"), ("en_N-AW1", "62", "3")
    ]  # fmt: skip
    assert sum(map(float, meta["duration"].split())) == pytest.approx(len(keys) * 0.02)


def test_model_score_keeps_time():
    w = score.fit("Sing it to me now yeah", score.read_notes(TUNE, 100))
    m = model.score_of(w, 0.0, 12)
    cols = [m[k].split() for k in ("phoneme", "duration", "note_pitch", "note_type")]
    assert len({len(c) for c in cols}) == 1
    at = 0.0
    starts = []
    for p, d, *_ in zip(*cols):
        if p != "<SP>":
            starts.append(at)
        at += float(d)
    assert starts == pytest.approx([x.start for x in w], abs=0.03)
    assert model.octaves(w, {"note_pitch": "0 50 51 52"}) == -1
    assert model.octaves(w, {"note_pitch": "0 58 59"}) == 0


def test_long_songs_are_split_between_words():
    notes = [{"step": 4 * i, "length": 4, "key": 60} for i in range(60)]
    w = score.fit("la " * 60, score.read_notes(notes, 90))
    parts = score.phrases(w)
    assert sum(parts, []) == w and all(p[-1].end - p[0].start <= 12.1 for p in parts)


def test_bad_voices_are_refused(tmp_path):
    with pytest.raises(Problem, match="no voice called"):
        studio.sing("la", TUNE[:1], 100, voice="../../etc")
    import soundfile

    soundfile.write(tmp_path / "a.wav", np.zeros(24000), 24000)
    with pytest.raises(Problem, match="3 to 20 seconds"):
        voices.read_clip(str(tmp_path / "a.wav"), 0, None)


@pytest.mark.anyio
async def test_mcp():
    from mcp import Client

    from ferrovox.server import server

    async with Client(server) as c:
        tools = {t.name for t in (await c.list_tools()).tools}
        assert tools == {"get_singer", "sing", "add_voice"}
        r = await c.call_tool("sing", {"lyrics": "la la", "notes": TUNE[:2], "bpm": 100})
        assert not r.is_error and json.loads(r.content[0].text)["voice"] == "draft"
        r = await c.call_tool("sing", {"lyrics": "zzxq", "notes": TUNE[:2], "bpm": 100})
        assert r.is_error and "No pronunciation is known" in r.content[0].text


@pytest.fixture
def anyio_backend():
    return "asyncio"


@pytest.mark.skipif("not __import__('os').environ.get('SOULX_CODE')", reason="needs SoulX-Singer's code")
def test_real_model_code_with_random_weights(tmp_path, monkeypatch):
    """Everything but the sound itself: random weights make noise, in the right shape and place."""
    import os
    import sys

    import soundfile
    import torch
    from omegaconf import OmegaConf
    from transformers import (
        Wav2Vec2Config,
        Wav2Vec2CTCTokenizer,
        Wav2Vec2FeatureExtractor,
        Wav2Vec2ForCTC,
        Wav2Vec2Processor,
    )

    code = os.environ["SOULX_CODE"]
    setup.home().mkdir(parents=True)
    setup.code_dir().symlink_to(code)
    sys.path.insert(0, code)
    from soulxsinger.models.soulxsinger import SoulXSinger

    setup.weights_file().parent.mkdir()
    net = SoulXSinger(OmegaConf.load(f"{code}/soulxsinger/config/soulxsinger.yaml"))
    torch.save({"state_dict": net.state_dict()}, setup.weights_file())
    del net

    vocab = {c: i for i, c in enumerate(["<pad>", "<s>", "</s>", "<unk>", "|", *"ABCDEFGHIJKLMNOPQRSTUVWXYZ'"])}
    (tmp_path / "vocab.json").write_text(json.dumps(vocab))
    Wav2Vec2Processor(Wav2Vec2FeatureExtractor(), Wav2Vec2CTCTokenizer(str(tmp_path / "vocab.json"))).save_pretrained(
        tmp_path / "ctc"
    )
    small = Wav2Vec2Config(
        vocab_size=32, hidden_size=32, num_hidden_layers=1, num_attention_heads=2, intermediate_size=32
    )
    Wav2Vec2ForCTC(small).save_pretrained(tmp_path / "ctc")
    monkeypatch.setattr(setup, "ALIGNER", str(tmp_path / "ctc"))

    sung = score.fit("Sing it to me now yeah", score.read_notes(TUNE, 100))
    soundfile.write(tmp_path / "me.wav", draft.sing(sung, 5), 24000)
    voices.add("Me Soft", str(tmp_path / "me.wav"), "Sing it to me now, yeah")
    assert voices.names() == ["me-soft"]
    r = studio.sing("Sing it to me now yeah", TUNE, 100, voice="me-soft", detail=1)
    sound, _ = soundfile.read(r["path"])
    assert len(sound) == int((score.fit("Sing it to me now yeah", score.read_notes(TUNE, 100))[-1].end + 0.4) * 24000)
    assert np.abs(sound).max() > 0
