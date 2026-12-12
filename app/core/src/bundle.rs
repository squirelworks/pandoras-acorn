//! Disc verification: layout, SHA-256 hashes, schema versions, JSON Schemas,
//! and the disc labels (names, description, notices, licences) the library shows.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::schema;

/// Major schema versions this build understands. A disc that declares a
/// different major version for any of these is refused, not guessed at.
pub const SUPPORTED: &[(&str, &str)] = &[
    ("acornbundle-manifest", "1"),
    ("acorn-export", "1"),
    ("acorn-app-extras", "1"),
    ("runtime-profile", "1"),
    ("acorn-translit", "1"),
];

pub const REQUIRED: &[&str] = &[
    "manifest.json",
    "content/course.json",
    "extras/app-extras.json",
    "runtime_profile.json",
];

const NOTICE_KINDS: &[&str] = &["legal", "disclaimer", "attribution", "other"];

/// The files of one disc, keyed by bundle-relative POSIX path.
#[derive(Default, Debug, Clone)]
pub struct FileSet {
    pub files: BTreeMap<String, Vec<u8>>,
}

impl FileSet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a file. Leading `./` or `/` and backslashes are normalised; a
    /// path that tries to climb out of the disc is rejected.
    pub fn add(&mut self, path: &str, bytes: Vec<u8>) -> Result<(), String> {
        let p = normalise_path(path)?;
        self.files.insert(p, bytes);
        Ok(())
    }

    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(|v| v.as_slice())
    }

    pub fn json(&self, path: &str) -> Result<Value, String> {
        let bytes = self.get(path).ok_or_else(|| format!("missing {path}"))?;
        serde_json::from_slice(bytes).map_err(|e| format!("{path}: invalid JSON: {e}"))
    }

    /// Strip a common leading directory such as `name.acornbundle/` when a
    /// host hands over paths relative to the folder's parent.
    pub fn strip_common_root(&mut self) {
        if self.files.contains_key("manifest.json") {
            return;
        }
        let root = self
            .files
            .keys()
            .find(|k| k.ends_with("/manifest.json") && k.matches('/').count() == 1)
            .map(|k| k.trim_end_matches("manifest.json").to_string());
        if let Some(prefix) = root {
            let files = std::mem::take(&mut self.files);
            for (k, v) in files {
                if let Some(rest) = k.strip_prefix(&prefix) {
                    self.files.insert(rest.to_string(), v);
                }
            }
        }
    }
}

