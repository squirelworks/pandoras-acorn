// The catalog's index.json: parsing and checking only (no network, no install), so it can be unit-tested alone.

export interface CatalogEntry {
  /** Relative name of the zip under the base. */
  file: string;
  id: string;
  content_version: string;
  bytes: number;
  sha256: string;
  title?: string;
}

/** A relative, plain file name: no scheme, no leading slash, no dot segments, no backslashes. */
const safeRelative = (f: string): boolean => f.length > 0 && !/^[a-z][a-z0-9+.-]*:/i.test(f) && !f.startsWith("/") && !f.includes("\\") && !f.split("/").some((s) => s === ".." || s === "." || s === "");

export function parseCatalog(json: unknown): CatalogEntry[] {
  const j = json as { discs?: unknown } | null;
  if (!j || !Array.isArray(j.discs)) throw new Error("the course list is not in the expected format");
  const out: CatalogEntry[] = [];
  for (const raw of j.discs as Record<string, unknown>[]) {
    const { file, id, content_version: v, bytes, sha256, title } = raw ?? {};
    if (typeof file !== "string" || !safeRelative(file) || typeof id !== "string" || typeof v !== "string") continue;
    if (typeof bytes !== "number" || !Number.isFinite(bytes) || bytes <= 0) continue;
    if (typeof sha256 !== "string" || !/^[0-9a-f]{64}$/i.test(sha256)) continue;
    out.push({ file, id, content_version: v, bytes, sha256: sha256.toLowerCase(), title: typeof title === "string" ? title : undefined });
  }
  return out;
}

/** How a catalog entry stands against what is installed. */
export type CatalogState = "new" | "installed" | "update";
export function stateOf(e: CatalogEntry, installed: Map<string, string>): CatalogState {
  const v = installed.get(e.id);
  return v === undefined ? "new" : v === e.content_version ? "installed" : "update";
}
