# Clean-room rules

1. **Inputs allowed.** Independent study sources whose licence is known and recorded, and our own original writing.
2. **Inputs forbidden.** Any third-party course's text, images, audio, lesson ordering, prompt wording or excerpts, in any form, including "for reference".
3. **Neutral output.** This repo defines its own general-purpose course schema and data. Formatting for any particular app or engine is done elsewhere, and app-specific specs are not stored here.
4. **Conlangs, not yet.** Languages whose lexicon is a living author's protected invented expression (for example Klingon or Baronh) aren't independent, so for now they stay outside the clean-room pipeline. The goal is to support them one day. How to do that (sources, rights, packaging) is an open decision for a later discussion.
5. **Provenance.** Every source, model and tool that produces content (LLM, image, TTS) is logged in `provenance.md`, with its licence or terms.
6. **Review.** Generated sentences pass validation and native-speaker review before export.
