#!/usr/bin/env bash
# Cross-build the Windows exe on Linux without root.
#   tools/build-desktop-win.sh            (run tools/build-web.mjs --disc ONE.acornbundle first: ui/dist carries the one bundled course)
# Needs: rustup target x86_64-pc-windows-gnu, and the Debian packages binutils-mingw-w64-x86-64,
# gcc-mingw-w64-x86-64-win32(+runtime,+base), mingw-w64-x86-64-dev, mingw-w64-common unpacked with
# `dpkg -x` into $MINGW_ROOT (default /workspace/zig-tools/debs/x).
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
root="${MINGW_ROOT:-/workspace/zig-tools/debs/x}"
bin="$(mktemp -d)"; trap 'rm -rf "$bin"' EXIT
ln -s "$root/usr/bin/x86_64-w64-mingw32-gcc-win32" "$bin/x86_64-w64-mingw32-gcc"
for b in "$root"/usr/bin/x86_64-w64-mingw32-*; do n="$(basename "$b")"; [ -e "$bin/$n" ] || ln -s "$b" "$bin/$n"; done
export PATH="$bin:$PATH"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$repo/desktop/target-win}"
(cd "$repo/desktop" && cargo build --release --target x86_64-pc-windows-gnu)
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/desktop/Cargo.toml" | head -1)"
version="${ACORN_VERSION:-$version}"
rel="$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release"
out="$repo/out-desktop/acorn-$version-windows-x64"
rm -rf "$out"; mkdir -p "$out"
cp "$rel/acorn-desktop.exe" "$out/Acorn.exe"
cp "$(ls "$rel"/build/webview2-com-sys/*/out/x64/WebView2Loader.dll | head -1)" "$out/"
printf 'Run Acorn.exe; keep WebView2Loader.dll next to it. Needs the Edge WebView2 Runtime. Unsigned.\n' > "$out/README.txt"
(cd "$repo/out-desktop" && python3 -c "import shutil,sys; shutil.make_archive(sys.argv[1],'zip','.',sys.argv[1])" "acorn-$version-windows-x64")
echo "$repo/out-desktop/acorn-$version-windows-x64.zip"
