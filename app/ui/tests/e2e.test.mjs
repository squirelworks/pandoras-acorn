// Browser smoke test of the built app (ui/dist with the tray built by tools/build-web.mjs).
// Skips when there is no dist build or no Chrome.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, rmSync } from "node:fs";

import { join } from "node:path";
import { serve } from "./serve.mjs";
import { initSync, lesson_view, course_outline, extras_view, check_answer_ladder } from "../pkg/acorn_core.js";

/** Scratch dirs made by tests; removed when the run ends. */
/**
 * A disc opens on its lesson list, or first on its must-display notice screen. That notice screen is headed by the
 * course name (not "Notices"), so wait for the Lessons heading or the notice's "I have read this" button.
 */
async function waitForDiscOpen(page) {
  const lessons = page.getByRole("heading", { name: "Lessons" });
  const ack = page.getByRole("button", { name: "I have read this" });
  await lessons.or(ack).first().waitFor();
}

const scratch = [];
const tracked = (d) => (scratch.push(d), d);
process.on("exit", () => scratch.forEach((d) => rmSync(d, { recursive: true, force: true })));
const here = new URL(".", import.meta.url).pathname;

/** Patterns of private disc ids from the local, gitignored list (empty when there is none); used to prove they are not shipped. */
const privatePats = (() => {
  const f = join(here, "../../tools/private-discs.local.txt");
  if (!existsSync(f)) return [];
  return readFileSync(f, "utf8").split("\n").map((l) => l.split("#")[0].trim()).filter(Boolean);
})();
const isPrivateName = (s) => privatePats.some((p) => (p.endsWith("*") ? String(s).includes(p.slice(0, -1)) : String(s) === p || String(s).includes(p)));
const dist = process.env.ACORN_DIST ?? join(here, "../dist");
const chrome = process.env.CHROME ?? "/usr/bin/google-chrome";
const ready = existsSync(join(dist, "tray/index.json")) && existsSync(chrome);

/**
 * Answer the challenge on screen: type it, click the written choice, click any picture
 * (picture choices carry no text, so the verdict may be wrong), or skip an exercise form this
 * helper does not know. Returns "choice" when a choice list was on screen, else "other".
 */
async function answerChallenge(page, act) {
  await page.locator(".instruction, input.answer").first().waitFor();
  if (await page.locator("input.answer").count()) {
    await page.locator("input.answer").fill(act.answers[0]);
    await page.getByRole("button", { name: "Check" }).click();
    await page.locator(".feedback .good").waitFor({ timeout: 5000 });
    return "other";
  }
  if (await page.locator(".choices.pictures").count()) {
    await page.locator(".choice").first().click();
    await page.locator(".feedback .good, .feedback .bad").first().waitFor({ timeout: 5000 });
    return "choice";
  }
  if (await page.locator(".choices").count()) {
    await page.locator(".choice", { hasText: act.answers[0] }).first().click();
    await page.locator(".feedback .good").waitFor({ timeout: 5000 });
    return "choice";
  }
  await page.getByRole("button", { name: "Skip" }).click();
  await page.getByRole("button", { name: "Next" }).waitFor({ timeout: 5000 });
  return "other";
}

/**
 * A fresh browser profile in which the first-run install of the bundled course has already happened (and
 * been undone): most tests start from an empty library and install what they need from the install screen.
 * The first-run tests below do NOT call this.
 */
async function seedEmpty(page, base) {
  await page.goto(`${base}style.css`);
  await page.evaluate(
    () =>
      new Promise((ok, bad) => {
        const r = indexedDB.open("acorn", 1);
        r.onupgradeneeded = () => {
          for (const n of ["discs", "files", "kv"]) if (!r.result.objectStoreNames.contains(n)) r.result.createObjectStore(n, n === "discs" ? { keyPath: "id" } : undefined);
        };
        r.onsuccess = () => {
          const t = r.result.transaction("kv", "readwrite");
          t.objectStore("kv").put("1", "first_run_install_done");
          t.oncomplete = () => (r.result.close(), ok());
          t.onerror = () => bad(t.error);
        };
        r.onerror = () => bad(r.error);
      }),
  );
}

test("library → install from tray → notices → lesson → progress", { skip: !ready && "no dist build with a tray, or no Chrome" }, async () => {
  const { chromium } = await import("playwright-core");
  initSync({ module: readFileSync(join(here, "../pkg/acorn_core_bg.wasm")) });
  const tray = JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs;
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome, args: ["--autoplay-policy=no-user-gesture-required"] });
  const errors = [];
  try {
    const page = await browser.newPage({ locale: "en-US" });
    await seedEmpty(page, base);
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(base);
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    // The library lists only installed discs; the tray lives on the install screen.
    assert.equal(await page.locator("ul.tray").count(), 0);

    for (const [i, entry] of tray.entries()) {
      await page.getByRole("button", { name: "Install / Add course" }).click();
      await page.getByRole("heading", { name: "Add a course" }).waitFor();
      // Discs already installed are not offered again.
      assert.equal(await page.locator("ul.tray li").count(), tray.length - i);
      await page.locator("ul.tray li", { hasText: entry.dir }).getByRole("button").click();
      // A good install returns to the library.
      await page.getByRole("heading", { name: "Installed discs" }).waitFor();
      assert.equal(await page.locator(".status .error").count(), 0, await page.locator(".status").innerText());
      assert.equal(await page.locator(".status .ok").count(), 1);
      assert.equal(await page.locator("article.card").count(), i + 1);
    }
    assert.equal(await page.locator("article.card").count(), tray.length);

    // A disc with a must_display notice opens on its notices screen first.
    const withNotice = tray.find((e) => JSON.parse(readFileSync(join(dist, "tray", e.dir, "manifest.json"), "utf8")).notices?.some((n) => n.must_display));
    if (withNotice) {
      const m = JSON.parse(readFileSync(join(dist, "tray", withNotice.dir, "manifest.json"), "utf8"));
      await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
      await page.getByRole("button", { name: "I have read this" }).click();
      await page.getByRole("heading", { name: "Lessons" }).waitFor();
      await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
      await page.getByRole("heading", { name: "Lessons" }).waitFor();
      await page.goto(base);
    }

    // Play the first lesson we can start; one lesson is enough to smoke the player.
    let played = false;
    for (const entry of tray) {
      if (played) break;
      const m = JSON.parse(readFileSync(join(dist, "tray", entry.dir, "manifest.json"), "utf8"));
      const course = readFileSync(join(dist, "tray", entry.dir, "content/course.json"), "utf8");
      const first = JSON.parse(course_outline(course)).lessons[0];
      const acts = JSON.parse(lesson_view(course, first.key)).acts;
      await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
      const start = page.getByRole("button", { name: "Start" }).first();
      await start.waitFor();
      assert.ok(!(await start.isDisabled()), "nothing is locked");
      await start.click();
      const direction = JSON.parse(readFileSync(join(dist, "tray", entry.dir, "runtime_profile.json"), "utf8")).direction ?? "ltr";
      await page.locator(".player-head").waitFor();
      const courseSpan = page.locator(".act-text:not(.other-script), input.answer").first();
      assert.equal(await courseSpan.getAttribute("dir"), direction, `${entry.dir}: course text direction`);
      let answered = false;
      let choiceSeen = false;
      for (const act of acts) {
        await page.locator(".player-head").waitFor();
        if (act.usage === "challenge" && act.answers.length && (await page.locator(".choices, input.answer, .instruction").first().waitFor().then(() => page.locator(".choices, input.answer").first().waitFor({ timeout: 5000 }).catch(() => {})).then(() => page.locator(".choices").count())) > 0) {
          // A choice exercise: pick the right written form, or any picture.
          await answerChallenge(page, act);
          choiceSeen = true;
        } else if (act.usage === "challenge" && act.answers.length) {
          if (!(await page.locator("input.answer").first().waitFor({ timeout: 3000 }).then(() => true, () => false))) {
            // some other exercise form (the plan is random): answer or skip it with the generic helper
            await answerChallenge(page, act);
          } else if (!answered) {
            // Prefer a fold the disc actually accepts (bare marks only when a profile greets them).
            const profileJson = readFileSync(join(dist, "tray", entry.dir, "runtime_profile.json"), "utf8");
            const bare = act.answers[0].normalize("NFD").replace(/\p{M}/gu, "").normalize("NFC");
            const trial = JSON.parse(check_answer_ladder(JSON.stringify(act.answers), bare, profileJson));
            const typed = (trial.verdict === "correct" || trial.verdict === "accepted") && bare !== act.answers[0] ? bare : act.answers[0];
            await page.locator("input.answer").fill(typed);
            await page.getByRole("button", { name: "Check" }).click();
            try {
              await page.locator(".feedback .good").waitFor({ timeout: 5000 });
            } catch (e) {
              throw new Error(`${entry.dir}: typed ${typed} for ${act.answers[0]}: ${await page.locator(".feedback").innerText().catch(() => "(no feedback)")}`);
            }
            if (typed !== act.answers[0]) await page.locator(".feedback .fold-note").waitFor();
            answered = true;
          } else {
            await page.getByRole("button", { name: "Skip" }).click();
          }
        }
        await page.getByRole("button", { name: "Next" }).click();
      }
      await page.getByRole("heading", { name: "Lesson finished" }).waitFor();
      if (acts.some((a) => a.activity_type === "pronunciation" && a.audio)) assert.ok(choiceSeen, `${entry.dir}: listen-and-choose shown`);
      await page.getByRole("button", { name: "Done" }).click();
      await page.locator(".lesson-row", { hasText: "✓" }).first().waitFor();
      played = true;
    }
    assert.ok(played, "no unlocked lesson could be started");

    // Progress survives a reload.
    await page.reload();
    await page.getByRole("heading", { name: "Lessons" }).waitFor();
    assert.ok((await page.locator(".lesson-row", { hasText: "✓" }).count()) >= 1);
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
});

