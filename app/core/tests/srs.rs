//! Spaced review: cards from finished lessons, the due queue and review sessions.

use acorn_core::engine::Engine;
use acorn_core::Disc;
use serde_json::{json, Value};

const DAY: i64 = 86_400_000;

fn act(id: &str, r: &str, text: &str, audio: bool) -> Value {
    let mut a = json!({"id": id, "usage": "challenge", "ref": r, "texts": {"latn": text}, "answer_set": [{"text": text}]});
    if audio {
        a["audio"] = json!([{"file": format!("media/{r}.opus"), "pace": "1.0"}]);
    }
    a
}

fn course() -> Value {
    json!({"course": {"id": "c", "speech_script": "latn"}, "units": [{"id": "u", "lessons": [
        {"id": "l1", "activities": [
            {"id": "v", "type": "vocab", "steps": [{"id": "s", "acts": [act("a1", "w1", "alpha", true), act("a2", "w2", "beta", true)]}]},
            {"id": "p", "type": "pronunciation", "steps": [{"id": "s", "acts": [act("a3", "w1", "alpha", true), act("a4", "w3", "gamma", true)]}]}]},
        {"id": "l2", "activities": [
            {"id": "v", "type": "vocab", "steps": [{"id": "s", "acts": [act("b1", "w4", "delta", true), act("b2", "w5", "eta", true)]}]}]}]}]})
}

fn disc(version: &str) -> Disc {
    serde_json::from_value(json!({"id": "d1", "family": "f", "variant": "v", "content_version": version, "bcp47": "xx", "title": "t", "direction": "ltr"})).unwrap()
}

fn play(e: &mut Engine, d: &Disc, lesson: &str, answers: &[(&str, &str, &str)], since: i64, now: i64) {
    for (act, r, verdict) in answers {
        e.record_act(d, lesson, act, r, verdict, "lesson", now - 1000).unwrap();
    }
    e.complete_lesson(d, lesson, since, now).unwrap();
}

#[test]
fn finishing_a_lesson_creates_one_card_per_ref_and_the_worst_answer_wins() {
    let d = disc("1");
    let mut e = Engine::open(None).unwrap();
    // w1 appears twice: right in the vocab act, wrong in the pronunciation act
    play(&mut e, &d, "u/l1", &[("v/s/a1", "w1", "correct"), ("p/s/a3", "w1", "incorrect"), ("v/s/a2", "w2", "correct"), ("p/s/a4", "w3", "skipped")], 0, 1_000_000);
    let st = e.srs_stats("d1", 1_000_000).unwrap();
    assert_eq!(st.cards, 2, "skipped-only refs get no card");
    let due = e.due_cards("d1", 1_000_000 + 3 * DAY, 10).unwrap();
    assert_eq!(due.len(), 2);
    // the missed card (Again) comes due sooner than the correct one
    assert_eq!(due[0].card_key, "w1");
    let csv = e.export_csv().unwrap();
    assert!(csv.contains("rating,d1,,,w1,1,1000000"), "{csv}");
}

#[test]
fn only_answers_from_this_play_are_rated() {
    let d = disc("1");
    let mut e = Engine::open(None).unwrap();
    play(&mut e, &d, "u/l1", &[("v/s/a1", "w1", "incorrect")], 0, 1_000_000);
    // second play: only w2 answered; w1's old answer must not be rated again
    let since = 5_000_000;
    e.record_act(&d, "u/l1", "v/s/a2", "w2", "correct", "lesson", since + 10).unwrap();
    e.complete_lesson(&d, "u/l1", since, since + 20).unwrap();
    let csv = e.export_csv().unwrap();
    assert_eq!(csv.lines().filter(|l| l.starts_with("rating,d1,,,w1")).count(), 1);
    assert_eq!(csv.lines().filter(|l| l.starts_with("rating,d1,,,w2")).count(), 1);
}

