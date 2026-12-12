//! wasm-bindgen surface for the web build and the Android wrapper.
//! Every call takes and returns JSON strings, so the host stays thin.

use serde_json::Value;
use wasm_bindgen::prelude::*;

use crate::bundle::{self, FileSet};
use crate::engine::Engine;
use crate::{check, course, locale};

fn to_js<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"))
}

fn parse<T: serde::de::DeserializeOwned>(s: &str, what: &str) -> Result<T, JsValue> {
    serde_json::from_str(s).map_err(|e| JsValue::from_str(&format!("{what}: {e}")))
}

/// A disc being installed: the host adds every file, then calls `verify`.
#[wasm_bindgen]
pub struct DiscFiles {
    inner: FileSet,
}

#[wasm_bindgen]
impl DiscFiles {
    #[wasm_bindgen(constructor)]
    pub fn new() -> DiscFiles {
        DiscFiles { inner: FileSet::new() }
    }

    pub fn add(&mut self, path: &str, bytes: Vec<u8>) -> Result<(), JsValue> {
        self.inner.add(path, bytes).map_err(|e| JsValue::from_str(&e))
    }

    pub fn len(&self) -> usize {
        self.inner.files.len()
    }

    /// Verify and return the report JSON (`ok`, `errors`, `warnings`, `disc`).
    pub fn verify(&mut self) -> String {
        self.inner.strip_common_root();
        to_js(&bundle::verify(&self.inner))
    }

    /// Bundle-relative paths after root stripping (call after `verify`).
    pub fn paths(&self) -> String {
        to_js(&self.inner.files.keys().collect::<Vec<_>>())
    }

    /// Bytes of one file (after `verify`), for the host to store.
    pub fn take(&mut self, path: &str) -> Option<Vec<u8>> {
        self.inner.files.remove(path)
    }
}