/** Spell `answer` with a translit table's own rules (shortest unguarded key per output). */
function spellWith(table, answer) {
  const inv = new Map();
  for (const r of table.rules) {
    if (r.at_word_end || r.unless_next?.length) continue;
    const out = r.out.normalize("NFC");
    if (!inv.has(out) || inv.get(out).length > r.in.length) inv.set(out, r.in);
  }
  let s = "";
  for (const ch of answer.normalize("NFC")) {
    if (inv.has(ch)) { s += inv.get(ch); continue; }
    for (const part of ch.normalize("NFD")) s += inv.get(part) ?? part;
  }
  return s;
}

test("typing with a disc's transliteration table", { skip: !ready && "no dist build with a tray, or no Chrome" }, async () => {
  const { chromium } = await import("playwright-core");
  initSync({ module: readFileSync(join(here, "../pkg/acorn_core_bg.wasm")) });
  const tray = JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs;
  const withTables = tray.filter((e) => e.files.some((f) => f.startsWith("input/translit/")));
  if (!withTables.length) return;
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome });
  try {
    const page = await browser.newPage({ locale: "en-US" });
    await seedEmpty(page, base);
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    for (const entry of withTables) {
      await page.goto(`${base}#/install`);
      await page.locator("ul.tray li", { hasText: entry.dir }).getByRole("button").click();
      await page.getByRole("heading", { name: "Installed discs" }).waitFor();
      const root = join(dist, "tray", entry.dir);
      const m = JSON.parse(readFileSync(join(root, "manifest.json"), "utf8"));
      const prof = JSON.parse(readFileSync(join(root, "runtime_profile.json"), "utf8"));
      const kbp = prof.keyboard.profiles.find((p) => p.script === prof.speech_script) ?? prof.keyboard.profiles[0];
      const table = JSON.parse(readFileSync(join(root, kbp.translit[0]), "utf8"));
      const course = readFileSync(join(root, "content/course.json"), "utf8");
      const first = JSON.parse(course_outline(course)).lessons[0];
      const acts = JSON.parse(lesson_view(course, first.key)).acts;
      await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
      const start = page.getByRole("button", { name: "Start" }).first();
      await start.waitFor();
      if (await start.isDisabled()) continue;
      await start.click();
      for (const act of acts) {
        await page.locator(".player-head").waitFor();
        if (act.usage === "challenge" && act.answers.length && !(await page.locator("input.answer").count())) {
          await answerChallenge(page, act);        // a choice or other form: not what this test types into
        } else if (act.usage === "challenge" && act.answers.length) {
          await page.locator(".translit .chip").first().click();
          const typed = spellWith(table, act.answers[0]);
          await page.locator("input.answer").pressSequentially(typed);
          await page.getByRole("button", { name: "Check" }).click();
          await page.locator(".feedback .good").waitFor({ timeout: 5000 }).catch(async () => {
            throw new Error(`${entry.dir}: typed ${typed} for ${act.answers[0]}: ${await page.locator(".feedback").innerText()}`);
          });
          break;
        }
        await page.getByRole("button", { name: "Next" }).click();
      }
    }
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
});

test("install screen: zipped .acornbundle and folder pickers, and a visible error", { skip: !ready && "no dist build with a tray, or no Chrome" }, async () => {
  const { chromium } = await import("playwright-core");
  const { execFileSync } = await import("node:child_process");
  const { mkdtempSync, writeFileSync } = await import("node:fs");
  const { tmpdir } = await import("node:os");
  const tray = JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs;
  const entry = tray[0];
  const tmp = tracked(mkdtempSync(join(tmpdir(), "acorn-zip-")));
  const src = join(dist, "tray", entry.dir);
  const zip = join(tmp, "disc.acornbundle");
  // A zip with a top folder, deflated, as people make them.
  execFileSync("python3", ["-c", "import shutil,sys; shutil.make_archive(sys.argv[1], 'zip', sys.argv[2], '.')", zip, src]);
  const zipFile = zip + ".zip";
  const bad = join(tmp, "notes.txt");
  writeFileSync(bad, "not a disc");
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome });
  try {
    for (const [name, files, sel] of [["zip", zipFile, "input[type=file]:not([webkitdirectory])"], ["folder", src, "input[webkitdirectory]"]]) {
      const page = await (await browser.newContext({ locale: "en-US" })).newPage();
      await seedEmpty(page, base);
      await page.goto(`${base}#/install`);
      await page.getByRole("button", { name: "Choose files" }).waitFor();
      await page.locator(sel).setInputFiles(files);
      await page.getByRole("heading", { name: "Installed discs" }).waitFor();
      assert.equal(await page.locator("article.card").count(), 1, name);
      await page.close();
    }
    // Something that is not a disc says so, on the install screen.
    const page = await (await browser.newContext({ locale: "en-US" })).newPage();
    await seedEmpty(page, base);
    await page.goto(`${base}#/install`);
    await page.locator("input[type=file]:not([webkitdirectory])").setInputFiles(bad);
    await page.locator(".status .error").waitFor();
    assert.equal(await page.getByRole("heading", { name: "Add a course" }).count(), 1);
  } finally {
    await browser.close();
    server.close();
  }
});

test("settings: export a backup, wipe, import it back", { skip: !ready && "no dist build with a tray, or no Chrome" }, async () => {
  const { chromium } = await import("playwright-core");
  const { readFileSync: read } = await import("node:fs");
  const tray = JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs;
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome });
  try {
    const page = await (await browser.newContext({ locale: "en-US", acceptDownloads: true })).newPage();
    await seedEmpty(page, base);
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(`${base}#/install`);
    await page.locator("ul.tray li", { hasText: tray[0].dir }).getByRole("button").click();
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    await page.goto(`${base}#/settings`);
    const [dl] = await Promise.all([page.waitForEvent("download"), page.getByRole("button", { name: "Export progress (JSON)" }).click()]);
    assert.match(dl.suggestedFilename(), /^acorn-backup-\d{4}-\d\d-\d\d\.json$/);
    const path = await dl.path();
    const backup = JSON.parse(read(path, "utf8"));
    assert.equal(backup.schema, "acorn-backup/1");
    assert.ok(backup.tables.course.rows.length >= 0);
    const [csv] = await Promise.all([page.waitForEvent("download"), page.getByRole("button", { name: "Export history (CSV)" }).click()]);
    assert.match(csv.suggestedFilename(), /\.csv$/);
    const [db] = await Promise.all([page.waitForEvent("download"), page.getByRole("button", { name: "Download database file" }).click()]);
    assert.ok(read(await db.path()).subarray(0, 15).toString() === "SQLite format 3");
    await page.locator("input[type=file]").setInputFiles(path);
    await page.locator(".status .ok", { hasText: "Imported rows" }).waitFor();
    // a file that is not a backup is refused with a message, nothing is lost
    await page.locator("input[type=file]").setInputFiles({ name: "x.json", mimeType: "application/json", buffer: Buffer.from("{}") });
    await page.locator(".status .bad", { hasText: "Could not import" }).waitFor();
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
});

