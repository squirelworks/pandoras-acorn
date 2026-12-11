#!/usr/bin/env bash
# Release build: the APK and Windows zip each carry ONE bundled course (installed on first run through the normal
# install path); every course, the bundled one included, also gets its own zip in out-discs/ for the file chooser.
#
#   tools/build-release.sh --bundled first-words-1-la-x-classic.acornbundle \
#       [--disc OTHER.acornbundle]... [--private PRIVATE.acornbundle]... [--skip-apk] [--skip-win]
#
# Output: out-apk/*.apk, out-desktop/*.zip, out-discs/<disc>.zip + SHA256SUMS + index.json,
#         out-release/SHA256SUMS (apk, windows zip and every disc zip).
# --private discs are zipped to out-private/ only (a separate private file, never part of a shipped artifact).
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
bundled=""; discs=(); priv=(); apk=1; win=1
while [ $# -gt 0 ]; do
  case "$1" in
    --bundled) bundled="$2"; shift 2;;
    --disc) discs+=("$2"); shift 2;;
    --private) priv+=("$2"); shift 2;;
    --skip-apk) apk=0; shift;;
    --skip-win) win=0; shift;;
    *) echo "unknown argument $1" >&2; exit 2;;
  esac
done
[ -n "$bundled" ] || { echo "usage: $0 --bundled DISC_DIR [--disc DISC_DIR]... [--private DISC_DIR]..." >&2; exit 2; }
rm -rf "$repo/out-discs" "$repo/out-release"; mkdir -p "$repo/out-release"
shipped=()
node "$repo/tools/build-web.mjs" --out "$repo/ui/dist" --disc "$bundled"
python3 "$repo/tools/check-no-private.py" "$repo/ui/dist"
if [ "$apk" = 1 ]; then
  apkfile="$("$repo/tools/build-apk.sh" "$bundled" | tail -1)"
  python3 "$repo/tools/check-no-private.py" "$apkfile"
  shipped+=("$apkfile")
fi
if [ "$win" = 1 ]; then
  # build-apk.sh rebuilt the web assets elsewhere; ui/dist is still the one-disc build from above
  winzip="$("$repo/tools/build-desktop-win.sh" | tail -1)"
  python3 "$repo/tools/check-no-private.py" "$winzip"
  shipped+=("$winzip")
fi
python3 "$repo/tools/zip-discs.py" --out "$repo/out-discs" "$bundled" "${discs[@]}"
python3 "$repo/tools/check-no-private.py" "$repo"/out-discs/*.zip
if [ ${#priv[@]} -gt 0 ]; then
  python3 "$repo/tools/zip-discs.py" --out "$repo/out-discs-unused" --private-out "$repo/out-private" "${priv[@]}"
  rm -rf "$repo/out-discs-unused"
fi
{
  for f in "${shipped[@]}" "$repo"/out-discs/*.zip; do (cd "$(dirname "$f")" && sha256sum "$(basename "$f")" | sed "s#  #  $(basename "$(dirname "$f")")/#"); done
} > "$repo/out-release/SHA256SUMS"
cat "$repo/out-release/SHA256SUMS"
