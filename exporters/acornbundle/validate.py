"""Validate a directory-form `.acornbundle` (layout, hashes, optional JSON Schema)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import List

from . import bcp47, fontlicence
from .emit import ROOT, SCHEMA_DIR, is_bcp47_key, NOTICE_KINDS, sha256_file
from .translit import run_tests as run_translit_tests


class Report:
    def __init__(self) -> None:
        self.errors: List[str] = []
        self.warnings: List[str] = []

    def err(self, msg: str) -> None:
        self.errors.append(msg)

    def warn(self, msg: str) -> None:
        self.warnings.append(msg)

    @property
    def ok(self) -> bool:
        return not self.errors


def _schema(name: str) -> dict:
    return json.loads((SCHEMA_DIR / name).read_text(encoding="utf-8"))


def _check_schema(data: dict, schema_name: str, where: str, report: Report) -> None:
    try:
        import jsonschema  # type: ignore
    except ImportError:
        report.warn(f"{where}: jsonschema is not installed; skipped schema check")
        return
    path = SCHEMA_DIR / schema_name
    if not path.is_file():
        report.warn(f"{where}: missing schema file {schema_name}")
        return
    validator = jsonschema.Draft202012Validator(_schema(schema_name))
    for err in validator.iter_errors(data):
        loc = "/".join(str(p) for p in err.absolute_path) or "$"
        report.err(f"{where}: {loc}: {err.message}")



def _check_tag(tag, where: str, report: Report) -> None:
    """A language tag must be a valid-structure RFC 5646 tag (when present)."""
    if tag in (None, ""):
        return
    for p in bcp47.problems(str(tag)):
        report.err(f"{where}: {p}")


def _check_localized(value, where: str, report: Report) -> None:
    """A localized map must be {BCP 47: non-empty string}."""
    if not isinstance(value, dict):
        report.err(f"{where}: must be a map of BCP 47 locale to text")
        return
    if not value:
        report.err(f"{where}: needs at least one locale")
        return
    for key, text in value.items():
        if not is_bcp47_key(str(key)):
            report.err(f"{where}: {key!r} is not a BCP 47 locale key")
        if not isinstance(text, str) or not text.strip():
            report.err(f"{where}: locale {key!r} needs non-empty text")


def check_presentation(manifest: dict, root: Path, report: Report) -> None:
    """Names, description, notices and licence pointers on the manifest."""
    names = manifest.get("names")
    if names is not None:
        if not isinstance(names, dict):
            report.err("manifest.json: names must be a mapping")
        else:
            if names.get("display_names") is not None:
                _check_localized(names["display_names"], "manifest.json: names.display_names", report)
    if manifest.get("description") is not None:
        _check_localized(manifest["description"], "manifest.json: description", report)
    notices = manifest.get("notices")
    if notices is not None:
        if not isinstance(notices, list):
            report.err("manifest.json: notices must be an array")
            notices = []
        for i, n in enumerate(notices):
            where = f"manifest.json: notices[{i}]"
            if not isinstance(n, dict):
                report.err(f"{where} must be a mapping")
                continue
            kind = n.get("kind")
            if kind not in NOTICE_KINDS:
                report.err(f"{where}: kind must be one of {', '.join(NOTICE_KINDS)}, got {kind!r}")
            if not n.get("id"):
                report.err(f"{where}: needs an id")
            text = n.get("text")
            if n.get("must_display"):
                if not isinstance(text, dict) or not any(isinstance(v, str) and v.strip() for v in text.values()):
                    report.err(f"{where}: a must_display notice needs text in at least one locale")
                else:
                    _check_localized(text, f"{where}.text", report)
            elif text is not None:
                _check_localized(text, f"{where}.text", report)
    licences = manifest.get("licences")
    if licences is not None:
        if not isinstance(licences, dict):
            report.err("manifest.json: licences must be a mapping")
        else:
            for key in ("summary", "attribution"):
                rel = licences.get(key)
                if not rel:
                    continue
                if not (root / rel).is_file():
                    report.err(f"manifest.json: licences.{key} points at missing file {rel}")
            for rel in licences.get("files") or []:
                if not (root / rel).is_file():
                    report.err(f"manifest.json: licences.files lists missing file {rel}")


def validate_bundle(path: str | Path) -> Report:
    report = Report()
    root = Path(path)
    if not root.is_dir():
        report.err(f"{root}: not a directory (this emitter writes a directory-form bundle, not a zip)")
        return report
    manifest_path = root / "manifest.json"
    course_path = root / "content" / "course.json"
    extras_path = root / "extras" / "app-extras.json"
    profile_path = root / "runtime_profile.json"
    for p, label in (
        (manifest_path, "manifest.json"),
        (course_path, "content/course.json"),
        (extras_path, "extras/app-extras.json"),
        (profile_path, "runtime_profile.json"),
    ):
        if not p.is_file():
            report.err(f"missing {label}")
    if not report.ok:
        return report

    def load(p: Path) -> dict:
        try:
            data = json.loads(p.read_text(encoding="utf-8"))
        except json.JSONDecodeError as exc:
            report.err(f"{p.relative_to(root)}: invalid JSON: {exc}")
            return {}
        if not isinstance(data, dict):
            report.err(f"{p.relative_to(root)}: expected a JSON object")
            return {}
        return data

    manifest = load(manifest_path)
    course = load(course_path)
    extras = load(extras_path)
    profile = load(profile_path)
    if manifest:
        _check_schema(manifest, "acornbundle-manifest-1.schema.json", "manifest.json", report)
        if manifest.get("schema") != "acornbundle-manifest/1":
            report.err("manifest.json: schema must be acornbundle-manifest/1")
        hashes = manifest.get("hashes") or {}
        # hashes cover every file except manifest.json itself
        on_disk = []
        for dirpath, _, files in __import__("os").walk(root):
            for fn in files:
                p = Path(dirpath) / fn
                rel = p.relative_to(root).as_posix()
                if rel == "manifest.json":
                    continue
                on_disk.append(rel)
                if rel not in hashes:
                    report.err(f"manifest hashes missing entry for {rel}")
                else:
                    got = sha256_file(p)
                    if got != hashes[rel]:
                        report.err(f"hash mismatch for {rel}: manifest {hashes[rel]} file {got}")
        for rel in hashes:
            if rel not in on_disk:
                report.err(f"manifest lists {rel} but the file is missing")
        if "id_aliases" not in manifest:
            report.warn("manifest.json: id_aliases is missing (should be present, even if empty)")
        check_presentation(manifest, root, report)
        _check_tag(manifest.get("bcp47"), "manifest.json: bcp47", report)
    if course:
        _check_tag((course.get("course") or {}).get("bcp47"), "content/course.json: course.bcp47", report)
        _check_schema(course, "acorn-export-1.schema.json", "content/course.json", report)
        if course.get("schema") != "acorn-export/1":
            report.err("content/course.json: schema must be acorn-export/1")
        # every media ref must exist
        for unit in course.get("units") or []:
            for les in unit.get("lessons") or []:
                for acti in les.get("activities") or []:
                    for st in acti.get("steps") or []:
                        for act in st.get("acts") or []:
                            img = act.get("image")
                            if img and not (root / img).is_file():
                                report.err(f"missing image {img} (act {act.get('id')})")
                            for take in act.get("audio") or []:
                                src = take.get("source", "synthetic")
                                if src not in ("synthetic", "human"):
                                    report.err(f"audio take source must be synthetic or human, got {src!r} (act {act.get('id')})")
                                if src == "human" and not take.get("file"):
                                    report.err(f"human take without a file (act {act.get('id')})")
                                if src == "human" and not take.get("licence"):
                                    report.warn(f"human take without a licence (act {act.get('id')})")
                                f = take.get("file")
                                if f and not (root / f).is_file():
                                    report.err(f"missing audio {f} (act {act.get('id')})")
                            for ans in act.get("answer_set") or []:
                                if not (ans.get("text") or "").strip():
                                    report.err(f"empty answer_set text in act {act.get('id')}")
    if extras:
        _check_schema(extras, "acorn-app-extras-1.schema.json", "extras/app-extras.json", report)
        if extras.get("schema") != "acorn-app-extras/1":
            report.err("extras/app-extras.json: schema must be acorn-app-extras/1")
        check_extras(extras, course, report)
    if profile:
        _check_schema(profile, "runtime-profile-1.schema.json", "runtime_profile.json", report)
        if profile.get("schema") != "runtime-profile/1":
            report.err("runtime_profile.json: schema must be runtime-profile/1")
        if profile.get("normalization", {}).get("store") not in (None, "NFC"):
            report.warn("runtime_profile: authored text is expected to be stored as NFC")
        check_keyboard(profile, root, report, (manifest or {}).get("schema_versions") or {})
        check_fold(profile, report)
        if course:
            check_directions(profile, course, report)
            check_ruby(profile, course, report)
            check_font_coverage(profile, course, root, report)
        check_font_names(profile, root, report)
    return report


# Named fold primitives a runtime profile may list (doc 28 §3.5.5, doc 29b
# §2.5). Apps may implement a subset and must treat unknown names as "no fold".
FOLD_PRIMITIVES = frozenset({
    "nfc", "precomposed", "case", "strip_macron_breve", "ligature_ae_oe", "j_to_i", "v_to_u",
    "strip_punct", "sigma_final_fold", "strip_breathing", "strip_accent", "monotonic",
    "iota_subscript_adscript", "elision_apostrophes", "strip_all_marks", "strip_tone_marks",
    "strip_all_diacritics", "explicit_map", "protect_letters",
    # things a closed pack format cannot declare (docs 30, 31); the app does them at compare time
    "ignore_joiners", "digit_unify", "hangul_jamo", "pinyin_tone_numbers",
})


def _fold_name_ok(name: str) -> bool:
    if name in FOLD_PRIMITIVES:
        return True
    if name.startswith("case(") and name.endswith(")"):
        arg = name[5:-1]
        return arg in ("none", "simple") or (arg.startswith("locale:") and len(arg) > 7)
    return False


def check_fold(profile: dict, report: Report) -> None:
    """Fold profiles: an ordered map of name -> primitive list (the answer ladder)."""
    fold = profile.get("fold")
    if fold is None:
        return
    profiles = fold.get("profiles") if isinstance(fold, dict) else None
    if not isinstance(profiles, dict):
        report.err("runtime_profile: fold.profiles must be an object of name -> [primitive]")
        return
    if "strict" not in profiles:
        report.warn("runtime_profile: fold.profiles has no 'strict' profile")
    table, protect, tones = fold.get("explicit_map"), fold.get("protect_letters"), fold.get("tone_marks")
    if table is not None and not (isinstance(table, dict) and all(isinstance(k, str) and k and isinstance(v, str) for k, v in table.items())):
        report.err("runtime_profile: fold.explicit_map must map letters to replacement strings")
        table = None
    for key, val in (("protect_letters", protect), ("tone_marks", tones)):
        if val is not None and not isinstance(val, str):
            report.err(f"runtime_profile: fold.{key} must be a string of characters")
    for name, prims in profiles.items():
        if not isinstance(prims, list) or not all(isinstance(p, str) for p in prims):
            report.err(f"runtime_profile: fold profile {name!r} must be a list of primitive names")
            continue
        for p in prims:
            if not _fold_name_ok(p):
                report.warn(f"runtime_profile: fold profile {name!r} names unknown primitive {p!r}")
        # Primitives that need a declared table or set: without it an app can only skip them.
        for prim, have, key in (("explicit_map", table, "explicit_map"), ("strip_tone_marks", tones, "tone_marks"),
                                ("protect_letters", protect, "protect_letters")):
            if prim in prims and not have:
                report.warn(f"runtime_profile: fold profile {name!r} uses {prim} but fold.{key} is not declared")


def _acts_of(course: dict):
    for unit in course.get("units") or []:
        for les in unit.get("lessons") or []:
            for acti in les.get("activities") or []:
                for st in acti.get("steps") or []:
                    for act in st.get("acts") or []:
                        yield unit, les, act


def check_extras(extras: dict, course: dict, report: Report) -> None:
    """Glossary, grammar notes and readings must point at things the course has (warnings: the
    app ignores a dangling reference, it never fails on one)."""
    if not course:
        return
    units = {u.get("id") for u in course.get("units") or []}
    refs: dict = {}
    imageless = set()
    for _, _, act in _acts_of(course):
        refs.setdefault(act.get("ref_kind") or "concept", set()).add(act.get("ref"))
        if (act.get("ref_kind") or "concept") == "concept" and not act.get("image"):
            imageless.add(act.get("ref"))
    gl = extras.get("glossary") or {}
    for kind, key in (("concept", "concepts"), ("sentence", "sentences")):
        table = gl.get(key) or {}
        for rid in sorted(set(table) - refs.get(kind, set())):
            report.warn(f"extras: glossary.{key} has {rid!r}, which the course does not use")
        for rid, text in table.items():
            if not str(text).strip():
                report.warn(f"extras: glossary.{key}.{rid} is empty")
    if gl.get("concepts") is not None and imageless:
        bare = sorted(r for r in imageless if r not in (gl.get("concepts") or {}))
        if bare:
            report.warn(f"extras: {len(bare)} words with no picture have no glossary gloss (e.g. {', '.join(bare[:5])})")
    seen = set()
    for n in extras.get("grammar_notes") or []:
        if not isinstance(n, dict):
            continue
        if n.get("unit") and n["unit"] not in units:
            report.warn(f"extras: grammar note {n.get('id')!r} names unit {n['unit']!r}, not in the course")
        key = (n.get("id"), n.get("locale"))
        if key in seen:
            report.warn(f"extras: grammar note {n.get('id')!r} ({n.get('locale')}) appears twice")
        seen.add(key)
    for r in extras.get("readings") or []:
        if not isinstance(r, dict):
            continue
        if r.get("unit") and r["unit"] not in units:
            report.warn(f"extras: reading {r.get('id')!r} names unit {r['unit']!r}, not in the course")
        for sid in r.get("sentences") or []:
            if sid not in refs.get("sentence", set()):
                report.warn(f"extras: reading {r.get('id')!r} uses sentence {sid!r}, which no act of the course carries")
    drafts = sum(1 for x in (extras.get("grammar_notes") or []) + (extras.get("readings") or [])
                 if isinstance(x, dict) and x.get("status") == "ai-draft")
    if drafts:
        report.warn(f"extras: {drafts} notes/readings are status ai-draft (unreviewed)")
    # unit/lesson titles (acorn-export/1 `titles`): partly titled courses are probably a mistake
    titled = [bool(u.get("titles")) for u in course.get("units") or []]
    if any(titled) and not all(titled):
        report.warn("content/course.json: some units have titles and some do not")


def _strong_direction(text: str) -> str:
    """'rtl' or 'ltr' by the majority of strong bidi classes (lint only)."""
    import unicodedata
    rtl = sum(1 for ch in text if unicodedata.bidirectional(ch) in ("R", "AL"))
    ltr = sum(1 for ch in text if unicodedata.bidirectional(ch) == "L")
    if rtl == ltr == 0:
        return ""
    return "rtl" if rtl > ltr else "ltr"


def check_ruby(profile: dict, course: dict, report: Report) -> None:
    """A script's ruby names another script of the course as its reading."""
    ids = {s.get("id") for s in (course.get("scripts") or []) if isinstance(s, dict)}
    for sid, row in (profile.get("scripts") or {}).items():
        ruby = row.get("ruby") if isinstance(row, dict) else None
        if not isinstance(ruby, dict):
            continue
        if ids and ruby.get("aligned_script") not in ids:
            report.err(f"runtime_profile: scripts.{sid}.ruby.aligned_script {ruby.get('aligned_script')!r} is not a script of the course")
        elif ruby.get("aligned_script") == sid:
            report.err(f"runtime_profile: scripts.{sid}.ruby is aligned to itself")


