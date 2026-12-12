# tray/

Drop ONE directory-form `.acornbundle` disc here for local builds (ignored by git), then pass it to
`tools/build-web.mjs --disc` or `tools/build-apk.sh`. A build bundles exactly one course (the shipped one is
`first-words-1-la-x-classic`); the app installs it on first run through its normal install path.
All other courses are zipped with `tools/zip-discs.py` and installed from the file chooser.
