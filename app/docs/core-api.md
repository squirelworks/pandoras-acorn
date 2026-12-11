# Acorn core API (for the web UI today, a Compose/UniFFI front end later)

All learner logic lives in the Rust core (`core/`). A front end needs four
calls and a way to store bytes; everything else is a JSON command.

```
Engine::open(saved_bytes | none)  -> Engine      // empty database when none; error if unreadable or from a newer app
engine.call(method, args_json)    -> json | error // the commands below
engine.is_dirty()                 -> bool         // changed since the last save
engine.save()                     -> bytes        // a standard SQLite file image; store it, clears dirty
engine.import(bytes, "merge"|"replace") -> report // backup file (JSON or raw database)
```

Web build: these are `engine_open`, `engine_call`, `engine_dirty`, `engine_save`,
`engine_import` (wasm-bindgen). The UI stores the bytes in IndexedDB
(`blob:engine.sqlite`) after each call that left the engine dirty. A native
front end can keep the bytes in a file (or open the same image with any SQLite).

Conventions: times are epoch milliseconds UTC and are passed in as `now`
(the core never reads a clock); ids are the disc's content ids; a `disc` argument
is the `Disc` JSON returned when the disc was verified; a `course` argument is
the disc's `content/course.json` (object or text). Errors are strings. The
engine never keeps course content; hosts own the disc files.

## Storage

One SQLite database, `PRAGMA user_version = 1` (`DB_VERSION`). Tables:
`settings`, `course`, `notice_ack`, `lesson`, `act_result`, `attempt`, `card`,
`review_log`. Variants never share rows (everything is keyed by the disc id).
Results record the content version they were earned on. A database written by
a newer version is refused, not changed.

## Commands

