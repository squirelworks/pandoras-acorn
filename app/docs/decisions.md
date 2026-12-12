# Acorn app — decisions (skeleton, 2026-12-07)

Each entry is a choice made overnight to get a working skeleton. All are
open for Brian to change.

## D1. Platform: Rust core → WASM, TypeScript UI, thin hosts

Follows doc 28 §3.1 (a SHOULD): one Rust core (`core/`) compiled natively and
to WASM; a TypeScript UI (`ui/`); hosts are the browser (PWA), Tauri on
desktop (`desktop/`, scaffold only) and, for now, a thin Android WebView
(`android/`).

Alternative still open: a native Kotlin + Compose Android app (as HSK study)
that uses the core through JNI or reimplements the small UI.

## D2. Android host is a WebView wrapper, not Tauri Android

The box has no Android NDK, so Tauri Android (or a JNI core) cannot be built.
The debug APK serves the same web build from its assets at the reserved
`https://appassets.androidplatform.net/` origin, so IndexedDB, fetch and
WebAssembly work as in a browser. Since the course download list (D-catalog below) the manifest asks for the
`INTERNET` permission, used only by the Add a course screen; lessons, review and progress never touch the network.

## D3. Progress is SQLite in the core (supersedes the skeleton's JSON document; see D13)

Doc 28 §3.9 asks for SQLite. The skeleton keeps progress as a single JSON
document managed by the core and stored by the host (IndexedDB key
`progress`). The shape (per disc id → lessons → acts, with content_version)
maps directly onto tables when SQLite arrives (wa-sqlite or OPFS in the web
build; rusqlite natively).

## D4. Installing discs

* Directory-form `.acornbundle` only (zip form later).
* The host hands every file to the core (`DiscFiles`), which strips a common
  root folder, verifies the disc, and returns the clean file set.
* Verification: manifest/course/extras/runtime-profile schemas (vendored from
  PA, see `core/schemas/PA_COMMIT`), known major schema versions, every hash
  in both directions, media/font/licence refs, notices, safe paths.
* A build-time "tray" (`tray/index.json` listing files) lets the app install
  discs that ship with it; browsers can also pick a folder.

## D5. No language list anywhere in the app

Names, native names, descriptions, notices, fonts, text direction, fold rules
and media all come from the disc (doc 29b §17). The app's own interface
strings are English only for now (`ui/src/i18n.ts`); they name no languages.

## D6. Notices

`must_display` notices block the course until acknowledged. Acknowledgement
is stored as a fingerprint of the notice text, so changed text is shown
again. All notices and licence files stay reachable from the course page.

## D7. Answer checking

Exact match after NFC and whitespace collapse is "correct"; a match after the
disc's `loose` fold profile is "accepted". Only `case(simple)` and
`case(none)` are implemented; unknown primitives are reported and skipped.
## D8. Keyboards and transliteration input

The on-screen keyboard comes from `runtime_profile.keyboard` on the disc
(profiles derived by the PA emitter from the course text: base letters, a
shift layer when the script has case, combining marks, and only the composed
forms that occur). Quick keys show those composed forms; the full grid is
behind a Keyboard toggle. `acorn-translit/1` tables on the disc appear as
"Type with" chips; conversion runs live outside IME composition, leaving a
still-ambiguous tail as typed (e.g. a final s), and runs once more on submit.
The core re-runs every table's own tests at install. Discs without keyboard
data fall back to a strip of the non-ASCII letters in the lesson's answers.

## D9. Writing direction

Direction comes from the disc (`runtime_profile.direction` and
`scripts.<id>.direction`, authored in the generator, never guessed). Every
course-text span and the answer field carry `lang` and `dir`; secondary
script lines (e.g. a transliteration) carry their own direction; keyboard
key flow follows the script. The UI chrome stays LTR because its strings are
English only; mirroring by UI locale (ML-BD-2) comes with UI translations.
Bidi controls (LRM, RLM, ALM, embeddings, isolates) are ignored when
answers are compared. RTL discs still need a bundled shaping-capable font
(the RTL test disc has none and falls back to the system font).

