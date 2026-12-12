//! Coarse pronunciation feedback: how close does a learner's recording sound to the
//! disc's model recording? Both are turned into mel-cepstral frames (16 kHz, 25 ms
//! window, 10 ms hop, per-utterance mean removal so level and microphone colour matter
//! less) and aligned with dynamic time warping, so speaking faster or slower is not
//! penalised. The result is a distance and a three-way label.
//!
//! This is deliberately rough. It compares the shape of the sound, not phonemes, a
//! child's voice against an adult model differs a lot, and it has only been tuned on
//! synthetic models. Hosts must show it as uncertain and never count it against the
//! learner. It knows nothing about any language.

use serde::Serialize;

const RATE: u32 = 16_000;
const WIN: usize = 400; // 25 ms
const HOP: usize = 160; // 10 ms
const NFFT: usize = 512;
const MELS: usize = 26;
const COEFFS: usize = 13; // c1..cK used, c0 dropped
/// Distance at or below which a recording counts as close, and above which as different.
/// Tuned on six synthetic model words (see `tests/speech_cal.rs`): the same word slowed, sped up,
/// shifted +-20 % in vocal tract, or squeezed through a telephone band scored 0.3 to 1.6; different
/// words scored 3.0 to 4.2. Human microphones are noisier, so they will often land between.
pub const CLOSE_BELOW: f64 = 2.1;
pub const FAR_ABOVE: f64 = 3.2;
/// Spectrum scale factors tried for the attempt (voices differ by up to about +-25 %).
const WARPS: [f64; 6] = [0.8, 0.88, 0.94, 1.07, 1.14, 1.25];
const MIN_VOICED_MS: f64 = 150.0;

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct SpeechScore {
    /// Mean per-frame cepstral distance along the best alignment (lower is closer).
    pub distance: f64,
    /// 1 for identical, falling towards 0.
    pub score: f64,
    /// `close`, `uncertain`, `far`, or `unclear` (too short or too quiet to judge).
    pub label: String,
    pub model_ms: u32,
    pub attempt_ms: u32,
}

fn resample(x: &[f32], from: f64) -> Vec<f32> {
    if (from - f64::from(RATE)).abs() < 1e-9 || x.is_empty() {
        return x.to_vec();
    }
    let ratio = from / f64::from(RATE);
    let n = (x.len() as f64 / ratio) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let p = i as f64 * ratio;
        let k = p as usize;
        let f = (p - k as f64) as f32;
        let a = x[k.min(x.len() - 1)];
        let b = x[(k + 1).min(x.len() - 1)];
        out.push(a + (b - a) * f);
    }
    out
}

fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f64::consts::PI / len as f64;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let nr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = nr;
            }
        }
        len <<= 1;
    }
}

fn mel(hz: f64) -> f64 {
    2595.0 * (1.0 + hz / 700.0).log10()
}
fn inv_mel(m: f64) -> f64 {
    700.0 * (10f64.powf(m / 2595.0) - 1.0)
}

fn filterbank() -> Vec<Vec<f64>> {
    let (lo, hi) = (mel(80.0), mel(4000.0));
    let pts: Vec<f64> = (0..MELS + 2).map(|i| inv_mel(lo + (hi - lo) * i as f64 / (MELS + 1) as f64)).collect();
    let bin = |hz: f64| hz / f64::from(RATE) * NFFT as f64;
    (0..MELS)
        .map(|m| {
            let (a, b, c) = (bin(pts[m]), bin(pts[m + 1]), bin(pts[m + 2]));
            (0..=NFFT / 2)
                .map(|k| {
                    let k = k as f64;
                    if k <= a || k >= c {
                        0.0
                    } else if k <= b {
                        (k - a) / (b - a)
                    } else {
                        (c - k) / (c - b)
                    }
                })
                .collect()
        })
        .collect()
}

