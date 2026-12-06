"""RFC 5646 well-formedness and the duplicate rules (no registry)."""

from __future__ import annotations

import json
import re
from pathlib import Path

import pytest

from exporters.acornbundle import bcp47
from exporters.acornbundle.emit import is_bcp47_key

SCHEMAS = Path(__file__).resolve().parents[3] / "schema"

VALID = [
    "la", "en", "en-US", "es-419", "zh-Hant-TW", "sr-Latn-RS", "de-CH-1901", "sl-rozaj-biske",
    "la-x-classic", "grc-x-attic", "grc-x-erasmus", "la-x-eccl", "qaa-x-baronh", "qaa-Qaaa-x-piqd",
    "x-private", "x-a-b", "zh-yue-HK", "en-a-bbb-x-a-ccc", "en-US-u-ca-japanese", "hy-Latn-IT-arevela",
    "i-klingon", "en-GB-oed", "art-lojban", "zh-min-nan", "LA-X-CLASSIC", "ja-JP-u-ca-japanese-x-t",
    "tlh-x-1", "und", "de-1996",
]

INVALID = [
    "", "l", "la-", "-la", "la--x-a", "la-x", "la-x-", "la-x-toolongsubtag", "la-x-classical",
    "en-a", "en-a-b", "en-US-US-US-US", "de-419-DE", "a-DE", "en_US", "en US", "12", "toolonglang",
    "en-a-bbb-a-ccc", "de-1901-1901", "de-DE-1901-1901", "x", "en-ABCDEFGHI", "i-unknown",
    "zh-abc-def-ghi-jkl",
]


@pytest.mark.parametrize("tag", VALID)
def test_valid_tags(tag):
    assert bcp47.problems(tag) == [], tag
    assert is_bcp47_key(tag)


@pytest.mark.parametrize("tag", INVALID)
def test_invalid_tags(tag):
    assert bcp47.problems(tag), tag
    assert not is_bcp47_key(tag)


def test_duplicate_variants_and_singletons_are_named():
    assert "variant" in bcp47.problems("de-1901-1901")[0]
    assert "singleton" in bcp47.problems("en-a-bbb-a-ccc")[0]


def test_private_use_may_repeat_subtags():
    assert bcp47.is_valid("la-x-aaa-aaa")


def test_schemas_use_the_same_pattern():
    seen = 0
    for name in ("language.schema.json", "acornbundle-manifest-1.schema.json"):
        text = (SCHEMAS / name).read_text(encoding="utf-8")
        for m in re.finditer(r'"pattern": ("(?:[^"\\]|\\.)*")', text):
            pat = json.loads(m.group(1))
            if pat == bcp47.PATTERN or pat.startswith("^(?:(?:[A-Za-z]{2,3}"):
                assert pat == bcp47.PATTERN
                seen += 1
    assert seen == 3


def test_schema_pattern_accepts_private_use_languages():
    jsonschema = pytest.importorskip("jsonschema")
    lang = json.loads((SCHEMAS / "language.schema.json").read_text(encoding="utf-8"))
    sub = {"$ref": "#/properties/language", "$defs": lang.get("$defs", {}), "properties": lang["properties"]}
    for tag in ("la-x-classic", "grc-x-erasmus", "qaa-x-baronh", "en-US"):
        jsonschema.validate(tag, sub)
    with pytest.raises(jsonschema.ValidationError):
        jsonschema.validate("la-x-classical", sub)
