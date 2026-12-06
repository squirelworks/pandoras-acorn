"""BCP 47 / RFC 5646 language tags: the well-formed grammar of section 2.1
(ABNF, including private-use, singleton extensions and grandfathered tags)
plus the duplicate rules of section 2.2.5 that need no registry.

This does not consult the IANA subtag registry, so a well-formed tag with an
unregistered language, script or region still passes. Tags compare
case-insensitively, as the RFC says.
"""

from __future__ import annotations

import re
from typing import List

_A = "[A-Za-z]"
_AN = "[A-Za-z0-9]"
# 'x' is the private-use singleton and is excluded from extension singletons.
_SINGLETON = "[0-9A-WY-Za-wy-z]"

_LANGUAGE = f"(?:{_A}{{2,3}}(?:-{_A}{{3}}){{0,3}}|{_A}{{4}}|{_A}{{5,8}})"
_SCRIPT = f"(?:-{_A}{{4}})?"
_REGION = f"(?:-(?:{_A}{{2}}|[0-9]{{3}}))?"
_VARIANT = f"(?:-(?:{_AN}{{5,8}}|[0-9]{_AN}{{3}}))*"
_EXTENSION = f"(?:-{_SINGLETON}(?:-{_AN}{{2,8}})+)*"
_PRIVATE_TAIL = f"(?:-[xX](?:-{_AN}{{1,8}})+)?"
_PRIVATE = f"[xX](?:-{_AN}{{1,8}})+"

# RFC 5646 section 2.2.8 irregular grandfathered tags (the regular ones fit the grammar above).
IRREGULAR = (
    "en-GB-oed", "i-ami", "i-bnn", "i-default", "i-enochian", "i-hak", "i-klingon", "i-lux",
    "i-mingo", "i-navajo", "i-pwn", "i-tao", "i-tay", "i-tsu", "sgn-BE-FR", "sgn-BE-NL", "sgn-CH-DE",
)


def _ci(word: str) -> str:
    return "".join(f"[{c.lower()}{c.upper()}]" if c.isalpha() else re.escape(c) for c in word)


_GRANDFATHERED = "|".join(_ci(t) for t in IRREGULAR)

#: Pattern (no flags needed) usable in Python and in JSON Schema `pattern`.
PATTERN = (
    f"^(?:{_LANGUAGE}{_SCRIPT}{_REGION}{_VARIANT}{_EXTENSION}{_PRIVATE_TAIL}|{_PRIVATE}|{_GRANDFATHERED})$"
)
_RE = re.compile(PATTERN)


def problems(tag: str) -> List[str]:
    """Why `tag` is not a valid-structure BCP 47 tag (empty list when it is)."""
    if not isinstance(tag, str) or not tag:
        return ["empty tag"]
    if not _RE.match(tag):
        return [f"{tag!r} is not a well-formed BCP 47 tag (RFC 5646 section 2.1)"]
    if tag.lower() in {t.lower() for t in IRREGULAR}:
        return []
    out: List[str] = []
    parts = tag.lower().split("-")
    # private use runs from "x" to the end; it is not subject to the duplicate rules
    body = parts[: parts.index("x")] if "x" in parts else parts
    singles = [p for p in body if len(p) == 1]
    for s in sorted(set(singles)):
        if singles.count(s) > 1:
            out.append(f"{tag!r} repeats the singleton {s!r}")
    # variants: 5-8 alnum, or digit + 3 alnum, outside extensions
    ext_at = next((i for i, p in enumerate(body) if len(p) == 1), len(body))
    variants = [p for p in body[1:ext_at] if (5 <= len(p) <= 8) or (len(p) == 4 and p[0].isdigit())]
    for v in sorted(set(variants)):
        if variants.count(v) > 1:
            out.append(f"{tag!r} repeats the variant {v!r}")
    return out


def is_valid(tag: str) -> bool:
    return not problems(tag)
