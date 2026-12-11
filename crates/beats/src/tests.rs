//! Test bằng tín hiệu tổng hợp sinh ngay trong test.

use super::*;

const SR: u32 = 44_100;

/// Bộ sinh giả ngẫu nhiên xác định (xorshift) để test lặp lại được.
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn add_click(buf: &mut [f32], t: f32, amp: f32) {
    // Xung 2 kHz dài ~4 ms, tắt nhanh: băng rộng, giống tiếng click metronome.
    let start = (t * SR as f32) as usize;
    for i in 0..(0.004 * SR as f32) as usize {
        if let Some(s) = buf.get_mut(start + i) {
            let x = i as f32 / SR as f32;
            *s += amp * (2.0 * std::f32::consts::PI * 2000.0 * x).sin() * (-x * 900.0).exp();
        }
    }
}

fn click_track(bpm: f32, secs: f32, first: f32) -> (Vec<f32>, Vec<f32>) {
    let mut buf = vec![0.0; (secs * SR as f32) as usize];
    let step = 60.0 / bpm;
    let times: Vec<f32> = (0..)
        .map(|k| first + k as f32 * step)
        .take_while(|&t| t < secs - 0.1)
        .collect();
    for &t in &times {
        add_click(&mut buf, t, 0.8);
    }
    (buf, times)
}

fn check_click_track(bpm: f32) {
    let (buf, truth) = click_track(bpm, 20.0, 0.5);
    let a = analyze(&buf, SR);
    assert!((a.bpm - bpm).abs() <= 1.0, "bpm = {} (mong {bpm})", a.bpm);
    assert!(
        a.beats.len() >= truth.len() - 2,
        "beats {} vs {}",
        a.beats.len(),
        truth.len()
    );
    let mut worst = 0.0f32;
    for b in &a.beats {
        let d = truth
            .iter()
            .map(|t| (t - b.t).abs())
            .fold(f32::MAX, f32::min);
        worst = worst.max(d);
    }
    assert!(worst <= 0.015, "lệch tối đa {} ms", worst * 1000.0);
    // Mỗi click thật phải được một nhịp bao phủ.
    for t in &truth[1..truth.len() - 1] {
        let d = a
            .beats
            .iter()
            .map(|b| (t - b.t).abs())
            .fold(f32::MAX, f32::min);
        assert!(
            d <= 0.015,
            "click {t} s không có nhịp trong ±15 ms (gần nhất {} ms)",
            d * 1000.0
        );
    }
}

#[test]
fn click_track_120_bpm() {
    check_click_track(120.0);
}

#[test]
fn click_track_90_bpm() {
    check_click_track(90.0);
}

#[test]
fn click_track_has_downbeats_every_four() {
    let (buf, _) = click_track(120.0, 20.0, 0.5);
    let a = analyze(&buf, SR);
    let idx: Vec<usize> = a
        .beats
        .iter()
        .enumerate()
        .filter(|(_, b)| b.downbeat)
        .map(|(i, _)| i)
        .collect();
    assert!(idx.len() >= 3);
    assert!(idx.windows(2).all(|w| w[1] - w[0] == 4), "{idx:?}");
}

#[test]
fn silence_has_no_beats() {
    let buf = vec![0.0f32; SR as usize * 10];
    let a = analyze(&buf, SR);
    assert!(a.beats.is_empty());
    assert!(a.onsets.is_empty());
    assert_eq!(a.bpm, 0.0);
    // Tín hiệu quá ngắn cũng không hỏng.
    assert!(analyze(&[], SR).beats.is_empty());
    assert!(analyze(&[0.1; 100], SR).beats.is_empty());
}

#[test]
fn kick_and_hat_land_in_different_bands() {
    let secs = 12.0;
    let mut buf = vec![0.0f32; (secs * SR as f32) as usize];
    let mut rng = Rng(0x1234_5678);
    let (mut kicks, mut hats) = (Vec::new(), Vec::new());
    // Kick mỗi 0.5 s (120 BPM); hi-hat lệch nửa nhịp (chỉ hi-hat, không kick).
    let mut t = 0.5;
    while t < secs - 0.6 {
        let s = (t * SR as f32) as usize;
        for i in 0..(0.18 * SR as f32) as usize {
            let x = i as f32 / SR as f32;
            let f = 50.0 + 90.0 * (-x * 40.0).exp();
            buf[s + i] += 0.9 * (2.0 * std::f32::consts::PI * f * x).sin() * (-x * 18.0).exp();
        }
        kicks.push(t);
        let h = ((t + 0.25) * SR as f32) as usize;
        let mut prev = 0.0;
        for i in 0..(0.03 * SR as f32) as usize {
            let n = rng.next();
            // Sai phân bậc nhất: lọc thông cao thô, gần như không có năng lượng thấp.
            buf[h + i] += 0.5 * (n - prev) * (-(i as f32 / SR as f32) * 150.0).exp();
            prev = n;
        }
        hats.push(t + 0.25);
        t += 0.5;
    }
    let a = analyze(&buf, SR);
    let near = |band: Band, t: f32| {
        a.onsets
            .iter()
            .any(|o| o.band == band && (o.t - t).abs() <= 0.03)
    };
    let kick_low = kicks.iter().filter(|&&t| near(Band::Low, t)).count();
    let hat_high = hats.iter().filter(|&&t| near(Band::High, t)).count();
    let hat_low = hats.iter().filter(|&&t| near(Band::Low, t)).count();
    assert!(
        kick_low * 10 >= kicks.len() * 9,
        "kick -> Low: {kick_low}/{}",
        kicks.len()
    );
    assert!(
        hat_high * 10 >= hats.len() * 9,
        "hat -> High: {hat_high}/{}",
        hats.len()
    );
    assert!(
        hat_low * 10 <= hats.len(),
        "hat không được lọt vào Low: {hat_low}/{}",
        hats.len()
    );
    // Nhịp tổng hợp cũng ra đúng tempo (kick 120 BPM + hat 8 nốt -> 120 hoặc 240; chấp nhận 120).
    assert!((a.bpm - 120.0).abs() <= 1.5, "bpm = {}", a.bpm);
}

#[test]
fn decode_wav_roundtrip() {
    let dir = std::env::temp_dir().join(format!("beats-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("click.wav");
    let (buf, _) = click_track(100.0, 12.0, 0.4);
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: SR,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&path, spec).unwrap();
    for s in &buf {
        let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        w.write_sample(v).unwrap();
        w.write_sample(v).unwrap();
    }
    w.finalize().unwrap();
    let a = analyze_file(&path).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert!((a.bpm - 100.0).abs() <= 1.0, "bpm = {}", a.bpm);
    assert!((a.duration - 12.0).abs() < 0.05);
}
