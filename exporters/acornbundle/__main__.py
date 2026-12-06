"""CLI: python -m exporters.acornbundle  (run from the repository root)."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

# Allow `python -m exporters.acornbundle` without installing a package.
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from acornbundle.emit import emit_from_paths  # type: ignore
from acornbundle.validate import validate_bundle  # type: ignore


def _print(report, json_out: bool) -> int:
    if json_out:
        import json
        print(json.dumps({"errors": report.errors, "warnings": report.warnings}))
    else:
        for w in report.warnings:
            print(f"warning: {w}")
        for e in report.errors:
            print(f"error: {e}")
        print(f"{'ok' if report.ok else 'FAILED'}: {len(report.errors)} error(s), {len(report.warnings)} warning(s)")
    return 0 if report.ok else 1


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(prog="acornbundle", description="Emit or validate an app-neutral .acornbundle directory.")
    sub = ap.add_subparsers(dest="cmd", required=True)
    e = sub.add_parser("emit", help="compile acorn-level/1 + acorn-language/1 into a bundle directory")
    e.add_argument("level")
    e.add_argument("language")
    e.add_argument("--out", required=True)
    e.add_argument("--validate", action="store_true")
    v = sub.add_parser("validate", help="validate a bundle directory")
    v.add_argument("bundle")
    v.add_argument("--json", action="store_true")
    t = sub.add_parser("selftest", help="emit and validate the in-repo sample course")
    a = ap.parse_args(argv)
    if a.cmd == "emit":
        out = emit_from_paths(a.level, a.language, a.out)
        print(f"wrote {out}")
        if a.validate:
            return _print(validate_bundle(out), False)
        return 0
    if a.cmd == "validate":
        return _print(validate_bundle(a.bundle), a.json)
    if a.cmd == "selftest":
        import tempfile
        root = Path(__file__).resolve().parents[2]
        with tempfile.TemporaryDirectory() as tmp:
            out = emit_from_paths(
                root / "curriculum" / "sample-words-1" / "level.yaml",
                root / "langs" / "en-US" / "content.yaml",
                Path(tmp) / "sample-words-1-en-US.acornbundle",
            )
            report = validate_bundle(out)
            rc = _print(report, False)
            if rc == 0:
                print(f"selftest ok: {out.name}")
            return rc
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
