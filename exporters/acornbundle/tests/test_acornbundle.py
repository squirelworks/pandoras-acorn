"""Unit tests for the public, app-neutral acornbundle emitter."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "exporters"))

from acornbundle.emit import compile_export, emit_from_paths, write_bundle  # noqa: E402
from acornbundle.validate import validate_bundle  # noqa: E402


def _docs():
    import yaml
    level = yaml.safe_load((ROOT / "curriculum" / "sample-words-1" / "level.yaml").read_text(encoding="utf-8"))
    language = yaml.safe_load((ROOT / "langs" / "en-US" / "content.yaml").read_text(encoding="utf-8"))
    return level, language


class CompileExportTests(unittest.TestCase):
    def test_sample_compiles_nfc_and_forms(self):
        level, language = _docs()
        export = compile_export(level, language)
        self.assertEqual(export["schema"], "acorn-export/1")
        self.assertEqual(export["course"]["id"], "sample-words-1-en-US")
        self.assertEqual(export["course"]["bcp47"], "en-US")
        self.assertEqual(export["course"]["lang_key"], "en")
        # fish has a forms: [a fish, fish] entry; canonical is "a fish"
        acts = []
        for u in export["units"]:
            for les in u["lessons"]:
                for acti in les["activities"]:
                    for st in acti["steps"]:
                        acts.extend(st["acts"])
        fish = [a for a in acts if a["ref"] == "fish"]
        self.assertTrue(fish)
        texts = {ans["text"] for ans in fish[0]["answer_set"]}
        self.assertIn("a fish", texts)
        self.assertIn("fish", texts)
        # given vs challenge
        self.assertTrue(any(a["usage"] == "given" for a in acts))
        self.assertTrue(any(a["usage"] == "challenge" for a in acts))
        for a in acts:
            for t in a["texts"].values():
                import unicodedata
                self.assertEqual(t, unicodedata.normalize("NFC", t))

    def test_rejects_wrong_schema(self):
        with self.assertRaises(ValueError):
            compile_export({"schema": "nope", "id": "x", "units": []},
                           {"schema": "acorn-language/1", "language": "en"})


class BundleRoundtripTests(unittest.TestCase):
    def test_emit_and_validate_sample_without_media(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "sample-words-1-en-US.acornbundle"
            emit_from_paths(
                ROOT / "curriculum" / "sample-words-1" / "level.yaml",
                ROOT / "langs" / "en-US" / "content.yaml",
                out,
            )
            self.assertTrue((out / "manifest.json").is_file())
            self.assertTrue((out / "content" / "course.json").is_file())
            self.assertTrue((out / "extras" / "app-extras.json").is_file())
            self.assertTrue((out / "runtime_profile.json").is_file())
            report = validate_bundle(out)
            self.assertEqual(report.errors, [], report.errors)
            manifest = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(manifest["schema"], "acornbundle-manifest/1")
            self.assertEqual(manifest["family"], "sample-words-1")
            self.assertEqual(manifest["variant"], "en-US")
            self.assertEqual(manifest["id_aliases"], {})
            self.assertIn("content/course.json", manifest["hashes"])
            self.assertNotIn("manifest.json", manifest["hashes"])
            extras = json.loads((out / "extras" / "app-extras.json").read_text(encoding="utf-8"))
            self.assertEqual(extras["schema"], "acorn-app-extras/1")
            self.assertEqual(extras["grammar_notes"], [])
            profile = json.loads((out / "runtime_profile.json").read_text(encoding="utf-8"))
            self.assertEqual(profile["normalization"]["store"], "NFC")
            self.assertEqual(profile["tokenizer"]["kind"], "whitespace")

    def test_hash_mismatch_is_caught(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "b.acornbundle"
            emit_from_paths(
                ROOT / "curriculum" / "sample-words-1" / "level.yaml",
                ROOT / "langs" / "en-US" / "content.yaml",
                out,
            )
            (out / "content" / "course.json").write_text(
                (out / "content" / "course.json").read_text(encoding="utf-8") + " ",
                encoding="utf-8",
            )
            report = validate_bundle(out)
            self.assertTrue(any("hash mismatch" in e for e in report.errors))

    def test_write_bundle_rewrites_media_refs(self):
        level, language = _docs()
        export = compile_export(level, language)
        png = b"\x89PNG\r\n\x1a\n" + b"\x00" * 8
        wav_header = (
            b"RIFF" + (36 + 16).to_bytes(4, "little") + b"WAVE"
            + b"fmt " + (16).to_bytes(4, "little")
            + (1).to_bytes(2, "little") + (1).to_bytes(2, "little")
            + (8000).to_bytes(4, "little") + (16000).to_bytes(4, "little")
            + (2).to_bytes(2, "little") + (16).to_bytes(2, "little")
            + b"data" + (16).to_bytes(4, "little") + b"\x00" * 16
        )
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp) / "src"
            src.mkdir()
            img = src / "apple.png"
            aud = src / "apple-a.wav"
            # A tiny valid-enough PNG is not required; if Pillow rejects it,
            # the emitter stores the original bytes.
            img.write_bytes(png)
            aud.write_bytes(wav_header)
            out = Path(tmp) / "b.acornbundle"
            write_bundle(export, out, media_files={"images/apple.png": img, "audio/apple-a.wav": aud})
            course = json.loads((out / "content" / "course.json").read_text(encoding="utf-8"))
            refs = []
            for u in course["units"]:
                for les in u["lessons"]:
                    for acti in les["activities"]:
                        for st in acti["steps"]:
                            for act in st["acts"]:
                                if act.get("image"):
                                    refs.append(act["image"])
                                for t in act.get("audio") or []:
                                    if t.get("file"):
                                        refs.append(t["file"])
            rewritten = [r for r in refs if r.startswith("media/")]
            self.assertTrue(rewritten, refs)
            for r in rewritten:
                self.assertTrue((out / r).is_file(), r)
            report = validate_bundle(out)
            self.assertEqual(report.errors, [], report.errors)


class TakeSourceTests(unittest.TestCase):
    def test_source_defaults_to_synthetic_and_human_is_carried(self):
        level, language = _docs()
        language["items"]["apple"]["audio"] = [
            {"speaker": "a", "file": "audio/apple-a.wav"},
            {"speaker": "b", "source": "human", "file": "rec/apple.wav", "licence": "CC BY 4.0",
             "attribution": "A. Reader", "alignment": [{"text": "an", "start_ms": 0, "end_ms": 90},
                                                      {"text": "apple", "start_ms": 90, "end_ms": 600}]},
        ]
        export = compile_export(level, language)
        acts = [a for u in export["units"] for les in u["lessons"] for ac in les["activities"]
                for st in ac["steps"] for a in st["acts"] if a["ref"] == "apple"]
        takes = acts[0]["audio"]
        self.assertEqual([t["source"] for t in takes], ["synthetic", "human"])
        self.assertEqual(takes[1]["licence"], "CC BY 4.0")
        self.assertEqual(takes[1]["alignment"][1]["text"], "apple")

    def test_validator_flags_bad_source_and_human_without_file(self):
        level, language = _docs()
        export = compile_export(level, language)
        act = export["units"][0]["lessons"][0]["activities"][0]["steps"][0]["acts"][0]
        act["audio"] = [{"speaker": "a", "source": "robot", "file": None},
                        {"speaker": "b", "source": "human", "file": None}]
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "b.acornbundle"
            write_bundle(export, out)
            errs = validate_bundle(out).errors
        self.assertTrue(any("must be synthetic or human" in e for e in errs), errs)
        self.assertTrue(any("human take without a file" in e for e in errs), errs)

    def test_language_schema_requires_file_for_human_take(self):
        import jsonschema
        schema = json.loads((ROOT / "schema" / "language.schema.json").read_text(encoding="utf-8"))
        base = {"schema": "acorn-language/1", "level": "x", "language": "en",
                "speakers": [{"id": "a"}], "items": {"apple": {"text": "apple", "audio": []}}}
        ok = json.loads(json.dumps(base)); ok["items"]["apple"]["audio"] = [
            {"speaker": "a", "source": "human", "file": "r.wav", "licence": "CC0"}]
        bad = json.loads(json.dumps(base)); bad["items"]["apple"]["audio"] = [{"speaker": "a", "source": "human"}]
        worse = json.loads(json.dumps(base)); worse["items"]["apple"]["audio"] = [{"speaker": "a", "source": "robot"}]
        v = jsonschema.Draft202012Validator(schema)
        self.assertEqual(list(v.iter_errors(ok)), [])
        self.assertTrue(list(v.iter_errors(bad)))
        self.assertTrue(list(v.iter_errors(worse)))




FIXTURE = ROOT / "exporters" / "acornbundle" / "tests" / "fixtures" / "disc-labels"


class DiscLabelTests(unittest.TestCase):
    def test_existing_bundle_still_validates_without_new_fields(self):
        import jsonschema
        schema = json.loads((ROOT / "schema" / "acornbundle-manifest-1.schema.json").read_text(encoding="utf-8"))
        minimal = {
            "schema": "acornbundle-manifest/1",
            "id": "sample-words-1-en-US",
            "family": "sample-words-1",
            "variant": "en-US",
            "content_version": "1.0.0",
            "schema_versions": {},
            "hashes": {},
        }
        self.assertEqual(list(jsonschema.Draft202012Validator(schema).iter_errors(minimal)), [])

    def test_fixture_copies_names_notices_and_licence_pointers(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "disc-labels.acornbundle"
            emit_from_paths(FIXTURE / "level.yaml", FIXTURE / "content.yaml", out)
            # drop a licence note so the emitter can point at it
            (out / "licences" / "CONTENT-NOTE.txt").write_text("CC BY 4.0\n", encoding="utf-8")
            # re-emit with the same export but a licence payload
            level, language = _load_fixture()
            export = compile_export(level, language)
            out = write_bundle(export, out, licences=[("CONTENT-NOTE.txt", b"CC BY 4.0\n")])
            report = validate_bundle(out)
            self.assertEqual(report.errors, [], report.errors)
            manifest = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(manifest["names"]["display_name"], "Example Tongue")
            self.assertEqual(manifest["names"]["native_name"], "Examplish")
            self.assertEqual(manifest["names"]["display_names"]["ja"], "サンプル語")
            self.assertIn("disc labels and notices", manifest["description"]["en"])
            notice = next(n for n in manifest["notices"] if n["id"] == "not-affiliated")
            self.assertEqual(notice["kind"], "disclaimer")
            self.assertTrue(notice["must_display"])
            self.assertIn("not affiliated", notice["text"]["en"])
            self.assertTrue(notice["text"]["en"].startswith("This course is not affiliated"))
            # no franchise-specific names in the public fixture
            blob = json.dumps(manifest, ensure_ascii=False).lower()
            for banned in ("klingon", "tlhingan", "paramount", "cbs", "star trek", "star-trek"):
                self.assertNotIn(banned, blob)
            self.assertEqual(manifest["licences"]["summary"], "licences/CONTENT-NOTE.txt")
            self.assertIn("licences/CONTENT-NOTE.txt", manifest["licences"]["files"])
            # language schema accepts the fixture
            import jsonschema
            schema = json.loads((ROOT / "schema" / "language.schema.json").read_text(encoding="utf-8"))
            doc = __import__("yaml").safe_load((FIXTURE / "content.yaml").read_text(encoding="utf-8"))
            self.assertEqual(list(jsonschema.Draft202012Validator(schema).iter_errors(doc)), [])

    def test_title_fills_display_name_when_omitted(self):
        level, language = _docs()
        export = compile_export(level, language)
        self.assertEqual(export["course"]["names"]["display_name"], language["title"])
        with tempfile.TemporaryDirectory() as tmp:
            out = write_bundle(export, Path(tmp) / "b.acornbundle")
            manifest = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(manifest["names"]["display_name"], "Everyday things")
            self.assertNotIn("notices", manifest)
            self.assertEqual(validate_bundle(out).errors, [])

    def test_validator_flags_bad_locale_and_must_display_without_text(self):
        level, language = _load_fixture()
        export = compile_export(level, language)
        with tempfile.TemporaryDirectory() as tmp:
            out = write_bundle(export, Path(tmp) / "bad-locale.acornbundle")
            manifest = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
            manifest["description"] = {"en_US": "underscore is not a BCP 47 tag"}
            (out / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
            errs = validate_bundle(out).errors
            self.assertTrue(any("BCP 47" in e and "en_US" in e for e in errs), errs)

        with tempfile.TemporaryDirectory() as tmp:
            out = write_bundle(export, Path(tmp) / "empty-notice.acornbundle")
            manifest = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
            manifest["notices"] = [{"id": "not-affiliated", "kind": "disclaimer",
                                    "must_display": True, "text": {}}]
            (out / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
            errs = validate_bundle(out).errors
            self.assertTrue(any("must_display" in e for e in errs), errs)


def _load_fixture():
    import yaml
    level = yaml.safe_load((FIXTURE / "level.yaml").read_text(encoding="utf-8"))
    language = yaml.safe_load((FIXTURE / "content.yaml").read_text(encoding="utf-8"))
    return level, language


if __name__ == "__main__":
    unittest.main()
