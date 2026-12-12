// A disc's extras (glosses, grammar notes, readings), resolved by the core for the UI languages.

import { extrasViewOf } from "./core";
import { uiLocales } from "./i18n";
import { readText } from "./store";
import type { ActView, ExtrasView } from "./types";

const EMPTY: ExtrasView = { glossary: { locale: "", status: "", concepts: {}, sentences: {} }, notes: [], readings: [] };

/** Extras for one disc; an empty view when the disc has none or they cannot be read. */
export async function loadExtras(discId: string, courseJson: string): Promise<ExtrasView> {
  const text = await readText(discId, "extras/app-extras.json");
  if (!text) return EMPTY;
  try {
    return extrasViewOf(courseJson, text, uiLocales());
  } catch {
    return EMPTY;
  }
}

/** The short meaning of an act's word or sentence, if the disc has one. */
export function glossOf(x: ExtrasView, act: ActView): string | undefined {
  return (act.ref_kind === "sentence" ? x.glossary.sentences : x.glossary.concepts)[act.reference];
}
