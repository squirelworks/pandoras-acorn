//! Picking a string from a disc's localized map for the learner's UI locales.

use std::collections::BTreeMap;

/// Same shape the public schemas use for locale keys.
pub fn is_bcp47(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let Some(first) = parts.next() else { return false };
    if !(2..=3).contains(&first.len()) || !first.chars().all(|c| c.is_ascii_lowercase()) {
        return false;
    }
    // 2-8 alphanumerics per subtag; a single-character singleton such as the
    // private-use `x` is allowed so tags like `la-x-classic` pass.
    parts.all(|p| (1..=8).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphanumeric()))
}

fn primary(tag: &str) -> String {
    tag.split('-').next().unwrap_or("").to_ascii_lowercase()
}

/// Choose the best entry of `map` for the preference list `prefs` (most
/// preferred first, as a browser sends them). Order: exact tag, same
/// primary language, any English entry, then the first key. No language is
/// special-cased beyond English as the last-resort UI fallback.
pub fn pick<'a>(map: &'a BTreeMap<String, String>, prefs: &[String]) -> Option<&'a str> {
    if map.is_empty() {
        return None;
    }
    for p in prefs {
        if let Some((_, v)) = map.iter().find(|(k, _)| k.eq_ignore_ascii_case(p)) {
            return Some(v);
        }
        let pp = primary(p);
        if let Some((_, v)) = map.iter().find(|(k, _)| primary(k) == pp) {
            return Some(v);
        }
    }
    if let Some((_, v)) = map.iter().find(|(k, _)| primary(k) == "en") {
        return Some(v);
    }
    map.values().next().map(String::as_str)
}

/// Scripts written right to left (Unicode CLDR `characterOrder`, the ones in living or taught use).
const RTL_SCRIPTS: &[&str] = &["adlm", "arab", "armi", "avst", "hebr", "hung", "mand", "mend", "nkoo", "phnx", "rohg", "samr", "syrc", "thaa", "yezi"];
/// Languages whose usual script is right to left, for tags that name no script.
const RTL_LANGUAGES: &[&str] = &["ar", "arc", "azb", "ckb", "dv", "fa", "he", "iw", "ji", "ks", "lrc", "mzn", "pnb", "ps", "sd", "skr", "syr", "ug", "ur", "yi"];

/// Layout direction (`"ltr"` or `"rtl"`) for a UI locale tag: an explicit script
/// subtag decides (`ku-Arab` is rtl, `az-Latn` is ltr), otherwise the language's usual
/// script. Private-use subtags are ignored. This is about the app's own interface
/// language; a disc declares the direction of the language it teaches itself.
pub fn direction(tag: &str) -> &'static str {
    let lower = tag.to_ascii_lowercase().replace('_', "-");
    let mut parts = lower.split('-');
    let lang = parts.next().unwrap_or("");
    for p in parts {
        if p == "x" {
            break;
        }
        if p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()) {
            return if RTL_SCRIPTS.contains(&p) { "rtl" } else { "ltr" };
        }
    }
    if RTL_LANGUAGES.contains(&lang) {
        "rtl"
    } else {
        "ltr"
    }
}

/// The entry of `available` that best matches the preference list: exact tag, then
/// same primary language; `None` when nothing matches (the caller falls back).
pub fn pick_tag<'a>(available: &'a [String], prefs: &[String]) -> Option<&'a str> {
    for p in prefs {
        if let Some(a) = available.iter().find(|a| a.eq_ignore_ascii_case(p)) {
            return Some(a);
        }
        let pp = primary(p);
        if let Some(a) = available.iter().find(|a| primary(a) == pp) {
            return Some(a);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn exact_then_primary_then_english_then_first() {
        let map = m(&[("en-US", "E"), ("ja-JP", "J"), ("de-DE", "D")]);
        assert_eq!(pick(&map, &["ja-JP".into()]), Some("J"));
        assert_eq!(pick(&map, &["ja".into()]), Some("J"));
        assert_eq!(pick(&map, &["fr".into()]), Some("E"));
        let map2 = m(&[("ko", "K"), ("zh-CN", "Z")]);
        assert_eq!(pick(&map2, &["fr".into()]), Some("K"));
        assert_eq!(pick(&BTreeMap::new(), &["en".into()]), None);
    }

    #[test]
    fn direction_follows_script_then_language() {
        for rtl in ["ar", "ar-EG", "he-IL", "fa", "ur-PK", "ku-Arab", "az-Arab", "yi", "ps_AF", "ar-x-private"] {
            assert_eq!(direction(rtl), "rtl", "{rtl}");
        }
        for ltr in ["en", "en-US", "ja-JP", "ku", "az-Latn", "ar-Latn", "la-x-classic", "grc-x-attic", "zh-Hans", "", "xx"] {
            assert_eq!(direction(ltr), "ltr", "{ltr}");
        }
    }

    #[test]
    fn pick_tag_prefers_exact_then_language() {
        let av: Vec<String> = ["en", "ar"].iter().map(|s| s.to_string()).collect();
        assert_eq!(pick_tag(&av, &["ar-EG".into(), "en".into()]), Some("ar"));
        assert_eq!(pick_tag(&av, &["de".into(), "en-GB".into()]), Some("en"));
        assert_eq!(pick_tag(&av, &["de".into()]), None);
    }

    #[test]
    fn bcp47_shape() {
        for ok in ["en", "ja-JP", "es-419", "la-x-classic", "qaa"] {
            assert!(is_bcp47(ok), "{ok}");
        }
        for bad in ["en_US", "EN", "e", "toolongx", "ja--JP", ""] {
            assert!(!is_bcp47(bad), "{bad}");
        }
    }
}
