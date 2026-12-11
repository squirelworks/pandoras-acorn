"""Compile acorn-level/1 + acorn-language/1 into acorn-export/1, and write a bundle."""

from __future__ import annotations

import hashlib
import re
import json
import os
import shutil
import subprocess
import unicodedata
from pathlib import Path
from typing import Any, Dict, Iterable, List, Optional, Tuple

from .keyboard import build_keyboard

ROOT = Path(__file__).resolve().parents[2]  # repository root
SCHEMA_DIR = ROOT / "schema"


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


def _load_doc(path: Path) -> dict:
    text = path.read_text(encoding="utf-8")
    if path.suffix.lower() in {".yaml", ".yml"}:
        import yaml  # type: ignore
        data = yaml.safe_load(text)
    else:
        data = json.loads(text)
    if not isinstance(data, dict):
        raise ValueError(f"{path}: expected a mapping")
    return data


def _nfc(text: str) -> str:
    return unicodedata.normalize("NFC", text or "")



# BCP 47 tags (RFC 5646 grammar; see bcp47.py), used for UI-locale keys and course tags.
from . import bcp47 as _bcp47
from . import fontlicence
BCP47_KEY = re.compile(_bcp47.PATTERN)

NOTICE_KINDS = ("legal", "disclaimer", "attribution", "other")
_SUMMARY_NAMES = ("CONTENT-NOTE.txt", "LICENSE-CONTENT.txt", "CONTENT-LICENCE.txt")
_ATTRIBUTION_NAMES = ("AUDIO-PROVENANCE.txt", "ATTRIBUTION.txt")


def is_bcp47_key(tag: str) -> bool:
    return bool(tag) and _bcp47.is_valid(tag)


def _as_localized(value, default_tag: str = "en") -> Optional[dict]:
    """Accept a {locale: text} map, or a bare string (filed under default_tag)."""
    if isinstance(value, str) and value.strip():
        return {default_tag: value.strip()}
    if isinstance(value, dict) and value:
        return {str(k): str(v) for k, v in value.items() if str(v).strip()}
    return None


def presentation_from_source(language: dict) -> dict:
    """Names, description, notices and licence pointers authored on acorn-language/1.

    Missing fields are omitted so existing language files stay valid. `title` is
    used as the default display_name when `display_name` is not set.
    """
    out: dict = {}
    names: dict = {}
    display = language.get("display_name") or language.get("title")
    if display:
        names["display_name"] = str(display)
    if language.get("native_name"):
        names["native_name"] = str(language["native_name"])
    loc = _as_localized(language.get("display_names"))
    if loc:
        names["display_names"] = loc
    if names:
        out["names"] = names
    desc = _as_localized(language.get("description"),
                         default_tag=str(language.get("language") or "en"))
    if desc:
        out["description"] = desc
    notices = []
    for raw in language.get("notices") or []:
        if not isinstance(raw, dict):
            continue
        text = _as_localized(raw.get("text")) or {}
        notices.append({
            "id": str(raw.get("id") or ""),
            "kind": str(raw.get("kind") or "other"),
            "text": text,
            "must_display": bool(raw.get("must_display", False)),
        })
    if notices:
        out["notices"] = notices
    lic = language.get("licences")
    if isinstance(lic, dict):
        pointers = {k: str(lic[k]) for k in ("summary", "attribution") if lic.get(k)}
        if pointers:
            out["licences"] = pointers
    return out


def _licence_rel(path: str) -> str:
    path = path.replace("\\", "/").lstrip("/")
    if not path.startswith("licences/"):
        path = "licences/" + path
    return path


def licence_pointers(licences_dir: Path, authored: Optional[dict] = None) -> dict:
    """Pointers at files under licences/, plus the complete file list."""
    files = []
    if licences_dir.is_dir():
        files = sorted(
            f"licences/{p.name}" for p in licences_dir.iterdir()
            if p.is_file() and not p.name.startswith(".")
        )
    if not files and not authored:
        return {}
    by_name = {Path(f).name: f for f in files}

    def resolve(value: Optional[str], conventional: tuple) -> Optional[str]:
        if value:
            return _licence_rel(value)
        for name in conventional:
            if name in by_name:
                return by_name[name]
        return None

    authored = authored or {}
    out: dict = {}
    summary = resolve(authored.get("summary"), _SUMMARY_NAMES)
    attrib = resolve(authored.get("attribution"), _ATTRIBUTION_NAMES)
    if summary:
        out["summary"] = summary
    if attrib:
        out["attribution"] = attrib
    if files:
        out["files"] = files
    return out


