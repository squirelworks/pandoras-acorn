# acornbundle exporter

App-neutral emitter for an `.acornbundle` directory. It lives in the public
repository so any language-neutral app can consume it. It has no dependency
on any closed-format pack emitter and does not mention closed format names.

A bundle is the resolved form of one **variant course** (one language tag,
one curriculum). Dialects and pronunciation variants that share a curriculum
are emitted as separate bundles.

## Layout (directory form)

```
<id>.acornbundle/
  manifest.json              # acornbundle-manifest/1  (SHA-256 of every other file)
  content/course.json        # acorn-export/1
  extras/app-extras.json     # acorn-app-extras/1  (empty arrays are valid)
  runtime_profile.json       # runtime-profile/1
  media/<sha256>.<ext>       # Opus audio, WebP images when conversion is available
  fonts/<sha256>.<ext>       # WOFF2 when conversion is available, otherwise the source font
  licences/                  # per-file licence notes (OFL, content licence, tool-output notes)
```

The zip form of the same tree is allowed by the design doc; this emitter
writes a **directory** first so a bundle can be inspected and hashed without
an archive step. A zip writer can be added later without changing the
document schemas.

## Boundary

Callers either:

1. Load `acorn-level/1` + `acorn-language/1` and call `emit_from_paths`, or
2. Build an `acorn-export/1` document themselves (for example after running a
   G2P pass or attaching already-encoded media) and call `write_bundle`.

`acorn-export/1` is the shared boundary. Closed-format packing stays outside
this package.

## Command line

From the repository root:

```
python tools/emit_acornbundle.py emit curriculum/sample-words-1/level.yaml langs/en-US/content.yaml --out /tmp/sample.acornbundle --validate
python tools/emit_acornbundle.py validate /tmp/sample.acornbundle
python tools/emit_acornbundle.py --selftest
python -m unittest exporters/acornbundle/tests/test_acornbundle.py
```

## Licence

This exporter is app code, so it is dual-licensed MIT OR Apache-2.0 (see
`LICENSE-MIT` and `LICENSE-APACHE` at the repository root). Bundled course
content is original and intended under CC BY 4.0 (`LICENSE-CONTENT`). Third
party fonts and tool-output audio keep their own licences in `licences/`.
Each audio take records `source` (`synthetic` or `human`); human takes also carry
`licence` and `attribution`, and the validator rejects an unknown source or a human
take without a file.
Do not ship share-alike (BY-SA) data in a bundle; use our own data only.

## Open questions (simplest options we picked)

See also `targets/acorn-app/README.md`.

- Directory form, not zip. Zip can be a later packing step of the same tree.
- Media: convert to Opus (ffmpeg `libopus`, 24 kbps) and WebP (Pillow) when
  those tools are present; otherwise store the original bytes and keep the
  original extension. An importer may still prefer Opus/WebP.
- Fonts: WOFF2 via fontTools+brotli when present; otherwise copy the source
  TTF/OTF. The family name is taken from the caller.
- Hashes in `manifest.json` are hex SHA-256 of every file except
  `manifest.json` itself. The `sha256:` URI prefix is not used.
- `id_aliases` is always present and empty unless the caller fills it.
- Audio paces: source `pace` values are copied through; a caller that only
  has 1.0 can omit the others.
- `runtime_profile` is a small declarative subset: store-as-NFC, a named
  fold profile, whitespace tokenisation, an optional G2P id, and a font
  chain. It is not a full folding DSL.
- Course `id` is `{level_id}-{bcp47}`. `family` is the language-neutral
  level id. One bundle per variant, not one bundle holding every variant.
- We still author `acorn-level/1` and compile it to `acorn-export/1`.
  `acorn-level/2` grammar-point links are not required for Level 1 and
  extras arrays stay empty until we have notes to put in them.
- Locale-pack roots are not emitted. Keyboard data is: see below.

## Fonts: subsets, glyph forms and coverage

`write_bundle(fonts=[...])` entries may add `lang` (a BCP 47 tag that selects
glyph forms, e.g. Japanese vs Simplified vs Traditional Han shapes),
`scripts` (the course scripts the font serves) and `subset_text`. With
`subset_text` the font is cut to those characters as WOFF2, keeping every
layout feature, as CJK and other large scripts need (doc 29b ML-FN-3); the
caller adds its own safety margin and learner-input range. Subsetting makes a
Modified Version under the OFL, so prefer fonts with no Reserved Font Name or
rename the subset. `licence_name` avoids clashes when two fonts ship an
`OFL.txt`. The validator checks that a font naming `scripts` covers every
character of those scripts' text (doc 29b ML-FN-5a; needs fontTools).

## Language tags

`language`, `bcp47` and locale keys are checked as RFC 5646 tags: the full
section 2.1 grammar (extlang, script, region, variants, singleton extensions,
private use such as `la-x-classic` or `qaa-x-baronh`, and the irregular
grandfathered tags), plus the no-duplicate-variant and no-repeated-singleton
rules. Each private-use subtag is 1-8 letters or digits, so `la-x-classical`
(9) is refused. The IANA registry is not consulted. `bcp47.py` holds the
pattern, and the schemas carry the same pattern (a test keeps them equal).

## Font licences and Reserved Font Names

