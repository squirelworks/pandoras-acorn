"""Input profiles for the on-screen keyboard, derived from the course itself.

A profile lists the base letters a course uses, the combining marks it needs,
and for each base letter the composed forms that actually occur (so the
keyboard never offers an impossible stack). Nothing here knows a language:
it reads the acts' texts and answers.
"""

from __future__ import annotations

import re
import unicodedata
from typing import Dict, Iterable, List, Optional, Tuple

_ID = re.compile(r"[^a-z0-9-]+")


def _acts(export: dict) -> Iterable[dict]:
    for unit in export.get("units") or []:
        for les in unit.get("lessons") or []:
            for acti in les.get("activities") or []:
                for st in acti.get("steps") or []:
                    yield from st.get("acts") or []


def _profile_id(script: str) -> str:
    return (_ID.sub("-", script.lower()).strip("-") or "script") + "-letters"


def derive_input_profiles(export: dict) -> List[dict]:
    """One `derived` profile per script that has text in the course."""
    speech = (export.get("course") or {}).get("speech_script")
    texts: Dict[str, List[str]] = {}
    for act in _acts(export):
        for sid, tx in (act.get("texts") or {}).items():
            texts.setdefault(str(sid), []).append(str(tx))
        if speech:
            for ans in act.get("answer_set") or []:
                texts.setdefault(str(speech), []).append(str(ans.get("text") or ""))
    profiles = []
    for script in sorted(texts, key=lambda s: (s != speech, s)):
        letters, marks, punct = set(), set(), set()
        popovers: Dict[str, set] = {}
        has_case = False
        for text in texts[script]:
            for ch in unicodedata.normalize("NFC", text):
                cat = unicodedata.category(ch)
                if cat.startswith("P"):
                    punct.add(ch)
                    continue
                if not (cat.startswith("L") or cat.startswith("M")):
                    continue
                if ch.lower() != ch.upper():
                    has_case = True
                low = ch.lower() if len(ch.lower()) == 1 else ch
                parts = unicodedata.normalize("NFD", low)
                base, extra = parts[0], parts[1:]
                if unicodedata.category(base).startswith("M"):
                    marks.add(base)
                    continue
                letters.add(base)
                for m in extra:
                    marks.add(m)
                if extra:
                    popovers.setdefault(base, set()).add(unicodedata.normalize("NFC", low))
        if not letters:
            continue
        profiles.append({
            "id": _profile_id(script),
            "script": script,
            "source": "derived",
            "letters": sorted(letters),
            "shift": "case" if has_case else "none",
            "marks": sorted(marks),
            "popovers": {b: sorted(v) for b, v in sorted(popovers.items())},
            "punctuation": sorted(punct),
            "translit": [],
        })
    return profiles


def attach_translit(profiles: List[dict], refs: List[Tuple[Optional[str], str]]) -> None:
    """Point profiles at translit tables: (course script id or None for every script, bundle path)."""
    for script, rel in refs:
        for p in profiles:
            if script is None or p["script"] == script:
                if rel not in p.setdefault("translit", []):
                    p["translit"].append(rel)


def build_keyboard(export: dict, authored: Optional[dict], refs: List[Tuple[Optional[str], str]]) -> dict:
    """Authored profiles win per script; derived ones fill the rest."""
    authored = authored or {}
    profiles = [dict(p, source=p.get("source", "authored")) for p in authored.get("profiles") or []]
    have = {p.get("script") for p in profiles}
    profiles += [p for p in derive_input_profiles(export) if p["script"] not in have]
    attach_translit(profiles, refs)
    if not profiles:
        return {}
    out = {k: v for k, v in authored.items() if k != "profiles"}
    out["profiles"] = profiles
    out.setdefault("default", profiles[0]["id"])
    return out
