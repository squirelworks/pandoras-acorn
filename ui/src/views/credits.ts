// Credits and licences for one course: everything is read from the disc by the core.

import { creditsGet, pickText } from "../core";
import { h, mount } from "../dom";
import { backArrow, t, uiLocales } from "../i18n";
import { go } from "../router";
import { getDisc, readText } from "../store";
import { discName } from "./library";

export async function creditsView(root: HTMLElement, discId: string): Promise<void> {
  const entry = await getDisc(discId);
  if (!entry) return go("");
  const disc = entry.disc;
  const course = (await readText(discId, "content/course.json")) ?? "{}";
  const profile = (await readText(discId, "runtime_profile.json")) ?? "{}";
  const c = await creditsGet(course, profile);
  const locales = uiLocales();
  const files = await Promise.all(disc.licences.files.map(async (f) => h("details", {}, h("summary", { class: "mono" }, f), h("pre", { dir: "auto" }, (await readText(discId, f)) ?? ""))));
  const audio = c.audio.map((a) =>
    h(
      "li",
      {},
      h("strong", {}, a.source === "synthetic" ? t("voiceSynthetic") : t("voiceHuman")),
      ` · ${[a.engine, a.voice].filter(Boolean).join(" ")} · ${a.takes} ${t("takesWord")}`,
      a.licence ? h("p", { class: "meta", dir: "auto" }, a.licence) : null,
      a.attribution ? h("p", { class: "meta", dir: "auto" }, a.attribution) : null,
    ),
  );
  mount(
    root,
    h("button", { class: "link", onclick: () => go(`disc/${encodeURIComponent(discId)}`) }, `${backArrow()} ${t("back")}`),
    h("h2", { dir: "auto" }, `${t("credits")} · ${discName(disc)}`),
    h(
      "p",
      { class: "meta" },
      `${disc.id} · ${t("version")} ${disc.content_version}${disc.level ? ` · L${disc.level}` : ""} · ${t("reviewStatusLabel")}: ${disc.review_status || "–"}`,
    ),
    ...disc.notices.map((n) => h("div", { class: `notice notice-${n.kind}` }, h("p", { dir: "auto" }, pickText(n.text, locales) ?? ""))),
    audio.length ? h("section", {}, h("h3", {}, t("audioCredits")), h("ul", {}, ...audio)) : null,
    c.tts_coverage !== null && c.tts_backend ? h("p", { class: "meta" }, `${t("coverageLabel")}: ${Math.round(c.tts_coverage * 100)}%${c.tts_reason ? ` · ${c.tts_reason}` : ""}`) : null,
    c.fonts.length
      ? h("section", {}, h("h3", {}, t("fontCredits")), h("ul", {}, ...c.fonts.map((f) => h("li", {}, `${f.family} · ${f.scripts.join(", ")} · `, h("span", { class: "mono" }, f.licence_file)))))
      : null,
    files.length ? h("section", {}, h("h3", {}, t("licenceFiles")), ...files) : null,
  );
}
