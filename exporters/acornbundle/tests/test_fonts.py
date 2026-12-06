"""Per-course font subsets, glyph-form lang tags and coverage checks."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "exporters"))

from acornbundle.emit import write_bundle  # noqa: E402
from acornbundle.validate import validate_bundle  # noqa: E402
from acornbundle.tests.test_keyboard import _export  # noqa: E402

try:
    from fontTools.fontBuilder import FontBuilder  # type: ignore
    from fontTools.pens.ttGlyphPen import TTGlyphPen  # type: ignore
    from fontTools.ttLib import TTFont  # type: ignore
    HAVE_FT = True
except ImportError:  # pragma: no cover
    HAVE_FT = False

CHARS = "abcmtwy水火木山川"


def _make_font(path: Path, chars: str = CHARS) -> None:
    """A throwaway test font: one square glyph per character."""
    names = [".notdef"] + [f"g{ord(c):04X}" for c in chars]
    fb = FontBuilder(1000, isTTF=True)
    fb.setupGlyphOrder(names)
    fb.setupCharacterMap({ord(c): f"g{ord(c):04X}" for c in chars})
    glyphs = {}
    for n in names:
        pen = TTGlyphPen(None)
        pen.moveTo((100, 0)); pen.lineTo((100, 700)); pen.lineTo((600, 700)); pen.lineTo((600, 0)); pen.closePath()
        glyphs[n] = pen.glyph()
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics({n: (700, 100) for n in names})
    fb.setupHorizontalHeader(ascent=800, descent=-200)
    fb.setupNameTable({"familyName": "Acorn Test Squares", "styleName": "Regular"})
    fb.setupOS2()
    fb.setupPost()
    fb.save(str(path))


@unittest.skipUnless(HAVE_FT, "fontTools not installed")
class FontTests(unittest.TestCase):
    def _bundle(self, tmp, words, script="hani", subset_text=None):
        font = Path(tmp) / "squares.ttf"
        _make_font(font)
        lic = Path(tmp) / "OFL.txt"
        lic.write_text("test licence\n", encoding="utf-8")
        fonts = [{"path": str(font), "family": "Acorn Test Squares", "licence_path": str(lic),
                  "licence_name": "OFL-test-squares.txt", "lang": "ja", "scripts": [script],
                  "subset_text": subset_text}]
        return write_bundle(_export(words, script=script), Path(tmp) / "f.acornbundle", fonts=fonts)

    def test_subset_keeps_only_course_characters(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = self._bundle(tmp, ["水", "火山"], subset_text="水火山")
            report = validate_bundle(out)
            self.assertTrue(report.ok, report.errors)
            prof = json.loads((out / "runtime_profile.json").read_text(encoding="utf-8"))
            entry = prof["font_chain"][0]
            self.assertEqual(entry["lang"], "ja")
            self.assertEqual(entry["scripts"], ["hani"])
            self.assertTrue(entry["subset"])
            self.assertEqual(entry["licence"], "licences/OFL-test-squares.txt")
            self.assertTrue(entry["file"].endswith(".woff2"))
            cmap = TTFont(str(out / entry["file"])).getBestCmap()
            self.assertEqual(sorted(chr(c) for c in cmap), sorted("水火山"))

    def test_coverage_gap_is_an_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = self._bundle(tmp, ["水", "金"], subset_text="水金")  # 金 is not in the font
            report = validate_bundle(out)
            self.assertTrue(any("miss 1 character" in e and "金" in e for e in report.errors), report.errors)

    def test_whole_font_without_subset_text(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = self._bundle(tmp, ["cat", "way", "my"], script="latn")
            prof = json.loads((out / "runtime_profile.json").read_text(encoding="utf-8"))
            self.assertNotIn("subset", prof["font_chain"][0])
            self.assertTrue(validate_bundle(out).ok)

    def test_script_without_a_disc_font_warns_with_the_characters(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = write_bundle(_export(["水火"], script="hani"), Path(tmp) / "n.acornbundle")
            report = validate_bundle(out)
            self.assertTrue(report.ok, report.errors)
            self.assertTrue(any("'hani' has no disc font" in w and "水火" in w for w in report.warnings), report.warnings)

    def test_generic_font_covers_scripts_without_an_assignment(self):
        with tempfile.TemporaryDirectory() as tmp:
            font = Path(tmp) / "squares.ttf"
            _make_font(font)
            lic = Path(tmp) / "OFL.txt"
            lic.write_text("test licence\n", encoding="utf-8")
            fonts = [{"path": str(font), "family": "Acorn Test Squares", "licence_path": str(lic)}]
            ok = write_bundle(_export(["水火"], script="hani"), Path(tmp) / "g.acornbundle", fonts=fonts)
            self.assertFalse([w for w in validate_bundle(ok).warnings if "disc font" in w])
            bad = write_bundle(_export(["金"], script="hani"), Path(tmp) / "g2.acornbundle", fonts=fonts)
            self.assertTrue(any("金" in w and "Acorn Test Squares" in w for w in validate_bundle(bad).warnings))


if __name__ == "__main__":
    unittest.main()