impl Default for DiscFiles {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
pub fn pick_text(map_json: &str, locales_json: &str) -> Result<Option<String>, JsValue> {
    let map = parse(map_json, "map")?;
    let prefs: Vec<String> = parse(locales_json, "locales")?;
    Ok(locale::pick(&map, &prefs).map(str::to_string))
}

#[wasm_bindgen]
pub fn course_outline(course_json: &str) -> Result<String, JsValue> {
    let c: Value = parse(course_json, "course")?;
    Ok(to_js(&course::outline(&c)))
}

#[wasm_bindgen]
pub fn lesson_view(course_json: &str, key: &str) -> Result<String, JsValue> {
    let c: Value = parse(course_json, "course")?;
    course::lesson(&c, key)
        .map(|l| to_js(&l))
        .ok_or_else(|| JsValue::from_str(&format!("no lesson {key}")))
}

/// Glosses, grammar notes and readings from a disc's extras (an empty view when there are none).
#[wasm_bindgen]
pub fn extras_view(course_json: &str, extras_json: &str, locales_json: &str) -> Result<String, JsValue> {
    let c: Value = parse(course_json, "course")?;
    let e: Value = if extras_json.trim().is_empty() { Value::Null } else { parse(extras_json, "extras")? };
    let prefs: Vec<String> = parse(locales_json, "locales")?;
    Ok(to_js(&crate::extras::view(&c, &e, &prefs)))
}

/// Exercise form per challenge act of a lesson (seeded, deterministic).
#[wasm_bindgen]
pub fn exercise_plan(course_json: &str, key: &str, seed: u32) -> Result<String, JsValue> {
    let c: Value = parse(course_json, "course")?;
    crate::exercise::plan(&c, key, seed)
        .map(|p| to_js(&p))
        .ok_or_else(|| JsValue::from_str(&format!("no lesson {key}")))
}

#[wasm_bindgen]
pub fn check_answer(answers_json: &str, input: &str, profile_json: &str, profile: &str) -> Result<String, JsValue> {
    let answers: Vec<String> = parse(answers_json, "answers")?;
    let prof: Value = parse(profile_json, "runtime profile")?;
    let input = check::hangul_jamo(input);
    Ok(to_js(&check::check(&answers, &input, &prof, profile)))
}

/// Convert typed text with an acorn-translit/1 table. `live` leaves a
/// still-ambiguous tail as typed (use false on submit).
#[wasm_bindgen]
pub fn translit_apply(table_json: &str, text: &str, live: bool) -> Result<String, JsValue> {
    let table: crate::translit::Table = parse(table_json, "translit table")?;
    Ok(crate::translit::apply(&table, text, live))
}

/// Compatibility jamo to NFC Hangul syllables (doc 39 `jamo_combine`). Idempotent on syllables.
#[wasm_bindgen]
pub fn jamo_combine(s: &str) -> String {
    check::hangul_jamo(s)
}

/// Exact match first, then the disc's fold profiles in order.
#[wasm_bindgen]
pub fn check_answer_ladder(answers_json: &str, input: &str, profile_json: &str) -> Result<String, JsValue> {
    let answers: Vec<String> = parse(answers_json, "answers")?;
    let prof: Value = parse(profile_json, "runtime profile")?;
    let input = check::hangul_jamo(input);
    Ok(to_js(&check::check_ladder(&answers, &input, &prof)))
}

/// `"ltr"` or `"rtl"` for a UI locale tag (needs no database).
#[wasm_bindgen]
pub fn locale_direction(tag: &str) -> String {
    crate::locale::direction(tag).to_string()
}

/// The best available UI language tag for the preference list, or undefined.
#[wasm_bindgen]
pub fn locale_pick(available_json: &str, preferred_json: &str) -> Result<Option<String>, JsValue> {
    let available: Vec<String> = parse(available_json, "available")?;
    let preferred: Vec<String> = parse(preferred_json, "preferred")?;
    Ok(crate::locale::pick_tag(&available, &preferred).map(str::to_string))
}

thread_local! {
    static ENGINE: std::cell::RefCell<Option<Engine>> = const { std::cell::RefCell::new(None) };
}

fn with_engine<T>(f: impl FnOnce(&mut Engine) -> Result<T, String>) -> Result<T, JsValue> {
    ENGINE.with(|cell| {
        let mut slot = cell.borrow_mut();
        let e = slot.as_mut().ok_or_else(|| JsValue::from_str("engine is not open"))?;
        f(e).map_err(|m| JsValue::from_str(&m))
    })
}

/// Open the learner database from saved bytes (or empty). Call once at start.
#[wasm_bindgen]
pub fn engine_open(saved: Option<Vec<u8>>) -> Result<(), JsValue> {
    let e = Engine::open(saved.as_deref()).map_err(|m| JsValue::from_str(&m))?;
    ENGINE.with(|cell| *cell.borrow_mut() = Some(e));
    Ok(())
}

/// One command of the engine API (see docs/core-api.md); JSON in, JSON out.
#[wasm_bindgen]
pub fn engine_call(method: &str, args_json: &str) -> Result<String, JsValue> {
    let args: Value = if args_json.is_empty() { Value::Null } else { parse(args_json, "arguments")? };
    with_engine(|e| e.call(method, &args).map(|v| v.to_string()))
}

/// True when the database changed since the last `engine_save`.
#[wasm_bindgen]
pub fn engine_dirty() -> bool {
    ENGINE.with(|cell| cell.borrow().as_ref().map(Engine::is_dirty).unwrap_or(false))
}

/// The database bytes to store (clears the dirty flag).
#[wasm_bindgen]
pub fn engine_save() -> Result<Vec<u8>, JsValue> {
    with_engine(|e| e.save())
}

/// Import a backup file's bytes: `acorn-backup/1` JSON or a raw database file.
#[wasm_bindgen]
pub fn engine_import(data: Vec<u8>, mode: &str) -> Result<String, JsValue> {
    with_engine(|e| e.import(&data, mode).map(|r| to_js(&r)))
}

#[wasm_bindgen]
pub fn core_version() -> String {
    format!("acorn-core {}", env!("CARGO_PKG_VERSION"))
}

/// Coarse pronunciation feedback: model recording against the learner's attempt (mono samples,
/// each with its own sample rate). Returns JSON `{distance, score, label, model_ms, attempt_ms}`.
#[wasm_bindgen]
pub fn speech_score(model: &[f32], model_rate: u32, attempt: &[f32], attempt_rate: u32) -> String {
    to_js(&crate::speech::score(model, model_rate, attempt, attempt_rate))
}