def check_directions(profile: dict, course: dict, report: Report) -> None:
    """Direction is authored (doc 29b ML-BD-1); warn when the text disagrees."""
    speech = (course.get("course") or {}).get("speech_script")
    declared = {}
    for sid, row in (profile.get("scripts") or {}).items():
        if isinstance(row, dict) and row.get("direction"):
            declared[sid] = row["direction"]
    if speech and profile.get("direction"):
        if declared.get(speech, profile["direction"]) != profile["direction"]:
            report.err("runtime_profile: direction disagrees with scripts[speech_script].direction")
        declared.setdefault(speech, profile["direction"])
    texts = {}
    for unit in course.get("units") or []:
        for les in unit.get("lessons") or []:
            for acti in les.get("activities") or []:
                for st in acti.get("steps") or []:
                    for act in st.get("acts") or []:
                        for sid, tx in (act.get("texts") or {}).items():
                            texts.setdefault(sid, []).append(str(tx))
    for sid, rows in texts.items():
        seen = _strong_direction(" ".join(rows))
        want = declared.get(sid, "ltr")
        if seen and seen != want:
            report.warn(f"runtime_profile: script {sid!r} text reads {seen} but its direction is "
                        f"{'not declared (ltr)' if sid not in declared else want}")


def check_keyboard(profile: dict, root: Path, report: Report, schema_versions: dict) -> None:
    """Input profiles and the acorn-translit/1 tables they point at."""
    kb = profile.get("keyboard") or {}
    profiles = kb.get("profiles") or []
    ids = [p.get("id") for p in profiles if isinstance(p, dict)]
    if len(ids) != len(set(ids)):
        report.err("runtime_profile: keyboard profile ids must be unique")
    if kb.get("default") is not None and kb.get("default") not in ids:
        report.err(f"runtime_profile: keyboard.default {kb.get('default')!r} is not a profile id")
    tables = {}
    for p in profiles:
        for rel in (p.get("translit") or []) if isinstance(p, dict) else []:
            path = root / rel
            if not path.is_file():
                report.err(f"runtime_profile: keyboard profile {p.get('id')!r} points at missing {rel}")
                continue
            if rel in tables:
                continue
            try:
                table = json.loads(path.read_text(encoding="utf-8"))
            except json.JSONDecodeError as exc:
                report.err(f"{rel}: invalid JSON: {exc}")
                continue
            tables[rel] = table
            _check_schema(table, "acorn-translit-1.schema.json", rel, report)
            if isinstance(table, dict) and table.get("rules"):
                for msg in run_translit_tests(table):
                    report.err(f"{rel}: test failed: {msg}")
    if tables and str(schema_versions.get("acorn-translit", "")) != "1":
        report.err("manifest.json: schema_versions must list acorn-translit 1 when the bundle has translit tables")
    known = {t.get("id") for t in tables.values() if isinstance(t, dict)}
    for rel, t in tables.items():
        inv = t.get("inverse") if isinstance(t, dict) else None
        if inv and inv not in known:
            report.warn(f"{rel}: inverse table {inv!r} is not in this bundle")


