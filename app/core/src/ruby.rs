//! Reading annotation (ruby, doc 31): pair a script's text with the reading another script of
//! the same course supplies for the same act. `chinese_ideographs`: one reading syllable per Han
//! character when the counts agree (pinyin `bēi zi` over `杯子`); anything else, or counts that do
//! not agree, gets one reading over the whole phrase. Never guesses a split.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Segment {
    pub base: String,
    /// The reading over `base`; empty for characters that carry none (kana, punctuation).
    pub rt: String,
}

fn is_han(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FA1F | 0x3005 | 0x3007)
}

pub fn segments(base: &str, reading: &str, kind: &str) -> Vec<Segment> {
    let reading = reading.trim();
    if base.is_empty() {
        return vec![];
    }
    if reading.is_empty() || reading == base {
        return vec![Segment { base: base.to_string(), rt: String::new() }];
    }
    if kind == "chinese_ideographs" {
        let syl: Vec<&str> = reading.split_whitespace().collect();
        let han = base.chars().filter(|c| is_han(*c)).count();
        if han > 0 && han == syl.len() {
            let mut out: Vec<Segment> = Vec::new();
            let mut it = syl.into_iter();
            let mut plain = String::new();
            for c in base.chars() {
                if is_han(c) {
                    if !plain.is_empty() {
                        out.push(Segment { base: std::mem::take(&mut plain), rt: String::new() });
                    }
                    out.push(Segment { base: c.to_string(), rt: it.next().unwrap_or("").to_string() });
                } else {
                    plain.push(c);
                }
            }
            if !plain.is_empty() {
                out.push(Segment { base: plain, rt: String::new() });
            }
            return out;
        }
    }
    vec![Segment { base: base.to_string(), rt: reading.to_string() }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(b: &str, r: &str) -> Segment {
        Segment { base: b.into(), rt: r.into() }
    }

    #[test]
    fn one_syllable_per_han_character_when_counts_agree() {
        assert_eq!(segments("杯子", "bēi zi", "chinese_ideographs"), vec![s("杯", "bēi"), s("子", "zi")]);
        assert_eq!(segments("我的书。", "wǒ de shū", "chinese_ideographs"), vec![s("我", "wǒ"), s("的", "de"), s("书", "shū"), s("。", "")]);
    }

    #[test]
    fn otherwise_one_reading_over_the_phrase() {
        assert_eq!(segments("星星", "xīngxing", "chinese_ideographs"), vec![s("星星", "xīngxing")]);
        assert_eq!(segments("食べる", "たべる", "specified_in_act_text"), vec![s("食べる", "たべる")]);
        assert_eq!(segments("abc", "", "chinese_ideographs"), vec![s("abc", "")]);
        assert!(segments("", "x", "chinese_ideographs").is_empty());
    }
}
