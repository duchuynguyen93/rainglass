//! Tempo bằng tự tương quan đường bao onset (60–200 BPM) + bộ dò nhịp quy hoạch động (Ellis 2007).

use crate::onset::{BANDS, Flux, parabolic};
use crate::{Band, Beat};

const MIN_BPM: f32 = 60.0;
const MAX_BPM: f32 = 200.0;
/// Tempo ưa thích để phân xử nhầm quãng tám (trọng số log-chuẩn quanh giá trị này).
const PRIOR_BPM: f32 = 110.0;
const PRIOR_OCTAVES: f32 = 0.8;
/// Độ cứng của phạt lệch chu kỳ trong DP.
const TIGHTNESS: f32 = 100.0;

/// (BPM, nhịp) hoặc `None` nếu không đủ dữ liệu để nói có nhịp.
pub(crate) fn track(fl: &Flux) -> Option<(f32, Vec<Beat>)> {
    let env = prepare(&fl.envelope());
    let period = estimate_period(&env, fl.hop)?;
    let frames = dp_track(&env, period);
    if frames.len() < 3 {
        return None;
    }

    // Tinh chỉnh từng nhịp về đỉnh gần nhất (±2 khung) + nội suy parabol.
    let mut beats: Vec<(f32, f32)> = frames
        .iter()
        .map(|&f| {
            let (lo, hi) = (f.saturating_sub(2), (f + 3).min(env.len()));
            let peak = (lo..hi)
                .max_by(|&a, &b| env[a].total_cmp(&env[b]))
                .unwrap_or(f);
            (parabolic(&env, peak), env[peak])
        })
        .collect();

    // Bỏ nhịp đầu/cuối rơi vào chỗ không còn onset (DP có thể kéo lưới qua đoạn lặng).
    let mut peaks: Vec<f32> = beats.iter().map(|b| b.1).collect();
    peaks.sort_by(f32::total_cmp);
    let med = peaks[peaks.len() / 2];
    let keep = |b: &(f32, f32)| b.1 >= 0.2 * med;
    while beats.last().is_some_and(|b| !keep(b)) {
        beats.pop();
    }
    let lead = beats.iter().position(keep).unwrap_or(beats.len());
    beats.drain(..lead);
    if beats.len() < 3 {
        return None;
    }

    let times: Vec<f32> = beats.iter().map(|b| fl.time(b.0)).collect();
    let bpm = bpm_from_beats(&times).unwrap_or(60.0 / (period * fl.hop));
    let max_peak = beats.iter().map(|b| b.1).fold(0.0, f32::max).max(1e-9);
    let downbeats = downbeat_phase(fl, &beats);
    let out = beats
        .iter()
        .enumerate()
        .map(|(i, b)| Beat {
            t: times[i],
            strength: (b.1 / max_peak).clamp(0.0, 1.0),
            downbeat: downbeats.is_some_and(|p| i % 4 == p),
        })
        .collect();
    Some((bpm, out))
}

/// Trung vị của (t[i+k]-t[i])/k với k = 8 (hoặc ít hơn): chịu được nhịp lạc và lượng tử hoá 10 ms.
fn bpm_from_beats(t: &[f32]) -> Option<f32> {
    let k = 8.min(t.len() - 1);
    if k == 0 {
        return None;
    }
    let mut iv: Vec<f32> = (0..t.len() - k)
        .map(|i| (t[i + k] - t[i]) / k as f32)
        .collect();
    iv.sort_by(f32::total_cmp);
    Some(60.0 / iv[iv.len() / 2])
}

/// Chọn pha 0..3 có tổng năng lượng dải thấp lớn nhất; cần >= 8 nhịp mới dám kết luận.
fn downbeat_phase(fl: &Flux, beats: &[(f32, f32)]) -> Option<usize> {
    if beats.len() < 8 {
        return None;
    }
    let low = &fl.bands[BANDS.iter().position(|b| b.0 == Band::Low).unwrap_or(0)];
    let mut sums = [0.0f32; 4];
    for (i, b) in beats.iter().enumerate() {
        let f = (b.0.round() as usize).min(low.len() - 1);
        let (lo, hi) = (f.saturating_sub(2), (f + 3).min(low.len()));
        sums[i % 4] += low[lo..hi].iter().copied().fold(0.0, f32::max);
    }
    // Pha 0 thắng khi hoà (track click đều) để nhịp đầu là phách 1.
    let mut best = 0;
    for p in 1..4 {
        if sums[p] > sums[best] * 1.05 {
            best = p;
        }
    }
    Some(best)
}

