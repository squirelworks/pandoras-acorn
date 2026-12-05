# English (US) — sample wording

[`content.yaml`](content.yaml) realizes the `sample-words-1` level in English.
[`lang.yaml`](lang.yaml) records script and TTS voices.

To synthesize the listed WAV files (48 kHz 16-bit mono when ffmpeg is
available):

```sh
python tools/make_sample_media.py --audio
```

Audio is a build output and is not committed. See
[`tools/README.md`](../../tools/README.md).