test("finishing a lesson creates cards; the review session plays and ends", { skip: !ready && "no dist build with a tray, or no Chrome" }, async () => {
  const { chromium } = await import("playwright-core");
  initSync({ module: readFileSync(join(here, "../pkg/acorn_core_bg.wasm")) });
  const tray = JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs;
  const entry = tray[0];
  const m = JSON.parse(readFileSync(join(dist, "tray", entry.dir, "manifest.json"), "utf8"));
  const course = readFileSync(join(dist, "tray", entry.dir, "content/course.json"), "utf8");
  const first = JSON.parse(course_outline(course)).lessons[0];
  const acts = JSON.parse(lesson_view(course, first.key)).acts;
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome, args: ["--autoplay-policy=no-user-gesture-required"] });
  try {
    const page = await (await browser.newContext({ locale: "en-US" })).newPage();
    await seedEmpty(page, base);
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(`${base}#/install`);
    await page.locator("ul.tray li", { hasText: entry.dir }).getByRole("button").click();
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
    // no cards yet: no review box
    await waitForDiscOpen(page);
    if (await page.getByRole("button", { name: "I have read this" }).count()) {
      await page.getByRole("button", { name: "I have read this" }).click();
      await page.getByRole("heading", { name: "Lessons" }).waitFor();
    }
    assert.equal(await page.getByRole("button", { name: "Practise anyway" }).count(), 0);
    const rows = page.locator(".lesson-row");
    if ((await rows.count()) > 1) assert.ok(!(await rows.nth(1).getByRole("button").isDisabled()), "lesson 2 can be started before lesson 1 is finished");
    await page.getByRole("button", { name: "Start" }).first().click();
    for (const act of acts) {
      await page.locator(".player-head").waitFor();
      if (act.usage === "challenge" && act.answers.length) {
        await answerChallenge(page, act);
      }
      await page.getByRole("button", { name: "Next" }).click();
      // the next act renders asynchronously: wait for the previous answer's feedback to go
      if (act.usage === "challenge" && act.answers.length) await page.locator(".feedback > *").first().waitFor({ state: "detached" });
    }
    await page.getByRole("heading", { name: "Lesson finished" }).waitFor();
    assert.ok((await page.getByRole("button", { name: "Next lesson" }).count()) <= 1);
    await page.getByRole("button", { name: "Done" }).click();
    if ((await rows.count()) > 1) assert.ok(await rows.nth(1).getByRole("button").isEnabled(), "lesson 2 opens once lesson 1 is finished");
    // cards exist now, but nothing is due; practising anyway starts a session
    await page.getByText("Nothing is due for review right now.").waitFor();
    await page.getByRole("button", { name: "Practise anyway" }).click();
    await page.locator(".player-head").waitFor();
    let guard = 0;
    while (!(await page.getByRole("heading", { name: "Review finished" }).count()) && guard++ < 40) {
      await page.getByRole("button", { name: "Skip" }).click();
      await page.getByRole("button", { name: "Next" }).click();
    }
    await page.getByRole("heading", { name: "Review finished" }).waitFor();
    await page.getByRole("button", { name: "Done" }).click();
    await page.getByRole("heading", { name: "Lessons" }).waitFor();
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
});

test("update keeps progress; removing a disc can keep or delete it", { skip: !ready && "no dist build with a tray, or no Chrome" }, async () => {
  const { chromium } = await import("playwright-core");
  initSync({ module: readFileSync(join(here, "../pkg/acorn_core_bg.wasm")) });
  const entry = JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs[0];
  const m = JSON.parse(readFileSync(join(dist, "tray", entry.dir, "manifest.json"), "utf8"));
  const course = readFileSync(join(dist, "tray", entry.dir, "content/course.json"), "utf8");
  const acts = JSON.parse(lesson_view(course, JSON.parse(course_outline(course)).lessons[0].key)).acts;
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome, args: ["--autoplay-policy=no-user-gesture-required"] });
  try {
    const page = await (await browser.newContext({ locale: "en-US" })).newPage();
    await seedEmpty(page, base);
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    const install = async () => {
      await page.goto(`${base}#/install`);
      await page.locator("ul.tray li", { hasText: entry.dir }).getByRole("button").click();
      await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    };
    await install();
    await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
    if (await page.getByRole("button", { name: "I have read this" }).count()) {
      await page.getByRole("button", { name: "I have read this" }).click();
      await page.getByRole("heading", { name: "Lessons" }).waitFor();
    }
    await page.getByRole("button", { name: "Start" }).first().click();
    for (const act of acts) {
      await page.locator(".player-head").waitFor();
      if (act.usage === "challenge" && act.answers.length) {
        await page.getByRole("button", { name: "Skip" }).click();
      }
      await page.getByRole("button", { name: "Next" }).click();
      if (act.usage === "challenge" && act.answers.length) await page.locator(".feedback > *").first().waitFor({ state: "detached" });
    }
    await page.getByRole("heading", { name: "Lesson finished" }).waitFor();
    // installing the same disc again from a folder keeps the progress and says so
    const reinstall = async () => {
      await page.goto(`${base}#/install`);
      await page.locator("input[webkitdirectory]").setInputFiles(join(dist, "tray", entry.dir));
      await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    };
    await reinstall();
    await page.getByText(/Your progress was kept: 1 lessons/).waitFor();
    // remove, keep progress: the settings screen lists it
    await page.getByRole("button", { name: "Remove" }).first().click();
    await page.locator("#remove-keep").click();
    await page.locator("article.card").waitFor({ state: "detached" });
    await page.goto(`${base}#/settings`);
    await page.getByText(new RegExp(`${m.id} · 1 lessons done`)).waitFor();
    // installing it again finds the progress
    await install();
    await page.getByText(/Your progress was kept: 1 lessons/).waitFor();
    // remove and delete
    await page.getByRole("button", { name: "Remove" }).first().click();
    await page.locator("#remove-forget").click();
    await page.locator("article.card").waitFor({ state: "detached" });
    await page.goto(`${base}#/settings`);
    await page.getByText("No progress is stored for courses that are not installed.").waitFor();
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
});

test("an Arabic system locale flips the layout to right to left; English stays left to right", { skip: !ready && "no dist build with a tray, or no Chrome" }, async () => {
  const { chromium } = await import("playwright-core");
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome });
  try {
    for (const [locale, dir, lang, heading, arrow] of [["ar-EG", "rtl", "ar", "الأقراص المثبّتة", "→"], ["en-US", "ltr", "en", "Installed discs", "←"], ["de-DE", "ltr", "en", "Installed discs", "←"]]) {
      const page = await (await browser.newContext({ locale })).newPage();
      await seedEmpty(page, base);
      const errors = [];
      page.on("pageerror", (e) => errors.push(String(e)));
      await page.goto(base);
      await page.getByRole("heading", { name: heading }).waitFor();
      assert.equal(await page.locator("html").getAttribute("dir"), dir, locale);
      assert.equal(await page.locator("html").getAttribute("lang"), lang, locale);
      await page.goto(`${base}#/settings`);
      await page.locator("button.link").first().waitFor();
      assert.ok((await page.locator("button.link").first().innerText()).startsWith(arrow), `${locale} back arrow`);
      // the layout really mirrors: the primary column starts at the right edge in rtl
      const box = await page.locator("h2").first().boundingBox();
      const vw = page.viewportSize().width;
      if (dir === "rtl") assert.ok(box.x + box.width > vw / 2 + 50, "heading sits on the right");
      else assert.ok(box.x < vw / 2 - 50, "heading sits on the left");
      assert.deepEqual(errors, []);
    }
  } finally {
    await browser.close();
    server.close();
  }
});

