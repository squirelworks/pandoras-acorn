"""Authored script direction travels into the runtime profile; text that disagrees is flagged."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "exporters"))

from acornbundle.emit import compile_export, write_bundle  # noqa: E402
from acornbundle.validate import validate_bundle  # noqa: E402
from acornbundle.tests.test_keyboard import _export  # noqa: E402

RTL_WORDS = ["מים", "לחם", "בית"]


def _rtl_export(direction="rtl", script="hebr"):
    ex = _export(RTL_WORDS, script=script, extra_texts={w: {"latn": t} for w, t in zip(RTL_WORDS, ["mayim", "lechem", "bayit"])})
    ex["scripts"] = [{"id": script, **({"direction": direction} if direction else {})}, {"id": "latn", "direction": "ltr"}]
    return ex


class DirectionTests(unittest.TestCase):
    def test_rtl_script_sets_profile_direction_and_scripts(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = write_bundle(_rtl_export(), Path(tmp) / "rtl.acornbundle")
            report = validate_bundle(out)
            self.assertTrue(report.ok, report.errors)
            self.assertEqual([w for w in report.warnings if "disc font" not in w], [])
            prof = json.loads((out / "runtime_profile.json").read_text(encoding="utf-8"))
            self.assertEqual(prof["direction"], "rtl")
            self.assertEqual(prof["scripts"], {"hebr": {"direction": "rtl"}, "latn": {"direction": "ltr"}})

    def test_undeclared_rtl_text_is_warned_not_guessed(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = write_bundle(_rtl_export(direction=None), Path(tmp) / "rtl.acornbundle")
            report = validate_bundle(out)
            self.assertTrue(report.ok)
            prof = json.loads((out / "runtime_profile.json").read_text(encoding="utf-8"))
            self.assertNotIn("direction", prof)
            self.assertTrue(any("'hebr' text reads rtl" in w for w in report.warnings), report.warnings)

    def test_language_file_direction_applies_to_speech_script(self):
        level = {"schema": "acorn-level/1", "id": "rtl-demo", "concepts": [{"id": "water"}],
                 "units": [{"id": "u1", "lessons": [{"id": "l1", "activities": [{"id": "a1", "type": "words",
                            "steps": [{"id": "s1", "present": {"concepts": ["water"]}}]}]}]}]}
        language = {"schema": "acorn-language/1", "level": "rtl-demo", "language": "he", "direction": "rtl",
                    "speakers": [{"id": "s"}], "items": {"water": {"text": "מים"}}}
        ex = compile_export(level, language)
        self.assertEqual(ex["scripts"], [{"id": "default", "direction": "rtl"}])

    def test_ltr_sample_has_no_direction_noise(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = write_bundle(_export(["aqua"]), Path(tmp) / "x.acornbundle")
            prof = json.loads((out / "runtime_profile.json").read_text(encoding="utf-8"))
            self.assertNotIn("direction", prof)
            self.assertNotIn("scripts", prof)
            self.assertEqual(validate_bundle(out).warnings, [])


if __name__ == "__main__":
    unittest.main()


class RubyTests(unittest.TestCase):
    def _export(self, aligned):
        ex = _export(["漢字"], script="hani", extra_texts={"漢字": {"pinyin": "hanzi"}})
        ex["scripts"] = [{"id": "hani", "ruby": {"type": "chinese_ideographs", "aligned_script": aligned}}, {"id": "pinyin"}]
        return ex

    def test_ruby_reaches_the_runtime_profile(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = write_bundle(self._export("pinyin"), Path(tmp) / "r.acornbundle")
            report = validate_bundle(out)
            self.assertTrue(report.ok, report.errors)
            prof = json.loads((out / "runtime_profile.json").read_text(encoding="utf-8"))
            self.assertEqual(prof["scripts"]["hani"]["ruby"], {"type": "chinese_ideographs", "aligned_script": "pinyin"})

    def test_ruby_aligned_to_an_unknown_script_is_an_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = write_bundle(self._export("nope"), Path(tmp) / "r.acornbundle")
            self.assertTrue(any("ruby.aligned_script" in e for e in validate_bundle(out).errors))
