// Settings and data: backup, export and import of the learner's progress.

import { cmd, databaseBytes, forgetCourse, importBackup, loadSettings, progressCourses, resetSetting, setSetting, settings, settingsSchema } from "../core";
import { ask, h, mount } from "../dom";
import { readPicked, saveFile } from "../files";
import { backArrow, languageName, setUiLanguage, t, uiLanguages, type Key } from "../i18n";
import { go } from "../router";
import { listDiscs } from "../store";

const stamp = (): string => new Date().toISOString().slice(0, 10);

export async function settingsView(root: HTMLElement): Promise<void> {
  const status = h("div", { class: "status", role: "status" });
  const say = (msg: string, bad = false) => status.replaceChildren(h("p", { class: bad ? "bad" : "ok" }, msg));
  const saved = (err: string) => (err ? say(`${t("saveFailed")} ${err}`, true) : say(t("saved")));

  const file = h("input", { type: "file", hidden: true, accept: ".json,.sqlite,.db,application/json,application/octet-stream" });
  let mode: "merge" | "replace" = "merge";
  file.addEventListener("change", async () => {
    const f = file.files?.[0];
    if (!f) return;
    const run = async (): Promise<void> => {
      try {
        const r = await importBackup(await readPicked(f), mode);
        const n = Object.values(r.rows).reduce((a, b) => a + b, 0);
        say(`${t("importDone")} ${n}`);
      } catch (e) {
        say(`${t("importFailed")} ${String(e instanceof Error ? e.message : e)}`, true);
      } finally {
        file.value = "";
      }
    };
    if (mode === "replace") ask(status, t("importReplaceConfirm"), t("importReplace"), t("cancel"), run);
    else await run();
  });
  const pick = (m: "merge" | "replace") => () => {
    mode = m;
    file.click();
  };

  await loadSettings();
  const defs = await settingsSchema();
  const control = (d: (typeof defs)[number]): HTMLElement => {
    const apply = async (v: string | number | boolean): Promise<void> => {
      try {
        await setSetting(d.key, v);
        if (d.key === "ui_language") {
          setUiLanguage(settings.ui_language);
          await settingsView(root);
        }
      } catch (e) {
        say(String(e instanceof Error ? e.message : e), true);
      }
    };
    const label = t(`set_${d.key}` as Key);
    const hint = t(`setHint_${d.key}` as Key);
    const id = `set-${d.key}`;
    let input: HTMLElement;
    if (d.kind === "toggle") {
      const box = h("input", { type: "checkbox", id }) as HTMLInputElement;
      box.checked = settings[d.key] === "true";
      box.addEventListener("change", () => void apply(box.checked));
      input = box;
    } else if (d.kind === "number") {
      const out = h("output", { for: id }, settings[d.key]);
      const range = h("input", { type: "range", id, min: String(d.min), max: String(d.max), step: String(d.step), value: settings[d.key] }) as HTMLInputElement;
      range.addEventListener("input", () => (out.textContent = range.value));
      range.addEventListener("change", () => void apply(range.value));
      input = h("span", { class: "range" }, range, " ", out);
    } else {
      const options = d.kind === "language" ? ["auto", ...uiLanguages()] : d.options;
      const name = (o: string): string => (d.kind === "language" ? (o === "auto" ? t("languageAuto") : languageName(o)) : t(`opt_${o}` as Key));
      const sel = h("select", { id }, ...options.map((o) => h("option", { value: o }, name(o)))) as HTMLSelectElement;
      sel.value = settings[d.key];
      sel.addEventListener("change", () => void apply(sel.value));
      input = sel;
    }
    const reset = settings[d.key] !== d.default ? h("button", { class: "link", type: "button", onclick: async () => { await resetSetting(d.key); await settingsView(root); } }, t("resetDefault")) : null;
    return h("div", { class: "setting" }, h("label", { for: id }, label), " ", input, " ", reset, h("p", { class: "hint" }, hint));
  };
  const interfaceKeys = ["ui_language"];
  const installed = new Map((await listDiscs()).map((d) => [d.id, d.disc]));
  const leftovers = h("div", {});
  const showLeftovers = async (): Promise<void> => {
    const rows = (await progressCourses()).filter((c) => !installed.has(c.disc_id));
    leftovers.replaceChildren(
      ...(rows.length
        ? rows.map((c) =>
            h(
              "div",
              { class: "lesson-row" },
              h("span", {}, `${c.disc_id} · ${c.lessons_done} ${t("lessonsDone")}, ${c.cards} ${t("wordsWord")}`),
              h("button", { onclick: () => ask(status, `${t("leftoverDeleteConfirm")} (${c.disc_id})`, t("leftoverDelete"), t("cancel"), async () => { await forgetCourse(c.disc_id); status.replaceChildren(); await showLeftovers(); }) }, t("leftoverDelete")),
            ),
          )
        : [h("p", { class: "hint" }, t("leftoverNone"))]),
    );
  };
  await showLeftovers();

  mount(
    root,
    h("button", { class: "link", onclick: () => go("") }, `${backArrow()} ${t("library")}`),
    h("h2", {}, t("settings")),
    status,
    h("section", {}, h("h3", {}, t("interfaceTitle")), ...defs.filter((d) => interfaceKeys.includes(d.key)).map(control)),
    h("section", {}, h("h3", {}, t("learningTitle")), ...defs.filter((d) => !interfaceKeys.includes(d.key)).map(control)),
    h(
      "section",
      {},
      h("h3", {}, t("backupTitle")),
      h("p", { class: "hint" }, t("backupHint")),
      h(
        "div",
        { class: "row" },
        h("button", { class: "primary", onclick: async () => saved(await saveFile(`acorn-backup-${stamp()}.json`, "application/json", await cmd<string>("backup.export"))) }, t("exportJson")),
        h("button", { onclick: async () => saved(await saveFile(`acorn-history-${stamp()}.csv`, "text/csv", await cmd<string>("backup.export_csv"))) }, t("exportCsv")),
        h("button", { onclick: async () => saved(await saveFile(`acorn-progress-${stamp()}.sqlite`, "application/vnd.sqlite3", databaseBytes())) }, t("exportDb")),
      ),
      h("div", { class: "row" }, h("button", { onclick: pick("merge") }, t("importMerge")), h("button", { onclick: pick("replace") }, t("importReplace"))),
      file,
    ),
    h("section", {}, h("h3", {}, t("leftoverTitle")), leftovers),
  );
}
