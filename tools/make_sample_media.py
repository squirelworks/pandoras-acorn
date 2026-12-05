#!/usr/bin/env python3
"""Generate the sample course's images and (optionally) audio.

Outputs are build products and are not committed:

    curriculum/sample-words-1/images/*.png
    langs/en-US/audio/*.wav

Images are simple original drawings (Pillow). Audio is optional and uses
espeak-ng, writing 48 kHz 16-bit mono PCM WAV (the repo's media-master shape).

Usage:
    python tools/make_sample_media.py            # images only
    python tools/make_sample_media.py --audio    # images + English audio
    python tools/make_sample_media.py --audio --pace slow
        # also write a slower take per item and speaker (optional pace label;
        # add matching audio entries to the language file if you want them listed)
"""

from __future__ import annotations

import argparse
import math
import os
import shutil
import subprocess
import sys
import tempfile
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
IMAGE_DIR = ROOT / "curriculum" / "sample-words-1" / "images"
AUDIO_DIR = ROOT / "langs" / "en-US" / "audio"
W, H = 640, 480

# text, voice, default words-per-minute (espeak-ng -s)
ITEMS = {
    "apple": "an apple",
    "sun": "the sun",
    "tree": "a tree",
    "house": "a house",
    "fish": "a fish",
}
SPEAKERS = {
    "a": "en-us+m3",
    "b": "en-us+f3",
}
PACES = {
    "default": 165,
    "slow": 110,
}


def canvas(bg=(235, 245, 255)):
    from PIL import Image, ImageDraw

    img = Image.new("RGB", (W, H), bg)
    return img, ImageDraw.Draw(img)


def draw_apple():
    img, d = canvas()
    d.ellipse((210, 140, 430, 360), fill=(210, 40, 40), outline=(120, 20, 20), width=5)
    d.rectangle((314, 100, 326, 150), fill=(100, 60, 20))
    d.ellipse((326, 95, 400, 130), fill=(60, 160, 60))
    return img


def draw_sun():
    img, d = canvas((150, 200, 255))
    cx, cy, r = 320, 240, 90
    for i in range(12):
        a = i * math.pi / 6
        d.line((cx, cy, cx + 180 * math.cos(a), cy + 180 * math.sin(a)), fill=(255, 200, 0), width=10)
    d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=(255, 220, 40), outline=(230, 160, 0), width=5)
    return img


def draw_tree():
    img, d = canvas((200, 235, 255))
    d.rectangle((0, 400, W, H), fill=(90, 170, 70))
    d.rectangle((290, 280, 350, 420), fill=(110, 70, 30))
    d.ellipse((180, 70, 460, 330), fill=(40, 140, 50))
    return img


def draw_house():
    img, d = canvas((200, 235, 255))
    d.rectangle((0, 400, W, H), fill=(90, 170, 70))
    d.rectangle((180, 230, 460, 420), fill=(240, 220, 170), outline=(120, 90, 50), width=4)
    d.polygon([(150, 235), (320, 90), (490, 235)], fill=(170, 50, 40))
    d.rectangle((290, 320, 350, 420), fill=(120, 80, 40))
    return img


def draw_fish():
    img, d = canvas((60, 140, 220))
    d.ellipse((150, 170, 430, 330), fill=(255, 150, 40))
    d.polygon(((410, 250), (520, 160), (520, 340)), fill=(255, 120, 20))
    d.ellipse((200, 215, 230, 245), fill=(20, 20, 20))
    return img


DRAW = {
    "apple": draw_apple,
    "sun": draw_sun,
    "tree": draw_tree,
    "house": draw_house,
    "fish": draw_fish,
}


def write_images() -> None:
    try:
        from PIL import Image  # noqa: F401
    except ImportError as exc:
        raise SystemExit("Pillow is required for images (`pip install Pillow`)") from exc
    IMAGE_DIR.mkdir(parents=True, exist_ok=True)
    for name, fn in DRAW.items():
        dest = IMAGE_DIR / f"{name}.png"
        fn().save(dest, "PNG")
        print(f"wrote {dest.relative_to(ROOT)}")


def wav_from_espeak(text: str, voice: str, wpm: int, dest: Path) -> None:
    """espeak-ng --stdout is typically 22.05 kHz; resample to 48 kHz 16-bit mono."""
    if not shutil.which("espeak-ng"):
        raise SystemExit("espeak-ng is not installed (needed for --audio)")
    raw = subprocess.run(
        ["espeak-ng", "-v", voice, "-s", str(wpm), "--stdout", text],
        check=True,
        capture_output=True,
    ).stdout
    # espeak-ng writes a WAV on stdout
    dest.parent.mkdir(parents=True, exist_ok=True)
    src = Path(tempfile.mkstemp(suffix=".wav")[1])
    try:
        src.write_bytes(raw)
        if shutil.which("ffmpeg"):
            subprocess.run(
                ["ffmpeg", "-v", "error", "-y", "-i", str(src), "-ac", "1", "-ar", "48000", "-sample_fmt", "s16", str(dest)],
                check=True,
            )
        else:
            # Keep espeak-ng's own WAV if ffmpeg is not around; still 16-bit PCM.
            dest.write_bytes(raw)
            with wave.open(str(dest), "rb") as w:
                print(f"  note: {dest.name} is {w.getframerate()} Hz (install ffmpeg for 48 kHz masters)")
    finally:
        src.unlink(missing_ok=True)


def write_audio(paces: list[str]) -> None:
    AUDIO_DIR.mkdir(parents=True, exist_ok=True)
    for item, text in ITEMS.items():
        for spk, voice in SPEAKERS.items():
            for pace in paces:
                wpm = PACES[pace]
                name = f"{item}-{spk}.wav" if pace == "default" else f"{item}-{spk}-{pace}.wav"
                dest = AUDIO_DIR / name
                wav_from_espeak(text, voice, wpm, dest)
                print(f"wrote {dest.relative_to(ROOT)}")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--audio", action="store_true", help="Also synthesize English audio with espeak-ng")
    ap.add_argument("--pace", action="append", choices=sorted(PACES), help="Extra speaking pace to generate (repeatable). Default takes are always written.")
    args = ap.parse_args(argv)
    write_images()
    if args.audio:
        paces = ["default"] + [p for p in (args.pace or []) if p != "default"]
        write_audio(paces)
    return 0


if __name__ == "__main__":
    sys.exit(main())
