#!/usr/bin/env bash
# Use zig as the C compiler for wasm32-unknown-unknown (no clang needed): ACORN_WASM_CC=$PWD/tools/zigcc-wasm.sh,
# with ZIG pointing at zig (or "python -m ziglang").
args=()
for a in "$@"; do
  case "$a" in
    --target=wasm32-unknown-unknown) args+=("-target" "wasm32-freestanding") ;;
    -fuse-ld=*|-Wl,*|--sysroot=*) ;;
    *) args+=("$a") ;;
  esac
done
exec ${ZIG:-zig} cc "${args[@]}"
