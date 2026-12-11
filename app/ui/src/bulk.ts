// Finding course discs in whatever the learner picked.
//
// A pick can be one disc (a zipped .acornbundle, or a .acornbundle folder) or many: a zip of disc zips, a zip of disc
// folders, a zip with one wrapping folder, a parent folder holding discs or disc zips, or several files chosen at once.
// `discover` turns the pick into a list of separate discs, each verified on its own later. Files that are not part of a
// disc (SHA256SUMS, index.json, notes) are not discs: the checksum lists are used to check the zips next to them.

export interface Source {
  path: string;
  read(): Promise<Uint8Array>;
}

export interface Candidate {
  /** Short name for the summary: the disc's folder or zip name. */
  label: string;
  /** Where it was found (an outer zip or folder), for messages. */
  origin: string;
  /** The disc's own files, paths relative to the disc root. Empty when `problem` is set. */
  files: Source[];
  /** Set when this pick cannot be installed at all (damaged zip, checksum mismatch, nothing inside). */
  problem?: string;
}

export interface Found {
  candidates: Candidate[];
  /** Files that belong to no disc and were left alone (checksum lists, notes, junk). */
  ignored: string[];
}

const MAX_DEPTH = 3;

const norm = (p: string): string => p.replace(/\\/g, "/").replace(/^(\.\/)+/, "").replace(/^\/+/, "");
const base = (p: string): string => p.slice(p.lastIndexOf("/") + 1);
const dirOf = (p: string): string => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "");
const isJunk = (p: string): boolean => p.split("/").some((s) => s === "__MACOSX" || s === ".DS_Store" || s === "Thumbs.db");
const isArchive = (p: string): boolean => /\.(zip|acornbundle)$/i.test(p);
const stem = (name: string): string => name.replace(/\.zip$/i, "").replace(/\.acornbundle$/i, "");

export interface ZipEntry {
  name: string;
  read(): Promise<Uint8Array>;
}

/** The entries of a zip (stored or deflated, no zip64); each entry is unpacked only when read. */
export function openZip(buf: Uint8Array): ZipEntry[] {
  const dv = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
  let eocd = -1;
  for (let i = buf.length - 22; i >= Math.max(0, buf.length - 22 - 65535); i--) {
    if (dv.getUint32(i, true) === 0x06054b50) {
      eocd = i;
      break;
    }
  }
  if (eocd < 0) throw new Error("not a zip file");
  const count = dv.getUint16(eocd + 10, true);
  let p = dv.getUint32(eocd + 16, true);
  if (count === 0xffff || p === 0xffffffff) throw new Error("zip64 archives are not supported");
  const dec = new TextDecoder();
  const out: ZipEntry[] = [];
  for (let n = 0; n < count; n++) {
    if (dv.getUint32(p, true) !== 0x02014b50) throw new Error("damaged zip directory");
    const flags = dv.getUint16(p + 8, true);
    const method = dv.getUint16(p + 10, true);
    const csize = dv.getUint32(p + 20, true);
    const nameLen = dv.getUint16(p + 28, true);
    const extraLen = dv.getUint16(p + 30, true);
    const commentLen = dv.getUint16(p + 32, true);
    const local = dv.getUint32(p + 42, true);
    const name = dec.decode(buf.subarray(p + 46, p + 46 + nameLen));
    p += 46 + nameLen + extraLen + commentLen;
    if (name.endsWith("/")) continue;
    if (flags & 1) throw new Error("encrypted zip entries are not supported");
    if (name.split(/[\\/]/).some((seg) => seg === "..")) throw new Error(`unsafe path in zip: ${name}`);
    const start = local + 30 + dv.getUint16(local + 26, true) + dv.getUint16(local + 28, true);
    out.push({
      name,
      async read() {
        const raw = buf.subarray(start, start + csize);
        if (method === 0) return raw.slice();
        if (method === 8) {
          const body = new Blob([raw.slice()]).stream().pipeThrough(new DecompressionStream("deflate-raw"));
          return new Uint8Array(await new Response(body).arrayBuffer());
        }
        throw new Error(`zip entry ${name} uses an unsupported method (${method})`);
      },
    });
  }
  return out;
}

export async function sha256Hex(bytes: Uint8Array): Promise<string | null> {
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) return null;
  const d = new Uint8Array(await subtle.digest("SHA-256", bytes.slice()));
  return [...d].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** Expected sha256 per file path, from SHA256SUMS and index.json files among `plain`. */