test("settings persist and drive the interface; stats and credits screens read the core", { skip: !ready && "no dist build with a tray, or no Chrome" }, async () => {
  const { chromium } = await import("playwright-core");
  const entry = JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs[0];
  const m = JSON.parse(readFileSync(join(dist, "tray", entry.dir, "manifest.json"), "utf8"));
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome });
  try {
    const page = await (await browser.newContext({ locale: "en-US" })).newPage();
    await seedEmpty(page, base);
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(`${base}#/install`);
    await page.locator("ul.tray li", { hasText: entry.dir }).getByRole("button").click();
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    // stats before any practice
    await page.goto(`${base}#/stats`);
    await page.getByText("Nothing practised yet.").waitFor();
    // credits come from the disc: voices, fonts, licence texts
    await page.goto(`${base}#/credits/${encodeURIComponent(m.id)}`);
    await page.getByRole("heading", { name: /Credits and licences/ }).waitFor();
    await page.getByText("Synthetic voice").waitFor();
    await page.getByText(/kokoro/).first().waitFor();
    // course stats
    await page.goto(`${base}#/stats/${encodeURIComponent(m.id)}`);
    await page.getByText("Lessons finished").waitFor();
    // settings
    await page.goto(`${base}#/settings`);
    await page.locator("#set-audio_speed").fill("0.8");
    await page.locator("#set-audio_speed").dispatchEvent("change");
    await page.locator("#set-typing_aids").selectOption("off");
    await page.locator("#set-speaking").check();
    await page.locator("#set-ui_language").selectOption("ar");
    await page.getByRole("heading", { name: "لغة الواجهة" }).or(page.getByText("لغة الواجهة")).first().waitFor();
    assert.equal(await page.locator("html").getAttribute("dir"), "rtl");
    // everything persists across a reload
    await page.reload();
    await page.getByText("لغة الواجهة").waitFor();
    assert.equal(await page.locator("html").getAttribute("dir"), "rtl");
    assert.equal(await page.locator("#set-audio_speed").inputValue(), "0.8");
    assert.equal(await page.locator("#set-typing_aids").inputValue(), "off");
    assert.equal(await page.locator("#set-speaking").isChecked(), true);
    // back to the device language; reset restores the default
    await page.locator("#set-ui_language").selectOption("auto");
    await page.getByText("Interface language").waitFor();
    assert.equal(await page.locator("html").getAttribute("dir"), "ltr");
    await page.locator(".setting", { hasText: "Audio speed" }).getByRole("button", { name: "Reset" }).click();
    await page.waitForFunction(() => document.querySelector("#set-audio_speed")?.value === "1");
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
});

test("speaking exercise: fake microphone saying the model word is judged close, never graded", { skip: (!ready && "no dist build with a tray, or no Chrome") || (!existsSync("/usr/bin/ffmpeg") && "no ffmpeg") }, async () => {
  const { chromium } = await import("playwright-core");
  const { execFileSync } = await import("node:child_process");
  const { mkdtempSync } = await import("node:fs");
  const { tmpdir } = await import("node:os");
  const wasm = await import("../pkg/acorn_core.js");
  wasm.initSync({ module: readFileSync(join(here, "../pkg/acorn_core_bg.wasm")) });
  wasm.engine_open();
  const entry = JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs[0];
  const m = JSON.parse(readFileSync(join(dist, "tray", entry.dir, "manifest.json"), "utf8"));
  const course = readFileSync(join(dist, "tray", entry.dir, "content/course.json"), "utf8");
  const lessonKey = JSON.parse(wasm.course_outline(course)).lessons[0].key;
  const acts = JSON.parse(wasm.lesson_view(course, lessonKey)).acts;
  // a seed that gives the lesson at least one speaking exercise
  let seed = -1;
  let plan = [];
  for (let s = 1; s < 500 && seed < 0; s++) {
    const p = JSON.parse(wasm.engine_call("exercise.plan", JSON.stringify({ course, lesson_key: lessonKey, seed: s, variety: true, speaking: true })));
    if (p.some((e) => e.kind === "speak")) {
      seed = s;
      plan = p;
    }
  }
  assert.ok(seed > 0, "found a seed with a speak exercise");
  const speakAct = acts.find((a) => plan.find((e) => e.act_key === a.key)?.kind === "speak");
  const dir = tracked(mkdtempSync(join(tmpdir(), "acorn-mic-")));
  const wav = join(dir, "say.wav");
  execFileSync("ffmpeg", ["-loglevel", "error", "-y", "-i", join(dist, "tray", entry.dir, speakAct.audio), "-ac", "1", "-ar", "48000", "-af", "apad=pad_dur=8", wav]);
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({
    executablePath: chrome,
    args: ["--autoplay-policy=no-user-gesture-required", "--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream", `--use-file-for-fake-audio-capture=${wav}`],
  });
  try {
    const ctx = await browser.newContext({ locale: "en-US" });
    await ctx.grantPermissions(["microphone"], { origin: `http://127.0.0.1:${server.address().port}` });
    await ctx.addInitScript((sd) => {
      const orig = crypto.getRandomValues.bind(crypto);
      crypto.getRandomValues = (a) => (a instanceof Uint32Array && a.length === 1 ? ((a[0] = sd), a) : orig(a));
    }, seed);
    const page = await ctx.newPage();
    await seedEmpty(page, base);
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(`${base}#/install`);
    await page.locator("ul.tray li", { hasText: entry.dir }).getByRole("button").click();
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    await page.goto(`${base}#/settings`);
    await page.locator("#set-speaking").check();
    await page.waitForFunction(() => document.querySelector("#set-speaking")?.checked);
    await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
    if (await page.getByRole("button", { name: "I have read this" }).count()) {
      await page.getByRole("button", { name: "I have read this" }).click();
      await page.getByRole("heading", { name: "Lessons" }).waitFor();
    }
    await page.getByRole("button", { name: "Start" }).first().click();
    let label = "";
    for (const act of acts) {
      await page.locator(".player-head").waitFor();
      const kind = plan.find((e) => e.act_key === act.key)?.kind;
      if (act.usage === "challenge" && act.answers.length && kind === "speak") {
        await page.locator("#record").click();
        await page.waitForTimeout(2200);
        await page.locator("#record").click();
        const fb = page.locator(".feedback [data-label]");
        await fb.waitFor({ timeout: 15000 });
        if (act.key === speakAct.key) label = await fb.getAttribute("data-label");
      } else if (act.usage === "challenge" && act.answers.length) {
        await answerChallenge(page, act);
      }
      await page.getByRole("button", { name: "Next" }).click();
      if (act.usage === "challenge" && act.answers.length && kind !== "speak") await page.locator(".feedback > *").first().waitFor({ state: "detached" });
      if (kind === "speak") await page.waitForFunction(() => !document.querySelector(".feedback [data-label]"));
    }
    await page.getByRole("heading", { name: "Lesson finished" }).waitFor();
    assert.ok(["close", "uncertain"].includes(label), `the model word spoken back was judged ${label}`);
    // the attempt is counted as speaking practice, not as a graded answer
    await page.goto(`${base}#/stats`);
    await page.getByText("Speaking attempts").waitFor();
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
});

test("titles, glosses, grammar notes and readings from a disc's extras", { skip: !ready && "no dist build with a tray, or no Chrome" }, async () => {
  const { chromium } = await import("playwright-core");
  initSync({ module: readFileSync(join(here, "../pkg/acorn_core_bg.wasm")) });
  const tray = JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs;
  const withExtras = tray.find((e) => {
    const x = JSON.parse(readFileSync(join(dist, "tray", e.dir, "extras/app-extras.json"), "utf8"));
    return x.grammar_notes?.length && x.readings?.length && Object.keys(x.glossary?.concepts ?? {}).length;
  });
  if (!withExtras) return; // no disc in this tray carries extras
  const dir = join(dist, "tray", withExtras.dir);
  const manifest = JSON.parse(readFileSync(join(dir, "manifest.json"), "utf8"));
  const courseText = readFileSync(join(dir, "content/course.json"), "utf8");
  const extrasText = readFileSync(join(dir, "extras/app-extras.json"), "utf8");
  const outline = JSON.parse(course_outline(courseText));
  const view = JSON.parse(extras_view(courseText, extrasText, JSON.stringify(["en-US"])));
  const note = view.notes[0];
  const unit = outline.units.find((u) => u.id === note.unit_id);
  const unitTitle = unit.titles?.["en-US"];
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome, args: ["--autoplay-policy=no-user-gesture-required"] });
  const errors = [];
  try {
    const page = await browser.newPage({ locale: "en-US" });
    await seedEmpty(page, base);
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(base);
    await page.getByRole("button", { name: "Install / Add course" }).click();
    await page.locator("ul.tray li", { hasText: withExtras.dir }).getByRole("button").click();
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    await page.goto(`${base}#/disc/${encodeURIComponent(manifest.id)}`);
    const ack = page.getByRole("button", { name: "I have read this" });
    if (await ack.count()) await ack.click();
    await page.getByRole("heading", { name: "Lessons" }).waitFor();
    // Unit and lesson titles replace the bare numbers.
    if (unitTitle) assert.ok((await page.locator("h3", { hasText: unitTitle }).count()) >= 1, `unit title ${unitTitle}`);
    const lessonTitle = outline.lessons[0].titles?.["en-US"];
    if (lessonTitle) assert.ok((await page.locator(".lesson-row", { hasText: lessonTitle }).count()) >= 1, `lesson title ${lessonTitle}`);
    // The unit's notes and readings screen.
    await page.locator(`[data-unit-extras="${note.unit_id}"]`).click();
    await page.locator(".note").first().waitFor();
    assert.equal(await page.locator(".note h3").first().innerText(), note.title);
    assert.ok((await page.locator(".note").first().innerText()).includes(note.body.slice(0, 30)));
    const reading = view.readings.find((r) => r.unit_id === note.unit_id);
    if (reading) {
      assert.equal(await page.locator(`.reading[data-reading="${reading.id}"] .reading-line`).count(), reading.items.length);
      const g = view.glossary.sentences[reading.items[0].reference];
      if (g) assert.ok((await page.locator(".reading-line .gloss").first().innerText()).includes(g));
    }
    // The first lesson shows a word's gloss when it is presented.
    await page.goto(`${base}#/disc/${encodeURIComponent(manifest.id)}`);
    await page.getByRole("button", { name: "Start" }).first().click();
    await page.locator(".player-head").waitFor();
    const first = JSON.parse(lesson_view(courseText, outline.lessons[0].key)).acts[0];
    const gloss = view.glossary.concepts[first.reference];
    if (gloss && first.usage === "given") assert.equal(await page.locator(".gloss[data-gloss]").first().innerText(), gloss);
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
});

