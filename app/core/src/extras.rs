//! A disc's optional extras (`extras/app-extras.json`, acorn-app-extras/1): short glosses,
//! grammar notes per unit and readings, resolved for the learner's UI locales.
//!
//! Nothing here names a language or a curriculum. Every field of the sidecar is optional; a
//! disc without extras (or with unreadable ones) gives an empty view.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use crate::course::{act_view, ActView};
use crate::locale;

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct Glossary {
    /// BCP 47 locale the glosses are written in.
    pub locale: String,
    /// `draft` while the disc marks them `ai-draft` (unreviewed).
    pub status: String,
    pub concepts: BTreeMap<String, String>,
    pub sentences: BTreeMap<String, String>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Note {
    pub id: String,
    pub unit_id: String,
    pub title: String,
    pub body: String,
    /// Locale of `title` and `body` (the best match for the UI preferences, else English, else any).
    pub locale: String,
    pub status: String,
}

#[derive(Serialize, Debug, Clone)]
pub struct Reading {
    pub id: String,
    pub unit_id: String,
    pub title: Option<String>,
    pub locale: String,
    pub status: String,
    /// The reading's sentences in order, as playable acts (text, other scripts, IPA, audio).
    pub items: Vec<ActView>,
}

#[derive(Serialize, Debug, Clone, Default)]
pub struct ExtrasView {
    pub glossary: Glossary,
    pub notes: Vec<Note>,
    pub readings: Vec<Reading>,
}

fn st(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn arr<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v.get(k).and_then(Value::as_array).into_iter().flatten()
}

fn string_map(v: Option<&Value>) -> BTreeMap<String, String> {
    v.and_then(Value::as_object)
        .map(|m| m.iter().filter_map(|(k, t)| t.as_str().filter(|t| !t.trim().is_empty()).map(|t| (k.clone(), t.to_string()))).collect())
        .unwrap_or_default()
}

/// Among entries that share an id, the index of the one to show: best locale match for `prefs`,
/// then an English one, then the first.
fn best(locales: &[String], prefs: &[String]) -> usize {
    if let Some(tag) = locale::pick_tag(locales, prefs) {
        return locales.iter().position(|l| l == tag).unwrap_or(0);
    }
    let en = ["en".to_string()];
    locale::pick_tag(locales, &en).and_then(|t| locales.iter().position(|l| l == t)).unwrap_or(0)
}

/// Group entries by `id`, keeping first-seen order, and keep one per id (see `best`).
fn pick_per_id<'a>(items: impl Iterator<Item = &'a Value>, prefs: &[String]) -> Vec<&'a Value> {
    let mut order: Vec<String> = vec![];
    let mut groups: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
    for it in items {
        let id = st(it, "id");
        if id.is_empty() {
            continue;
        }
        if !groups.contains_key(&id) {
            order.push(id.clone());
        }
        groups.entry(id).or_default().push(it);
    }
    order
        .iter()
        .map(|id| {
            let g = &groups[id];
            let locales: Vec<String> = g.iter().map(|x| st(x, "locale")).collect();
            g[best(&locales, prefs)]
        })
        .collect()
}