/// Cepstral frames of the voiced part of the signal, and the voiced length in ms.
fn frames(x: &[f32], rate: f64) -> (Vec<[f64; COEFFS - 1]>, f64) {
    let mut s: Vec<f64> = resample(x, rate).iter().map(|v| f64::from(*v)).collect();
    // remove DC, pre-emphasis
    let mean = s.iter().sum::<f64>() / s.len().max(1) as f64;
    for v in &mut s {
        *v -= mean;
    }
    for i in (1..s.len()).rev() {
        s[i] -= 0.97 * s[i - 1];
    }
    if s.len() < WIN {
        return (vec![], 0.0);
    }
    let window: Vec<f64> = (0..WIN).map(|i| 0.54 - 0.46 * (2.0 * std::f64::consts::PI * i as f64 / (WIN - 1) as f64).cos()).collect();
    let fb = filterbank();
    let n = (s.len() - WIN) / HOP + 1;
    let mut energies = Vec::with_capacity(n);
    let mut logmels: Vec<[f64; MELS]> = Vec::with_capacity(n);
    for f in 0..n {
        let seg = &s[f * HOP..f * HOP + WIN];
        energies.push(seg.iter().map(|v| v * v).sum::<f64>() / WIN as f64);
        let mut re = vec![0.0; NFFT];
        let mut im = vec![0.0; NFFT];
        for i in 0..WIN {
            re[i] = seg[i] * window[i];
        }
        fft(&mut re, &mut im);
        let power: Vec<f64> = (0..=NFFT / 2).map(|k| re[k] * re[k] + im[k] * im[k]).collect();
        let mut lm = [0.0; MELS];
        for (m, filt) in fb.iter().enumerate() {
            lm[m] = (filt.iter().zip(&power).map(|(a, b)| a * b).sum::<f64>() + 1e-10).ln();
        }
        logmels.push(lm);
    }
    // voiced span: frames within 30 dB of the loudest, trimmed at both ends
    let peak = energies.iter().cloned().fold(0.0, f64::max);
    if peak < 1e-9 {
        return (vec![], 0.0);
    }
    let gate = peak * 1e-3;
    let first = energies.iter().position(|e| *e > gate);
    let last = energies.iter().rposition(|e| *e > gate);
    let (Some(first), Some(last)) = (first, last) else { return (vec![], 0.0) };
    let voiced_ms = (last - first + 1) as f64 * HOP as f64 / f64::from(RATE) * 1000.0;
    let mut out: Vec<[f64; COEFFS - 1]> = logmels[first..=last]
        .iter()
        .map(|lm| {
            let mut c = [0.0; COEFFS - 1];
            for (k, ck) in c.iter_mut().enumerate() {
                let k1 = (k + 1) as f64;
                *ck = lm.iter().enumerate().map(|(m, v)| v * (std::f64::consts::PI * k1 * (m as f64 + 0.5) / MELS as f64).cos()).sum::<f64>() / (MELS as f64 / 2.0).sqrt();
            }
            c
        })
        .collect();
    // per-utterance mean and variance normalisation
    for k in 0..COEFFS - 1 {
        let m = out.iter().map(|c| c[k]).sum::<f64>() / out.len() as f64;
        let var = out.iter().map(|c| (c[k] - m) * (c[k] - m)).sum::<f64>() / out.len() as f64;
        let sd = var.sqrt().max(1e-6);
        for c in &mut out {
            c[k] = (c[k] - m) / sd;
        }
    }
    (out, voiced_ms)
}

fn dtw(a: &[[f64; COEFFS - 1]], b: &[[f64; COEFFS - 1]]) -> f64 {
    let (n, m) = (a.len(), b.len());
    let d = |i: usize, j: usize| a[i].iter().zip(&b[j]).map(|(x, y)| (x - y) * (x - y)).sum::<f64>().sqrt();
    let inf = f64::INFINITY;
    let mut cost = vec![vec![inf; m]; n];
    let mut len = vec![vec![0u32; m]; n];
    // a wide Sakoe-Chiba band: utterances may differ in length by a factor of about 2.5
    let band = (n.max(m) as f64 * 0.5) as usize + n.abs_diff(m);
    for i in 0..n {
        let centre = (i as f64 * m as f64 / n as f64) as usize;
        let (lo, hi) = (centre.saturating_sub(band), (centre + band + 1).min(m));
        for j in lo..hi {
            let dij = d(i, j);
            let (mut best, mut bl) = (inf, 0);
            if i == 0 && j == 0 {
                best = 0.0;
            }
            for (pi, pj) in [(i.wrapping_sub(1), j), (i, j.wrapping_sub(1)), (i.wrapping_sub(1), j.wrapping_sub(1))] {
                if pi < n && pj < m && cost[pi][pj] < best {
                    best = cost[pi][pj];
                    bl = len[pi][pj];
                }
            }
            if best.is_finite() {
                cost[i][j] = best + dij;
                len[i][j] = bl + 1;
            }
        }
    }
    let l = len[n - 1][m - 1].max(1);
    cost[n - 1][m - 1] / f64::from(l)
}

