"""Where things live, and fetching the singing model."""

import os
import subprocess
import sys
from pathlib import Path

from . import Problem

CODE = "https://github.com/Soul-AILab/SoulX-Singer"
COMMIT = "e7cb72478bfd7fa67156db53bfc9a691cfcab314"  # the version this was tested with
WEIGHTS = "Soul-AILab/SoulX-Singer"
ALIGNER = "facebook/wav2vec2-base-960h"


def home() -> Path:
    if given := os.environ.get("FERROVOX_HOME"):
        return Path(given)
    if sys.platform == "win32":
        return Path(os.environ["LOCALAPPDATA"]) / "ferrovox"
    return Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local" / "share") / "ferrovox"


def code_dir() -> Path:
    return home() / "SoulX-Singer"


def weights_file() -> Path:
    return home() / "weights" / "model.pt"


def missing() -> str | None:
    """Why the real voice cannot sing yet, or None."""
    from importlib.util import find_spec

    if not find_spec("torch") or not find_spec("transformers"):
        return "The model's Python packages are not installed. Run: uv run --extra model ferrovox setup"
    if not (code_dir() / "soulxsinger").is_dir() or not weights_file().is_file():
        return "The singing model is not downloaded. Run: uv run --extra model ferrovox setup"
    return None


def install() -> None:
    try:
        from huggingface_hub import hf_hub_download
        from transformers import Wav2Vec2ForCTC, Wav2Vec2Processor
    except ImportError:
        raise Problem("Run it as: uv run --extra model ferrovox setup") from None
    code = code_dir()
    code.mkdir(parents=True, exist_ok=True)

    def git(*a):
        subprocess.run(["git", "-C", str(code), *a], check=True)

    print("Getting the model's code...")
    if not (code / ".git").exists():
        git("init", "-q")
    git("fetch", "-q", "--depth", "1", CODE, COMMIT)
    git("checkout", "-q", "--force", COMMIT)
    print("Getting the voice model, a few GB...")
    hf_hub_download(WEIGHTS, "model.pt", local_dir=weights_file().parent)
    print("Getting the lyrics aligner...")
    Wav2Vec2Processor.from_pretrained(ALIGNER)
    Wav2Vec2ForCTC.from_pretrained(ALIGNER)
    print("Ready.")
