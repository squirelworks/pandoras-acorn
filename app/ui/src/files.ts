// Saving a file for the learner: a normal download in browsers and the desktop
// shell; the Android host has no download manager for blob URLs, so it offers
// its own "save as" picker through window.AcornHost.saveFile.

declare global {
  interface Window {
    __acornSaved?: (r: { ok: boolean; error?: string }) => void;
  }
}

export interface HostSave {
  saveFile?(name: string, mime: string, base64: string): void;
}

function toBase64(bytes: Uint8Array): string {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

/** Resolves with an error message, or "" when the file was saved. */
export function saveFile(name: string, mime: string, data: Uint8Array | string): Promise<string> {
  const bytes = typeof data === "string" ? new TextEncoder().encode(data) : data;
  const host = (window as unknown as { AcornHost?: HostSave }).AcornHost;
  if (host?.saveFile) {
    return new Promise((ok) => {
      window.__acornSaved = (r) => ok(r.ok ? "" : (r.error ?? "not saved"));
      try {
        host.saveFile?.(name, mime, toBase64(bytes));
      } catch (e) {
        ok(String(e instanceof Error ? e.message : e));
      }
    });
  }
  const url = URL.createObjectURL(new Blob([bytes.slice()], { type: mime }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
  return Promise.resolve("");
}

export function readPicked(file: File): Promise<Uint8Array> {
  return file.arrayBuffer().then((b) => new Uint8Array(b));
}
