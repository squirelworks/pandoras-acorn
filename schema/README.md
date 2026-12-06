# Course data format

This is the shared, app-neutral layout for a course. One language-neutral
**level** file describes the concepts and the unit / lesson / activity / step
tree. One **language** file per target language holds the wording, speakers
and audio references. Files may be YAML or JSON.

The format is ours. It is meant to be exported onward into whatever a
particular app needs; it is not an app's own layout.

JSON Schema:

- [`level.schema.json`](level.schema.json) — `schema: acorn-level/1`
- [`language.schema.json`](language.schema.json) — `schema: acorn-language/1`
- [`acorn-export-1.schema.json`](acorn-export-1.schema.json) — `schema: acorn-export/1` (resolved acts)
- [`acorn-app-extras-1.schema.json`](acorn-app-extras-1.schema.json) — `schema: acorn-app-extras/1`
- [`runtime-profile-1.schema.json`](runtime-profile-1.schema.json) — `schema: runtime-profile/1`
- [`acornbundle-manifest-1.schema.json`](acornbundle-manifest-1.schema.json) — `schema: acornbundle-manifest/1`
- [`acorn-translit-1.schema.json`](acorn-translit-1.schema.json) — `schema: acorn-translit/1` (transliteration-input tables)

The last five describe the app-neutral `.acornbundle` written by
[`exporters/acornbundle/`](../exporters/acornbundle/).

Validate with:

```sh
pip install -r tools/requirements.txt
python tools/validate_course.py curriculum/sample-words-1/level.yaml langs/en-US/content.yaml
```

A small original sample (five English words) lives in
[`curriculum/sample-words-1/`](../curriculum/sample-words-1/) and
[`langs/en-US/`](../langs/en-US/). See those folders and
[`tools/README.md`](../tools/README.md) for how to regenerate images and audio;
generated media is not committed.

## Level file (language-neutral)

| Field | What |
|---|---|
| `schema` | `acorn-level/1` |
| `id` | Stable id. Language files point at this. |
| `level` | 1-based level number |
| `concepts[]` | Shared concept list: `id`, optional `image` (path relative to this file; no text in the picture), optional `tags` |
| `units[]` | Each has an `id` and `lessons[]` |
| `lessons[]` | Each has an `id` and `activities[]` |
| `activities[]` | `id`, `type`, `steps[]` |
| `steps[]` | `id`, optional `present` and `practice` (each may list `concepts` and `sentences` by id) |

`present` is material shown as an example. `practice` is material the learner
works with. A step may have either or both.

Activity `type` is a general teaching kind: `vocab`, `grammar`, `listening`,
`reading`, `writing`, `speaking`, `pronunciation`, `milestone`.

Ids are letters, digits, `_` and `-`, starting with a letter. They must be
unique among siblings (concepts in a level, units in a level, lessons in a
unit, and so on).

## Language file (one per target language)

| Field | What |
|---|---|
| `schema` | `acorn-language/1` |
| `level` | The level file's `id` |
| `language` | BCP-47 tag of the language being taught (`en-US`, `ja`, …) |
| `title` | Optional title in this language |
| `display_name` | Optional default display name the app shows (typically English). If omitted, `title` is used. |
| `native_name` | Optional name in the language being taught |
| `display_names` | Optional display-name map keyed by BCP 47 UI locale (`en`, `ja`, …) |
| `description` | Optional short description, also a BCP 47 map |
| `notices[]` | Optional `{id, kind, text, must_display}` entries. `kind` is `legal`, `disclaimer`, `attribution` or `other`. `text` is a localized map. The app must show every notice with `must_display: true`. |
| `licences` | Optional `{summary, attribution}` pointers at licence files that will live under `licences/` in the bundle |
| `speakers[]` | `id`, optional `name`, optional `voice` (for TTS when generating audio) |
| `items` | Map of concept id → wording |
| `sentences` | Optional map of sentence id → wording |

Each item: `text` (required), optional `forms` (accepted written variants),
optional `romanization`, optional `audio`. Each sentence: `text`, `concepts`
(the concept ids it uses), optional `romanization` and `audio`.

An audio take: `speaker` (a speaker id), optional `file` (path relative to
this file), optional `pace` (a free-form label for this take's speaking pace,
for example a slower reading). There is no fixed set of paces. Files may be
listed before they have been generated.

`source` says where a take comes from: `synthetic` (default; a build tool renders
it from the phonetic data, so `file` is optional) or `human` (a supplied recording
that replaces the synthetic take). A human take needs a `file`, should carry
`licence` and `attribution` (shown wherever the recording ships), and a phrase of
more than one word should carry an `alignment` (`[{text, start_ms, end_ms}]` in the
recording's own timeline). Exporters carry `source`, `licence` and `attribution`
through to the bundle, so a build can tell recorded from generated audio.

A language file must supply wording for every concept in the level, and for
every sentence a step references. Extra item keys that are not in the level
are an error.

## What this format does not include

App-specific packaging, store layout, quiz-engine settings, class or symbol
names, encryption, and review-algorithm parameters all live elsewhere. This
repo's own later pipeline (lexicon, grammar templates, flavors) can sit
alongside these files as it is built; it is not required to read a course
that is already authored in this format.
