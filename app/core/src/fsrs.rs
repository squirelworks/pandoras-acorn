//! FSRS (Free Spaced Repetition Scheduler), our own implementation of the
//! published algorithm (version 6, 21 parameters: difficulty, stability and
//! retrievability). Checked against reference vectors generated with the
//! MIT-licensed py-fsrs 6.3.4 (`tests/fixtures/fsrs-vectors.json`, numbers only).
//!
//! Differences from the reference scheduler, on purpose: no minute-level
//! learning steps (a card's first review already schedules it at least one day
//! out, and the player re-asks a missed card within the session), and no
//! interval fuzz (results are reproducible). Day arithmetic is whole days since
//! the last review, as in the reference.

use serde::{Deserialize, Serialize};

pub const DAY_MS: i64 = 86_400_000;

pub const DEFAULT_PARAMETERS: [f64; 21] = [
    0.212, 1.2931, 2.3065, 8.2956, 6.4133, 0.8334, 3.0194, 0.001, 1.8722, 0.1666, 0.796, 1.4835, 0.0614, 0.2629,
    1.6483, 0.6014, 1.8729, 0.5425, 0.0912, 0.0658, 0.1542,
];

const STABILITY_MIN: f64 = 0.001;
const LOWER: [f64; 21] = [
    STABILITY_MIN, STABILITY_MIN, STABILITY_MIN, STABILITY_MIN, 1.0, 0.001, 0.001, 0.001, 0.0, 0.0, 0.001, 0.001,
    0.001, 0.001, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.1,
];
const UPPER: [f64; 21] = [
    100.0, 100.0, 100.0, 100.0, 10.0, 4.0, 4.0, 0.75, 4.5, 0.8, 3.5, 5.0, 0.25, 0.9, 4.0, 1.0, 6.0, 2.0, 2.0, 0.8, 0.8,
];

pub const AGAIN: u8 = 1;
pub const HARD: u8 = 2;
pub const GOOD: u8 = 3;
pub const EASY: u8 = 4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Params {
    pub weights: Vec<f64>,
    pub desired_retention: f64,
    pub max_interval_days: i64,
}

impl Default for Params {
    fn default() -> Self {
        Params { weights: DEFAULT_PARAMETERS.to_vec(), desired_retention: 0.9, max_interval_days: 36_500 }
    }
}

impl Params {
    pub fn with_retention(desired_retention: f64) -> Result<Params, String> {
        let p = Params { desired_retention, ..Params::default() };
        p.validate()?;
        Ok(p)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.weights.len() != 21 {
            return Err(format!("expected 21 weights, got {}", self.weights.len()));
        }
        for (i, w) in self.weights.iter().enumerate() {
            if !(LOWER[i]..=UPPER[i]).contains(w) {
                return Err(format!("weight {i} = {w} is outside {}..{}", LOWER[i], UPPER[i]));
            }
        }
        if !(0.7..=0.99).contains(&self.desired_retention) {
            return Err(format!("desired retention {} is outside 0.7..0.99", self.desired_retention));
        }
        Ok(())
    }

    fn decay(&self) -> f64 {
        -self.weights[20]
    }

    fn factor(&self) -> f64 {
        0.9_f64.powf(1.0 / self.decay()) - 1.0
    }
}

/// Memory state of one card. `None` fields mean the card has never been reviewed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Memory {
    pub stability: f64,
    pub difficulty: f64,
    pub last_review_ms: i64,
    pub due_ms: i64,
    pub reps: u32,
    pub lapses: u32,
}

fn clamp_d(d: f64) -> f64 {
    d.clamp(1.0, 10.0)
}

fn clamp_s(s: f64) -> f64 {
    s.max(STABILITY_MIN)
}

fn initial_difficulty(p: &Params, rating: u8, clamp: bool) -> f64 {
    let d = p.weights[4] - (p.weights[5] * (f64::from(rating) - 1.0)).exp() + 1.0;
    if clamp { clamp_d(d) } else { d }
}

/// Probability of recall after `elapsed_days` for a card of stability `s`.
pub fn retrievability(p: &Params, stability: f64, elapsed_days: f64) -> f64 {
    (1.0 + p.factor() * elapsed_days / stability).powf(p.decay())
}

fn next_interval_days(p: &Params, stability: f64) -> i64 {
    let days = (stability / p.factor()) * (p.desired_retention.powf(1.0 / p.decay()) - 1.0);
    (days.round() as i64).clamp(1, p.max_interval_days)
}

fn short_term_stability(p: &Params, s: f64, rating: u8) -> f64 {
    let w = &p.weights;
    let mut inc = (w[17] * (f64::from(rating) - 3.0 + w[18])).exp() * s.powf(-w[19]);
    if rating >= HARD {
        inc = inc.max(1.0);
    }
    clamp_s(s * inc)
}

fn next_difficulty(p: &Params, d: f64, rating: u8) -> f64 {
    let w = &p.weights;
    let delta = -(w[6] * (f64::from(rating) - 3.0));
    let damped = d + (10.0 - d) * delta / 9.0;
    clamp_d(w[7] * initial_difficulty(p, EASY, false) + (1.0 - w[7]) * damped)
}

