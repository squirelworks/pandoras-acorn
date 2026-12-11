#!/usr/bin/env node
// Build the web app (PWA and the Android host's assets).
//
//   node tools/build-web.mjs [--out ui/dist] [--disc path/to/x.acornbundle]... [--skip-wasm]
//
// The app ships with ONE bundled course: the single --disc folder is copied into <out>/tray/ and listed in
// tray/index.json, and the app installs it on first run through its normal install path. Every other course
// is a separate zip (tools/zip-discs.py) that the learner installs from the file chooser. More than one --disc,
// or a disc listed in the local tools/private-discs.local.txt, is refused so a build can never carry a tray or a private course.

import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const ui = join(repo, "ui");
const args = process.argv.slice(2);
let out = join(ui, "dist");
const discs = [];
let skipWasm = false;
for (let i = 0; i < args.length; i++) {
  if (args[i] === "--out") out = resolve(args[++i]);
  else if (args[i] === "--disc") discs.push(resolve(args[++i]));
  else if (args[i] === "--skip-wasm") skipWasm = true;
  else throw new Error(`unknown argument ${args[i]}`);
}

// SQLite (sqlite-wasm-rs) compiles C for wasm32: point cc at a wasm-capable C compiler
// (clang, or `zig cc` through tools/zigcc-wasm.sh). ACORN_WASM_CC / ACORN_WASM_AR override.
const wasmEnv = { ...process.env };
const wasmCc = process.env.ACORN_WASM_CC ?? (existsSync("/workspace/zig-tools/zigcc") ? "/workspace/zig-tools/zigcc" : "");
if (wasmCc) {
  wasmEnv.CC_wasm32_unknown_unknown = wasmCc;
  wasmEnv.AR_wasm32_unknown_unknown = process.env.ACORN_WASM_AR ?? (existsSync("/workspace/zig-tools/zigar") ? "/workspace/zig-tools/zigar" : "llvm-ar");
}
const run = (cmd, argv, cwd, env = process.env) => execFileSync(cmd, argv, { cwd, stdio: "inherit", env });
const home = process.env.HOME ?? "";
const bindgen = existsSync(join(home, ".cargo/bin/wasm-bindgen")) ? join(home, ".cargo/bin/wasm-bindgen") : "wasm-bindgen";

if (!skipWasm) {
  run("cargo", ["build", "--lib", "--release", "--target", "wasm32-unknown-unknown", "--features", "wasm"], join(repo, "core"), wasmEnv);
  run(bindgen, ["--target", "web", "--out-dir", join(ui, "pkg"), join(repo, "core/target/wasm32-unknown-unknown/release/acorn_core.wasm")], repo);
}

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
const esbuild = createRequire(join(ui, "package.json"))("esbuild");
await esbuild.build({
  entryPoints: [join(ui, "src/main.ts")],
  bundle: true,
  format: "esm",
  target: "es2020",
  outfile: join(out, "app.js"),
  sourcemap: false,
  minify: true,
  logLevel: "warning",
});
cpSync(join(ui, "static"), out, { recursive: true });
cpSync(join(ui, "pkg/acorn_core_bg.wasm"), join(out, "acorn_core_bg.wasm"));

function walk(dir) {
  const found = [];
  for (const name of readdirSync(dir).sort()) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) found.push(...walk(p));
    else found.push(p);
  }
  return found;
}

function privateIds() {
  const f = join(repo, "tools/private-discs.local.txt");
  if (!existsSync(f)) return [];
  return readFileSync(f, "utf8").split("\n").map((l) => l.split("#")[0].trim()).filter(Boolean);
}
const isPrivate = (id) => privateIds().some((p) => (p.endsWith("*") ? id.startsWith(p.slice(0, -1)) : id === p));
if (discs.length > 1) throw new Error(`${discs.length} --disc folders given: a build bundles exactly one course (ship the others as zips from tools/zip-discs.py)`);

const tray = [];
for (const d of discs) {
  if (!existsSync(join(d, "manifest.json"))) throw new Error(`${d} is not a directory-form .acornbundle`);
  const name = basename(d);
  const files = walk(d).map((p) => relative(d, p).split("\\").join("/"));
  const bytes = walk(d).reduce((n, p) => n + statSync(p).size, 0);
  const manifest = JSON.parse(readFileSync(join(d, "manifest.json"), "utf8"));
  if (isPrivate(manifest.id)) throw new Error(`${manifest.id} is private (tools/private-discs.local.txt) and cannot be bundled`);
  cpSync(d, join(out, "tray", name), { recursive: true });
  tray.push({ dir: name, id: manifest.id, content_version: manifest.content_version, files, bytes });
}
if (tray.length) writeFileSync(join(out, "tray", "index.json"), JSON.stringify({ schema: "acorn-tray/1", discs: tray }, null, 2) + "\n");
console.log(`web build: ${out} (${tray.length} bundled course)`);
