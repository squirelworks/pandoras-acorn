//! Progress statistics.

use acorn_core::course::outline;
use acorn_core::engine::Engine;
use acorn_core::Disc;
use serde_json::{json, Value};

const DAY: i64 = 86_400_000;

fn course() -> Value {
    let act = |id: &str, r: &str| json!({"id": id, "usage": "challenge", "ref": r, "texts": {"latn": r}, "answer_set": [{"text": r}]});
    json!({"course": {"id": "c", "speech_script": "latn"}, "units": [{"id": "u", "lessons": [
        {"id": "l1", "activities": [{"id": "v", "type": "vocab", "steps": [{"id": "s", "acts": [act("a", "w1"), act("b", "w2")]}]}]},
        {"id": "l2", "activities": [{"id": "v", "type": "vocab", "steps": [{"id": "s", "acts": [act("c", "w3")]}]}]}]}]})
}

fn disc() -> Disc {
    serde_json::from_value(json!({"id": "d1", "family": "f", "variant": "v", "content_version": "1", "bcp47": "xx", "title": "t", "direction": "ltr"})).unwrap()
}

#[test]
fn accuracy_streaks_and_days_use_the_learners_local_day() {
    let mut e = Engine::open(None).unwrap();
    let d = disc();
    let base = 100 * DAY; // 00:00 UTC of day 100
    // Tokyo (+540 min): 20:00 UTC is already the next local day
    let tz = 540;
    let at = |day: i64, hour: i64| base + day * DAY + hour * 3_600_000;
    for (day, hour, verdict) in [(0, 1, "correct"), (1, 2, "incorrect"), (2, 3, "accepted"), (4, 20, "correct")] {
        e.record_act(&d, "u/l1", &format!("v/s/a{day}"), "w1", verdict, "lesson", at(day, hour)).unwrap();
    }
    e.record_speak(&d, "u/l1", "v/s/sp", "w1", true, at(4, 21)).unwrap();
    let now = at(5, 3); // local day 105 + (3h UTC = 12:00 local) -> day 105
    let a = e.stats_overview(now, tz).unwrap();
    // local days: 100, 101, 102, then 20:00 UTC on day 104 = local day 105 (05:00)
    assert_eq!(a.days_practised, 4);
    assert_eq!(a.today, 105);
    assert_eq!((a.streak, a.longest_streak), (1, 3), "today (105) has practice, yesterday (104) does not");
    assert_eq!((a.accuracy.correct, a.accuracy.accepted, a.accuracy.incorrect), (2, 1, 1));
    assert_eq!(a.accuracy.rate, Some(0.75));
    assert_eq!(a.speaking_attempts, 1);
    assert_eq!(a.last_14.len(), 14);
    assert_eq!(a.last_14.last().unwrap().day, 105);
    assert_eq!(a.last_14.last().unwrap().answers, 2);
    // same data in UTC: the late attempts fall on day 104
    let u = e.stats_overview(now, 0).unwrap();
    assert_eq!(u.today, 105);
    assert_eq!(u.streak, 1); // day 104 practised, today (105) not yet: streak runs from yesterday
    // nothing graded yet gives no rate
    assert_eq!(Engine::open(None).unwrap().stats_overview(now, 0).unwrap().accuracy.rate, None);
}

#[test]
fn course_stats_count_lessons_cards_and_challenges() {
    let mut e = Engine::open(None).unwrap();
    let d = disc();
    let c = course();
    e.record_act(&d, "u/l1", "v/s/a", "w1", "correct", "lesson", 1000).unwrap();
    e.complete_lesson(&d, "u/l1", 0, 2000).unwrap();
    let r = e.call("stats.course", &json!({"disc_id": "d1", "course": c, "now": 3000, "tz_offset_min": 0})).unwrap();
    assert_eq!((r["lessons_total"].as_u64(), r["lessons_done"].as_u64(), r["challenges_total"].as_u64()), (Some(2), Some(1), Some(3)));
    assert_eq!(r["srs"]["cards"], 1);
    assert_eq!(r["activity"]["accuracy"]["correct"], 1);
    let _ = outline(&c);
}
