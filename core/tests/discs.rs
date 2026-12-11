//! Integration tests on real discs emitted by the public pandoras-acorn emitter.

use std::path::{Path, PathBuf};

use acorn_core::{bundle, check, course, progress, verify, FileSet};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn load(name: &str) -> FileSet {
    bundle::read_dir(&fixture(name)).expect("fixture readable")
}

#[test]
fn sample_disc_verifies_and_has_names_from_title() {
    let r = verify(&load("sample-words-1-en-US.acornbundle"));
    assert!(r.ok, "{:?}", r.errors);
    let d = r.disc.unwrap();
    assert_eq!(d.id, "sample-words-1-en-US");
    assert_eq!(d.bcp47, "en-US");
    assert_eq!(d.display_name.as_deref(), Some("Everyday things"));
    assert!(d.notices.is_empty());
    assert_eq!(d.direction, "ltr");
}

#[test]
fn notice_disc_carries_must_display_disclaimer_and_localized_text() {
    let r = verify(&load("disc-labels-qaa.acornbundle"));
    assert!(r.ok, "{:?}", r.errors);
    let d = r.disc.unwrap();
    assert_eq!(d.native_name.as_deref(), Some("Examplish"));
    assert_eq!(d.display_names.get("ja").map(String::as_str), Some("サンプル語"));
    assert!(d.description.contains_key("en"));
    let n = &d.notices[0];
    assert!(n.must_display && n.kind == "disclaimer");
    assert!(n.text["en"].contains("not affiliated"));
}

#[test]
fn tampered_file_is_refused() {
    let mut fs = load("sample-words-1-en-US.acornbundle");
    let key = fs.files.keys().find(|k| k.starts_with("media/")).unwrap().clone();
    fs.files.get_mut(&key).unwrap()[0] ^= 0xff;
    let r = verify(&fs);
    assert!(!r.ok);
    assert!(r.errors.iter().any(|e| e.contains("hash mismatch")), "{:?}", r.errors);
}

#[test]
fn extra_and_missing_files_are_refused() {
    let mut fs = load("sample-words-1-en-US.acornbundle");
    fs.add("media/stray.bin", vec![1, 2, 3]).unwrap();
    let key = fs.files.keys().find(|k| k.ends_with(".webp")).unwrap().clone();
    fs.files.remove(&key);
    let r = verify(&fs);
    assert!(r.errors.iter().any(|e| e.contains("not listed")), "{:?}", r.errors);
    assert!(r.errors.iter().any(|e| e.contains("file is missing")), "{:?}", r.errors);
    assert!(r.errors.iter().any(|e| e.contains("missing image")), "{:?}", r.errors);
}

#[test]
fn unknown_major_schema_version_is_refused() {
    let mut fs = load("sample-words-1-en-US.acornbundle");
    let mut m: serde_json::Value = fs.json("manifest.json").unwrap();
    m["schema_versions"]["acorn-export"] = "2".into();
    fs.files.insert("manifest.json".into(), serde_json::to_vec(&m).unwrap());
    let r = verify(&fs);
    assert!(r.errors.iter().any(|e| e.contains("major version 1")), "{:?}", r.errors);
}

#[test]
fn schema_violation_and_bad_notice_are_reported() {
    let mut fs = load("disc-labels-qaa.acornbundle");
    let mut m: serde_json::Value = fs.json("manifest.json").unwrap();
    m["notices"][0]["text"] = serde_json::json!({});
    m["description"] = serde_json::json!({"en_US": "x"});
    fs.files.insert("manifest.json".into(), serde_json::to_vec(&m).unwrap());
    let r = verify(&fs);
    assert!(!r.ok);
    assert!(r.errors.iter().any(|e| e.contains("must_display but has no text")), "{:?}", r.errors);
    assert!(r.errors.iter().any(|e| e.starts_with("manifest.json:")), "{:?}", r.errors);
}

