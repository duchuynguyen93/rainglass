//! Mô phỏng mặt nước 2D (phương trình sóng rời rạc) và kết xuất "kính nước" ra RGBA trên CPU.
//!
//! Thuần Rust, không phụ thuộc GPUI. Toạ độ vào/ra của mô phỏng là **px logic của thẻ**
//! (gốc ở góc trên trái thẻ); lưới mô phỏng có thể thô hơn nhiều so với ảnh kết xuất.

mod render;

pub use render::{DarkMask, Light, Rgba};

/// Dưới ngưỡng này coi như mặt nước đã lặng (dừng step/render).
pub const CALM_ENERGY: f32 = 1e-4;

/// Độ cao tối đa, chặn nổ số khi nhiều xung chồng nhau.
const MAX_HEIGHT: f32 = 4.0;
/// Giá trị nhỏ hơn mức này bị ép về 0: tránh số denormal và giúp năng lượng về đúng 0.
const FLOOR: f32 = 1e-6;

/// Thông số vật lý của mô phỏng.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    /// Hệ số nhân độ cao mỗi bước (tắt dần). < 1.
    pub damping: f32,
    /// Bình phương tốc độ sóng (ô/bước)². Ổn định khi <= 0.5.
    pub wave_c2: f32,
    /// Bước thời gian cố định (giây).
    pub fixed_dt: f32,
    /// Số bước tối đa mỗi lần gọi `step`; phần dư bị bỏ để không "xoắn ốc" khi khung chậm.
    pub max_steps: u32,
    /// Bán kính (px logic) của một xung `stroke`.
    pub stroke_radius: f32,
    /// Biên độ của một xung `stroke` ở tốc độ chuẩn.
    pub stroke_strength: f32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            damping: 0.99,
            wave_c2: 0.40,
            fixed_dt: 1.0 / 120.0,
            max_steps: 4,
            stroke_radius: 16.0,
            stroke_strength: 0.10,
        }
    }
}

/// Trường độ cao hai bộ đệm trong một thẻ bo góc, biên phản xạ theo mặt nạ thẻ.
pub struct Water {
    sw: usize,
    sh: usize,
    card_w: f32,
    card_h: f32,
    corner_radius: f32,
    params: Params,
    cur: Vec<f32>,
    prev: Vec<f32>,
    next: Vec<f32>,
    /// Ô nằm trong thẻ (đã thụt 1 ô nên viền lưới không bao giờ "inside").
    inside: Vec<bool>,
    acc: f32,
    /// Đệm cho `render`: [độ cao, dốc x, dốc y, laplacian] mỗi ô lưới.
    field: Vec<[f32; 4]>,
}

impl Water {
    /// `card_w/card_h/corner_radius` tính bằng px logic; `sim_w/sim_h` là số ô lưới.
    pub fn new(card_w: f32, card_h: f32, corner_radius: f32, sim_w: usize, sim_h: usize) -> Self {
        assert!(sim_w >= 4 && sim_h >= 4, "lưới mô phỏng quá nhỏ");
        let n = sim_w * sim_h;
        let mut inside = vec![false; n];
        let (hx, hy) = (sim_w as f32 / 2.0 - 1.0, sim_h as f32 / 2.0 - 1.0);
        let r = (corner_radius * sim_w as f32 / card_w).clamp(0.0, hx.min(hy));
        for j in 0..sim_h {
            for i in 0..sim_w {
                let d = render::rrect_sdf(
                    i as f32 + 0.5,
                    j as f32 + 0.5,
                    sim_w as f32 / 2.0,
                    sim_h as f32 / 2.0,
                    hx,
                    hy,
                    r,
                );
                inside[j * sim_w + i] = d < 0.0;
            }
        }
        Self {
            sw: sim_w,
            sh: sim_h,
            card_w,
            card_h,
            corner_radius,
            params: Params::default(),
            cur: vec![0.0; n],
            prev: vec![0.0; n],
            next: vec![0.0; n],
            inside,
            acc: 0.0,
            field: vec![[0.0; 4]; n],
        }
    }

    pub fn with_params(mut self, params: Params) -> Self {
        self.params = params;
        self
    }

    pub fn params(&self) -> &Params {
        &self.params
    }

    pub fn sim_size(&self) -> (usize, usize) {
        (self.sw, self.sh)
    }

    pub fn card_size(&self) -> (f32, f32) {
        (self.card_w, self.card_h)
    }

    pub fn corner_radius(&self) -> f32 {
        self.corner_radius
    }

