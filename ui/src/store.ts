// IndexedDB storage for installed discs, their files, and progress.

import type { InstalledDisc } from "./types";

const DB = "acorn";
const VERSION = 1;

function req<T>(r: IDBRequest<T>): Promise<T> {
  return new Promise((ok, bad) => {
    r.onsuccess = () => ok(r.result);
    r.onerror = () => bad(r.error);
  });
}

let dbp: Promise<IDBDatabase> | null = null;

function db(): Promise<IDBDatabase> {
  if (!dbp) {
    dbp = new Promise((ok, bad) => {
      const r = indexedDB.open(DB, VERSION);
      r.onupgradeneeded = () => {
        const d = r.result;
        if (!d.objectStoreNames.contains("discs")) d.createObjectStore("discs", { keyPath: "id" });
        if (!d.objectStoreNames.contains("files")) d.createObjectStore("files");
        if (!d.objectStoreNames.contains("kv")) d.createObjectStore("kv");
      };
      r.onsuccess = () => ok(r.result);
      r.onerror = () => bad(r.error);
    });
  }
  return dbp;
}

async function tx(stores: string[], mode: IDBTransactionMode): Promise<IDBTransaction> {
  return (await db()).transaction(stores, mode);
}

function done(t: IDBTransaction): Promise<void> {
  return new Promise((ok, bad) => {
    t.oncomplete = () => ok();
    t.onerror = () => bad(t.error);
    t.onabort = () => bad(t.error);
  });
}

export async function listDiscs(): Promise<InstalledDisc[]> {
  const t = await tx(["discs"], "readonly");
  const all = await req(t.objectStore("discs").getAll() as IDBRequest<InstalledDisc[]>);
  return all.sort((a, b) => a.installed_at - b.installed_at);
}

export async function getDisc(id: string): Promise<InstalledDisc | undefined> {
  const t = await tx(["discs"], "readonly");
  return req(t.objectStore("discs").get(id) as IDBRequest<InstalledDisc | undefined>);
}

export async function saveDisc(entry: InstalledDisc, files: Map<string, Uint8Array>): Promise<void> {
  await removeDisc(entry.id);
  const t = await tx(["discs", "files"], "readwrite");
  const fs = t.objectStore("files");
  for (const [path, bytes] of files) fs.put(bytes, `${entry.id}\n${path}`);
  t.objectStore("discs").put(entry);
  await done(t);
}

/** Remove a disc's files (progress is forgotten separately through the core). */
export async function removeDisc(id: string): Promise<void> {
  const existing = await getDisc(id);
  const t = await tx(["discs", "files"], "readwrite");
  for (const p of existing?.paths ?? []) t.objectStore("files").delete(`${id}\n${p}`);
  t.objectStore("discs").delete(id);
  await done(t);
}

export async function readFile(id: string, path: string): Promise<Uint8Array | undefined> {
  const t = await tx(["files"], "readonly");
  return req(t.objectStore("files").get(`${id}\n${path}`) as IDBRequest<Uint8Array | undefined>);
}

export async function readText(id: string, path: string): Promise<string | undefined> {
  const b = await readFile(id, path);
  return b ? new TextDecoder().decode(b) : undefined;
}

export async function getKV(key: string): Promise<string> {
  const t = await tx(["kv"], "readonly");
  return ((await req(t.objectStore("kv").get(key))) as string | undefined) ?? "";
}

export async function setKV(key: string, value: string): Promise<void> {
  const t = await tx(["kv"], "readwrite");
  t.objectStore("kv").put(value, key);
  await done(t);
}

export async function getBlob(key: string): Promise<Uint8Array | null> {
  const t = await tx(["kv"], "readonly");
  const v = (await req(t.objectStore("kv").get(`blob:${key}`))) as Uint8Array | undefined;
  return v && v.length ? v : null;
}

export async function setBlob(key: string, bytes: Uint8Array): Promise<void> {
  const t = await tx(["kv"], "readwrite");
  t.objectStore("kv").put(bytes, `blob:${key}`);
  await done(t);
}