test("levels: level 2 installs and opens without level 1; the library lists levels in order", { skip: !ready && "no dist build with a tray, or no Chrome" }, async () => {
  const { chromium } = await import("playwright-core");
  const { cpSync, mkdtempSync, writeFileSync } = await import("node:fs");
  const { createHash } = await import("node:crypto");
  const { tmpdir } = await import("node:os");
  const tray = JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs;
  const entry = tray[0];
  const src = join(dist, "tray", entry.dir);
  const l1 = JSON.parse(readFileSync(join(src, "manifest.json"), "utf8"));
  const level1 = JSON.parse(readFileSync(join(src, "content/course.json"), "utf8")).course.level ?? 1;
  // A level-(n+1) disc of the same language and variant: its own id, family and level.
  const tmp = tracked(mkdtempSync(join(tmpdir(), "acorn-l2-")));
  const dst = join(tmp, "next-level.acornbundle");
  cpSync(src, dst, { recursive: true });
  const course = JSON.parse(readFileSync(join(dst, "content/course.json"), "utf8"));
  course.course.level = level1 + 1;
  course.course.id = `${course.course.id}-next`;
  course.course.level_id = `${course.course.level_id ?? "lvl"}-next`;
  const courseText = JSON.stringify(course, null, 2) + "\n";
  writeFileSync(join(dst, "content/course.json"), courseText);
  const m = JSON.parse(readFileSync(join(dst, "manifest.json"), "utf8"));
  m.id = course.course.id;
  m.family = course.course.level_id;
  m.hashes["content/course.json"] = createHash("sha256").update(courseText).digest("hex");
  writeFileSync(join(dst, "manifest.json"), JSON.stringify(m, null, 2) + "\n");

  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome });
  try {
    const page = await (await browser.newContext({ locale: "en-US" })).newPage();
    await seedEmpty(page, base);
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(`${base}#/install`);
    await page.locator("input[webkitdirectory]").setInputFiles(dst);
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    assert.equal(await page.locator("article.card").count(), 1);
    assert.ok((await page.locator(".level-group .hint").innerText()).includes(String(level1)), "the missing lower level is mentioned");
    await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
    const ack = page.getByRole("button", { name: "I have read this" });
    await waitForDiscOpen(page);
    if (await ack.count()) await ack.click();
    await page.getByRole("heading", { name: "Lessons" }).waitFor();
    assert.equal(await page.locator("[data-earlier-level]").count(), 0, "no hint without the lower level");
    assert.ok(!(await page.getByRole("button", { name: "Start" }).first().isDisabled()));
    // Install the lower level: it sorts first in the same group.
    await page.goto(`${base}#/install`);
    await page.locator("ul.tray li", { hasText: entry.dir }).getByRole("button").click();
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    assert.equal(await page.locator(".level-group").count(), 1);
    const metas = await page.locator(".level-group article.card .meta").allInnerTexts();
    assert.ok(metas[0].includes(`Level ${level1}`) && metas[1].includes(`Level ${level1 + 1}`), metas.join(" | "));
    assert.equal(await page.locator(".level-group .hint").count(), 0);
    assert.ok(l1.id !== m.id);
    // The lower level is installed and unfinished: level 2 shows a gentle hint, never a lock, and its lessons start.
    await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
    await page.getByRole("heading", { name: "Lessons" }).waitFor();
    assert.equal(await page.locator("[data-earlier-level]").count(), 1);
    assert.match(await page.locator("[data-earlier-level]").innerText(), /Recommended: finish the earlier level first/);
    assert.equal(await page.locator(".lesson-row button[disabled]").count(), 0);
    await page.getByRole("button", { name: "Start" }).first().click();
    await page.locator(".player-head").waitFor();
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
});

// ---- one bundled course, everything else from zipped files --------------------------------------------------

const zipsDir = process.env.ACORN_DISC_ZIPS ?? join(here, "../../out-discs");
const haveZips = existsSync(join(zipsDir, "index.json"));

test("first run installs the one bundled course the normal way; it is removable and stays removed", { skip: !ready && "no dist build with a tray, or no Chrome" }, async () => {
  const { chromium } = await import("playwright-core");
  const tray = JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs;
  assert.equal(tray.length, 1, "a build bundles exactly one course (no multi-disc tray)");
  const { readdirSync } = await import("node:fs");
  assert.deepEqual(readdirSync(join(dist, "tray")).filter((n) => n.endsWith(".acornbundle")), [tray[0].dir]);
  assert.ok(!isPrivateName(JSON.stringify(tray)), "a private course is never bundled");
  const m = JSON.parse(readFileSync(join(dist, "tray", tray[0].dir, "manifest.json"), "utf8"));
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome });
  try {
    const page = await (await browser.newContext({ locale: "en-US" })).newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(base);
    // No click: the course is already installed, through installFromTray like any other disc.
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    await page.locator("article.card").waitFor();
    assert.equal(await page.locator("article.card").count(), 1);
    assert.equal(await page.locator(".status .error").count(), 0);
    await page.goto(`${base}#/install`);
    await page.getByRole("heading", { name: "Add a course" }).waitFor();
    assert.equal(await page.locator("ul.tray li").count(), 0, "an installed course is not offered again");
    // It uninstalls like any other (keep nothing)...
    await page.goto(base);
    await page.getByRole("button", { name: "Remove" }).first().click();
    await page.locator("#remove-forget").click();
    await page.locator("article.card").waitFor({ state: "detached" });
    // ...and does not come back on the next start...
    await page.reload();
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    assert.equal(await page.locator("article.card").count(), 0);
    // ...but can be installed again from the install screen, as any disc can.
    await page.goto(`${base}#/install`);
    await page.locator("ul.tray li", { hasText: tray[0].dir }).getByRole("button").click();
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    assert.equal(await page.locator("article.card").count(), 1);
    await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
    await waitForDiscOpen(page);
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
});

