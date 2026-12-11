// Installing discs: from the tray that ships with a build, or from a folder.
// The tray is just files next to the app (tray/index.json lists them); the
// app never knows in advance which courses are in it.

import { reconcileCourse, verifyFiles } from "./core";
import { discover, loadCandidate, openZip, type Candidate, type Source } from "./bulk";
import { listDiscs, saveDisc } from "./store";
import type { InstalledDisc, Report } from "./types";

export interface TrayEntry {
  dir: string;
  /** Disc id from the manifest (a hint for the library; verification decides). */
  id?: string;
  /** Version of the disc in the tray (a hint, so the install screen can offer an update). */
  content_version?: string;
  files: string[];
  bytes?: number;
}

export async function readTray(): Promise<TrayEntry[]> {
  try {
    const r = await fetch("tray/index.json", { cache: "no-store" });
    if (!r.ok) return [];
    const j = (await r.json()) as { discs?: TrayEntry[] };
    return j.discs ?? [];
  } catch {
    return [];
  }
}

async function finish(files: Map<string, Uint8Array>, source: string): Promise<Report> {
  const { report, files: clean } = verifyFiles(files);
  if (!report.ok || !report.disc) return report;
  const entry: InstalledDisc = {
    id: report.disc.id,
    disc: report.disc,
    installed_at: Date.now(),
    paths: [...clean.keys()],
    source,
  };
  await saveDisc(entry, clean);
  // an update (or reinstall) keeps progress; the core sets aside what the new version dropped
  const course = clean.get("content/course.json");
  if (course) report.update = await reconcileCourse(report.disc, new TextDecoder().decode(course));
  return report;
}

export async function installFromTray(e: TrayEntry, progress?: (done: number, total: number) => void): Promise<Report> {
  const files = new Map<string, Uint8Array>();
  let n = 0;
  for (const f of e.files) {
    const r = await fetch(`tray/${e.dir}/${f}`);
    if (!r.ok) return { ok: false, errors: [`could not read ${f} (${r.status})`], warnings: [] };
    files.set(f, new Uint8Array(await r.arrayBuffer()));
    progress?.(++n, e.files.length);
  }
  return finish(files, `tray:${e.dir}`);
}


/** The result of the last install, shown once on the library screen. */
let lastReport: Report | undefined;
export const setLastReport = (r: Report): void => void (lastReport = r);
export function takeLastReport(): Report | undefined {
  const r = lastReport;
  lastReport = undefined;
  return r;
}

/** Read a zip (stored or deflated entries, no zip64) into a path -> bytes map. */
export async function unzip(buf: Uint8Array): Promise<Map<string, Uint8Array>> {
  const out = new Map<string, Uint8Array>();
  for (const e of openZip(buf)) out.set(e.name, await e.read());
  return out;
}

export type DiscStatus = "installed" | "updated" | "skipped" | "failed";

/** What happened to one disc of a pick. */
export interface DiscOutcome {
  label: string;
  origin: string;
  status: DiscStatus;
  id?: string;
  version?: string;
  /** The version that was installed before (updates, skips). */
  previous?: string;
  /** Why it was skipped or failed, in plain words. */
  reason?: string;
  report?: Report;
}

export interface PickResult {
  discs: DiscOutcome[];
  /** Files that belong to no disc and were left alone. */
  ignored: string[];
}

const manifestOf = async (c: Candidate): Promise<{ id?: string; content_version?: string }> => {
  const f = c.files.find((x) => x.path === "manifest.json");
  if (!f) return {};
  try {
    const m = JSON.parse(new TextDecoder().decode(await f.read())) as { id?: unknown; content_version?: unknown };
    return { id: typeof m.id === "string" ? m.id : undefined, content_version: typeof m.content_version === "string" ? m.content_version : undefined };
  } catch {
    return {};
  }
};

/**
 * Install every disc found in a pick, one at a time and each verified on its own. When the pick holds several discs,
 * one that is already installed at the same version is skipped; a pick of exactly one disc is always (re)installed.
 */
export async function installSources(sources: Source[], progress?: (msg: string) => void): Promise<PickResult> {
  const found = await discover(sources);
  const many = found.candidates.length > 1;
  const installed = new Map((await listDiscs()).map((d) => [d.id, d.disc.content_version]));
  const discs: DiscOutcome[] = [];
  let n = 0;
  for (const c of found.candidates) {
    n++;
    progress?.(`${n}/${found.candidates.length} ${c.label}`);
    const base = { label: c.label, origin: c.origin };
    if (c.problem) {
      discs.push({ ...base, status: "failed", reason: c.problem });
      continue;
    }
    try {
      const m = await manifestOf(c);
      if (many && m.id !== undefined && installed.get(m.id) === m.content_version) {
        discs.push({ ...base, status: "skipped", id: m.id, version: m.content_version, previous: m.content_version, reason: "already installed at this version" });
        continue;
      }
      const report = await finish(await loadCandidate(c), `file:${c.label}`);
      if (report.ok && report.disc) {
        const prev = installed.get(report.disc.id);
        installed.set(report.disc.id, report.disc.content_version);
        discs.push({ ...base, status: prev !== undefined && prev !== report.disc.content_version ? "updated" : "installed", id: report.disc.id, version: report.disc.content_version, previous: prev, report });
      } else {
        discs.push({ ...base, status: "failed", id: m.id, version: m.content_version, reason: report.errors.slice(0, 6).join("; ") || "verification failed", report });
      }
    } catch (e) {
      discs.push({ ...base, status: "failed", reason: String(e instanceof Error ? e.message : e) });
    }
  }
  return { discs, ignored: found.ignored };
}

/** Install from what the learner picked: zipped discs, a zip of discs, folders of discs, or loose disc files. */
export async function installFromFileList(list: FileList, progress?: (msg: string) => void): Promise<PickResult> {
  const sources: Source[] = Array.from(list).map((f) => ({
    path: (f as File & { webkitRelativePath?: string }).webkitRelativePath || f.name,
    read: async () => new Uint8Array(await f.arrayBuffer()),
  }));
  if (sources.length === 0) return { discs: [], ignored: [] };
  return installSources(sources, progress);
}

/** Android host only: the app's native folder picker serves the chosen files at picked/. */
interface PickedFolder {
  ok: boolean;
  error?: string;
  name?: string;
  files?: string[];
}
interface HostBridge {
  pickFolder(): void;
}
declare global {
  interface Window {
    AcornHost?: HostBridge;
    __acornPicked?: (r: PickedFolder) => void;
  }
}
export const hasNativeFolderPicker = (): boolean => typeof window.AcornHost?.pickFolder === "function";

export async function installFromPickedFolder(r: PickedFolder, progress?: (msg: string) => void): Promise<PickResult> {
  if (!r.ok || !r.files) throw new Error(r.error ?? "the folder could not be read");
  const sources: Source[] = r.files.map((f) => ({
    path: f,
    read: async () => {
      const res = await fetch(`picked/${f.split("/").map(encodeURIComponent).join("/")}`);
      if (!res.ok) throw new Error(`could not read ${f} (${res.status})`);
      return new Uint8Array(await res.arrayBuffer());
    },
  }));
  return installSources(sources, progress);
}
