// The one course that ships inside the app (the build's tray holds exactly one disc).
//
// On the very first run the app installs it through installFromTray(), the same code path any other disc takes
// (verify, save, reconcile). Nothing about it is special afterwards: it is listed, updated, removed and
// reinstalled like every other course. A one-time marker keeps it from coming back after the learner removes it.
// Every other course arrives as a zipped .acornbundle the learner picks from the file chooser.

import { installFromTray, readTray, setLastReport } from "./install";
import { getKV, listDiscs, setKV } from "./store";

const SEEDED = "first_run_install_done";

/** Install the build's bundled course once. Returns true when it installed something. */
export async function installBundledOnFirstRun(): Promise<boolean> {
  if (await getKV(SEEDED)) return false;
  const tray = await readTray();
  if (tray.length === 0) return false; // a build without a bundled course (the PWA, a dev build)
  const have = new Set((await listDiscs()).map((d) => d.id));
  let installed = false;
  let allOk = true;
  for (const e of tray) {
    if (e.id !== undefined && have.has(e.id)) continue; // already there (an older build put it there)
    const report = await installFromTray(e);
    setLastReport(report);
    if (report.ok) installed = true;
    else allOk = false;
  }
  if (allOk) await setKV(SEEDED, "1");
  return installed;
}
