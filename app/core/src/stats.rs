//! Progress statistics, all computed from the attempt log and the cards.
//!
//! Days are the learner's local days: the host passes `tz_offset_min` (minutes east of
//! UTC, as `-Date.getTimezoneOffset()` gives). Speaking practice is logged with kind
//! `speak` and counted apart from graded answers.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::course::Outline;
use crate::engine::Engine;
use crate::srs::SrsStats;

const DAY_MS: i64 = 86_400_000;

#[derive(Serialize, Debug, Clone, PartialEq, Default)]
pub struct Accuracy {
    pub correct: usize,
    pub accepted: usize,
    pub incorrect: usize,
    pub skipped: usize,
    /// (correct + accepted) / graded answers, or null with nothing graded yet.
    pub rate: Option<f64>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct DayCount {
    /// Local day as days since 1970-01-01.
    pub day: i64,
    pub answers: usize,
}

#[derive(Serialize, Debug, Clone, PartialEq, Default)]
pub struct Activity {
    pub days_practised: usize,
    pub streak: usize,
    pub longest_streak: usize,
    pub today: i64,
    /// The last 14 local days, oldest first, zero-filled.
    pub last_14: Vec<DayCount>,
    pub accuracy: Accuracy,
    pub speaking_attempts: usize,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct CourseStats {
    pub lessons_total: usize,
    pub lessons_done: usize,
    pub challenges_total: usize,
    pub activity: Activity,
    pub srs: SrsStats,
}

fn local_day(at_ms: i64, tz_min: i64) -> i64 {
    (at_ms + tz_min * 60_000).div_euclid(DAY_MS)
}

impl Engine {
    fn activity(&self, disc_id: Option<&str>, now: i64, tz_min: i64) -> Result<Activity, String> {
        let rows = match disc_id {
            Some(d) => self.db.query("select at, verdict, kind from attempt where disc_id=?", &[d.into()])?,
            None => self.db.query("select at, verdict, kind from attempt", &[])?,
        };
        let mut days: BTreeSet<i64> = BTreeSet::new();
        let mut per_day: std::collections::BTreeMap<i64, usize> = Default::default();
        let mut acc = Accuracy::default();
        let mut speaking = 0;
        for r in &rows {
            let (at, verdict, kind) = (r[0].int(), r[1].text(), r[2].text());
            if kind == "speak" {
                speaking += 1;
            } else {
                match verdict.as_str() {
                    "correct" => acc.correct += 1,
                    "accepted" => acc.accepted += 1,
                    "incorrect" => acc.incorrect += 1,
                    _ => acc.skipped += 1,
                }
            }
            let d = local_day(at, tz_min);
            days.insert(d);
            *per_day.entry(d).or_default() += 1;
        }
        let graded = acc.correct + acc.accepted + acc.incorrect;
        acc.rate = if graded > 0 { Some((acc.correct + acc.accepted) as f64 / graded as f64) } else { None };
        let today = local_day(now, tz_min);
        // current streak: consecutive days ending today, or yesterday if today has no practice yet
        let mut streak = 0;
        let mut d = if days.contains(&today) { today } else { today - 1 };
        while days.contains(&d) {
            streak += 1;
            d -= 1;
        }
        let (mut longest, mut run, mut prev) = (0, 0, i64::MIN);
        for &d in &days {
            run = if prev != i64::MIN && d == prev + 1 { run + 1 } else { 1 };
            longest = longest.max(run);
            prev = d;
        }
        let last_14 = (today - 13..=today).map(|d| DayCount { day: d, answers: per_day.get(&d).copied().unwrap_or(0) }).collect();
        Ok(Activity { days_practised: days.len(), streak, longest_streak: longest, today, last_14, accuracy: acc, speaking_attempts: speaking })
    }

    /// Across every course on this device.
    pub fn stats_overview(&self, now: i64, tz_min: i64) -> Result<Activity, String> {
        self.activity(None, now, tz_min)
    }

    pub fn stats_course(&self, disc_id: &str, outline: &Outline, now: i64, tz_min: i64) -> Result<CourseStats, String> {
        let done = self.db.query("select lesson_key from lesson where disc_id=? and completed_at is not null and orphaned=0", &[disc_id.into()])?;
        let keys: std::collections::HashSet<&str> = outline.lessons.iter().map(|l| l.key.as_str()).collect();
        let lessons_done = done.iter().filter(|r| keys.contains(r[0].text().as_str())).count();
        Ok(CourseStats {
            lessons_total: outline.lessons.len(),
            lessons_done,
            challenges_total: outline.lessons.iter().map(|l| l.challenge_count).sum(),
            activity: self.activity(Some(disc_id), now, tz_min)?,
            srs: self.srs_stats(disc_id, now)?,
        })
    }
}
