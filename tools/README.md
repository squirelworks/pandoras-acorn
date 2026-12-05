# Tools

- [`validate_course.py`](validate_course.py) — checks a level file and its
  language files against the JSON Schema and a few consistency rules.
- [`make_sample_media.py`](make_sample_media.py) — draws the sample images and
  optionally synthesizes English audio.

```sh
pip install -r tools/requirements.txt
python tools/validate_course.py --selftest
python tools/validate_course.py curriculum/sample-words-1/level.yaml langs/en-US/content.yaml

# Optional: generate sample media (not committed)
pip install Pillow
python tools/make_sample_media.py                 # images → curriculum/sample-words-1/images/
python tools/make_sample_media.py --audio         # plus langs/en-US/audio/ (needs espeak-ng)
```

`--require-media` on the validator treats missing image and audio files as
errors. Without it, missing build outputs are warnings, which is the usual
state of a fresh checkout.
