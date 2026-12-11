// Thin typed wrapper over the WASM core.

import init, * as wasm from "../pkg/acorn_core.js";
import type { SpeechScore, Activity, CardInfo, CourseStats, Credits, SettingDef, CourseProgress, UpdateReport, Flow, Disc, Exercise, ReviewSession, SrsStats, LessonSummary, LessonView, LevelGroup, ExtrasView, Notice, Outline, Report, Verdict } from "./types";
import { getBlob, getKV, setBlob, setKV } from "./store";

let ready: Promise<unknown> | null = null;

export function loadCore(): Promise<unknown> {
  if (!ready) ready = init({ module_or_path: new URL("./acorn_core_bg.wasm", import.meta.url) });
  return ready;
}

export const coreVersion = (): string => wasm.core_version();

export function verifyFiles(files: Map<string, Uint8Array>): { report: Report; files: Map<string, Uint8Array> } {
  const df = new wasm.DiscFiles();
  try {
    for (const [p, b] of files) df.add(p, b);
    const report = JSON.parse(df.verify()) as Report;
    const out = new Map<string, Uint8Array>();
    for (const p of JSON.parse(df.paths()) as string[]) {
      const b = df.take(p);
      if (b) out.set(p, b);
    }
    return { report, files: out };
  } finally {
    df.free();
  }
}

export function pickText(map: Record<string, string> | undefined, locales: string[]): string | undefined {
  if (!map || Object.keys(map).length === 0) return undefined;
  return wasm.pick_text(JSON.stringify(map), JSON.stringify(locales)) ?? undefined;
}

export const outline = (courseJson: string): Outline => JSON.parse(wasm.course_outline(courseJson));
export const extrasViewOf = (courseJson: string, extrasJson: string, locales: string[]): ExtrasView =>
  JSON.parse(wasm.extras_view(courseJson, extrasJson, JSON.stringify(locales)));
export const lessonView = (courseJson: string, key: string): LessonView => JSON.parse(wasm.lesson_view(courseJson, key));
export const exercisePlan = (courseJson: string, key: string, seed: number): Exercise[] =>
  JSON.parse(wasm.engine_call("exercise.plan", JSON.stringify({ course: courseJson, lesson_key: key, seed: seed >>> 0, variety: true, speaking: settings.speaking === "true" })));
export const translitApply = (tableJson: string, text: string, live: boolean): string => wasm.translit_apply(tableJson, text, live);

export const jamoCombine = (s: string): string => wasm.jamo_combine(s);
export const checkAnswer = (answers: string[], input: string, profileJson: string): Verdict =>
  JSON.parse(wasm.check_answer_ladder(JSON.stringify(answers), input, profileJson));

// The learner's data lives in a SQLite database owned by the core. The UI only
// loads its bytes at start and stores them again whenever the core says it changed.
const DB_KEY = "engine.sqlite";
let saving: Promise<void> = Promise.resolve();

function persist(): Promise<void> {
  if (!wasm.engine_dirty()) return saving;
  const bytes = wasm.engine_save();
  saving = saving.then(() => setBlob(DB_KEY, bytes));
  return saving;
}

/** Open the database (moving the skeleton's old JSON progress in once). Throws a readable message on failure. */
export async function openEngine(): Promise<void> {
  wasm.engine_open((await getBlob(DB_KEY)) ?? undefined);
  const legacy = await getKV("progress");
  if (legacy) {
    wasm.engine_call("backup.import_legacy", JSON.stringify({ json: legacy, now: Date.now() }));
    await setKV("progress", "");
  }
  await persist();
}

/** Forget the stored database (used when it cannot be opened and the learner agrees). */
export async function discardDatabase(): Promise<void> {
  await setBlob(DB_KEY, new Uint8Array());
}

/** One engine command (docs/core-api.md). Stores the database if it changed. */
export async function cmd<T = unknown>(method: string, args: Record<string, unknown> = {}): Promise<T> {
  const r = JSON.parse(wasm.engine_call(method, JSON.stringify({ ...args, now: Date.now() }))) as T;
  await persist();
  return r;
}

export async function importBackup(data: Uint8Array, mode: "merge" | "replace"): Promise<{ mode: string; rows: Record<string, number> }> {
  const r = JSON.parse(wasm.engine_import(data, mode));
  await persist();
  return r;
}

export const databaseBytes = (): Uint8Array => {
  const dirty = wasm.engine_dirty();
  const b = wasm.engine_save();
  if (dirty) void setBlob(DB_KEY, b);
  return b;
};