| method | arguments | result |
|---|---|---|
| `settings.get` | | `{key: value}` of the stored values only |
| `progress.pending_notices` | `disc` | notices (`must_display`) not yet acknowledged in their current wording |
| `progress.acknowledge_notices` | `disc` | `true` |
| `progress.record_act` | `disc`, `lesson_key`, `act_key`, `ref`, `verdict` (`correct`/`accepted`/`incorrect`/`skipped`), `kind` (`lesson`/`review`, default `lesson`) | `true` |
| `progress.complete_lesson` | `disc`, `lesson_key` | `true` |
| `progress.summary` | `disc`, `course` | per lesson: `completed`, `correct`, `incorrect`, `skipped`, `challenges`, `older_version` |
| `progress.forget_course` | `disc_id` | `true` (deletes everything learned for that disc) |
| `progress.complete_lesson` also creates or updates one FSRS-6 card per challenge `ref` (worst answer in that play wins; correct → Good, accepted → Hard, incorrect → Again) | | |
| `srs.rate` | `disc`, `card_key`, `rating` (1 Again … 4 Easy) | `CardInfo`: `card_key`, `rating`, `due` (unix s), `interval_days`, `reps`, `lapses` |
| `srs.due` | `disc_id`, `limit` (50) | `DueCard[]` ordered most overdue first: `card_key`, `due`, `overdue_days`, `recall`, `reps` |
| `srs.stats` | `disc_id` | `cards`, `due_now`, `due_tomorrow`, `mature`, `average_recall`, `reviews_total` |
| `review.session` | `disc`, `course`, `size` (10), `seed`, `lessons` (optional keys), `include_not_due` (false) | `{items: [{card_key, lesson_key, act, exercise}], due_total}`; each item is a ready exercise (picture choice, word choice, match, flashcard, listen-and-choose, dictation, typing or speak, from the disc's own media; the last needs the `speaking` option) |
| `review.answer` | `disc`, `card_key`, `lesson_key`, `act_key`, `verdict` | `CardInfo`; logs a `review` attempt and reschedules the card, lesson results stay untouched |
| `text.ruby` | `base`, `reading`, `type` (a script's `ruby.type`) | `[{base, rt}]`: the reading over the text. `chinese_ideographs` puts one whitespace-separated reading syllable over each Han character when the counts agree; otherwise one reading spans the whole phrase. The player uses it on given acts whose speech script declares `ruby.aligned_script` in the runtime profile. |
| `library.groups` | `discs` (installed disc summaries with `lang_key`, `variant_id`, `bcp47`, `level`) | `[{lang_key, variant_id, bcp47, discs: [disc ids by level], levels, missing_levels}]`. One group per language + variant, levels in order; `missing_levels` lists lower levels that are not installed (informational: doc 43 has no prerequisites, so any level installs and opens alone). |
| `flow.get` | `disc`, `course`, `installed` (`[{disc, lessons: [lesson keys]}]`, the other installed discs) | `{earlier_level, lessons: [{key, status: done/open}], units: [{unit_id, unit_number, lessons, completed, review_ready}], next, completed}`. Nothing is locked: every lesson can be started at any time. `next` is the recommended lesson, the first one not yet finished. `earlier_level` (`{disc, level, lessons_done, lessons_total}`) is set on a disc of level N > 1 while the installed disc with the same `lang_key`/`variant_id` and level N-1 has unfinished lessons; hosts show it as a hint only. `review_ready`: unit finished and the disc has cards; pass the unit's `lessons` to `review.session` for a unit review. |
| `course.reconcile` | `disc`, `course` | `{had_progress, previous_version, new_version, lessons_kept, lessons_orphaned, lessons_restored, cards_kept, cards_orphaned, cards_restored, act_keys_migrated}`. Call after installing a disc (new or newer version). Progress belongs to the disc id and is kept. Lessons and cards the new version no longer has are marked `orphaned` (hidden from summaries, queues and stats, still in backups) and come back if a later version restores them. `progress.summary` counts only answers to acts the course still has. Act keys are `activity/step/act`. Content 1.1.0 made those ids unique across the course (each is the parent's id, the separator and the old id); the manifest says so in `id_aliases.scoped_ids` and `reconcile` rewrites stored `act_result` and `attempt` keys from the old form to the new one (`act_keys_migrated`), so nothing earned is lost. Lesson keys (`unit/lesson`) and card keys (concept refs) never changed. |
| `progress.courses` | | `[{disc_id, content_version, lessons_done, cards, last_at}]` for every disc id with stored progress, installed or not. Removing a disc keeps its progress; `progress.forget_course` deletes it. |
| `exercise.plan` | `course`, `lesson_key`, `seed`, `variety` (false), `speaking` (false) | one exercise per challenge act: `{act_key, kind, ...}`; kinds `picture_choice`, `word_choice`, `match`, `listen_choose`, `dictation`, `type`, `speak`. `variety` adds word choice, match and (when `speaking`, and the act has a recording) speak. Seeded and deterministic. |
| `course.extras` | `course`, `extras` (the disc's `extras/app-extras.json`, object or text; may be absent), `locales` (UI preferences, most preferred first) | `{glossary:{locale,status,concepts:{id:gloss},sentences:{id:gloss}}, notes:[{id,unit_id,title,body,locale,status}], readings:[{id,unit_id,title,locale,status,items:[act]}]}`. Notes and readings that exist in several locales resolve to the best match for `locales`, then English, then the first. A reading's `items` are the course's own acts for its sentences, in order (text, other scripts, IPA, audio). `status` `ai-draft` means unreviewed (`glossary.status` is `draft` then). An empty `extras` gives an empty view. |
| `speech_score` (direct export, not via `call`) | `model`, `model_rate`, `attempt`, `attempt_rate` (mono f32 samples) | `{distance, score, label: close/uncertain/far, model_ms, attempt_ms}`; coarse sound-shape comparison, can be wrong, never graded. Log the attempt with `progress.record_speak`. |
| `locale.direction` | `tag` (UI locale, e.g. `ar-EG`) | `"ltr"` or `"rtl"`: an explicit script subtag decides (`ku-Arab` rtl, `az-Latn` ltr), else the language's usual script (CLDR). About the app's own interface; a disc declares the direction of the language it teaches. Needs no open database in the web build (`locale_direction`). |
| `locale.pick` | `available` (tags with an interface table), `preferred` (most preferred first) | the best available tag (exact, then same language) or `null`; the host falls back to its default. |
| `settings.schema` | | the settings the app knows: `[{key, kind: choice/number/toggle/language, default, min, max, step, options}]`. Hosts draw the settings screen from this. Keys: `ui_language` (`auto` or a tag), `audio_speed` (0.5-1.5), `typing_aids` (`auto`/`on`/`off`), `session_size` (5-30), `speaking` (toggle, default off). |
| `settings.all` | | every setting with its stored or default value, as text |
| `settings.set` | `key`, `value` | the normalised stored value; unknown keys and out-of-range values are errors (replaces the raw `settings.set` of the first version) |
| `settings.reset` | `key` | `true` (back to the default) |
| `stats.overview` | `tz_offset_min` (minutes east of UTC) | across all courses: `{days_practised, streak, longest_streak, today, last_14: [{day, answers}], accuracy: {correct, accepted, incorrect, skipped, rate}, speaking_attempts}`; days are the learner's local days, the streak runs to today or yesterday |
| `stats.course` | `disc_id`, `course`, `tz_offset_min` | `{lessons_total, lessons_done, challenges_total, activity, srs}` for one course |
| `credits.get` | `course`, `profile` (the disc's runtime profile) | `{audio: [{source, engine, voice, licence, attribution, takes}], speakers, fonts: [{family, licence_file, scripts}], tts_backend, tts_voice, tts_coverage, tts_reason, g2p}`; licence texts are the files listed in the disc's `licences` |
| `progress.record_speak` | `disc`, `lesson_key`, `act_key`, `ref`, `close` | `true`; logs a speaking attempt (kind `speak`). It is never graded: no lesson result, no card rating |
| `backup.export` | | JSON text, schema `acorn-backup/1` (all learner tables; no discs) |
| `backup.export_csv` | | CSV text of every answer and card rating |
| `backup.import` | `data` (JSON text), `mode` | `{mode, rows}`; `merge` keeps the newest `updated_at`, `replace` makes the device match the file; a bad file changes nothing |
| `backup.reset` | | `true` (forget everything) |

Outside `call` (bytes): `import(bytes, mode)` also accepts a raw database file.

### Titles in the outline

`course_outline` (wasm) returns `units: [{id, number, titles?}]` and each lesson carries `titles?`
(`{ui locale: title}`, from the disc's `acorn-export/1` `titles`). Choose one with `pick_text`
(`locale.pick` rules). An act carries `ref_kind` (`concept` or `sentence`), the key into the
glossary maps.
