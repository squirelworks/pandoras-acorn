"""Validate a directory-form `.acornbundle` (layout, hashes, optional JSON Schema)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import List

from .emit import ROOT, SCHEMA_DIR, sha256_file


class Report:
    def __init__(self) -> None:
        self.errors: List[str] = []
        self.warnings: List[str] = []

    def err(self, msg: str) -> None:
        self.errors.append(msg)

    def warn(self, msg: str) -> None:
        self.warnings.append(msg)

    @property
    def ok(self) -> bool:
        return not self.errors


def _schema(name: str) -> dict:
    return json.loads((SCHEMA_DIR / name).read_text(encoding="utf-8"))


def _check_schema(data: dict, schema_name: str, where: str, report: Report) -> None:
    try:
        import jsonschema  # type: ignore
    except ImportError:
        report.warn(f"{where}: jsonschema is not installed; skipped schema check")
        return
    path = SCHEMA_DIR / schema_name
    if not path.is_file():
        report.warn(f"{where}: missing schema file {schema_name}")
        return
    validator = jsonschema.Draft202012Validator(_schema(schema_name))
    for err in validator.iter_errors(data):
        loc = "/".join(str(p) for p in err.absolute_path) or "$"
        report.err(f"{where}: {loc}: {err.message}")


def validate_bundle(path: str | Path) -> Report:
    report = Report()
    root = Path(path)
    if not root.is_dir():
        report.err(f"{root}: not a directory (this emitter writes a directory-form bundle, not a zip)")
        return report
    manifest_path = root / "manifest.json"
    course_path = root / "content" / "course.json"
    extras_path = root / "extras" / "app-extras.json"
    profile_path = root / "runtime_profile.json"
    for p, label in (
        (manifest_path, "manifest.json"),
        (course_path, "content/course.json"),
        (extras_path, "extras/app-extras.json"),
        (profile_path, "runtime_profile.json"),
    ):
        if not p.is_file():
            report.err(f"missing {label}")
    if not report.ok:
        return report

    def load(p: Path) -> dict:
        try:
            data = json.loads(p.read_text(encoding="utf-8"))
        except json.JSONDecodeError as exc:
            report.err(f"{p.relative_to(root)}: invalid JSON: {exc}")
            return {}
        if not isinstance(data, dict):
            report.err(f"{p.relative_to(root)}: expected a JSON object")
            return {}
        return data

    manifest = load(manifest_path)
    course = load(course_path)
    extras = load(extras_path)
    profile = load(profile_path)
    if manifest:
        _check_schema(manifest, "acornbundle-manifest-1.schema.json", "manifest.json", report)
        if manifest.get("schema") != "acornbundle-manifest/1":
            report.err("manifest.json: schema must be acornbundle-manifest/1")
        hashes = manifest.get("hashes") or {}
        # hashes cover every file except manifest.json itself
        on_disk = []
        for dirpath, _, files in __import__("os").walk(root):
            for fn in files:
                p = Path(dirpath) / fn
                rel = p.relative_to(root).as_posix()
                if rel == "manifest.json":
                    continue
                on_disk.append(rel)
                if rel not in hashes:
                    report.err(f"manifest hashes missing entry for {rel}")
                else:
                    got = sha256_file(p)
                    if got != hashes[rel]:
                        report.err(f"hash mismatch for {rel}: manifest {hashes[rel]} file {got}")
        for rel in hashes:
            if rel not in on_disk:
                report.err(f"manifest lists {rel} but the file is missing")
        if "id_aliases" not in manifest:
            report.warn("manifest.json: id_aliases is missing (should be present, even if empty)")
    if course:
        _check_schema(course, "acorn-export-1.schema.json", "content/course.json", report)
        if course.get("schema") != "acorn-export/1":
            report.err("content/course.json: schema must be acorn-export/1")
        # every media ref must exist
        for unit in course.get("units") or []:
            for les in unit.get("lessons") or []:
                for acti in les.get("activities") or []:
                    for st in acti.get("steps") or []:
                        for act in st.get("acts") or []:
                            img = act.get("image")
                            if img and not (root / img).is_file():
                                report.err(f"missing image {img} (act {act.get('id')})")
                            for take in act.get("audio") or []:
                                src = take.get("source", "synthetic")
                                if src not in ("synthetic", "human"):
                                    report.err(f"audio take source must be synthetic or human, got {src!r} (act {act.get('id')})")
                                if src == "human" and not take.get("file"):
                                    report.err(f"human take without a file (act {act.get('id')})")
                                if src == "human" and not take.get("licence"):
                                    report.warn(f"human take without a licence (act {act.get('id')})")
                                f = take.get("file")
                                if f and not (root / f).is_file():
                                    report.err(f"missing audio {f} (act {act.get('id')})")
                            for ans in act.get("answer_set") or []:
                                if not (ans.get("text") or "").strip():
                                    report.err(f"empty answer_set text in act {act.get('id')}")
    if extras:
        _check_schema(extras, "acorn-app-extras-1.schema.json", "extras/app-extras.json", report)
        if extras.get("schema") != "acorn-app-extras/1":
            report.err("extras/app-extras.json: schema must be acorn-app-extras/1")
    if profile:
        _check_schema(profile, "runtime-profile-1.schema.json", "runtime_profile.json", report)
        if profile.get("schema") != "runtime-profile/1":
            report.err("runtime_profile.json: schema must be runtime-profile/1")
        if profile.get("normalization", {}).get("store") not in (None, "NFC"):
            report.warn("runtime_profile: authored text is expected to be stored as NFC")
    return report