def _script_texts(course: dict) -> dict:
    out: dict = {}
    speech = (course.get("course") or {}).get("speech_script") or ""
    for unit in course.get("units") or []:
        for les in unit.get("lessons") or []:
            for acti in les.get("activities") or []:
                for st in acti.get("steps") or []:
                    for act in st.get("acts") or []:
                        for sid, tx in (act.get("texts") or {}).items():
                            out.setdefault(sid, set()).update(str(tx))
                        for ans in act.get("answer_set") or []:
                            if isinstance(ans, dict) and ans.get("text"):
                                out.setdefault(speech, set()).update(str(ans["text"]))
    return out


def check_font_names(profile: dict, root: Path, report: Report) -> None:
    """A font whose licence reserves font names must not carry them as its own name
    (OFL 1.1: a subset or conversion is a Modified Version)."""
    try:
        from fontTools.ttLib import TTFont  # type: ignore
    except ImportError:
        return
    for f in profile.get("font_chain") or []:
        if not isinstance(f, dict) or not f.get("file"):
            continue
        path = root / f["file"]
        lic = f.get("licence")
        if not path.is_file():
            continue
        if not lic or not (root / lic).is_file():
            report.warn(f"{f['file']}: font has no licence file in licences/")
            continue
        rfns = fontlicence.reserved_font_names((root / lic).read_text(encoding="utf-8", errors="replace"))
        if not rfns:
            continue
        try:
            font = TTFont(str(path), lazy=True)
        except Exception as exc:  # pragma: no cover
            report.err(f"{f['file']}: cannot read font: {exc}")
            continue
        for problem in fontlicence.name_conflicts(font, rfns):
            report.err(f"{f['file']}: {problem}; rename the modified copy (OFL 1.1)")
        if any(fontlicence._mentions(str(f.get("family") or ""), r) for r in rfns):
            report.err(f"{f['file']}: font_chain family {f.get('family')!r} uses a Reserved Font Name")


