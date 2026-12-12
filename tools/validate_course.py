#!/usr/bin/env python3
"""Validate a language-neutral level file plus one or more per-language files.

Checks each file against the JSON Schema in schema/, then a few consistency
rules the schema cannot express (unique ids, dangling refs, missing wording).

Media files are optional: paths are checked only when the file is present, or
when --require-media is passed. Generated images and audio are not committed.

Usage:
    python tools/validate_course.py curriculum/sample-words-1/level.yaml langs/en-US/content.yaml
    python tools/validate_course.py --selftest
"""

from __future__ import annotations

import argparse
import copy
import json
import sys
import tempfile
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
SCHEMA_DIR = ROOT / "schema"
ACTIVITY_TYPES = (
    "vocab",
    "grammar",
    "listening",
    "reading",
    "writing",
    "speaking",
    "pronunciation",
    "milestone",
)


class Report:
    def __init__(self) -> None:
        self.errors: list[str] = []
        self.warnings: list[str] = []

    def err(self, msg: str) -> None:
        self.errors.append(msg)

    def warn(self, msg: str) -> None:
        self.warnings.append(msg)

    @property
    def ok(self) -> bool:
        return not self.errors


def load_doc(path: Path) -> dict:
    text = path.read_text(encoding="utf-8")
    if path.suffix.lower() in {".yaml", ".yml"}:
        try:
            import yaml  # type: ignore
        except ImportError as exc:
            raise SystemExit(f"{path}: YAML needs PyYAML (`pip install pyyaml`), or use JSON") from exc
        data = yaml.safe_load(text)
    else:
        data = json.loads(text)
    if not isinstance(data, dict):
        raise SystemExit(f"{path}: expected a mapping at the top level")
    return data


def load_schema(name: str) -> dict:
    return json.loads((SCHEMA_DIR / name).read_text(encoding="utf-8"))


def check_schema(data: dict, schema: dict, where: str, report: Report) -> None:
    try:
        import jsonschema  # type: ignore
    except ImportError:
        report.warn(f"{where}: jsonschema is not installed; skipped the JSON Schema pass (`pip install jsonschema`)")
        return
    validator = jsonschema.Draft202012Validator(schema)
    for err in validator.iter_errors(data):
        loc = "/".join(str(p) for p in err.absolute_path) or "(root)"
        report.err(f"{where}: {loc}: {err.message}")


def _dupes(ids: list[str]) -> list[str]:
    seen: set[str] = set()
    out: list[str] = []
    for i in ids:
        if i in seen and i not in out:
            out.append(i)
        seen.add(i)
    return out


def collect_step_refs(step: dict) -> tuple[list[str], list[str]]:
    concepts: list[str] = []
    sentences: list[str] = []
    for key in ("present", "practice"):
        block = step.get(key) or {}
        concepts.extend(block.get("concepts") or [])
        sentences.extend(block.get("sentences") or [])
    return concepts, sentences