test("other courses install from their zipped .acornbundle files (out-discs)", { skip: (!ready && "no dist build with a tray, or no Chrome") || (!haveZips && "no out-discs/ (run tools/zip-discs.py)") }, async () => {
  const { chromium } = await import("playwright-core");
  const { createHash } = await import("node:crypto");
  const { readdirSync } = await import("node:fs");
  const index = JSON.parse(readFileSync(join(zipsDir, "index.json"), "utf8")).discs;
  const sums = new Map(readFileSync(join(zipsDir, "SHA256SUMS"), "utf8").trim().split("\n").map((l) => l.split(/\s+/).reverse()));
  assert.equal(sums.size, index.length);
  for (const e of index) {
    const sha = createHash("sha256").update(readFileSync(join(zipsDir, e.file))).digest("hex");
    assert.equal(sha, e.sha256, `${e.file}: index sha256`);
    assert.equal(sums.get(e.file), sha, `${e.file}: SHA256SUMS`);
    assert.ok(!isPrivateName(e.id) && !isPrivateName(e.file), "a private course has no shipped zip");
  }
  assert.deepEqual(readdirSync(zipsDir).filter((n) => isPrivateName(n)), []);
  const bundled = JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs[0].id;
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome });
  try {
    const page = await (await browser.newContext({ locale: "en-US" })).newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(base);
    await page.locator("article.card").waitFor(); // the bundled course, installed on first run
    let cards = 1;
    for (const e of index.filter((d) => d.id !== bundled)) {
      await page.goto(`${base}#/install`);
      await page.getByRole("button", { name: "Choose files" }).waitFor();
      await page.locator("input[type=file]:not([webkitdirectory])").setInputFiles(join(zipsDir, e.file));
      await page.getByRole("heading", { name: "Installed discs" }).waitFor();
      assert.equal(await page.locator(".status .error").count(), 0, `${e.file}: ${await page.locator(".status").innerText()}`);
      assert.equal(await page.locator("article.card").count(), ++cards, `${e.file}: installed`);
      // it opens to the lesson list (or notices, then lessons)
      await page.goto(`${base}#/disc/${encodeURIComponent(e.id)}`);
      await waitForDiscOpen(page);
      if (await page.getByRole("button", { name: "I have read this" }).count()) {
        await page.getByRole("button", { name: "I have read this" }).click();
        await page.getByRole("heading", { name: "Lessons" }).waitFor();
      } else {
        await page.getByRole("heading", { name: "Lessons" }).waitFor();
      }
      assert.ok((await page.getByRole("button", { name: /Start|Again/ }).count()) >= 1, `${e.file}: lesson list`);
    }
    // One extra course is enough to smoke the player from a zip (starting every level can hit a locked Start).
    const playable = index.find((d) => d.id !== bundled);
    if (playable) {
      await page.goto(`${base}#/disc/${encodeURIComponent(playable.id)}`);
      if (await page.getByRole("button", { name: "I have read this" }).count()) {
        await page.getByRole("button", { name: "I have read this" }).click();
        await page.getByRole("heading", { name: "Lessons" }).waitFor();
      }
      const start = page.getByRole("button", { name: "Start" }).first();
      await start.waitFor();
      if (!(await start.isDisabled())) {
        await start.click();
        await page.locator(".player-head").waitFor();
      }
    }
    // The bundled course's own zip installs over the installed one as an update/reinstall, keeping progress.
    const own = index.find((d) => d.id === bundled);
    if (own) {
      await page.goto(`${base}#/install`);
      await page.locator("input[type=file]:not([webkitdirectory])").setInputFiles(join(zipsDir, own.file));
      await page.getByRole("heading", { name: "Installed discs" }).waitFor();
      assert.equal(await page.locator(".status .error").count(), 0);
      assert.equal(await page.locator("article.card").count(), cards);
    }
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
});

const v060Zip = process.env.ACORN_V060_ZIP ?? join(zipsDir, "first-words-1-la-x-classic.acornbundle.zip");

test("updating a 0.5.0 (content 1.0.0) course to 1.1.0 keeps progress through id_aliases", { skip: (!ready && "no dist build with a tray, or no Chrome") || (!haveZips && "no out-discs/ (run tools/zip-discs.py)") }, async () => {
  const { chromium } = await import("playwright-core");
  const { cpSync, mkdtempSync, writeFileSync } = await import("node:fs");
  const { createHash } = await import("node:crypto");
  const { tmpdir } = await import("node:os");
  initSync({ module: readFileSync(join(here, "../pkg/acorn_core_bg.wasm")) });

  const src = join(dist, "tray", JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs[0].dir);
  const tmp = tracked(mkdtempSync(join(tmpdir(), "acorn-v050-")));
  const dest = join(tmp, "first-words-1-la-x-classic.acornbundle");
  cpSync(src, dest, { recursive: true });
  const course = JSON.parse(readFileSync(join(dest, "content/course.json"), "utf8"));
  const unscope = (parent, id) => (id.startsWith(parent + ".") ? id.slice(parent.length + 1) : id);
  for (const u of course.units) {
    for (const l of u.lessons) {
      for (const a of l.activities) {
        const aid = unscope(l.id, a.id);
        for (const s of a.steps) {
          const sid = unscope(a.id, s.id);
          for (const x of s.acts) x.id = unscope(s.id, x.id);
          s.id = sid;
        }
        a.id = aid;
      }
    }
  }
  const courseText = JSON.stringify(course, null, 2) + "\n";
  writeFileSync(join(dest, "content/course.json"), courseText);
  const m = JSON.parse(readFileSync(join(dest, "manifest.json"), "utf8"));
  m.content_version = "1.0.0";
  delete m.id_aliases;
  m.hashes["content/course.json"] = createHash("sha256").update(courseText).digest("hex");
  writeFileSync(join(dest, "manifest.json"), JSON.stringify(m, null, 2) + "\n");
  assert.equal(m.id, "first-words-1-la-x-classic");

  const acts = JSON.parse(lesson_view(courseText, JSON.parse(course_outline(courseText)).lessons[0].key)).acts;
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome, args: ["--autoplay-policy=no-user-gesture-required"] });
  try {
    const page = await (await browser.newContext({ locale: "en-US" })).newPage();
    await seedEmpty(page, base);
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(`${base}#/install`);
    await page.locator("input[webkitdirectory]").setInputFiles(dest);
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    assert.equal(await page.locator(".status .error").count(), 0, await page.locator(".status").innerText());
    await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
    if (await page.getByRole("button", { name: "I have read this" }).count()) {
      await page.getByRole("button", { name: "I have read this" }).click();
      await page.getByRole("heading", { name: "Lessons" }).waitFor();
    }
    await page.getByRole("button", { name: "Start" }).first().click();
    for (const act of acts) {
      await page.locator(".player-head").waitFor();
      if (act.usage === "challenge" && act.answers.length) {
        await page.getByRole("button", { name: "Skip" }).click();
      }
      await page.getByRole("button", { name: "Next" }).click();
      if (act.usage === "challenge" && act.answers.length) await page.locator(".feedback > *").first().waitFor({ state: "detached" });
    }
    await page.getByRole("heading", { name: "Lesson finished" }).waitFor();
    await page.getByRole("button", { name: "Done" }).click();
    await page.locator(".lesson-row", { hasText: "✓" }).first().waitFor();
    // install the 1.1.0 zip over it — stored keys should migrate via id_aliases
    await page.goto(`${base}#/install`);
    await page.locator("input[type=file]:not([webkitdirectory])").setInputFiles(v060Zip);
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    assert.equal(await page.locator(".status .error").count(), 0, await page.locator(".status").innerText());
    await page.getByText(/Your progress was kept: 1 lessons/).waitFor();
    await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
    if (await page.getByRole("button", { name: "I have read this" }).count()) {
      await page.getByRole("button", { name: "I have read this" }).click();
      await page.getByRole("heading", { name: "Lessons" }).waitFor();
    }
    await page.locator(".lesson-row", { hasText: "✓" }).first().waitFor();
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
});

