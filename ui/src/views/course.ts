import { outline, pendingNotices, pickText, srsStats, summary } from "../core";
import { h, mount } from "../dom";
import { backArrow, t, uiLocales } from "../i18n";
import { go } from "../router";
import { getDisc, readText } from "../store";
import { flowFor } from "../flow";
import { loadExtras } from "../extras";
import { discName } from "./library";

export async function courseView(root: HTMLElement, discId: string): Promise<void> {
  const entry = await getDisc(discId);
  if (!entry) return go("");
  const disc = entry.disc;
  if ((await pendingNotices(disc)).length) return go(`notices/${encodeURIComponent(discId)}`);
  const courseJson = (await readText(discId, "content/course.json")) ?? "{}";
  const o = outline(courseJson);
  const flow = await flowFor(disc, courseJson);
  const sums = new Map((await summary(disc, courseJson)).map((s) => [s.key, s]));
  const desc = pickText(disc.description, uiLocales());
  const srs = await srsStats(discId);
  const extras = await loadExtras(discId, courseJson);
  const unitTitle = new Map(o.units.map((u) => [u.id, pickText(u.titles, uiLocales())]));
  const reviewBox =
    srs.cards > 0
      ? h(
          "p",
          { class: "review-box" },
          srs.due_now > 0 ? h("span", {}, `${srs.due_now} ${t("dueCards")} `) : h("span", { class: "meta" }, `${t("nothingDue")} `),
          srs.due_now > 0 ? h("button", { class: "primary", onclick: () => go(`review/${encodeURIComponent(discId)}`) }, t("reviewNow")) : null,
          h("button", { onclick: () => go(`review/${encodeURIComponent(discId)}/practise`) }, t("practise")),
        )
      : null;

  let unit = -1;
  const items: HTMLElement[] = [];
  if (flow.earlier_level) {
    const lk = flow.earlier_level;
    items.push(h("p", { class: "notice hint-earlier", "data-earlier-level": "" }, `${t("earlierLevelHint")} ${lk.lessons_done}/${lk.lessons_total}`, " ", h("button", { class: "link", onclick: () => go(`disc/${encodeURIComponent(lk.disc)}`) }, t("openPrevLevel"))));
  }
  for (const l of o.lessons) {
    if (l.unit_number !== unit) {
      unit = l.unit_number;
      const u = flow.units.find((x) => x.unit_number === unit);
      items.push(
        h(
          "h3",
          { dir: "auto" },
          unitTitle.get(l.unit_id) ? `${t("unit")} ${unit} · ${unitTitle.get(l.unit_id)}` : `${t("unit")} ${unit}`,
          " ",
          extras.notes.some((n) => n.unit_id === l.unit_id) || extras.readings.some((r) => r.unit_id === l.unit_id)
            ? h("button", { class: "link", "data-unit-extras": l.unit_id, onclick: () => go(`unit/${encodeURIComponent(discId)}/${encodeURIComponent(l.unit_id)}`) }, t("notesAndReadings"))
            : null,
          " ",
          u?.review_ready ? h("button", { class: "link", onclick: () => go(`review/${encodeURIComponent(discId)}/unit~${u.unit_id}`) }, t("reviewUnit")) : null,
        ),
      );
    }
    const s = sums.get(l.key);
    const recommended = flow.next === l.key;
    const mark = s?.completed ? `✓ ${s.correct}/${s.challenges} ${t("score")}` : recommended ? t("recommendedNext") : "";
    const go_ = (): void => go(`play/${encodeURIComponent(discId)}/${encodeURIComponent(l.key)}`);
    const btn = h("button", { class: recommended && !s?.completed ? "primary" : "", onclick: go_ }, s?.completed ? t("again") : t("start"));
    items.push(
      h(
        "div",
        { class: "lesson-row" + (recommended ? " next" : ""), "data-lesson": l.key },
        h("span", { dir: "auto" }, pickText(l.titles, uiLocales()) ?? `${t("lesson")} ${l.lesson_number}`),
        h("span", { class: "meta" }, mark, s?.older_version ? ` (${t("olderVersion")})` : ""),
        btn,
      ),
    );
  }

  mount(
    root,
    h("button", { class: "link", onclick: () => go("") }, `${backArrow()} ${t("library")}`),
    h("h2", { dir: "auto" }, discName(disc)),
    disc.native_name ? h("p", { class: "native", lang: disc.bcp47, dir: disc.direction }, disc.native_name) : null,
    desc ? h("p", { class: "desc" }, desc) : null,
    reviewBox,
    h("h2", {}, t("lessons")),
    ...items,
    h(
      "p",
      {},
      h("button", { class: "link", onclick: () => go(`stats/${encodeURIComponent(discId)}`) }, t("stats")),
      " · ",
      h("button", { class: "link", onclick: () => go(`credits/${encodeURIComponent(discId)}`) }, t("credits")),
      " · ",
      h("button", { class: "link", onclick: () => go(`licences/${encodeURIComponent(discId)}`) }, t("allNotices")),
    ),
  );
}
