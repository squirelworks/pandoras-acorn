import { forgetCourse, libraryGroups, pickText } from "../core";
import { h, mount } from "../dom";
import { takeLastReport } from "../install";
import { languageName, t, uiLocales } from "../i18n";
import { listDiscs, removeDisc } from "../store";
import type { Disc, Report } from "../types";
import { go } from "../router";

export function discName(d: Disc): string {
  return pickText(d.display_names, uiLocales()) ?? d.display_name ?? d.title ?? d.id;
}

function reportBox(r: Report): HTMLElement {
  if (r.ok) {
    const u = r.update;
    const kept = u?.had_progress
      ? ` ${t("progressKept")} ${u.lessons_kept + u.lessons_restored} ${t("lessonsWord")}, ${u.cards_kept + u.cards_restored} ${t("wordsWord")}` +
        (u.lessons_orphaned + u.cards_orphaned ? `; ${t("setAside")} ${u.lessons_orphaned} ${t("lessonsWord")}, ${u.cards_orphaned} ${t("wordsWord")}` : "") +
        (u.previous_version !== u.new_version ? ` (${u.previous_version} → ${u.new_version})` : "")
      : "";
    return h("p", { class: "ok" }, `${t("installedOk")}: `, h("bdi", {}, r.disc ? discName(r.disc) : ""), `.${kept}`);
  }
  return h(
    "div",
    { class: "error" },
    h("p", {}, t("verifyFailed")),
    h("ul", {}, ...r.errors.slice(0, 12).map((e) => h("li", {}, e))),
  );
}

export async function libraryView(root: HTMLElement, flash?: Report): Promise<void> {
  const discs = await listDiscs();
  const locales = uiLocales();
  flash ??= takeLastReport();
  const status = h("div", { class: "status", role: "status" });
  if (flash) status.append(reportBox(flash));

  const askRemove = (disc: Disc): void => {
    const done = async (forget: boolean): Promise<void> => {
      await removeDisc(disc.id);
      if (forget) await forgetCourse(disc.id);
      await libraryView(root);
    };
    status.replaceChildren(
      h(
        "div",
        { class: "confirm", role: "alertdialog" },
        h("p", {}, `${t("removeTitle")} ${discName(disc)}`),
        h("p", { class: "hint" }, t("removeHint")),
        h(
          "div",
          { class: "row" },
          h("button", { id: "remove-keep", class: "primary", onclick: () => void done(false) }, t("removeKeep")),
          h("button", { id: "remove-forget", onclick: () => void done(true) }, t("removeForget")),
          h("button", { class: "link", onclick: () => status.replaceChildren() }, t("cancel")),
        ),
      ),
    );
  };

  const card = (disc: Disc): HTMLElement => {
    const desc = pickText(disc.description, locales);
    return h(
      "article",
      { class: "card" },
      h("h3", { dir: "auto" }, discName(disc)),
      disc.native_name ? h("p", { class: "native", lang: disc.bcp47, dir: disc.direction }, disc.native_name) : null,
      desc ? h("p", { class: "desc" }, desc) : null,
      h("p", { class: "meta" }, `${disc.level ? `${t("level")} ${disc.level} · ` : ""}${t("tag")}: ${disc.bcp47} · ${t("version")}: ${disc.content_version}`),
      h(
        "div",
        { class: "row" },
        h("button", { class: "primary", onclick: () => go(`disc/${encodeURIComponent(disc.id)}`) }, t("open")),
        h("button", { onclick: () => askRemove(disc) }, t("remove")),
      ),
    );
  };
  // One section per language and variant, levels in order (the core groups them). A level never
  // needs the one before it to be installed; a gap is only mentioned.
  const byId = new Map(discs.map((d) => [d.disc.id, d.disc]));
  const groups = await libraryGroups(discs.map((d) => d.disc));
  const cards = groups.map((g) =>
    h(
      "section",
      { class: "level-group", "data-group": `${g.lang_key}/${g.variant_id}` },
      groups.length > 1 || g.discs.length > 1 ? h("h3", { class: "group-head", dir: "auto" }, `${languageName(g.bcp47)} · ${g.bcp47}`) : null,
      g.missing_levels.length ? h("p", { class: "hint" }, `${t("levelsNotInstalled")} ${g.missing_levels.join(", ")}`) : null,
      h("div", { class: "cards" }, ...g.discs.map((id) => card(byId.get(id) as Disc))),
    ),
  );

  mount(
    root,
    h("h2", {}, t("installed")),
    status,
    cards.length ? h("div", {}, ...cards) : h("p", {}, t("noneInstalled")),
    h("p", {}, h("button", { class: "primary", onclick: () => go("install") }, t("addCourse"))),
    h("p", {}, h("button", { class: "link", onclick: () => go("stats") }, t("stats")), " · ", h("button", { class: "link", onclick: () => go("settings") }, t("settings"))),
    discs.length ? null : h("p", { class: "hint" }, t("aboutText")),
  );
}
