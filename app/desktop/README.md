# Acorn desktop (Tauri 2)

A window around the same web build as the PWA and the APK (`ui/dist`, embedded
at compile time through the `custom-protocol` feature). Install courses from
the app's "Install / Add course" screen (tray, zipped `.acornbundle`, or folder).

## Build

On a machine with the Tauri prerequisites:

```sh
node tools/build-web.mjs --disc path/to/course.acornbundle
cd desktop && cargo build --release
```

## Windows .exe from Linux (no root)

`tools/build-desktop-win.sh` builds `x86_64-pc-windows-gnu` with the Debian
mingw-w64 packages unpacked (not installed) under `$MINGW_ROOT` (see the script),
and writes `out-desktop/acorn-<version>-windows-x64.zip` holding `Acorn.exe` and
`WebView2Loader.dll` (keep them together). The exe is unsigned and needs the
Edge WebView2 Runtime (present on Windows 11 and current Windows 10). Bundling
(installer) and signing are out of scope until Brian decides.
