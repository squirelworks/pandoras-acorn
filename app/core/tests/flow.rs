//! Lesson flow: lesson, unit and level unlocking.

use acorn_core::course::outline;
use acorn_core::engine::Engine;
use acorn_core::flow::Installed;
use acorn_core::Disc;
use serde_json::{json, Value};

fn course(units: &[&[&str]]) -> Value {
    let us: Vec<Value> = units
        .iter()
        .enumerate()
        .map(|(i, ls)| {
            json!({"id": format!("u{i}"), "lessons": ls.iter().map(|l| json!({"id": l, "activities": [{"id": "v", "type": "vocab", "steps": [{"id": "s", "acts": [
                {"id": "a", "usage": "challenge", "ref": format!("r-{i}-{l}"), "texts": {"latn": "x"}, "answer_set": [{"text": "x"}]}]}]}]})).collect::<Vec<_>>()})
        })
        .collect();
    json!({"course": {"id": "c", "speech_script": "latn"}, "units": us})
}

fn disc(id: &str, lang: &str, variant: &str, level: u32) -> Disc {
    serde_json::from_value(json!({"id": id, "family": "f", "variant": variant, "content_version": "1", "bcp47": "xx", "lang_key": lang, "variant_id": variant, "level": level, "title": "t", "direction": "ltr"})).unwrap()
}

fn status(e: &Engine, d: &Disc, c: &Value, inst: &[Installed]) -> Vec<(String, String)> {
    e.flow(d, &outline(c), inst).unwrap().lessons.into_iter().map(|l| (l.key, l.status)).collect()
}

fn st(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

#[test]
fn every_lesson_is_open_and_next_recommends_the_first_unfinished_one() {
    let c = course(&[&["a", "b"], &["c"]]);
    let d = disc("d1", "xx", "v", 1);
    let mut e = Engine::open(None).unwrap();
    // nothing is locked, not even a later unit
    assert_eq!(status(&e, &d, &c, &[]), st(&[("u0/a", "open"), ("u0/b", "open"), ("u1/c", "open")]));
    assert_eq!(e.flow(&d, &outline(&c), &[]).unwrap().next.as_deref(), Some("u0/a"));
    // finishing a later lesson first (skipping ahead) leaves the recommendation on the first unfinished one
    e.complete_lesson(&d, "u1/c", 0, 5).unwrap();
    assert_eq!(status(&e, &d, &c, &[]), st(&[("u0/a", "open"), ("u0/b", "open"), ("u1/c", "done")]));
    assert_eq!(e.flow(&d, &outline(&c), &[]).unwrap().next.as_deref(), Some("u0/a"));
    e.complete_lesson(&d, "u0/a", 0, 10).unwrap();
    assert_eq!(e.flow(&d, &outline(&c), &[]).unwrap().next.as_deref(), Some("u0/b"));
    e.complete_lesson(&d, "u0/b", 0, 20).unwrap();
    let f = e.flow(&d, &outline(&c), &[]).unwrap();
    assert!(f.units[0].completed && f.units[1].completed);
    assert!(f.next.is_none() && f.completed);
}

#[test]
fn the_old_open_everything_setting_is_gone() {
    let mut e = Engine::open(None).unwrap();
    assert!(e.call("settings.set", &json!({"key": "unlock_all", "value": "true"})).is_err());
}

#[test]
fn unit_review_is_ready_only_when_the_unit_is_done_and_has_cards() {
    let c = course(&[&["a"], &["b"]]);
    let d = disc("d1", "xx", "v", 1);
    let mut e = Engine::open(None).unwrap();
    e.record_act(&d, "u0/a", "v/s/a", "r-0-a", "correct", "lesson", 5).unwrap();
    e.complete_lesson(&d, "u0/a", 0, 10).unwrap();
    let f = e.flow(&d, &outline(&c), &[]).unwrap();
    assert!(f.units[0].review_ready);
    assert!(!f.units[1].review_ready);
}

#[test]
fn an_unfinished_earlier_level_is_a_hint_not_a_lock() {
    let c2 = course(&[&["x"]]);
    let (l1, l2) = (disc("lvl-one", "xx", "v", 1), disc("lvl-two", "xx", "v", 2));
    let other = disc("other-two", "yy", "v", 2);
    let inst = vec![Installed { disc: l1.clone(), lessons: vec!["u0/a".into(), "u0/b".into()] }, Installed { disc: l2.clone(), lessons: vec!["u0/x".into()] }];
    let mut e = Engine::open(None).unwrap();
    let f = e.flow(&l2, &outline(&c2), &inst).unwrap();
    let hint = f.earlier_level.clone().expect("level 1 is installed and unfinished");
    assert_eq!((hint.disc.as_str(), hint.level, hint.lessons_done, hint.lessons_total), ("lvl-one", 1, 0, 2));
    assert_eq!(f.lessons[0].status, "open", "level 2 lessons can be started anyway");
    assert_eq!(f.next.as_deref(), Some("u0/x"));
    // a different language's level 2 has no hint
    assert!(e.flow(&other, &outline(&c2), &inst).unwrap().earlier_level.is_none());
    e.complete_lesson(&l1, "u0/a", 0, 10).unwrap();
    assert_eq!(e.flow(&l2, &outline(&c2), &inst).unwrap().earlier_level.unwrap().lessons_done, 1);
    e.complete_lesson(&l1, "u0/b", 0, 20).unwrap();
    assert!(e.flow(&l2, &outline(&c2), &inst).unwrap().earlier_level.is_none());
    // level 1 not installed: no hint
    assert!(e.flow(&l2, &outline(&c2), &[]).unwrap().earlier_level.is_none());
}

#[test]
fn the_api_takes_installed_discs() {
    let c = course(&[&["a"]]);
    let d = disc("d1", "xx", "v", 1);
    let mut e = Engine::open(None).unwrap();
    let r = e.call("flow.get", &json!({"disc": d, "course": c, "installed": []})).unwrap();
    assert_eq!(r["next"], "u0/a");
    assert_eq!(r["lessons"][0]["status"], "open");
}

#[test]
fn library_groups_levels_of_one_language_in_order_and_level_two_stands_alone() {
    let l2 = disc("la-2", "la", "classic", 2);
    let l1 = disc("la-1", "la", "classic", 1);
    let eccl = disc("la-e-1", "la", "eccl", 1);
    let g3 = disc("grc-3", "grc", "attic", 3);
    let gs = acorn_core::flow::level_groups(&[l2.clone(), g3.clone(), l1.clone(), eccl.clone()]);
    assert_eq!(gs.len(), 3);
    assert_eq!(gs[0].discs, ["la-1", "la-2"]);
    assert_eq!(gs[0].levels, [1, 2]);
    assert!(gs[0].missing_levels.is_empty());
    assert_eq!(gs[1].discs, ["grc-3"]);
    assert_eq!(gs[1].missing_levels, [1, 2]);
    assert_eq!(gs[2].variant_id, "eccl");
    // level 2 installed alone opens: nothing to finish first
    let mut e = Engine::open(None).unwrap();
    let c = course(&[&["a"]]);
    let f = e.flow(&l2, &outline(&c), &[]).unwrap();
    assert!(f.earlier_level.is_none());
    assert_eq!(f.lessons[0].status, "open");
    let v = e.call("library.groups", &json!({"discs": [l2, l1]})).unwrap();
    assert_eq!(v[0]["discs"], json!(["la-1", "la-2"]));
}