def compile_export(level: dict, language: dict, *, texts_key: str = "text") -> dict:
    """Resolve a level + language document into one acorn-export/1 object.

    Each act carries NFC text for the default script, an answer_set (canonical
    text plus any `forms`), whitespace tokens, and optional media refs (paths
    as authored; write_bundle rewrites them to content hashes).
    """
    if level.get("schema") != "acorn-level/1":
        raise ValueError("level document must have schema acorn-level/1")
    if language.get("schema") != "acorn-language/1":
        raise ValueError("language document must have schema acorn-language/1")
    items = language.get("items") or {}
    sentences = language.get("sentences") or {}
    bcp47 = str(language.get("language") or "")
    lang_key = bcp47.split("-")[0].lower() if bcp47 else ""
    level_id = str(level.get("id") or "")
    course_id = f"{level_id}-{bcp47}" if bcp47 else level_id
    speech_script = language.get("speechScript") or "default"
    scripts = language.get("scripts") or [{"id": speech_script}]
    lang_direction = language.get("direction")

    def entry_text(entry: dict) -> str:
        return _nfc(str(entry.get(texts_key) or entry.get("text") or ""))

    def answer_set(entry: dict) -> list:
        canon = entry_text(entry)
        out = [{"text": canon, "kind": "canonical"}]
        for form in entry.get("forms") or []:
            t = _nfc(str(form))
            if t and t != canon:
                out.append({"text": t, "kind": "form"})
        return out

    def tokens(text: str, ipa: Optional[list] = None) -> list:
        words = text.split()
        out = []
        for i, w in enumerate(words):
            row = {"surface": w}
            if ipa and i < len(ipa):
                row["ipa"] = ipa[i]
            out.append(row)
        return out

    def audio_refs(entry: dict) -> list:
        takes = []
        for t in entry.get("audio") or []:
            row = {
                "speaker": t.get("speaker"),
                "pace": t.get("pace") or "1.0",
                "source": t.get("source") or "synthetic",   # synthetic | human
                "file": t.get("file"),
                "alignment": t.get("alignment") or [],
            }
            for k in ("licence", "attribution"):
                if t.get(k):
                    row[k] = t[k]
            takes.append(row)
        return takes

    def act_for(ref: str, kind: str, usage: str, seq: int) -> dict:
        if kind == "concept":
            entry = items[ref]
            image = None
            for c in level.get("concepts") or []:
                if c.get("id") == ref:
                    image = c.get("image")
                    break
        else:
            entry = sentences[ref]
            image = None
        text = entry_text(entry)
        texts = {speech_script: text}
        # optional per-script phrases (acorn-language/1 `texts` map)
        for sid, tx in (entry.get("texts") or {}).items():
            texts[str(sid)] = _nfc(str(tx))
        return {
            "id": f"act-{usage}-{seq}",
            "usage": usage,
            "ref": ref,
            "ref_kind": kind,
            "texts": texts,
            "tokens": tokens(text),
            "answer_set": answer_set(entry),
            "audio": audio_refs(entry),
            "image": image,
            "pronunciation": ({"ipa": entry["ipa"]} if entry.get("ipa") else None),
        }

    units = []
    for u in level.get("units") or []:
        lessons = []
        for les in u.get("lessons") or []:
            activities = []
            for act in les.get("activities") or []:
                steps = []
                for st in act.get("steps") or []:
                    acts, n = [], 0
                    for usage, key in (("given", "present"), ("challenge", "practice")):
                        block = st.get(key) or {}
                        for cid in block.get("concepts") or []:
                            n += 1
                            acts.append(act_for(cid, "concept", usage, n))
                        for sid in block.get("sentences") or []:
                            n += 1
                            acts.append(act_for(sid, "sentence", usage, n))
                    steps.append({"id": str(st.get("id")), "acts": acts})
                activities.append({"id": str(act.get("id")), "type": str(act.get("type")), "steps": steps})
            lessons.append({"id": str(les.get("id")), "activities": activities})
        units.append({"id": str(u.get("id")), "lessons": lessons})

    inventory = {}
    bag = set()
    for it in items.values():
        bag.update(entry_text(it))
        for tx in (it.get("texts") or {}).values():
            bag.update(str(tx))
    inventory[speech_script] = "".join(sorted(bag))

    export = {
        "schema": "acorn-export/1",
        "course": {
            "id": course_id,
            "lang_key": lang_key,
            "bcp47": bcp47,
            "variant_id": language.get("variant_id") or bcp47,
            "title": language.get("title") or course_id,
            "level": int(level.get("level") or 1),
            "level_id": level_id,
            "speech_script": speech_script,
            "review_status": language.get("reviewStatus") or language.get("review_status") or "",
        },
        "scripts": [_script_entry(s, speech_script, lang_direction) for s in scripts],
        "units": units,
        "inventory": inventory,
        "speakers": language.get("speakers") or [],
    }
    # Disc labels live on the course object so write_bundle can copy them
    # into the manifest; they are optional and existing files omit them.
    export["course"].update(presentation_from_source(language))
    return export




