#!/usr/bin/env bash
# Build the debug APK: web build with ONE bundled course, wrapped by the Android host.
#
#   tools/build-apk.sh path/to/first-words-1-la-x-classic.acornbundle
#
# Output: out-apk/acorn-<version>-debug.apk (signed with the shared debug key).
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
[ $# -eq 1 ] || { echo "usage: $0 DISC_DIR   (the APK bundles exactly one course; ship the rest with tools/zip-discs.py)" >&2; exit 2; }
args=()
for d in "$@"; do args+=(--disc "$d"); done
assets="$repo/android/app/src/main/assets/web"
node "$repo/tools/build-web.mjs" --out "$assets" "${args[@]}"
rm -f "$assets/sw.js"   # the host serves assets itself; no service worker in the APK
export ANDROID_HOME="${ANDROID_HOME:-$HOME/android-sdk}"
[ -f "$repo/android/local.properties" ] || echo "sdk.dir=$ANDROID_HOME" > "$repo/android/local.properties"
(cd "$repo/android" && ./gradlew --no-daemon -q assembleDebug)
version="$(sed -n 's/.*versionName = "\(.*\)".*/\1/p' "$repo/android/app/build.gradle.kts")"
mkdir -p "$repo/out-apk"
cp "$repo/android/app/build/outputs/apk/debug/app-debug.apk" "$repo/out-apk/acorn-$version-debug.apk"
echo "$repo/out-apk/acorn-$version-debug.apk"
