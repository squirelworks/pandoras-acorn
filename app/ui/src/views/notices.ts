import { acknowledgeNotices, pendingNotices, pickText } from "../core";
import { h, mount } from "../dom";
import { t, uiLocales } from "../i18n";
import { go } from "../router";
import { getDisc, readText } from "../store";
import { discName } from "./library";

/** must_display notices: shown before the course opens, again if their text changes. */
export async function noticesView(root: HTMLElement, discId: string): Promise<void> {
  const entry = await getDisc(discId);
  if (!entry) return go("");
  const disc = entry.disc;
  const pending = await pendingNotices(disc);
  if (pending.length === 0) return go(`disc/${encodeURIComponent(discId)}`);
  const locales = uiLocales();
  mount(
    root,
    h("h2", {}, discName(disc)),
    h("p", { class: "lead" }, t("noticesLead")),
    ...pending.map((n) => h("div", { class: `notice notice-${n.kind}` }, h("p", {}, pickText(n.text, locales) ?? ""))),
    h(
      "div",
      { class: "row" },
      h("button", { class: "primary", onclick: async () => { await acknowledgeNotices(disc); go(`disc/${encodeURIComponent(discId)}`); } }, t("acknowledge")),
      h("button", { onclick: () => go("") }, t("back")),
    ),
  );
}

/** Every notice plus the disc's licence files, always reachable from the course page. */
export async function licencesView(root: HTMLElement, discId: string): Promise<void> {
  const entry = await getDisc(discId);
  if (!entry) return go("");
  const disc = entry.disc;
  const locales = uiLocales();
  const files = await Promise.all(
    disc.licences.files.map(async (f) => h("details", {}, h("summary", { class: "mono" }, f), h("pre", {}, (await readText(discId, f)) ?? ""))),
  );
  mount(
    root,
    h("h2", {}, `${t("allNotices")} · ${discName(disc)}`),
    ...disc.notices.map((n) => h("div", { class: `notice notice-${n.kind}` }, h("p", {}, pickText(n.text, locales) ?? ""))),
    disc.licences.summary ? h("p", {}, disc.licences.summary) : null,
    disc.licences.attribution ? h("p", {}, disc.licences.attribution) : null,
    ...files,
    h("p", { class: "meta" }, `${disc.id} · ${t("review")}: ${disc.review_status}`),
    h("button", { onclick: () => go(`disc/${encodeURIComponent(discId)}`) }, t("back")),
  );
}
