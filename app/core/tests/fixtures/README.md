# Test discs

The discs were emitted by the public pandoras-acorn emitter
(`tools/emit_acornbundle.py`, commit recorded in `../../schemas/PA_COMMIT`):

- `sample-words-1-en-US.acornbundle`: the public sample word list (five
  pictures, no audio).
- `disc-labels-qaa.acornbundle`: the public disc-labels fixture (names,
  localized description, a must_display not-affiliated disclaimer with
  generic wording).
- `rtl-sample-he.acornbundle`: three common nouns in a right-to-left script
  with a left-to-right transliteration line (authored `direction: rtl`), for
  bidi handling. A test disc, not a course.

Course content is original pandoras-acorn content, intended under CC BY 4.0.
Regenerate them with the emitter rather than editing by hand (hashes would break).
