//! Cửa sổ spike P0: nền ao + thẻ kính nước. Chỉ đo hiệu năng, chưa có nhạc.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::*;
use water::{CALM_ENERGY, DarkMask, Light, Rgba, Water};

use crate::frame::{FrameSlot, make_image};
use crate::pond;

actions!(rainglass, [ToggleRain, CycleRenderScale, CycleSim, Quit]);

/// Thẻ cố định 960x600 px logic (cỡ dùng để đo cổng P0).
pub const CARD: (f32, f32) = (960.0, 600.0);
const CORNER: f32 = 28.0;
/// Hệ số độ phân giải kết xuất so với px thiết bị.
const RENDER_SCALES: [f32; 3] = [1.0, 0.75, 0.5];
/// Ước số lưới mô phỏng so với thẻ logic.
const SIM_DIVS: [usize; 2] = [4, 2];
/// 120 BPM.
const RAIN_PERIOD: Duration = Duration::from_millis(500);
const BG_IMAGE: (usize, usize) = (1600, 1000);

#[derive(Default)]
struct Stats {
    sim_ms: f32,
    render_ms: f32,
    /// Số khung có ảnh mới trong cửa sổ đo hiện tại và mốc bắt đầu.
    frames: u32,
    since: Option<Instant>,
    fps: f32,
    frame_ms: f32,
    last_frame: Option<Instant>,
}

pub struct Pond {
    focus: FocusHandle,
    slot: Rc<RefCell<FrameSlot>>,
    card_bounds: Rc<Cell<Bounds<Pixels>>>,
    bg_image: Arc<RenderImage>,
    water: Water,
    sim_idx: usize,
    scale_idx: usize,
    /// Nền dưới thẻ đã co về độ phân giải kết xuất, kèm khoá (w, h, viewport w, viewport h).
    card_bg: Option<((usize, usize, i32, i32), Rgba)>,
    pending_move: Option<(f32, f32)>,
    last_pos: Option<(f32, f32)>,
    last_move_at: Instant,
    rain_on: bool,
    next_drop: Instant,
    timer_armed: bool,
    rng: u32,
    last_tick: Option<Instant>,
    stats: Stats,
    /// Đo đạc (chỉ để kiểm cổng P0): `RAINGLASS_SYNTH_CURSOR=1` cho con trỏ ảo chạy vòng trong thẻ,
    /// `RAINGLASS_STATS=1` in số đo mỗi 0,5 s ra log.
    synth_cursor: Option<Instant>,
    log_stats: bool,
    /// Chứng minh phụ thuộc rainglass-audio (cờ `--audio-probe`); chưa phát nhạc ở P0.
    _audio: Option<Box<dyn rainglass_audio::AudioEngine>>,
}

fn new_water(sim_idx: usize) -> Water {
    let d = SIM_DIVS[sim_idx];
    Water::new(
        CARD.0,
        CARD.1,
        CORNER,
        CARD.0 as usize / d,
        CARD.1 as usize / d,
    )
}

impl Pond {
    pub fn new(audio: Option<Box<dyn rainglass_audio::AudioEngine>>, cx: &mut Context<Self>) -> Self {
        let bg = pond::window_rgba(BG_IMAGE.0, BG_IMAGE.1);
        let mut bgra = bg.data;
        for px in bgra.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }
        Self {
            focus: cx.focus_handle(),
            slot: Rc::default(),
            card_bounds: Rc::default(),
            bg_image: make_image(BG_IMAGE.0 as u32, BG_IMAGE.1 as u32, bgra),
            water: new_water(0),
            sim_idx: 0,
            scale_idx: 0,
            card_bg: None,
            pending_move: None,
            last_pos: None,
            last_move_at: Instant::now(),
            rain_on: true,
            next_drop: Instant::now(),
            timer_armed: false,
            rng: 0x2545_F491,
            last_tick: None,
            stats: Stats::default(),
            synth_cursor: std::env::var_os("RAINGLASS_SYNTH_CURSOR").map(|_| Instant::now()),
            log_stats: std::env::var_os("RAINGLASS_STATS").is_some(),
            _audio: audio,
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng as f32 / u32::MAX as f32
    }

