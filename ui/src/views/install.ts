// "Install / Add course": the discs that came with the app and are not installed
// yet, the downloadable course list, plus a file chooser (zipped .acornbundle) and a folder chooser. A good
// install returns to the library; a bad one stays here and says why.

import { h, mount } from "../dom";
import {
  hasNativeFolderPicker,
  installFromFileList,
  installFromPickedFolder,
  installFromTray,
  readTray,
  setLastReport,
  type DiscOutcome,
  type PickResult,
} from "../install";
import { backArrow, t, type Key } from "../i18n";
import { downloadDisc, fetchCatalog, stateOf, type CatalogEntry } from "../catalog";
import { go } from "../router";
import { listDiscs } from "../store";
import type { Report } from "../types";

export async function installView(root: HTMLElement): Promise<void> {
  const [discs, tray] = await Promise.all([listDiscs(), readTray()]);
  const installedVersions = new Map(discs.map((d) => [d.id, d.disc.content_version]));
  const status = h("div", { class: "status", role: "status" });
  const busy = (msg: string) => status.replaceChildren(h("p", {}, msg));
  const showError = (msg: string) => status.replaceChildren(h("div", { class: "error" }, h("p", {}, msg)));
  const done = (r: Report) => {
    if (r.ok) {
      setLastReport(r);
      go("");
      return;
    }
    status.replaceChildren(
      h("div", { class: "error" }, h("p", {}, t("verifyFailed")), h("ul", {}, ...r.errors.slice(0, 12).map((e) => h("li", {}, e)))),
    );
  };

  const statusWord: Record<DiscOutcome["status"], Key> = { installed: "resultInstalled", updated: "resultUpdated", skipped: "resultSkipped", failed: "resultFailed" };
  /** What a pick did: one disc goes back to the library (or shows why it failed); several get a per-disc summary. */
  const handle = (r: PickResult) => {
    if (r.discs.length === 0) {
      const seen = r.ignored.slice(0, 5).join(", ");
      return showError(`${t("noDiscsFound")}${seen ? ` ${t("ignoredFiles")} ${seen}` : ""}`);
    }
    if (r.discs.length === 1) {
      const d = r.discs[0];
      return done(d.report ?? { ok: false, errors: [d.reason ?? "not installed"], warnings: [] });
    }
    const count = (s: DiscOutcome["status"]) => r.discs.filter((d) => d.status === s).length;
    const failed = count("failed");
    status.replaceChildren(
      h("div", { class: failed ? "error" : "ok-box", "data-bulk": "" },
        h("h3", {}, t("resultsTitle")),
        h("p", { class: "bulk-counts" }, `${count("installed")} ${t("resultInstalled")} · ${count("updated")} ${t("resultUpdated")} · ${count("skipped")} ${t("resultSkipped")} · ${failed} ${t("resultFailed")}`),
        h("ul", { class: "bulk-list" }, ...r.discs.map((d) =>
          h("li", { class: `bulk-${d.status}`, "data-status": d.status },
            h("strong", {}, d.id ?? d.label), " ", h("span", { class: "meta" }, [t(statusWord[d.status]), d.version ? `v${d.version}` : "", d.reason ?? ""].filter(Boolean).join(" · ")),
          ))),
        r.ignored.length ? h("p", { class: "hint" }, `${t("ignoredFiles")} ${r.ignored.join(", ")}`) : "",
        h("p", {}, h("a", { href: "#/", id: "bulk-library" }, `${t("library")} →`)),
      ),
    );
  };

  // not installed yet, or installed at another version (an update keeps the progress)
  const isUpdate = (e: (typeof tray)[number]): boolean => e.id !== undefined && installedVersions.has(e.id);
  const todo = tray.filter((e) => !isUpdate(e) || (e.content_version !== undefined && installedVersions.get(e.id ?? "") !== e.content_version));
  const items = todo.map((e) => {
    const label = isUpdate(e) ? `${t("update")} → ${e.content_version}` : t("install");
    const btn = h("button", { class: "primary" }, label);
    btn.addEventListener("click", async () => {
      btn.setAttribute("disabled", "");
      done(await installFromTray(e, (n, total) => (btn.textContent = `${t("installing")} ${n}/${total}`)));
      btn.removeAttribute("disabled");
      btn.textContent = label;
    });
    return h("li", {}, h("span", { class: "mono" }, e.dir), " ", btn);
  });

  // The real file input does the work; the visible button opens it (the Android host answers its chooser).
  const file = h("input", { type: "file", multiple: true, hidden: true, accept: ".acornbundle,.zip,application/zip,application/octet-stream" });
  file.addEventListener("change", async () => {
    if (!file.files || file.files.length === 0) return;
    busy(t("installing"));
    try {
      handle(await installFromFileList(file.files, busy));
    } catch (e) {
      showError(String(e instanceof Error ? e.message : e));
    }
    file.value = "";
  });
  const folder = h("input", { type: "file", multiple: true, hidden: true, webkitdirectory: true });
  folder.addEventListener("change", async () => {
    if (!folder.files || folder.files.length === 0) return;
    busy(t("installing"));
    try {
      handle(await installFromFileList(folder.files, busy));
    } catch (e) {
      showError(String(e instanceof Error ? e.message : e));
    }
    folder.value = "";
  });
  const chooseFolder = () => {
    if (!hasNativeFolderPicker()) return folder.click();
    window.__acornPicked = async (r) => {
      busy(t("installing"));
      try {
        handle(await installFromPickedFolder(r, busy));
      } catch (e) {
        showError(String(e instanceof Error ? e.message : e));
      }
    };
    try {
      window.AcornHost?.pickFolder();
    } catch (e) {
      showError(`${t("pickerFailed")} ${String(e instanceof Error ? e.message : e)}`);
    }
  };

  // The download list: loaded when the screen opens (one small request), shown without blocking the rest.
  const catalogBox = h("section", { id: "catalog" });
  const mb = (n: number): string => `${(n / 1_048_576).toFixed(1)} MB`;
  const renderCatalog = (entries: CatalogEntry[]) => {
    if (entries.length === 0) return catalogBox.replaceChildren(h("h3", {}, t("downloadCourses")), h("p", { class: "hint" }, t("downloadNothing")));
    const buttons: HTMLButtonElement[] = [];
    const lock = (on: boolean) => buttons.forEach((b) => (on ? b.setAttribute("disabled", "") : b.removeAttribute("disabled")));
    const wanted = () => entries.filter((e) => stateOf(e, installedVersions) !== "installed");
    const rows = entries.map((e) => {
      const state = stateOf(e, installedVersions);
      const meta = h("span", { class: "meta" }, ` v${e.content_version} · ${mb(e.bytes)}`);
      const li = h("li", { "data-catalog-id": e.id, "data-state": state }, h("strong", {}, e.title ?? e.id), meta, " ");
      if (state === "installed") {
        li.append(h("span", { class: "ok" }, `✓ ${t("downloadedState")}`));
        return li;
      }
      const label = state === "update" ? `${t("update")} → ${e.content_version}` : t("download");
      const btn = h("button", { class: "primary", "data-download": e.id }, label) as HTMLButtonElement;
      buttons.push(btn);
      btn.addEventListener("click", async () => {
        lock(true);
        btn.textContent = t("downloading");
        busy(t("downloading"));
        const d = await downloadDisc(e, busy);
        lock(false);
        btn.textContent = label;
        handle({ discs: [d], ignored: [] });
      });
      li.append(btn);
      return li;
    });
    const all = h("button", { id: "download-all" }, `${t("downloadAll")} (${wanted().length})`) as HTMLButtonElement;
    if (wanted().length === 0) all.setAttribute("disabled", "");
    else buttons.push(all);
    all.addEventListener("click", async () => {
      lock(true);
      const todo2 = wanted();
      const discs: DiscOutcome[] = [];
      for (const [i, e] of todo2.entries()) {
        busy(`${t("downloading")} ${i + 1}/${todo2.length} ${e.title ?? e.id}`);
        discs.push(await downloadDisc(e));
      }
      lock(false);
      handle({ discs, ignored: [] });
    });
    catalogBox.replaceChildren(h("h3", {}, t("downloadCourses")), h("p", { class: "hint" }, t("downloadHint")), all, h("ul", { class: "catalog" }, ...rows));
  };
  const loadCatalog = () => {
    catalogBox.replaceChildren(h("h3", {}, t("downloadCourses")), h("p", { class: "hint" }, t("downloadLoading")));
    fetchCatalog().then(renderCatalog, (e) => {
      const retry = h("button", { id: "catalog-retry", onclick: loadCatalog }, t("downloadRetry"));
      catalogBox.replaceChildren(h("h3", {}, t("downloadCourses")), h("p", { class: "hint" }, `${t("downloadListFailed")} ${String(e instanceof Error ? e.message : e)}`), retry);
    });
  };
  loadCatalog();

  mount(
    root,
    h("p", {}, h("a", { href: "#/" }, `${backArrow()} ${t("library")}`)),
    h("h2", {}, t("addCourseTitle")),
    status,
    items.length
      ? h("section", {}, h("h3", {}, t("tray")), h("ul", { class: "tray" }, ...items))
      : h("p", { class: "hint" }, t("nothingToInstall")),
    catalogBox,
    h(
      "section",
      {},
      h("h3", {}, t("installFile")),
      h("p", { class: "hint" }, t("installFileHint")),
      h("button", { id: "choose-files", onclick: () => file.click() }, t("chooseFiles")),
      file,
    ),
    h(
      "section",
      {},
      h("h3", {}, t("installFolder")),
      h("p", { class: "hint" }, t("installFolderHint")),
      h("button", { id: "choose-folder", onclick: chooseFolder }, t("chooseFolder")),
      folder,
    ),
  );
}