/// Bỏ thành phần chậm (trung bình cục bộ) và chuẩn hoá theo độ lệch chuẩn.
fn prepare(env: &[f32]) -> Vec<f32> {
    let n = env.len();
    let half = 50usize;
    let mut cum = vec![0.0f64; n + 1];
    for i in 0..n {
        cum[i + 1] = cum[i] + env[i] as f64;
    }
    let x: Vec<f32> = (0..n)
        .map(|t| {
            let (lo, hi) = (t.saturating_sub(half), (t + half + 1).min(n));
            let mean = ((cum[hi] - cum[lo]) / (hi - lo) as f64) as f32;
            (env[t] - mean).max(0.0)
        })
        .collect();
    let rms = (x.iter().map(|v| v * v).sum::<f32>() / n.max(1) as f32).sqrt();
    if rms < 1e-6 {
        return x;
    }
    x.iter().map(|v| v / rms).collect()
}

/// Chu kỳ (khung, thực) từ tự tương quan có ưu tiên tempo và cộng hoà âm.
fn estimate_period(env: &[f32], hop: f32) -> Option<f32> {
    let n = env.len();
    let lag_of = |bpm: f32| 60.0 / (bpm * hop);
    let (lo, hi) = (
        lag_of(MAX_BPM).floor() as usize,
        lag_of(MIN_BPM).ceil() as usize,
    );
    // Cần thấy ít nhất ~4 chu kỳ chậm nhất.
    if n < hi * 4 || env.iter().all(|&v| v == 0.0) {
        return None;
    }
    let max_lag = (hi * 4).min(n / 2);
    let mut ac = vec![0.0f32; max_lag + 2];
    for (lag, a) in ac.iter_mut().enumerate().skip(1) {
        if lag >= n {
            break;
        }
        let s: f32 = env[lag..].iter().zip(env).map(|(a, b)| a * b).sum();
        *a = s / (n - lag) as f32;
    }
    let mut best: Option<(f32, f32)> = None; // (điểm, lag)
    for lag in lo.max(2)..=hi.min(max_lag) {
        let bpm = 60.0 / (lag as f32 * hop);
        let prior = (-0.5 * ((bpm / PRIOR_BPM).log2() / PRIOR_OCTAVES).powi(2)).exp();
        let mut score = ac[lag];
        for (m, w) in [(2usize, 0.5f32), (4, 0.25)] {
            if lag * m <= max_lag {
                score += w * ac[lag * m];
            }
        }
        let score = score * prior;
        if best.is_none_or(|b| score > b.0) {
            best = Some((score, lag as f32));
        }
    }
    let (score, lag) = best?;
    if score <= 0.0 {
        return None;
    }
    Some(parabolic(&ac, lag as usize).max(2.0))
}

/// Quy hoạch động: tối đa hoá tổng độ mạnh onset trừ phạt lệch chu kỳ. Trả chỉ số khung của các nhịp.
fn dp_track(env: &[f32], period: f32) -> Vec<usize> {
    let n = env.len();
    let lo = (period * 0.5).round().max(1.0) as usize;
    let hi = (period * 2.0).round() as usize;
    let mut score = vec![0.0f32; n];
    let mut link = vec![usize::MAX; n];
    for t in 0..n {
        let mut best = 0.0f32; // chuỗi mới (không tiền nhiệm) có điểm 0
        let mut from = usize::MAX;
        for d in lo..=hi.min(t) {
            let tau = t - d;
            let s = score[tau] - TIGHTNESS * (d as f32 / period).ln().powi(2);
            if s > best {
                best = s;
                from = tau;
            }
        }
        score[t] = env[t] + best;
        link[t] = from;
    }
    // Kết thúc ở khung điểm cao nhất trong một chu kỳ dài cuối bài.
    let tail = n.saturating_sub(hi.max(1));
    let Some(mut t) = (tail..n).max_by(|&a, &b| score[a].total_cmp(&score[b])) else {
        return Vec::new();
    };
    let mut out = vec![t];
    while link[t] != usize::MAX {
        t = link[t];
        out.push(t);
    }
    out.reverse();
    out
}
