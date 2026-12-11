#!/usr/bin/env python3
"""Stage the public course-data repo (squirelworks/pandoras-acorn-data) from out-discs/.

  tools/stage-data-repo.py [--discs out-discs] [--out /workspace/pandoras-acorn-data]

Writes <out>/v0/<disc>.zip, v0/index.json (the catalog the app's "Download courses" list reads), v0/SHA256SUMS and a
neutral README with the licences. Private discs (tools/private-discs.local.txt) are refused. Nothing is pushed.
"""
import argparse, hashlib, io, json, os, shutil, sys, zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import importlib.util
spec = importlib.util.spec_from_file_location("zipdiscs", os.path.join(HERE, "zip-discs.py"))
zd = importlib.util.module_from_spec(spec); spec.loader.exec_module(zd)

README = """# pandoras-acorn-data

Course discs for the Acorn language app, as plain files so a web page or app can fetch them.

    v0/index.json    the catalog the app reads (one entry per disc: file, id, content_version, bytes, sha256, title)
    v0/SHA256SUMS    the same hashes in `sha256sum` format
    v0/*.zip         one zip per course disc (an .acornbundle with its files at the zip root)

The app fetches `v0/index.json`, then each disc by its relative `file` name, and checks the size and sha256 before
installing. You can also download a zip and use *Add a course* → *Choose files*.

## Licences

Each disc carries its own licence files in `licences/` and any attribution notices in its manifest; those are the
authority. In short, for the discs listed here:

- **Course wording** (the words, sentences, lessons): original writing, offered under CC BY 4.0
  (https://creativecommons.org/licenses/by/4.0/).
- **Pictures**: Twemoji graphics, copyright Twitter, Inc. and other contributors, CC BY 4.0; number pictures drawn for the
  courses, CC BY 4.0.
- **Voices**: synthetic speech. Each take records its model and licence in `licences/AUDIO-PROVENANCE.txt`; the models
  and their credits are listed there and must travel with the audio.
- **Fonts**: SIL Open Font License 1.1 (`licences/OFL.txt`). Modified fonts are renamed (for example "AcornSerif"), as the
  licence requires.
- Interface translations are machine drafts; the content is AI-checked, not expert-reviewed.

No share-alike (BY-SA) material is bundled.

## Updating

Rebuild the zips, regenerate `v0/index.json` and `v0/SHA256SUMS`, and commit them together. Keep `file` names stable;
change `content_version` when a disc changes.
"""

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--discs", default=os.path.join(HERE, "..", "out-discs"))
    ap.add_argument("--out", default="/workspace/pandoras-acorn-data")
    a = ap.parse_args()
    src = json.load(open(os.path.join(a.discs, "index.json"), encoding="utf-8"))
    v0 = os.path.join(a.out, "v0")
    os.makedirs(v0, exist_ok=True)
    for f in os.listdir(v0):
        os.remove(os.path.join(v0, f))
    pats = zd.private_patterns()
    if not pats:
        sys.exit("tools/private-discs.local.txt is missing or empty: refusing to stage without the private-disc list")
    entries = []
    for e in src["discs"]:
        if zd.is_private(e["id"], pats):
            sys.exit(f"refusing private disc {e['id']}")
        path = os.path.join(a.discs, e["file"])
        data = open(path, "rb").read()
        assert hashlib.sha256(data).hexdigest() == e["sha256"], e["file"]
        m = json.loads(zipfile.ZipFile(io.BytesIO(data)).read("manifest.json"))
        names = m.get("names", {})
        title = (names.get("display_names") or {}).get("en-US") or names.get("display_name") or e["id"]
        shutil.copyfile(path, os.path.join(v0, e["file"]))
        entries.append({**e, "title": title})
    entries.sort(key=lambda e: e["file"])
    with open(os.path.join(v0, "index.json"), "w", encoding="utf-8") as f:
        json.dump({"schema": "acorn-discs/1", "discs": entries}, f, indent=2, ensure_ascii=False); f.write("\n")
    with open(os.path.join(v0, "SHA256SUMS"), "w", encoding="utf-8") as f:
        f.writelines(f"{e['sha256']}  {e['file']}\n" for e in entries)
    with open(os.path.join(a.out, "README.md"), "w", encoding="utf-8") as f:
        f.write(README)
    print(f"staged {len(entries)} discs in {v0}")

main()
