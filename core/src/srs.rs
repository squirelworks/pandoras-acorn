//! Spaced review on top of the engine: one FSRS-6 card per content `ref`
//! (a word or phrase concept), created the first time a lesson containing it
//! is finished, then reviewed in sessions built from what is due.
//!
//! Ratings come from the checked answer: correct -> Good, accepted (right
//! after folding marks or case) -> Hard, incorrect -> Again; skipped does not
//! rate. Cards are per disc id, so variants never share a schedule.

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;
use serde_json::Value;

use crate::bundle::Disc;
use crate::course::{lesson, outline, ActView};
use crate::engine::Engine;
use crate::exercise::{exercise_with, Exercise, ExerciseOptions, Rng};
use crate::fsrs::{self, Memory, Params};

pub const AGAIN: u8 = 1;
pub const HARD: u8 = 2;
pub const GOOD: u8 = 3;
const DAY_MS: f64 = 86_400_000.0;

pub fn rating_of(verdict: &str) -> Option<u8> {
    match verdict {
        "correct" => Some(GOOD),
        "accepted" => Some(HARD),
        "incorrect" => Some(AGAIN),
        _ => None,
    }
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct CardInfo {
    pub card_key: String,
    pub rating: u8,
    pub due: i64,
    pub interval_days: f64,
    pub reps: u32,
    pub lapses: u32,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct DueCard {
    pub card_key: String,
    pub due: i64,
    pub overdue_days: f64,
    pub recall: f64,
    pub reps: u32,
    pub lapses: u32,
}

#[derive(Serialize, Debug, Clone)]
pub struct ReviewItem {
    pub card_key: String,
    pub lesson_key: String,
    pub act: ActView,
    pub exercise: Exercise,
}

#[derive(Serialize, Debug, Clone)]
pub struct ReviewSession {
    pub items: Vec<ReviewItem>,
    /// Cards due now (the session holds at most `size` of them).
    pub due_total: usize,
}

#[derive(Serialize, Debug, Clone, PartialEq, Default)]
pub struct SrsStats {
    pub cards: usize,
    pub due_now: usize,
    pub due_tomorrow: usize,
    /// Cards whose stability is at least 21 days.
    pub mature: usize,
    pub average_recall: f64,
    pub reviews_total: usize,
}

impl Engine {
    fn srs_params(&self) -> Params {
        let r = self.settings().ok().and_then(|m| m.get("desired_retention").and_then(|v| v.parse::<f64>().ok()));
        r.and_then(|r| Params::with_retention(r).ok()).unwrap_or_default()
    }

    fn load_card(&self, disc_id: &str, key: &str) -> Result<Option<Memory>, String> {
        let rows = self.db.query(
            "select stability, difficulty, last_review, due, reps, lapses from card where disc_id=? and card_key=?",
            &[disc_id.into(), key.into()],
        )?;
        Ok(rows.first().map(|r| Memory {
            stability: r[0].real(),
            difficulty: r[1].real(),
            last_review_ms: r[2].int(),
            due_ms: r[3].int(),
            reps: r[4].int() as u32,
            lapses: r[5].int() as u32,
        }))
    }

    /// Rate one card (creating it on the first rating). Call inside a transaction or alone via `rate_card`.
    pub(crate) fn rate_inner(&self, disc: &Disc, key: &str, rating: u8, now: i64) -> Result<CardInfo, String> {
        let p = self.srs_params();
        let old = self.load_card(&disc.id, key)?;
        let m = fsrs::review(&p, old.as_ref(), rating, now)?;
        self.db.execute(
            "insert into card(disc_id,card_key,stability,difficulty,due,last_review,reps,lapses,content_version,orphaned,updated_at)
             values(?,?,?,?,?,?,?,?,?,0,?)
             on conflict(disc_id,card_key) do update set stability=excluded.stability, difficulty=excluded.difficulty,
               due=excluded.due, last_review=excluded.last_review, reps=excluded.reps, lapses=excluded.lapses,
               content_version=excluded.content_version, orphaned=0, updated_at=excluded.updated_at",
            &[
                disc.id.as_str().into(),
                key.into(),
                m.stability.into(),
                m.difficulty.into(),
                m.due_ms.into(),
                m.last_review_ms.into(),
                m.reps.into(),
                m.lapses.into(),
                disc.content_version.as_str().into(),
                now.into(),
            ],
        )?;
        let elapsed = old.as_ref().map(|o| (now - o.last_review_ms).max(0) as f64 / DAY_MS).unwrap_or(0.0);
        let scheduled = (m.due_ms - now) as f64 / DAY_MS;
        self.db.execute(
            "insert or ignore into review_log(disc_id,card_key,rating,at,elapsed_days,scheduled_days,stability,difficulty)
             values(?,?,?,?,?,?,?,?)",
            &[disc.id.as_str().into(), key.into(), (rating as i64).into(), now.into(), elapsed.into(), scheduled.into(), m.stability.into(), m.difficulty.into()],
        )?;
        Ok(CardInfo { card_key: key.into(), rating, due: m.due_ms, interval_days: scheduled, reps: m.reps, lapses: m.lapses })
    }

    pub fn rate_card(&mut self, disc: &Disc, key: &str, rating: u8, now: i64) -> Result<CardInfo, String> {
        if !(1..=4).contains(&rating) {
            return Err(format!("rating must be 1-4, got {rating}"));
        }
        let info = self.db.transaction(|_| self.rate_inner(disc, key, rating, now))?;
        self.touch();
        Ok(info)
    }

    /// Rate the cards of a finished lesson: one review per `ref`, worst answer wins.
    /// Only answers given at or after `since` (when this play began) count.
    pub(crate) fn rate_lesson_cards(&self, disc: &Disc, lesson_key: &str, since: i64, now: i64) -> Result<usize, String> {
        let rows = self.db.query(
            "select ref, verdict from attempt where disc_id=? and lesson_key=? and kind='lesson' and at>=? and ref<>''",
            &[disc.id.as_str().into(), lesson_key.into(), since.into()],
        )?;
        let mut worst: BTreeMap<String, u8> = BTreeMap::new();
        for r in rows {
            if let Some(g) = rating_of(&r[1].text()) {
                let e = worst.entry(r[0].text()).or_insert(g);
                *e = (*e).min(g);
            }
        }
        for (key, rating) in &worst {
            self.rate_inner(disc, key, *rating, now)?;
        }
        Ok(worst.len())
    }

    /// A review answer: log the attempt and rate the card. A skip leaves the card due.
    pub fn review_answer(
        &mut self,
        disc: &Disc,
        card_key: &str,
        lesson_key: &str,
        act_key: &str,
        verdict: &str,
        now: i64,
    ) -> Result<Option<CardInfo>, String> {
        self.review_answer_rated(disc, card_key, lesson_key, act_key, verdict, None, now)
    }

    /// Like `review_answer`; a self-rated exercise passes its own rating (1 Again .. 4 Easy).
    #[allow(clippy::too_many_arguments)]
    pub fn review_answer_rated(
        &mut self,
        disc: &Disc,
        card_key: &str,
        lesson_key: &str,
        act_key: &str,
        verdict: &str,
        rating: Option<u8>,
        now: i64,
    ) -> Result<Option<CardInfo>, String> {
        if rating.is_some_and(|r| !(1..=4).contains(&r)) {
            return Err("rating must be 1-4".into());
        }
        if !crate::progress::VERDICTS.contains(&verdict) {
            return Err(format!("unknown verdict {verdict:?}"));
        }
        let info = self.db.transaction(|d| {
            d.execute(
                "insert or ignore into attempt(disc_id,lesson_key,act_key,ref,verdict,at,kind) values(?,?,?,?,?,?,'review')",
                &[disc.id.as_str().into(), lesson_key.into(), act_key.into(), card_key.into(), verdict.into(), now.into()],
            )?;
            match rating.or_else(|| rating_of(verdict)) {
                Some(g) if self.load_card(&disc.id, card_key)?.is_some() => self.rate_inner(disc, card_key, g, now).map(Some),
                _ => Ok(None),
            }
        })?;
        self.touch();
        Ok(info)
    }

    /// Cards due at `now`, most overdue first.
    pub fn due_cards(&self, disc_id: &str, now: i64, limit: usize) -> Result<Vec<DueCard>, String> {
        let p = self.srs_params();
        let rows = self.db.query(
            "select card_key, due, stability, difficulty, last_review, reps, lapses from card
             where disc_id=? and orphaned=0 and due<=? order by due asc limit ?",
            &[disc_id.into(), now.into(), (limit as i64).into()],
        )?;
        Ok(rows
            .iter()
            .map(|r| {
                let m = Memory { stability: r[2].real(), difficulty: r[3].real(), last_review_ms: r[4].int(), due_ms: r[1].int(), reps: r[5].int() as u32, lapses: r[6].int() as u32 };
                DueCard { card_key: r[0].text(), due: r[1].int(), overdue_days: (now - r[1].int()) as f64 / DAY_MS, recall: fsrs::recall_at(&p, &m, now), reps: m.reps, lapses: m.lapses }
            })
            .collect())
    }

    pub fn srs_stats(&self, disc_id: &str, now: i64) -> Result<SrsStats, String> {
        let p = self.srs_params();
        let rows = self.db.query(
            "select stability, difficulty, last_review, due, reps, lapses from card where disc_id=? and orphaned=0",
            &[disc_id.into()],
        )?;
        let mut st = SrsStats { cards: rows.len(), ..Default::default() };
        let mut recall = 0.0;
        for r in &rows {
            let m = Memory { stability: r[0].real(), difficulty: r[1].real(), last_review_ms: r[2].int(), due_ms: r[3].int(), reps: r[4].int() as u32, lapses: r[5].int() as u32 };
            recall += fsrs::recall_at(&p, &m, now);
            if m.due_ms <= now {
                st.due_now += 1;
            } else if m.due_ms <= now + DAY_MS as i64 {
                st.due_tomorrow += 1;
            }
            if m.stability >= 21.0 {
                st.mature += 1;
            }
        }
        if !rows.is_empty() {
            st.average_recall = recall / rows.len() as f64;
        }
        st.reviews_total = self.db.query("select count(*) from review_log where disc_id=?", &[disc_id.into()])?[0][0].int() as usize;
        Ok(st)
    }

    /// The memory state of every live card of a disc, by card key.
    fn card_memories(&self, disc_id: &str) -> Result<std::collections::HashMap<String, Memory>, String> {
        let rows = self.db.query("select card_key, stability, difficulty, last_review, due, reps, lapses from card where disc_id=? and orphaned=0", &[disc_id.into()])?;
        Ok(rows
            .iter()
            .map(|r| (r[0].text(), Memory { stability: r[1].real(), difficulty: r[2].real(), last_review_ms: r[3].int(), due_ms: r[4].int(), reps: r[5].int() as u32, lapses: r[6].int() as u32 }))
            .collect())
    }

    /// Cards (keys) that exist for a disc, optionally only those of the given lessons.
    fn learned_refs(&self, disc_id: &str) -> Result<HashSet<String>, String> {
        Ok(self.db.query("select card_key from card where disc_id=? and orphaned=0", &[disc_id.into()])?.iter().map(|r| r[0].text()).collect())
    }

    /// A review session over what is due now: for each due card, one of the
    /// challenge acts that teach it, in a form chosen from the disc's media.
    /// `lessons` (lesson keys) limits the session to cards taught there (a unit or lesson review).
    pub fn review_session(
        &self,
        disc: &Disc,
        course: &Value,
        now: i64,
        size: usize,
        seed: u32,
        lessons: Option<&[String]>,
        include_not_due: bool,
    ) -> Result<ReviewSession, String> {
        self.review_session_with(disc, course, now, size, seed, lessons, include_not_due, &ExerciseOptions { review: false, ..Default::default() })
    }

    /// Like `review_session`, with the exercise forms to allow (`review` is forced on).
    #[allow(clippy::too_many_arguments)]
    pub fn review_session_with(
        &self,
        disc: &Disc,
        course: &Value,
        now: i64,
        size: usize,
        seed: u32,
        lessons: Option<&[String]>,
        include_not_due: bool,
        opts: &ExerciseOptions,
    ) -> Result<ReviewSession, String> {
        let opts = &ExerciseOptions { review: true, speaking: false, ..*opts };
        let learned = self.learned_refs(&disc.id)?;
        let o = outline(course);
        // every challenge act of the course by ref, with its lesson
        let mut by_ref: BTreeMap<String, Vec<(String, ActView)>> = BTreeMap::new();
        let mut pool: Vec<ActView> = vec![];
        for l in &o.lessons {
            let Some(v) = lesson(course, &l.key) else { continue };
            for a in v.acts {
                if a.usage == "challenge" && !a.answers.is_empty() && learned.contains(&a.reference) {
                    let in_scope = lessons.map(|ls| ls.contains(&l.key)).unwrap_or(true);
                    if in_scope {
                        by_ref.entry(a.reference.clone()).or_default().push((l.key.clone(), a.clone()));
                    }
                }
                if !a.text.is_empty() && learned.contains(&a.reference) {
                    pool.push(a);
                }
            }
        }
        let mut rng = Rng::new(seed, "review-session");
        let mut cards = if include_not_due {
            // "Practise anyway": every learned card in scope, with its real memory so weak words weigh more
            let mem = self.card_memories(&disc.id)?;
            let p = self.srs_params();
            by_ref
                .keys()
                .map(|k| {
                    let (recall, reps, lapses) = mem.get(k).map(|m| (fsrs::recall_at(&p, m, now), m.reps, m.lapses)).unwrap_or((1.0, 0, 0));
                    DueCard { card_key: k.clone(), due: now, overdue_days: 0.0, recall, reps, lapses }
                })
                .collect()
        } else {
            self.due_cards(&disc.id, now, 10_000)?
        };
        cards.retain(|c| by_ref.contains_key(&c.card_key));
        let due_total = cards.len();
        let cards = if include_not_due { pick_practice(cards, size, &mut rng) } else { pick_due(cards, size, &mut rng) };
        let mut items = vec![];
        for c in cards {
            let options = &by_ref[&c.card_key];
            // vary the form between sessions: the seed picks among the acts that teach this card
            let mut h: u64 = u64::from(seed);
            for b in c.card_key.bytes() {
                h = h.wrapping_mul(1_099_511_628_211).wrapping_add(u64::from(b));
            }
            let (lesson_key, act) = options[(h % options.len() as u64) as usize].clone();
            let exercise = exercise_with(&act, &pool, seed, opts);
            items.push(ReviewItem { card_key: c.card_key, lesson_key, act, exercise });
        }
        Ok(ReviewSession { items, due_total })
    }
}


/// How strongly a card is favoured when practising without a due date: forgotten or often-missed words weigh
/// more (up to about 4x a well-known one), but every card keeps a real chance.
pub(crate) fn practice_weight(recall: f64, lapses: u32) -> f64 {
    1.0 + 2.0 * (1.0 - recall.clamp(0.0, 1.0)) + 0.5 * f64::from(lapses.min(4))
}

/// `size` cards for "Practise anyway": a weighted random draw without replacement (Efraimidis-Spirakis), so a
/// session is not the first N words in alphabetical order and not always the same words; weaker words come up
/// more often. The session is shown in the order drawn (random, not sorted).
pub(crate) fn pick_practice(cards: Vec<DueCard>, size: usize, rng: &mut Rng) -> Vec<DueCard> {
    let mut keyed: Vec<(f64, DueCard)> = cards
        .into_iter()
        .map(|c| {
            let w = practice_weight(c.recall, c.lapses);
            (rng.unit().powf(1.0 / w), c)
        })
        .collect();
    keyed.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.1.card_key.cmp(&b.1.card_key)));
    keyed.into_iter().take(size).map(|(_, c)| c).collect()
}

/// `size` cards from those that are due: the most overdue first (that is what spaced review is for, and a missed word
/// is due again soon, so it comes back sooner). Cards that are equally overdue are put in random order instead of
/// table order, and the chosen cards are shown in random order.
pub(crate) fn pick_due(mut cards: Vec<DueCard>, size: usize, rng: &mut Rng) -> Vec<DueCard> {
    rng.shuffle(&mut cards);
    cards.sort_by_key(|c| c.due); // stable: ties keep their random order
    cards.truncate(size);
    rng.shuffle(&mut cards);
    cards
}

