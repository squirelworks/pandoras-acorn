// The catalog index (ui/src/catalogIndex.ts): only well-formed, relative entries are accepted.
import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createRequire } from "node:module";

const here = new URL(".", import.meta.url).pathname;
const esbuild = createRequire(join(here, "../package.json"))("esbuild");
const tmp = mkdtempSync(join(tmpdir(), "acorn-cat-"));
process.on("exit", () => rmSync(tmp, { recursive: true, force: true }));
await esbuild.build({ entryPoints: [join(here, "../src/catalogIndex.ts")], bundle: true, format: "esm", platform: "node", outfile: join(tmp, "c.mjs"), logLevel: "silent" });
const { parseCatalog, stateOf } = await import(join(tmp, "c.mjs"));

const sha = "a".repeat(64);
const e = (over = {}) => ({ file: "a.acornbundle.zip", id: "a", content_version: "1.0.0", bytes: 10, sha256: sha, title: "A", ...over });

test("good entries are kept, bad ones are dropped", () => {
  const got = parseCatalog({ schema: "acorn-discs/1", discs: [e(), e({ file: "https://evil.example/x.zip" }), e({ file: "../x.zip" }), e({ file: "/abs.zip" }), e({ file: "a\\b.zip" }), e({ file: "sub/ok.zip", id: "b" }), e({ sha256: "zz" }), e({ bytes: 0 }), e({ id: 3 }), null]
  });
  assert.deepEqual(got.map((x) => x.file), ["a.acornbundle.zip", "sub/ok.zip"]);
  assert.throws(() => parseCatalog({}), /expected format/);
  assert.throws(() => parseCatalog(null), /expected format/);
});

test("state compares the installed version", () => {
  const inst = new Map([["a", "1.0.0"], ["b", "0.9.0"]]);
  assert.equal(stateOf(e(), inst), "installed");
  assert.equal(stateOf(e({ id: "b" }), inst), "update");
  assert.equal(stateOf(e({ id: "c" }), inst), "new");
});