    /// Độ cao tại ô (i, j). Dùng cho test và gỡ lỗi.
    pub fn height(&self, i: usize, j: usize) -> f32 {
        self.cur[j * self.sw + i]
    }

    pub fn is_inside(&self, i: usize, j: usize) -> bool {
        self.inside[j * self.sw + i]
    }

    /// Xung Gauss tại (x, y) px logic. `radius` là bán kính ảnh hưởng (px logic, ~3σ).
    pub fn disturb(&mut self, x: f32, y: f32, radius: f32, strength: f32) {
        let k = self.sw as f32 / self.card_w; // ô / px logic
        let (cx, cy, r) = (x * k, y * (self.sh as f32 / self.card_h), radius * k);
        if r <= 0.0 {
            return;
        }
        let sigma2 = (r / 3.0).powi(2);
        // Cắt theo khoảng cách tâm ô tới tâm xung (đối xứng), hộp bao chỉ để duyệt nhanh.
        let reach = r + 1.0;
        let i0 = (cx - reach - 1.0).floor().max(0.0) as usize;
        let i1 = ((cx + reach + 1.0).ceil().max(0.0) as usize).min(self.sw - 1);
        let j0 = (cy - reach - 1.0).floor().max(0.0) as usize;
        let j1 = ((cy + reach + 1.0).ceil().max(0.0) as usize).min(self.sh - 1);
        for j in j0..=j1 {
            for i in i0..=i1 {
                let idx = j * self.sw + i;
                if !self.inside[idx] {
                    continue;
                }
                let dx = i as f32 + 0.5 - cx;
                let dy = j as f32 + 0.5 - cy;
                if dx.abs() > reach || dy.abs() > reach {
                    continue;
                }
                let g = (-(dx * dx + dy * dy) / (2.0 * sigma2)).exp();
                self.cur[idx] = (self.cur[idx] + strength * g).clamp(-MAX_HEIGHT, MAX_HEIGHT);
            }
        }
    }

    /// Vệt con trỏ từ `p0` đến `p1` (px logic), `speed` là px/giây. Rải xung dọc đoạn;
    /// đoạn dài 0 vẫn rải một xung tại `p1`.
    pub fn stroke(&mut self, p0: (f32, f32), p1: (f32, f32), speed: f32) {
        let radius = self.params.stroke_radius;
        let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
        let len = dx.hypot(dy);
        let spacing = radius * 0.5;
        let n = ((len / spacing).ceil() as usize).max(1);
        // Chậm thì nhẹ, nhanh thì mạnh (có trần). Chia theo mật độ xung để tổng không phụ thuộc n.
        let speed_gain = (speed / 600.0).clamp(0.15, 1.5);
        let strength = self.params.stroke_strength * speed_gain * 0.5;
        for k in 1..=n {
            let t = k as f32 / n as f32;
            self.disturb(p0.0 + dx * t, p0.1 + dy * t, radius, strength);
        }
    }

    /// Cộng `dt` vào bộ tích luỹ rồi chạy tối đa `max_steps` bước cố định. Trả về số bước đã chạy.
    pub fn step(&mut self, dt: f32) -> u32 {
        self.acc += dt.max(0.0);
        let mut n = (self.acc / self.params.fixed_dt) as u32;
        if n > self.params.max_steps {
            n = self.params.max_steps;
            self.acc = 0.0;
        } else {
            self.acc -= n as f32 * self.params.fixed_dt;
        }
        for _ in 0..n {
            self.step_once();
        }
        n
    }

    fn step_once(&mut self) {
        let w = self.sw;
        let (c2, damp) = (self.params.wave_c2, self.params.damping);
        for j in 1..self.sh - 1 {
            let row = j * w;
            for k in row + 1..row + w - 1 {
                if !self.inside[k] {
                    self.next[k] = 0.0;
                    continue;
                }
                let c = self.cur[k];
                // Biên phản xạ: hàng xóm ngoài thẻ không đóng góp (Neumann).
                let mut lap = 0.0;
                for n in [k - 1, k + 1, k - w, k + w] {
                    if self.inside[n] {
                        lap += self.cur[n] - c;
                    }
                }
                let v = (2.0 * c - self.prev[k] + c2 * lap) * damp;
                self.next[k] = if v.abs() < FLOOR { 0.0 } else { v };
            }
        }
        // prev <- cur <- next <- (prev cũ, sẽ bị ghi đè).
        std::mem::swap(&mut self.prev, &mut self.cur);
        std::mem::swap(&mut self.cur, &mut self.next);
    }