/// Compare an attempt with the model recording (mono samples in -1..1).
pub fn score(model: &[f32], model_rate: u32, attempt: &[f32], attempt_rate: u32) -> SpeechScore {
    let (mf, mms) = frames(model, f64::from(model_rate));
    let (af, ams) = frames(attempt, f64::from(attempt_rate));
    let unclear = |d: f64| SpeechScore { distance: d, score: 0.0, label: "unclear".into(), model_ms: mms as u32, attempt_ms: ams as u32 };
    if mf.is_empty() || af.is_empty() || ams < MIN_VOICED_MS || mms < MIN_VOICED_MS {
        return unclear(f64::NAN);
    }
    // Another voice has other formant positions: also try the attempt with its spectrum
    // scaled by a few vocal-tract warp factors and keep the best alignment (like VTLN).
    let mut distance = dtw(&mf, &af);
    for w in WARPS {
        let (wf, _) = frames(attempt, f64::from(attempt_rate) * w);
        if !wf.is_empty() {
            distance = distance.min(dtw(&mf, &wf));
        }
    }
    let label = if distance <= CLOSE_BELOW {
        "close"
    } else if distance >= FAR_ABOVE {
        "far"
    } else {
        "uncertain"
    };
    SpeechScore { distance, score: (-distance / 4.0).exp(), label: label.into(), model_ms: mms as u32, attempt_ms: ams as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up "word": a few vowel-like segments (two formant-ish tones each), with vibrato.
    fn word(formants: &[(f64, f64)], seg_ms: f64, f0: f64, rate: u32) -> Vec<f32> {
        let seg = (seg_ms / 1000.0 * f64::from(rate)) as usize;
        let mut out = vec![];
        let mut phase = 0.0;
        for &(f1, f2) in formants {
            for i in 0..seg {
                let t = i as f64 / f64::from(rate);
                phase += 2.0 * std::f64::consts::PI * f0 * (1.0 + 0.01 * (t * 40.0).sin()) / f64::from(rate);
                // harmonics of f0 shaped towards the formants
                let mut v = 0.0;
                for h in 1..40 {
                    let hz = f0 * h as f64;
                    let g = (-((hz - f1) / 180.0).powi(2)).exp() + 0.6 * (-((hz - f2) / 300.0).powi(2)).exp();
                    v += g * (phase * h as f64).sin() / h as f64;
                }
                let env = (std::f64::consts::PI * i as f64 / seg as f64).sin().powf(0.3);
                out.push((v * env * 0.3) as f32);
            }
        }
        out
    }

    const A: [(f64, f64); 3] = [(800.0, 1200.0), (300.0, 2300.0), (500.0, 900.0)];
    const B: [(f64, f64); 3] = [(350.0, 2000.0), (700.0, 1100.0), (300.0, 800.0)];

    #[test]
    fn same_word_is_close_even_slower_at_another_rate_and_level() {
        let model = word(&A, 220.0, 120.0, 16_000);
        let slow = word(&A, 330.0, 120.0, 16_000);
        let quiet: Vec<f32> = word(&A, 250.0, 120.0, 44_100).iter().map(|v| v * 0.2).collect();
        for (name, att, rate) in [("same", &model, 16_000), ("slow", &slow, 16_000), ("quiet44k", &quiet, 44_100)] {
            let s = score(&model, 16_000, att, rate);
            assert_eq!(s.label, "close", "{name}: {s:?}");
        }
    }

    #[test]
    fn a_different_word_is_not_close() {
        let model = word(&A, 220.0, 120.0, 16_000);
        let other = word(&B, 220.0, 120.0, 16_000);
        let s = score(&model, 16_000, &other, 16_000);
        let same = score(&model, 16_000, &word(&A, 260.0, 120.0, 16_000), 16_000);
        assert_ne!(s.label, "close", "{s:?}");
        assert!(s.distance > same.distance * 1.8, "{s:?} vs {same:?}");
    }

    #[test]
    fn silence_and_blips_are_unclear_not_wrong() {
        let model = word(&A, 220.0, 120.0, 16_000);
        assert_eq!(score(&model, 16_000, &vec![0.0; 16_000], 16_000).label, "unclear");
        assert_eq!(score(&model, 16_000, &model[..800], 16_000).label, "unclear");
        assert_eq!(score(&[], 16_000, &model, 16_000).label, "unclear");
    }
}