def _script_entry(s, speech_script: str, lang_direction: Optional[str]) -> dict:
    """{"id"} plus an authored direction (script's own, else the language's for the speech script)."""
    sid = s.get("id") if isinstance(s, dict) else s
    out = {"id": sid}
    direction = (s.get("direction") if isinstance(s, dict) else None) or (lang_direction if sid == speech_script else None)
    if direction:
        out["direction"] = direction
    if isinstance(s, dict) and isinstance(s.get("ruby"), dict):
        out["ruby"] = dict(s["ruby"])
    return out


def apply_directions(export: dict, profile: dict) -> None:
    """Copy authored script directions from the export into the runtime profile."""
    speech = (export.get("course") or {}).get("speech_script")
    scripts = profile.get("scripts") if isinstance(profile.get("scripts"), dict) else {}
    for s in export.get("scripts") or []:
        if isinstance(s, dict) and s.get("id") and s.get("direction"):
            scripts.setdefault(str(s["id"]), {})["direction"] = s["direction"]
        if isinstance(s, dict) and s.get("id") and isinstance(s.get("ruby"), dict):
            scripts.setdefault(str(s["id"]), {})["ruby"] = dict(s["ruby"])
    if scripts:
        profile["scripts"] = scripts
    if speech and scripts.get(speech, {}).get("direction") and "direction" not in profile:
        profile["direction"] = scripts[speech]["direction"]


def default_extras() -> dict:
    return {
        "schema": "acorn-app-extras/1",
        "grammar_notes": [],
        "readings": [],
        "culture_notes": [],
        "contrast_sets": [],
        "drill_specs": [],
    }


def default_profile(bcp47: str, lang_key: str = "", g2p: Any = None) -> dict:
    return {
        "schema": "runtime-profile/1",
        "lang_key": lang_key or (bcp47.split("-")[0].lower() if bcp47 else ""),
        "bcp47": bcp47,
        "normalization": {"store": "NFC"},
        "fold": {"profiles": {"strict": [], "loose": ["case(simple)"]}},
        "tokenizer": {"kind": "whitespace"},
        "font_chain": [],
        "g2p": g2p,
        "keyboard": {},
        "vectors": {},
    }


def _convert_image(src: Path) -> Tuple[bytes, str]:
    """Return (bytes, ext). Prefer WebP; fall back to the original file."""
    if src.suffix.lower() == ".webp":
        return src.read_bytes(), "webp"
    try:
        from PIL import Image
        import io
        im = Image.open(src)
        if im.mode not in ("RGB", "RGBA"):
            im = im.convert("RGBA" if "A" in im.getbands() else "RGB")
        buf = io.BytesIO()
        im.save(buf, format="WEBP", quality=80, method=4)
        return buf.getvalue(), "webp"
    except Exception:
        return src.read_bytes(), src.suffix.lower().lstrip(".") or "bin"


def _convert_audio(src: Path) -> Tuple[bytes, str]:
    """Return (bytes, ext). Prefer Opus via ffmpeg; fall back to the original file."""
    if src.suffix.lower() in {".opus", ".ogg"}:
        return src.read_bytes(), "opus" if src.suffix.lower() == ".opus" else "ogg"
    ffmpeg = shutil.which("ffmpeg")
    if ffmpeg:
        import tempfile
        with tempfile.NamedTemporaryFile(suffix=".opus", delete=False) as tmp:
            out = tmp.name
        try:
            r = subprocess.run(
                [ffmpeg, "-hide_banner", "-loglevel", "error", "-y", "-i", str(src),
                 "-c:a", "libopus", "-b:a", "24k", out],
                capture_output=True, text=True)
            if r.returncode == 0 and os.path.getsize(out) > 0:
                data = Path(out).read_bytes()
                return data, "opus"
        finally:
            if os.path.exists(out):
                os.unlink(out)
    return src.read_bytes(), src.suffix.lower().lstrip(".") or "bin"


