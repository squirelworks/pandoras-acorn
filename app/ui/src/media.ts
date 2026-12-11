// Media and fonts come from the installed disc's files.

import { readFile } from "./store";

const MIME: Record<string, string> = {
  opus: "audio/ogg; codecs=opus",
  ogg: "audio/ogg",
  mp3: "audio/mpeg",
  wav: "audio/wav",
  webp: "image/webp",
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  svg: "image/svg+xml",
  woff2: "font/woff2",
  ttf: "font/ttf",
  otf: "font/otf",
};

const urls = new Map<string, string>();

export async function mediaUrl(discId: string, path: string): Promise<string | undefined> {
  const key = `${discId}\n${path}`;
  const hit = urls.get(key);
  if (hit) return hit;
  const bytes = await readFile(discId, path);
  if (!bytes) return undefined;
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: MIME[ext] ?? "application/octet-stream" }));
  urls.set(key, url);
  return url;
}

const loadedFonts = new Map<string, string>();
const registered = new Set<string>();

interface FontEntry {
  file?: string;
  family?: string;
  scripts?: string[];
}

/** Register the disc's font chain and return a CSS font-family value.
 * Fonts that declare `script` among the scripts they serve come first. */
export async function discFontFamily(discId: string, profile: { font_chain?: FontEntry[] }, script = ""): Promise<string> {
  const key = `${discId}\n${script}`;
  const cached = loadedFonts.get(key);
  if (cached !== undefined) return cached;
  const families: string[] = [];
  const chain = [...(profile.font_chain ?? [])];
  if (script) chain.sort((a, b) => Number(!(a.scripts ?? []).includes(script)) - Number(!(b.scripts ?? []).includes(script)));
  for (const f of chain) {
    if (!f.file) continue;
    const bytes = await readFile(discId, f.file);
    if (!bytes) continue;
    const name = `acorn-disc-${discId.replace(/[^A-Za-z0-9_-]/g, "_")}-${f.file.replace(/[^A-Za-z0-9]/g, "").slice(-16)}`;
    if (registered.has(name)) {
      families.push(`"${name}"`);
      continue;
    }
    try {
      const face = new FontFace(name, bytes.slice().buffer as ArrayBuffer);
      await face.load();
      document.fonts.add(face);
      registered.add(name);
      families.push(`"${name}"`);
    } catch {
      // a font that fails to load falls through to the next in the chain
    }
  }
  const value = [...families, "system-ui", '"Noto Sans CJK JP"', '"Noto Sans CJK KR"', '"Noto Sans CJK SC"',
    '"Noto Sans JP"', '"Noto Sans KR"', '"Noto Sans SC"', '"Yu Gothic"', '"Malgun Gothic"',
    '"Microsoft YaHei"', '"PingFang SC"', '"Hiragino Sans"', '"Apple SD Gothic Neo"', "sans-serif"].join(", ");
  loadedFonts.set(key, value);
  return value;
}
