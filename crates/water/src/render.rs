//! Kết xuất kính nước: khúc xạ ảnh nền theo độ dốc mặt nước, phản xạ gương (Blinn-Phong),
//! caustics giả, vùng tối "nước đen", viền bắt sáng và alpha bo góc.

use crate::Water;

/// Ảnh RGBA8 (alpha thẳng, không nhân trước).
#[derive(Clone)]
pub struct Rgba {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

impl Rgba {
    pub fn solid(w: usize, h: usize, px: [u8; 4]) -> Self {
        let mut data = Vec::with_capacity(w * h * 4);
        for _ in 0..w * h {
            data.extend_from_slice(&px);
        }
        Self { w, h, data }
    }

    pub fn from_fn(w: usize, h: usize, mut f: impl FnMut(usize, usize) -> [u8; 4]) -> Self {
        let mut data = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                data.extend_from_slice(&f(x, y));
            }
        }
        Self { w, h, data }
    }

    pub fn px(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * self.w + x) * 4;
        [
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        ]
    }

    /// Như `sample` nhưng chỉ RGB và dùng số nguyên 8.8: đường nóng của nền (alpha luôn 255).
    fn sample_rgb(&self, x: f32, y: f32) -> [f32; 3] {
        let fx = (x - 0.5).clamp(0.0, (self.w - 1) as f32);
        let fy = (y - 0.5).clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (fx as usize, fy as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let wx = ((fx - x0 as f32) * 256.0) as u32;
        let wy = ((fy - y0 as f32) * 256.0) as u32;
        let row0 = &self.data[y0 * self.w * 4..(y0 + 1) * self.w * 4];
        let row1 = &self.data[y1 * self.w * 4..(y1 + 1) * self.w * 4];
        let (a, b) = (&row0[x0 * 4..x0 * 4 + 3], &row0[x1 * 4..x1 * 4 + 3]);
        let (c, d) = (&row1[x0 * 4..x0 * 4 + 3], &row1[x1 * 4..x1 * 4 + 3]);
        let mut out = [0.0; 3];
        for i in 0..3 {
            let top = a[i] as u32 * (256 - wx) + b[i] as u32 * wx;
            let bot = c[i] as u32 * (256 - wx) + d[i] as u32 * wx;
            out[i] = ((top * (256 - wy) + bot * wy) >> 16) as f32;
        }
        out
    }

    /// Lấy mẫu song tuyến tại (x, y) theo px ảnh (tâm điểm ảnh ở +0.5), kẹp biên.
    fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        let fx = (x - 0.5).clamp(0.0, (self.w - 1) as f32);
        let fy = (y - 0.5).clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (fx as usize, fy as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let at = |x: usize, y: usize| {
            let i = (y * self.w + x) * 4;
            [
                self.data[i] as f32,
                self.data[i + 1] as f32,
                self.data[i + 2] as f32,
                self.data[i + 3] as f32,
            ]
        };
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        let mut out = [0.0; 4];
        for k in 0..4 {
            let top = a[k] + (b[k] - a[k]) * tx;
            let bot = c[k] + (d[k] - c[k]) * tx;
            out[k] = top + (bot - top) * ty;
        }
        out
    }
}

/// Vùng tối (cột điều khiển bên trái): `width` và `feather` là tỉ lệ chiều rộng thẻ.
/// Tối hẳn tới `width - feather`, mờ dần đến `width`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DarkMask {
    pub width: f32,
    pub feather: f32,
}

impl DarkMask {
    pub fn none() -> Self {
        Self {
            width: 0.0,
            feather: 0.0,
        }
    }

    /// Độ tối 0..1 tại u (0..1 theo chiều ngang thẻ).
    pub fn at(&self, u: f32) -> f32 {
        if self.width <= 0.0 {
            return 0.0;
        }
        1.0 - smoothstep(self.width - self.feather, self.width, u)
    }
}