pub fn normalise_path(path: &str) -> Result<String, String> {
    let p = path.replace('\\', "/");
    let p = p.trim_start_matches("./").trim_start_matches('/');
    if p.is_empty() || p.split('/').any(|seg| seg == ".." || seg.is_empty()) {
        return Err(format!("unsafe or empty path in disc: {path:?}"));
    }
    Ok(p.to_string())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Notice {
    pub id: String,
    pub kind: String,
    pub text: BTreeMap<String, String>,
    #[serde(default)]
    pub must_display: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Licences {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
}

/// Everything the library and notices screens need, straight from the disc.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Disc {
    pub id: String,
    pub family: String,
    pub variant: String,
    pub content_version: String,
    /// BCP 47 tag of the language taught (from the course document).
    pub bcp47: String,
    /// Language key and variant of the course (course.lang_key / variant_id); with `level`
    /// they decide which discs form one path. Empty / 0 when the disc does not say.
    #[serde(default)]
    pub lang_key: String,
    #[serde(default)]
    pub variant_id: String,
    #[serde(default)]
    pub level: u32,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_name: Option<String>,
    #[serde(default)]
    pub display_names: BTreeMap<String, String>,
    #[serde(default)]
    pub description: BTreeMap<String, String>,
    #[serde(default)]
    pub notices: Vec<Notice>,
    #[serde(default)]
    pub licences: Licences,
    #[serde(default)]
    pub review_status: String,
    /// Text direction declared by the disc's runtime profile ("ltr" when absent).
    pub direction: String,
    /// The manifest's `id_aliases` (how progress keys of an earlier content version map to this one).
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub id_aliases: Value,
}

#[derive(Serialize, Debug, Default)]
pub struct Report {
    pub ok: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disc: Option<Disc>,
}

impl Report {
    fn err(&mut self, m: impl Into<String>) {
        self.errors.push(m.into());
    }
    fn warn(&mut self, m: impl Into<String>) {
        self.warnings.push(m.into());
    }
}

fn str_of(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn map_of(v: Option<&Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(Value::Object(m)) = v {
        for (k, val) in m {
            if let Some(s) = val.as_str() {
                out.insert(k.clone(), s.to_string());
            }
        }
    }
    out
}

/// Verify a disc and, if it is sound, describe it.
/// Keyboard input profiles and the acorn-translit/1 tables they point at:
/// every table must exist, match the schema and pass its own tests.
fn check_keyboard(profile: &Value, files: &FileSet, r: &mut Report) {
    let Some(kb) = profile.get("keyboard") else { return };
    let profiles: Vec<&Value> = kb.get("profiles").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    let ids: Vec<&str> = profiles.iter().filter_map(|p| p.get("id").and_then(Value::as_str)).collect();
    if let Some(d) = kb.get("default").and_then(Value::as_str) {
        if !ids.contains(&d) {
            r.err(format!("runtime_profile keyboard.default {d:?} is not a profile id"));
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for p in profiles {
        for rel in p.get("translit").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !seen.insert(rel.to_string()) {
                continue;
            }
            let v = match files.json(rel) {
                Ok(v) => v,
                Err(e) => {
                    r.err(format!("keyboard translit {rel}: {e}"));
                    continue;
                }
            };
            let errs = schema::validate("translit", &v);
            if !errs.is_empty() {
                for e in errs {
                    r.err(format!("{rel}: {e}"));
                }
                continue;
            }
            match serde_json::from_value::<crate::translit::Table>(v) {
                Ok(t) => {
                    for f in crate::translit::run_tests(&t) {
                        r.err(format!("{rel}: test failed: {f}"));
                    }
                }
                Err(e) => r.err(format!("{rel}: {e}")),
            }
        }
    }
}

pub fn verify(files: &FileSet) -> Report {
    let mut r = Report::default();
    for req in REQUIRED {
        if files.get(req).is_none() {
            r.err(format!("missing {req}"));
        }
    }
    if !r.errors.is_empty() {
        return r;
    }

    let manifest = match files.json("manifest.json") {
        Ok(v) => v,
        Err(e) => {
            r.err(e);
            return r;
        }
    };
    for e in schema::validate("manifest", &manifest) {
        r.err(format!("manifest.json: {e}"));
    }
    if manifest.get("schema").and_then(Value::as_str) != Some("acornbundle-manifest/1") {
        r.err("manifest.json: schema must be acornbundle-manifest/1");
    }

    // Schema versions: refuse a major version this build does not know.
    if let Some(Value::Object(sv)) = manifest.get("schema_versions") {
        for (name, ver) in sv {
            let ver = ver.as_str().map(str::to_string).unwrap_or_else(|| ver.to_string());
            match SUPPORTED.iter().find(|(n, _)| n == name) {
                Some((_, want)) if ver.split('.').next() == Some(*want) => {}
                Some((_, want)) => r.err(format!(
                    "schema_versions.{name} is {ver}; this app reads major version {want}"
                )),
                None => r.warn(format!("schema_versions.{name} is unknown to this app; ignored")),
            }
        }
    }

    // Hashes cover every file except manifest.json itself.
    let hashes = manifest.get("hashes").and_then(Value::as_object);
    match hashes {
        None => r.err("manifest.json: hashes missing"),
        Some(h) => {
            for (path, bytes) in &files.files {
                if path == "manifest.json" {
                    continue;
                }
                match h.get(path).and_then(Value::as_str) {
                    None => r.err(format!("file not listed in manifest hashes: {path}")),
                    Some(want) => {
                        let got = sha256_hex(bytes);
                        if !got.eq_ignore_ascii_case(want) {
                            r.err(format!("hash mismatch for {path}"));
                        }
                    }
                }
            }
            for path in h.keys() {
                if !files.files.contains_key(path) {
                    r.err(format!("manifest lists {path} but the file is missing"));
                }
            }
        }
    }

    let course = files.json("content/course.json");
    let extras = files.json("extras/app-extras.json");
    let profile = files.json("runtime_profile.json");
    for (kind, label, doc, want) in [
        ("course", "content/course.json", &course, "acorn-export/1"),
        ("extras", "extras/app-extras.json", &extras, "acorn-app-extras/1"),
        ("runtime_profile", "runtime_profile.json", &profile, "runtime-profile/1"),
    ] {
        match doc {
            Err(e) => r.err(e.clone()),
            Ok(v) => {
                for e in schema::validate(kind, v) {
                    r.err(format!("{label}: {e}"));
                }
                if v.get("schema").and_then(Value::as_str) != Some(want) {
                    r.err(format!("{label}: schema must be {want}"));
                }
            }
        }
    }

    // Media and font references must resolve inside the disc.
    if let Ok(c) = &course {
        for_each_act(c, |act| {
            if let Some(img) = act.get("image").and_then(Value::as_str) {
                if files.get(img).is_none() {
                    r.err(format!("missing image {img}"));
                }
            }
            for take in act.get("audio").and_then(Value::as_array).into_iter().flatten() {
                if let Some(f) = take.get("file").and_then(Value::as_str) {
                    if files.get(f).is_none() {
                        r.err(format!("missing audio {f}"));
                    }
                }
            }
        });
    }
    if let Ok(p) = &profile {
        for f in p.get("font_chain").and_then(Value::as_array).into_iter().flatten() {
            if let Some(file) = f.get("file").and_then(Value::as_str) {
                if files.get(file).is_none() {
                    r.err(format!("runtime_profile font_chain points at missing {file}"));
                }
            }
        }
        check_keyboard(p, files, &mut r);
    }

    // Disc labels.
    let notices = parse_notices(&manifest, &mut r);
    let licences: Licences = manifest
        .get("licences")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    for p in licences.summary.iter().chain(licences.attribution.iter()).chain(licences.files.iter()) {
        if files.get(p).is_none() {
            r.err(format!("manifest licences point at missing {p}"));
        }
    }
    let names = manifest.get("names");
    let course_obj = course.as_ref().ok().and_then(|c| c.get("course")).cloned().unwrap_or(Value::Null);
    let direction = profile
        .as_ref()
        .ok()
        .and_then(|p| p.get("direction").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| "ltr".to_string());
    if direction != "ltr" && direction != "rtl" {
        r.err(format!("runtime_profile direction must be ltr or rtl, got {direction:?}"));
    }

    let disc = Disc {
        id: str_of(&manifest, "id"),
        family: str_of(&manifest, "family"),
        variant: str_of(&manifest, "variant"),
        content_version: str_of(&manifest, "content_version"),
        bcp47: str_of(&course_obj, "bcp47"),
        lang_key: str_of(&course_obj, "lang_key"),
        variant_id: str_of(&course_obj, "variant_id"),
        level: course_obj.get("level").and_then(Value::as_u64).unwrap_or(0) as u32,
        title: str_of(&course_obj, "title"),
        display_name: names.and_then(|n| n.get("display_name")).and_then(Value::as_str).map(str::to_string),
        native_name: names.and_then(|n| n.get("native_name")).and_then(Value::as_str).map(str::to_string),
        display_names: map_of(names.and_then(|n| n.get("display_names"))),
        description: map_of(manifest.get("description")),
        notices,
        licences,
        review_status: str_of(&course_obj, "review_status"),
        direction,
        id_aliases: manifest.get("id_aliases").cloned().unwrap_or(Value::Null),
    };
    if disc.id.is_empty() {
        r.err("manifest.json: id is empty");
    }
    r.ok = r.errors.is_empty();
    r.disc = Some(disc);
    r
}

fn parse_notices(manifest: &Value, r: &mut Report) -> Vec<Notice> {
    let mut out = vec![];
    let Some(arr) = manifest.get("notices").and_then(Value::as_array) else {
        return out;
    };
    for (i, n) in arr.iter().enumerate() {
        let text = map_of(n.get("text"));
        let notice = Notice {
            id: str_of(n, "id"),
            kind: str_of(n, "kind"),
            must_display: n.get("must_display").and_then(Value::as_bool).unwrap_or(false),
            text,
        };
        if notice.id.is_empty() {
            r.err(format!("notices[{i}] needs an id"));
        }
        if !NOTICE_KINDS.contains(&notice.kind.as_str()) {
            r.err(format!("notices[{i}] kind {:?} is not one of {NOTICE_KINDS:?}", notice.kind));
        }
        if notice.must_display && !notice.text.values().any(|t| !t.trim().is_empty()) {
            r.err(format!("notices[{i}] is must_display but has no text"));
        }
        for k in notice.text.keys() {
            if !crate::locale::is_bcp47(k) {
                r.err(format!("notices[{i}].text key {k:?} is not a BCP 47 tag"));
            }
        }
        out.push(notice);
    }
    out
}

/// Visit every act of an acorn-export/1 document in course order.
pub fn for_each_act(course: &Value, mut f: impl FnMut(&Value)) {
    for u in course.get("units").and_then(Value::as_array).into_iter().flatten() {
        for l in u.get("lessons").and_then(Value::as_array).into_iter().flatten() {
            for a in l.get("activities").and_then(Value::as_array).into_iter().flatten() {
                for s in a.get("steps").and_then(Value::as_array).into_iter().flatten() {
                    for act in s.get("acts").and_then(Value::as_array).into_iter().flatten() {
                        f(act);
                    }
                }
            }
        }
    }
}

/// Read a directory-form disc from disk (desktop shells, tests, CLI).
#[cfg(not(target_arch = "wasm32"))]
pub fn read_dir(root: &std::path::Path) -> std::io::Result<FileSet> {
    fn walk(base: &std::path::Path, dir: &std::path::Path, fs: &mut FileSet) -> std::io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let p = entry.path();
            if p.is_dir() {
                walk(base, &p, fs)?;
            } else {
                let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                fs.add(&rel, std::fs::read(&p)?)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            }
        }
        Ok(())
    }
    let mut fs = FileSet::new();
    walk(root, root, &mut fs)?;
    Ok(fs)
}
