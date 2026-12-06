"""OFL Reserved Font Names for fonts we convert or subset.

A subset or a format conversion is a Modified Version under the SIL OFL 1.1,
and a Modified Version may not use a Reserved Font Name (RFN). This module
reads the RFNs a licence file declares, renames the font in its name table so
that no RFN is used as the font's own name, and writes a plain-language font
note for the disc's licences/. The copyright and licence statements (name IDs
0, 13, 14) are kept as they are, since the OFL requires that.
"""

from __future__ import annotations

import re
from typing import Iterable, List, Optional

_RFN_LINE = re.compile(r"Reserved\s+Font\s+Names?\s+((?:[\"\u201c][^\"\u201d]+[\"\u201d][\s,]*(?:and\s+)?)+)", re.I)
_QUOTED = re.compile(r"[\"\u201c]([^\"\u201d]+)[\"\u201d]")

# Name IDs that give a font its own name; the RFN must not appear in these.
NAME_IDS = (1, 3, 4, 6, 16, 17, 21, 22, 25)


def reserved_font_names(licence_text: str) -> List[str]:
    """RFNs declared after the copyright line (the licence's own boilerplate
    quotes the defined term, not names, and does not match)."""
    out: List[str] = []
    for m in _RFN_LINE.finditer(licence_text or ""):
        for n in _QUOTED.findall(m.group(1)):
            if n.strip() and n.strip() not in out:
                out.append(n.strip())
    return out


def _mentions(text: str, name: str) -> bool:
    return re.search(r"(?<![A-Za-z0-9])" + re.escape(name) + r"(?![a-z])", text or "", re.I) is not None


def name_conflicts(font, rfns: Iterable[str]) -> List[str]:
    """Descriptions of name-table entries that use a Reserved Font Name."""
    out = []
    for rec in font["name"].names:
        if rec.nameID not in NAME_IDS:
            continue
        text = rec.toUnicode()
        for r in rfns:
            if _mentions(text, r):
                out.append(f"name {rec.nameID}: {text!r} uses Reserved Font Name {r!r}")
                break
    return out


def family_of(font) -> str:
    n = font["name"]
    return n.getDebugName(16) or n.getDebugName(1) or ""


def style_of(font) -> str:
    n = font["name"]
    return n.getDebugName(17) or n.getDebugName(2) or "Regular"


def rename_font(font, family: str) -> None:
    """Give the font a new family name (all its own name IDs), keeping legal notices."""
    style = style_of(font)
    ps = re.sub(r"[^A-Za-z0-9]", "", family) + "-" + re.sub(r"[^A-Za-z0-9]", "", style)
    name = font["name"]
    for nid in NAME_IDS:
        name.removeNames(nameID=nid)
    full = family if style == "Regular" else f"{family} {style}"
    for nid, text in ((1, family), (3, f"{ps};modified"), (4, full), (6, ps)):
        name.setName(text, nid, 3, 1, 0x409)
        name.setName(text, nid, 1, 0, 0)


def font_note(entries: List[dict]) -> str:
    """Plain-text note for licences/ about every font on the disc."""
    lines = ["FONTS ON THIS DISC", "", ]
    for e in entries:
        lines.append(f"- {e['family']} ({e['file']})")
        src = e.get("source_family")
        if src:
            lines.append(f"  Derived from: {src}" + (f", {e['source_version']}" if e.get("source_version") else ""))
        if e.get("copyright"):
            lines.append(f"  {e['copyright']}")
        lines.append(f"  Licence: {e.get('licence_file') or 'see licences/'}")
        mods = []
        if e.get("subset"):
            mods.append("cut down to the characters this course uses")
        if e.get("converted"):
            mods.append("converted to WOFF2")
        if mods:
            lines.append(f"  Changes: {', '.join(mods)}. This is a Modified Version under the licence.")
        rfns = e.get("reserved_names") or []
        if rfns:
            quoted = ", ".join(f'"{r}"' for r in rfns)
            lines.append(f"  The licence reserves the font names {quoted}. Because this copy is modified,"
                         f" it is named \"{e['family']}\" instead; the copyright and licence text are unchanged.")
        else:
            lines.append("  The licence declares no Reserved Font Name; the original name is kept.")
        lines.append("")
    lines.append("The full licence text for each font is in this folder. Fonts stay under their own licence; "
                 "the course content has its own (see CONTENT-NOTE.txt).")
    return "\n".join(lines) + "\n"


def licence_text_of(font_entry: dict) -> Optional[str]:
    if font_entry.get("licence_bytes"):
        return font_entry["licence_bytes"].decode("utf-8", "replace")
    p = font_entry.get("licence_path")
    if p:
        try:
            with open(p, encoding="utf-8", errors="replace") as fh:
                return fh.read()
        except OSError:
            return None
    return None