#[test]
fn good_reviews_space_out_and_lapses_are_counted() {
    let d = disc("1");
    let mut e = Engine::open(None).unwrap();
    let t0 = 10 * DAY;
    play(&mut e, &d, "u/l1", &[("v/s/a1", "w1", "correct")], 0, t0);
    assert!(e.due_cards("d1", t0 + 1000, 5).unwrap().is_empty(), "not due right after learning");
    let first = e.due_cards("d1", t0 + 30 * DAY, 5).unwrap();
    assert_eq!(first.len(), 1);
    let i1 = e.review_answer(&d, "w1", "u/l1", "v/s/a1", "correct", t0 + 5 * DAY).unwrap().unwrap();
    let i2 = e.review_answer(&d, "w1", "u/l1", "v/s/a1", "correct", t0 + 5 * DAY + i1.interval_days.ceil() as i64 * DAY).unwrap().unwrap();
    assert!(i2.interval_days > i1.interval_days, "{i1:?} {i2:?}");
    let lapse = e.review_answer(&d, "w1", "u/l1", "v/s/a1", "incorrect", t0 + 100 * DAY).unwrap().unwrap();
    assert_eq!(lapse.lapses, 1);
    assert!(lapse.interval_days < i2.interval_days);
    // a skip changes nothing but is logged
    assert!(e.review_answer(&d, "w1", "u/l1", "v/s/a1", "skipped", t0 + 101 * DAY).unwrap().is_none());
    assert!(e.review_answer(&d, "w1", "u/l1", "v/s/a1", "maybe", 1).is_err());
    assert!(e.rate_card(&d, "w1", 9, 1).is_err());
}

#[test]
fn desired_retention_changes_the_interval() {
    let d = disc("1");
    let mut hi = Engine::open(None).unwrap();
    hi.set_setting("desired_retention", "0.97", 1).unwrap();
    let mut lo = Engine::open(None).unwrap();
    lo.set_setting("desired_retention", "0.8", 1).unwrap();
    let a = hi.rate_card(&d, "w1", 3, 0).unwrap();
    let b = lo.rate_card(&d, "w1", 3, 0).unwrap();
    assert!(b.interval_days > a.interval_days);
    // junk falls back to the default instead of breaking
    let mut e = Engine::open(None).unwrap();
    e.set_setting("desired_retention", "banana", 1).unwrap();
    assert!(e.rate_card(&d, "w1", 3, 0).is_ok());
}

#[test]
fn a_review_session_holds_due_cards_with_forms_and_is_seeded() {
    let d = disc("1");
    let c = course();
    let mut e = Engine::open(None).unwrap();
    let t0 = 10 * DAY;
    play(&mut e, &d, "u/l1", &[("v/s/a1", "w1", "correct"), ("v/s/a2", "w2", "incorrect"), ("p/s/a4", "w3", "correct")], 0, t0);
    // nothing due yet
    let none = e.review_session(&d, &c, t0 + 1000, 10, 1, None, false).unwrap();
    assert_eq!((none.items.len(), none.due_total), (0, 0));
    let s = e.review_session(&d, &c, t0 + 60 * DAY, 2, 1, None, false).unwrap();
    assert_eq!((s.items.len(), s.due_total), (2, 3));
    for it in &s.items {
        assert_eq!(it.act.reference, it.card_key);
        assert_eq!(it.exercise.act_key, it.act.key);
        assert!(!it.act.answers.is_empty());
        if !it.exercise.choices.is_empty() {
            assert_eq!(it.exercise.choices.iter().filter(|c| c.correct).count(), 1);
        }
    }
    let again = e.review_session(&d, &c, t0 + 60 * DAY, 2, 1, None, false).unwrap();
    assert_eq!(serde_json::to_string(&s.items.iter().map(|i| &i.act.key).collect::<Vec<_>>()).unwrap(), serde_json::to_string(&again.items.iter().map(|i| &i.act.key).collect::<Vec<_>>()).unwrap());
    // scope to a lesson that taught none of the cards: empty
    assert_eq!(e.review_session(&d, &c, t0 + 60 * DAY, 9, 1, Some(&["u/l2".to_string()]), false).unwrap().items.len(), 0);
    // "practise anyway" ignores due dates but still only uses learned cards
    let any = e.review_session(&d, &c, t0 + 1000, 9, 1, None, true).unwrap();
    assert_eq!(any.items.len(), 3);
}