// ---- bulk install: several discs in one go (0.6.1) ----------------------------------------------------------

const bulkZip = process.env.ACORN_BULK_ZIP ?? "/workspace/ext-build/release-0.6.1/acorn-0.6.0-course-discs.zip";
const bulkSkip = (!ready && "no dist build with a tray, or no Chrome") || (!existsSync(bulkZip) && "no bulk zip");

/** The summary block of a bulk install: statuses by disc label/id. */
async function bulkSummary(page) {
  await page.locator("[data-bulk]").waitFor({ timeout: 180000 });
  const rows = await page.locator("[data-bulk] li").evaluateAll((els) => els.map((e) => ({ status: e.dataset.status, text: e.innerText })));
  return rows;
}
const countOf = (rows, status) => rows.filter((r) => r.status === status).length;

async function withBulkPage(fn) {
  const { chromium } = await import("playwright-core");
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome });
  try {
    const page = await (await browser.newContext({ locale: "en-US" })).newPage();
    await seedEmpty(page, base);
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(`${base}#/install`);
    await fn(page, base);
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
}
const fileInput = (page) => page.locator("input[type=file]:not([webkitdirectory])");

test("bulk install: the real out-discs bundle zip installs every disc, then skips them all the second time", { skip: bulkSkip }, async () => {
  await withBulkPage(async (page, base) => {
    await fileInput(page).setInputFiles(bulkZip);
    let rows = await bulkSummary(page);
    assert.equal(rows.length, 12, JSON.stringify(rows));
    assert.equal(countOf(rows, "installed"), 12, JSON.stringify(rows));
    assert.ok(!(await page.locator("[data-bulk]").innerText()).includes("manifest.json"));
    assert.match(await page.locator("[data-bulk] .hint").innerText(), /SHA256SUMS/); // left alone, not an error
    await page.locator("#bulk-library").click();
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    assert.equal(await page.locator("article.card").count(), 12);
    // the same zip again: everything is already installed at that version
    await page.goto(`${base}#/install`);
    await fileInput(page).setInputFiles(bulkZip);
    rows = await bulkSummary(page);
    assert.equal(countOf(rows, "skipped"), 12, JSON.stringify(rows));
    assert.equal(countOf(rows, "failed"), 0);
  });
});

test("bulk install: an extracted folder of disc zips, several zips picked at once, and one wrapped zip of folders", { skip: bulkSkip }, async () => {
  const { execFileSync } = await import("node:child_process");
  const { mkdtempSync, readdirSync, mkdirSync } = await import("node:fs");
  const { tmpdir } = await import("node:os");
  const tmp = tracked(mkdtempSync(join(tmpdir(), "acorn-bulk-")));
  const extracted = join(tmp, "acorn-0.6.0-course-discs");
  execFileSync("python3", ["-c", "import zipfile,sys; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])", bulkZip, extracted]);
  const zips = readdirSync(extracted).filter((n) => n.endsWith(".zip")).sort();
  assert.equal(zips.length, 12);
  // a zip with one wrapping folder holding disc folders (the discs unpacked)
  const wrap = join(tmp, "wrapped", "my-discs");
  mkdirSync(wrap, { recursive: true });
  for (const z of zips.slice(0, 3)) execFileSync("python3", ["-c", "import zipfile,sys; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])", join(extracted, z), join(wrap, z.replace(/\.zip$/, ""))]);
  const wrapped = join(tmp, "wrapped.zip");
  execFileSync("python3", ["-c", "import shutil,sys; shutil.make_archive(sys.argv[1][:-4],'zip',sys.argv[2])", wrapped, join(tmp, "wrapped")]);

  // (a) "Install from a folder" with the extracted bundle
  await withBulkPage(async (page) => {
    await page.locator("input[webkitdirectory]").setInputFiles(extracted);
    const rows = await bulkSummary(page);
    assert.equal(countOf(rows, "installed"), 12, JSON.stringify(rows));
  });
  // (b) several zips picked at once
  await withBulkPage(async (page) => {
    await fileInput(page).setInputFiles(zips.slice(0, 4).map((z) => join(extracted, z)));
    const rows = await bulkSummary(page);
    assert.equal(countOf(rows, "installed"), 4, JSON.stringify(rows));
  });
  // (c) one wrapping folder of disc folders, zipped
  await withBulkPage(async (page) => {
    await fileInput(page).setInputFiles(wrapped);
    const rows = await bulkSummary(page);
    assert.equal(countOf(rows, "installed"), 3, JSON.stringify(rows));
  });
  // (d) a parent folder holding disc folders and disc zips
  await withBulkPage(async (page) => {
    await page.locator("input[webkitdirectory]").setInputFiles(join(tmp, "wrapped"));
    const rows = await bulkSummary(page);
    assert.equal(countOf(rows, "installed"), 3, JSON.stringify(rows));
  });
});

test("bulk install: each disc is verified on its own, and failures say why", { skip: bulkSkip }, async () => {
  const { execFileSync } = await import("node:child_process");
  const { mkdtempSync, writeFileSync } = await import("node:fs");
  const { tmpdir } = await import("node:os");
  const tmp = tracked(mkdtempSync(join(tmpdir(), "acorn-bulk-bad-")));
  // a good disc zip, a tampered one (course.json changed after hashing), a damaged zip, and a note
  execFileSync("python3", ["-c", `
import zipfile, sys, os
src, out = sys.argv[1], sys.argv[2]
outer = zipfile.ZipFile(src)
good = [n for n in outer.namelist() if n.endswith('.zip')]
os.makedirs(out, exist_ok=True)
open(os.path.join(out, 'good.acornbundle.zip'), 'wb').write(outer.read(good[0]))
import io
inner = zipfile.ZipFile(io.BytesIO(outer.read(good[1])))  # a different disc than the good one
with zipfile.ZipFile(os.path.join(out, 'tampered.acornbundle.zip'), 'w') as z:
    for n in inner.namelist():
        data = inner.read(n)
        if n == 'content/course.json':
            data = data + b' '
        z.writestr(n, data)
open(os.path.join(out, 'damaged.acornbundle.zip'), 'wb').write(b'PK this is not really a zip')
open(os.path.join(out, 'notes.txt'), 'w').write('hello')
`, bulkZip, tmp]);
  await withBulkPage(async (page) => {
    await page.locator("input[webkitdirectory]").setInputFiles(tmp);
    const rows = await bulkSummary(page);
    assert.equal(rows.length, 3, JSON.stringify(rows));
    assert.equal(countOf(rows, "installed"), 1, JSON.stringify(rows));
    assert.equal(countOf(rows, "failed"), 2, JSON.stringify(rows));
    const text = await page.locator("[data-bulk]").innerText();
    assert.match(text, /could not be opened as a zip/);
    assert.match(text, /hash|content\/course\.json/i); // the tampered disc: its own verification message
    assert.match(text, /notes\.txt/); // left alone
    // the good one is in the library
    await page.locator("#bulk-library").click();
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    assert.equal(await page.locator("article.card").count(), 1);
  });
  // nothing usable at all says so plainly
  await withBulkPage(async (page) => {
    await fileInput(page).setInputFiles(join(tmp, "notes.txt"));
    await page.locator(".status .error").waitFor();
    assert.match(await page.locator(".status").innerText(), /No course discs were found/);
  });
});

// ---- course download catalog (0.6.2): the "Download courses" list, against a local fixture ---------------------

