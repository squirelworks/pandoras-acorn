// Finding discs in a pick (ui/src/bulk.ts): zip of zips, zip of folders, wrapped zips, parent folders, loose picks.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, statSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, relative } from "node:path";
import { createRequire } from "node:module";

const here = new URL(".", import.meta.url).pathname;
const esbuild = createRequire(join(here, "../package.json"))("esbuild");
const tmp = mkdtempSync(join(tmpdir(), "acorn-bulk-"));
process.on("exit", () => rmSync(tmp, { recursive: true, force: true }));
await esbuild.build({ entryPoints: [join(here, "../src/bulk.ts")], bundle: true, format: "esm", platform: "node", outfile: join(tmp, "bulk.mjs"), logLevel: "silent" });
const { discover, loadCandidate } = await import(join(tmp, "bulk.mjs"));

function disc(root, id) {
  mkdirSync(join(root, "content"), { recursive: true });
  writeFileSync(join(root, "manifest.json"), JSON.stringify({ id, content_version: "1.0.0" }));
  writeFileSync(join(root, "content/course.json"), "{}");
}
const zipDir = (dir, out) => execFileSync("python3", ["-c", "import zipfile,os,sys\nz=zipfile.ZipFile(sys.argv[2],'w',zipfile.ZIP_DEFLATED)\nfor d,_,fs in os.walk(sys.argv[1]):\n  [z.write(os.path.join(d,f),os.path.relpath(os.path.join(d,f),sys.argv[1])) for f in fs]\nz.close()", dir, out]);
const walkFiles = (root) => readdirSync(root, { recursive: true }).map((p) => join(root, p)).filter((p) => statSync(p).isFile());
const sourcesOf = (root, withRoot = true) => walkFiles(root).map((p) => ({ path: (withRoot ? `${root.split("/").pop()}/` : "") + relative(root, p), read: async () => new Uint8Array(readFileSync(p)) }));
const labels = (f) => f.candidates.filter((c) => !c.problem).map((c) => c.label).sort();

const d1 = join(tmp, "src/a.acornbundle"), d2 = join(tmp, "src/b.acornbundle");
disc(d1, "a"); disc(d2, "b");
zipDir(d1, join(tmp, "a.acornbundle.zip"));
zipDir(d2, join(tmp, "b.acornbundle.zip"));
const file = (p, path) => ({ path: path ?? p.split("/").pop(), read: async () => new Uint8Array(readFileSync(p)) });

test("one disc zip, one disc folder, and the folder's loose files", async () => {
  let f = await discover([file(join(tmp, "a.acornbundle.zip"))]);
  assert.deepEqual(labels(f), ["a"]);
  assert.deepEqual((await loadCandidate(f.candidates[0])).has("manifest.json"), true);
  f = await discover(sourcesOf(d1));
  assert.deepEqual(labels(f), ["a"]);
  f = await discover(sourcesOf(d1, false)); // loose files picked from inside the folder
  assert.equal(f.candidates.length, 1);
  assert.ok((await loadCandidate(f.candidates[0])).has("content/course.json"));
});

test("several zips picked at once, and a parent folder of zips (with checksum files)", async () => {
  let f = await discover([file(join(tmp, "a.acornbundle.zip")), file(join(tmp, "b.acornbundle.zip"))]);
  assert.deepEqual(labels(f), ["a", "b"]);
  const sha = (p) => createHash("sha256").update(readFileSync(p)).digest("hex");
  const sums = `${sha(join(tmp, "a.acornbundle.zip"))}  a.acornbundle.zip\n${sha(join(tmp, "b.acornbundle.zip"))}  b.acornbundle.zip\n`;
  const index = JSON.stringify({ discs: [{ file: "a.acornbundle.zip", sha256: sha(join(tmp, "a.acornbundle.zip")) }] });
  const enc = (s) => ({ read: async () => new TextEncoder().encode(s) });
  f = await discover([
    { path: "pack/a.acornbundle.zip", read: file(join(tmp, "a.acornbundle.zip")).read },
    { path: "pack/b.acornbundle.zip", read: file(join(tmp, "b.acornbundle.zip")).read },
    { path: "pack/SHA256SUMS", ...enc(sums) },
    { path: "pack/index.json", ...enc(index) },
    { path: "pack/notes.txt", ...enc("hi") },
  ]);
  assert.deepEqual(labels(f), ["a", "b"]);
  assert.deepEqual(f.ignored.sort(), ["pack/SHA256SUMS", "pack/index.json", "pack/notes.txt"]);
  // a zip whose checksum does not match its list is reported, not installed
  const bad = await discover([
    { path: "a.acornbundle.zip", read: file(join(tmp, "a.acornbundle.zip")).read },
    { path: "SHA256SUMS", ...enc(`${"0".repeat(64)}  a.acornbundle.zip\n`) },
  ]);
  assert.equal(bad.candidates.length, 1);
  assert.match(bad.candidates[0].problem, /checksum/);
});

