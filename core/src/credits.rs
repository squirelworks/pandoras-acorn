//! The credits of one course, gathered from the disc only: who or what made the audio
//! (every take records its own source, voice and licence), the fonts, and the review
//! status. The licence texts themselves are files in the disc (`Disc.licences`).

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct AudioCredit {
    /// `synthetic` or `human`.
    pub source: String,
    /// Voice engine and voice name for synthetic takes, speaker name for human ones.
    pub engine: String,
    pub voice: String,
    pub licence: String,
    pub attribution: String,
    pub takes: usize,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct FontCredit {
    pub family: String,
    pub licence_file: String,
    pub scripts: Vec<String>,
}

#[derive(Serialize, Debug, Clone, PartialEq, Default)]
pub struct Credits {
    pub audio: Vec<AudioCredit>,
    pub speakers: Vec<(String, String)>,
    pub fonts: Vec<FontCredit>,
    /// Voice engine named by the course (`course.tts`), with its coverage.
    pub tts_backend: String,
    pub tts_voice: String,
    pub tts_coverage: Option<f64>,
    pub tts_reason: String,
    pub g2p: String,
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

pub fn credits(course: &Value, profile: &Value) -> Credits {
    let c = course.get("course").cloned().unwrap_or(Value::Null);
    let tts = c.get("tts").cloned().unwrap_or(Value::Null);
    let mut audio: BTreeMap<(String, String, String, String, String), usize> = BTreeMap::new();
    let units = course.get("units").and_then(Value::as_array).into_iter().flatten();
    for u in units {
        for l in u.get("lessons").and_then(Value::as_array).into_iter().flatten() {
            for a in l.get("activities").and_then(Value::as_array).into_iter().flatten() {
                for st in a.get("steps").and_then(Value::as_array).into_iter().flatten() {
                    for act in st.get("acts").and_then(Value::as_array).into_iter().flatten() {
                        for take in act.get("audio").and_then(Value::as_array).into_iter().flatten() {
                            if take.get("file").and_then(Value::as_str).is_none() {
                                continue;
                            }
                            let synth = take.get("synth").cloned().unwrap_or(Value::Null);
                            let source = s(take, "source");
                            let (engine, voice) = if source == "synthetic" { (s(&synth, "backend"), s(&synth, "voice")) } else { (String::new(), s(take, "speaker")) };
                            let licence = [s(take, "licence"), s(&synth, "licence")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
                            *audio.entry((source, engine, voice, licence, s(take, "attribution"))).or_default() += 1;
                        }
                    }
                }
            }
        }
    }
    Credits {
        audio: audio
            .into_iter()
            .map(|((source, engine, voice, licence, attribution), takes)| AudioCredit { source, engine, voice, licence, attribution, takes })
            .collect(),
        speakers: course.get("speakers").and_then(Value::as_array).into_iter().flatten().map(|x| (s(x, "id"), s(x, "name"))).collect(),
        fonts: profile
            .get("font_chain")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|f| FontCredit {
                family: s(f, "family"),
                licence_file: s(f, "licence"),
                scripts: f.get("scripts").and_then(Value::as_array).into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect(),
            })
            .collect(),
        tts_backend: s(&tts, "backend"),
        tts_voice: s(&tts, "voice"),
        tts_coverage: tts.get("coverage").and_then(Value::as_f64),
        tts_reason: s(&tts, "reason"),
        g2p: s(&c, "g2p"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn audio_is_grouped_by_source_voice_and_licence() {
        let take = |src: &str, voice: &str| json!({"file": "m/x.opus", "source": src, "speaker": "lector", "synth": {"backend": "kokoro", "voice": voice, "licence": "Apache-2.0"}});
        let course = json!({"course": {"tts": {"backend": "kokoro", "voice": "v1", "coverage": 1.0, "reason": ""}, "g2p": "latin"},
            "speakers": [{"id": "lector", "name": "L"}],
            "units": [{"lessons": [{"activities": [{"steps": [{"acts": [
                {"audio": [take("synthetic", "v1")]}, {"audio": [take("synthetic", "v1"), {"file": "m/h.opus", "source": "human", "speaker": "Ann", "licence": "CC BY 4.0", "attribution": "Ann"}]},
                {"audio": [{"source": "synthetic"}]}]}]}]}]}]});
        let profile = json!({"font_chain": [{"family": "F", "licence": "licences/OFL.txt", "scripts": ["greek"]}]});
        let c = credits(&course, &profile);
        assert_eq!(c.audio.len(), 2);
        let syn = c.audio.iter().find(|a| a.source == "synthetic").unwrap();
        assert_eq!((syn.engine.as_str(), syn.voice.as_str(), syn.licence.as_str(), syn.takes), ("kokoro", "v1", "Apache-2.0", 2));
        let hum = c.audio.iter().find(|a| a.source == "human").unwrap();
        assert_eq!((hum.voice.as_str(), hum.attribution.as_str(), hum.takes), ("Ann", "Ann", 1));
        assert_eq!(c.fonts[0].family, "F");
        assert_eq!((c.tts_backend.as_str(), c.tts_coverage), ("kokoro", Some(1.0)));
        assert_eq!(c.speakers[0].1, "L");
    }
}