pub fn view(course: &Value, extras: &Value, prefs: &[String]) -> ExtrasView {
    let mut out = ExtrasView::default();
    if let Some(g) = extras.get("glossary") {
        out.glossary = Glossary {
            locale: extras.get("glossary_locale").and_then(Value::as_str).unwrap_or("en").to_string(),
            status: if st(g, "status") == "ai-draft" { "draft".into() } else { String::new() },
            concepts: string_map(g.get("concepts")),
            sentences: string_map(g.get("sentences")),
        };
    }
    out.notes = pick_per_id(arr(extras, "grammar_notes"), prefs)
        .into_iter()
        .filter(|n| !st(n, "title").is_empty() || !st(n, "body").is_empty())
        .map(|n| Note { id: st(n, "id"), unit_id: st(n, "unit"), title: st(n, "title"), body: st(n, "body"), locale: st(n, "locale"), status: st(n, "status") })
        .collect();

    let speech = course.get("course").and_then(|c| c.get("speech_script")).and_then(Value::as_str).unwrap_or_default().to_string();
    // The first act that carries each sentence id.
    let mut by_ref: BTreeMap<String, ActView> = BTreeMap::new();
    for u in arr(course, "units") {
        for l in arr(u, "lessons") {
            for a in arr(l, "activities") {
                for step in arr(a, "steps") {
                    for act in arr(step, "acts") {
                        if st(act, "ref_kind") == "sentence" {
                            by_ref.entry(st(act, "ref")).or_insert_with(|| act_view(&speech, a, step, act));
                        }
                    }
                }
            }
        }
    }
    for r in pick_per_id(arr(extras, "readings"), prefs) {
        let items: Vec<ActView> = arr(r, "sentences").filter_map(Value::as_str).filter_map(|id| by_ref.get(id).cloned()).collect();
        if items.is_empty() {
            continue;
        }
        let title = Some(st(r, "title")).filter(|t| !t.is_empty());
        out.readings.push(Reading { id: st(r, "id"), unit_id: st(r, "unit"), title, locale: st(r, "locale"), status: st(r, "status"), items });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn course() -> Value {
        json!({"course": {"speech_script": "latin"}, "units": [{"id": "u1", "lessons": [{"id": "l1", "activities": [{"id": "a", "type": "reading", "steps": [{"id": "s", "acts": [
            {"id": "x1", "usage": "given", "ref": "r1", "ref_kind": "sentence", "texts": {"latin": "Salve"}, "answer_set": []},
            {"id": "x2", "usage": "given", "ref": "r2", "ref_kind": "sentence", "texts": {"latin": "Vale"}, "answer_set": []},
            {"id": "x3", "usage": "given", "ref": "w", "ref_kind": "concept", "texts": {"latin": "aqua"}, "answer_set": []}]}]}]}]}]})
    }

    #[test]
    fn empty_extras_give_an_empty_view() {
        let v = view(&course(), &json!({"schema": "acorn-app-extras/1"}), &[]);
        assert!(v.notes.is_empty() && v.readings.is_empty() && v.glossary.concepts.is_empty());
    }

    #[test]
    fn glossary_notes_and_readings_resolve() {
        let extras = json!({
            "glossary_locale": "en-US",
            "glossary": {"status": "ai-draft", "concepts": {"w": "water", "blank": " "}, "sentences": {"r1": "Hello"}},
            "grammar_notes": [
                {"id": "n", "unit": "u1", "locale": "en-US", "status": "ai-draft", "title": "T-en", "body": "B-en"},
                {"id": "n", "unit": "u1", "locale": "de-DE", "status": "ai-draft", "title": "T-de", "body": "B-de"},
                {"id": "empty", "unit": "u1", "locale": "en-US", "title": "", "body": ""}],
            "readings": [{"id": "story", "unit": "u1", "sentences": ["r2", "r1", "missing"]}, {"id": "none", "unit": "u1", "sentences": ["zzz"]}]
        });
        let v = view(&course(), &extras, &["de".to_string()]);
        assert_eq!(v.glossary.concepts.len(), 1);
        assert_eq!(v.glossary.status, "draft");
        assert_eq!(v.glossary.sentences["r1"], "Hello");
        assert_eq!(v.notes.len(), 1);
        assert_eq!((v.notes[0].title.as_str(), v.notes[0].locale.as_str()), ("T-de", "de-DE"));
        let en = view(&course(), &extras, &["fr".to_string()]);
        assert_eq!(en.notes[0].title, "T-en", "English is the fallback");
        assert_eq!(v.readings.len(), 1, "a reading with no known sentence is dropped");
        let texts: Vec<_> = v.readings[0].items.iter().map(|a| a.text.as_str()).collect();
        assert_eq!(texts, ["Vale", "Salve"], "reading order, unknown ids skipped");
    }

    #[test]
    fn outline_carries_titles_and_the_api_method_answers() {
        let mut c = course();
        c["units"][0]["titles"] = json!({"en-US": "Water", "ja-JP": " "});
        c["units"][0]["lessons"][0]["titles"] = json!({"en-US": "Water: words"});
        let o = crate::course::outline(&c);
        assert_eq!(o.units[0].titles.len(), 1, "blank titles are dropped");
        assert_eq!(o.lessons[0].titles["en-US"], "Water: words");
        let mut e = crate::engine::Engine::open(None).unwrap();
        let v = e.call("course.extras", &json!({"course": c, "extras": {"glossary": {"concepts": {"w": "water"}}}, "locales": ["en"]})).unwrap();
        assert_eq!(v["glossary"]["concepts"]["w"], "water");
        assert_eq!(v["notes"], json!([]));
    }
}