async function expectedHashes(plain: Source[]): Promise<Map<string, string>> {
  const out = new Map<string, string>();
  for (const s of plain) {
    const name = base(s.path);
    const dir = dirOf(s.path);
    const at = (f: string): string => (dir ? `${dir}/${f}` : f);
    try {
      if (name === "SHA256SUMS") {
        for (const line of new TextDecoder().decode(await s.read()).split(/\r?\n/)) {
          const m = /^([0-9a-fA-F]{64})\s+\*?(.+?)\s*$/.exec(line);
          if (m) out.set(at(norm(m[2])), m[1].toLowerCase());
        }
      } else if (name === "index.json") {
        const j = JSON.parse(new TextDecoder().decode(await s.read())) as { discs?: { file?: string; sha256?: string }[] };
        for (const d of j.discs ?? []) if (d.file && d.sha256 && /^[0-9a-fA-F]{64}$/.test(d.sha256)) out.set(at(norm(d.file)), d.sha256.toLowerCase());
      }
    } catch {
      // a checksum list we cannot read is simply not used
    }
  }
  return out;
}

/** Shallowest directories that hold a manifest.json ("" means the top). */
function discRoots(paths: string[]): string[] {
  const dirs = [...new Set(paths.filter((p) => base(p) === "manifest.json").map(dirOf))];
  dirs.sort((a, b) => (a === "" ? -1 : b === "" ? 1 : a.split("/").length - b.split("/").length));
  const roots: string[] = [];
  for (const d of dirs) if (!roots.some((r) => r === "" || d === r || d.startsWith(`${r}/`))) roots.push(d);
  return roots;
}

async function walk(sources: Source[], origin: string, rootLabel: string, depth: number, out: Found): Promise<void> {
  const all = sources.map((s) => ({ ...s, path: norm(s.path) })).filter((s) => s.path && !isJunk(s.path));
  const roots = discRoots(all.filter((s) => !isArchive(s.path)).map((s) => s.path));
  const used = new Set<string>();
  for (const r of roots) {
    const prefix = r === "" ? "" : `${r}/`;
    // everything under a disc root is that disc's file, even a resource that happens to be named *.zip
    const files = all.filter((s) => s.path.startsWith(prefix)).map((s) => ({ path: s.path.slice(prefix.length), read: s.read }));
    files.forEach((f) => used.add(prefix + f.path));
    out.candidates.push({ label: r === "" ? rootLabel : stem(base(r)), origin, files });
  }
  const archives = all.filter((s) => isArchive(s.path) && !used.has(s.path));
  const plain = all.filter((s) => !isArchive(s.path));
  const hashes = archives.length ? await expectedHashes(plain) : new Map<string, string>();
  for (const s of plain) if (!used.has(s.path)) out.ignored.push(s.path);
  for (const a of archives) {
    const name = base(a.path);
    const label = stem(name);
    const problem = (msg: string): void => void out.candidates.push({ label, origin, files: [], problem: msg });
    if (depth >= MAX_DEPTH) {
      problem("zips are nested too deeply");
      continue;
    }
    try {
      const bytes = await a.read();
      const want = hashes.get(a.path);
      if (want) {
        const got = await sha256Hex(bytes);
        if (got && got !== want) {
          problem("the file does not match its checksum in SHA256SUMS / index.json (damaged or changed)");
          continue;
        }
      }
      const inner: Source[] = openZip(bytes).map((e) => ({ path: e.name, read: () => e.read() }));
      const before = out.candidates.length;
      await walk(inner, a.path, label, depth + 1, out);
      if (out.candidates.length === before) problem("no course disc was found inside this zip");
    } catch (e) {
      problem(`could not be opened as a zip: ${e instanceof Error ? e.message : String(e)}`);
    }
  }
}

/** Split a pick into the discs it holds. Nothing is verified or installed here. */
export async function discover(sources: Source[], rootLabel = "disc"): Promise<Found> {
  const out: Found = { candidates: [], ignored: [] };
  await walk(sources, "", rootLabel, 0, out);
  return out;
}

/** Read one candidate's files into a map (paths relative to the disc root). */
export async function loadCandidate(c: Candidate): Promise<Map<string, Uint8Array>> {
  const files = new Map<string, Uint8Array>();
  for (const f of c.files) files.set(f.path, await f.read());
  return files;
}