def check_level(data: dict, path: Path, report: Report) -> dict:
    """Return {id, concepts, sentences_referenced} for later language checks."""
    where = str(path)
    if data.get("schema") != "acorn-level/1":
        report.err(f"{where}: schema must be acorn-level/1")
    concept_ids = [c.get("id") for c in data.get("concepts") or [] if isinstance(c, dict)]
    if d := _dupes([i for i in concept_ids if i]):
        report.err(f"{where}: duplicate concept id(s): {', '.join(d)}")
    concept_set = set(concept_ids)
    used_concepts: set[str] = set()
    used_sentences: set[str] = set()

    unit_ids = []
    for u in data.get("units") or []:
        unit_ids.append(u.get("id"))
        lesson_ids = []
        for lesson in u.get("lessons") or []:
            lesson_ids.append(lesson.get("id"))
            activity_ids = []
            for act in lesson.get("activities") or []:
                activity_ids.append(act.get("id"))
                typ = act.get("type")
                if typ not in ACTIVITY_TYPES:
                    report.err(f"{where}: activity {act.get('id')!r} has unknown type {typ!r}")
                step_ids = []
                for step in act.get("steps") or []:
                    step_ids.append(step.get("id"))
                    if not step.get("present") and not step.get("practice"):
                        report.warn(f"{where}: step {step.get('id')!r} has no present or practice items")
                    cons, sents = collect_step_refs(step)
                    for cid in cons:
                        if cid not in concept_set:
                            report.err(f"{where}: step {step.get('id')!r} refers to unknown concept {cid!r}")
                        used_concepts.add(cid)
                    used_sentences.update(sents)
                if d := _dupes([i for i in step_ids if i]):
                    report.err(f"{where}: activity {act.get('id')!r}: duplicate step id(s): {', '.join(d)}")
            if d := _dupes([i for i in activity_ids if i]):
                report.err(f"{where}: lesson {lesson.get('id')!r}: duplicate activity id(s): {', '.join(d)}")
        if d := _dupes([i for i in lesson_ids if i]):
            report.err(f"{where}: unit {u.get('id')!r}: duplicate lesson id(s): {', '.join(d)}")
    if d := _dupes([i for i in unit_ids if i]):
        report.err(f"{where}: duplicate unit id(s): {', '.join(d)}")

    unused = [c for c in concept_ids if c not in used_concepts]
    if unused:
        report.warn(f"{where}: concept(s) never used in a step: {', '.join(unused)}")

    for concept in data.get("concepts") or []:
        image = concept.get("image")
        if not image:
            continue
        check_media(path, image, f"{where}: concept {concept.get('id')!r} image", report)

    return {
        "id": data.get("id"),
        "concepts": concept_set,
        "sentences_referenced": used_sentences,
        "path": path,
    }


def check_media(base: Path, rel: str, where: str, report: Report, required: bool = False) -> None:
    target = (base.parent / rel).resolve()
    if target.exists():
        return
    if required:
        report.err(f"{where}: file not found: {rel}")
    else:
        report.warn(f"{where}: file not found (generate it, or ignore if it is a build output): {rel}")



sys.path.insert(0, str(ROOT / "exporters"))
from acornbundle import bcp47 as _bcp47  # noqa: E402  (RFC 5646 tag check shared with the bundle validator)

_NOTICE_KINDS = ("legal", "disclaimer", "attribution", "other")


def _check_localized(value, where: str, report: Report) -> None:
    if not isinstance(value, dict):
        report.err(f"{where}: must be a map of BCP 47 locale to text")
        return
    if not value:
        report.err(f"{where}: needs at least one locale")
        return
    for key, text in value.items():
        if not _bcp47.is_valid(str(key) or ""):
            report.err(f"{where}: {key!r} is not a BCP 47 locale key")
        if not isinstance(text, str) or not text.strip():
            report.err(f"{where}: locale {key!r} needs non-empty text")


def check_presentation_source(data: dict, where: str, report: Report) -> None:
    """Optional disc-label fields on an acorn-language/1 file."""
    if data.get("display_names") is not None:
        _check_localized(data["display_names"], f"{where}: display_names", report)
    if data.get("description") is not None:
        _check_localized(data["description"], f"{where}: description", report)
    notices = data.get("notices")
    if notices is None:
        return
    if not isinstance(notices, list):
        report.err(f"{where}: notices must be an array")
        return
    for i, n in enumerate(notices):
        nw = f"{where}: notices[{i}]"
        if not isinstance(n, dict):
            report.err(f"{nw} must be a mapping")
            continue
        if n.get("kind") not in _NOTICE_KINDS:
            report.err(f"{nw}: kind must be one of {', '.join(_NOTICE_KINDS)}, got {n.get('kind')!r}")
        if not n.get("id"):
            report.err(f"{nw}: needs an id")
        text = n.get("text")
        if n.get("must_display"):
            if not isinstance(text, dict) or not any(isinstance(v, str) and v.strip() for v in text.values()):
                report.err(f"{nw}: a must_display notice needs text in at least one locale")
            elif text is not None:
                _check_localized(text, f"{nw}.text", report)
        elif text is not None:
            _check_localized(text, f"{nw}.text", report)