## D10. Fonts per script

Each `font_chain` entry may name the scripts it serves and a `lang` for glyph
forms. The player orders the chain per script (the script's own fonts first,
the rest as fallback), so e.g. kana come from a per-course Noto Sans JP
subset and romaji from Gentium on the same act. The runtime cmap coverage
re-check (doc 29b ML-FN-6) is not done yet; the generator's validator checks
coverage before a disc is written.

## D11. Answer checking ladder

The checker strips bidi controls, applies NFC and collapses whitespace, then
tries an exact match. After that it tries each `fold.profiles` entry in the
order the disc lists them (for example strict → macron_optional →
latin_orthography → loose). The first profile that matches gives "accepted".
The verdict names the primitives that the match actually needed, and the player
shows them as plain-language labels ("Accepted, but check: accent marks").
Folding is only for comparing and never changes what is displayed.
`iota_subscript_adscript` works on the answer side: it adds an adscript spelling
of each expected answer. `fold.letters` protects characters such as an
apostrophe-letter from `strip_punct`. Unknown primitive names are reported and
skipped, so the comparison only gets stricter.

Five more primitives read declarations next to `fold.profiles`:
- `case(locale:<tag>)` lowers with that locale's rule. Turkic locales (tr, az,
  crh) map I→ı and İ→i; a set of locales with the default rule is accepted;
  any other tag is reported and skipped rather than guessed.
- `explicit_map` applies `fold.explicit_map` (letter → replacement) for letters
  with no decomposition (đ, ł, ø). It is never derived from NFD. Without a
  table the step is skipped and reported.
- `strip_tone_marks` removes only the combining marks in `fold.tone_marks` and
  leaves vowel-quality marks (breve, circumflex, horn). Without a declared set
  the step is skipped and reported.
- `strip_all_diacritics` removes all marks and then applies `explicit_map`.
- `protect_letters`, when a profile lists it, keeps the characters in
  `fold.protect_letters` whole through every mark-stripping step of that
  profile (й, ё, ñ where they are letters).

## D11b. What the RS format cannot declare, the app does (docs 30, 31, 39)

Always on, in the core: NFC of learner input (so decomposed Hangul jamo, base+mark
sequences and Hebrew/Arabic marks compare as the disc wrote them), whitespace, bidi
controls. Named primitives a disc lists in a fold profile:
- `ignore_joiners`: tatweel U+0640, ZWNJ U+200C and ZWJ U+200D never count (RS does not skip them mid-word);
- `digit_unify`: Arabic-Indic, Extended Arabic-Indic and fullwidth digits to ASCII;
- `hangul_jamo`: compatibility jamo typed on a Korean keyboard compose into syllables
  (initial + vowel + optional final, compound vowels and final clusters, a final that
  is followed by a vowel moves to the next syllable); decomposed conjoining jamo already
  compose through NFC;
- `pinyin_tone_numbers`: `han4zi4`, `nv3`, `lu:4`, `ma5` become tone-marked pinyin (a or e, else the o of
  ou, else the last vowel); a letter run before a digit that is not one syllable stays as typed.
Each is applied to both sides, reported in the verdict's `folds`, and never loosens a
profile that does not list it. Not done yet: Thai dictionary word-break (doc 36).

## D12. Exercise forms come from the disc's media

`exercise_plan(course, lesson, seed)` in the core picks a form for each
challenge act using only what the disc carries:
- picture choice, when the act and at least one word already met have images;
- listen and choose, for pronunciation activities with sound;
- dictation, when there is sound;
- otherwise plain typing.

Wrong options come from words the learner has met, this lesson first, up to
three of them. The order is seeded (a random seed per play, fixed in tests).
Choice results are recorded the same way as typed results. Speaking practice was
deferred here and added in D15.