export const pendingNotices = (disc: Disc): Promise<Notice[]> => cmd("progress.pending_notices", { disc });
export const acknowledgeNotices = (disc: Disc): Promise<unknown> => cmd("progress.acknowledge_notices", { disc });
export const recordAct = (disc: Disc, lessonKey: string, actKey: string, ref: string, verdict: string, kind: "lesson" | "review" = "lesson"): Promise<unknown> =>
  cmd("progress.record_act", { disc, lesson_key: lessonKey, act_key: actKey, ref, verdict, kind });
export const completeLesson = (disc: Disc, lessonKey: string, since: number): Promise<unknown> => cmd("progress.complete_lesson", { disc, lesson_key: lessonKey, since });
export const reviewAnswer = (disc: Disc, cardKey: string, lessonKey: string, actKey: string, verdict: string, rating?: number): Promise<CardInfo | null> =>
  cmd("review.answer", { disc, card_key: cardKey, lesson_key: lessonKey, act_key: actKey, verdict, rating });
export const reviewSession = (disc: Disc, courseJson: string, seed: number, lessons?: string[], practise = false): Promise<ReviewSession> =>
  cmd("review.session", { disc, course: courseJson, size: Number(settings.session_size) || 10, seed: seed >>> 0, lessons, include_not_due: practise, variety: true });
export const srsStats = (discId: string): Promise<SrsStats> => cmd("srs.stats", { disc_id: discId });
export const forgetCourse = (discId: string): Promise<unknown> => cmd("progress.forget_course", { disc_id: discId });
export const summary = (disc: Disc, courseJson: string): Promise<LessonSummary[]> => cmd("progress.summary", { disc, course: courseJson });
export const flowGet = (disc: Disc, courseJson: string, installed: { disc: Disc; lessons: string[] }[]): Promise<Flow> =>
  cmd("flow.get", { disc, course: courseJson, installed });
export const reconcileCourse = (disc: Disc, courseJson: string): Promise<UpdateReport> => cmd("course.reconcile", { disc, course: courseJson });
export const textRuby = (base: string, reading: string, type: string): Promise<{ base: string; rt: string }[]> =>
  cmd("text.ruby", { base, reading, type });
export const libraryGroups = (discs: Disc[]): Promise<LevelGroup[]> => cmd("library.groups", { discs });
export const progressCourses = (): Promise<CourseProgress[]> => cmd("progress.courses");

// Stateless locale helpers (no database involved).
export const localeDirection = (tag: string): "ltr" | "rtl" => (wasm.locale_direction(tag) === "rtl" ? "rtl" : "ltr");
export const localePick = (available: string[], preferred: string[]): string | null => wasm.locale_pick(JSON.stringify(available), JSON.stringify(preferred)) ?? null;

// Settings: the core owns the keys, limits and defaults; `settings` is a copy for synchronous reads.
export let settings: Record<string, string> = {};
export async function loadSettings(): Promise<Record<string, string>> {
  settings = await cmd<Record<string, string>>("settings.all");
  return settings;
}
export const settingsSchema = (): Promise<SettingDef[]> => cmd("settings.schema");
export async function setSetting(key: string, value: string | number | boolean): Promise<string> {
  const v = await cmd<string>("settings.set", { key, value });
  settings = { ...settings, [key]: v };
  return v;
}
export async function resetSetting(key: string): Promise<void> {
  await cmd("settings.reset", { key });
  await loadSettings();
}

const tzOffsetMin = (): number => -new Date().getTimezoneOffset();
export const statsOverview = (): Promise<Activity> => cmd("stats.overview", { tz_offset_min: tzOffsetMin() });
export const statsCourse = (discId: string, courseJson: string): Promise<CourseStats> => cmd("stats.course", { disc_id: discId, course: courseJson, tz_offset_min: tzOffsetMin() });
export const creditsGet = (courseJson: string, profileJson: string): Promise<Credits> => cmd("credits.get", { course: courseJson, profile: profileJson });
export const recordSpeak = (disc: Disc, lessonKey: string, actKey: string, ref: string, close: boolean): Promise<unknown> =>
  cmd("progress.record_speak", { disc, lesson_key: lessonKey, act_key: actKey, ref, close });

export const speechScore = (model: Float32Array, modelRate: number, attempt: Float32Array, attemptRate: number): SpeechScore =>
  JSON.parse(wasm.speech_score(model, modelRate, attempt, attemptRate));
