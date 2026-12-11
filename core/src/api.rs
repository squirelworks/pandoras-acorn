//! The command surface of the engine: `Engine::call(method, args_json)`.
//!
//! One entry point keeps every host binding (wasm today, UniFFI later) down to
//! `open`, `call`, `save` and `is_dirty`. Arguments and results are JSON; the
//! methods are listed in `docs/core-api.md`. Course data is passed in by the
//! host (it owns the disc files), so the engine keeps no copy of any course.

use serde_json::{json, Value};

use crate::bundle::Disc;
use crate::engine::{s, Engine};

fn disc_arg(a: &Value) -> Result<Disc, String> {
    serde_json::from_value(a.get("disc").cloned().unwrap_or(Value::Null)).map_err(|e| format!("disc: {e}"))
}

/// A course document passed either as an object or as its JSON text.
pub(crate) fn course_arg(a: &Value) -> Result<Value, String> {
    match a.get("course") {
        Some(Value::String(t)) => serde_json::from_str(t).map_err(|e| format!("course: {e}")),
        Some(v @ Value::Object(_)) => Ok(v.clone()),
        _ => Err("course: missing".into()),
    }
}

fn now_arg(a: &Value) -> i64 {
    a.get("now").and_then(Value::as_f64).map(|f| f as i64).unwrap_or(0)
}

fn exercise_options(a: &Value) -> crate::exercise::ExerciseOptions {
    let flag = |k: &str| a.get(k).and_then(Value::as_bool).unwrap_or(false);
    crate::exercise::ExerciseOptions { variety: flag("variety"), speaking: flag("speaking"), review: false }
}

fn tz_arg(a: &Value) -> i64 {
    a.get("tz_offset_min").and_then(Value::as_i64).unwrap_or(0)
}

