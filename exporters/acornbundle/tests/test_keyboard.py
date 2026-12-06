"""Input profiles derived from the course, and acorn-translit/1 tables."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "exporters"))

from acornbundle import derive_input_profiles, translit  # noqa: E402
from acornbundle.emit import write_bundle  # noqa: E402
from acornbundle.validate import validate_bundle  # noqa: E402


def _export(words, script="latn", extra_texts=None):
    acts = []
    for i, w in enumerate(words):
        texts = {script: w}
        texts.update((extra_texts or {}).get(w, {}))
        acts.append({"id": f"act-challenge-{i}", "usage": "challenge", "ref": f"w{i}", "ref_kind": "concept",
                     "texts": texts, "tokens": [{"surface": w}], "answer_set": [{"text": w, "kind": "canonical"}],
                     "audio": [], "image": None, "pronunciation": None})
    return {
        "schema": "acorn-export/1",
        "course": {"id": "kb-test-qaa", "lang_key": "qaa", "bcp47": "qaa", "variant_id": "qaa", "title": "kb",
                   "level": 1, "level_id": "kb-test", "speech_script": script, "review_status": ""},
        "scripts": [{"id": script}],
        "units": [{"id": "u1", "lessons": [{"id": "l1", "activities": [{"id": "a1", "type": "words", "steps": [{"id": "s1", "acts": acts}]}]}]}],
        "inventory": {},
        "speakers": [],
    }


# An invented demo table (not any published scheme): "a_" types ā, "q" before
# a word end types a final form "Q".
DEMO = {
    "schema": "acorn-translit/1",
    "id": "demo-ascii",
    "from_script": "Latn",
    "to_script": "latn",
    "match": "longest",
    "rules": [
        {"in": "a_", "out": "ā"},
        {"in": "e_", "out": "ē"},
        {"in": "q", "out": "Q", "at_word_end": True},
        {"in": "n", "out": "ŋ", "unless_next": ["o"]},
    ],
    "inverse": None,
    "tests": [{"in": "a_qa", "out": "āqa"}, {"in": "aq", "out": "aQ"}, {"in": "na no", "out": "ŋa no"}],
}


class DeriveTests(unittest.TestCase):
    def test_letters_marks_and_popovers_come_from_the_course(self):
        profiles = derive_input_profiles(_export(["vīta", "Rōma", "aqua"]))
        self.assertEqual(len(profiles), 1)
        p = profiles[0]
        self.assertEqual(p["script"], "latn")
        self.assertEqual(p["source"], "derived")
        self.assertIn("i", p["letters"])
        self.assertNotIn("ī", p["letters"])
        self.assertEqual(p["marks"], ["\u0304"])
        self.assertEqual(p["popovers"], {"i": ["ī"], "o": ["ō"]})
        self.assertEqual(p["shift"], "case")

    def test_caseless_script_and_second_script(self):
        ex = _export(["ka"], extra_texts={"ka": {"kana": "か"}})
        profiles = derive_input_profiles(ex)
        self.assertEqual([p["script"] for p in profiles], ["latn", "kana"])
        self.assertEqual(profiles[1]["letters"], ["か"])
        self.assertEqual(profiles[1]["shift"], "none")

    def test_stacked_marks_offer_only_seen_combinations(self):
        p = derive_input_profiles(_export(["ἄνθρωπος", "ᾠδή"], script="grek"))[0]
        self.assertIn("α", p["popovers"])
        self.assertEqual(p["popovers"]["α"], ["ἄ"])
        self.assertEqual(p["popovers"]["ω"], ["ᾠ"])
        self.assertIn("\u0345", p["marks"])  # iota subscript seen in ᾠ


class TranslitTests(unittest.TestCase):
    def test_interpreter_longest_match_and_guards(self):
        self.assertEqual(translit.apply(DEMO, "a_e_"), "āē")
        self.assertEqual(translit.run_tests(DEMO), [])

    def test_case_insensitive_tables(self):
        t = dict(DEMO, case_sensitive=False, tests=[])
        self.assertEqual(translit.apply(t, "A_"), "ā")


class BundleTests(unittest.TestCase):
    def _write(self, tmp, tables):
        return write_bundle(_export(["vīta", "aqua"]), Path(tmp) / "kb.acornbundle", translit_tables=tables)

    def test_bundle_carries_profiles_and_tables(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = self._write(tmp, [{"script": "latn", "table": DEMO}])
            report = validate_bundle(out)
            self.assertTrue(report.ok, report.errors)
            prof = json.loads((out / "runtime_profile.json").read_text(encoding="utf-8"))
            kb = prof["keyboard"]
            self.assertEqual(kb["default"], "latn-letters")
            self.assertEqual(kb["profiles"][0]["translit"], ["input/translit/demo-ascii.json"])
            man = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(man["schema_versions"]["acorn-translit"], "1")
            self.assertIn("input/translit/demo-ascii.json", man["hashes"])

    def test_without_tables_there_is_no_translit_version(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = self._write(tmp, None)
            self.assertTrue(validate_bundle(out).ok)
            man = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
            self.assertNotIn("acorn-translit", man["schema_versions"])

    def test_failing_table_test_is_an_error(self):
        bad = dict(DEMO, tests=[{"in": "a_", "out": "a"}])
        with tempfile.TemporaryDirectory() as tmp:
            out = self._write(tmp, [{"script": "latn", "table": bad}])
            report = validate_bundle(out)
            self.assertFalse(report.ok)
            self.assertTrue(any("test failed" in e for e in report.errors), report.errors)

    def test_table_schema_is_checked(self):
        bad = dict(DEMO, rules=[{"in": "", "out": "x"}], tests=[])
        with tempfile.TemporaryDirectory() as tmp:
            report = validate_bundle(self._write(tmp, [{"script": "latn", "table": bad}]))
            self.assertTrue(any("rules/0/in" in e for e in report.errors), report.errors)

    def test_authored_profile_wins_for_its_script(self):
        authored = {"profiles": [{"id": "my-latn", "script": "latn", "letters": ["a", "b"]}]}
        from acornbundle.emit import default_profile
        prof = default_profile("qaa", "qaa")
        prof["keyboard"] = authored
        with tempfile.TemporaryDirectory() as tmp:
            out = write_bundle(_export(["vīta"]), Path(tmp) / "kb.acornbundle", profile=prof)
            self.assertTrue(validate_bundle(out).ok)
            kb = json.loads((out / "runtime_profile.json").read_text(encoding="utf-8"))["keyboard"]
            self.assertEqual([p["id"] for p in kb["profiles"]], ["my-latn"])
            self.assertEqual(kb["profiles"][0]["source"], "authored")


if __name__ == "__main__":
    unittest.main()