test("a zip of disc zips, a zip of disc folders, and a zip with one wrapping folder", async () => {
  const outer = join(tmp, "outer");
  mkdirSync(outer);
  for (const n of ["a", "b"]) writeFileSync(join(outer, `${n}.acornbundle.zip`), readFileSync(join(tmp, `${n}.acornbundle.zip`)));
  writeFileSync(join(outer, "SHA256SUMS"), "x");
  writeFileSync(join(outer, "index.json"), "{}");
  zipDir(outer, join(tmp, "zip-of-zips.zip"));
  let f = await discover([file(join(tmp, "zip-of-zips.zip"))]);
  assert.deepEqual(labels(f), ["a", "b"]);
  assert.deepEqual(f.ignored.sort(), ["SHA256SUMS", "index.json"]);

  zipDir(join(tmp, "src"), join(tmp, "zip-of-folders.zip"));
  f = await discover([file(join(tmp, "zip-of-folders.zip"))]);
  assert.deepEqual(labels(f), ["a", "b"]);

  const wrap = join(tmp, "wrapper");
  mkdirSync(wrap);
  zipDir(join(tmp, "src"), join(wrap, "inner.zip")); // wrapper/inner.zip -> src folders
  const wrapped = join(tmp, "wrapped");
  mkdirSync(join(wrapped, "discs"), { recursive: true });
  for (const n of ["a", "b"]) writeFileSync(join(wrapped, "discs", `${n}.acornbundle.zip`), readFileSync(join(tmp, `${n}.acornbundle.zip`)));
  zipDir(wrapped, join(tmp, "wrapped.zip"));
  f = await discover([file(join(tmp, "wrapped.zip"))]);
  assert.deepEqual(labels(f), ["a", "b"]);

  // a single disc inside one wrapping folder
  const one = join(tmp, "one-wrap");
  mkdirSync(one);
  disc(join(one, "only-disc"), "only");
  zipDir(one, join(tmp, "one-wrap.zip"));
  f = await discover([file(join(tmp, "one-wrap.zip"))]);
  assert.deepEqual(labels(f), ["only-disc"]);
});

test("a parent folder holding disc folders and disc zips; junk and non-discs are reported", async () => {
  const parent = join(tmp, "parent");
  mkdirSync(parent);
  disc(join(parent, "c.acornbundle"), "c");
  writeFileSync(join(parent, "a.acornbundle.zip"), readFileSync(join(tmp, "a.acornbundle.zip")));
  writeFileSync(join(parent, "readme.txt"), "x");
  mkdirSync(join(parent, "__MACOSX"));
  writeFileSync(join(parent, "__MACOSX", "._a"), "x");
  const f = await discover(sourcesOf(parent));
  assert.deepEqual(labels(f), ["a", "c"]);
  assert.deepEqual(f.ignored, ["parent/readme.txt"]);
  // nothing usable
  const none = await discover([{ path: "notes.txt", read: async () => new TextEncoder().encode("x") }]);
  assert.equal(none.candidates.length, 0);
  const notzip = await discover([{ path: "broken.zip", read: async () => new TextEncoder().encode("not a zip") }]);
  assert.match(notzip.candidates[0].problem, /zip/);
});

test.after(() => rmSync(tmp, { recursive: true, force: true }));
