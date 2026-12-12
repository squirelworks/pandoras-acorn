"""OFL Reserved Font Names: detect, rename modified copies, write a font note, validate."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "exporters"))

from acornbundle import fontlicence  # noqa: E402
from acornbundle.emit import write_bundle  # noqa: E402
from acornbundle.validate import validate_bundle  # noqa: E402
from acornbundle.tests.test_fonts import HAVE_FT, _make_font  # noqa: E402
from acornbundle.tests.test_keyboard import _export  # noqa: E402

if HAVE_FT:
    from fontTools.ttLib import TTFont  # type: ignore

RFN_OFL = ('Copyright (c) 2003-2023 Somebody (http://example.org/),\n'
           'with Reserved Font Names "Fancy" and "Foundry".\n\n'
           'This Font Software is licensed under the SIL Open Font License, Version 1.1.\n'
           '"Reserved Font Name" refers to any names specified as such after the\ncopyright statement(s).\n')
PLAIN_OFL = "Copyright 2020 The Noto Project Authors.\n\nThis Font Software is licensed under the SIL Open Font License, Version 1.1.\n\"Reserved Font Name\" refers to any names specified as such after the copyright statement(s).\n"


class ParseTests(unittest.TestCase):
    def test_declared_names(self):
        self.assertEqual(fontlicence.reserved_font_names(RFN_OFL), ["Fancy", "Foundry"])
        self.assertEqual(fontlicence.reserved_font_names('with Reserved Font Name "pIqaD qolqoS".'), ["pIqaD qolqoS"])
        self.assertEqual(fontlicence.reserved_font_names(PLAIN_OFL), [])

    def test_note_for_each_case(self):
        e = {"family": "AcornSerif", "file": "fonts/a.woff2", "licence_file": "licences/OFL.txt", "source_family": "Fancy Plus",
             "source_version": "Version 6.200", "copyright": "Copyright (c) Somebody", "subset": True, "converted": True,
             "reserved_names": ["Fancy", "Foundry"]}
        note = fontlicence.font_note([e])
        self.assertIn('reserves the font names "Fancy", "Foundry"', note)
        self.assertIn('named "AcornSerif"', note)
        self.assertIn("Modified Version", note)
        e2 = dict(e, reserved_names=[], family="Plain Sans")
        self.assertIn("declares no Reserved Font Name", fontlicence.font_note([e2]))


@unittest.skipUnless(HAVE_FT, "fontTools not installed")
class BundleTests(unittest.TestCase):
    def _make(self, tmp, family, licence=RFN_OFL, subset=None):
        font = Path(tmp) / "src.ttf"
        _make_font(font)
        t = TTFont(str(font))
        t["name"].setName("Fancy Plus", 1, 3, 1, 0x409)
        t["name"].setName("Fancy Plus", 4, 3, 1, 0x409)
        t["name"].setName("FancyPlus-Regular", 6, 3, 1, 0x409)
        t["name"].setName("Copyright (c) 2003-2023 Somebody (http://example.org/), with Reserved Font Names \"Fancy\" and \"Foundry\".", 0, 3, 1, 0x409)
        t.save(str(font))
        fonts = [{"path": str(font), "family": family, "licence_bytes": licence.encode(), "licence_name": "OFL.txt",
                  "scripts": ["latn"], "subset_text": subset}]
        return write_bundle(_export(["cat", "way"], script="latn"), Path(tmp) / "b.acornbundle", fonts=fonts)

    def test_renamed_copy_keeps_notices_and_validates(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = self._make(tmp, "AcornSerif", subset="catwy")
            report = validate_bundle(out)
            self.assertTrue(report.ok, report.errors)
            entry = json.loads((out / "runtime_profile.json").read_text(encoding="utf-8"))["font_chain"][0]
            n = TTFont(str(out / entry["file"]))["name"]
            self.assertEqual((n.getDebugName(1), n.getDebugName(4), n.getDebugName(6)), ("AcornSerif", "AcornSerif", "AcornSerif-Regular"))
            self.assertIn("Reserved Font Names", n.getDebugName(0))  # copyright statement kept
            note = (out / "licences" / "FONTS-NOTE.txt").read_text(encoding="utf-8")
            self.assertIn("Fancy Plus", note)
            self.assertIn('named "AcornSerif"', note)
            self.assertEqual(json.loads((out / "manifest.json").read_text(encoding="utf-8"))["licences"]["files"].count("licences/FONTS-NOTE.txt"), 1)

    def test_rfn_in_the_new_name_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp, self.assertRaisesRegex(ValueError, "Reserved Font Name"):
            self._make(tmp, "Fancy Sans")

    def test_validator_flags_an_unrenamed_copy(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = self._make(tmp, "AcornSerif")
            entry = json.loads((out / "runtime_profile.json").read_text(encoding="utf-8"))["font_chain"][0]
            # put the original name back into the shipped font
            t = TTFont(str(out / entry["file"]))
            t["name"].setName("Fancy Plus", 1, 3, 1, 0x409)
            t.flavor = "woff2"
            t.save(str(out / entry["file"]))
            report = validate_bundle(out)
            self.assertTrue(any("Reserved Font Name 'Fancy'" in e for e in report.errors), report.errors)

    def test_plain_licence_keeps_the_name(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = self._make(tmp, "Noto Test", licence=PLAIN_OFL)
            entry = json.loads((out / "runtime_profile.json").read_text(encoding="utf-8"))["font_chain"][0]
            self.assertEqual(TTFont(str(out / entry["file"]))["name"].getDebugName(1), "Fancy Plus")
            note = (out / "licences" / "FONTS-NOTE.txt").read_text(encoding="utf-8")
            self.assertIn("declares no Reserved Font Name", note)


if __name__ == "__main__":
    unittest.main()
