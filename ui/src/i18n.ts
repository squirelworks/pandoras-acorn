// App interface strings and the interface language. The tables live in strings/;
// the app's own words name no taught language. Which table is shown, and whether the
// layout runs right to left, is decided by the core (locale.pick, locale.direction).

import { localeDirection, localePick } from "./core";
import { AR } from "./strings/ar";
import { EN, type Key } from "./strings/en";

export type { Key };

type Table = Partial<Record<Key, string>>;

/** Interface languages this build has a table for. Add a file in strings/ and list it here. */
const TABLES: Record<string, Table> = { en: EN, ar: AR };

export const uiLanguages = (): string[] => Object.keys(TABLES);

let tag = "en";
let table: Table = EN;
let dir: "ltr" | "rtl" = "ltr";
let prefs: string[] = [];

function systemLocales(): string[] {
  const langs = navigator.languages && navigator.languages.length ? navigator.languages : [navigator.language || "en"];
  return langs.filter(Boolean);
}

/** Choose the interface language: `choice` is a tag, or "auto" / empty for the system's list. Sets lang and dir on the page. */
export function setUiLanguage(choice?: string): void {
  prefs = choice && choice !== "auto" ? [choice, ...systemLocales()] : systemLocales();
  tag = localePick(uiLanguages(), prefs) ?? "en";
  table = TABLES[tag] ?? EN;
  dir = localeDirection(tag);
  document.documentElement.lang = tag;
  document.documentElement.dir = dir;
}

export const uiLanguage = (): string => tag;
export const uiDirection = (): "ltr" | "rtl" => dir;
/** The back arrow points the way "back" runs in the current layout direction. */
export const backArrow = (): string => (dir === "rtl" ? "→" : "←");

/** What a fold primitive let pass, in plain words (generic, no language names). */
const FOLD_LABELS: Record<string, string> = {
  case: "capital letters",
  "case(simple)": "capital letters",
  strip_macron_breve: "long and short vowel marks",
  ligature_ae_oe: "joined letters (æ, œ)",
  j_to_i: "j and i",
  v_to_u: "v and u",
  strip_punct: "punctuation",
  sigma_final_fold: "final letter forms",
  strip_breathing: "breathing marks",
  strip_accent: "accent marks",
  monotonic: "accent and breathing marks",
  iota_subscript_adscript: "subscript and adscript letters",
  elision_apostrophes: "apostrophes",
  strip_all_marks: "all marks above and below letters",
  strip_tone_marks: "tone marks",
  strip_all_diacritics: "accents and other marks",
  explicit_map: "letter variants",
};

export function foldLabel(prim: string): string {
  if (prim.startsWith("case(")) return FOLD_LABELS.case;
  return FOLD_LABELS[prim] ?? prim;
}

export function t(k: Key): string {
  return table[k] ?? EN[k];
}

/** The learner's locale preferences, most preferred first (used to pick names and notices from discs). */
export function uiLocales(): string[] {
  return prefs.length ? prefs : systemLocales();
}

/** A language's own name for itself (from the platform's locale data, no list here). */
export function languageName(tag: string): string {
  try {
    return new Intl.DisplayNames([tag], { type: "language" }).of(tag) ?? tag;
  } catch {
    return tag;
  }
}
