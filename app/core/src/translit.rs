//! `acorn-translit/1` interpreter (doc 29b §6.3): declarative tables that turn
//! typed sequences into another script. Same rules as the public reference
//! interpreter in pandoras-acorn (`exporters/acornbundle/translit.py`).

use serde::Deserialize;
use unicode_normalization::UnicodeNormalization;

#[derive(Deserialize, Debug, Clone)]
pub struct Rule {
    #[serde(rename = "in")]
    pub input: String,
    pub out: String,
    #[serde(default)]
    pub unless_next: Vec<String>,
    #[serde(default)]
    pub at_word_end: bool,
}

#[derive(Deserialize, Debug, Clone)]
pub struct TestCase {
    #[serde(rename = "in")]
    pub input: String,
    pub out: String,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Table {
    pub id: String,
    #[serde(default = "yes")]
    pub case_sensitive: bool,
    #[serde(rename = "match", default = "longest")]
    pub match_mode: String,
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub tests: Vec<TestCase>,
}

fn yes() -> bool {
    true
}
fn longest() -> String {
    "longest".into()
}

fn wordish(c: char) -> bool {
    // Letters and marks continue a word (General Category L* / M*).
    c.is_alphabetic() || is_mark(c)
}

fn is_mark(c: char) -> bool {
    unicode_normalization::char::is_combining_mark(c)
}

/// Convert `text`. With `live`, the trailing part whose conversion still
/// depends on what is typed next (a prefix of a longer key, or a guarded
/// rule at the very end) is left as typed, so the learner can keep typing.
pub fn apply(table: &Table, text: &str, live: bool) -> String {
    let src: Vec<char> = if table.case_sensitive { text.chars().collect() } else { text.chars().flat_map(char::to_lowercase).collect() };
    let orig: Vec<char> = if table.case_sensitive || src.len() != text.chars().count() { src.clone() } else { text.chars().collect() };
    let fold = |s: &str| -> Vec<char> { if table.case_sensitive { s.chars().collect() } else { s.chars().flat_map(char::to_lowercase).collect() } };
    let mut keyed: Vec<(Vec<char>, &Rule)> = table.rules.iter().map(|r| (fold(&r.input), r)).filter(|(k, _)| !k.is_empty()).collect();
    if table.match_mode != "first" {
        keyed.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    }
    let mut out = String::new();
    let mut i = 0;
    let n = src.len();
    while i < n {
        if live && keyed.iter().any(|(k, _)| k.len() > n - i && k[..n - i] == src[i..]) {
            let tail: String = orig[i..].iter().collect();
            return out.nfc().collect::<String>() + &tail;
        }
        let mut hit: Option<(usize, &Rule)> = None;
        for (k, r) in &keyed {
            if k.len() > n - i || src[i..i + k.len()] != k[..] {
                continue;
            }
            let rest = &src[i + k.len()..];
            if r.unless_next.iter().any(|u| {
                let u = fold(u);
                rest.len() >= u.len() && rest[..u.len()] == u[..]
            }) {
                continue;
            }
            let guarded = r.at_word_end || !r.unless_next.is_empty();
            if live && guarded && rest.is_empty() {
                let tail: String = orig[i..].iter().collect();
                return out.nfc().collect::<String>() + &tail;
            }
            if r.at_word_end && rest.first().is_some_and(|c| wordish(*c)) {
                continue;
            }
            hit = Some((k.len(), r));
            break;
        }
        match hit {
            Some((len, r)) => {
                out.push_str(&r.out);
                i += len;
            }
            None => {
                out.push(orig[i]);
                i += 1;
            }
        }
    }
    out.nfc().collect()
}

/// One line per failing table test.
pub fn run_tests(table: &Table) -> Vec<String> {
    table
        .tests
        .iter()
        .filter_map(|t| {
            let got = apply(table, &t.input, false);
            let want: String = t.out.nfc().collect();
            (got != want).then(|| format!("{:?} gave {:?}, expected {:?}", t.input, got, want))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn table() -> Table {
        serde_json::from_value(json!({
            "id": "demo", "case_sensitive": false,
            "rules": [
                {"in": "a", "out": "α"}, {"in": "o", "out": "ο"}, {"in": "l", "out": "λ"}, {"in": "g", "out": "γ"},
                {"in": "s", "out": "ς", "at_word_end": true}, {"in": "s", "out": "σ"}, {"in": "s1", "out": "σ"},
                {"in": "/", "out": "\u{301}"}, {"in": ")", "out": "\u{313}"}, {"in": "*a", "out": "Α"}
            ],
            "tests": [{"in": "lo/gos", "out": "λόγος"}, {"in": "a)", "out": "ἀ"}, {"in": "sa", "out": "σα"}]
        }))
        .unwrap()
    }

    #[test]
    fn final_and_live() {
        let t = table();
        assert!(run_tests(&t).is_empty(), "{:?}", run_tests(&t));
        assert_eq!(apply(&t, "logos", false), "λογος");
        // live: a trailing s may still become σ (s1) or ς (word end): keep it raw.
        assert_eq!(apply(&t, "logos", true), "λογοs");
        assert_eq!(apply(&t, "logos ", true), "λογος ");
        // live: "*" is a prefix of "*a"
        assert_eq!(apply(&t, "lo*", true), "λο*");
        assert_eq!(apply(&t, "LO", false), "λο");
    }
}
