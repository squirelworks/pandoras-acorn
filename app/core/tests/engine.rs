//! The SQLite-backed engine on real discs: progress, backup, export, import.

use std::path::{Path, PathBuf};

use acorn_core::engine::Engine;
use acorn_core::{bundle, course, progress, verify, Disc};
use serde_json::{json, Value};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn disc(name: &str) -> (Disc, Value) {
    let files = bundle::read_dir(&fixture(name)).unwrap();
    let r = verify(&files);
    assert!(r.ok, "{:?}", r.errors);
    (r.disc.unwrap(), files.json("content/course.json").unwrap())
}

fn first_lesson(course: &Value) -> (String, Vec<course::ActView>) {
    let o = course::outline(course);
    let key = o.lessons[0].key.clone();
    let acts = course::lesson(course, &key).unwrap().acts;
    (key, acts)
}

#[test]
fn new_engine_is_dirty_and_survives_a_save() {
    let mut e = Engine::open(None).unwrap();
    assert!(e.is_dirty());
    e.set_setting("audio_speed", "0.8", 5).unwrap();
    let bytes = e.save().unwrap();
    assert!(!e.is_dirty());
    let e2 = Engine::open(Some(&bytes)).unwrap();
    assert!(!e2.is_dirty());
    assert_eq!(e2.settings().unwrap()["audio_speed"], "0.8");
}

#[test]
fn a_database_from_a_newer_app_is_refused_not_damaged() {
    let mut e = Engine::open(None).unwrap();
    // pretend a later version wrote it
    let bytes = {
        e.call("settings.set", &json!({"key": "audio_speed", "value": "0.9", "now": 1})).unwrap();
        let mut b = e.save().unwrap();
        // user_version lives at byte offset 60 of the header
        b[60..64].copy_from_slice(&99u32.to_be_bytes());
        b
    };
    let err = Engine::open(Some(&bytes)).err().unwrap();
    assert!(err.contains("newer version"), "{err}");
}

#[test]
fn lesson_progress_and_summary() {
    let (d, c) = disc("sample-words-1-en-US.acornbundle");
    let (key, acts) = first_lesson(&c);
    let challenges: Vec<_> = acts.iter().filter(|a| a.usage == "challenge").collect();
    assert!(challenges.len() >= 2);
    let mut e = Engine::open(None).unwrap();
    e.record_act(&d, &key, &challenges[0].key, &challenges[0].reference, "correct", "lesson", 1000).unwrap();
    e.record_act(&d, &key, &challenges[1].key, &challenges[1].reference, "incorrect", "lesson", 2000).unwrap();
    e.record_act(&d, &key, &challenges[1].key, &challenges[1].reference, "accepted", "lesson", 3000).unwrap();
    assert!(e.record_act(&d, &key, "x", "", "perfect", "lesson", 1).is_err());
    let o = course::outline(&c);
    let s = &e.summary(&d, &o).unwrap()[0];
    assert!(!s.completed);
    assert_eq!((s.correct, s.incorrect), (2, 0));
    e.complete_lesson(&d, &key, 0, 4000).unwrap();
    assert!(e.summary(&d, &o).unwrap()[0].completed);
    // a newer disc version marks the earned result as older
    let mut newer = d.clone();
    newer.content_version = "99".into();
    assert!(e.summary(&newer, &o).unwrap()[0].older_version);
    e.forget_course(&d.id).unwrap();
    assert!(!e.summary(&d, &o).unwrap()[0].completed);
}

#[test]
fn notices_are_shown_until_acknowledged_and_again_when_reworded() {
    let (d, _) = disc("disc-labels-qaa.acornbundle");
    let mut e = Engine::open(None).unwrap();
    assert_eq!(e.pending_notices(&d).unwrap().len(), 1);
    e.acknowledge_notices(&d, 10).unwrap();
    assert!(e.pending_notices(&d).unwrap().is_empty());
    let mut reworded = d.clone();
    reworded.notices[0].text.insert("en".into(), "Changed wording".into());
    assert_eq!(e.pending_notices(&reworded).unwrap().len(), 1);
}