    /// Năng lượng (thế + động) của trường. 0 khi lặng hẳn.
    pub fn energy(&self) -> f32 {
        let mut e = 0.0;
        for k in 0..self.cur.len() {
            let (c, v) = (self.cur[k], self.cur[k] - self.prev[k]);
            e += c * c + v * v;
        }
        e
    }

    pub fn is_calm(&self) -> bool {
        self.energy() < CALM_ENERGY
    }

    /// Về trạng thái phẳng.
    pub fn reset(&mut self) {
        self.cur.fill(0.0);
        self.prev.fill(0.0);
        self.next.fill(0.0);
        self.acc = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> Water {
        Water::new(400.0, 240.0, 24.0, 100, 60)
    }

    fn run(w: &mut Water, steps: usize) {
        for _ in 0..steps {
            w.step_once();
        }
    }

    #[test]
    fn energy_decays_without_input() {
        let mut w = card();
        w.disturb(200.0, 120.0, 30.0, 1.0);
        let e0 = w.energy();
        assert!(e0 > 1.0);
        run(&mut w, 2000);
        assert!(w.energy() < CALM_ENERGY, "energy = {}", w.energy());
        assert!(w.is_calm());
    }

    #[test]
    fn nothing_propagates_outside_mask() {
        let mut w = card();
        // Một xung đặt sát góc (ngoài mặt nạ) và một xung giữa thẻ.
        w.disturb(2.0, 2.0, 30.0, 1.0);
        w.disturb(200.0, 120.0, 40.0, 1.0);
        for _ in 0..300 {
            w.step_once();
            for j in 0..60 {
                for i in 0..100 {
                    if !w.is_inside(i, j) {
                        assert_eq!(w.height(i, j), 0.0, "ô ({i},{j}) ngoài mặt nạ");
                    }
                }
            }
        }
        // Mặt nạ thật sự có góc bị cắt và tâm nằm trong.
        assert!(!w.is_inside(0, 0));
        assert!(w.is_inside(50, 30));
    }

    #[test]
    fn disturbance_spreads_symmetrically() {
        let mut w = card();
        w.disturb(200.0, 120.0, 20.0, 1.0);
        run(&mut w, 60);
        let (sw, sh) = w.sim_size();
        let mut moved = 0;
        for j in 0..sh {
            for i in 0..sw {
                let a = w.height(i, j);
                let b = w.height(sw - 1 - i, j);
                let c = w.height(i, sh - 1 - j);
                assert!((a - b).abs() < 1e-4, "đối xứng x tại ({i},{j}): {a} vs {b}");
                assert!((a - c).abs() < 1e-4, "đối xứng y tại ({i},{j}): {a} vs {c}");
                if a.abs() > 1e-3 && (i as i32 - 50).abs() > 8 {
                    moved += 1;
                }
            }
        }
        assert!(moved > 20, "sóng phải lan ra xa tâm");
    }

    #[test]
    fn stroke_deposits_along_segment() {
        let mut w = card();
        w.stroke((60.0, 120.0), (340.0, 120.0), 800.0);
        let k = 100.0 / 400.0;
        let row = (120.0 * 60.0 / 240.0) as usize;
        for x in [100.0, 200.0, 300.0] {
            assert!(
                w.height((x * k) as usize, row) > 0.01,
                "thiếu xung tại x={x}"
            );
        }
        // Xa đoạn thẳng thì không có gì.
        assert_eq!(w.height(50, 5), 0.0);
        // Đoạn dài 0 vẫn rải một xung.
        let mut w2 = card();
        w2.stroke((200.0, 120.0), (200.0, 120.0), 500.0);
        assert!(w2.energy() > 0.0);
    }

    #[test]
    fn step_count_is_bounded() {
        let mut w = card();
        let p = *w.params();
        assert_eq!(w.step(0.0), 0);
        assert_eq!(w.step(p.fixed_dt * 0.5), 0);
        assert_eq!(w.step(p.fixed_dt * 0.6), 1); // phần dư được cộng dồn
        assert_eq!(w.step(10.0), p.max_steps);
        assert_eq!(w.step(-1.0), 0);
    }

    #[test]
    fn stays_finite_and_bounded_under_heavy_input() {
        let mut w = card();
        for i in 0..200 {
            w.stroke((20.0 + i as f32, 30.0), (380.0 - i as f32, 200.0), 2000.0);
            w.step(1.0 / 60.0);
        }
        for j in 0..60 {
            for i in 0..100 {
                let h = w.height(i, j);
                assert!(h.is_finite() && h.abs() <= MAX_HEIGHT * 3.0, "h = {h}");
            }
        }
    }
}
