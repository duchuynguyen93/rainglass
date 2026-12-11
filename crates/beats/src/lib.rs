//! Bắt nhịp offline: giải mã -> mono -> STFT -> spectral flux theo dải -> onset -> tempo -> lưới nhịp.
//!
//! Thuần Rust, chạy trên luồng nền; không đụng luồng âm thanh real-time.

mod decode;
mod onset;
mod tempo;

use std::path::Path;

pub use decode::decode_mono;

/// Dải tần của một onset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    /// ~30–150 Hz (trống bass).
    Low,
    /// ~150–2000 Hz.
    Mid,
    /// ~2–12 kHz (hi-hat, phụ âm).
    High,
}

/// Một sự kiện khởi âm trong một dải.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Onset {
    /// Giây từ đầu bài.
    pub t: f32,
    pub band: Band,
    /// Độ mạnh (spectral flux trung bình mỗi bin, đã nén log).
    pub strength: f32,
}

/// Một nhịp trong lưới nhịp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    /// Giây từ đầu bài.
    pub t: f32,
    /// 0..1, tương đối so với phần còn lại của bài.
    pub strength: f32,
    /// Phách 1 của ô nhịp (giả định 4/4, chọn pha theo năng lượng dải thấp).
    pub downbeat: bool,
}

/// Kết quả phân tích một bài.
#[derive(Debug, Clone, Default)]
pub struct Analysis {
    /// 0.0 khi không có nhịp.
    pub bpm: f32,
    pub beats: Vec<Beat>,
    pub onsets: Vec<Onset>,
    pub duration: f32,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("không mở được file: {0}")]
    Io(std::io::Error),
    #[error("không có luồng âm thanh")]
    NoAudioTrack,
    #[error("lỗi giải mã: {0}")]
    Symphonia(#[from] symphonia::core::errors::Error),
}

/// Giải mã và phân tích một file.
pub fn analyze_file(path: &Path) -> Result<Analysis, Error> {
    let (mono, sr) = decode_mono(path)?;
    Ok(analyze(&mono, sr))
}

/// Phân tích mẫu mono. Không có nhịp rõ ràng (im lặng, quá ngắn) thì `beats` rỗng và `bpm` = 0.
pub fn analyze(mono: &[f32], sample_rate: u32) -> Analysis {
    let duration = mono.len() as f32 / sample_rate as f32;
    let fl = onset::flux(mono, sample_rate);
    let onsets = onset::pick_onsets(&fl);
    let mut out = Analysis {
        duration,
        onsets,
        ..Analysis::default()
    };
    if out.onsets.len() < 4 {
        return out;
    }
    if let Some((bpm, beats)) = tempo::track(&fl) {
        out.bpm = bpm;
        out.beats = beats;
    }
    out
}

#[cfg(test)]
mod tests;
