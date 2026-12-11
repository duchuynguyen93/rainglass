//! Rainglass P0: cửa sổ spike đo hiệu năng mặt kính nước. Chưa phát nhạc.
// Bản release Windows là GUI exe: không hiện cửa sổ console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod frame;
mod pond;
mod statslog;
mod view;

use rainglass_audio::{AudioEngine, NullEngine};
use gpui_kit::*;

fn main() {
    let mut logger =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"));
    // Đo hiệu năng: ghi log ra file (GUI exe không có console để xem).
    if statslog::enabled()
        && let Some(file) = statslog::open_log()
    {
        logger.target(env_logger::Target::Pipe(file));
    }
    logger.init();

    // Cờ `--audio-probe`: dựng engine qua trait của rainglass-audio (NullEngine, không mở thiết bị âm
    // thanh) để chứng minh phụ thuộc qua path chạy được. P1 thay bằng CpalEngine.
    let audio: Option<Box<dyn AudioEngine>> =
        std::env::args().any(|a| a == "--audio-probe").then(|| {
            let mut e: Box<dyn AudioEngine> = Box::new(NullEngine);
            e.set_volume(0.5);
            log::info!(
                "audio probe: engine ready, events channel len {}",
                e.events().len()
            );
            e
        });
    let mut audio = audio;

    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        cx.bind_keys([
            KeyBinding::new("r", view::ToggleRain, Some("Rainglass")),
            KeyBinding::new("t", view::CycleRenderScale, Some("Rainglass")),
            KeyBinding::new("s", view::CycleSim, Some("Rainglass")),
            KeyBinding::new(
                if cfg!(target_os = "macos") {
                    "cmd-q"
                } else {
                    "ctrl-q"
                },
                view::Quit,
                Some("Rainglass"),
            ),
        ]);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1160.), px(720.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Rainglass P0".into()),
                ..Default::default()
            }),
            window_min_size: Some(size(px(1000.), px(640.))),
            ..Default::default()
        };
        let audio = audio.take();
        let opened = gpui_kit::open_window(options, cx, |window, cx| {
            let view = cx.new(|cx| view::Pond::new(audio, cx));
            let focus = view.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
            view
        });
        if let Err(e) = opened {
            log::error!("cannot open window: {e}");
            cx.quit();
        }
    });
}
