# Acorn app

A player for course discs (`.acornbundle`, produced by Pandora's Acorn). The
app knows no languages: every name, notice, font, sound and rule comes from
the installed disc.

Skeleton status: install and verify discs, library, must_display notices,
basic L1 lesson player (text, image, sound, typed answers), local progress.
See `docs/decisions.md`.

## Layout

| Path | What |
|------|------|
| `core/` | Rust core (`acorn-core`): verify discs, outline, lessons, checker, progress; WASM API; `acorn-verify` CLI |
| `ui/` | TypeScript web app (PWA) over the WASM core |
| `android/` | Debug Android host (WebView over the web build) |
| `desktop/` | Tauri 2 shell (scaffold, not built yet) |
| `tools/` | `build-web.mjs`, `build-apk.sh` |
| `tray/` | Local discs for builds (git-ignored) |

## Build and test

```sh
# core
cd core && cargo test
cargo run --bin acorn-verify -- path/to/course.acornbundle

# web (needs rustup target wasm32-unknown-unknown and wasm-bindgen 0.2.130)
cd ui && npm install && cd ..
node tools/build-web.mjs --disc path/to/course.acornbundle
cd ui && npm run typecheck && npm test   # e2e test uses Chrome if present
node ui/tests/serve.mjs ui/dist 8080     # then open http://127.0.0.1:8080/

# debug APK (Android SDK in ~/android-sdk; signed with the shared debug key)
tools/build-apk.sh path/to/course.acornbundle   # → out-apk/acorn-0.1.0-debug.apk
```

## Licence

MIT OR Apache-2.0, at your option.