#[test]
fn cards_do_not_leak_between_discs_and_go_with_forget() {
    let a = disc("1");
    let mut b = disc("1");
    b.id = "d2".into();
    let mut e = Engine::open(None).unwrap();
    e.rate_card(&a, "w1", 3, 0).unwrap();
    assert_eq!(e.srs_stats("d2", 0).unwrap().cards, 0);
    e.rate_card(&b, "w1", 3, 0).unwrap();
    e.forget_course("d1").unwrap();
    assert_eq!(e.srs_stats("d1", 0).unwrap().cards, 0);
    assert_eq!(e.srs_stats("d2", 0).unwrap().cards, 1);
}

#[test]
fn the_command_api_drives_a_session() {
    let d = serde_json::to_value(disc("1")).unwrap();
    let c = course();
    let mut e = Engine::open(None).unwrap();
    e.call("progress.record_act", &json!({"disc": d, "lesson_key": "u/l1", "act_key": "v/s/a1", "ref": "w1", "verdict": "incorrect", "now": 1000})).unwrap();
    e.call("progress.complete_lesson", &json!({"disc": d, "lesson_key": "u/l1", "since": 0, "now": 2000})).unwrap();
    let s = e.call("review.session", &json!({"disc": d, "course": c, "size": 5, "seed": 3, "now": 2000 + 30 * DAY})).unwrap();
    assert_eq!(s["due_total"], 1);
    let item = &s["items"][0];
    let r = e.call("review.answer", &json!({"disc": d, "card_key": item["card_key"], "lesson_key": item["lesson_key"], "act_key": item["act"]["key"], "verdict": "correct", "now": 2000 + 30 * DAY})).unwrap();
    assert_eq!(r["rating"], 3);
    assert_eq!(e.call("srs.stats", &json!({"disc_id": "d1", "now": 2000 + 30 * DAY})).unwrap()["reviews_total"], 2);
    assert_eq!(e.call("srs.due", &json!({"disc_id": "d1", "now": 2000 + 30 * DAY})).unwrap().as_array().unwrap().len(), 0);
}

#[test]
fn a_self_rated_flashcard_can_rate_easy_and_bad_ratings_are_refused() {
    let d = disc("1");
    let mut a = Engine::open(None).unwrap();
    let mut b = Engine::open(None).unwrap();
    for e in [&mut a, &mut b] {
        play(e, &d, "u/l1", &[("v/s/a1", "w1", "correct")], 0, 1_000_000);
    }
    let now = 1_000_000 + 4 * DAY;
    let good = a.review_answer(&d, "w1", "u/l1", "v/s/a1", "correct", now).unwrap().unwrap();
    let easy = b.review_answer_rated(&d, "w1", "u/l1", "v/s/a1", "correct", Some(4), now).unwrap().unwrap();
    assert!(easy.interval_days > good.interval_days, "easy {} vs good {}", easy.interval_days, good.interval_days);
    assert!(b.review_answer_rated(&d, "w1", "u/l1", "v/s/a1", "correct", Some(9), now + 1).is_err());
    let r = a.call("review.answer", &json!({"disc": d, "card_key": "w1", "lesson_key": "u/l1", "act_key": "v/s/a1", "verdict": "correct", "rating": 2, "now": now + 10})).unwrap();
    assert_eq!(r["rating"], 2);
}

/// 12 words, each taught once; the learner has finished the lesson (every word has a card).
fn twelve_words() -> (Value, Vec<(String, String, String)>) {
    let words: Vec<(String, String)> = ["answer", "goodbye", "hello", "here", "i", "name", "not", "there", "what", "where", "who", "you"].iter().map(|w| (w.to_string(), format!("t-{w}"))).collect();
    let acts: Vec<Value> = words.iter().enumerate().map(|(i, (r, t))| act(&format!("a{i}"), r, t, true)).collect();
    let course = json!({"course": {"id": "c", "speech_script": "latn"}, "units": [{"id": "u", "lessons": [
        {"id": "l1", "activities": [{"id": "v", "type": "vocab", "steps": [{"id": "s", "acts": acts}]}]}]}]});
    let answers = words.iter().enumerate().map(|(i, (r, _))| (format!("v/s/a{i}"), r.clone(), "correct".to_string())).collect();
    (course, answers)
}

