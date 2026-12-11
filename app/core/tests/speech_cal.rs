//! Calibration of the speech score against real synthetic model recordings
//! (raw f32le 16 kHz files in /tmp/cal, made with ffmpeg: decode a disc's opus to 16 kHz wav first, then
//! derive `slow` (atempo=0.8), `fast` (atempo=1.3), `pitch` (asetrate=19200,aresample=16000,atempo=0.833),
//! `low` (asetrate=12800,...,atempo=1.25), `tel` (lowpass/highpass/volume)). Ignored by default; run with
//! `cargo test --test speech_cal -- --ignored --nocapture`.
use acorn_core::speech::score;
use std::fs;

fn load(p: &str) -> Vec<f32> {
    fs::read(p).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}

#[test]
#[ignore]
fn print_matrix() {
    let mut words: Vec<String> = fs::read_dir("/tmp/cal").unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".raw") && n.matches('.').count() == 1).map(|n| n[..6].to_string()).collect();
    words.sort();
    for w in &words {
        let m = load(&format!("/tmp/cal/{w}.raw"));
        let mut line = format!("{w}:");
        for v in ["slow", "fast", "pitch", "tel", "low"] {
            let s = score(&m, 16000, &load(&format!("/tmp/cal/{w}.{v}.raw")), 16000);
            line += &format!(" {v}={:.2}", s.distance);
        }
        line += " | other:";
        for o in &words {
            if o != w {
                let s = score(&m, 16000, &load(&format!("/tmp/cal/{o}.raw")), 16000);
                line += &format!(" {:.2}", s.distance);
            }
        }
        println!("{line}");
    }
}
