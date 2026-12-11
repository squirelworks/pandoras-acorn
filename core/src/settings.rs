//! The settings the app knows, with defaults and limits. Hosts render the settings
//! screen from `settings.schema` and never hard-code a key; `settings.set` accepts only
//! these keys and normalises the value, so a bad value never reaches the database.

use serde::Serialize;
use serde_json::Value;

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct SettingDef {
    pub key: &'static str,
    /// `choice`, `number`, `toggle` or `language` (a UI language tag or `auto`).
    pub kind: &'static str,
    pub default: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    pub options: &'static [&'static str],
}

const fn choice(key: &'static str, default: &'static str, options: &'static [&'static str]) -> SettingDef {
    SettingDef { key, kind: "choice", default, min: None, max: None, step: None, options }
}
const fn toggle(key: &'static str, default: &'static str) -> SettingDef {
    SettingDef { key, kind: "toggle", default, min: None, max: None, step: None, options: &["true", "false"] }
}
const fn number(key: &'static str, default: &'static str, min: f64, max: f64, step: f64) -> SettingDef {
    SettingDef { key, kind: "number", default, min: Some(min), max: Some(max), step: Some(step), options: &[] }
}

pub const SETTINGS: &[SettingDef] = &[
    SettingDef { key: "ui_language", kind: "language", default: "auto", min: None, max: None, step: None, options: &[] },
    number("audio_speed", "1", 0.5, 1.5, 0.05),
    // `auto` shows the on-screen keyboard and transliteration chips when the disc carries them
    choice("typing_aids", "auto", &["auto", "on", "off"]),
    number("session_size", "10", 5.0, 30.0, 1.0),
    toggle("speaking", "false"),
];

pub fn def(key: &str) -> Option<&'static SettingDef> {
    SETTINGS.iter().find(|d| d.key == key)
}

/// Check a value against its definition; returns the normalised text to store.
pub fn normalise(key: &str, value: &str) -> Result<String, String> {
    let d = def(key).ok_or_else(|| format!("unknown setting {key:?}"))?;
    let v = value.trim();
    match d.kind {
        "choice" | "toggle" => {
            if d.options.contains(&v) {
                Ok(v.to_string())
            } else {
                Err(format!("{key}: {v:?} is not one of {}", d.options.join(", ")))
            }
        }
        "number" => {
            let n: f64 = v.parse().map_err(|_| format!("{key}: {v:?} is not a number"))?;
            let (lo, hi) = (d.min.unwrap_or(f64::MIN), d.max.unwrap_or(f64::MAX));
            if !n.is_finite() || n < lo || n > hi {
                return Err(format!("{key}: {v} is outside {lo}..{hi}"));
            }
            // plain decimal text without trailing zeros: 1.0 -> "1", 0.80 -> "0.8"
            let mut s = format!("{:.3}", n);
            while s.contains('.') && (s.ends_with('0') || s.ends_with('.')) {
                s.pop();
            }
            Ok(s)
        }
        "language" => {
            if v == "auto" || crate::locale::is_bcp47(v) {
                Ok(v.to_string())
            } else {
                Err(format!("{key}: {v:?} is not a language tag or auto"))
            }
        }
        _ => Err("bad setting kind".into()),
    }
}

/// Every known setting with its stored or default value.
pub fn effective(stored: &std::collections::BTreeMap<String, String>) -> Value {
    let mut m = serde_json::Map::new();
    for d in SETTINGS {
        m.insert(d.key.into(), Value::String(stored.get(d.key).cloned().unwrap_or_else(|| d.default.into())));
    }
    Value::Object(m)
}