def subset_font(src: Path, text: str, rename: Optional[str] = None) -> bytes:
    """WOFF2 subset of `src` keeping only the glyphs for `text` (all layout
    features kept, so shaping and `locl` glyph forms still work)."""
    from fontTools import subset  # type: ignore
    opts = subset.Options()
    opts.flavor = "woff2"
    opts.layout_features = ["*"]
    opts.name_IDs = ["*"]
    opts.name_languages = ["*"]
    opts.notdef_outline = True
    opts.glyph_names = False
    font = subset.load_font(str(src), opts)
    sub = subset.Subsetter(opts)
    sub.populate(text=text)
    sub.subset(font)
    if rename:
        fontlicence.rename_font(font, rename)
    import io
    buf = io.BytesIO()
    subset.save_font(font, buf, opts)
    return buf.getvalue()


# Neutral descriptions for our renamed copies (name ID 10), where the upstream text names a franchise.
FONT_DESCRIPTIONS = {"AcornPiqad": "A simple pIqaD typeface"}


def _set_font_description(data: bytes, ext: str, text: str) -> bytes:
    import io
    from fontTools.ttLib import TTFont
    font = TTFont(io.BytesIO(data))
    name = font["name"]
    platforms = {(r.platformID, r.platEncID, r.langID) for r in name.names if r.nameID == 10} or {(3, 1, 0x409), (1, 0, 0)}
    for plat, enc, lang in sorted(platforms):
        name.setName(text, 10, plat, enc, lang)
    buf = io.BytesIO()
    if ext == "woff2":
        font.flavor = "woff2"
    font.save(buf)
    return buf.getvalue()


def _convert_font(src: Path, subset_text: Optional[str] = None, rename: Optional[str] = None) -> Tuple[bytes, str]:
    if subset_text:
        return subset_font(src, subset_text, rename), "woff2"
    if src.suffix.lower() == ".woff2" and not rename:
        return src.read_bytes(), "woff2"
    try:
        from fontTools.ttLib import TTFont
        import io
        font = TTFont(str(src))
        if rename:
            fontlicence.rename_font(font, rename)
        font.flavor = "woff2"
        buf = io.BytesIO()
        font.save(buf)
        return buf.getvalue(), "woff2"
    except Exception:
        if rename:
            raise
        return src.read_bytes(), src.suffix.lower().lstrip(".") or "ttf"