def check_language(data: dict, path: Path, level: dict, report: Report, require_media: bool) -> None:
    where = str(path)
    if data.get("schema") != "acorn-language/1":
        report.err(f"{where}: schema must be acorn-language/1")
    if data.get("level") != level["id"]:
        report.err(f"{where}: level {data.get('level')!r} does not match level file id {level['id']!r}")
    for problem in _bcp47.problems(str(data.get("language") or "")):
        report.err(f"{where}: language: {problem}")

    speakers = [s.get("id") for s in data.get("speakers") or [] if isinstance(s, dict)]
    if d := _dupes([s for s in speakers if s]):
        report.err(f"{where}: duplicate speaker id(s): {', '.join(d)}")
    speaker_set = set(speakers)
    check_presentation_source(data, where, report)

    items = data.get("items") or {}
    if not isinstance(items, dict):
        report.err(f"{where}: items must be a mapping of concept id to wording")
        return
    extra = sorted(set(items) - level["concepts"])
    missing = sorted(level["concepts"] - set(items))
    if extra:
        report.err(f"{where}: items not in the level's concept list: {', '.join(extra)}")
    if missing:
        report.err(f"{where}: no wording for concept(s): {', '.join(missing)}")
    for cid, item in items.items():
        if not isinstance(item, dict):
            report.err(f"{where}: item {cid!r} must be a mapping")
            continue
        if not (item.get("text") or "").strip():
            report.err(f"{where}: item {cid!r} needs text")
        check_takes(item.get("audio") or [], speaker_set, path, f"{where}: item {cid!r}", report, require_media)

    sentences = data.get("sentences") or {}
    if sentences and not isinstance(sentences, dict):
        report.err(f"{where}: sentences must be a mapping")
        return
    for sid in level["sentences_referenced"]:
        if sid not in sentences:
            report.err(f"{where}: no wording for sentence {sid!r} (referenced by the level)")
    for sid, sent in sentences.items() if isinstance(sentences, dict) else []:
        if not isinstance(sent, dict):
            report.err(f"{where}: sentence {sid!r} must be a mapping")
            continue
        if not (sent.get("text") or "").strip():
            report.err(f"{where}: sentence {sid!r} needs text")
        for cid in sent.get("concepts") or []:
            if cid not in level["concepts"]:
                report.err(f"{where}: sentence {sid!r} refers to unknown concept {cid!r}")
        check_takes(sent.get("audio") or [], speaker_set, path, f"{where}: sentence {sid!r}", report, require_media)


def check_takes(takes: list, speaker_set: set, path: Path, where: str, report: Report, require_media: bool) -> None:
    for i, take in enumerate(takes):
        if not isinstance(take, dict):
            report.err(f"{where}: audio take {i} must be a mapping")
            continue
        spk = take.get("speaker")
        if spk not in speaker_set:
            report.err(f"{where}: audio take {i} refers to unknown speaker {spk!r}")
        src = take.get("source", "synthetic")
        if src not in ("synthetic", "human"):
            report.err(f"{where}: audio take {i} source must be synthetic or human, got {src!r}")
        if src == "human":
            if not take.get("file"):
                report.err(f"{where}: audio take {i} is a human recording and needs a file")
            if not take.get("licence"):
                report.warn(f"{where}: human take {i} has no licence; say how it may be redistributed")
        if take.get("file"):
            check_media(path, take["file"], f"{where}: audio take {i}", report,
                        required=require_media or src == "human")


def validate(level_path: Path, language_paths: list[Path], require_media: bool = False) -> Report:
    report = Report()
    level_data = load_doc(level_path)
    check_schema(level_data, load_schema("level.schema.json"), str(level_path), report)
    level = check_level(level_data, level_path, report)
    lang_schema = load_schema("language.schema.json")
    if not language_paths:
        report.warn("no language files given; only the level was checked")
    seen_langs: set[str] = set()
    for lp in language_paths:
        data = load_doc(lp)
        check_schema(data, lang_schema, str(lp), report)
        lang = data.get("language")
        if lang in seen_langs:
            report.err(f"{lp}: duplicate language file for {lang}")
        seen_langs.add(lang)
        check_language(data, lp, level, report, require_media)
    return report


