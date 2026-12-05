# Language packs

One folder per language, named with a BCP-47 tag (`en-US`, `ja`, …).

- `lang.yaml` — typological notes and default TTS voices, as in
  [`_template/lang.yaml`](_template/lang.yaml).
- `content.yaml` (or `.json`) — the wording, speakers and audio refs for a
  level, following [`schema/language.schema.json`](../schema/README.md).
- `sources.yaml` — sources and licences, as in the template. The sample
  English pack is original writing, so it has no third-party sources.

Audio files under `audio/` are generated and are not committed.