fn next_stability(p: &Params, d: f64, s: f64, r: f64, rating: u8) -> f64 {
    let w = &p.weights;
    let next = if rating == AGAIN {
        let long_term = w[11] * d.powf(-w[12]) * ((s + 1.0).powf(w[13]) - 1.0) * ((1.0 - r) * w[14]).exp();
        let short_term = s / (w[17] * w[18]).exp();
        long_term.min(short_term)
    } else {
        let hard = if rating == HARD { w[15] } else { 1.0 };
        let easy = if rating == EASY { w[16] } else { 1.0 };
        s * (1.0 + w[8].exp() * (11.0 - d) * s.powf(-w[9]) * (((1.0 - r) * w[10]).exp() - 1.0) * hard * easy)
    };
    clamp_s(next)
}

/// Review a card (or introduce it when `card` is `None`) with `rating` 1..=4 at `now_ms`.
pub fn review(p: &Params, card: Option<&Memory>, rating: u8, now_ms: i64) -> Result<Memory, String> {
    if !(AGAIN..=EASY).contains(&rating) {
        return Err(format!("rating must be 1..=4, got {rating}"));
    }
    let (stability, difficulty, reps, lapses) = match card {
        None => (clamp_s(p.weights[usize::from(rating) - 1]), initial_difficulty(p, rating, true), 1, 0),
        Some(c) => {
            let elapsed = ((now_ms - c.last_review_ms) / DAY_MS).max(0);
            let s = if elapsed < 1 {
                short_term_stability(p, c.stability, rating)
            } else {
                let r = retrievability(p, c.stability, elapsed as f64);
                next_stability(p, c.difficulty, c.stability, r, rating)
            };
            let d = next_difficulty(p, c.difficulty, rating);
            (s, d, c.reps + 1, c.lapses + u32::from(rating == AGAIN))
        }
    };
    Ok(Memory {
        stability,
        difficulty,
        last_review_ms: now_ms,
        due_ms: now_ms + next_interval_days(p, stability) * DAY_MS,
        reps,
        lapses,
    })
}

/// Predicted recall of a reviewed card at `now_ms`.
pub fn recall_at(p: &Params, card: &Memory, now_ms: i64) -> f64 {
    let elapsed = ((now_ms - card.last_review_ms) / DAY_MS).max(0);
    retrievability(p, card.stability, elapsed as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const VECTORS: &str = include_str!("../tests/fixtures/fsrs-vectors.json");

    #[test]
    fn matches_the_reference_implementation() {
        let v: Value = serde_json::from_str(VECTORS).unwrap();
        let weights: Vec<f64> = v["parameters"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        assert_eq!(weights, DEFAULT_PARAMETERS.to_vec());
        let p = Params::default();
        p.validate().unwrap();
        let mut n = 0;
        for (name, rows) in v["sequences"].as_object().unwrap() {
            let mut card: Option<Memory> = None;
            for (i, row) in rows.as_array().unwrap().iter().enumerate() {
                let rating = row["rating"].as_u64().unwrap() as u8;
                let at = row["at_ms"].as_i64().unwrap();
                let next = review(&p, card.as_ref(), rating, at).unwrap();
                let ctx = format!("{name} review {i}");
                assert!((next.stability - row["stability"].as_f64().unwrap()).abs() < 1e-9, "{ctx}: stability {}", next.stability);
                assert!((next.difficulty - row["difficulty"].as_f64().unwrap()).abs() < 1e-9, "{ctx}: difficulty {}", next.difficulty);
                assert_eq!(next.due_ms, row["due_ms"].as_i64().unwrap(), "{ctx}: due");
                let r = recall_at(&p, &next, next.due_ms);
                assert!((r - row["retrievability_after"].as_f64().unwrap()).abs() < 1e-9, "{ctx}: recall at due");
                card = Some(next);
                n += 1;
            }
        }
        assert_eq!(n, 28);
    }

    #[test]
    fn intervals_grow_with_successful_reviews_and_follow_the_target() {
        let p = Params::default();
        let mut card = review(&p, None, GOOD, 0).unwrap();
        let mut last = card.due_ms - card.last_review_ms;
        for _ in 0..8 {
            card = review(&p, Some(&card), GOOD, card.due_ms).unwrap();
            let gap = card.due_ms - card.last_review_ms;
            assert!(gap > last, "intervals must grow: {gap} after {last}");
            last = gap;
        }
        // reviewed on its due day, recall is close to the 0.9 target
        let r = recall_at(&p, &card, card.due_ms);
        assert!((r - 0.9).abs() < 0.03, "recall at due {r}");
    }

    #[test]
    fn higher_retention_means_shorter_intervals_and_a_lapse_cuts_stability() {
        let lo = Params::with_retention(0.8).unwrap();
        let hi = Params::with_retention(0.95).unwrap();
        let a = review(&lo, None, GOOD, 0).unwrap();
        let b = review(&hi, None, GOOD, 0).unwrap();
        assert!(a.due_ms > b.due_ms);
        let ok = review(&lo, Some(&a), GOOD, a.due_ms).unwrap();
        let lapsed = review(&lo, Some(&a), AGAIN, a.due_ms).unwrap();
        assert!(lapsed.stability < ok.stability && lapsed.lapses == 1 && lapsed.difficulty > ok.difficulty);
    }

    #[test]
    fn bad_input_is_refused() {
        assert!(review(&Params::default(), None, 0, 0).is_err());
        assert!(review(&Params::default(), None, 5, 0).is_err());
        assert!(Params::with_retention(0.5).is_err());
        let mut p = Params::default();
        p.weights[4] = 99.0;
        assert!(p.validate().is_err());
        p.weights.pop();
        assert!(p.validate().is_err());
    }
}