def _print(report: Report) -> int:
    for e in report.errors:
        print(f"ERROR   {e}")
    for w in report.warnings:
        print(f"warning {w}")
    print(f"{'OK' if report.ok else 'FAILED'}: {len(report.errors)} error(s), {len(report.warnings)} warning(s)")
    return 0 if report.ok else 1


def selftest() -> int:
    """Tiny fixtures that must pass or fail as described. No media required."""
    failures = 0

    def write(dir: Path, name: str, data: dict) -> Path:
        p = dir / name
        p.write_text(json.dumps(data), encoding="utf-8")
        return p

    good_level = {
        "schema": "acorn-level/1",
        "id": "t1",
        "level": 1,
        "concepts": [{"id": "ball"}, {"id": "cup"}],
        "units": [{"id": "u", "lessons": [{"id": "l", "activities": [{
            "id": "a", "type": "vocab", "steps": [
                {"id": "s", "practice": {"concepts": ["ball", "cup"]}},
            ],
        }]}]}],
    }
    good_lang = {
        "schema": "acorn-language/1",
        "level": "t1",
        "language": "en-US",
        "speakers": [{"id": "a"}],
        "items": {"ball": {"text": "a ball", "audio": [{"speaker": "a"}]}, "cup": {"text": "a cup"}},
    }

    with tempfile.TemporaryDirectory() as td:
        d = Path(td)
        report = validate(write(d, "level.json", good_level), [write(d, "en.json", good_lang)])
        if not report.ok:
            print("selftest: valid pair should pass")
            _print(report)
            failures += 1

        bad = copy.deepcopy(good_level)
        bad["units"][0]["lessons"][0]["activities"][0]["steps"][0]["practice"]["concepts"] = ["ball", "hat"]
        report = validate(write(d, "bad-level.json", bad), [write(d, "en2.json", good_lang)])
        if report.ok or not any("unknown concept 'hat'" in e for e in report.errors):
            print("selftest: expected a dangling concept error")
            _print(report)
            failures += 1

        missing = copy.deepcopy(good_lang)
        del missing["items"]["cup"]
        report = validate(write(d, "level.json", good_level), [write(d, "missing.json", missing)])
        if report.ok or not any("no wording for concept(s): cup" in e for e in report.errors):
            print("selftest: expected missing wording error")
            _print(report)
            failures += 1

        typo = copy.deepcopy(good_level)
        typo["units"][0]["lessons"][0]["activities"][0]["type"] = "flashcards"
        report = validate(write(d, "typo.json", typo), [write(d, "en.json", good_lang)])
        if report.ok or not any("unknown type 'flashcards'" in e or "not one of" in e.lower() or "flashcards" in e for e in report.errors):
            print("selftest: expected unknown activity type error")
            _print(report)
            failures += 1

        wrong_level = copy.deepcopy(good_lang)
        wrong_level["level"] = "other"
        report = validate(write(d, "level.json", good_level), [write(d, "other.json", wrong_level)])
        if report.ok or not any("does not match" in e for e in report.errors):
            print("selftest: expected level id mismatch")
            _print(report)
            failures += 1

        for tag, should_pass in (("la-x-classic", True), ("qaa-x-baronh", True), ("la-x-classical", False), ("de-1901-1901", False)):
            lang_case = copy.deepcopy(good_lang)
            lang_case["language"] = tag
            report = validate(write(d, "level.json", good_level), [write(d, "tag.json", lang_case)])
            if report.ok != should_pass:
                print(f"selftest: language tag {tag!r} should {'pass' if should_pass else 'fail'}")
                _print(report)
                failures += 1

    if failures:
        print(f"selftest FAILED ({failures})")
        return 1
    print("selftest OK")
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("level", nargs="?", help="Language-neutral level file (YAML or JSON)")
    ap.add_argument("languages", nargs="*", help="Per-language content files")
    ap.add_argument("--require-media", action="store_true", help="Treat missing image/audio files as errors")
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args(argv)
    if args.selftest:
        return selftest()
    if not args.level:
        ap.error("a level file is required (or pass --selftest)")
    return _print(validate(Path(args.level), [Path(p) for p in args.languages], args.require_media))


if __name__ == "__main__":
    sys.exit(main())
