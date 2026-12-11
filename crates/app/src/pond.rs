//! Nền "ao" sinh bằng code (gradient + nhiễu + lá súng + vân sáng): không dính bản quyền ảnh.
//! Hàm thuần theo toạ độ chuẩn hoá (u, v) của cửa sổ nên cắt phần dưới thẻ ở độ phân giải bất kỳ.

use water::Rgba;

fn hash(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut h =
        (ix as u32).wrapping_mul(0x9E37_79B1) ^ (iy as u32).wrapping_mul(0x85EB_CA77) ^ seed;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h & 0xFFFF) as f32 / 65535.0
}

fn value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - ix as f32, y - iy as f32);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = hash(ix, iy, seed);
    let b = hash(ix + 1, iy, seed);
    let c = hash(ix, iy + 1, seed);
    let d = hash(ix + 1, iy + 1, seed);
    let top = a + (b - a) * sx;
    let bot = c + (d - c) * sx;
    top + (bot - top) * sy
}

fn fbm(x: f32, y: f32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut f) = (0.0, 0.5, 1.0);
    for o in 0..4 {
        sum += amp * value_noise(x * f, y * f, seed + o);
        amp *= 0.5;
        f *= 2.0;
    }
    sum
}

/// Màu tại (u, v) trong 0..1 của cửa sổ; tỉ lệ khung 1.6:1 được giả định khi đặt hoạ tiết.
pub fn pond(u: f32, v: f32) -> [u8; 3] {
    let (x, y) = (u * 1.6, v);
    // Nước sâu: xanh ngọc tối, sáng dần về phía trên-phải.
    let t = (0.55 * (1.0 - v) + 0.45 * u).clamp(0.0, 1.0);
    let mut c = [0.03 + 0.07 * t, 0.16 + 0.22 * t, 0.20 + 0.20 * t];

    // Vân sáng kiểu caustics: đường nơi nhiễu cắt các mức đều.
    let n = fbm(x * 5.0 + 3.1, y * 5.0 + 7.7, 11);
    let line = 1.0 - ((n * 9.0 * std::f32::consts::PI).sin()).abs();
    let glow = line.powi(8) * 0.22;
    for (k, ch) in c.iter_mut().enumerate() {
        *ch += glow * [0.55, 0.95, 0.85][k];
    }

    // Lá súng: các đĩa xanh có khuyết, bố trí theo hash.
    for i in 0..14 {
        let (cx, cy) = (hash(i, 1, 5) * 1.6, hash(i, 2, 5));
        let r = 0.035 + 0.05 * hash(i, 3, 5);
        let (dx, dy) = (x - cx, y - cy);
        let d = dx.hypot(dy);
        if d < r {
            let ang = dy.atan2(dx);
            let notch = (ang - hash(i, 4, 5) * std::f32::consts::TAU).cos() > 0.93 && d > r * 0.15;
            if !notch {
                let shade = 0.75 + 0.25 * fbm(x * 40.0, y * 40.0, 3);
                let rim = ((d / r - 0.82) * 12.0).clamp(0.0, 1.0);
                c = [
                    (0.10 + 0.10 * rim) * shade,
                    (0.34 + 0.12 * rim) * shade,
                    (0.16 + 0.04 * rim) * shade,
                ];
            }
        }
    }
    let grain = (fbm(x * 90.0, y * 90.0, 21) - 0.5) * 0.05;
    [
        ((c[0] + grain).clamp(0.0, 1.0) * 255.0) as u8,
        ((c[1] + grain).clamp(0.0, 1.0) * 255.0) as u8,
        ((c[2] + grain).clamp(0.0, 1.0) * 255.0) as u8,
    ]
}

/// Ảnh nền cả cửa sổ, RGBA.
pub fn window_rgba(w: usize, h: usize) -> Rgba {
    Rgba::from_fn(w, h, |x, y| {
        let p = pond((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
        [p[0], p[1], p[2], 255]
    })
}

/// Phần nền nằm dưới thẻ, ở đúng độ phân giải kết xuất (w x h). `rect` = (u0, v0, u1, v1) của
/// thẻ trong cửa sổ.
pub fn card_rgba(w: usize, h: usize, rect: (f32, f32, f32, f32)) -> Rgba {
    Rgba::from_fn(w, h, |x, y| {
        let u = rect.0 + (rect.2 - rect.0) * (x as f32 + 0.5) / w as f32;
        let v = rect.1 + (rect.3 - rect.1) * (y as f32 + 0.5) / h as f32;
        let p = pond(u, v);
        [p[0], p[1], p[2], 255]
    })
}
