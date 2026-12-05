# Generator design (draft)

## Schema (core)
The authored file format is in [`schema/`](../schema/README.md) (`acorn-level/1` and `acorn-language/1`). Course > Level > Unit > Lesson > Activity, plus a milestone conversation per unit. Activities are typed templates (vocab, grammar, listening, reading, writing, speaking, pronunciation). Their slots reference items by ID, and items are language-neutral concepts.

## Curriculum
Defined once over concepts: the concept sequence, the grammar points per unit, recycling counts and the spaced-review schedule. Image prompts attach to concepts.

## Language pack (`langs/<code>/`)
- `lang.yaml`: BCP-47 code, script, direction, segmentation, romanization, plural and number rules, register axes, TTS and ASR backends and voices
- `lexicon/`: concept-to-lemma mapping, with level and frequency tags, inflections, and source and licence per row
- `grammar/`: data templates that realize concept frames, with agreement features, plus hand-written sentence lists as an escape hatch
- `phonology/`: G2P or IPA source and the phoneme inventory
- `sources.yaml`: every input with its licence. The build refuses rows without one.

## Pipeline
select > realize (LLM draft + validator + native review) > image > TTS > pron-list > QA > export (neutral JSON + media manifest)

## Pilot
One level and one unit, in Japanese (JLPT data) and Mandarin (HSK data). Korean (TOPIK) follows once its sourcing is resolved.

## Current focus
Gather and license-check the source data (lexicons, grammar points, example sentences, phonology) for the pilot languages. App-specific formatting is out of scope for now.

## Level flavors (from Brian, 2026-12-05)
Each level can have selectable flavor variants, so a learner can replay a unit in a harder version. A flavor keeps the same concept sequence and milestones. It adds realizer rules, harder grammar, extra registers and the awkward edge cases, and it selects harder items. So a flavor is a flavor id plus extra rules and selection over the same curriculum, not a separate course.

## Hard languages (from Brian, 2026-12-05)
For languages like Khmer, we generate the best content we can and point to our other study repos for deeper understanding. Thin TTS and ASR support is an accepted limitation, not a blocker.

## Export targets
The core data and schema stay app-neutral. Each target app gets its own exporter that reads the neutral JSON and media manifest, so supporting a new app means adding an exporter, not changing the data. The neutral schema has to carry everything the targets need: fields, media refs, review metadata and pronunciation lists.

Open, documented targets can live here:
- **Anki:** `.apkg` decks with note types and templates, audio and images, and tags by level, unit and flavor.
- **Plain TSV/CSV:** for flashcard apps that import it (Quizlet, Mnemosyne and similar).
- **Our own apps:** the JLPT, HSK and TOPIK study apps.
- **Generic JSON:** the neutral export itself.

Exporters for closed or proprietary formats are not explored in this repo.

Each target has a folder under `targets/` recording, in generic terms, what fields and media it needs. These are never copies of anyone's spec.

## Neutral data model (draft, v0)
- **Concept (shared):** stable id, semantic tags, word class, one image ref (no embedded text, consistent style), level band, flavor bindings.
- **Item (concept x language):** written form, optional romanization (flagged per language), IPA, one native audio ref, optional inflection info and register tag.
- **Sentence:** text, optional romanization, the concept ids it uses, audio ref, IPA phrase form, difficulty.
- **Pronunciation list:** written form, IPA, audio ref and difficulty.
- **Review:** an optional suggested interval per item, as a hint only. The consuming app decides the actual timing.
- **Media masters:** images as PNG up to 1024x1024. Audio as mono 48 kHz 16-bit PCM WAV, trimmed and normalized to -18 LUFS. Each exporter transcodes for its target.

## Decisions (2026-12-05)
- Flavors are declared per level by default, with per-unit overrides allowed. Per-activity overrides are rare exceptions.
- IPA symbols are shared across languages, with a declared phoneme inventory per language in `langs/<code>/phonology/`.
- There is one shared multilingual concept graph, and per-language packs realize it.