    /// Nền dưới thẻ ở độ phân giải (w, h); dựng lại khi đổi cỡ ra hoặc cỡ cửa sổ.
    fn ensure_card_bg(&mut self, w: usize, h: usize, vp: Size<Pixels>) {
        let key = (
            w,
            h,
            f32::from(vp.width) as i32,
            f32::from(vp.height) as i32,
        );
        if self.card_bg.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let (vw, vh) = (f32::from(vp.width).max(1.0), f32::from(vp.height).max(1.0));
        let (x0, y0) = ((vw - CARD.0) / 2.0, (vh - CARD.1) / 2.0);
        let rect = (x0 / vw, y0 / vh, (x0 + CARD.0) / vw, (y0 + CARD.1) / vh);
        self.card_bg = Some((key, pond::card_rgba(w, h, rect)));
    }

    /// Một nhịp của vòng khung: gom con trỏ, rơi mưa, step + render nếu còn năng lượng hoặc có giọt.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = self
            .last_tick
            .map_or(1.0 / 60.0, |t| (now - t).as_secs_f32())
            .min(0.05);
        self.last_tick = Some(now);
        let mut poked = false;

        // Con trỏ ảo (đo đạc): quỹ đạo Lissajous trong thẻ, đi qua cả cột tối lẫn phần trong.
        if let Some(t0) = self.synth_cursor {
            let t = (now - t0).as_secs_f32();
            self.pending_move = Some((
                CARD.0 * (0.5 + 0.38 * (t * 0.9).sin()),
                CARD.1 * (0.5 + 0.36 * (t * 1.3).sin()),
            ));
        }

        // Con trỏ: nhiều WM_MOUSEMOVE trong một khung gộp thành một vệt từ vị trí cũ tới mới nhất.
        if let Some(p) = self.pending_move.take() {
            let gap = (now - self.last_move_at).as_secs_f32();
            let from = match self.last_pos {
                Some(l) if gap < 0.1 => l,
                _ => p,
            };
            let dist = (p.0 - from.0).hypot(p.1 - from.1);
            self.water.stroke(from, p, dist / gap.max(1.0 / 240.0));
            self.last_pos = Some(p);
            self.last_move_at = now;
            poked = true;
        }

        // Mưa giả 120 BPM.
        if self.rain_on && now >= self.next_drop {
            self.next_drop += RAIN_PERIOD;
            if self.next_drop < now {
                self.next_drop = now + RAIN_PERIOD;
            }
            let (rx, ry) = (self.rand(), self.rand());
            let strong = self.rand() > 0.75;
            let (x, y) = (80.0 + rx * (CARD.0 - 160.0), 80.0 + ry * (CARD.1 - 160.0));
            self.water.disturb(
                x,
                y,
                if strong { 52.0 } else { 36.0 },
                if strong { 1.1 } else { 0.8 },
            );
            poked = true;
        }

        let steps_possible = self.water.energy() >= CALM_ENERGY;
        if !(poked || steps_possible) {
            // Lặng và không có giọt sắp rơi: không step, không render, không ảnh mới.
            self.stats.last_frame = None;
            self.stats.since = None;
            if self.rain_on && !self.timer_armed {
                self.timer_armed = true;
                let wait = self.next_drop.saturating_duration_since(now);
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    let _ = this.update(cx, |p, cx| {
                        p.timer_armed = false;
                        cx.notify();
                    });
                })
                .detach();
            }
            return;
        }

        let t0 = Instant::now();
        let steps = self.water.step(dt);
        let t1 = Instant::now();
        if steps == 0 && !poked {
            // Khung hiển thị nhanh hơn bước cố định: chưa có gì mới để vẽ.
            window.request_animation_frame();
            return;
        }

        let scale = window.scale_factor() * RENDER_SCALES[self.scale_idx];
        let (ow, oh) = (
            (CARD.0 * scale).round() as usize,
            (CARD.1 * scale).round() as usize,
        );
        self.ensure_card_bg(ow, oh, window.viewport_size());
        let t2 = Instant::now();
        let mut out = vec![0u8; ow * oh * 4];
        let light = Light {
            bgra_premul: true,
            ..Light::default()
        };
        let dark = DarkMask {
            width: 0.30,
            feather: 0.10,
        };
        if let Some((_, bg)) = &self.card_bg {
            self.water.render(bg, None, &dark, &light, &mut out);
        }
        let t3 = Instant::now();
        self.slot
            .borrow_mut()
            .stage(make_image(ow as u32, oh as u32, out));

        let s = &mut self.stats;
        s.sim_ms = (t1 - t0).as_secs_f32() * 1000.0;
        s.render_ms = (t3 - t2).as_secs_f32() * 1000.0;
        if let Some(l) = s.last_frame {
            s.frame_ms = (t3 - l).as_secs_f32() * 1000.0;
        }
        s.last_frame = Some(t3);
        s.frames += 1;
        let since = *s.since.get_or_insert(t3);
        if (t3 - since).as_secs_f32() >= 0.5 {
            s.fps = s.frames as f32 / (t3 - since).as_secs_f32();
            s.frames = 0;
            s.since = Some(t3);
            if self.log_stats {
                let slot = self.slot.borrow();
                log::info!(
                    "stats fps={:.1} frame_ms={:.2} sim_ms={:.2} render_ms={:.2} upload_ms={:.2} live={} created={} dropped={} scale_idx={}",
                    s.fps, s.frame_ms, s.sim_ms, s.render_ms, slot.upload_ms, slot.live, slot.created, slot.dropped, self.scale_idx
                );
            }
        }
        window.request_animation_frame();
    }

    fn hud(&self) -> String {
        let s = &self.stats;
        let slot = self.slot.borrow();
        let state = if s.last_frame.is_some() {
            "active"
        } else {
            "idle"
        };
        format!(
            "{state}  fps {:.0}  frame {:.1} ms\nsim {:.2} ms  render {:.2} ms  upload {:.2} ms\n\
             images live {} (+1 bg)  created {}  dropped {}\n\
             render x{:.2}  sim 1/{}  rain {}\n\
             [R] rain  [T] render scale  [S] sim res",
            s.fps,
            s.frame_ms,
            s.sim_ms,
            s.render_ms,
            slot.upload_ms,
            slot.live,
            slot.created,
            slot.dropped,
            RENDER_SCALES[self.scale_idx],
            SIM_DIVS[self.sim_idx],
            if self.rain_on { "on 120 BPM" } else { "off" },
        )
    }
}

