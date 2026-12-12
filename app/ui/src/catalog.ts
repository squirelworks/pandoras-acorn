// The course download catalog: a list of public discs kept as plain files in a data repo.
//
// One base address plus the relative names listed in index.json. The learner taps Download; the zip is fetched, its size
// and sha256 are checked against the catalog, and then it goes through exactly the same install as a file pick
// (`installSources`: each disc verified against its own manifest hashes). The list (one small file) is read when the Add a course screen opens; a disc is fetched only when the learner taps Download.

import { sha256Hex, type Source } from "./bulk";
import { installSources, type DiscOutcome } from "./install";
import { parseCatalog, type CatalogEntry } from "./catalogIndex";

export { parseCatalog, stateOf, type CatalogEntry, type CatalogState } from "./catalogIndex";

/** Where the catalog lives. index.json and every disc are read relative to this. */
export const CATALOG_BASE = "https://raw.githubusercontent.com/squirelworks/pandoras-acorn-data/main/v0/";

declare global {
  interface Window {
    /** Tests point the catalog at a local fixture. */
    __acornCatalogBase?: string;
  }
}

export const catalogBase = (): string => {
  const b = window.__acornCatalogBase ?? CATALOG_BASE;
  return b.endsWith("/") ? b : `${b}/`;
};

const urlOf = (file: string): string => catalogBase() + file.split("/").map(encodeURIComponent).join("/");

export async function fetchCatalog(): Promise<CatalogEntry[]> {
  const res = await fetch(`${catalogBase()}index.json`, { cache: "no-cache" });
  if (!res.ok) throw new Error(`the course list could not be loaded (${res.status})`);
  return parseCatalog(await res.json());
}

/** Fetch one disc zip, check it against the catalog, install it like any picked file. */
export async function downloadDisc(e: CatalogEntry, progress?: (msg: string) => void): Promise<DiscOutcome> {
  const label = e.title ?? e.id;
  const failed = (reason: string): DiscOutcome => ({ label, origin: "download", status: "failed", id: e.id, version: e.content_version, reason });
  let bytes: Uint8Array;
  try {
    progress?.(label);
    const res = await fetch(urlOf(e.file));
    if (!res.ok) return failed(`download failed (${res.status})`);
    bytes = new Uint8Array(await res.arrayBuffer());
  } catch (err) {
    return failed(`download failed: ${String(err instanceof Error ? err.message : err)}`);
  }
  if (bytes.length !== e.bytes) return failed(`wrong size (${bytes.length} bytes, expected ${e.bytes})`);
  const got = await sha256Hex(bytes);
  if (got !== null && got !== e.sha256) return failed("checksum does not match the course list");
  const src: Source = { path: e.file, read: async () => bytes };
  const r = await installSources([src]);
  const d = r.discs[0];
  if (!d) return failed("no course disc found in the download");
  if (d.id !== undefined && d.id !== e.id) return { ...d, status: "failed", reason: `the file holds ${d.id}, not ${e.id}` };
  return d;
}
