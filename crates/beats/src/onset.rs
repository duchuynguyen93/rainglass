//! STFT + spectral flux theo 3 dải + chọn đỉnh với ngưỡng thích nghi.

use realfft::RealFftPlanner;

use crate::{Band, Onset};

/// Bước nhảy khung: 10 ms.
const HOP_SECS: f32 = 0.010;
/// Phần cửa sổ STFT cộng vào nhãn thời gian: xung đột ngột đạt dốc cực đại khi nằm ở ~0.8 cửa sổ
/// (Hann + nén log), nên nhãn = đầu cửa sổ + 0.8 * N. Hiệu chỉnh bằng test track click.
const LATENCY_FRAC: f32 = 0.8;
/// Độ nén log: ln(1 + GAIN * |X|/(N/4)).
const LOG_GAIN: f32 = 1000.0;
/// Ngưỡng tuyệt đối (flux trung bình/bin): dưới mức này là nhiễu, giữ cho im lặng không ra onset.
const ABS_FLOOR: f32 = 0.05;
/// Ngưỡng thích nghi = trung bình cục bộ * hệ số này.
const THRESH_MULT: f32 = 1.5;
/// Nửa cửa sổ trung bình cục bộ (khung) và nửa cửa sổ cực đại cục bộ.
const LOCAL_HALF: usize = 50;
const PEAK_HALF: usize = 3;

pub(crate) const BANDS: [(Band, f32, f32); 3] = [
    (Band::Low, 30.0, 150.0),
    (Band::Mid, 150.0, 2000.0),
    (Band::High, 2000.0, 12000.0),
];

/// Spectral flux theo dải, một giá trị mỗi khung.
pub(crate) struct Flux {
    /// Giây mỗi khung.
    pub hop: f32,
    /// Độ trễ (giây) cộng vào chỉ số khung để ra thời gian sự kiện.
    pub offset: f32,
    /// `bands[b][frame]` theo thứ tự `BANDS`.
    pub bands: [Vec<f32>; 3],
}

impl Flux {
    pub fn frames(&self) -> usize {
        self.bands[0].len()
    }

    pub fn time(&self, frame: f32) -> f32 {
        frame * self.hop + self.offset
    }

    /// Đường bao onset tổng hợp dùng cho tempo.
    pub fn envelope(&self) -> Vec<f32> {
        (0..self.frames())
            .map(|t| self.bands.iter().map(|b| b[t]).sum())
            .collect()
    }
}

pub(crate) fn flux(mono: &[f32], sr: u32) -> Flux {
    let hop = ((sr as f32 * HOP_SECS).round() as usize).max(1);
    let n = ((sr as f32 * 0.0232) as usize).next_power_of_two().max(256);
    let frames = if mono.len() >= n {
        (mono.len() - n) / hop + 1
    } else {
        0
    };
    let mut bands = [vec![0.0; frames], vec![0.0; frames], vec![0.0; frames]];
    let out = Flux {
        hop: hop as f32 / sr as f32,
        offset: LATENCY_FRAC * n as f32 / sr as f32,
        bands: Default::default(),
    };
    if frames < 2 {
        return Flux { bands, ..out };
    }

    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    let mut input = fft.make_input_vec();
    let mut spec = fft.make_output_vec();
    let mut scratch = fft.make_scratch_vec();
    let window: Vec<f32> = (0..n)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos())
        .collect();
    let norm = LOG_GAIN / (n as f32 / 4.0);

    let bin_hz = sr as f32 / n as f32;
    let ranges: Vec<(usize, usize)> = BANDS
        .iter()
        .map(|&(_, lo, hi)| {
            let a = ((lo / bin_hz).ceil() as usize).max(1);
            let b = ((hi / bin_hz).ceil() as usize).min(n / 2);
            (a, b.max(a + 1))
        })
        .collect();

    let mut prev = vec![0.0f32; n / 2 + 1];
    let mut cur = vec![0.0f32; n / 2 + 1];
    for f in 0..frames {
        let s = &mono[f * hop..f * hop + n];
        for i in 0..n {
            input[i] = s[i] * window[i];
        }
        fft.process_with_scratch(&mut input, &mut spec, &mut scratch)
            .expect("kích thước FFT khớp");
        for (c, x) in cur.iter_mut().zip(&spec) {
            *c = (1.0 + x.norm() * norm).ln();
        }
        if f > 0 {
            for (b, &(a, z)) in ranges.iter().enumerate() {
                let sum: f32 = (a..z).map(|k| (cur[k] - prev[k]).max(0.0)).sum();
                bands[b][f] = sum / (z - a) as f32;
            }
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    Flux { bands, ..out }
}

/// Chọn đỉnh trong từng dải: lớn nhất cục bộ, vượt ngưỡng thích nghi và ngưỡng tuyệt đối.
pub(crate) fn pick_onsets(fl: &Flux) -> Vec<Onset> {
    let mut onsets = Vec::new();
    for (b, &(band, _, _)) in BANDS.iter().enumerate() {
        let x = &fl.bands[b];
        let n = x.len();
        // Tổng cộng dồn để lấy trung bình cục bộ O(1).
        let mut cum = vec![0.0f64; n + 1];
        for i in 0..n {
            cum[i + 1] = cum[i] + x[i] as f64;
        }
        for t in 0..n {
            let v = x[t];
            if v < ABS_FLOOR {
                continue;
            }
            let (lo, hi) = (t.saturating_sub(LOCAL_HALF), (t + LOCAL_HALF + 1).min(n));
            let mean = ((cum[hi] - cum[lo]) / (hi - lo) as f64) as f32;
            if v < mean * THRESH_MULT + ABS_FLOOR * 0.5 {
                continue;
            }
            let (plo, phi) = (t.saturating_sub(PEAK_HALF), (t + PEAK_HALF + 1).min(n));
            // Lớn nhất cục bộ; bằng nhau thì lấy khung đầu để không sinh đôi.
            if (plo..phi).any(|u| x[u] > v || (x[u] == v && u < t)) {
                continue;
            }
            onsets.push(Onset {
                t: fl.time(parabolic(x, t)),
                band,
                strength: v,
            });
        }
    }
    onsets.sort_by(|a, b| a.t.total_cmp(&b.t));
    onsets
}

/// Chỉ số khung (thực) sau nội suy parabol quanh đỉnh `t`.
pub(crate) fn parabolic(x: &[f32], t: usize) -> f32 {
    if t == 0 || t + 1 >= x.len() {
        return t as f32;
    }
    let (a, b, c) = (x[t - 1], x[t], x[t + 1]);
    let den = a - 2.0 * b + c;
    if den.abs() < 1e-9 {
        return t as f32;
    }
    t as f32 + (0.5 * (a - c) / den).clamp(-0.5, 0.5)
}
