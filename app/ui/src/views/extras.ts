// Grammar notes and readings of one unit.

import { outline, pickText } from "../core";
import { h, mount } from "../dom";
import { glossOf, loadExtras } from "../extras";
import { backArrow, t, uiLocales } from "../i18n";
import { discFontFamily, mediaUrl } from "../media";
import { go } from "../router";
import { getDisc, readText } from "../store";
import type { ActView } from "../types";

export async function unitExtrasView(root: HTMLElement, discId: string, unitId: string): Promise<void> {
  const entry = await getDisc(discId);
  if (!entry) return go("");
  const disc = entry.disc;
  const courseJson = (await readText(discId, "content/course.json")) ?? "{}";
  const profile = JSON.parse((await readText(discId, "runtime_profile.json")) ?? "{}") as { speech_script?: string; font_chain?: never[] };
  const font = await discFontFamily(discId, profile, profile.speech_script ?? "");
  const x = await loadExtras(discId, courseJson);
  const unit = outline(courseJson).units.find((u) => u.id === unitId);
  const unitTitle = pickText(unit?.titles, uiLocales());
  const draft = (status: string): HTMLElement | null => (status === "ai-draft" ? h("p", { class: "meta draft-note" }, t("draftNote")) : null);

  const notes = x.notes
    .filter((n) => n.unit_id === unitId)
    .map((n) =>
      h("section", { class: "note", lang: n.locale || undefined, dir: "auto" }, h("h3", {}, n.title), h("p", {}, n.body), draft(n.status)),
    );

  const reading = async (r: (typeof x.readings)[number], n: number): Promise<HTMLElement> => {
    const lines: HTMLElement[] = [];
    for (const a of r.items) lines.push(await readingLine(a));
    return h("section", { class: "reading", "data-reading": r.id }, h("h3", { dir: "auto" }, r.title ?? `${t("reading")} ${n}`), ...lines, draft(r.status));
  };
  const readingLine = async (a: ActView): Promise<HTMLElement> => {
    const gloss = glossOf(x, a);
    let play: HTMLElement | null = null;
    if (a.audio) {
      const url = await mediaUrl(discId, a.audio);
      if (url) {
        const audio = new Audio(url);
        play = h("button", { class: "sound", "aria-label": t("play"), onclick: () => { audio.currentTime = 0; void audio.play(); } }, "🔊");
      }
    }
    return h(
      "p",
      { class: "reading-line" },
      play,
      " ",
      h("span", { class: "act-text-inline", lang: disc.bcp47, dir: disc.direction, style: `font-family: ${font}` }, a.text),
      gloss ? h("span", { class: "gloss", lang: x.glossary.locale || undefined, dir: "auto" }, ` — ${gloss}`) : null,
    );
  };
  const readings: HTMLElement[] = [];
  for (const [n, r] of x.readings.filter((r) => r.unit_id === unitId).entries()) readings.push(await reading(r, n + 1));

  mount(
    root,
    h("button", { class: "link", onclick: () => go(`disc/${encodeURIComponent(discId)}`) }, `${backArrow()} ${t("back")}`),
    h("h2", { dir: "auto" }, unitTitle ?? `${t("unit")} ${unit?.number ?? ""}`),
    notes.length ? h("h2", {}, t("grammarNotes")) : null,
    ...notes,
    readings.length ? h("h2", {}, t("readings")) : null,
    ...readings,
    !notes.length && !readings.length ? h("p", {}, t("nothingHere")) : null,
  );
}
