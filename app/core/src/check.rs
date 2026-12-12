//! Answer checking: NFC, whitespace, bidi controls, then the fold profiles a
//! disc names in its runtime profile (doc 28 §3.5.5, doc 29b §2.5). Fold is
//! for comparing, never for display: the verdict lists which primitives made
//! an answer pass so the app can say so. Unknown primitives are reported and
//! skipped (the comparison stays stricter, never looser).

use serde::Serialize;
use serde_json::Value;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

#[derive(Serialize, Debug, PartialEq)]
pub struct Verdict {
    /// "correct" (exact), "accepted" (matched after folding) or "incorrect".
    pub verdict: String,
    pub matched: Option<String>,
    /// The fold profile that matched ("exact" for a plain match).
    pub profile: String,
    /// Primitives that changed the learner's text or the answer to make it pass.
    pub folds: Vec<String>,
    pub unknown_primitives: Vec<String>,
}

/// Primitive names this core implements (doc 28 §3.5.5 set plus `case(...)`).
pub const KNOWN: &[&str] = &[
    "nfc", "precomposed", "case", "case(simple)", "case(none)", "strip_macron_breve", "ligature_ae_oe",
    "j_to_i", "v_to_u", "strip_punct", "sigma_final_fold", "strip_breathing", "strip_accent", "monotonic",
    "iota_subscript_adscript", "elision_apostrophes", "strip_all_marks", "strip_tone_marks", "strip_all_diacritics",
    "explicit_map", "protect_letters",
    // Things the RS format cannot declare (docs 30, 31): the app does them at compare time.
    "ignore_joiners", "digit_unify", "hangul_jamo", "pinyin_tone_numbers",
];

/// Declared parameters from the runtime profile's `fold` object, resolved for
/// one profile. `protect` is active only when the profile lists `protect_letters`.
#[derive(Default)]
struct Ctx {
    letters: String,
    protect: String,
    tone_marks: String,
    /// Longest keys first so a multi-character key wins.
    map: Vec<(String, String)>,
    has_map: bool,
}

impl Ctx {
    fn new(runtime_profile: &Value, prims: &[String]) -> Ctx {
        let fold = runtime_profile.get("fold");
        let text = |k: &str| fold.and_then(|f| f.get(k)).and_then(Value::as_str).unwrap_or("").to_string();
        let mut map: Vec<(String, String)> = fold
            .and_then(|f| f.get("explicit_map"))
            .and_then(Value::as_object)
            .map(|m| m.iter().filter_map(|(k, v)| v.as_str().map(|v| (k.nfc().collect::<String>(), v.nfc().collect::<String>()))).collect())
            .unwrap_or_default();
        let has_map = !map.is_empty();
        map.sort_by(|a, b| b.0.chars().count().cmp(&a.0.chars().count()));
        Ctx {
            letters: text("letters"),
            protect: if prims.iter().any(|p| p == "protect_letters") { text("protect_letters").nfc().collect() } else { String::new() },
            tone_marks: text("tone_marks").nfd().collect(),
            map,
            has_map,
        }
    }
}

