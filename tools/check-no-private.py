#!/usr/bin/env python3
"""Fail when a shipped artifact carries a private disc (the local, gitignored tools/private-discs.local.txt).

  tools/check-no-private.py PATH...     PATH: a directory, or a .zip/.apk/.zip-like archive

Looks at every file name and at every manifest.json / tray/index.json id inside.
"""
import json, os, sys, zipfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import importlib.util
spec = importlib.util.spec_from_file_location("zipdiscs", os.path.join(os.path.dirname(os.path.abspath(__file__)), "zip-discs.py"))
zd = importlib.util.module_from_spec(spec); spec.loader.exec_module(zd)

PATS = zd.private_patterns()
STEMS = [p.rstrip("*") for p in PATS]


def ids_in(name, data):
    try:
        j = json.loads(data)
    except Exception:
        return []
    if name.endswith("index.json") and isinstance(j, dict):
        return [d.get("id", "") for d in j.get("discs", [])] + [d.get("dir", "") for d in j.get("discs", [])]
    return [j.get("id", "")] if isinstance(j, dict) else []


def scan(path):
    bad = []
    entries = []  # (name, reader)
    if os.path.isdir(path):
        for d, _, names in os.walk(path):
            for n in names:
                full = os.path.join(d, n)
                entries.append((os.path.relpath(full, path), lambda f=full: open(f, "rb").read()))
    else:
        z = zipfile.ZipFile(path)
        for n in z.namelist():
            entries.append((n, lambda n=n: z.read(n)))
    for name, read in entries:
        if any(s and s in name for s in STEMS):
            bad.append(f"{path}: file name {name}")
        base = os.path.basename(name)
        if base in ("manifest.json", "index.json") and "/res/" not in name:
            for i in ids_in(name, read()):
                if i and zd.is_private(i, PATS):
                    bad.append(f"{path}: {name} names private disc {i}")
    return bad


if __name__ == "__main__":
    if not PATS:
        print("check-no-private: tools/private-discs.local.txt is missing or empty, so nothing can be checked", file=sys.stderr)
        sys.exit(2)
    problems = [b for p in sys.argv[1:] for b in scan(p)]
    for b in problems:
        print("PRIVATE LEAK:", b, file=sys.stderr)
    sys.exit(1 if problems else 0)
