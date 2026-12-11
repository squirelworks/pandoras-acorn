//! L1 exercise forms chosen from what a disc actually carries (no language
//! knowledge): picture choice needs images, listen-and-choose needs sound,
//! dictation needs sound, and plain typing is the fallback. Distractors come
//! from words the learner has already met (this lesson and earlier ones).

use crate::course::{lesson, outline, ActView};
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Choice {
    pub text: String,
    pub image: Option<String>,
    pub correct: bool,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Exercise {
    pub act_key: String,
    /// "picture_choice" | "word_choice" | "listen_choose" | "dictation" | "type" |
    /// "match" | "flashcard" | "speak"
    pub kind: String,
    pub choices: Vec<Choice>,
    /// For `match`: the word and picture pairs to join (the act's own pair is among them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pairs: Vec<Pair>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Pair {
    pub text: String,
    pub image: Option<String>,
}

/// Which extra forms may be used. The default is the original four forms only.
#[derive(Debug, Clone, Copy, Default)]
pub struct ExerciseOptions {
    /// Mix in `word_choice` (picture shown, pick the word) and `match` for acts that have pictures.
    pub variety: bool,
    /// Allow `speak` (say the word, coarse feedback; needs a model recording).
    pub speaking: bool,
    /// Review sessions: allow `flashcard` (self-rated 1-4), which needs a picture or a sound.
    pub review: bool,
}

/// At most this many wrong options next to the right one.
const DISTRACTORS: usize = 3;

pub(crate) struct Rng(u64);
impl Rng {
    pub(crate) fn new(seed: u32, key: &str) -> Self {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ u64::from(seed);
        for b in key.bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
        Rng(h | 1)
    }
    pub(crate) fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    /// A number in 0..n from the high bits (the low bits of xorshift* are weak).
    fn roll(&mut self, n: u64) -> u64 {
        (self.next() >> 32) % n
    }
    /// A number in (0, 1), never 0 or 1.
    pub(crate) fn unit(&mut self) -> f64 {
        ((self.next() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
    pub(crate) fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = ((self.next() >> 32) % (i as u64 + 1)) as usize;
            v.swap(i, j);
        }
    }
}

/// Acts the learner has met up to and including `key`, current lesson first.
fn seen_pool(course: &Value, key: &str) -> Vec<ActView> {
    let out = outline(course);
    let mut current = vec![];
    let mut earlier = vec![];
    for l in &out.lessons {
        let Some(v) = lesson(course, &l.key) else { continue };
        if l.key == key {
            current = v.acts;
            break;
        }
        earlier.extend(v.acts);
    }
    current.extend(earlier);
    let mut seen = std::collections::HashSet::new();
    current.into_iter().filter(|a| !a.text.is_empty() && seen.insert(a.reference.clone() + "\u{0}" + &a.text)).collect()
}

fn distractors(act: &ActView, pool: &[ActView], need_image: bool, rng: &mut Rng) -> Vec<ActView> {
    let mut texts = std::collections::HashSet::new();
    let mut ds: Vec<ActView> = pool
        .iter()
        .filter(|p| p.reference != act.reference && !act.answers.contains(&p.text) && p.text != act.text)
        .filter(|p| !need_image || p.image.is_some())
        .filter(|p| texts.insert(p.text.clone()))
        .cloned()
        .collect();
    // Current-lesson words come first in the pool. Take most distractors from that near group, shuffled, but keep one
    // slot for an older word when there is one, so earlier words keep coming back as wrong options instead of
    // being cut off by position.
    let near_len = ds.len().min(DISTRACTORS * 2);
    let mut far = ds.split_off(near_len);
    rng.shuffle(&mut ds);
    rng.shuffle(&mut far);
    let mut out: Vec<ActView> = vec![];
    if let Some(old) = far.into_iter().next() {
        out.extend(ds.into_iter().take(DISTRACTORS - 1));
        out.push(old);
    } else {
        out.extend(ds.into_iter().take(DISTRACTORS));
    }
    let mut ds = out;
    rng.shuffle(&mut ds);
    ds
}

/// The exercise form for one challenge act, given the words the learner has met.
pub fn exercise_for(act: &ActView, pool: &[ActView], seed: u32) -> Exercise {
    exercise_with(act, pool, seed, &ExerciseOptions::default())
}

pub fn exercise_with(act: &ActView, pool: &[ActView], seed: u32, opts: &ExerciseOptions) -> Exercise {
    let mut rng = Rng::new(seed, &act.key);
    if opts.speaking && !opts.review && act.audio.is_some() && !act.text.is_empty() && rng.roll(4) == 0 {
        return Exercise { act_key: act.key.clone(), kind: "speak".into(), choices: vec![], pairs: vec![] };
    }
    if opts.review && (act.image.is_some() || act.audio.is_some()) && rng.roll(3) == 0 {
        return Exercise { act_key: act.key.clone(), kind: "flashcard".into(), choices: vec![], pairs: vec![] };
    }
    if opts.variety && act.image.is_some() {
        let roll = rng.roll(6);
        if roll == 0 {
            let ds = distractors(act, pool, true, &mut rng);
            if ds.len() >= 2 {
                let mut pairs: Vec<Pair> = ds.into_iter().take(3).map(|d| Pair { text: d.text, image: d.image }).collect();
                pairs.push(Pair { text: act.answers[0].clone(), image: act.image.clone() });
                rng.shuffle(&mut pairs);
                return Exercise { act_key: act.key.clone(), kind: "match".into(), choices: vec![], pairs };
            }
        } else if roll <= 3 {
            let ds = distractors(act, pool, false, &mut rng);
            if !ds.is_empty() {
                let mut choices: Vec<Choice> = ds.into_iter().map(|d| Choice { text: d.text, image: None, correct: false }).collect();
                choices.push(Choice { text: act.answers[0].clone(), image: None, correct: true });
                rng.shuffle(&mut choices);
                return Exercise { act_key: act.key.clone(), kind: "word_choice".into(), choices, pairs: vec![] };
            }
        }
    }
    let right = Choice { text: act.answers[0].clone(), image: act.image.clone(), correct: true };
    let mut kind = if act.audio.is_some() { "dictation" } else { "type" };
    let mut choices = vec![];
    if act.image.is_some() {
        let ds = distractors(act, pool, true, &mut rng);
        if !ds.is_empty() {
            kind = "picture_choice";
            choices = ds.into_iter().map(|d| Choice { text: d.text, image: d.image, correct: false }).collect();
        }
    }
    if choices.is_empty() && act.audio.is_some() && act.activity_type == "pronunciation" {
        let ds = distractors(act, pool, false, &mut rng);
        if !ds.is_empty() {
            kind = "listen_choose";
            choices = ds.into_iter().map(|d| Choice { text: d.text, image: None, correct: false }).collect();
        }
    }
    if !choices.is_empty() {
        choices.push(right);
        rng.shuffle(&mut choices);
    }
    Exercise { act_key: act.key.clone(), kind: kind.into(), choices, pairs: vec![] }
}

pub fn plan(course: &Value, key: &str, seed: u32) -> Option<Vec<Exercise>> {
    plan_with(course, key, seed, &ExerciseOptions::default())
}

pub fn plan_with(course: &Value, key: &str, seed: u32, opts: &ExerciseOptions) -> Option<Vec<Exercise>> {
    let view = lesson(course, key)?;
    let pool = seen_pool(course, key);
    Some(view.acts.iter().filter(|a| a.usage == "challenge" && !a.answers.is_empty()).map(|a| exercise_with(a, &pool, seed, opts)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn act(id: &str, r: &str, text: &str, image: bool, audio: bool) -> Value {
        let mut a = json!({"id": id, "usage": "challenge", "ref": r, "texts": {"latn": text}, "answer_set": [{"text": text}]});
        if image {
            a["image"] = json!(format!("media/{r}.webp"));
        }
        if audio {
            a["audio"] = json!([{"file": format!("media/{r}.opus"), "pace": "1.0"}]);
        }
        a
    }

    fn course() -> Value {
        json!({"course": {"id": "c", "speech_script": "latn"}, "units": [{"id": "u", "lessons": [
            {"id": "l1", "activities": [
                {"id": "v", "type": "vocab", "steps": [{"id": "s", "acts": [
                    act("a1", "w1", "alpha", true, true), act("a2", "w2", "beta", true, true)]}]},
                {"id": "p", "type": "pronunciation", "steps": [{"id": "s", "acts": [
                    act("a3", "w3", "gamma", false, true), act("a4", "w4", "delta", false, false)]}]}]},
            {"id": "l2", "activities": [
                {"id": "v", "type": "vocab", "steps": [{"id": "s", "acts": [act("b1", "w5", "eta", false, true)]}]},
                {"id": "p", "type": "pronunciation", "steps": [{"id": "s", "acts": [act("b2", "w6", "theta", false, true)]}]}]}]}]})
    }

    #[test]
    fn kinds_follow_the_media_on_the_disc() {
        let p = plan(&course(), "u/l1", 7).unwrap();
        let kinds: Vec<&str> = p.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["picture_choice", "picture_choice", "listen_choose", "type"]);
        let pc = &p[0];
        assert_eq!(pc.choices.len(), 2);
        assert_eq!(pc.choices.iter().filter(|c| c.correct).count(), 1);
        assert!(pc.choices.iter().all(|c| c.image.is_some()));
        let lc = &p[2];
        assert!(lc.choices.iter().any(|c| c.correct && c.text == "gamma"));
        assert!(lc.choices.len() >= 2 && lc.choices.len() <= DISTRACTORS + 1);
    }

    fn big_course() -> Value {
        let acts: Vec<Value> = (1..=30).map(|i| act(&format!("a{i}"), &format!("w{i}"), &format!("word{i}"), true, true)).collect();
        json!({"course": {"id": "c", "speech_script": "latn"}, "units": [{"id": "u", "lessons": [
            {"id": "l1", "activities": [{"id": "v", "type": "vocab", "steps": [{"id": "s", "acts": acts}]}]}]}]})
    }

    #[test]
    fn extra_forms_are_opt_in_and_stable() {
        let c = big_course();
        let plain = plan(&c, "u/l1", 3).unwrap();
        assert!(plain.iter().all(|e| e.kind == "picture_choice"));
        let opts = ExerciseOptions { variety: true, speaking: false, review: false };
        let v = plan_with(&c, "u/l1", 3, &opts).unwrap();
        let kinds: std::collections::BTreeSet<&str> = v.iter().map(|e| e.kind.as_str()).collect();
        assert!(kinds.contains("picture_choice") && kinds.contains("word_choice") && kinds.contains("match"), "{kinds:?}");
        assert_eq!(v, plan_with(&c, "u/l1", 3, &opts).unwrap());
        for e in &v {
            match e.kind.as_str() {
                "word_choice" => {
                    assert!(e.choices.iter().all(|c| c.image.is_none()));
                    assert_eq!(e.choices.iter().filter(|c| c.correct).count(), 1);
                }
                "match" => {
                    assert!((3..=4).contains(&e.pairs.len()));
                    assert!(e.pairs.iter().all(|p| p.image.is_some()));
                    assert_eq!(e.pairs.iter().map(|p| &p.text).collect::<std::collections::HashSet<_>>().len(), e.pairs.len());
                }
                _ => {}
            }
        }
    }

    #[test]
    fn speaking_and_flashcards_need_their_switches_and_media() {
        let c = big_course();
        let sp = plan_with(&c, "u/l1", 5, &ExerciseOptions { variety: true, speaking: true, review: false }).unwrap();
        assert!(sp.iter().any(|e| e.kind == "speak"));
        assert!(sp.iter().filter(|e| e.kind == "speak").all(|e| e.choices.is_empty()));
        let off = plan_with(&c, "u/l1", 5, &ExerciseOptions { variety: true, speaking: false, review: false }).unwrap();
        assert!(off.iter().all(|e| e.kind != "speak" && e.kind != "flashcard"));
        let rv = plan_with(&c, "u/l1", 5, &ExerciseOptions { variety: true, speaking: true, review: true }).unwrap();
        assert!(rv.iter().any(|e| e.kind == "flashcard"));
        assert!(rv.iter().all(|e| e.kind != "speak"), "no ungraded speaking inside review sessions");
        // no media, no flashcard or speak
        let t = plan_with(&course(), "u/l1", 5, &ExerciseOptions { variety: true, speaking: true, review: true }).unwrap();
        assert!(t.iter().filter(|e| e.act_key.ends_with("a4")).all(|e| e.kind == "type"));
    }

    #[test]
    fn later_lessons_draw_on_earlier_words_and_seed_is_stable() {
        let a = plan(&course(), "u/l2", 1).unwrap();
        assert_eq!(a[0].kind, "dictation");
        assert_eq!(a[1].kind, "listen_choose");
        assert_eq!(a[1].choices.len(), DISTRACTORS + 1);
        assert_eq!(a, plan(&course(), "u/l2", 1).unwrap());
        assert!(plan(&course(), "u/nope", 1).is_none());
    }

    /// Wrong options used to come only from the first six words of the pool (the current lesson's), so older words
    /// never showed up again as distractors.
    #[test]
    fn older_words_still_appear_as_wrong_options() {
        let acts = |p: &str, n: usize| -> Vec<Value> { (0..n).map(|i| act(&format!("{p}{i}"), &format!("{p}w{i}"), &format!("{p}word{i}"), false, true)).collect() };
        let c = json!({"course": {"id": "c", "speech_script": "latn"}, "units": [{"id": "u", "lessons": [
            {"id": "l1", "activities": [{"id": "p", "type": "pronunciation", "steps": [{"id": "s", "acts": acts("a", 8)}]}]},
            {"id": "l2", "activities": [{"id": "p", "type": "pronunciation", "steps": [{"id": "s", "acts": acts("b", 8)}]}]}]}]});
        let mut older = std::collections::BTreeSet::new();
        let mut current = std::collections::BTreeSet::new();
        for seed in 0..200 {
            for e in plan(&c, "u/l2", seed).unwrap() {
                for ch in e.choices.iter().filter(|ch| !ch.correct) {
                    if ch.text.starts_with("aword") { older.insert(ch.text.clone()); } else { current.insert(ch.text.clone()); }
                }
            }
        }
        assert_eq!(older.len(), 8, "every earlier word comes back as a wrong option sometimes: {older:?}");
        assert_eq!(current.len(), 8);
    }
}