const catalogDir = [process.env.ACORN_CATALOG_DIR, "/workspace/pandoras-acorn-data/v0", join(here, "../../out-discs")].find((d) => d && existsSync(join(d, "index.json")));
const catalogSkip = (!ready && "no dist build with a tray, or no Chrome") || (!catalogDir && "no catalog fixture");

/** A tiny static server with CORS for the catalog files; `broken` names files served with one flipped byte, `status` forces a status. */
async function catalogServer({ broken = [], status = 0 } = {}) {
  const { createServer } = await import("node:http");
  const hits = [];
  const srv = createServer((req, res) => {
    const name = decodeURIComponent(new URL(req.url, "http://x").pathname.replace(/^\/v0\//, ""));
    hits.push(name);
    res.setHeader("access-control-allow-origin", "*");
    const file = join(catalogDir, name);
    if (status || name.includes("..") || !existsSync(file)) {
      res.statusCode = status || 404;
      return res.end("no");
    }
    let data = readFileSync(file);
    if (broken.includes(name)) {
      data = Buffer.from(data);
      data[data.length >> 1] ^= 0xff;
    }
    res.end(data);
  });
  await new Promise((ok) => srv.listen(0, "127.0.0.1", ok));
  return { srv, hits, base: `http://127.0.0.1:${srv.address().port}/v0/` };
}

async function withCatalogPage(opts, fn) {
  const { chromium } = await import("playwright-core");
  const cat = await catalogServer(opts);
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome });
  try {
    const page = await (await browser.newContext({ locale: "en-US" })).newPage();
    await seedEmpty(page, base);
    await page.addInitScript((b) => (window.__acornCatalogBase = b), cat.base);
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(`${base}#/install`);
    await fn(page, cat);
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
    cat.srv.close();
  }
}

test("download courses: the list reads the catalog, one Download installs through the normal checks, installed ones are marked", { skip: catalogSkip }, async () => {
  const catalog = JSON.parse(readFileSync(join(catalogDir, "index.json"), "utf8")).discs;
  await withCatalogPage({}, async (page, cat) => {
    await page.locator("#catalog li").first().waitFor();
    assert.equal(await page.locator("#catalog li").count(), catalog.length);
    assert.equal(await page.locator("#catalog [data-state=new]").count(), catalog.length);
    assert.deepEqual(cat.hits, ["index.json"], "only the list is fetched until Download is tapped");
    const pick = catalog.find((c) => c.id === "first-words-1-grc-x-attic");
    await page.locator(`button[data-download="${pick.id}"]`).click();
    await page.getByRole("heading", { name: "Installed discs" }).waitFor({ timeout: 60000 });
    assert.ok(cat.hits.includes(pick.file));
    assert.equal(await page.locator("article.card").count(), 1);
    // back on the screen the disc is marked installed and has no Download button
    await page.goto(page.url().split("#")[0] + "#/install");
    await page.reload();
    await page.locator(`#catalog li[data-catalog-id="${pick.id}"][data-state=installed]`).waitFor();
    assert.equal(await page.locator(`button[data-download="${pick.id}"]`).count(), 0);
    assert.match(await page.locator("#download-all").innerText(), new RegExp(`\\(${catalog.length - 1}\\)`));
  });
});

test("download courses: Download all installs every course, skips what is installed, and reports each disc", { skip: catalogSkip }, async () => {
  const catalog = JSON.parse(readFileSync(join(catalogDir, "index.json"), "utf8")).discs;
  await withCatalogPage({}, async (page, cat) => {
    await page.locator("#download-all").waitFor();
    await page.locator("#download-all").click();
    const rows = await bulkSummary(page);
    assert.equal(rows.length, catalog.length, JSON.stringify(rows));
    assert.equal(countOf(rows, "installed"), catalog.length, JSON.stringify(rows));
    await page.locator("#bulk-library").click();
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    assert.equal(await page.locator("article.card").count(), catalog.length);
    // everything is installed now: nothing left to download
    await page.goto(page.url().split("#")[0] + "#/install");
    await page.reload();
    await page.locator("#download-all[disabled]").waitFor();
    assert.equal(await page.locator("#catalog [data-state=installed]").count(), catalog.length);
    const zipHits = cat.hits.filter((h) => h.endsWith(".zip")).length;
    assert.equal(zipHits, catalog.length, "each disc was fetched once");
  });
});

test("download courses: a download that does not match the list is refused and nothing is installed", { skip: catalogSkip }, async () => {
  const catalog = JSON.parse(readFileSync(join(catalogDir, "index.json"), "utf8")).discs;
  const bad = catalog[0];
  await withCatalogPage({ broken: [bad.file] }, async (page) => {
    await page.locator(`button[data-download="${bad.id}"]`).waitFor();
    await page.locator(`button[data-download="${bad.id}"]`).click();
    await page.locator(".status .error").waitFor({ timeout: 60000 });
    assert.match(await page.locator(".status").innerText(), /checksum does not match/);
    await page.goto(page.url().split("#")[0] + "#/");
    await page.reload();
    await page.getByRole("heading", { name: "Installed discs" }).waitFor();
    assert.equal(await page.locator("article.card").count(), 0);
  });
});

test("download courses: when the list cannot be loaded the screen says so and file install still works", { skip: catalogSkip }, async () => {
  await withCatalogPage({ status: 503 }, async (page) => {
    await page.locator("#catalog-retry").waitFor();
    assert.match(await page.locator("#catalog").innerText(), /could not be loaded/);
    assert.equal(await page.locator("#choose-files").count(), 1);
  });
});

test("lessons are never locked: any lesson starts, 'Recommended next' marks the first unfinished one, unit notes stay open", { skip: !ready && "no dist build with a tray, or no Chrome" }, async () => {
  const { chromium } = await import("playwright-core");
  const tray = JSON.parse(readFileSync(join(dist, "tray/index.json"), "utf8")).discs;
  const m = JSON.parse(readFileSync(join(dist, "tray", tray[0].dir, "manifest.json"), "utf8"));
  const course = readFileSync(join(dist, "tray", tray[0].dir, "content/course.json"), "utf8");
  initSync({ module: readFileSync(join(here, "../pkg/acorn_core_bg.wasm")) });
  const lessons = JSON.parse(course_outline(course)).lessons;
  assert.ok(lessons.length > 6);
  const server = await serve(dist);
  const base = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath: chrome });
  try {
    const page = await (await browser.newContext({ locale: "en-US" })).newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(base); // first run installs the bundled course
    await page.locator("article.card").waitFor();
    await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
    const ack = page.getByRole("button", { name: "I have read this" });
    await waitForDiscOpen(page);
    if (await ack.count()) await ack.click();
    await page.getByRole("heading", { name: "Lessons" }).waitFor();
    const rows = page.locator(".lesson-row");
    assert.equal(await rows.count(), lessons.length);
    assert.equal(await page.locator(".lesson-row button[disabled]").count(), 0, "no lesson button is disabled");
    assert.equal(await page.locator(".lesson-row .locked, .lesson-row:has-text('🔒')").count(), 0);
    // exactly one gentle mark, on the first lesson
    assert.equal(await page.getByText("Recommended next").count(), 1);
    assert.match(await rows.first().innerText(), /Recommended next/);
    // a lesson deep in unit 2+ starts straight away, without the ones before it
    const far = lessons.findIndex((l) => l.unit_number >= 2);
    assert.ok(far > 0);
    await rows.nth(far).getByRole("button", { name: "Start" }).click();
    await page.locator(".player-head").waitFor();
    // ...and so does a link straight to the last lesson
    await page.goto("about:blank");
    await page.goto(`${base}#/play/${encodeURIComponent(m.id)}/${encodeURIComponent(lessons[lessons.length - 1].key)}`);
    await page.locator(".player-head").waitFor();
    // unit notes are open
    await page.goto("about:blank");
    await page.goto(`${base}#/disc/${encodeURIComponent(m.id)}`);
    await page.getByRole("heading", { name: "Lessons" }).waitFor();
    const notes = page.locator("[data-unit-extras]");
    if (await notes.count()) {
      await notes.last().click();
      await page.getByRole("heading").first().waitFor();
      assert.equal(await page.locator(".status .error").count(), 0);
    }
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
    server.close();
  }
});
