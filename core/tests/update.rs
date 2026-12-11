//! Course update keeps progress; leftovers are set aside, not deleted.

use acorn_core::course::outline;
use acorn_core::engine::Engine;
use acorn_core::Disc;
use serde_json::{json, Value};

fn act(id: &str, r: &str) -> Value {
    json!({"id": id, "usage": "challenge", "ref": r, "texts": {"latn": r}, "answer_set": [{"text": r}]})
}

fn course(lessons: &[(&str, &[(&str, &str)])]) -> Value {
    let ls: Vec<Value> = lessons
        .iter()
        .map(|(l, acts)| json!({"id": l, "activities": [{"id": "v", "type": "vocab", "steps": [{"id": "s", "acts": acts.iter().map(|(a, r)| act(a, r)).collect::<Vec<_>>()}]}]}))
        .collect();
    json!({"course": {"id": "c", "speech_script": "latn"}, "units": [{"id": "u", "lessons": ls}]})
}

fn disc(version: &str) -> Disc {
    serde_json::from_value(json!({"id": "d1", "family": "f", "variant": "v", "content_version": version, "bcp47": "xx", "title": "t", "direction": "ltr"})).unwrap()
}

fn play(e: &mut Engine, d: &Disc, lesson: &str, acts: &[(&str, &str)], now: i64) {
    for (a, r) in acts {
        e.record_act(d, lesson, &format!("v/s/{a}"), r, "correct", "lesson", now - 5).unwrap();
    }
    e.complete_lesson(d, lesson, 0, now).unwrap();
}

#[test]
fn nothing_to_reconcile_before_any_progress() {
    let mut e = Engine::open(None).unwrap();
    let c = course(&[("l1", &[("a", "w1")])]);
    let r = e.reconcile(&disc("1"), &outline(&c), 5).unwrap();
    assert!(!r.had_progress);
    assert_eq!(r.new_version, "1");
}

#[test]
fn an_update_keeps_progress_and_sets_aside_what_the_new_version_dropped() {
    let mut e = Engine::open(None).unwrap();
    let v1 = course(&[("l1", &[("a", "w1"), ("b", "w2")]), ("l2", &[("c", "w3")])]);
    let (d1, d2) = (disc("1"), disc("2"));
    play(&mut e, &d1, "u/l1", &[("a", "w1"), ("b", "w2")], 1000);
    play(&mut e, &d1, "u/l2", &[("c", "w3")], 2000);
    // version 2: lesson l2 is gone, act b is gone, w2 and w3 are no longer taught, l3 is new
    let v2 = course(&[("l1", &[("a", "w1")]), ("l3", &[("d", "w4")])]);
    let r = e.reconcile(&d2, &outline(&v2), 9000).unwrap();
    assert_eq!((r.had_progress, r.previous_version.as_str(), r.new_version.as_str()), (true, "1", "2"));
    assert_eq!((r.lessons_kept, r.lessons_orphaned, r.lessons_restored), (1, 1, 0));
    assert_eq!((r.cards_kept, r.cards_orphaned, r.cards_restored), (1, 2, 0));
    // l1 is still finished, and only the act that still exists counts toward its score
    let s = e.summary(&d2, &outline(&v2)).unwrap();
    assert!(s[0].completed);
    assert_eq!((s[0].correct, s[0].challenges), (1, 1));
    assert!(!s[1].completed);
    // orphaned cards leave the queue and the stats
    let st = e.srs_stats("d1", 10_000_000_000).unwrap();
    assert_eq!(st.cards, 1);
    // the old results are still in a backup
    assert!(e.export_json(1).unwrap().contains("u/l2"));
    // bringing the old content back restores them
    let r = e.reconcile(&d1, &outline(&v1), 10_000).unwrap();
    assert_eq!((r.lessons_restored, r.cards_restored, r.lessons_orphaned), (1, 2, 0));
    assert_eq!(e.srs_stats("d1", 10_000_000_000).unwrap().cards, 3);
    // a second run changes nothing
    let r = e.reconcile(&d1, &outline(&v1), 11_000).unwrap();
    assert_eq!((r.lessons_kept, r.lessons_restored, r.lessons_orphaned, r.cards_kept), (2, 0, 0, 3));
}

