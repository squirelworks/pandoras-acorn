"""Reference interpreter for `acorn-translit/1` tables (doc 29b §6.3).

The app core implements the same rules; this one lets the validator run each
table's own tests and lets authors try a table from Python.
"""

from __future__ import annotations

import unicodedata
from typing import List, Optional, Tuple


def _is_wordish(ch: str) -> bool:
    return unicodedata.category(ch)[0] in ("L", "M")


def apply(table: dict, text: str) -> str:
    """Convert `text` with `table` (longest or first match, guards, NFC result)."""
    rules = table.get("rules") or []
    sensitive = table.get("case_sensitive", True)
    longest = (table.get("match") or "longest") == "longest"
    src = text if sensitive else text.lower()
    keyed: List[Tuple[str, dict]] = [((r["in"] if sensitive else r["in"].lower()), r) for r in rules]
    if longest:
        keyed.sort(key=lambda kr: -len(kr[0]))
    out: List[str] = []
    i = 0
    while i < len(src):
        hit: Optional[Tuple[str, dict]] = None
        for key, rule in keyed:
            if not src.startswith(key, i):
                continue
            nxt = src[i + len(key):]
            if any(nxt.startswith(u if sensitive else u.lower()) for u in rule.get("unless_next") or []):
                continue
            if rule.get("at_word_end") and nxt and _is_wordish(nxt[0]):
                continue
            hit = (key, rule)
            break
        if hit is None:
            out.append(text[i])
            i += 1
        else:
            out.append(hit[1]["out"])
            i += len(hit[0])
    return unicodedata.normalize("NFC", "".join(out))


def run_tests(table: dict) -> List[str]:
    """Return a message per failing test in the table."""
    failures = []
    for t in table.get("tests") or []:
        got = apply(table, t.get("in", ""))
        want = unicodedata.normalize("NFC", t.get("out", ""))
        if got != want:
            failures.append(f"{t.get('in')!r} gave {got!r}, expected {want!r}")
    return failures
