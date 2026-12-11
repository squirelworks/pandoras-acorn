// Progress and statistics. Every number comes from the core (stats.overview, stats.course).

import { statsCourse, statsOverview } from "../core";
import { h, mount } from "../dom";
import { backArrow, t } from "../i18n";
import { go } from "../router";
import { getDisc, listDiscs, readText } from "../store";
import type { Activity } from "../types";
import { discName } from "./library";

const pct = (x: number | null): string => (x === null ? "–" : `${Math.round(x * 100)}%`);

function stat(label: string, value: string): HTMLElement {
  return h("div", { class: "stat" }, h("strong", {}, value), h("span", { class: "meta" }, label));
}

function bars(a: Activity): HTMLElement {
  const max = Math.max(1, ...a.last_14.map((d) => d.answers));
  return h(
    "div",
    { class: "bars", role: "img", "aria-label": `${t("lastTwoWeeks")}: ${a.last_14.map((d) => d.answers).join(", ")}` },
    ...a.last_14.map((d) => h("span", { class: "bar-col", title: `${d.answers} ${t("answersWord")}`, style: `--h: ${Math.round((d.answers / max) * 100)}%` })),
  );
}

function activity(a: Activity): HTMLElement[] {
  return [
    h(
      "div",
      { class: "stats-grid" },
      stat(t("streak"), String(a.streak)),
      stat(t("longestStreak"), String(a.longest_streak)),
      stat(t("daysPractised"), String(a.days_practised)),
      stat(t("accuracyLabel"), pct(a.accuracy.rate)),
      ...(a.speaking_attempts ? [stat(t("speakingPractised"), String(a.speaking_attempts))] : []),
    ),
    h("h3", {}, t("lastTwoWeeks")),
    bars(a),
  ];
}

export async function statsView(root: HTMLElement, discId?: string): Promise<void> {
  if (!discId) {
    const a = await statsOverview();
    const discs = await listDiscs();
    mount(
      root,
      h("button", { class: "link", onclick: () => go("") }, `${backArrow()} ${t("library")}`),
      h("h2", {}, `${t("stats")} · ${t("statsOverall")}`),
      a.days_practised === 0 ? h("p", { class: "hint" }, t("statsNothing")) : null,
      ...(a.days_practised ? activity(a) : []),
      discs.length ? h("h3", {}, t("installed")) : null,
      ...discs.map(({ id, disc }) => h("div", { class: "lesson-row" }, h("span", { dir: "auto" }, discName(disc)), h("button", { onclick: () => go(`stats/${encodeURIComponent(id)}`) }, t("open")))),
    );
    return;
  }
  const entry = await getDisc(discId);
  if (!entry) return go("");
  const course = (await readText(discId, "content/course.json")) ?? "{}";
  const s = await statsCourse(discId, course);
  mount(
    root,
    h("button", { class: "link", onclick: () => go(`disc/${encodeURIComponent(discId)}`) }, `${backArrow()} ${t("back")}`),
    h("h2", { dir: "auto" }, `${t("stats")} · ${discName(entry.disc)}`),
    h(
      "div",
      { class: "stats-grid" },
      stat(t("lessonsDoneLabel"), `${s.lessons_done}/${s.lessons_total}`),
      stat(t("wordsLearned"), String(s.srs.cards)),
      stat(t("dueNowLabel"), String(s.srs.due_now)),
      stat(t("matureLabel"), String(s.srs.mature)),
      stat(t("recallLabel"), s.srs.cards ? pct(s.srs.average_recall) : "–"),
    ),
    ...activity(s.activity),
  );
}