#[test]
fn progress_outlives_the_disc_until_the_learner_deletes_it() {
    let mut e = Engine::open(None).unwrap();
    let c = course(&[("l1", &[("a", "w1")])]);
    let d = disc("1");
    play(&mut e, &d, "u/l1", &[("a", "w1")], 1000);
    let list = e.call("progress.courses", &json!({})).unwrap();
    assert_eq!(list[0]["disc_id"], "d1");
    assert_eq!((list[0]["lessons_done"].as_u64(), list[0]["cards"].as_u64()), (Some(1), Some(1)));
    // reinstalling the same disc later finds its progress
    let r = e.call("course.reconcile", &json!({"disc": d, "course": c})).unwrap();
    assert_eq!(r["had_progress"], true);
    e.call("progress.forget_course", &json!({"disc_id": "d1"})).unwrap();
    assert_eq!(e.call("progress.courses", &json!({})).unwrap().as_array().unwrap().len(), 0);
}

/// Content 1.1.0 scopes activity, step and act ids to their parent; stored act keys follow (review F-05).
#[test]
fn stored_act_keys_follow_the_scoped_ids_of_a_newer_version() {
    let mut e = Engine::open(None).unwrap();
    // 1.0.0: ids repeat across lessons (`v/s/a`); the learner finished l1 and answered two acts
    let d1 = disc("1.0.0");
    play(&mut e, &d1, "u/l1", &[("a", "w1"), ("b", "w2")], 1000);
    // 1.1.0: the same course with ids scoped to the parent: lesson . activity . step . act
    let scoped = |l: &str, acts: &[(&str, &str)]| {
        let a = format!("{l}.v");
        let st = format!("{a}.s");
        json!({"id": l, "activities": [{"id": a, "type": "vocab", "steps": [{"id": st, "acts":
            acts.iter().map(|(x, r)| act(&format!("{st}.{x}"), r)).collect::<Vec<_>>()}]}]})
    };
    let v2 = json!({"course": {"id": "c", "speech_script": "latn"}, "units": [{"id": "u", "lessons": [scoped("l1", &[("a", "w1"), ("b", "w2")])]}]});
    let mut d2 = disc("1.1.0");
    d2.id_aliases = json!({"scoped_ids": {"separator": ".", "levels": ["activity", "step", "act"], "since": "1.1.0"}});
    // without the alias block the old keys no longer match, and the lesson score would drop to 0
    let mut plain = disc("1.1.0");
    plain.id_aliases = Value::Null;
    let before = e.summary(&plain, &outline(&v2)).unwrap();
    assert_eq!((before[0].correct, before[0].challenges), (0, 2));
    let r = e.reconcile(&d2, &outline(&v2), 9000).unwrap();
    assert_eq!(r.act_keys_migrated, 4);              // 2 act_result rows + 2 attempt rows
    assert_eq!((r.lessons_kept, r.lessons_orphaned), (1, 0));
    let s = e.summary(&d2, &outline(&v2)).unwrap();
    assert!(s[0].completed);
    assert_eq!((s[0].correct, s[0].challenges), (2, 2));
    // running it again changes nothing
    assert_eq!(e.reconcile(&d2, &outline(&v2), 9100).unwrap().act_keys_migrated, 0);
    // a disc that does not declare the alias is left untouched
    let mut e2 = Engine::open(None).unwrap();
    play(&mut e2, &d1, "u/l1", &[("a", "w1")], 1000);
    assert_eq!(e2.reconcile(&plain, &outline(&v2), 9000).unwrap().act_keys_migrated, 0);
}