/// Ánh sáng và kiểu kính.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    /// Hướng TỚI nguồn sáng (x phải, y xuống, z ra khỏi mặt). Không cần chuẩn hoá.
    pub dir: [f32; 3],
    /// Màu nắng (0..1), mặc định ấm.
    pub color: [f32; 3],
    /// Độ lệch lấy mẫu nền: px logic trên mỗi đơn vị độ dốc.
    pub refraction: f32,
    /// Độ nghiêng pháp tuyến cho phản xạ gương.
    pub normal_strength: f32,
    /// Bóng = 2^`shine_squarings` (luỹ thừa bằng bình phương liên tiếp, nhanh hơn `powf`).
    pub shine_squarings: u32,
    pub spec_strength: f32,
    /// Độ đậm caustics giả (theo laplacian của mặt nước).
    pub caustics: f32,
    /// Độ rộng viền kính (px logic) và độ sáng viền.
    pub edge_width: f32,
    pub edge_strength: f32,
    /// Màu "nước đen" (RGB 0..255) và mức hoà vào vùng tối.
    pub dark_tint: [f32; 3],
    pub dark_strength: f32,
    /// Vùng tối bắt sáng gương mạnh hơn.
    pub dark_spec_boost: f32,
    /// Xuất BGRA (gpui) thay vì RGBA, và nhân trước alpha.
    pub bgra_premul: bool,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            dir: [-0.5, -0.6, 0.62],
            color: [1.0, 0.86, 0.66],
            refraction: 220.0,
            normal_strength: 14.0,
            shine_squarings: 5,
            spec_strength: 1.1,
            caustics: 0.35,
            edge_width: 1.5,
            edge_strength: 0.55,
            dark_tint: [8.0, 10.0, 14.0],
            dark_strength: 0.8,
            dark_spec_boost: 1.8,
            bgra_premul: false,
        }
    }
}

