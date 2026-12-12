# pandora's acorn

A clean-room generator for language course content packs. It works only from independent or openly licensed study sources, such as our JLPT, HSK and TOPIK study data.

**Status:** scaffold. The shared course data format is specified under `schema/`, with a small original sample; the generator pipeline is not written yet.

## Idea

- **One shared course layout** (`schema/`, `curriculum/`). It has levels, units, lessons and activities, all built over language-neutral *concepts*, so one curriculum and one image set serve every language.
- **One folder per language** (`langs/<code>/`). Each holds config, a lexicon, grammar templates, phonology and its sources. Adding a language should be a data job, not new code.
- **A step-by-step pipeline** (`pipeline/`). The steps are select, realize, image, TTS, pronunciation list, QA and export. Each step is cached, and native-speaker review is a required gate.
- **Output.** Neutral JSON plus a media manifest. Anyone can use it. Exporters for open formats live in `exporters/`; closed formats are not explored in this repo.

## Rules

See [docs/clean-room.md](docs/clean-room.md). In short:
- Only independent, licensed sources go into this repo.
- Every source and generated asset is logged in [docs/provenance.md](docs/provenance.md).
- Klingon and Baronh are planned for later. How to support them is still open (see the clean-room rules).

## Layout

| Path | What |
|---|---|
| `docs/` | Design, clean-room rules, provenance log |
| `schema/` | Our own general-purpose course and activity schema |
| `curriculum/` | Concept graph and unit plan, language-neutral |
| `langs/_template/` | Template for a language pack |
| `pipeline/` | Generator stages |
| `targets/` | One folder per export target app, with its needs |
| `exporters/` | Exporters for open-format targets |
| `sources/` | Source registry with licences |
| `tools/` | Helper scripts |

## Course data

A course is a language-neutral [level file](schema/README.md) plus one file per
target language. Validate a course with `python tools/validate_course.py`. The
sample in [`curriculum/sample-words-1/`](curriculum/sample-words-1/) is five
original English words; generated pictures and audio are not committed.

An app-neutral [`.acornbundle`](exporters/acornbundle/) directory can be built
from a level file plus a language file with `python tools/emit_acornbundle.py`.
See [`targets/acorn-app/`](targets/acorn-app/) and the bundle schemas under
[`schema/`](schema/).

## Licence

Copyright (c) 2026 Brian Hack.

- **App code, tools and schemas** (`tools/`, `schema/`, `pipeline/`, `exporters/`, and similar) are dual-licensed under the MIT License **or** Apache License 2.0, at your option. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
- **Our original course content** (`curriculum/`, `langs/`, and similar authored data) is licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). See [LICENSE-CONTENT](LICENSE-CONTENT).
- **Third-party material** under `sources/` keeps its own licences. See [sources/README.md](sources/README.md) and any per-source notes beside that material.

**Content rule.** Lewis & Short, LSJ, Allen & Greenough and Smyth (including the Perseus digitizations) are for fact-checking only. No text is copied from them into this repository or into generated content. Write everything in our own words.
