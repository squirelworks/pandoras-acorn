//! Course resolution: an outline of lessons and a flat, playable view of one lesson.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct LessonRef {
    /// Stable key `unit_id/lesson_id` (content ids from the disc).
    pub key: String,
    pub unit_id: String,
    pub lesson_id: String,
    pub unit_number: usize,
    pub lesson_number: usize,
    pub activity_types: Vec<String>,
    pub act_count: usize,
    pub challenge_count: usize,
    /// Lesson title per UI locale, when the disc has them (choose with `locale.pick`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub titles: BTreeMap<String, String>,
    /// Keys (`activity/step/act`, as in `ActView.key`) of the lesson's challenge acts.
    #[serde(skip)]
    pub challenge_keys: Vec<String>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct UnitRef {
    pub id: String,
    pub number: usize,
    /// Unit title per UI locale, when the disc has them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub titles: BTreeMap<String, String>,
}

#[derive(Serialize, Debug, Clone)]
pub struct Outline {
    pub course_id: String,
    pub bcp47: String,
    pub speech_script: String,
    pub scripts: Vec<String>,
    pub units: Vec<UnitRef>,
    pub lessons: Vec<LessonRef>,
    /// Every `ref` (concept id) a challenge act refers to; a review card needs one of these.
    #[serde(skip)]
    pub refs: Vec<String>,
}

#[derive(Serialize, Debug, Clone)]
pub struct ActView {
    /// Unique within the lesson: `activity/step/act`.
    pub key: String,
    pub id: String,
    pub activity_id: String,
    pub activity_type: String,
    pub step_id: String,
    /// "given" (shown, never scored) or "challenge" (the learner answers).
    pub usage: String,
    pub reference: String,
    /// What `reference` names: `concept` (a word) or `sentence`.
    pub ref_kind: String,
    /// Text in the speech script; other scripts follow in `texts`.
    pub text: String,
    pub texts: Vec<(String, String)>,
    pub ipa: Option<String>,
    pub image: Option<String>,
    pub audio: Option<String>,
    pub answers: Vec<String>,
}

#[derive(Serialize, Debug, Clone)]
pub struct LessonView {
    pub lesson: LessonRef,
    pub acts: Vec<ActView>,
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn titles_of(v: &Value) -> BTreeMap<String, String> {
    v.get("titles")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, t)| t.as_str().filter(|t| !t.trim().is_empty()).map(|t| (k.clone(), t.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

fn arr<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v.get(k).and_then(Value::as_array).into_iter().flatten()
}

pub fn outline(course: &Value) -> Outline {
    let c = course.get("course").cloned().unwrap_or(Value::Null);
    let mut lessons = vec![];
    let mut units = vec![];
    let mut refs: Vec<String> = vec![];
    for (ui, u) in arr(course, "units").enumerate() {
        units.push(UnitRef {
            id: s(u, "id"),
            number: ui + 1,
            titles: titles_of(u),
        });
        for (li, l) in arr(u, "lessons").enumerate() {
            let mut types = vec![];
            let (mut acts, mut challenges) = (0, 0);
            let mut challenge_keys = vec![];
            for a in arr(l, "activities") {
                let t = s(a, "type");
                if !types.contains(&t) {
                    types.push(t);
                }
                for st in arr(a, "steps") {
                    for act in arr(st, "acts") {
                        acts += 1;
                        if s(act, "usage") == "challenge" {
                            challenges += 1;
                            challenge_keys.push(format!("{}/{}/{}", s(a, "id"), s(st, "id"), s(act, "id")));
                            let r = s(act, "ref");
                            if !r.is_empty() && !refs.contains(&r) {
                                refs.push(r);
                            }
                        }
                    }
                }
            }
            let (uid, lid) = (s(u, "id"), s(l, "id"));
            lessons.push(LessonRef {
                key: format!("{uid}/{lid}"),
                unit_id: uid,
                lesson_id: lid,
                unit_number: ui + 1,
                lesson_number: li + 1,
                activity_types: types,
                act_count: acts,
                challenge_count: challenges,
                challenge_keys,
                titles: titles_of(l),
            });
        }
    }
    Outline {
        course_id: s(&c, "id"),
        bcp47: s(&c, "bcp47"),
        speech_script: s(&c, "speech_script"),
        scripts: arr(course, "scripts").map(|x| s(x, "id")).collect(),
        units,
        lessons,
        refs,
    }
}

/// Pick the take to play: pace "1.0" with a file first, then any take with a file.
fn audio_of(act: &Value) -> Option<String> {
    let takes: Vec<&Value> = arr(act, "audio")
        .filter(|t| t.get("file").and_then(Value::as_str).is_some())
        .collect();
    takes
        .iter()
        .find(|t| t.get("pace").and_then(Value::as_str).unwrap_or("1.0") == "1.0")
        .or(takes.first())
        .map(|t| s(t, "file"))
}

/// One act of a lesson in playable form (`a` activity, `st` step, `act` the act).
pub fn act_view(speech: &str, a: &Value, st: &Value, act: &Value) -> ActView {
    let mut texts: Vec<(String, String)> = act
        .get("texts")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_str().map(|t| (k.clone(), t.to_string())))
                .collect()
        })
        .unwrap_or_default();
    // speech script first, other scripts after in disc order
    texts.sort_by_key(|(k, _)| if *k == speech { 0 } else { 1 });
    let text = texts.first().map(|(_, t)| t.clone()).unwrap_or_default();
    let ipa = act
        .get("pronunciation")
        .and_then(|p| p.get("ipa"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let answers = arr(act, "answer_set").map(|x| s(x, "text")).filter(|t| !t.is_empty()).collect();
    ActView {
        key: format!("{}/{}/{}", s(a, "id"), s(st, "id"), s(act, "id")),
        id: s(act, "id"),
        activity_id: s(a, "id"),
        activity_type: s(a, "type"),
        step_id: s(st, "id"),
        usage: s(act, "usage"),
        reference: s(act, "ref"),
        ref_kind: {
            let k = s(act, "ref_kind");
            if k.is_empty() {
                "concept".into()
            } else {
                k
            }
        },
        text,
        texts,
        ipa,
        image: act.get("image").and_then(Value::as_str).map(str::to_string),
        audio: audio_of(act),
        answers,
    }
}

pub fn lesson(course: &Value, key: &str) -> Option<LessonView> {
    let out = outline(course);
    let lref = out.lessons.iter().find(|l| l.key == key)?.clone();
    let speech = out.speech_script.clone();
    let u = arr(course, "units").find(|u| s(u, "id") == lref.unit_id)?;
    let l = arr(u, "lessons").find(|l| s(l, "id") == lref.lesson_id)?;
    let mut acts = vec![];
    for a in arr(l, "activities") {
        for st in arr(a, "steps") {
            for act in arr(st, "acts") {
                acts.push(act_view(&speech, a, st, act));
            }
        }
    }
    Some(LessonView { lesson: lref, acts })
}