fn to_value<T: serde::Serialize>(v: &T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

impl Engine {
    /// Run one command. Unknown methods and bad arguments are errors (never panics).
    pub fn call(&mut self, method: &str, args: &Value) -> Result<Value, String> {
        let now = now_arg(args);
        match method {
            "settings.get" => to_value(&self.settings()?),
            "settings.all" => Ok(crate::settings::effective(&self.settings()?)),
            "settings.schema" => to_value(&crate::settings::SETTINGS),
            "settings.set" => {
                let key = s(args, "key");
                let value = match args.get("value") {
                    Some(Value::String(t)) => t.clone(),
                    Some(other) => other.to_string(),
                    None => String::new(),
                };
                let v = crate::settings::normalise(&key, &value)?;
                self.set_setting(&key, &v, now)?;
                Ok(json!(v))
            }
            "settings.reset" => {
                let key = s(args, "key");
                crate::settings::def(&key).ok_or_else(|| format!("unknown setting {key:?}"))?;
                self.reset_setting(&key)?;
                Ok(json!(true))
            }
            "progress.pending_notices" => to_value(&self.pending_notices(&disc_arg(args)?)?),
            "progress.acknowledge_notices" => {
                self.acknowledge_notices(&disc_arg(args)?, now)?;
                Ok(json!(true))
            }
            "progress.record_act" => {
                let kind = if args.get("kind").is_some() { s(args, "kind") } else { "lesson".into() };
                self.record_act(&disc_arg(args)?, &s(args, "lesson_key"), &s(args, "act_key"), &s(args, "ref"), &s(args, "verdict"), &kind, now)?;
                Ok(json!(true))
            }
            "progress.record_speak" => {
                let close = args.get("close").and_then(Value::as_bool).unwrap_or(false);
                self.record_speak(&disc_arg(args)?, &s(args, "lesson_key"), &s(args, "act_key"), &s(args, "ref"), close, now)?;
                Ok(json!(true))
            }
            "progress.complete_lesson" => {
                let since = args.get("since").and_then(Value::as_f64).map(|f| f as i64).unwrap_or(0);
                self.complete_lesson(&disc_arg(args)?, &s(args, "lesson_key"), since, now)?;
                Ok(json!(true))
            }
            "progress.forget_course" => {
                self.forget_course(&s(args, "disc_id"))?;
                Ok(json!(true))
            }
            "progress.summary" => {
                let outline = crate::course::outline(&course_arg(args)?);
                to_value(&self.summary(&disc_arg(args)?, &outline)?)
            }
            "stats.overview" => to_value(&self.stats_overview(now, tz_arg(args))?),
            "stats.course" => {
                let outline = crate::course::outline(&course_arg(args)?);
                to_value(&self.stats_course(&s(args, "disc_id"), &outline, now, tz_arg(args))?)
            }
            "credits.get" => {
                let profile = match args.get("profile") {
                    Some(Value::String(t)) => serde_json::from_str(t).map_err(|e| format!("profile: {e}"))?,
                    Some(v) => v.clone(),
                    None => Value::Null,
                };
                to_value(&crate::credits::credits(&course_arg(args)?, &profile))
            }
            "text.ruby" => {
                let f = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                to_value(&crate::ruby::segments(&f("base"), &f("reading"), &f("type")))
            }
            "library.groups" => {
                let discs: Vec<Disc> = serde_json::from_value(args.get("discs").cloned().unwrap_or(json!([]))).map_err(|e| format!("discs: {e}"))?;
                to_value(&crate::flow::level_groups(&discs))
            }
            "course.extras" => {
                let extras = match args.get("extras") {
                    Some(Value::String(t)) => serde_json::from_str(t).map_err(|e| format!("extras: {e}"))?,
                    Some(v @ Value::Object(_)) => v.clone(),
                    _ => Value::Null,
                };
                let prefs: Vec<String> =
                    args.get("locales").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
                to_value(&crate::extras::view(&course_arg(args)?, &extras, &prefs))
            }
            "locale.direction" => Ok(json!(crate::locale::direction(&s(args, "tag")))),
            "locale.pick" => {
                let list = |k: &str| -> Vec<String> {
                    args.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
                };
                let (available, prefs) = (list("available"), list("preferred"));
                Ok(json!(crate::locale::pick_tag(&available, &prefs)))
            }
            "course.reconcile" => {
                let outline = crate::course::outline(&course_arg(args)?);
                to_value(&self.reconcile(&disc_arg(args)?, &outline, now)?)
            }
            "progress.courses" => to_value(&self.progress_courses()?),
            "flow.get" => {
                let outline = crate::course::outline(&course_arg(args)?);
                let installed: Vec<crate::flow::Installed> =
                    serde_json::from_value(args.get("installed").cloned().unwrap_or(json!([]))).map_err(|e| format!("installed: {e}"))?;
                to_value(&self.flow(&disc_arg(args)?, &outline, &installed)?)
            }
            "srs.rate" => {
                let rating = args.get("rating").and_then(Value::as_u64).unwrap_or(0) as u8;
                to_value(&self.rate_card(&disc_arg(args)?, &s(args, "card_key"), rating, now)?)
            }
            "srs.due" => {
                let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(50) as usize;
                to_value(&self.due_cards(&s(args, "disc_id"), now, limit)?)
            }
            "srs.stats" => to_value(&self.srs_stats(&s(args, "disc_id"), now)?),
            "review.session" => {
                let size = args.get("size").and_then(Value::as_u64).unwrap_or(10) as usize;
                let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(0) as u32;
                let lessons: Option<Vec<String>> = args
                    .get("lessons")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect());
                let all = args.get("include_not_due").and_then(Value::as_bool).unwrap_or(false);
                to_value(&self.review_session_with(&disc_arg(args)?, &course_arg(args)?, now, size, seed, lessons.as_deref(), all, &exercise_options(args))?)
            }
            "review.answer" => {
                let rating = args.get("rating").and_then(Value::as_u64).map(|r| r.min(255) as u8);
                to_value(&self.review_answer_rated(&disc_arg(args)?, &s(args, "card_key"), &s(args, "lesson_key"), &s(args, "act_key"), &s(args, "verdict"), rating, now)?)
            }
            "exercise.plan" => {
                let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(0) as u32;
                let plan = crate::exercise::plan_with(&course_arg(args)?, &s(args, "lesson_key"), seed, &exercise_options(args)).ok_or("no such lesson")?;
                to_value(&plan)
            }
            "backup.export" => Ok(json!(self.export_json(now)?)),
            "backup.export_csv" => Ok(json!(self.export_csv()?)),
            "backup.import" => {
                let mode = if args.get("mode").is_some() { s(args, "mode") } else { "merge".into() };
                to_value(&self.import(s(args, "data").as_bytes(), &mode)?)
            }
            "backup.reset" => {
                self.reset_all()?;
                Ok(json!(true))
            }
            "backup.import_legacy" => Ok(json!(self.import_legacy(&s(args, "json"), now)?)),
            other => Err(format!("unknown method {other:?}")),
        }
    }
}