#[test]
fn unsafe_paths_and_folder_prefix() {
    let mut fs = FileSet::new();
    assert!(fs.add("../etc/passwd", vec![]).is_err());
    assert!(fs.add("a//b", vec![]).is_err());
    // a host that hands over `name.acornbundle/...` paths still verifies
    let src = load("sample-words-1-en-US.acornbundle");
    let mut wrapped = FileSet::new();
    for (k, v) in &src.files {
        wrapped.add(&format!("x.acornbundle/{k}"), v.clone()).unwrap();
    }
    wrapped.strip_common_root();
    assert!(verify(&wrapped).ok);
}

#[test]
fn outline_and_lesson_view_follow_disc_order() {
    let fs = load("sample-words-1-en-US.acornbundle");
    let c = fs.json("content/course.json").unwrap();
    let o = course::outline(&c);
    assert_eq!(o.lessons.len(), 1);
    let l = &o.lessons[0];
    assert_eq!(l.key, "things/first-words");
    assert!(l.challenge_count > 0 && l.act_count > l.challenge_count);
    let v = course::lesson(&c, &l.key).unwrap();
    assert_eq!(v.acts.len(), l.act_count);
    let first = &v.acts[0];
    assert_eq!(first.usage, "given");
    assert_eq!(first.text, "an apple");
    assert!(first.image.as_deref().unwrap().starts_with("media/"));
    assert!(fs.get(first.image.as_deref().unwrap()).is_some());
    assert!(course::lesson(&c, "nope/nope").is_none());
}

#[test]
fn notices_progress_and_summary() {
    let fs = load("disc-labels-qaa.acornbundle");
    let disc = verify(&fs).disc.unwrap();
    let c = fs.json("content/course.json").unwrap();
    let mut p = progress::Progress::default();
    assert_eq!(progress::pending_notices(&p, &disc).len(), 1);
    progress::acknowledge_notices(&mut p, &disc, 1000);
    assert!(progress::pending_notices(&p, &disc).is_empty());
    // changed wording is shown again
    let mut changed = disc.clone();
    changed.notices[0].text.insert("en".into(), "New wording.".into());
    assert_eq!(progress::pending_notices(&p, &changed).len(), 1);

    let o = course::outline(&c);
    let key = o.lessons[0].key.clone();
    progress::record_act(&mut p, &disc, &key, "a/s/act-1", "incorrect", 2000).unwrap();
    progress::record_act(&mut p, &disc, &key, "a/s/act-1", "correct", 3000).unwrap();
    assert!(progress::record_act(&mut p, &disc, &key, "a/s/act-1", "maybe", 1).is_err());
    progress::complete_lesson(&mut p, &disc, &key, 4000);
    let s = progress::summary(&p, &disc, &o);
    assert!(s[0].completed && s[0].correct == 1 && s[0].incorrect == 0);
    let a = &p.courses[&disc.id].lessons[&key].acts["a/s/act-1"];
    assert_eq!((a.attempts, a.last_at), (2, 3000));
    // round-trips through JSON; garbage resets to empty
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(progress::parse(&json), p);
    assert_eq!(progress::parse("{nope"), progress::Progress::default());
    progress::forget_course(&mut p, &disc.id);
    assert!(p.courses.is_empty());
}

#[test]
fn checker_uses_disc_fold_profile() {
    let fs = load("sample-words-1-en-US.acornbundle");
    let prof = fs.json("runtime_profile.json").unwrap();
    let ans = vec!["an apple".to_string()];
    assert_eq!(check::check(&ans, "an  apple ", &prof, "strict").verdict, "correct");
    assert_eq!(check::check(&ans, "An Apple", &prof, "loose").verdict, "accepted");
    assert_eq!(check::check(&ans, "a pear", &prof, "loose").verdict, "incorrect");
}