fn busy_engine() -> (Engine, Disc, Value) {
    let (d, c) = disc("sample-words-1-en-US.acornbundle");
    let (key, acts) = first_lesson(&c);
    let mut e = Engine::open(None).unwrap();
    for (i, a) in acts.iter().filter(|a| a.usage == "challenge").enumerate() {
        e.record_act(&d, &key, &a.key, &a.reference, if i % 2 == 0 { "correct" } else { "incorrect" }, "lesson", 1000 + i as i64).unwrap();
    }
    e.complete_lesson(&d, &key, 0, 9000).unwrap();
    e.set_setting("ui_locale", "ja", 7).unwrap();
    (e, d, c)
}

#[test]
fn export_then_import_replace_reproduces_the_learner_data() {
    let (a, d, c) = busy_engine();
    let json = a.export_json(123).unwrap();
    let v: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["schema"], "acorn-backup/1");
    let mut b = Engine::open(None).unwrap();
    b.set_setting("junk", "x", 1).unwrap();
    let rep = b.import(json.as_bytes(), "replace").unwrap();
    assert!(rep.rows["act_result"] > 0);
    assert_eq!(b.settings().unwrap(), a.settings().unwrap());
    let o = course::outline(&c);
    assert_eq!(b.summary(&d, &o).unwrap(), a.summary(&d, &o).unwrap());
    // exporting again gives the same tables
    let v2: Value = serde_json::from_str(&b.export_json(123).unwrap()).unwrap();
    assert_eq!(v["tables"], v2["tables"]);
}

#[test]
fn merge_keeps_the_newest_value_and_adds_missing_rows() {
    let (a, d, c) = busy_engine();
    let json = a.export_json(1).unwrap();
    let (key, acts) = first_lesson(&c);
    let ch: Vec<_> = acts.iter().filter(|x| x.usage == "challenge").collect();
    // another device practised later and has a different answer for the first act
    let mut b = Engine::open(None).unwrap();
    b.record_act(&d, &key, &ch[0].key, &ch[0].reference, "skipped", "lesson", 50_000).unwrap();
    b.set_setting("ui_locale", "de", 99_999).unwrap();
    b.import(json.as_bytes(), "merge").unwrap();
    // newer local values win; rows only the file had arrive
    assert_eq!(b.settings().unwrap()["ui_locale"], "de");
    let o = course::outline(&c);
    let s = &b.summary(&d, &o).unwrap()[0];
    assert!(s.skipped >= 1, "{s:?}");
    assert!(s.correct + s.incorrect >= 1);
    // merging the same file twice changes nothing more
    let before = b.export_json(1).unwrap();
    b.import(json.as_bytes(), "merge").unwrap();
    assert_eq!(b.export_json(1).unwrap(), before);
}

#[test]
fn a_bad_backup_changes_nothing() {
    let (mut a, _, _) = busy_engine();
    let before = a.export_json(1).unwrap();
    for bad in [
        "not json".to_string(),
        r#"{"schema":"other/1","tables":{}}"#.to_string(),
        r#"{"schema":"acorn-backup/1","db_version":1,"tables":{"sqlite_master":{"columns":[],"rows":[]}}}"#.to_string(),
        r#"{"schema":"acorn-backup/1","db_version":1,"tables":{"course":{"columns":["disc_id"],"rows":[["x"]]}}}"#.to_string(),
        r#"{"schema":"acorn-backup/1","db_version":9,"tables":{}}"#.to_string(),
    ] {
        assert!(a.import(bad.as_bytes(), "replace").is_err(), "{bad}");
    }
    assert!(a.import(b"{}", "wipe").is_err());
    assert_eq!(a.export_json(1).unwrap(), before);
}

