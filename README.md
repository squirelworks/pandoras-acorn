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

## Licence

Not decided yet. Pack licences follow the licences of their sources, and those are decided per language. Until then, nothing here is offered under a licence.
