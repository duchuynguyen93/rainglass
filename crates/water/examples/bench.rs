//! ms/khung của (bước mô phỏng + kết xuất) cho thẻ 960x600 ở scale 1.0/1.5/2.0, hai độ phân giải lưới.
//! Chạy: `cargo run -p water --example bench --release` (thêm `--features parallel` để thử rayon).

use std::time::Instant;
use water::{DarkMask, Light, Rgba, Water};

const CARD: (f32, f32) = (960.0, 600.0);
const FRAMES: usize = 120;
/// Máy dev thường bận (build song song): lặp lại và lấy lượt tốt nhất của mỗi cấu hình.
const RUNS: usize = 5;

fn main() {
    println!(
        "rayon: {}   {FRAMES} khung x {RUNS} lượt, lấy lượt có tổng ms nhỏ nhất",
        if cfg!(feature = "parallel") {
            "bật"
        } else {
            "tắt"
        }
    );
    println!(
        "{:>6} {:>11} {:>9} {:>9} {:>9} {:>9} {:>9}",
        "scale", "ảnh ra", "lưới", "sim ms", "render ms", "tổng ms", "p99 ms"
    );
    for scale in [1.0f32, 1.5, 2.0] {
        let (ow, oh) = ((CARD.0 * scale) as usize, (CARD.1 * scale) as usize);
        let bg = Rgba::from_fn(ow, oh, |x, y| {
            [
                (x * 255 / ow) as u8,
                (y * 255 / oh) as u8,
                ((x ^ y) & 255) as u8,
                255,
            ]
        });
        let mut out = vec![0u8; ow * oh * 4];
        for div in [4usize, 2] {
            let (sw, sh) = (CARD.0 as usize / div, CARD.1 as usize / div);
            let mut w = Water::new(CARD.0, CARD.1, 28.0, sw, sh);
            let light = Light {
                bgra_premul: true,
                ..Light::default()
            };
            let dark = DarkMask {
                width: 0.3,
                feather: 0.1,
            };
            // Khởi động để bộ nhớ đệm/CPU ổn định.
            for f in 0..60 {
                drive(&mut w, f);
                w.step(1.0 / 60.0);
                w.render(&bg, None, &dark, &light, &mut out);
            }
            let mut best: Option<(f64, f64, f64)> = None; // (sim, render, p99) ms/khung
            for run in 0..RUNS {
                let (mut sim, mut ren) = (0.0f64, 0.0f64);
                let mut totals = Vec::with_capacity(FRAMES);
                for f in 0..FRAMES {
                    let g = 60 + run * FRAMES + f;
                    let t0 = Instant::now();
                    drive(&mut w, g);
                    w.step(1.0 / 60.0);
                    let t1 = Instant::now();
                    w.render(&bg, None, &dark, &light, &mut out);
                    let t2 = Instant::now();
                    sim += (t1 - t0).as_secs_f64();
                    ren += (t2 - t1).as_secs_f64();
                    totals.push((t2 - t0).as_secs_f64() * 1000.0);
                }
                totals.sort_by(f64::total_cmp);
                let p99 = totals[totals.len() * 99 / 100];
                let cand = (
                    sim * 1000.0 / FRAMES as f64,
                    ren * 1000.0 / FRAMES as f64,
                    p99,
                );
                if best.is_none_or(|b| cand.0 + cand.1 < b.0 + b.1) {
                    best = Some(cand);
                }
            }
            let (sim, ren, p99) = best.unwrap();
            println!(
                "{:>6.1} {:>11} {:>9} {:>9.2} {:>9.2} {:>9.2} {:>9.2}",
                scale,
                format!("{ow}x{oh}"),
                format!("{sw}x{sh}"),
                sim,
                ren,
                sim + ren,
                p99
            );
            std::hint::black_box(&out);
        }
    }
}

/// Con trỏ quét đường cong + mưa 120 BPM, như app thật.
fn drive(w: &mut Water, f: usize) {
    let t = f as f32 / 60.0;
    let p = |t: f32| {
        (
            480.0 + 380.0 * (t * 1.7).sin(),
            300.0 + 220.0 * (t * 2.3).cos(),
        )
    };
    w.stroke(p(t - 1.0 / 60.0), p(t), 900.0);
    if f.is_multiple_of(30) {
        w.disturb(
            150.0 + (f * 97 % 700) as f32,
            100.0 + (f * 53 % 400) as f32,
            40.0,
            0.8,
        );
    }
}
