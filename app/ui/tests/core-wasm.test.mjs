// The WASM build of the core, exercised from Node (same bytes the app ships).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { initSync, DiscFiles, course_outline, lesson_view, check_answer, check_answer_ladder, exercise_plan, pick_text, engine_open, engine_call, engine_dirty, engine_save, engine_import } from "../pkg/acorn_core.js";

const here = new URL(".", import.meta.url).pathname;
initSync({ module: readFileSync(join(here, "../pkg/acorn_core_bg.wasm")) });
const fixtures = join(here, "../../core/tests/fixtures");

function load(dir, prefix = "") {
  const df = new DiscFiles();
  const walk = (d) => readdirSync(d).forEach((n) => {
    const p = join(d, n);
    if (statSync(p).isDirectory()) walk(p);
    else df.add(prefix + relative(dir, p), readFileSync(p));
  });
  walk(dir);
  return df;
}

test("verifies a disc picked as a folder (common root stripped)", () => {
  const df = load(join(fixtures, "sample-words-1-en-US.acornbundle"), "sample-words-1-en-US.acornbundle/");
  const r = JSON.parse(df.verify());
  assert.equal(r.ok, true, r.errors.join("\n"));
  assert.ok(JSON.parse(df.paths()).includes("manifest.json"));
  df.free();
});

test("outline, lesson, checker and progress round-trip", () => {
  const dir = join(fixtures, "sample-words-1-en-US.acornbundle");
  const df = load(dir);
  const disc = JSON.parse(df.verify()).disc;
  df.free();
  const course = readFileSync(join(dir, "content/course.json"), "utf8");
  const profile = readFileSync(join(dir, "runtime_profile.json"), "utf8");
  const o = JSON.parse(course_outline(course));
  assert.ok(o.lessons.length > 0);
  const lv = JSON.parse(lesson_view(course, o.lessons[0].key));
  const ch = lv.acts.find((a) => a.usage === "challenge" && a.answers.length);
  assert.ok(ch, "sample has a challenge act");
  assert.equal(JSON.parse(check_answer(JSON.stringify(ch.answers), ch.answers[0], profile, "strict")).verdict, "correct");
  assert.equal(JSON.parse(check_answer(JSON.stringify(ch.answers), "zzz", profile, "strict")).verdict, "incorrect");
  const ladder = JSON.parse(check_answer_ladder(JSON.stringify(ch.answers), ` ${ch.answers[0]} `, profile));
  assert.equal(ladder.verdict, "correct");
  const plan = JSON.parse(exercise_plan(course, o.lessons[0].key, 42));
  assert.equal(plan.length, lv.acts.filter((a) => a.usage === "challenge" && a.answers.length).length);
  assert.deepEqual(plan, JSON.parse(exercise_plan(course, o.lessons[0].key, 42)));
  engine_open(undefined);
  const call = (m, a) => JSON.parse(engine_call(m, JSON.stringify(a)));
  call("progress.record_act", { disc, lesson_key: o.lessons[0].key, act_key: ch.key, ref: ch.reference, verdict: "correct", now: 1 });
  call("progress.complete_lesson", { disc, lesson_key: o.lessons[0].key, now: 2 });
  const s = call("progress.summary", { disc, course });
  assert.equal(s[0].completed, true);
  assert.equal(s[0].correct, 1);
  // saved bytes reopen with the same progress; export/import round-trips through the same API
  assert.equal(engine_dirty(), true);
  const bytes = engine_save();
  assert.equal(engine_dirty(), false);
  engine_open(bytes);
  assert.equal(call("progress.summary", { disc, course })[0].completed, true);
  const backup = call("backup.export", { now: 3 });
  call("backup.reset", {});
  assert.equal(call("progress.summary", { disc, course })[0].completed, false);
  engine_import(new TextEncoder().encode(backup), "replace");
  assert.equal(call("progress.summary", { disc, course })[0].correct, 1);
  assert.throws(() => engine_call("nope", "{}"));
});

test("must_display notices are pending until acknowledged", () => {
  const df = load(join(fixtures, "disc-labels-qaa.acornbundle"));
  const disc = JSON.parse(df.verify()).disc;
  df.free();
  engine_open(undefined);
  const call = (m, a) => JSON.parse(engine_call(m, JSON.stringify(a)));
  assert.equal(call("progress.pending_notices", { disc }).length, 1);
  call("progress.acknowledge_notices", { disc, now: 5 });
  assert.equal(call("progress.pending_notices", { disc }).length, 0);
});

test("pick_text follows the reader's locales", () => {
  const m = JSON.stringify({ en: "Hello", "fr-CA": "Bonjour" });
  assert.equal(pick_text(m, JSON.stringify(["fr-FR", "en"])), "Bonjour");
  assert.equal(pick_text(m, JSON.stringify(["de"])), "Hello");
});