#[test]
fn a_raw_database_file_can_be_imported_too() {
    let (mut a, d, c) = busy_engine();
    let raw = a.save().unwrap();
    let mut b = Engine::open(None).unwrap();
    b.import(&raw, "replace").unwrap();
    let o = course::outline(&c);
    assert_eq!(b.summary(&d, &o).unwrap(), a.summary(&d, &o).unwrap());
}

#[test]
fn csv_export_lists_attempts_with_quoting() {
    let (e, d, _) = busy_engine();
    let csv = e.export_csv().unwrap();
    assert!(csv.starts_with("kind,disc_id,lesson_key,act_key,card_key,result,at_ms\n"));
    assert!(csv.lines().skip(1).all(|l| l.contains(&d.id)));
}

#[test]
fn old_json_progress_moves_into_the_database() {
    let (d, c) = disc("sample-words-1-en-US.acornbundle");
    let (key, acts) = first_lesson(&c);
    let a = acts.iter().find(|a| a.usage == "challenge").unwrap();
    let mut p = progress::Progress::default();
    progress::record_act(&mut p, &d, &key, &a.key, "correct", 100).unwrap();
    progress::complete_lesson(&mut p, &d, &key, 200);
    let mut e = Engine::open(None).unwrap();
    assert_eq!(e.import_legacy(&serde_json::to_string(&p).unwrap(), 300).unwrap(), 1);
    let s = &e.summary(&d, &course::outline(&c)).unwrap()[0];
    assert!(s.completed && s.correct == 1);
    // garbage is ignored, not fatal
    assert_eq!(e.import_legacy("{{{", 1).unwrap(), 0);
}

#[test]
fn the_command_api_round_trips_and_rejects_unknown_methods() {
    let (d, c) = disc("sample-words-1-en-US.acornbundle");
    let (key, acts) = first_lesson(&c);
    let a = acts.iter().find(|a| a.usage == "challenge").unwrap();
    let mut e = Engine::open(None).unwrap();
    let disc_json = serde_json::to_value(&d).unwrap();
    e.call("progress.record_act", &json!({"disc": disc_json, "lesson_key": key, "act_key": a.key, "ref": a.reference, "verdict": "correct", "now": 5})).unwrap();
    let s = e.call("progress.summary", &json!({"disc": disc_json, "course": c.to_string()})).unwrap();
    assert_eq!(s[0]["correct"], 1);
    assert!(e.call("nope", &json!({})).is_err());
    assert!(e.call("progress.summary", &json!({"disc": disc_json})).is_err());
}

#[test]
fn settings_are_validated_and_have_defaults() {
    let mut e = Engine::open(None).unwrap();
    let all = e.call("settings.all", &json!({})).unwrap();
    assert_eq!((all["audio_speed"].as_str(), all["typing_aids"].as_str(), all["ui_language"].as_str()), (Some("1"), Some("auto"), Some("auto")));
    assert_eq!(e.call("settings.set", &json!({"key": "audio_speed", "value": 0.80})).unwrap(), "0.8");
    assert_eq!(e.call("settings.set", &json!({"key": "typing_aids", "value": "off"})).unwrap(), "off");
    assert_eq!(e.call("settings.set", &json!({"key": "ui_language", "value": "ar"})).unwrap(), "ar");
    for (k, v) in [("audio_speed", "3"), ("audio_speed", "fast"), ("typing_aids", "maybe"), ("ui_language", "Not A Tag"), ("nope", "1"), ("unlock_all", "yes")] {
        assert!(e.call("settings.set", &json!({"key": k, "value": v})).is_err(), "{k}={v}");
    }
    assert_eq!(e.call("settings.all", &json!({})).unwrap()["audio_speed"], "0.8");
    e.call("settings.reset", &json!({"key": "audio_speed"})).unwrap();
    assert_eq!(e.call("settings.all", &json!({})).unwrap()["audio_speed"], "1");
    let schema = e.call("settings.schema", &json!({})).unwrap();
    assert!(schema.as_array().unwrap().iter().any(|d| d["key"] == "audio_speed" && d["max"] == 1.5));
}