fn appearances(e: &Engine, d: &Disc, course: &Value, now: i64, practise: bool, seeds: u32) -> std::collections::BTreeMap<String, u32> {
    let mut seen = std::collections::BTreeMap::new();
    for seed in 0..seeds {
        let s = e.review_session(d, course, now, 10, seed, None, practise).unwrap();
        assert_eq!(s.items.len(), 10);
        let mut keys: Vec<&str> = s.items.iter().map(|i| i.card_key.as_str()).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), 10, "a card is asked once per session");
        for i in &s.items {
            *seen.entry(i.card_key.clone()).or_insert(0) += 1;
        }
    }
    seen
}

/// "Practise anyway" used to take the first N cards in alphabetical order, so the same words came back every time.
#[test]
fn practise_anyway_spreads_over_all_words_and_favours_missed_ones() {
    let d = disc("1");
    let (course, answers) = twelve_words();
    let mut e = Engine::open(None).unwrap();
    for (a, r, v) in &answers {
        e.record_act(&d, "u/l1", a, r, v, "lesson", 999_000).unwrap();
    }
    e.complete_lesson(&d, "u/l1", 0, 1_000_000).unwrap();
    let now = 1_000_000 + 2 * DAY; // nothing is due that soon for well-known words, so this is the "practise" path
    let seeds = 600;
    let seen = appearances(&e, &d, &course, now, true, seeds);
    assert_eq!(seen.len(), 12, "every word is reachable, not just the first ten alphabetically: {seen:?}");
    // 10 of 12 per session => each word in about 83% of sessions; allow generous slack
    let expect = f64::from(seeds) * 10.0 / 12.0;
    for (k, n) in &seen {
        assert!((f64::from(*n) - expect).abs() < expect * 0.2, "{k} appeared {n} times, expected about {expect}: {seen:?}");
    }
    // the order inside a session is not alphabetical
    let s = e.review_session(&d, &course, now, 10, 5, None, true).unwrap();
    let keys: Vec<&str> = s.items.iter().map(|i| i.card_key.as_str()).collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_ne!(keys, sorted);
    // same seed, same session
    let again = e.review_session(&d, &course, now, 10, 5, None, true).unwrap();
    assert_eq!(keys, again.items.iter().map(|i| i.card_key.as_str()).collect::<Vec<_>>());

    // now the learner keeps missing "who": it comes up in practice more often than the others
    for t in 0..4 {
        let at = now + i64::from(t) * 60_000;
        e.review_answer(&d, "who", "u/l1", "v/s/a10", "incorrect", at).unwrap();
    }
    let later = now + DAY / 24;
    let seen = appearances(&e, &d, &course, later, true, seeds);
    let who = f64::from(seen["who"]);
    let others: f64 = seen.iter().filter(|(k, _)| k.as_str() != "who").map(|(_, n)| f64::from(*n)).sum::<f64>() / 11.0;
    assert!(who > others * 1.05, "a missed word should be favoured: who={who}, others avg={others}");
    assert!(who <= f64::from(seeds), "but at most once per session");
    assert!(others > f64::from(seeds) * 0.6, "the rest still get a fair share: {others}");
}

#[test]
fn due_review_picks_the_most_overdue_and_breaks_ties_at_random() {
    let d = disc("1");
    let (course, answers) = twelve_words();
    let mut e = Engine::open(None).unwrap();
    for (a, r, v) in &answers {
        e.record_act(&d, "u/l1", a, r, v, "lesson", 999_000).unwrap();
    }
    e.complete_lesson(&d, "u/l1", 0, 1_000_000).unwrap();
    // all twelve come due at the same moment: which ten are asked must vary with the seed, not be table order
    let far = 1_000_000 + 400 * DAY;
    let mut left_out = std::collections::BTreeSet::new();
    for seed in 0..60 {
        let s = e.review_session(&d, &course, far, 10, seed, None, false).unwrap();
        assert_eq!(s.due_total, 12);
        let asked: std::collections::BTreeSet<String> = s.items.iter().map(|i| i.card_key.clone()).collect();
        for k in ["answer", "goodbye", "hello", "here", "i", "name", "not", "there", "what", "where", "who", "you"] {
            if !asked.contains(k) {
                left_out.insert(k.to_string());
            }
        }
    }
    assert!(left_out.len() >= 6, "ties were broken the same way every time: only {left_out:?} were ever left out");
}