/// Real First Words L1 Classical Latin: 0.5.0 stored unscoped act keys (`meet/m1/act-…`);
/// 0.6.0 ships content 1.1.0 with `id_aliases.scoped_ids`. Progress must still count after reconcile.
#[test]
fn classic_l1_progress_survives_the_1_1_0_id_aliases() {
    fn load(name: &str) -> Value {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    }
    fn challenges(course: &Value) -> Vec<(String, String, String)> {
        let mut out = vec![];
        for u in course["units"].as_array().unwrap() {
            for l in u["lessons"].as_array().unwrap() {
                let lk = format!("{}/{}", u["id"].as_str().unwrap(), l["id"].as_str().unwrap());
                for a in l["activities"].as_array().unwrap() {
                    for s in a["steps"].as_array().unwrap() {
                        for x in s["acts"].as_array().unwrap() {
                            if x["usage"] != "challenge" {
                                continue;
                            }
                            let ak = format!("{}/{}/{}", a["id"].as_str().unwrap(), s["id"].as_str().unwrap(), x["id"].as_str().unwrap());
                            let ans = x["answer_set"][0]["text"].as_str().unwrap().to_string();
                            out.push((lk.clone(), ak, ans));
                        }
                    }
                }
            }
        }
        out
    }
    fn disc_at(version: &str, aliases: bool) -> Disc {
        let mut d: Disc = serde_json::from_value(json!({
            "id": "first-words-1-la-x-classic",
            "family": "first-words-1",
            "variant": "la-x-classic",
            "content_version": version,
            "bcp47": "la-x-classic",
            "title": "Latin (Classical Pronunciation) — First Words",
            "direction": "ltr"
        }))
        .unwrap();
        if aliases {
            d.id_aliases = json!({"scoped_ids": {"separator": ".", "levels": ["activity", "step", "act"], "since": "1.1.0"}});
        }
        d
    }

    let v050 = load("classic-l1-1.0.0-lesson1.json");
    let v060 = load("classic-l1-1.1.0-lesson1.json");
    let old_acts = challenges(&v050);
    let new_acts = challenges(&v060);
    assert_eq!(old_acts.len(), 30);
    assert_eq!(new_acts.len(), 30);
    assert!(old_acts[0].1.starts_with("meet/"), "{}", old_acts[0].1);
    assert!(new_acts[0].1.starts_with("hello-w1.meet/"), "{}", new_acts[0].1);

    let mut e = Engine::open(None).unwrap();
    let d1 = disc_at("1.0.0", false);
    for (lk, ak, ans) in &old_acts {
        e.record_act(&d1, lk, ak, ans, "correct", "lesson", 1_000).unwrap();
    }
    e.complete_lesson(&d1, &old_acts[0].0, 0, 2_000).unwrap();
    let before = e.summary(&d1, &outline(&v050)).unwrap();
    assert!(before[0].completed);
    assert_eq!((before[0].correct, before[0].challenges), (30, 30));

    let d2 = disc_at("1.1.0", true);
    // without migration the new outline would see none of those answers
    let mut plain = disc_at("1.1.0", false);
    plain.id_aliases = Value::Null;
    let lost = e.summary(&plain, &outline(&v060)).unwrap();
    assert_eq!((lost[0].correct, lost[0].challenges), (0, 30));

    let r = e.reconcile(&d2, &outline(&v060), 9_000).unwrap();
    assert_eq!(r.previous_version, "1.0.0");
    assert_eq!(r.new_version, "1.1.0");
    assert!(r.act_keys_migrated > 0, "expected stored keys to be rewritten, got {}", r.act_keys_migrated);
    assert_eq!((r.lessons_kept, r.lessons_orphaned), (1, 0));
    let s = e.summary(&d2, &outline(&v060)).unwrap();
    assert!(s[0].completed, "the finished lesson must still be marked done");
    assert_eq!((s[0].correct, s[0].challenges), (30, 30));
    assert_eq!(e.reconcile(&d2, &outline(&v060), 9_100).unwrap().act_keys_migrated, 0);
}
