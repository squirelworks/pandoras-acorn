// Shapes returned by the core (JSON). Keep in step with core/src/*.rs.

export type LocalizedMap = Record<string, string>;

export interface Notice {
  id: string;
  kind: "legal" | "disclaimer" | "attribution" | "other" | string;
  text: LocalizedMap;
  must_display: boolean;
}

export interface Disc {
  id: string;
  family: string;
  variant: string;
  content_version: string;
  bcp47: string;
  lang_key?: string;
  variant_id?: string;
  level?: number;
  title: string;
  display_name?: string;
  native_name?: string;
  display_names: LocalizedMap;
  description: LocalizedMap;
  notices: Notice[];
  licences: { summary?: string; attribution?: string; files: string[] };
  review_status: string;
  direction: "ltr" | "rtl" | string;
}

export interface UpdateReport {
  had_progress: boolean;
  previous_version: string;
  new_version: string;
  lessons_kept: number;
  lessons_orphaned: number;
  lessons_restored: number;
  cards_kept: number;
  cards_orphaned: number;
  cards_restored: number;
  /** Stored act keys rewritten to the ids this version uses (manifest id_aliases.scoped_ids). */
  act_keys_migrated?: number;
}

export interface CourseProgress {
  disc_id: string;
  content_version: string;
  lessons_done: number;
  cards: number;
  last_at: number;
}

export interface Report {
  ok: boolean;
  errors: string[];
  warnings: string[];
  disc?: Disc;
  /** Set by the app after installing: what the install did to existing progress. */
  update?: UpdateReport;
}

export interface LessonRef {
  key: string;
  unit_id: string;
  lesson_id: string;
  unit_number: number;
  lesson_number: number;
  activity_types: string[];
  act_count: number;
  challenge_count: number;
  /** Lesson title per UI locale, when the disc has them. */
  titles?: Record<string, string>;
}

export interface UnitRef {
  id: string;
  number: number;
  titles?: Record<string, string>;
}

export interface Outline {
  course_id: string;
  bcp47: string;
  speech_script: string;
  scripts: string[];
  units: UnitRef[];
  lessons: LessonRef[];
}

export interface ActView {
  key: string;
  id: string;
  activity_id: string;
  activity_type: string;
  step_id: string;
  usage: "given" | "challenge" | string;
  reference: string;
  /** What `reference` names: "concept" or "sentence". */
  ref_kind: string;
  text: string;
  texts: [string, string][];
  ipa: string | null;
  image: string | null;
  audio: string | null;
  answers: string[];
}

export interface LessonView {
  lesson: LessonRef;
  acts: ActView[];
}

export interface Verdict {
  verdict: "correct" | "accepted" | "incorrect";
  matched: string | null;
  profile: string;
  folds: string[];
  unknown_primitives: string[];
}

export interface LessonSummary {
  key: string;
  completed: boolean;
  correct: number;
  incorrect: number;
  skipped: number;
  challenges: number;
  older_version: boolean;
}

export interface InstalledDisc {
  id: string;
  disc: Disc;
  installed_at: number;
  paths: string[];
  source: string;
}

export interface Choice {
  text: string;
  image: string | null;
  correct: boolean;
}

export interface Exercise {
  act_key: string;
  kind: "picture_choice" | "word_choice" | "listen_choose" | "dictation" | "type" | "match" | "flashcard" | "speak";
  choices: Choice[];
  /** For `match`: word and picture pairs. */
  pairs?: { text: string; image: string | null }[];
}

export interface CardInfo {
  card_key: string;
  rating: number;
  due: number;
  interval_days: number;
  reps: number;
  lapses: number;
}

export interface ReviewItem {
  card_key: string;
  lesson_key: string;
  act: ActView;
  exercise: Exercise;
}

export interface ReviewSession {
  items: ReviewItem[];
  due_total: number;
}

export interface SrsStats {
  cards: number;
  due_now: number;
  due_tomorrow: number;
  mature: number;
  average_recall: number;
  reviews_total: number;
}

export interface LessonFlow {
  key: string;
  status: "done" | "open";
}

export interface UnitFlow {
  unit_id: string;
  unit_number: number;
  lessons: string[];
  completed: boolean;
  review_ready: boolean;
}

export interface Flow {
  /** A hint, never a lock: the disc of the level before is installed and not finished. */
  earlier_level: { disc: string; level: number; lessons_done: number; lessons_total: number } | null;
  lessons: LessonFlow[];
  units: UnitFlow[];
  next: string | null;
  completed: boolean;
}

export interface SettingDef {
  key: string;
  kind: "choice" | "number" | "toggle" | "language";
  default: string;
  min?: number;
  max?: number;
  step?: number;
  options: string[];
}

export interface Accuracy {
  correct: number;
  accepted: number;
  incorrect: number;
  skipped: number;
  rate: number | null;
}

export interface Activity {
  days_practised: number;
  streak: number;
  longest_streak: number;
  today: number;
  last_14: { day: number; answers: number }[];
  accuracy: Accuracy;
  speaking_attempts: number;
}

export interface CourseStats {
  lessons_total: number;
  lessons_done: number;
  challenges_total: number;
  activity: Activity;
  srs: SrsStats;
}

export interface Credits {
  audio: { source: string; engine: string; voice: string; licence: string; attribution: string; takes: number }[];
  speakers: [string, string][];
  fonts: { family: string; licence_file: string; scripts: string[] }[];
  tts_backend: string;
  tts_voice: string;
  tts_coverage: number | null;
  tts_reason: string;
  g2p: string;
}

export interface SpeechScore {
  distance: number;
  score: number;
  label: "close" | "uncertain" | "far" | "unclear";
  model_ms: number;
  attempt_ms: number;
}

export interface Glossary {
  locale: string;
  /** "draft" when the disc marks the glosses unreviewed. */
  status: string;
  concepts: Record<string, string>;
  sentences: Record<string, string>;
}

export interface NoteView {
  id: string;
  unit_id: string;
  title: string;
  body: string;
  locale: string;
  status: string;
}

export interface ReadingView {
  id: string;
  unit_id: string;
  title: string | null;
  locale: string;
  status: string;
  items: ActView[];
}

export interface ExtrasView {
  glossary: Glossary;
  notes: NoteView[];
  readings: ReadingView[];
}

export interface LevelGroup {
  lang_key: string;
  variant_id: string;
  bcp47: string;
  discs: string[];
  levels: number[];
  missing_levels: number[];
}