A font entry may carry `licence_path` or `licence_bytes`. When that licence
declares OFL Reserved Font Names (`with Reserved Font Names "A" and "B"`), the
emitter renames the converted or subset copy to the entry's `family` (which must
not use a Reserved Font Name) in the font's name table and keeps the copyright
and licence statements. Every disc with fonts also gets
`licences/FONTS-NOTE.txt`, naming the source font, the changes (subset, WOFF2)
and any rename. The validator fails a font whose name table still uses a
Reserved Font Name declared by its licence.

## Answer folding

`runtime_profile.json` `fold.profiles` is an ordered map of profile name to a
list of named primitives (for example `strict: []`,
`macron_optional: [strip_macron_breve]`, `loose: [case(simple), strip_punct]`).
An app checks the exact answer first, then each profile in order, and says which
primitives let an answer pass. Folding is only for comparing answers and never
changes what is shown. `fold.letters` lists characters that count as letters
(never stripped as punctuation). Four primitives read tables or sets declared next to
`profiles`: `explicit_map` and `strip_all_diacritics` use `fold.explicit_map` (letter to
replacement, for letters with no decomposition such as đ or ł; never derived from
decomposition), `strip_tone_marks` removes only the combining marks listed in
`fold.tone_marks` (vowel-quality marks stay), and `protect_letters` (listed in a profile)
keeps the characters in `fold.protect_letters` whole through every mark-stripping step of that
profile (й, ё, ñ where they are letters). `case(locale:<tag>)` applies that locale's
case rule (for example `tr`: I→ı, İ→i); an app without a rule for the tag skips the step.
Four further primitives cover script-specific folds that a pack
cannot express: `ignore_joiners` (drop tatweel, ZWJ, ZWNJ), `digit_unify` (Arabic-Indic, Persian and
other decimal digits to ASCII), `hangul_jamo` (compose conjoining/compatibility jamo typed one key at a
time) and `pinyin_tone_numbers` (`ma3` to `mǎ`). NFC of input and removal of bidi controls are always
on and are not named in a profile. The validator warns on names outside
`FOLD_PRIMITIVES` in `validate.py`. Apps must treat an unknown name as no fold.

## Writing direction

Direction is authored, never guessed (doc 29b ML-BD-1). A language file may
set `direction: rtl` for its speech script; multi-script courses set
`direction` on each `scripts[]` entry. `acorn-export/1` carries it on
`scripts[]`, and `runtime_profile.json` gets `scripts.<id>.direction` plus a
top-level `direction` for the speech script (absent means ltr). The
validator warns when a script's text reads the other way (by Unicode bidi
classes) so a missing declaration is caught; it never fills one in.

## Keyboards and transliteration input

`runtime_profile.json` carries `keyboard.profiles[]`, one input profile per
course script. Unless the caller authors a profile for a script, it is
**derived from the course text**: the base letters used, a shift layer when
the script has case, the combining marks needed, and per base letter only the
composed forms that occur (no impossible stacks), plus punctuation seen in
answers. `keyboard.default` names the first profile.

Callers may pass `translit_tables=[{"script": <script id or None>, "table":
<acorn-translit/1>}]` to `write_bundle`. Each table is written to
`input/translit/<id>.json`, linked from the matching profiles, and listed as
`acorn-translit: "1"` in `schema_versions`. Tables are declarative
(longest or first match, `unless_next` and `at_word_end` guards, output in
NFC); `translit.py` is the reference interpreter. The validator checks each
table against `schema/acorn-translit-1.schema.json` and runs its `tests`.

## Titles and extras

`acorn-export/1` units and lessons may carry `titles` (UI locale to title); an app picks its UI
locale, then the primary language, then `en-US`. `extras/app-extras.json` (`acorn-app-extras/1`) holds
optional content that is not an exercise: `glossary` (`concepts` and `sentences`, id to short meaning,
written in `glossary_locale`; shown where a word has no picture), `grammar_notes` (`id`, `unit`, optional
`family` and `locale`, `status`, `title`, `body`) and `readings` (`id`, `unit`, `sentences`: ids of
sentences that the course's reading acts already carry). Every field is optional. The validator warns
about glossary entries, notes or readings that name something the course does not have, about imageless
words without a gloss, and about `ai-draft` status.

## Names, notices and licences (read from the disc)

A language-neutral app hard-codes no language. Each bundle carries everything
course-specific on `manifest.json` (all of it optional, so older bundles still
validate):

- `names.display_name` and `names.native_name`, plus `names.display_names`
  (a map keyed by BCP 47 UI locale).
- `description`, a short localized map (also BCP 47 keys).
- `notices`: `{id, kind, text, must_display}`. `kind` is one of `legal`,
  `disclaimer`, `attribution`, `other`. `text` is a localized map. The app
  **must show** every notice with `must_display: true` when the bundle is
  installed or first opened.
- `licences.summary` and `licences.attribution` point at files under
  `licences/` (for example `licences/CONTENT-NOTE.txt`); `licences.files`
  lists every file in that directory.

Authors set the matching optional fields on the `acorn-language/1` file
(`display_name`, `native_name`, `display_names`, `description`, `notices`,
and `licences.summary` / `licences.attribution`). If `display_name` is
omitted, `title` is used. The emitter copies them into the manifest and
fills licence pointers from the files it wrote when the author did not
name them.
