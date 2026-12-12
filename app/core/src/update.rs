//! Course updates and leftovers. Progress belongs to the disc id, so installing a
//! newer version of a disc keeps it; `reconcile` then sets aside the lessons and
//! cards the new version no longer has (marked `orphaned`, never deleted, so they
//! come back if a later version restores them) and reports what happened.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::Value;

use crate::bundle::Disc;
use crate::course::Outline;
use crate::engine::Engine;

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct UpdateReport {
    /// The learner had progress for this disc id before.
    pub had_progress: bool,
    pub previous_version: String,
    pub new_version: String,
    pub lessons_kept: usize,
    pub lessons_orphaned: usize,
    pub lessons_restored: usize,
    pub cards_kept: usize,
    pub cards_orphaned: usize,
    pub cards_restored: usize,
    /// Stored act keys rewritten to the ids the new version uses (`id_aliases.scoped_ids`).
    pub act_keys_migrated: usize,
}

/// Progress stored for one disc id (installed or not).
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct CourseProgress {
    pub disc_id: String,
    pub content_version: String,
    pub lessons_done: usize,
    pub cards: usize,
    pub last_at: i64,
}

impl Engine {
    pub fn reconcile(&mut self, disc: &Disc, outline: &Outline, now: i64) -> Result<UpdateReport, String> {
        let id = disc.id.as_str();
        let prev = self.db.query("select content_version from course where disc_id=?", &[id.into()])?;
        let mut rep = UpdateReport { new_version: disc.content_version.clone(), ..Default::default() };
        let Some(prev) = prev.first() else { return Ok(rep) };
        rep.had_progress = true;
        rep.previous_version = prev[0].text();
        rep.act_keys_migrated = self.migrate_scoped_ids(disc, outline)?;
        let keys: HashSet<&str> = outline.lessons.iter().map(|l| l.key.as_str()).collect();
        let refs: HashSet<&str> = outline.refs.iter().map(String::as_str).collect();
        let lessons = self.db.query("select lesson_key, orphaned from lesson where disc_id=?", &[id.into()])?;
        let cards = self.db.query("select card_key, orphaned from card where disc_id=?", &[id.into()])?;
        self.db.transaction(|d| {
            for (table, col, rows, present, kept, orphaned, restored) in [
                ("lesson", "lesson_key", &lessons, &keys, &mut rep.lessons_kept, &mut rep.lessons_orphaned, &mut rep.lessons_restored),
                ("card", "card_key", &cards, &refs, &mut rep.cards_kept, &mut rep.cards_orphaned, &mut rep.cards_restored),
            ] {
                for r in rows.iter() {
                    let (key, was) = (r[0].text(), r[1].int() != 0);
                    let now_orphan = !present.contains(key.as_str());
                    if now_orphan {
                        *orphaned += 1;
                    } else if was {
                        *restored += 1;
                    } else {
                        *kept += 1;
                    }
                    if now_orphan != was {
                        d.execute(
                            &format!("update {table} set orphaned=?, updated_at=? where disc_id=? and {col}=?"),
                            &[(now_orphan as i64).into(), now.into(), id.into(), key.as_str().into()],
                        )?;
                    }
                }
            }
            d.execute("update course set content_version=?, updated_at=? where disc_id=?", &[disc.content_version.as_str().into(), now.into(), id.into()])?;
            Ok(())
        })?;
        self.touch();
        Ok(rep)
    }

    /// Before content 1.1.0 an activity, step or act id was unique only inside its parent, and the stored act key
    /// was `activity/step/act`. The manifest's `id_aliases.scoped_ids` says each id is now the parent's id, the
    /// separator and the old id. Stored keys that the new outline lacks are rewritten to that form when the result
    /// exists in the new outline; everything else is left alone (and set aside by `reconcile`'s lesson pass).
    fn migrate_scoped_ids(&mut self, disc: &Disc, outline: &Outline) -> Result<usize, String> {
        let Some(sep) = disc.id_aliases.get("scoped_ids").and_then(|v| v.get("separator")).and_then(Value::as_str) else {
            return Ok(0);
        };
        if sep.is_empty() {
            return Ok(0);
        }
        let valid: HashMap<&str, HashSet<&str>> =
            outline.lessons.iter().map(|l| (l.key.as_str(), l.challenge_keys.iter().map(String::as_str).collect())).collect();
        let id = disc.id.as_str();
        let mut moves: Vec<(&'static str, String, String, String)> = vec![];
        for table in ["act_result", "attempt"] {
            let rows = self.db.query(&format!("select distinct lesson_key, act_key from {table} where disc_id=?"), &[id.into()])?;
            for r in rows {
                let (lk, ak) = (r[0].text(), r[1].text());
                let Some(keys) = valid.get(lk.as_str()) else { continue };
                if keys.contains(ak.as_str()) {
                    continue;
                }
                let parts: Vec<&str> = ak.split('/').collect();
                let Some(lesson_id) = lk.split_once('/').map(|x| x.1) else { continue };
                if let [a, st, x] = parts[..] {
                    let a2 = format!("{lesson_id}{sep}{a}");
                    let s2 = format!("{a2}{sep}{st}");
                    let x2 = format!("{s2}{sep}{x}");
                    let new = format!("{a2}/{s2}/{x2}");
                    if keys.contains(new.as_str()) {
                        moves.push((table, lk, ak, new));
                    }
                }
            }
        }
        let n = moves.len();
        self.db.transaction(|d| {
            for (table, lk, old, new) in &moves {
                d.execute(
                    &format!("update or ignore {table} set act_key=? where disc_id=? and lesson_key=? and act_key=?"),
                    &[new.as_str().into(), id.into(), lk.as_str().into(), old.as_str().into()],
                )?;
            }
            Ok(())
        })?;
        Ok(n)
    }

    /// Every disc id the database holds progress for, newest activity first.
    pub fn progress_courses(&self) -> Result<Vec<CourseProgress>, String> {
        Ok(self
            .db
            .query(
                "select c.disc_id, c.content_version, c.updated_at,
                   (select count(*) from lesson l where l.disc_id=c.disc_id and l.completed_at is not null and l.orphaned=0),
                   (select count(*) from card k where k.disc_id=c.disc_id and k.orphaned=0)
                 from course c order by c.updated_at desc",
                &[],
            )?
            .into_iter()
            .map(|r| CourseProgress { disc_id: r[0].text(), content_version: r[1].text(), last_at: r[2].int(), lessons_done: r[3].int() as usize, cards: r[4].int() as usize })
            .collect())
    }
}