impl Render for Pond {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tick(window, cx);

        let bg_image = self.bg_image.clone();
        let slot = self.slot.clone();
        let card_bounds = self.card_bounds.clone();

        div()
            .key_context("Rainglass")
            .track_focus(&self.focus)
            .on_action(cx.listener(|s, _: &ToggleRain, _, cx| {
                s.rain_on = !s.rain_on;
                s.next_drop = Instant::now();
                cx.notify();
            }))
            .on_action(cx.listener(|s, _: &CycleRenderScale, _, cx| {
                s.scale_idx = (s.scale_idx + 1) % RENDER_SCALES.len();
                s.card_bg = None;
                s.pending_move = None;
                s.water.disturb(CARD.0 / 2.0, CARD.1 / 2.0, 40.0, 0.5);
                cx.notify();
            }))
            .on_action(cx.listener(|s, _: &CycleSim, _, cx| {
                s.sim_idx = (s.sim_idx + 1) % SIM_DIVS.len();
                s.water = new_water(s.sim_idx);
                s.water.disturb(CARD.0 / 2.0, CARD.1 / 2.0, 40.0, 0.5);
                cx.notify();
            }))
            .on_action(cx.listener(|_, _: &Quit, _, cx| cx.quit()))
            .size_full()
            .relative()
            .bg(rgb(0x061418))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let _ = window.paint_image(
                            bounds,
                            bounds,
                            Corners::default(),
                            bg_image,
                            0,
                            false,
                        );
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .relative()
                            .w(px(CARD.0))
                            .h(px(CARD.1))
                            .on_mouse_move(cx.listener(|s, ev: &MouseMoveEvent, _, cx| {
                                let o = s.card_bounds.get().origin;
                                s.pending_move = Some((
                                    f32::from(ev.position.x - o.x),
                                    f32::from(ev.position.y - o.y),
                                ));
                                cx.notify();
                            }))
                            .child(
                                canvas(
                                    move |bounds, _, _| card_bounds.set(bounds),
                                    move |bounds, _, window, _| {
                                        slot.borrow_mut().paint(bounds, window)
                                    },
                                )
                                .absolute()
                                .size_full(),
                            )
                            // Cột trái tối: chỗ dành cho điều khiển ở P1.
                            .child(
                                div()
                                    .absolute()
                                    .left(px(32.))
                                    .top(px(36.))
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .text_color(rgb(0xE9E4DA))
                                    .child(div().text_size(px(26.)).child("Rainglass"))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .text_color(rgb(0x9AA7A3))
                                            .child("P0 spike - water on a CPU-rendered glass card"),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(px(12.))
                    .top(px(8.))
                    .text_size(px(12.))
                    .text_color(rgb(0xF2EFE6))
                    .child(self.hud()),
            )
    }
}
