import { coreVersion, discardDatabase, loadCore, loadSettings, openEngine, settings } from "./core";
import { installBundledOnFirstRun } from "./bundled";
import { ask, h, mount } from "./dom";
import { setUiLanguage, t } from "./i18n";
import { current } from "./router";
import { courseView } from "./views/course";
import { installView } from "./views/install";
import { libraryView } from "./views/library";
import { creditsView } from "./views/credits";
import { licencesView, noticesView } from "./views/notices";
import { unitExtrasView } from "./views/extras";
import { statsView } from "./views/stats";
import { settingsView } from "./views/settings";
import { playerView, reviewView } from "./views/player";

const root = document.getElementById("app") as HTMLElement;

async function route(): Promise<void> {
  const [view, a, b] = current();
  try {
    switch (view) {
      case "disc":
        return await courseView(root, a);
      case "unit":
        return await unitExtrasView(root, a, b);
      case "stats":
        return await statsView(root, a);
      case "credits":
        return await creditsView(root, a);
      case "settings":
        return await settingsView(root);
      case "install":
        return await installView(root);
      case "notices":
        return await noticesView(root, a);
      case "licences":
        return await licencesView(root, a);
      case "review":
        return await reviewView(root, a, undefined, b === "practise", b?.startsWith("unit~") ? b.slice(5) : undefined);
      case "play":
        return await playerView(root, a, b);
      default:
        return await libraryView(root);
    }
  } catch (e) {
    mount(root, h("div", { class: "error" }, h("p", {}, String(e instanceof Error ? e.message : e))), h("a", { href: "#/" }, t("library")));
  }
}

async function start(): Promise<void> {
  await loadCore();
  setUiLanguage();
  document.title = t("appName");
  const brand = document.querySelector(".brand");
  if (brand) brand.textContent = t("appName");
  try {
    await openEngine();
  } catch (e) {
    const q = h("div", {});
    mount(
      root,
      h("div", { class: "error" }, h("p", {}, `${t("dbProblem")} ${String(e instanceof Error ? e.message : e)}`)),
      h("button", { onclick: () => ask(q, t("startFreshConfirm"), t("startFresh"), t("cancel"), async () => { await discardDatabase(); location.reload(); }) }, t("startFresh")),
      q,
    );
    return;
  }
  await loadSettings();
  setUiLanguage(settings.ui_language);
  const brand2 = document.querySelector(".brand");
  if (brand2) brand2.textContent = t("appName");
  const ver = document.getElementById("core-version");
  if (ver) ver.textContent = coreVersion();
  window.addEventListener("hashchange", () => void route());
  await installBundledOnFirstRun().catch(() => false);
  await route();
  if ("serviceWorker" in navigator && location.protocol === "https:" && !navigator.userAgent.includes("AcornHost")) {
    navigator.serviceWorker.register("sw.js").catch(() => undefined);
  }
}

void start();