/// Real generator output, when present on this machine (not committed: audio).
#[test]
fn latin_classical_disc_from_the_generator_if_present() {
    let p = std::env::var("ACORN_LATIN_DISC").map(PathBuf::from).unwrap_or_else(|_| {
        PathBuf::from("/workspace/content-pack-gen/content-generator/out/l1-bundles/latin-l1-la-x-classic.acornbundle")
    });
    if !p.join("manifest.json").is_file() {
        eprintln!("skipped: {} not present", p.display());
        return;
    }
    let fs = bundle::read_dir(&p).unwrap();
    let r = verify(&fs);
    assert!(r.ok, "{:?}", r.errors);
    let d = r.disc.unwrap();
    assert_eq!(d.bcp47, "la-x-classic");
    assert!(d.native_name.is_some());
    let c = fs.json("content/course.json").unwrap();
    let o = course::outline(&c);
    let v = course::lesson(&c, &o.lessons[0].key).unwrap();
    assert!(v.acts.iter().any(|a| a.audio.is_some()));
    assert!(v.acts.iter().all(|a| a.audio.as_ref().map(|f| fs.get(f).is_some()).unwrap_or(true)));
}

/// Recompute manifest hashes after a test edits files.
fn rehash(fs: &mut FileSet) {
    let mut m: serde_json::Value = fs.json("manifest.json").unwrap();
    let mut h = serde_json::Map::new();
    for (k, v) in &fs.files {
        if k != "manifest.json" {
            h.insert(k.clone(), bundle::sha256_hex(v).into());
        }
    }
    m["hashes"] = serde_json::Value::Object(h);
    fs.files.insert("manifest.json".into(), serde_json::to_vec(&m).unwrap());
}

#[test]
fn keyboard_translit_tables_are_checked() {
    let mut fs = load("sample-words-1-en-US.acornbundle");
    let mut prof: serde_json::Value = serde_json::from_slice(fs.get("runtime_profile.json").unwrap()).unwrap();
    prof["keyboard"] = serde_json::json!({
        "default": "latn-letters",
        "profiles": [{"id": "latn-letters", "script": "default", "letters": ["a"], "translit": ["input/translit/demo.json"]}]
    });
    let table = serde_json::json!({
        "schema": "acorn-translit/1", "id": "demo", "from_script": "Latn", "to_script": "Latn",
        "rules": [{"in": "a_", "out": "ā"}], "inverse": null,
        "tests": [{"in": "a_", "out": "ā"}]
    });
    fs.add("runtime_profile.json", serde_json::to_vec(&prof).unwrap()).unwrap();
    fs.add("input/translit/demo.json", serde_json::to_vec(&table).unwrap()).unwrap();
    rehash(&mut fs);
    let r = verify(&fs);
    assert!(r.ok, "{:?}", r.errors);

    // A failing table test refuses the disc.
    let mut bad = table.clone();
    bad["tests"] = serde_json::json!([{"in": "a_", "out": "a"}]);
    fs.add("input/translit/demo.json", serde_json::to_vec(&bad).unwrap()).unwrap();
    rehash(&mut fs);
    let r = verify(&fs);
    assert!(r.errors.iter().any(|e| e.contains("test failed")), "{:?}", r.errors);

    // A missing table is an error too.
    fs.files.remove("input/translit/demo.json");
    rehash(&mut fs);
    let r = verify(&fs);
    assert!(r.errors.iter().any(|e| e.contains("input/translit/demo.json")), "{:?}", r.errors);
}

#[test]
fn rtl_disc_carries_direction() {
    let r = verify(&load("rtl-sample-he.acornbundle"));
    assert!(r.ok, "{:?}", r.errors);
    let d = r.disc.unwrap();
    assert_eq!(d.direction, "rtl");
    assert_eq!(d.native_name.as_deref(), Some("\u{05D3}\u{05D5}\u{05D2}\u{05DE}\u{05D4} \u{05DE}\u{05D9}\u{05DE}\u{05D9}\u{05DF} \u{05DC}\u{05E9}\u{05DE}\u{05D0}\u{05DC}"));
}
