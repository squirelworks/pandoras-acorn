"""acorn-app-extras/1: glossary, grammar notes and readings travel in the bundle and are checked."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "exporters"))

from acornbundle.emit import default_extras, write_bundle  # noqa: E402
from acornbundle.validate import Report, check_extras, check_fold, validate_bundle  # noqa: E402
from acornbundle.tests.test_keyboard import _export  # noqa: E402


def _course():
    ex = _export(["aqua", "terra"])
    for u in ex["units"]:
        u["titles"] = {"en-US": "Water"}
        for les in u["lessons"]:
            les["titles"] = {"en-US": "Water: words"}
    return ex


def _extras(**over):
    ex = default_extras()
    ex.update(over)
    return ex


class ExtrasTests(unittest.TestCase):
    def test_extras_round_trip_and_validate(self):
        ex = _course()
        unit = ex["units"][0]["id"]
        extras = _extras(curriculum="demo", glossary_locale="en-US",
                         glossary={"concepts": {}, "sentences": {}},
                         grammar_notes=[{"id": "n1", "unit": unit, "locale": "en-US", "status": "reviewed",
                                         "title": "T", "body": "B"}])
        with tempfile.TemporaryDirectory() as tmp:
            out = write_bundle(ex, Path(tmp) / "x.acornbundle", extras=extras)
            report = validate_bundle(out)
            self.assertTrue(report.ok, report.errors)
            got = json.loads((out / "extras" / "app-extras.json").read_text(encoding="utf-8"))
            self.assertEqual(got["grammar_notes"][0]["title"], "T")
            course = json.loads((out / "content" / "course.json").read_text(encoding="utf-8"))
            self.assertEqual(course["units"][0]["titles"], {"en-US": "Water"})

    def test_dangling_references_warn(self):
        ex = _course()
        r = Report()
        check_extras(_extras(glossary={"concepts": {"nope": "x"}, "sentences": {"s9": "y"}},
                             grammar_notes=[{"id": "n", "unit": "zzz", "title": "t", "body": "b"}],
                             readings=[{"id": "r", "unit": "zzz", "sentences": ["s9"]}]), ex, r)
        text = " | ".join(r.warnings)
        for needle in ("'nope'", "'s9'", "unit 'zzz'", "no act of the course carries"):
            self.assertIn(needle, text)
        self.assertFalse(r.errors)

    def test_bad_shapes_are_schema_errors(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = write_bundle(_course(), Path(tmp) / "x.acornbundle",
                               extras=_extras(grammar_notes=[{"id": "n"}]))
            report = validate_bundle(out)
            self.assertFalse(report.ok)

    def test_partial_titles_warn(self):
        ex = _export(["a", "b"])
        ex["units"].append({"id": "u2", "lessons": []})
        ex["units"][0]["titles"] = {"en-US": "One"}
        r = Report()
        check_extras(default_extras(), ex, r)
        self.assertTrue(any("some units have titles" in w for w in r.warnings), r.warnings)


class FoldPrimitiveNames(unittest.TestCase):
    def test_cjk_and_rtl_primitives_are_known(self):
        r = Report()
        check_fold({"fold": {"profiles": {"strict": [], "loose": [
            "ignore_joiners", "digit_unify", "hangul_jamo", "pinyin_tone_numbers"]}}}, r)
        self.assertFalse(r.errors)
        self.assertFalse(r.warnings, r.warnings)
