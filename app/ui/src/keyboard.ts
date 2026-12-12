// On-screen keyboard and transliteration input, built only from disc data
// (runtime_profile.keyboard and its acorn-translit/1 tables).

import { jamoCombine, pickText, translitApply } from "./core";
import { h } from "./dom";
import { t, uiLocales } from "./i18n";
import { readText } from "./store";

export interface InputProfile {
  id: string;
  script: string;
  letters: string[];
  shift?: "case" | "none";
  marks?: string[];
  popovers?: Record<string, string[]>;
  punctuation?: string[];
  translit?: string[];
}

export interface KeyboardData {
  default?: string;
  profiles?: InputProfile[];
}

interface Table {
  id: string;
  label?: Record<string, string>;
  json: string;
}

export function chooseProfile(kb: KeyboardData | undefined, script: string): InputProfile | undefined {
  const ps = kb?.profiles ?? [];
  return ps.find((p) => p.script === script) ?? ps.find((p) => p.id === kb?.default) ?? ps[0];
}

export async function loadTables(discId: string, p: InputProfile | undefined): Promise<Table[]> {
  const out: Table[] = [];
  for (const rel of p?.translit ?? []) {
    const json = await readText(discId, rel);
    if (!json) continue;
    try {
      const v = JSON.parse(json) as { id: string; label?: Record<string, string> };
      out.push({ id: v.id, label: v.label, json });
    } catch {
      // verified at install; ignore anything unreadable
    }
  }
  return out;
}

function insertAt(input: HTMLInputElement, s: string, normalize: boolean): void {
  const a = input.selectionStart ?? input.value.length;
  const b = input.selectionEnd ?? input.value.length;
  const mid = (normalize ? (input.value.slice(0, a) + s).normalize("NFC") : input.value.slice(0, a) + s) + input.value.slice(b);
  const whole = jamoCombine(mid);
  input.value = whole;
  input.setSelectionRange(whole.length, whole.length);
  input.focus();
}

/** Attach keyboard + translit to an answer input; returns the panel and a submit-time finaliser. */
export function attachKeyboard(
  input: HTMLInputElement,
  profile: InputProfile | undefined,
  tables: Table[],
  font: string,
  fallbackLetters: string[],
  direction = "ltr",
  aids: "auto" | "on" | "off" = "auto",
): { panel: HTMLElement; finalize: () => string } {
  // typing aids hidden: a plain field (the core still normalises what is typed when it checks)
  if (aids === "off") return { panel: h("div", { class: "kb" }), finalize: () => jamoCombine(input.value) };
  let table: Table | undefined;
  let composing = false;
  input.addEventListener("compositionstart", () => (composing = true));
  input.addEventListener("compositionend", () => {
    composing = false;
    live();
  });
  const live = () => {
    if (composing) return;
    let v = table ? translitApply(table.json, input.value, true) : input.value;
    v = jamoCombine(v);
    if (v !== input.value) {
      input.value = v;
      input.setSelectionRange(v.length, v.length);
    }
  };
  input.addEventListener("input", live);

  const key = (label: string, value: string, normalize = false, extraClass = "") =>
    h("button", { type: "button", class: `key ${extraClass}`, style: `font-family: ${font}`, onclick: () => insertAt(input, value, normalize) }, label);

  const quick = profile ? [...new Set(Object.values(profile.popovers ?? {}).flat())] : fallbackLetters;
  const quickRow = quick.length ? h("div", { class: "letters", dir: direction }, ...quick.map((c) => key(c, c))) : null;

  let full: HTMLElement | null = null;
  let toggle: HTMLElement | null = null;
  if (profile && profile.letters.length) {
    let upper = false;
    const grid = h("div", { class: "letters", dir: direction });
    const draw = () => {
      grid.replaceChildren(
        ...profile.letters.map((c) => key(upper ? c.toUpperCase() : c, upper ? c.toUpperCase() : c)),
        ...(profile.marks ?? []).map((m) => key(`◌${m}`, m, true, "mark")),
        ...(profile.punctuation ?? []).map((c) => key(c, c)),
      );
      if (profile.shift === "case") {
        grid.append(h("button", { type: "button", class: `key ${upper ? "on" : ""}`, onclick: () => { upper = !upper; draw(); } }, "⇧"));
      }
      grid.append(h("button", { type: "button", class: "key", onclick: () => insertAt(input, " ", false) }, "␣"));
    };
    draw();
    full = h("div", { class: "kb-full", hidden: aids !== "on" }, grid);
    toggle = h("button", { type: "button", class: "link", onclick: () => { full!.hidden = !full!.hidden; } }, `⌨ ${t("keyboard")}`);
  }

  let chips: HTMLElement | null = null;
  if (tables.length) {
    const locales = uiLocales();
    const buttons = tables.map((tb) => {
      const b = h("button", { type: "button", class: "chip", "aria-pressed": "false" }, pickText(tb.label, locales) ?? tb.id);
      b.addEventListener("click", () => {
        table = table === tb ? undefined : tb;
        for (const x of buttons) x.setAttribute("aria-pressed", "false");
        if (table) b.setAttribute("aria-pressed", "true");
        live();
        input.focus();
      });
      return b;
    });
    chips = h("div", { class: "translit" }, h("span", { class: "meta" }, `${t("typeWith")} `), ...buttons);
  }

  const panel = h("div", { class: "kb" }, quickRow, chips, toggle, full);
  const finalize = () => jamoCombine(table ? translitApply(table.json, input.value, false) : input.value);
  return { panel, finalize };
}
