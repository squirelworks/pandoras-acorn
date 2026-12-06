# Acorn app bundle target

**Status:** initial exporter.
**Format:** directory-form `.acornbundle` (zip of the same tree is allowed later).
**Where the exporter lives:** `exporters/acornbundle/`

This is the in-house, app-neutral bundle described in the course-data-format
design (doc 28, plus the runtime and extras notes in doc 29b). A language-neutral
app core loads `runtime_profile.json` and `content/course.json`; it does not
need a closed-format pack.

## What this target needs from the neutral export

- Concept and sentence fields as resolved acts, each with NFC text per script,
  an `answer_set`, whitespace tokens, and optional IPA.
- Media as hashed files under `media/` (Opus and WebP preferred).
- A declarative `runtime_profile` (normalization, fold profile names, tokenizer,
  font chain, G2P id).
- An `acorn-app-extras/1` sidecar (grammar notes, readings, culture, contrasts,
  drills). Empty arrays are valid for a Level 1 vocabulary lesson.
- `manifest.json` with SHA-256 hashes and empty `id_aliases`.
- Course names, a short description, notices/disclaimers, and licence
  pointers on that same manifest. The app hard-codes no language: it reads
  `names`, `description` and `notices` from the disc, and **must show**
  every notice with `must_display: true`.

## Open questions

The exporter documents the simplest option taken for each ambiguity; see
`exporters/acornbundle/README.md`. The short list:

- Directory first, not zip.
- Convert to Opus/WebP/WOFF2 when the tools are installed, otherwise keep
  the source bytes.
- Hex SHA-256, no `sha256:` prefix; `id_aliases` always present, default `{}`.
- One bundle per variant course. Shared curriculum, separate language files.
- Author `acorn-level/1`, compile to `acorn-export/1`. Extras stay empty
  until there is original material to put in them.
- Keyboard input profiles derived from the course text, plus optional
  `acorn-translit/1` tables; no locale-pack root, no share-alike (BY-SA) data.
