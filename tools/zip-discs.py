#!/usr/bin/env python3
"""Zip directory-form .acornbundle discs for the app's "install from file" flow.

  tools/zip-discs.py [--out out-discs] [--private-out DIR] DISC_DIR...

Writes <out>/<disc dir name>.zip (files at the zip root, as the app's installer expects), plus
<out>/SHA256SUMS (sha256sum format) and <out>/index.json (id, version, bytes, sha256 per file).
Discs whose manifest id is listed in the local, gitignored tools/private-discs.local.txt are NOT written to <out>; they go to
--private-out when given (a separate private file) and are skipped with a note otherwise.
The zips are reproducible: sorted entries, fixed timestamps, no extra fields.
"""
import argparse, hashlib, json, os, sys, zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
STORED = {".opus", ".ogg", ".mp3", ".jpg", ".jpeg", ".png", ".webp", ".woff2", ".zip"}


def private_patterns():
    pats = []
    path = os.path.join(HERE, "private-discs.local.txt")
    if not os.path.exists(path):
        return pats
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.split("#", 1)[0].strip()
            if line:
                pats.append(line)
    return pats


def is_private(disc_id, pats=None):
    for p in pats if pats is not None else private_patterns():
        if (disc_id.startswith(p[:-1]) if p.endswith("*") else disc_id == p):
            return True
    return False


def files_of(root):
    out = []
    for d, dirs, names in os.walk(root):
        dirs.sort()
        for n in sorted(names):
            full = os.path.join(d, n)
            out.append((os.path.relpath(full, root).replace(os.sep, "/"), full))
    return sorted(out)


def write_zip(disc_dir, dest):
    os.makedirs(os.path.dirname(dest) or ".", exist_ok=True)
    tmp = dest + ".part"
    with zipfile.ZipFile(tmp, "w") as z:
        for rel, full in files_of(disc_dir):
            zi = zipfile.ZipInfo(rel, (1980, 1, 1, 0, 0, 0))
            zi.external_attr = 0o644 << 16
            zi.compress_type = zipfile.ZIP_STORED if os.path.splitext(rel)[1].lower() in STORED else zipfile.ZIP_DEFLATED
            with open(full, "rb") as f:
                z.writestr(zi, f.read())
    os.replace(tmp, dest)
    h = hashlib.sha256()
    with open(dest, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest(), os.path.getsize(dest)


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="out-discs")
    ap.add_argument("--private-out")
    ap.add_argument("discs", nargs="+")
    a = ap.parse_args(argv)
    pats = private_patterns()
    index = []
    for d in a.discs:
        d = d.rstrip("/")
        mf = os.path.join(d, "manifest.json")
        if not os.path.exists(mf):
            sys.exit(f"{d} is not a directory-form .acornbundle (no manifest.json)")
        with open(mf, encoding="utf-8") as f:
            m = json.load(f)
        name = os.path.basename(d) + ".zip"
        if is_private(m["id"], pats):
            if not a.private_out:
                print(f"skipped private disc {m['id']} (not for shipped artifacts)", file=sys.stderr)
                continue
            sha, size = write_zip(d, os.path.join(a.private_out, name))
            print(f"private: {os.path.join(a.private_out, name)} {sha}")
            continue
        sha, size = write_zip(d, os.path.join(a.out, name))
        index.append({"file": name, "id": m["id"], "content_version": m.get("content_version"), "bytes": size, "sha256": sha})
        print(f"{sha}  {name}")
    if index:
        index.sort(key=lambda e: e["file"])
        with open(os.path.join(a.out, "SHA256SUMS"), "w", encoding="utf-8") as f:
            f.writelines(f"{e['sha256']}  {e['file']}\n" for e in index)
        with open(os.path.join(a.out, "index.json"), "w", encoding="utf-8") as f:
            json.dump({"schema": "acorn-discs/1", "discs": index}, f, indent=2)
            f.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
