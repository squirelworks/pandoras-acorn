# Clean-room rules

1. **Inputs allowed.** Independent study sources whose licence is known and recorded, our own original writing, and the sanitized functional spec. The spec describes structure and field contracts only: activity types, slot shapes, counts, media formats, ID rules and interfaces.
2. **Inputs forbidden.** Any third-party course's text, images, audio, lesson ordering, prompt wording or excerpts, in any form, including "for reference".
3. **Spec intake.** Each spec version is stored in `docs/spec/` with its version and date. If a spec contains anything beyond structure, reject it and ask for a cleaned version.
4. **Conlangs, not yet.** Languages whose lexicon is a living author's protected invented expression (for example Klingon or Baronh) aren't independent, so for now they stay outside the clean-room pipeline. The goal is to support them one day. How to do that (sources, rights, packaging) is an open decision for a later discussion.
5. **Provenance.** Every source, model and tool that produces content (LLM, image, TTS) is logged in `provenance.md`, with its licence or terms.
6. **Review.** Generated sentences pass validation and native-speaker review before export.