pub(crate) fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Khoảng cách có dấu tới hình chữ nhật bo góc (âm = bên trong).
pub(crate) fn rrect_sdf(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// Pháp tuyến hướng ra ngoài (2D) của hình chữ nhật bo góc tại (px, py).
fn rrect_normal(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> (f32, f32) {
    let (sx, sy) = ((px - cx).signum(), (py - cy).signum());
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    if qx > 0.0 && qy > 0.0 {
        let l = qx.hypot(qy).max(1e-6);
        (sx * qx / l, sy * qy / l)
    } else if qx > qy {
        (sx, 0.0)
    } else {
        (0.0, sy)
    }
}

/// Phần tính sẵn theo cột ảnh ra: nội suy lưới mô phỏng, khoảng cách tới cạnh thẻ, độ tối.
struct Col {
    x0: usize,
    x1: usize,
    tx: f32,
    qx: f32,
    dark: f32,
}

/// Dưới ngưỡng này (độ dốc/px logic) mặt nước coi như phẳng khi tính gương/caustics.
const FLAT_SLOPE2: f32 = 1e-8;
/// Độ lệch lấy mẫu nền (px ảnh ra) bình phương: dưới mức này chép thẳng điểm ảnh nền (< 0.15 px).
const FLAT_OFFSET2: f32 = 0.0225;

struct Ctx<'a> {
    w: usize,
    h: usize,
    sw: usize,
    sh: usize,
    field: &'a [[f32; 4]],
    bg: &'a Rgba,
    ink: Option<&'a Rgba>,
    light: &'a Light,
    /// px kết xuất / px logic.
    scale: f32,
    radius_px: f32,
    edge_px: f32,
    cols: Vec<Col>,
    ldir: [f32; 3],
    half: [f32; 3],
    spec_base: f32,
}

impl Water {
    /// Kết xuất thẻ kính vào `out` (RGBA8, hoặc BGRA nhân-trước-alpha nếu `light.bgra_premul`).
    ///
    /// Kích thước ảnh ra = kích thước `bg`: `bg` là phần nền nằm dưới thẻ, ĐÃ co về đúng độ phân
    /// giải kết xuất (bộ gọi tự chọn độ phân giải theo ngân sách thời gian). `ink` (nếu có) cùng
    /// kích thước, alpha thẳng, bị khúc xạ mạnh hơn nền nên chữ méo theo sóng.
    pub fn render(
        &mut self,
        bg: &Rgba,
        ink: Option<&Rgba>,
        dark: &DarkMask,
        light: &Light,
        out: &mut [u8],
    ) {
        let (w, h) = (bg.w, bg.h);
        assert_eq!(out.len(), w * h * 4, "out phải là w*h*4 byte");
        assert_eq!(bg.data.len(), w * h * 4);
        if let Some(i) = ink {
            assert_eq!((i.w, i.h), (w, h), "ink phải cùng kích thước bg");
        }
        self.build_field();

        let scale = w as f32 / self.card_w;
        let l = normalize(light.dir);
        let half = normalize([l[0], l[1], l[2] + 1.0]);
        let radius_px = self.corner_radius * scale;
        let cols = (0..w)
            .map(|x| {
                let u = (x as f32 + 0.5) / w as f32;
                let fx = (u * self.sw as f32 - 0.5).clamp(0.0, (self.sw - 1) as f32);
                let x0 = fx as usize;
                Col {
                    x0,
                    x1: (x0 + 1).min(self.sw - 1),
                    tx: fx - x0 as f32,
                    qx: (x as f32 + 0.5 - w as f32 / 2.0).abs() - (w as f32 / 2.0 - radius_px),
                    dark: dark.at(u),
                }
            })
            .collect();
        let ctx = Ctx {
            w,
            h,
            sw: self.sw,
            sh: self.sh,
            field: &self.field,
            bg,
            ink,
            light,
            scale,
            radius_px,
            cols,
            edge_px: (light.edge_width * scale).max(1.0),
            ldir: l,
            half,
            spec_base: pow2n(half[2], light.shine_squarings),
        };

        #[cfg(feature = "parallel")]
        {
            use rayon::prelude::*;
            out.par_chunks_mut(w * 4)
                .enumerate()
                .for_each(|(y, row)| render_row(&ctx, y, row));
        }
        #[cfg(not(feature = "parallel"))]
        for (y, row) in out.chunks_mut(w * 4).enumerate() {
            render_row(&ctx, y, row);
        }
    }

    /// Độ cao, dốc (theo px logic) và laplacian cho mọi ô lưới.
    fn build_field(&mut self) {
        let (w, h) = (self.sw, self.sh);
        let (cpx, cpy) = (self.card_w / w as f32, self.card_h / h as f32);
        for j in 0..h {
            for i in 0..w {
                let k = j * w + i;
                let c = self.cur[k];
                // Hàng xóm ngoài thẻ lấy bằng chính ô này: độ dốc phẳng ở biên phản xạ.
                let at = |ni: usize, nj: usize| {
                    let n = nj * w + ni;
                    if self.inside[n] { self.cur[n] } else { c }
                };
                let (l, r) = (at(i.saturating_sub(1), j), at((i + 1).min(w - 1), j));
                let (u, d) = (at(i, j.saturating_sub(1)), at(i, (j + 1).min(h - 1)));
                self.field[k] = [
                    c,
                    (r - l) * 0.5 / cpx,
                    (d - u) * 0.5 / cpy,
                    l + r + u + d - 4.0 * c,
                ];
            }
        }
    }
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

fn pow2n(x: f32, squarings: u32) -> f32 {
    let mut v = x.max(0.0);
    for _ in 0..squarings {
        v *= v;
    }
    v
}

fn render_row(ctx: &Ctx, y: usize, row: &mut [u8]) {
    let (w, h) = (ctx.w as f32, ctx.h as f32);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let light = ctx.light;
    let py = y as f32 + 0.5;
    let qy = (py - cy).abs() - (cy - ctx.radius_px);
    // Hàng của lưới mô phỏng (nội suy dọc, dùng chung cho cả hàng).
    let fy = (py / h * ctx.sh as f32 - 0.5).clamp(0.0, (ctx.sh - 1) as f32);
    let (y0, ty) = (fy as usize, fy - fy.floor());
    let y1 = (y0 + 1).min(ctx.sh - 1);
    let (r0, r1) = (y0 * ctx.sw, y1 * ctx.sw);
    let edge_cut = ctx.edge_px + 0.5;
    let k = light.refraction * ctx.scale;
    let ns = light.normal_strength;

    for x in 0..ctx.w {
        let col = &ctx.cols[x];
        let px = x as f32 + 0.5;
        // SDF thẻ bo góc; chỉ vùng góc mới cần căn bậc hai.
        let sdf = if col.qx > 0.0 && qy > 0.0 {
            col.qx.hypot(qy) - ctx.radius_px
        } else {
            col.qx.max(qy) - ctx.radius_px
        };
        let depth = -sdf;
        let alpha = (depth + 0.5).clamp(0.0, 1.0);
        let o = &mut row[x * 4..x * 4 + 4];
        if alpha <= 0.0 {
            o.copy_from_slice(&[0, 0, 0, 0]);
            continue;
        }

        // Mẫu trường [dốc x, dốc y, laplacian] song tuyến với trọng số tính sẵn.
        let (a, b) = (&ctx.field[r0 + col.x0], &ctx.field[r0 + col.x1]);
        let (c, d) = (&ctx.field[r1 + col.x0], &ctx.field[r1 + col.x1]);
        let mut f = [0.0f32; 3];
        for (i, fi) in f.iter_mut().enumerate() {
            let top = a[i + 1] + (b[i + 1] - a[i + 1]) * col.tx;
            let bot = c[i + 1] + (d[i + 1] - c[i + 1]) * col.tx;
            *fi = top + (bot - top) * ty;
        }
        let [gx, gy, lap] = f;
        let slope2 = gx * gx + gy * gy;
        let dk = col.dark;
        let mut rgb: [f32; 3];
        let mut spec = 0.0;

        if slope2 * (k * k) < FLAT_OFFSET2
            && slope2 < FLAT_SLOPE2 * 100.0
            && lap.abs() < 1e-5
            && ctx.ink.is_none()
        {
            // Mặt nước phẳng ở điểm này: chép nền.
            let p = ctx.bg.px(x, y);
            rgb = [p[0] as f32, p[1] as f32, p[2] as f32];
        } else {
            let (ox, oy) = (-gx * k, -gy * k);
            rgb = ctx.bg.sample_rgb(px + ox, py + oy);
            if let Some(ink) = ctx.ink {
                let i = ink.sample(px + ox * 1.6, py + oy * 1.6);
                let a = i[3] / 255.0;
                for (c, v) in rgb.iter_mut().enumerate() {
                    *v += (i[c] - *v) * a;
                }
            }
            // Caustics giả: chỗ mặt nước lõm tụ sáng, chỗ lồi tối đi.
            let caustic = 1.0 + light.caustics * (-lap * 40.0).clamp(-0.6, 0.6);
            for c in &mut rgb {
                *c = (*c * caustic).clamp(0.0, 255.0);
            }
            if slope2 >= FLAT_SLOPE2 {
                let inv = (1.0 + slope2 * ns * ns).sqrt().recip();
                let ndh = (-gx * ns * ctx.half[0] - gy * ns * ctx.half[1] + ctx.half[2]) * inv;
                // Trừ phần của mặt phẳng để mặt lặng không có vệt sáng cố định.
                spec = (pow2n(ndh, light.shine_squarings) - ctx.spec_base).max(0.0)
                    * light.spec_strength
                    * (1.0 + dk * (light.dark_spec_boost - 1.0));
            }
        }

        // Vùng tối: hoà về nước đen bóng.
        if dk > 0.0 {
            let m = dk * light.dark_strength;
            for (c, v) in rgb.iter_mut().enumerate() {
                *v += (light.dark_tint[c] - *v) * m;
            }
        }
        if spec > 0.0 {
            for (c, v) in rgb.iter_mut().enumerate() {
                *v = (*v + spec * light.color[c] * 255.0).min(255.0);
            }
        }

        // Viền kính bắt sáng: sáng hơn ở cạnh hướng về nguồn sáng.
        if depth < edge_cut {
            let t = 1.0 - depth.max(0.0) / ctx.edge_px;
            let (nx, ny) = rrect_normal(px, py, cx, cy, cx, cy, ctx.radius_px);
            let ll = (ctx.ldir[0] * ctx.ldir[0] + ctx.ldir[1] * ctx.ldir[1])
                .sqrt()
                .max(1e-6);
            let facing = (nx * ctx.ldir[0] / ll + ny * ctx.ldir[1] / ll).max(0.0);
            let e = (t.max(0.0) * light.edge_strength * (0.35 + 0.65 * facing)).clamp(0.0, 1.0);
            for (c, v) in rgb.iter_mut().enumerate() {
                *v += (light.color[c] * 255.0 - *v) * e;
            }
        }

        let q = |v: f32| (v + 0.5) as u8;
        let (r8, g8, b8) = (q(rgb[0]), q(rgb[1]), q(rgb[2]));
        let a8 = q(alpha * 255.0);
        if light.bgra_premul {
            let pm = |c: u8| q(c as f32 * alpha);
            o.copy_from_slice(&[pm(b8), pm(g8), pm(r8), a8]);
        } else {
            o.copy_from_slice(&[r8, g8, b8, a8]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bg(w: usize, h: usize) -> Rgba {
        Rgba::from_fn(w, h, |x, y| {
            [(x * 255 / w) as u8, (y * 255 / h) as u8, 120, 255]
        })
    }

    fn water() -> Water {
        Water::new(400.0, 240.0, 24.0, 100, 60)
    }

    #[test]
    fn calm_render_equals_background_plus_edge() {
        let mut w = water();
        let b = bg(400, 240);
        let mut out = vec![0u8; 400 * 240 * 4];
        w.render(&b, None, &DarkMask::none(), &Light::default(), &mut out);
        let edge = (Light::default().edge_width.ceil() as usize) + 1;
        let mut brighter_edge = 0;
        for y in 0..240 {
            for x in 0..400 {
                let o = &out[(y * 400 + x) * 4..][..4];
                let p = b.px(x, y);
                let interior =
                    x >= edge + 24 && x < 400 - edge - 24 && y >= edge + 24 && y < 240 - edge - 24;
                let straight = x >= edge && x < 400 - edge && y >= edge && y < 240 - edge;
                if interior {
                    for c in 0..4 {
                        assert!((o[c] as i32 - p[c] as i32).abs() <= 1, "({x},{y}) c{c}");
                    }
                } else if straight && !(24..376).contains(&x) && !(24..216).contains(&y) {
                    // Vùng góc: không kiểm tra từng điểm.
                } else if y == 0 && x == 200 && o[0] > p[0] {
                    brighter_edge += 1;
                }
            }
        }
        assert_eq!(brighter_edge, 1, "viền phải sáng hơn nền");
        // Góc ngoài cùng trong suốt, tâm đục.
        assert_eq!(out[3], 0);
        assert_eq!(out[(120 * 400 + 200) * 4 + 3], 255);
    }

    #[test]
    fn render_is_deterministic() {
        let render_once = || {
            let mut w = water();
            w.disturb(150.0, 100.0, 30.0, 1.0);
            w.stroke((50.0, 50.0), (300.0, 180.0), 700.0);
            for _ in 0..40 {
                w.step_once();
            }
            let b = bg(320, 192);
            let mut out = vec![0u8; 320 * 192 * 4];
            w.render(
                &b,
                None,
                &DarkMask {
                    width: 0.3,
                    feather: 0.1,
                },
                &Light::default(),
                &mut out,
            );
            out
        };
        assert_eq!(render_once(), render_once());
    }

    #[test]
    fn waves_change_the_picture() {
        let mut w = water();
        let b = bg(400, 240);
        let mut calm = vec![0u8; 400 * 240 * 4];
        w.render(&b, None, &DarkMask::none(), &Light::default(), &mut calm);
        w.disturb(200.0, 120.0, 40.0, 1.0);
        for _ in 0..20 {
            w.step_once();
        }
        let mut wavy = vec![0u8; 400 * 240 * 4];
        w.render(&b, None, &DarkMask::none(), &Light::default(), &mut wavy);
        let diff = calm.iter().zip(&wavy).filter(|(a, b)| a != b).count();
        assert!(diff > 1000, "sóng phải làm đổi ảnh, diff = {diff}");
    }

    #[test]
    fn dark_mask_darkens_left_column() {
        let mut w = water();
        let b = Rgba::solid(400, 240, [200, 200, 200, 255]);
        let mut out = vec![0u8; 400 * 240 * 4];
        w.render(
            &b,
            None,
            &DarkMask {
                width: 0.3,
                feather: 0.1,
            },
            &Light::default(),
            &mut out,
        );
        let at = |x: usize| out[(120 * 400 + x) * 4];
        assert!(at(40) < 80, "cột trái phải tối: {}", at(40));
        assert!(at(300) >= 199, "bên phải giữ nguyên: {}", at(300));
    }

    #[test]
    fn bgra_output_swaps_channels() {
        let mut w = water();
        let b = Rgba::solid(100, 60, [10, 20, 30, 255]);
        let mut out = vec![0u8; 100 * 60 * 4];
        let l = Light {
            bgra_premul: true,
            edge_strength: 0.0,
            ..Light::default()
        };
        w.render(&b, None, &DarkMask::none(), &l, &mut out);
        assert_eq!(&out[(30 * 100 + 50) * 4..][..4], &[30, 20, 10, 255]);
    }
}