## D15. More exercise forms and speaking

With the `variety` option on (callers pass it; the web UI always does; off keeps the D12 forms only),
the plan also draws on forms that still use only the disc's own media:
- **word_choice**: pick the meaning/word from options (text only, so it works on discs without images);
- **match**: pair words with their glosses;
- **flashcard** (review only): reveal, then rate Again/Hard/Good/Easy; the rating goes
  to FSRS as the explicit rating;
- **speak** (needs the `speaking` setting, off by default, and a disc recording of the target).

Speaking is never graded. The learner hears the model, records, and the core compares
the sound's shape with the model recording (`speech_score`: log-mel features, cepstral
mean/variance normalisation, dynamic time warping). It answers `close`, `uncertain` or
`far`, with the raw distance; the thresholds were calibrated on recordings of the same
word slowed, sped up, pitch-shifted and phone-filtered against other words. It is a coarse
shape check, not a phoneme recogniser, can be wrong, and the screen says so. An attempt is
logged (`progress.record_speak`) as speaking practice only: no lesson result, no card rating.
The Android host asks for `RECORD_AUDIO` only when the page requests the microphone (at
the first Record tap), only for its own origin, and denies every other permission request;
a refusal leaves the exercise skippable. Audio never leaves the device.

## Known gaps / mismatches

* PA `validate.py` rejects BCP 47 singleton subtags (`x` in `la-x-classic`)
  in localized-text keys; the core allows them. Align PA when next touched.
* The WASM build is ~2.4 MB (JSON-schema validator dominates); trim later.
* Folder install is browser-only; the Android WebView cannot pick folders
  (needs a native picker or zip import).
* Greek L1 bundles currently inherit the `latin-l1` family id from the
  generator (noted on the roadmap).

## D13. SQLite in the Rust core, one JSON command API

The learner database is SQLite owned by the core (`engine.rs`), reached through
`Engine::call(method, json)` (`api.rs`, documented in `core-api.md`). Native
builds use libsqlite3-sys (bundled); the wasm build uses sqlite-wasm-rs (MIT),
whose C source is compiled with a wasm-capable C compiler (`zig cc` through
`tools/zigcc-wasm.sh`, or clang). The database is an in-memory image that the
host stores as bytes (IndexedDB on the web build), so the same code and schema
serve the browser, the Android WebView, the desktop shell and a later
Compose/UniFFI front end. The skeleton's `acorn-progress/1` JSON is imported
once on first start. Backups are `acorn-backup/1` JSON (portable, mergeable,
newest `updated_at` wins), CSV history, or the raw database file.

## D14. Spaced review, lesson flow, updates, RTL

* **Review.** One FSRS-6 card per content `ref`, created when a lesson is finished
  (worst answer in that play wins) and keyed by disc id, so variants never share a
  schedule. Review answers rate the card and are logged, but never rewrite lesson
  results. Sessions are built by the core from the disc's own media (`exercise_for`).
* **Flow.** Unlocking is computed in the core (`flow.get`) from lesson order, unit
  order and the `level`/`lang_key`/`variant_id` of the discs; no id or language is
  named. A level opens when the installed disc one level below, of the same language
  and variant, is finished; if that disc is not installed the level is open.
  Superseded in 0.6.1: lessons are never locked (see D-open-lessons below). Finished lessons stay finished.
* **Updates.** Progress belongs to the disc id. After an install the host calls
  `course.reconcile`; lessons and cards the new version dropped are marked orphaned
  (hidden, never deleted, restored if they return). Removing a disc keeps progress
  unless the learner chooses to delete it; leftovers are listed in Settings.
* **Interface language and direction.** String tables live in `ui/src/strings/`; a
  missing key falls back to English. The core picks the table (`locale.pick`) and the
  layout direction (`locale.direction`); the page gets `lang` and `dir`, CSS uses
  logical properties, disc text keeps the direction its own disc declares. The Arabic
  table is machine-translated (status `ai-draft`, marked in `strings/ar.ts`), not reviewed by a native
  speaker yet, and exists so RTL is real and tested.
