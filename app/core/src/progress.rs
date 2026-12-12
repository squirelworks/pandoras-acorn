//! Local progress, one record per installed course variant (disc id).
//!
//! The skeleton keeps progress as one JSON document (`acorn-progress/1`)
//! that the host persists (IndexedDB/localStorage on the web build, a file on
//! desktop). Doc 28 §3.9 asks for SQLite; the shape below maps onto that
//! schema (course instance, step results, attempts) so a later migration can
//! read it. Rules kept from doc 28: ids are the disc's content ids,
//! timestamps are epoch ms UTC, every result records the content version it
//! was earned on, givens are never counted, variants never share rows.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::bundle::{sha256_hex, Disc, Notice};
use crate::course::Outline;

pub const SCHEMA: &str = "acorn-progress/1";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Progress {
    pub schema: String,
    #[serde(default)]
    pub courses: BTreeMap<String, CourseProgress>,
}

impl Default for Progress {
    fn default() -> Self {
        Progress { schema: SCHEMA.into(), courses: BTreeMap::new() }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct CourseProgress {
    pub content_version: String,
    pub started_at: i64,
    /// notice id -> fingerprint of the text that was acknowledged
    #[serde(default)]
    pub notices_ack: BTreeMap<String, String>,
    #[serde(default)]
    pub last_lesson: Option<String>,
    #[serde(default)]
    pub lessons: BTreeMap<String, LessonProgress>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct LessonProgress {
    pub content_version: String,
    #[serde(default)]
    pub completed_at: Option<i64>,
    #[serde(default)]
    pub acts: BTreeMap<String, ActResult>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct ActResult {
    pub verdict: String,
    pub attempts: u32,
    pub last_at: i64,
}

pub const VERDICTS: &[&str] = &["correct", "accepted", "incorrect", "skipped"];

pub fn parse(json: &str) -> Progress {
    if json.trim().is_empty() {
        return Progress::default();
    }
    match serde_json::from_str::<Progress>(json) {
        Ok(p) if p.schema == SCHEMA => p,
        _ => Progress::default(),
    }
}

/// A notice is re-shown when its text changes, so the fingerprint covers id and text.
pub fn notice_fingerprint(n: &Notice) -> String {
    let text = serde_json::to_string(&n.text).unwrap_or_default();
    sha256_hex(format!("{}\u{0}{}", n.id, text).as_bytes())[..16].to_string()
}

fn course_mut<'a>(p: &'a mut Progress, disc: &Disc, now: i64) -> &'a mut CourseProgress {
    let c = p.courses.entry(disc.id.clone()).or_insert_with(|| CourseProgress {
        content_version: disc.content_version.clone(),
        started_at: now,
        ..Default::default()
    });
    c.content_version = disc.content_version.clone();
    c
}

/// must_display notices not yet acknowledged in their current wording.
pub fn pending_notices(p: &Progress, disc: &Disc) -> Vec<Notice> {
    let acked = p.courses.get(&disc.id).map(|c| &c.notices_ack);
    disc.notices
        .iter()
        .filter(|n| n.must_display)
        .filter(|n| acked.and_then(|a| a.get(&n.id)) != Some(&notice_fingerprint(n)))
        .cloned()
        .collect()
}

pub fn acknowledge_notices(p: &mut Progress, disc: &Disc, now: i64) {
    let c = course_mut(p, disc, now);
    for n in disc.notices.iter().filter(|n| n.must_display) {
        c.notices_ack.insert(n.id.clone(), notice_fingerprint(n));
    }
}

pub fn record_act(
    p: &mut Progress,
    disc: &Disc,
    lesson_key: &str,
    act_key: &str,
    verdict: &str,
    now: i64,
) -> Result<(), String> {
    if !VERDICTS.contains(&verdict) {
        return Err(format!("unknown verdict {verdict:?}"));
    }
    let version = disc.content_version.clone();
    let c = course_mut(p, disc, now);
    c.last_lesson = Some(lesson_key.to_string());
    let l = c.lessons.entry(lesson_key.to_string()).or_default();
    l.content_version = version;
    let a = l.acts.entry(act_key.to_string()).or_default();
    a.verdict = verdict.to_string();
    a.attempts += 1;
    a.last_at = now;
    Ok(())
}

pub fn complete_lesson(p: &mut Progress, disc: &Disc, lesson_key: &str, now: i64) {
    let version = disc.content_version.clone();
    let c = course_mut(p, disc, now);
    c.last_lesson = Some(lesson_key.to_string());
    let l = c.lessons.entry(lesson_key.to_string()).or_default();
    l.content_version = version;
    l.completed_at = Some(now);
}

pub fn forget_course(p: &mut Progress, disc_id: &str) {
    p.courses.remove(disc_id);
}

#[derive(Serialize, Debug, PartialEq)]
pub struct LessonSummary {
    pub key: String,
    pub completed: bool,
    pub correct: usize,
    pub incorrect: usize,
    pub skipped: usize,
    pub challenges: usize,
    /// true when the result was earned on an older content version
    pub older_version: bool,
}

pub fn summary(p: &Progress, disc: &Disc, outline: &Outline) -> Vec<LessonSummary> {
    let c = p.courses.get(&disc.id);
    outline
        .lessons
        .iter()
        .map(|l| {
            let lp = c.and_then(|c| c.lessons.get(&l.key));
            let count = |v: &[&str]| {
                lp.map(|lp| lp.acts.values().filter(|a| v.contains(&a.verdict.as_str())).count()).unwrap_or(0)
            };
            LessonSummary {
                key: l.key.clone(),
                completed: lp.and_then(|x| x.completed_at).is_some(),
                correct: count(&["correct", "accepted"]),
                incorrect: count(&["incorrect"]),
                skipped: count(&["skipped"]),
                challenges: l.challenge_count,
                older_version: lp.map(|x| !x.content_version.is_empty() && x.content_version != disc.content_version).unwrap_or(false),
            }
        })
        .collect()
}
