//! Ghi một khung kết xuất ra PNG để nhìn bằng mắt: `cargo run -p water --example preview --release -- out.png`.

use water::{DarkMask, Light, Rgba, Water};

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "preview.png".into());
    let (ow, oh) = (960usize, 600usize);
    let bg = Rgba::from_fn(ow, oh, |x, y| {
        let (fx, fy) = (x as f32 / ow as f32, y as f32 / oh as f32);
        let ring = ((x as f32 - 600.0).hypot(y as f32 - 300.0) / 18.0).sin() * 0.5 + 0.5;
        [
            (30.0 + 120.0 * fx + 50.0 * ring) as u8,
            (70.0 + 100.0 * fy + 40.0 * ring) as u8,
            (110.0 + 80.0 * (1.0 - fx)) as u8,
            255,
        ]
    });
    let mut w = Water::new(960.0, 600.0, 28.0, 240, 150);
    w.disturb(600.0, 300.0, 50.0, 1.0);
    w.stroke((300.0, 150.0), (700.0, 450.0), 900.0);
    for _ in 0..50 {
        w.step(1.0 / 120.0);
    }
    let mut out = vec![0u8; ow * oh * 4];
    w.render(
        &bg,
        None,
        &DarkMask {
            width: 0.3,
            feather: 0.1,
        },
        &Light::default(),
        &mut out,
    );
    image::save_buffer(&path, &out, ow as u32, oh as u32, image::ColorType::Rgba8).unwrap();
    println!("đã ghi {path}");
}