* **No confirm().** Inline questions replace `confirm()`, which WebView hosts handle
  unevenly.

## D16 Extras: titles, glosses, grammar notes, readings

Discs may carry unit and lesson `titles` (per UI locale) in `content/course.json` and an
`extras/app-extras.json` (acorn-app-extras/1) with a glossary, grammar notes and readings. All
fields are optional, so older discs play as before. The core resolves them (`course.extras`,
`course_outline`); the UI only displays: unit and lesson titles on the course screen, a
word's or sentence's gloss next to the word when it is shown or answered (shown wherever the
disc has a gloss, which matters most for words with no picture), a "Notes and readings" screen per
unit. A gloss is written in `glossary.locale` and is shown as is, with that locale as `lang`;
notes and readings follow the learner's UI language, then English. `ai-draft` content is marked
as machine-drafted on screen. Nothing names a curriculum or language.

## D17 — Multi-level courses (handoff doc 43)

Each level is its own course and its own disc (`-L<n>-` in the id, `levelIndex`). The core groups installed discs by `lang_key` + `variant_id` (`library.groups`) and the library shows one section per language, levels in order, with a hint when a lower level is not installed. There are no prerequisite fields: a level 2 disc installs and opens without level 1. When the lower level *is* installed and unfinished, the level shows a hint (`earlier_level`), not a lock (D-open-lessons).

## One bundled course, other courses as zips (2026-12-08)

* The APK and the Windows build carry exactly one course, `first-words-1-la-x-classic` (Level 1 Classical Latin).
  `tools/build-web.mjs` refuses more than one `--disc`; `tools/build-apk.sh` takes exactly one.
* On first run `ui/src/bundled.ts` installs the tray's disc through `installFromTray()`, the same verify/save/reconcile
  path every disc takes. A one-time marker (`first_run_install_done` in the kv store) keeps it from returning after the
  learner removes it; it can be reinstalled from the install screen like any other disc. No other code knows it is special.
* Every other course is a zipped `.acornbundle` (files at the zip root) that the learner picks from the file chooser.
  `tools/zip-discs.py` writes `out-discs/<disc>.zip`, `SHA256SUMS` and `index.json`; `tools/build-release.sh` builds the APK,
  the Windows zip and `out-discs/` together and writes `out-release/SHA256SUMS`.
* Private courses (ids in the local, gitignored `tools/private-discs.local.txt`) are never bundled or put in `out-discs/`;
  `build-web.mjs` and `zip-discs.py` refuse/skip them and `tools/check-no-private.py` scans the dist, APK, Windows zip and
  disc zips. A private course can only be written as a separate file with `zip-discs.py --private-out DIR`.

## D-catalog. Courses can be downloaded from a public data repo

Course discs are plain files in `squirelworks/pandoras-acorn-data` under `v0/` (not release assets, which a browser page
cannot read). The Add a course screen reads `v0/index.json` from `CATALOG_BASE` (`ui/src/catalog.ts`, one constant) and
fetches each disc by its relative `file` name. A download is checked against the catalog (size and sha256) and then goes
through the same install as a picked file, where the disc's own manifest hashes are verified. Private discs are never in
the repo. Stage the repo from `out-discs/` with `tools/stage-data-repo.py`.

## D-open-lessons. No lesson is locked (0.6.1)

Advanced learners and anyone skipping ahead can start any lesson of any course. The old rules (a lesson opens when the one
before is finished, a level opens when the level before is finished) and the `unlock_all` setting are gone. The course screen
marks the first unfinished lesson "Recommended next" (`flow.next`) and shows a gentle hint on a level whose earlier level is
installed and unfinished; a tap on any Start always plays. Unit notes and readings were never gated. Old `unlock_all` rows in a
learner's settings or backup are ignored.

