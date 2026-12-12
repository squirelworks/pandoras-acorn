//! Lesson flow: what is done, what is recommended next, and whether an earlier level is unfinished.
//!
//! Nothing is locked: every lesson of every installed disc can be started at any time (advanced learners, or anyone
//! skipping ahead). The flow only says what is *recommended*:
//! * `next` is the first lesson not yet finished, in course order;
//! * `earlier_level` is set on a disc of level N (N > 1) while the installed disc with the same `lang_key` and
//!   `variant_id` and level N-1 still has unfinished lessons; the host shows it as a gentle hint, not a barrier.
//!
//! Finished lessons stay finished and replayable.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::bundle::Disc;
use crate::course::Outline;
use crate::engine::Engine;

/// One installed disc, as the host knows it: the disc and its lesson keys.
#[derive(Deserialize, Debug, Clone)]
pub struct Installed {
    pub disc: Disc,
    pub lessons: Vec<String>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct EarlierLevel {
    /// The installed disc of the level before.
    pub disc: String,
    pub level: u32,
    pub lessons_done: usize,
    pub lessons_total: usize,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct LessonFlow {
    pub key: String,
    /// `done` or `open`. Every lesson can be started; see `Flow::next` for the recommended one.
    pub status: String,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct UnitFlow {
    pub unit_id: String,
    pub unit_number: usize,
    pub lessons: Vec<String>,
    pub completed: bool,
    /// Finished and has review cards: a unit review session makes sense.
    pub review_ready: bool,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Flow {
    /// Set while the installed disc of the level before is unfinished: a hint, never a lock.
    pub earlier_level: Option<EarlierLevel>,
    pub lessons: Vec<LessonFlow>,
    pub units: Vec<UnitFlow>,
    /// Recommended next: the first lesson that is not finished.
    pub next: Option<String>,
    pub completed: bool,
}

impl Engine {
    fn finished_lessons(&self, disc_id: &str) -> Result<HashSet<String>, String> {
        Ok(self
            .db
            .query("select lesson_key from lesson where disc_id=? and completed_at is not null", &[disc_id.into()])?
            .into_iter()
            .map(|r| r[0].text())
            .collect())
    }

    pub fn flow(&self, disc: &Disc, outline: &Outline, installed: &[Installed]) -> Result<Flow, String> {
        let done = self.finished_lessons(&disc.id)?;

        let mut earlier_level = None;
        if disc.level > 1 {
            if let Some(prev) = installed.iter().find(|i| {
                i.disc.id != disc.id
                    && i.disc.level + 1 == disc.level
                    && i.disc.lang_key == disc.lang_key
                    && i.disc.variant_id == disc.variant_id
            }) {
                let finished = self.finished_lessons(&prev.disc.id)?;
                let n = prev.lessons.iter().filter(|k| finished.contains(*k)).count();
                if n < prev.lessons.len() {
                    earlier_level = Some(EarlierLevel { disc: prev.disc.id.clone(), level: prev.disc.level, lessons_done: n, lessons_total: prev.lessons.len() });
                }
            }
        }

        let mut lessons = vec![];
        let mut units: Vec<UnitFlow> = vec![];
        let cards = !self.db.query("select 1 from card where disc_id=? and orphaned=0 limit 1", &[disc.id.as_str().into()])?.is_empty();
        let mut cur_unit = String::new();
        for l in &outline.lessons {
            if l.unit_id != cur_unit {
                cur_unit = l.unit_id.clone();
                units.push(UnitFlow { unit_id: l.unit_id.clone(), unit_number: l.unit_number, lessons: vec![], completed: false, review_ready: false });
            }
            let status = if done.contains(&l.key) { "done" } else { "open" };
            lessons.push(LessonFlow { key: l.key.clone(), status: status.into() });
            units.last_mut().unwrap().lessons.push(l.key.clone());
        }
        for u in &mut units {
            u.completed = !u.lessons.is_empty() && u.lessons.iter().all(|k| done.contains(k));
            u.review_ready = u.completed && cards;
        }
        let next = lessons.iter().find(|l| l.status == "open").map(|l| l.key.clone());
        let completed = !lessons.is_empty() && lessons.iter().all(|l| l.status == "done");
        Ok(Flow { earlier_level, lessons, units, next, completed })
    }
}

/// Installed discs of one language and variant (`lang_key` + `variant_id`), levels in order.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct LevelGroup {
    pub lang_key: String,
    pub variant_id: String,
    /// Tag of the lowest installed level (for the heading).
    pub bcp47: String,
    /// Disc ids, by `level`, then id (two products of one level stay side by side).
    pub discs: Vec<String>,
    pub levels: Vec<u32>,
    /// Levels below the highest installed one that are not installed. Informational only:
    /// a level never requires the one before it to be installed (doc 43).
    pub missing_levels: Vec<u32>,
}

/// Group the library by language and variant, levels in order. A disc that names no language
/// key forms a group of its own. Groups keep the order of their first-installed disc.
pub fn level_groups(discs: &[Disc]) -> Vec<LevelGroup> {
    let mut groups: Vec<(String, String, Vec<&Disc>)> = vec![];
    for d in discs {
        let key = if d.lang_key.is_empty() { (format!("\u{0}{}", d.id), String::new()) } else { (d.lang_key.clone(), d.variant_id.clone()) };
        match groups.iter_mut().find(|g| g.0 == key.0 && g.1 == key.1) {
            Some(g) => g.2.push(d),
            None => groups.push((key.0, key.1, vec![d])),
        }
    }
    groups
        .into_iter()
        .map(|(_, _, mut ds)| {
            ds.sort_by(|a, b| a.level.cmp(&b.level).then_with(|| a.id.cmp(&b.id)));
            let levels: Vec<u32> = ds.iter().map(|d| d.level).collect();
            let top = levels.iter().copied().max().unwrap_or(0);
            let missing_levels = (1..top).filter(|l| !levels.contains(l)).collect();
            LevelGroup {
                lang_key: ds[0].lang_key.clone(),
                variant_id: ds[0].variant_id.clone(),
                bcp47: ds[0].bcp47.clone(),
                discs: ds.iter().map(|d| d.id.clone()).collect(),
                levels,
                missing_levels,
            }
        })
        .collect()
}