/// Bidi controls never count in a comparison (doc 29b ML-NF-3): marks
/// (LRM, RLM, ALM), embeddings/overrides and isolates.
fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn base(s: &str) -> String {
    let nfc: String = s.chars().filter(|c| !is_bidi_control(*c)).nfc().collect();
    nfc.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_punct(c: char) -> bool {
    c.is_ascii_punctuation()
        || matches!(c as u32,
            0x00A1 | 0x00A7 | 0x00AB | 0x00B6 | 0x00B7 | 0x00BB | 0x00BF | 0x037E | 0x0387
            | 0x055A..=0x055F | 0x0589 | 0x05BE | 0x05C0 | 0x05C3 | 0x05C6 | 0x05F3 | 0x05F4
            | 0x060C | 0x061B | 0x061F | 0x066A..=0x066D | 0x06D4 | 0x0964 | 0x0965 | 0x0E4F | 0x0E5A | 0x0E5B
            | 0x1361..=0x1368 | 0x2010..=0x2027 | 0x2030..=0x205E | 0x3001..=0x3003 | 0x3008..=0x3011
            | 0x3014..=0x301F | 0x30FB | 0xFF01..=0xFF0F | 0xFF1A..=0xFF20 | 0xFF3B..=0xFF3D | 0xFF5B..=0xFF65)
}

/// Drop the combining marks `drop` selects, leaving protected letters whole
/// (a letter that only looks like base + mark, such as й, ё or ñ in a language
/// where it is a letter).
fn strip_marks(s: &str, protect: &str, drop: impl Fn(char) -> bool) -> String {
    let mut out = String::new();
    for c in s.nfc() {
        if protect.contains(c) {
            out.push(c);
        } else {
            out.extend(c.nfd().filter(|m| !drop(*m)));
        }
    }
    out.nfc().collect()
}

fn apply_map(s: &str, map: &[(String, String)]) -> String {
    let mut out = String::new();
    let mut rest = s;
    'outer: while let Some(c) = rest.chars().next() {
        for (k, v) in map {
            if !k.is_empty() && rest.starts_with(k.as_str()) {
                out.push_str(v);
                rest = &rest[k.len()..];
                continue 'outer;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// Lower-case with a locale's own rule. Only locales whose rule is implemented
/// are accepted; any other returns None so the comparison stays strict.
fn lower_locale(s: &str, tag: &str) -> Option<String> {
    let primary = tag.split('-').next().unwrap_or("").to_ascii_lowercase();
    Some(match primary.as_str() {
        // dotted and dotless i are four letters: I→ı, İ→i
        "tr" | "az" | "crh" => s
            .chars()
            .flat_map(|c| match c {
                'I' => vec!['ı'],
                'İ' => vec!['i'],
                _ => c.to_lowercase().collect(),
            })
            .collect(),
        // locales whose lower-casing is the default one
        "en" | "de" | "fr" | "es" | "it" | "pt" | "nl" | "pl" | "vi" | "ru" | "uk" | "la" | "grc" | "el" | "ro" | "cs" | "sv" | "fi" | "da" | "nb" | "hu" | "id" | "tlh" => s.to_lowercase(),
        _ => return None,
    })
}

/// Tatweel, ZWNJ and ZWJ never carry meaning for a learner's answer in the
/// scripts that profile them (doc 30: RS cannot skip them mid-word).
fn ignore_joiners(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '\u{0640}' | '\u{200C}' | '\u{200D}')).collect()
}

/// Arabic-Indic, Extended Arabic-Indic and fullwidth digits to ASCII digits.
fn digit_unify(s: &str) -> String {
    s.chars()
        .map(|c| match c as u32 {
            0x0660..=0x0669 => char::from(b'0' + (c as u32 - 0x0660) as u8),
            0x06F0..=0x06F9 => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            0xFF10..=0xFF19 => char::from(b'0' + (c as u32 - 0xFF10) as u8),
            _ => c,
        })
        .collect()
}

// Compatibility jamo (U+3131..U+3163) by role. Index = position in the Unicode block order.
const COMPAT_CONSONANTS: &str = "ㄱㄲㄳㄴㄵㄶㄷㄸㄹㄺㄻㄼㄽㄾㄿㅀㅁㅂㅃㅄㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ";
const COMPAT_VOWELS: &str = "ㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ";
const VOWEL_PAIRS: &[(&str, char)] = &[("ㅗㅏ", 'ㅘ'), ("ㅗㅐ", 'ㅙ'), ("ㅗㅣ", 'ㅚ'), ("ㅜㅓ", 'ㅝ'), ("ㅜㅔ", 'ㅞ'), ("ㅜㅣ", 'ㅟ'), ("ㅡㅣ", 'ㅢ')];
const FINAL_PAIRS: &[(&str, char)] = &[
    ("ㄱㅅ", 'ㄳ'), ("ㄴㅈ", 'ㄵ'), ("ㄴㅎ", 'ㄶ'), ("ㄹㄱ", 'ㄺ'), ("ㄹㅁ", 'ㄻ'), ("ㄹㅂ", 'ㄼ'),
    ("ㄹㅅ", 'ㄽ'), ("ㄹㅌ", 'ㄾ'), ("ㄹㅍ", 'ㄿ'), ("ㄹㅎ", 'ㅀ'), ("ㅂㅅ", 'ㅄ'),
];
// Modern jamo as syllable parts, in Unicode composition order.
const CHOSEONG: &str = "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ";
const JUNGSEONG: &str = "ㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ";
const JONGSEONG: &str = "ㄱㄲㄳㄴㄵㄶㄷㄹㄺㄻㄼㄽㄾㄿㅀㅁㅂㅄㅅㅆㅇㅈㅊㅋㅌㅍㅎ";

fn compose_pair(a: char, b: char, table: &[(&str, char)]) -> Option<char> {
    table.iter().find(|(k, _)| { let mut it = k.chars(); it.next() == Some(a) && it.next() == Some(b) }).map(|(_, c)| *c)
}

/// Letters typed as compatibility jamo (what Korean keyboards produce) become
/// precomposed syllables; text that is already syllables is untouched (doc 31:
/// RS compares per code unit and never composes jamo).
/// Input-side Hangul composition (doc 31, 39 `jamo_combine`): compatibility
/// jamo become precomposed syllables; already-composed text is unchanged.
/// The RS compare itself never does this; the app applies it to the attempt
/// before grading so a learner typing jamo matches NFC answers.
pub fn hangul_jamo(s: &str) -> String {

    let chars: Vec<char> = s.nfc().collect();
    let is_c = |c: char| COMPAT_CONSONANTS.contains(c);
    let is_v = |c: char| COMPAT_VOWELS.contains(c);
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next_v = chars.get(i + 1).copied().is_some_and(is_v);
        if !(is_c(c) && CHOSEONG.contains(c) && next_v) {
            out.push(c);
            i += 1;
            continue;
        }
        // initial + vowel (+ second vowel making a compound)
        let mut v = chars[i + 1];
        let mut j = i + 2;
        if let Some(v2) = chars.get(j).copied().filter(|x| is_v(*x)) {
            if let Some(m) = compose_pair(v, v2, VOWEL_PAIRS) {
                v = m;
                j += 1;
            }
        }
        // optional final consonant(s): not when the next letter is a vowel (it starts the next syllable)
        let mut t: Option<char> = None;
        if let Some(c1) = chars.get(j).copied().filter(|x| is_c(*x) && JONGSEONG.contains(*x)) {
            let after1 = chars.get(j + 1).copied();
            if !after1.is_some_and(is_v) {
                t = Some(c1);
                j += 1;
                if let (Some(c2), Some(a2)) = (after1.filter(|x| is_c(*x)), chars.get(j + 1).copied()) {
                    if !is_v(a2) {
                        if let Some(m) = compose_pair(c1, c2, FINAL_PAIRS) {
                            t = Some(m);
                            j += 1;
                        }
                    }
                } else if let Some(c2) = after1.filter(|x| is_c(*x)) {
                    // cluster at the very end of the text
                    if let Some(m) = compose_pair(c1, c2, FINAL_PAIRS) {
                        t = Some(m);
                        j += 1;
                    }
                }
            }
        }
        let l = CHOSEONG.chars().position(|x| x == c);
        let vi = JUNGSEONG.chars().position(|x| x == v);
        let ti = t.and_then(|t| JONGSEONG.chars().position(|x| x == t));
        match (l, vi) {
            (Some(l), Some(vi)) => {
                let t_idx = ti.map(|x| x + 1).unwrap_or(0) as u32;
                let code = 0xAC00 + ((l as u32 * 21 + vi as u32) * 28) + t_idx;
                out.push(char::from_u32(code).unwrap_or(c));
                i = j;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Pinyin typed with tone numbers (`han4zi4`, `nv3`, `lu:4`) to tone marks
/// (`hànzì`, `nǚ`, `lǜ`). A run of letters before a digit 1-5 must be one
/// syllable (a single vowel group); anything else is left as typed.
fn pinyin_tone_numbers(s: &str) -> String {
    const VOWELS: &str = "aeiouüAEIOUÜ";
    fn mark(base: char, tone: u32) -> char {
        let table: &[(char, [char; 4])] = &[
            ('a', ['ā', 'á', 'ǎ', 'à']), ('e', ['ē', 'é', 'ě', 'è']), ('i', ['ī', 'í', 'ǐ', 'ì']),
            ('o', ['ō', 'ó', 'ǒ', 'ò']), ('u', ['ū', 'ú', 'ǔ', 'ù']), ('ü', ['ǖ', 'ǘ', 'ǚ', 'ǜ']),
            ('A', ['Ā', 'Á', 'Ǎ', 'À']), ('E', ['Ē', 'É', 'Ě', 'È']), ('I', ['Ī', 'Í', 'Ǐ', 'Ì']),
            ('O', ['Ō', 'Ó', 'Ǒ', 'Ò']), ('U', ['Ū', 'Ú', 'Ǔ', 'Ù']), ('Ü', ['Ǖ', 'Ǘ', 'Ǚ', 'Ǜ']),
        ];
        table.iter().find(|(b, _)| *b == base).map(|(_, m)| m[(tone - 1) as usize]).unwrap_or(base)
    }
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let is_letter = |c: char| c.is_ascii_alphabetic() || c == 'ü' || c == 'Ü' || c == ':';
        if !is_letter(chars[i]) {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && is_letter(chars[i]) {
            i += 1;
        }
        let run: String = chars[start..i].iter().collect();
        let digit = chars.get(i).and_then(|d| d.to_digit(10)).filter(|d| (0..=5).contains(d));
        let Some(d) = digit else {
            out.push_str(&run);
            continue;
        };
        // u: / v mean ü
        let letters: Vec<char> = {
            let mut v = Vec::new();
            let rc: Vec<char> = run.chars().collect();
            let mut k = 0;
            while k < rc.len() {
                if (rc[k] == 'u' || rc[k] == 'U') && rc.get(k + 1) == Some(&':') {
                    v.push(if rc[k] == 'u' { 'ü' } else { 'Ü' });
                    k += 2;
                } else if rc[k] == 'v' && start_is_pinyin_v(&rc, k) {
                    v.push('ü');
                    k += 1;
                } else if rc[k] == 'V' && start_is_pinyin_v(&rc, k) {
                    v.push('Ü');
                    k += 1;
                } else {
                    v.push(rc[k]);
                    k += 1;
                }
            }
            v
        };
        // one vowel group only
        let mut groups = 0;
        let mut prev_v = false;
        for c in &letters {
            let v = VOWELS.contains(*c);
            if v && !prev_v {
                groups += 1;
            }
            prev_v = v;
        }
        if groups != 1 || letters.iter().any(|c| *c == ':') {
            out.push_str(&run);
            continue; // not one syllable: stay as typed
        }
        i += 1; // the digit
        if d == 0 || d == 5 {
            out.extend(letters.iter());
            continue;
        }
        // placement: a or e; else the o of ou; else the last vowel
        let low: Vec<char> = letters.iter().map(|c| c.to_ascii_lowercase()).collect();
        let pos = low.iter().position(|c| *c == 'a' || *c == 'e')
            .or_else(|| low.windows(2).position(|w| w[0] == 'o' && w[1] == 'u'))
            .or_else(|| letters.iter().rposition(|c| VOWELS.contains(*c)));
        for (k, c) in letters.iter().enumerate() {
            out.push(if Some(k) == pos { mark(*c, d) } else { *c });
        }
    }
    out.nfc().collect()
}

/// `v` stands for ü only after n, l (and j q x y never take ü spelled with v): "nv3", "lv4", "lve4".
fn start_is_pinyin_v(run: &[char], at: usize) -> bool {
    at > 0 && matches!(run[at - 1].to_ascii_lowercase(), 'n' | 'l')
}

/// Apply one primitive. `ctx` carries the disc's declared tables and sets.
/// Returns None for unknown names or a primitive whose table the disc omits.
fn step(s: &str, prim: &str, ctx: &Ctx) -> Option<String> {
    let letters = ctx.letters.as_str();
    let prot = ctx.protect.as_str();
    Some(match prim {
        "nfc" | "precomposed" | "case(none)" | "iota_subscript_adscript" | "protect_letters" => s.to_string(),
        "case" | "case(simple)" => s.to_lowercase(),
        "strip_macron_breve" => strip_marks(s, prot, |c| matches!(c, '\u{0304}' | '\u{0306}')),
        "ligature_ae_oe" => s.replace('æ', "ae").replace('Æ', "Ae").replace('œ', "oe").replace('Œ', "Oe"),
        "j_to_i" => s.replace('j', "i").replace('J', "I"),
        "v_to_u" => s.replace('v', "u").replace('V', "U"),
        "strip_punct" => {
            let kept: String = s.chars().filter(|c| letters.contains(*c) || !is_punct(*c)).collect();
            kept.split_whitespace().collect::<Vec<_>>().join(" ")
        }
        "sigma_final_fold" => s.replace('ς', "σ"),
        "ignore_joiners" => ignore_joiners(s),
        "digit_unify" => digit_unify(s),
        "hangul_jamo" => hangul_jamo(s),
        "pinyin_tone_numbers" => pinyin_tone_numbers(s),
        "strip_breathing" => strip_marks(s, prot, |c| matches!(c, '\u{0313}' | '\u{0314}')),
        "strip_accent" => strip_marks(s, prot, |c| matches!(c, '\u{0301}' | '\u{0300}' | '\u{0342}' | '\u{0340}' | '\u{0341}')),
        "monotonic" => {
            // breathings and iota subscript go; any accent becomes the one acute (tonos).
            let mut out = String::new();
            for c in s.nfc() {
                if prot.contains(c) {
                    out.push(c);
                    continue;
                }
                for d in c.nfd() {
                    match d {
                        '\u{0313}' | '\u{0314}' | '\u{0345}' => {}
                        '\u{0300}' | '\u{0301}' | '\u{0340}' | '\u{0341}' | '\u{0342}' => {
                            if !out.ends_with('\u{0301}') {
                                out.push('\u{0301}');
                            }
                        }
                        _ => out.push(d),
                    }
                }
            }
            out.nfc().collect()
        }
        "elision_apostrophes" => s
            .chars()
            .map(|c| if matches!(c, '\'' | '\u{2018}' | '\u{02BC}' | '\u{1FBD}' | '\u{1FBF}') && !letters.contains(c) { '\u{2019}' } else { c })
            .collect(),
        "strip_all_marks" => strip_marks(s, prot, is_combining_mark),
        // Tone marks only; vowel-quality marks (breve, circumflex, horn) stay.
        "strip_tone_marks" => {
            if ctx.tone_marks.is_empty() {
                return None;
            }
            strip_marks(s, prot, |c| ctx.tone_marks.contains(c))
        }
        // Table-driven letter equivalences for letters with no decomposition.
        "explicit_map" => {
            if !ctx.has_map {
                return None;
            }
            apply_map(&s.nfc().collect::<String>(), &ctx.map)
        }
        // All marks off, then the table (never derived from decomposition).
        "strip_all_diacritics" => {
            let bare = strip_marks(s, prot, is_combining_mark);
            apply_map(&bare, &ctx.map)
        }
        p if p.starts_with("case(locale:") && p.ends_with(')') => return lower_locale(s, &p["case(locale:".len()..p.len() - 1]),
        _ => return None,
    })
}

/// Fold primitives named by the disc for `profile` (e.g. "strict", "loose").
pub fn primitives(runtime_profile: &Value, profile: &str) -> Vec<String> {
    runtime_profile
        .get("fold")
        .and_then(|f| f.get("profiles"))
        .and_then(|p| p.get(profile))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

/// Profile names in the order the disc lists them (the fold ladder).
pub fn profile_names(runtime_profile: &Value) -> Vec<String> {
    runtime_profile
        .get("fold")
        .and_then(|f| f.get("profiles"))
        .and_then(Value::as_object)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

fn fold(s: &str, prims: &[String], ctx: &Ctx, unknown: &mut Vec<String>, changed: &mut Vec<String>) -> String {
    let mut out = s.to_string();
    for p in prims {
        match step(&out, p, ctx) {
            Some(next) => {
                if next != out && !changed.contains(p) {
                    changed.push(p.clone());
                }
                out = next;
            }
            None => {
                if !unknown.contains(p) {
                    unknown.push(p.clone());
                }
            }
        }
    }
    out
}

/// Answer-side expansion (doc 28 §5.8): with `iota_subscript_adscript`, an
/// answer written with iota subscript also accepts the adscript spelling.
fn expand_answers(answers: &[String], prims: &[String]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = answers.iter().map(|a| (a.clone(), base(a))).collect();
    if prims.iter().any(|p| p == "iota_subscript_adscript") {
        for a in answers {
            let nfd: String = base(a).nfd().collect();
            if nfd.contains('\u{0345}') {
                let ad: String = nfd.replace('\u{0345}', "ι").nfc().collect();
                out.push((a.clone(), ad));
            }
        }
    }
    out
}

/// Check against one named profile.
pub fn check(answers: &[String], input: &str, runtime_profile: &Value, profile: &str) -> Verdict {
    let typed = base(input);
    let mut unknown = vec![];
    if typed.is_empty() {
        return Verdict { verdict: "incorrect".into(), matched: None, profile: profile.into(), folds: vec![], unknown_primitives: unknown };
    }
    for a in answers {
        if base(a) == typed {
            return Verdict { verdict: "correct".into(), matched: Some(a.clone()), profile: "exact".into(), folds: vec![], unknown_primitives: unknown };
        }
    }
    let prims = primitives(runtime_profile, profile);
    let ctx = Ctx::new(runtime_profile, &prims);
    for (orig, a) in expand_answers(answers, &prims) {
        let mut changed = vec![];
        let ft = fold(&typed, &prims, &ctx, &mut unknown, &mut changed);
        let fa = fold(&a, &prims, &ctx, &mut unknown, &mut changed);
        if !ft.is_empty() && ft == fa {
            // Name only the primitives the match needed: drop each one that
            // still matches without it (e.g. a final-sigma fold both sides shared).
            let mut needed = prims.clone();
            for p in changed.clone() {
                let trial: Vec<String> = needed.iter().filter(|x| **x != p).cloned().collect();
                let (mut u, mut c) = (vec![], vec![]);
                if fold(&typed, &trial, &ctx, &mut u, &mut c) == fold(&a, &trial, &ctx, &mut u, &mut c) {
                    needed = trial;
                    changed.retain(|x| *x != p);
                }
            }
            if a != base(&orig) {
                changed.insert(0, "iota_subscript_adscript".into());
            }
            return Verdict { verdict: "accepted".into(), matched: Some(orig), profile: profile.into(), folds: changed, unknown_primitives: unknown };
        }
    }
    Verdict { verdict: "incorrect".into(), matched: None, profile: profile.into(), folds: vec![], unknown_primitives: unknown }
}

/// Exact first, then each of the disc's fold profiles in order; the first
/// that matches decides. Profiles with no primitives are skipped.
pub fn check_ladder(answers: &[String], input: &str, runtime_profile: &Value) -> Verdict {
    let mut last = check(answers, input, runtime_profile, "strict");
    if last.verdict == "correct" {
        return last;
    }
    let mut unknown = last.unknown_primitives.clone();
    for name in profile_names(runtime_profile) {
        if primitives(runtime_profile, &name).is_empty() {
            continue;
        }
        let v = check(answers, input, runtime_profile, &name);
        for u in &v.unknown_primitives {
            if !unknown.contains(u) {
                unknown.push(u.clone());
            }
        }
        if v.verdict != "incorrect" {
            return Verdict { unknown_primitives: unknown, ..v };
        }
        last = v;
    }
    Verdict { verdict: "incorrect".into(), matched: None, profile: last.profile, folds: vec![], unknown_primitives: unknown }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn a(s: &str) -> Vec<String> {
        vec![s.to_string()]
    }

    #[test]
    fn rtl_joiners_and_digits_fold_only_when_the_profile_says_so() {
        let prof = json!({"fold": {"profiles": {"strict": [], "loose": ["ignore_joiners", "digit_unify"]}}});
        let ans = a("\u{0643}\u{062A}\u{0627}\u{0628}"); // كتاب
        let stretched = "\u{0643}\u{062A}\u{0640}\u{0640}\u{0627}\u{200D}\u{0628}";
        assert_eq!(check(&ans, stretched, &prof, "strict").verdict, "incorrect");
        let v = check(&ans, stretched, &prof, "loose");
        assert_eq!((v.verdict.as_str(), v.folds), ("accepted", vec!["ignore_joiners".to_string()]));
        // eastern Arabic-Indic digits
        let v = check(&a("2026"), "\u{0662}\u{0660}\u{0662}\u{0666}", &prof, "loose");
        assert_eq!(v.verdict, "accepted");
    }

    #[test]
    fn hangul_jamo_typed_as_compatibility_letters_compose() {
        let prof = json!({"fold": {"profiles": {"strict": [], "jamo": ["hangul_jamo"]}}});
        // 한국어: ㅎㅏㄴㄱㅜㄱㅇㅓ
        assert_eq!(check(&a("한국어"), "ㅎㅏㄴㄱㅜㄱㅇㅓ", &prof, "strict").verdict, "incorrect");
        let v = check(&a("한국어"), "ㅎㅏㄴㄱㅜㄱㅇㅓ", &prof, "jamo");
        assert_eq!((v.verdict.as_str(), v.folds), ("accepted", vec!["hangul_jamo".to_string()]));
        assert_eq!(hangul_jamo("ㅎㅏㄴㄱㅜㄱㅇㅓ"), "한국어");
        // compound vowel and final cluster, final consonant moving to the next syllable before a vowel
        assert_eq!(hangul_jamo("ㅇㅗㅏㄴ"), "완");
        assert_eq!(hangul_jamo("ㄷㅏㄹㄱ"), "닭");
        assert_eq!(hangul_jamo("ㅁㅏㄱㅓ"), "마거");
        assert_eq!(hangul_jamo("ㅁㅏㄱㅇㅓ"), "막어");
        assert_eq!(hangul_jamo("ㅇㅣㅆㅇㅓ"), "있어");
        // already-composed text and lone jamo are left alone
        assert_eq!(hangul_jamo("한국어 ㅋㅋ"), "한국어 ㅋㅋ");
        // decomposed conjoining jamo compose through NFC, so they match without any primitive
        assert_eq!(check(&a("한"), "\u{1112}\u{1161}\u{11AB}", &prof, "strict").verdict, "correct");
    }

    #[test]
    fn jamo_combine_on_the_attempt_makes_an_exact_match_without_a_fold_profile() {
        let prof = json!({"fold": {"profiles": {"strict": []}}});
        let typed = hangul_jamo("ㅎㅏㄴㄱㅜㄱㅇㅓㄱㅗㅏㅇㅏㄴㅈ");
        assert_eq!(typed, "한국어과앉");
        assert_eq!(check(&a("한국어과앉"), &typed, &prof, "strict").verdict, "correct");
        // without prior composition the RS compare still rejects jamo vs syllables
        assert_eq!(check(&a("과"), "ㄱㅗㅏ", &prof, "strict").verdict, "incorrect");
    }

    #[test]
    fn pinyin_tone_numbers_become_tone_marks() {
        assert_eq!(pinyin_tone_numbers("han4zi4"), "hànzì");
        assert_eq!(pinyin_tone_numbers("ni3 hao3"), "nǐ hǎo");
        assert_eq!(pinyin_tone_numbers("nv3 lu:4 lve4"), "nǚ lǜ lüè");
        assert_eq!(pinyin_tone_numbers("hui4 gou3 liu2"), "huì gǒu liú"); // ui, ou, iu: the later vowel / the o
        assert_eq!(pinyin_tone_numbers("ma5"), "ma");
        assert_eq!(pinyin_tone_numbers("Zhong1guo2"), "Zhōngguó");
        // more than one syllable before a digit: stay as typed (stricter)
        assert_eq!(pinyin_tone_numbers("hanzi4"), "hanzi4");
        // plain letters and digits that are not tones
        assert_eq!(pinyin_tone_numbers("room 7"), "room 7");
        let prof = json!({"fold": {"profiles": {"strict": [], "digits": ["pinyin_tone_numbers"]}}});
        assert_eq!(check(&a("hànzì"), "han4zi4", &prof, "strict").verdict, "incorrect");
        assert_eq!(check(&a("hànzì"), "han4zi4", &prof, "digits").verdict, "accepted");
    }

    #[test]
    fn bidi_marks_are_ignored() {
        let prof = json!({"fold": {"profiles": {"strict": []}}});
        assert_eq!(check(&a("\u{05DE}\u{05D9}\u{05DD}"), "\u{200F}\u{05DE}\u{05D9}\u{05DD}\u{200E}", &prof, "strict").verdict, "correct");
    }

    #[test]
    fn nfc_and_case_profiles() {
        let prof = json!({"fold": {"profiles": {"strict": [], "loose": ["case(simple)"], "odd": ["marks(all)"]}}});
        let ans = a("vīta");
        assert_eq!(check(&ans, "vi\u{0304}ta", &prof, "strict").verdict, "correct");
        assert_eq!(check(&ans, "Vīta", &prof, "strict").verdict, "incorrect");
        let v = check(&ans, "Vīta", &prof, "loose");
        assert_eq!((v.verdict.as_str(), v.folds.clone()), ("accepted", vec!["case(simple)".to_string()]));
        let v = check(&ans, "vita", &prof, "odd");
        assert_eq!(v.verdict, "incorrect");
        assert_eq!(v.unknown_primitives, vec!["marks(all)".to_string()]);
        assert_eq!(check(&ans, "  ", &prof, "loose").verdict, "incorrect");
    }

    #[test]
    fn case_none_keeps_case_letters_distinct() {
        let prof = json!({"fold": {"profiles": {"loose": ["case(none)"]}}});
        assert_eq!(check(&a("Qoq"), "qoq", &prof, "loose").verdict, "incorrect");
    }

    #[test]
    fn latin_ladder_names_the_fold() {
        let prof = json!({"fold": {"profiles": {
            "strict": [],
            "macron_optional": ["strip_macron_breve"],
            "latin_orthography": ["strip_macron_breve", "ligature_ae_oe", "j_to_i", "v_to_u"],
            "loose": ["case(simple)", "strip_macron_breve", "ligature_ae_oe", "j_to_i", "v_to_u", "strip_punct"]}}});
        let v = check_ladder(&a("vīta"), "vita", &prof);
        assert_eq!((v.verdict.as_str(), v.profile.as_str()), ("accepted", "macron_optional"));
        assert_eq!(v.folds, vec!["strip_macron_breve".to_string()]);
        let v = check_ladder(&a("caelum"), "cælum", &prof);
        assert_eq!(v.profile, "latin_orthography");
        let v = check_ladder(&a("Iūlius"), "julius!", &prof);
        assert_eq!(v.profile, "loose");
        assert!(v.folds.contains(&"j_to_i".to_string()) && v.folds.contains(&"strip_punct".to_string()));
        assert_eq!(check_ladder(&a("vīta"), "vīta", &prof).verdict, "correct");
        assert_eq!(check_ladder(&a("vīta"), "vota", &prof).verdict, "incorrect");
    }

    #[test]
    fn greek_ladder() {
        let prof = json!({"fold": {"profiles": {
            "strict": [],
            "sigma": ["sigma_final_fold"],
            "accent_optional": ["sigma_final_fold", "strip_accent", "iota_subscript_adscript"],
            "loose": ["case(simple)", "sigma_final_fold", "strip_all_marks", "strip_punct"]}}});
        assert_eq!(check_ladder(&a("λόγος"), "λόγοσ", &prof).profile, "sigma");
        let v = check_ladder(&a("βίος"), "βιος", &prof);
        assert_eq!((v.profile.as_str(), v.folds.clone()), ("accent_optional", vec!["strip_accent".to_string()]));
        let v = check_ladder(&a("ᾠδή"), "ὠιδή", &prof);
        assert_eq!(v.profile, "accent_optional");
        assert!(v.folds.contains(&"iota_subscript_adscript".to_string()));
        assert_eq!(check_ladder(&a("ἄνθρωπος"), "ΑΝΘΡΩΠΟΣ", &prof).profile, "loose");
        assert_eq!(step("ἄνθρωπος", "monotonic", &Ctx::default()).unwrap(), "άνθρωπος");
        assert_eq!(step("ᾠδῇ", "monotonic", &Ctx::default()).unwrap(), "ωδή");
    }

    #[test]
    fn letters_are_not_punctuation() {
        let prof = json!({"fold": {"letters": "'", "profiles": {"loose": ["strip_punct"]}}});
        assert_eq!(check_ladder(&a("Qapla'"), "Qapla'!", &prof).verdict, "accepted");
        assert_eq!(check_ladder(&a("Qapla'"), "Qapla", &prof).verdict, "incorrect");
    }

    fn vi() -> Value {
        json!({"fold": {
            "tone_marks": "\u{0300}\u{0301}\u{0309}\u{0303}\u{0323}",
            "explicit_map": {"đ": "d", "Đ": "D"},
            "profiles": {
                "strict": [],
                "tone_optional": ["strip_tone_marks"],
                "diacritics_optional": ["strip_all_diacritics"],
                "loose": ["case(simple)", "strip_all_diacritics", "strip_punct"]}}})
    }

    #[test]
    fn tone_marks_go_but_vowel_quality_stays() {
        let prof = vi();
        // ớ (horn + acute), ặ (breve + dot below), ế (circumflex + acute)
        let v = check_ladder(&a("mới"), "mo\u{031B}i", &prof);
        assert_eq!((v.verdict.as_str(), v.profile.as_str()), ("accepted", "tone_optional"));
        assert_eq!(v.folds, vec!["strip_tone_marks".to_string()]);
        assert_eq!(check_ladder(&a("mặt"), "măt", &prof).profile, "tone_optional");
        assert_eq!(check_ladder(&a("tiếng"), "tiêng", &prof).profile, "tone_optional");
        // dropping a vowel-quality mark is not a tone fold
        assert_eq!(check_ladder(&a("tiếng"), "tieng", &prof).profile, "diacritics_optional");
        assert_eq!(check_ladder(&a("mới"), "mơi", &prof).profile, "tone_optional");
        assert_eq!(check_ladder(&a("mới"), "moi", &prof).profile, "diacritics_optional");
    }

    #[test]
    fn explicit_map_covers_letters_without_a_decomposition() {
        let prof = vi();
        let v = check_ladder(&a("đường"), "duong", &prof);
        assert_eq!(v.profile, "diacritics_optional");
        assert!(v.folds.contains(&"strip_all_diacritics".to_string()));
        assert_eq!(check_ladder(&a("đường"), "uong", &prof).verdict, "incorrect");
        // a table of its own, as a named step
        let pl = json!({"fold": {"explicit_map": {"ł": "l", "Ł": "L"}, "profiles": {"strict": [], "ogonek": ["strip_all_marks", "explicit_map"]}}});
        let v = check_ladder(&a("łódź"), "lodz", &pl);
        assert_eq!((v.verdict.as_str(), v.profile.as_str()), ("accepted", "ogonek"));
        assert_eq!(v.folds, vec!["strip_all_marks".to_string(), "explicit_map".to_string()]);
        // without the table, strip_all_marks alone cannot turn ł into l
        let bare = json!({"fold": {"profiles": {"strict": [], "ogonek": ["strip_all_marks"]}}});
        assert_eq!(check_ladder(&a("łódź"), "lodz", &bare).verdict, "incorrect");
    }

    #[test]
    fn protected_letters_survive_mark_folds() {
        let with = json!({"fold": {"protect_letters": "йёї", "profiles": {"strict": [], "loose": ["protect_letters", "case(simple)", "strip_all_marks"]}}});
        let without = json!({"fold": {"profiles": {"strict": [], "loose": ["case(simple)", "strip_all_marks"]}}});
        // й is a letter: и for й must not pass, but stress marks still fold away
        assert_eq!(check_ladder(&a("мой"), "мои", &with).verdict, "incorrect");
        assert_eq!(check_ladder(&a("мой"), "мои", &without).verdict, "accepted");
        assert_eq!(check_ladder(&a("мо\u{0301}й"), "МОЙ", &with).verdict, "accepted");
        assert_eq!(check_ladder(&a("ёлка"), "елка", &with).verdict, "incorrect");
        // listing the primitive is what turns protection on for that profile
        let unlisted = json!({"fold": {"protect_letters": "й", "profiles": {"strict": [], "loose": ["strip_all_marks"]}}});
        assert_eq!(check_ladder(&a("мой"), "мои", &unlisted).verdict, "accepted");
        // ñ is a letter in Spanish: accents fold, ñ stays
        let es = json!({"fold": {"protect_letters": "ñ", "profiles": {"strict": [], "loose": ["protect_letters", "strip_all_marks"]}}});
        assert_eq!(check_ladder(&a("año"), "ano", &es).verdict, "incorrect");
        assert_eq!(check_ladder(&a("canción"), "cancion", &es).verdict, "accepted");
        assert_eq!(check_ladder(&a("mañana"), "manana", &es).verdict, "incorrect");
    }

    #[test]
    fn locale_case_rules_are_the_courses_not_the_platforms() {
        let tr = json!({"fold": {"profiles": {"strict": [], "loose": ["case(locale:tr)"]}}});
        assert_eq!(check_ladder(&a("ışık"), "IŞIK", &tr).verdict, "accepted");
        assert_eq!(check_ladder(&a("İstanbul"), "istanbul", &tr).verdict, "accepted");
        assert_eq!(check_ladder(&a("ışık"), "işik", &tr).verdict, "incorrect"); // ı and i stay different letters
        assert_eq!(check_ladder(&a("Istanbul"), "istanbul", &tr).verdict, "incorrect"); // I lowers to ı
        let tr_tag = json!({"fold": {"profiles": {"strict": [], "loose": ["case(locale:tr-TR)"]}}});
        assert_eq!(check_ladder(&a("ışık"), "IŞIK", &tr_tag).verdict, "accepted");
        let en = json!({"fold": {"profiles": {"strict": [], "loose": ["case(locale:en)"]}}});
        assert_eq!(check_ladder(&a("Istanbul"), "istanbul", &en).verdict, "accepted");
        // a locale we have no rule for is reported and skipped, never guessed
        let lt = json!({"fold": {"profiles": {"strict": [], "loose": ["case(locale:lt)"]}}});
        let v = check_ladder(&a("Vilnius"), "vilnius", &lt);
        assert_eq!(v.verdict, "incorrect");
        assert_eq!(v.unknown_primitives, vec!["case(locale:lt)".to_string()]);
    }

    #[test]
    fn a_primitive_without_its_table_is_skipped_and_reported() {
        let prof = json!({"fold": {"profiles": {"strict": [], "tone": ["strip_tone_marks"], "map": ["explicit_map"]}}});
        let v = check_ladder(&a("mới"), "mo\u{031B}i", &prof);
        assert_eq!(v.verdict, "incorrect");
        assert!(v.unknown_primitives.contains(&"strip_tone_marks".to_string()));
        assert!(v.unknown_primitives.contains(&"explicit_map".to_string()));
    }
}