def write_bundle(
    export: dict,
    out_dir: str | Path,
    *,
    extras: Optional[dict] = None,
    profile: Optional[dict] = None,
    media_files: Optional[Dict[str, Path]] = None,
    media_bytes: Optional[Dict[str, Tuple[bytes, str]]] = None,
    fonts: Optional[List[dict]] = None,
    licences: Optional[List[Tuple[str, bytes]]] = None,
    content_version: str = "1.0.0",
    translit_tables: Optional[List[dict]] = None,
) -> Path:
    """Write a directory-form `.acornbundle` and return its path.

    media_files maps a source path string (as stored on acts) to a file on disk.
    media_bytes maps an arbitrary key to (bytes, ext) already prepared by the caller.
    After writing, act audio/image refs that were rewritten become
    ``media/<sha256>.<ext>``.

    fonts entries are ``{"path", "family", "licence_path"|"licence_bytes",
    "licence_name"?, "lang"?, "scripts"?, "subset_text"?}``; with
    ``subset_text`` the font is cut down to those characters (WOFF2), as
    large scripts need (doc 29b ML-FN-3).

    translit_tables is a list of ``{"script": <course script id or None>,
    "table": <acorn-translit/1>}``; each table is written to
    ``input/translit/<id>.json`` and linked from the keyboard input profiles,
    which are derived from the course text unless the profile authors them.
    """
    out = Path(out_dir)
    if out.exists():
        shutil.rmtree(out)
    (out / "content").mkdir(parents=True)
    (out / "extras").mkdir()
    (out / "media").mkdir()
    (out / "fonts").mkdir()
    (out / "licences").mkdir()

    extras = extras or default_extras()
    course = export.get("course") or {}
    profile = profile or default_profile(course.get("bcp47") or "", course.get("lang_key") or "")

    # Copy / convert media and rewrite refs in a deep copy of the export.
    export = json.loads(json.dumps(export))
    path_to_hash: Dict[str, str] = {}

    def store_media(key: str, data: bytes, ext: str) -> str:
        digest = sha256_bytes(data)
        name = f"{digest}.{ext}"
        dest = out / "media" / name
        if not dest.exists():
            dest.write_bytes(data)
        path_to_hash[key] = f"media/{name}"
        return path_to_hash[key]

    for key, src in (media_files or {}).items():
        src = Path(src)
        if not src.is_file():
            continue
        kind = src.suffix.lower()
        if kind in {".png", ".jpg", ".jpeg", ".gif", ".webp"}:
            data, ext = _convert_image(src)
        elif kind in {".wav", ".mp3", ".opus", ".ogg", ".flac", ".m4a"}:
            data, ext = _convert_audio(src)
        else:
            data, ext = src.read_bytes(), kind.lstrip(".") or "bin"
        store_media(key, data, ext)

    for key, (data, ext) in (media_bytes or {}).items():
        ext = (ext or "").lstrip(".").lower()
        if ext in {"png", "jpg", "jpeg", "gif", "webp", "wav", "mp3", "opus", "ogg", "flac", "m4a"}:
            import tempfile
            with tempfile.NamedTemporaryFile(suffix="." + ext, delete=False) as tmp:
                tmp.write(data)
                tmp_path = Path(tmp.name)
            try:
                if ext in {"png", "jpg", "jpeg", "gif", "webp"}:
                    data, ext = _convert_image(tmp_path)
                else:
                    data, ext = _convert_audio(tmp_path)
            finally:
                if tmp_path.exists():
                    tmp_path.unlink()
        store_media(key, data, ext)

    def rewrite(value: Optional[str]) -> Optional[str]:
        if not value:
            return value
        return path_to_hash.get(value, path_to_hash.get(os.path.normpath(value), value))

    for unit in export.get("units") or []:
        for les in unit.get("lessons") or []:
            for acti in les.get("activities") or []:
                for st in acti.get("steps") or []:
                    for act in st.get("acts") or []:
                        img = rewrite(act.get("image"))
                        # Drop unresolved refs: authored media is optional, and
                        # a path that was not supplied must not remain as a
                        # dangling filename in the bundle.
                        if img and not (out / img).is_file():
                            img = None
                        act["image"] = img
                        kept = []
                        for take in act.get("audio") or []:
                            f = rewrite(take.get("file"))
                            if f and not (out / f).is_file():
                                f = None
                            take["file"] = f
                            # An unrendered synthetic take is simply absent; any other take
                            # (human, or an unknown source) stays so the validator can flag it.
                            if f or (take.get("source") or "synthetic") != "synthetic":
                                kept.append(take)
                        act["audio"] = kept

    font_entries = []
    note_entries = []
    for font in fonts or []:
        src = Path(font["path"])
        if not src.is_file():
            continue
        subset_text = font.get("subset_text")
        # A licence that reserves font names forbids them as the name of our modified copy.
        lic_text = fontlicence.licence_text_of(font)
        rfns = fontlicence.reserved_font_names(lic_text or "")
        family = font.get("family") or src.stem
        if rfns:
            clash = [r for r in rfns if fontlicence._mentions(family, r)]
            if clash:
                raise ValueError(f"font family {family!r} uses Reserved Font Name(s) {clash}; "
                                 f"give the converted copy another name (e.g. AcornSerif)")
        from fontTools.ttLib import TTFont as _TT  # noqa: N814
        orig = _TT(str(src), lazy=True)
        orig_family, orig_copyright = fontlicence.family_of(orig), (orig["name"].getDebugName(0) or "")
        orig_version = orig["name"].getDebugName(5) or ""
        data, ext = _convert_font(src, subset_text, family if rfns else None)
        if family in FONT_DESCRIPTIONS:
            data = _set_font_description(data, ext, FONT_DESCRIPTIONS[family])
        digest = sha256_bytes(data)
        name = f"{digest}.{ext}"
        (out / "fonts" / name).write_bytes(data)
        lic_name = None
        if font.get("licence_bytes"):
            lic_name = font.get("licence_name") or "FONT-LICENCE.txt"
            (out / "licences" / lic_name).write_bytes(font["licence_bytes"])
        elif font.get("licence_path") and Path(font["licence_path"]).is_file():
            lic_name = font.get("licence_name") or Path(font["licence_path"]).name
            shutil.copy2(font["licence_path"], out / "licences" / lic_name)
        entry = {
            "file": f"fonts/{name}",
            "family": font.get("family") or src.stem,
            "licence": (f"licences/{lic_name}" if lic_name else None),
        }
        # Optional: BCP 47 tag selecting glyph forms (Han shapes, Cyrillic locl),
        # the course scripts this font serves, and whether it is a subset.
        if font.get("lang"):
            entry["lang"] = font["lang"]
        if font.get("scripts"):
            entry["scripts"] = list(font["scripts"])
        if subset_text:
            entry["subset"] = True
        font_entries.append(entry)
        note_entries.append({
            "family": entry["family"], "file": entry["file"], "licence_file": entry["licence"],
            "source_family": orig_family, "source_version": orig_version, "copyright": orig_copyright,
            "subset": bool(subset_text), "converted": src.suffix.lower() != ".woff2" or bool(subset_text),
            "reserved_names": rfns,
        })
    if note_entries:
        (out / "licences" / "FONTS-NOTE.txt").write_text(fontlicence.font_note(note_entries), encoding="utf-8")
    if font_entries:
        profile.setdefault("font_chain", [])
        # keep authored chain and append bundle-relative files
        profile["font_chain"] = list(profile.get("font_chain") or []) + font_entries

    for name, data in licences or []:
        (out / "licences" / name).write_bytes(data)

    refs = []
    for entry in translit_tables or []:
        table = entry["table"]
        rel = f"input/translit/{table['id']}.json"
        (out / rel).parent.mkdir(parents=True, exist_ok=True)
        (out / rel).write_text(json.dumps(table, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        refs.append((entry.get("script"), rel))
    profile["keyboard"] = build_keyboard(export, profile.get("keyboard"), refs)
    apply_directions(export, profile)

    (out / "content" / "course.json").write_text(
        json.dumps(export, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    (out / "extras" / "app-extras.json").write_text(
        json.dumps(extras, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    (out / "runtime_profile.json").write_text(
        json.dumps(profile, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    # Hashes of every file except manifest.json itself.
    hashes = {}
    for dirpath, _, files in os.walk(out):
        for fn in files:
            p = Path(dirpath) / fn
            rel = p.relative_to(out).as_posix()
            hashes[rel] = sha256_file(p)

    manifest = {
        "schema": "acornbundle-manifest/1",
        "id": course.get("id") or out.name,
        "family": course.get("level_id") or course.get("id") or out.name,
        "variant": course.get("bcp47") or course.get("variant_id") or "",
        "content_version": content_version,
        "schema_versions": {
            "acorn-export": "1",
            "acorn-app-extras": "1",
            "runtime-profile": "1",
            "acornbundle-manifest": "1",
            **({"acorn-translit": "1"} if refs else {}),
        },
        "hashes": dict(sorted(hashes.items())),
        "id_aliases": {},
    }
    # The app reads names, notices and licence pointers from the disc itself.
    for key in ("names", "description", "notices"):
        if course.get(key):
            manifest[key] = course[key]
    pointers = licence_pointers(out / "licences", course.get("licences") if isinstance(course.get("licences"), dict) else None)
    if pointers:
        manifest["licences"] = pointers
    # Hashes were collected before this point; licences/ files are already hashed.
    # The manifest itself is not in hashes.
    (out / "manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return out


def emit_from_paths(level_path: str | Path, language_path: str | Path, out_dir: str | Path,
                    *, content_version: str = "1.0.0") -> Path:
    """Load source files, compile acorn-export/1, copy any present media, write the bundle."""
    level_path = Path(level_path)
    language_path = Path(language_path)
    level = _load_doc(level_path)
    language = _load_doc(language_path)
    export = compile_export(level, language)
    media: Dict[str, Path] = {}
    base_l, base_g = level_path.parent, language_path.parent
    for c in level.get("concepts") or []:
        if c.get("image"):
            p = base_l / c["image"]
            if p.is_file():
                media[c["image"]] = p
    for entry in list((language.get("items") or {}).values()) + list((language.get("sentences") or {}).values()):
        for take in entry.get("audio") or []:
            if take.get("file"):
                p = base_g / take["file"]
                if p.is_file():
                    media[take["file"]] = p
    return write_bundle(export, out_dir, media_files=media, content_version=content_version)
