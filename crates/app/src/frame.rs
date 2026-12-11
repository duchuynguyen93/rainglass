//! Vòng đời ảnh khung nước trong atlas của GPUI.
//!
//! Atlas KHÔNG tự dọn và `RenderImage` bất biến (mỗi ảnh một `ImageId` mới = một tile mới), nên:
//! - `stage` đặt ảnh mới tạo ở chỗ chờ (chưa vào atlas);
//! - `paint` vẽ ảnh chờ; khi `paint_image` thành công (ảnh mới đã nằm trong atlas) mới
//!   `drop_image` ảnh khung trước. Hai ảnh cùng sống chỉ trong khoảnh khắc đó;
//! - ảnh chờ bị thay trước khi kịp vẽ thì chưa từng vào atlas, chỉ cần bỏ `Arc`.

use std::sync::Arc;
use std::time::Instant;

use gpui_kit::{Bounds, Corners, Pixels, RenderImage, Window};
use smallvec::SmallVec;

#[derive(Default)]
pub struct FrameSlot {
    /// Đã tạo, chưa vẽ (chưa có trong atlas).
    staged: Option<Arc<RenderImage>>,
    /// Đang nằm trong atlas và đang hiển thị.
    shown: Option<Arc<RenderImage>>,
    /// Số ảnh khung nước đang sống (staged + shown).
    pub live: usize,
    pub created: u64,
    pub dropped: u64,
    /// Thời gian `paint_image` gần nhất (gồm tải texture lên atlas) tính bằng ms.
    pub upload_ms: f32,
}

/// Gói buffer BGRA (đã nhân alpha) thành ảnh GPUI. GPUI lưu `RenderImage` là `image::Frame`
/// kiểu RGBA nhưng nội dung là BGRA (xem `RenderImage` doc), nên không đổi kênh ở đây.
pub fn make_image(w: u32, h: u32, bgra: Vec<u8>) -> Arc<RenderImage> {
    let buf = image::RgbaImage::from_raw(w, h, bgra).expect("buffer w*h*4");
    Arc::new(RenderImage::new(SmallVec::from_elem(
        image::Frame::new(buf),
        1,
    )))
}

impl FrameSlot {
    pub fn stage(&mut self, img: Arc<RenderImage>) {
        if self.staged.replace(img).is_some() {
            // Ảnh chờ cũ chưa bao giờ vào atlas.
            self.live -= 1;
            self.dropped += 1;
        }
        self.live += 1;
        self.created += 1;
    }

    /// Gọi trong pha paint. Vẽ ảnh chờ (nếu có) rồi dọn ảnh cũ, không thì vẽ lại ảnh đang hiển thị.
    pub fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window) {
        if let Some(new) = self.staged.take() {
            let t0 = Instant::now();
            let ok = window
                .paint_image(bounds, bounds, Corners::default(), new.clone(), 0, false)
                .is_ok();
            self.upload_ms = t0.elapsed().as_secs_f32() * 1000.0;
            if ok {
                if let Some(old) = self.shown.replace(new) {
                    let _ = window.drop_image(old);
                    self.live -= 1;
                    self.dropped += 1;
                }
            } else {
                self.live -= 1;
                self.dropped += 1;
            }
        } else if let Some(img) = &self.shown {
            let _ = window.paint_image(bounds, bounds, Corners::default(), img.clone(), 0, false);
        }
    }
}