def check_font_coverage(profile: dict, course: dict, root: Path, report: Report) -> None:
    """Every character a script's text uses must be drawn by the disc's fonts
    (doc 29b ML-FN-5a): no tofu. Fonts that name their scripts cover those scripts
    (a gap is an error); fonts with no script list cover any script that has none
    assigned; a script nobody covers is a warning listing the characters, since
    the app then falls back to the device's own fonts."""
    chain = [f for f in profile.get("font_chain") or [] if isinstance(f, dict) and f.get("file")]
    try:
        from fontTools.ttLib import TTFont  # type: ignore
    except ImportError:
        report.warn("font coverage not checked: fontTools is not installed")
        return
    import unicodedata
    texts = _script_texts(course)
    covered: dict = {}
    families: dict = {}
    generic: set = set()
    generic_names: List[str] = []
    for f in chain:
        path = root / f["file"]
        if not path.is_file():
            continue
        try:
            cmap = TTFont(str(path), lazy=True).getBestCmap() or {}
        except Exception as exc:  # pragma: no cover
            report.err(f"{f['file']}: cannot read font: {exc}")
            continue
        if f.get("scripts"):
            for sid in f["scripts"]:
                covered.setdefault(sid, set()).update(cmap)
                families.setdefault(sid, []).append(str(f.get("family")))
        else:
            generic.update(cmap)
            generic_names.append(str(f.get("family")))

    def needs_glyph(ch: str) -> bool:
        return not ch.isspace() and unicodedata.category(ch) not in ("Cc", "Cf") and ord(ch) > 0x7F

    for sid, cps in covered.items():
        missing = sorted(ch for ch in texts.get(sid, set())
                         if not ch.isspace() and unicodedata.category(ch) != "Cc"
                         and ord(ch) not in cps and ord(ch) not in generic)
        if missing:
            report.err(f"fonts for script {sid!r} ({', '.join(families[sid])}) miss {len(missing)} "
                       f"character(s): {''.join(missing[:20])}")
    for sid, chars in sorted(texts.items()):
        if sid in covered:
            continue
        missing = sorted(ch for ch in chars if needs_glyph(ch) and ord(ch) not in generic)
        if missing:
            who = f" or the generic font(s) {', '.join(generic_names)}" if generic_names else ""
            report.warn(f"script {sid!r} has no disc font{who} covering {len(missing)} character(s): "
                        f"{''.join(missing[:20])}; the app will fall back to the device's fonts")
