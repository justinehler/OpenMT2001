"""Reuse the engine artwork used by the macOS app, without binary assets in Git."""

from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from macos_app import png


if __name__ == "__main__":
    Path(sys.argv[1]).write_bytes(png(256))
