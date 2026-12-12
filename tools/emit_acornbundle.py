#!/usr/bin/env python3
"""Thin CLI wrapper so the public tools/ directory can invoke the emitter.

Usage:
    python tools/emit_acornbundle.py emit curriculum/sample-words-1/level.yaml langs/en-US/content.yaml --out /tmp/sample.acornbundle --validate
    python tools/emit_acornbundle.py validate /tmp/sample.acornbundle
    python tools/emit_acornbundle.py --selftest
"""

from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "exporters"))

from acornbundle.__main__ import main  # noqa: E402


if __name__ == "__main__":
    argv = sys.argv[1:]
    if argv in ([], ["--selftest"], ["selftest"]):
        argv = ["selftest"]
    raise SystemExit(main(argv))
