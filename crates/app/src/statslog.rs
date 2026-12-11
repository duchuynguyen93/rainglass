//! Cờ đo hiệu năng: `--stats` hoặc `RAINGLASS_STATS=1`. Bản release Windows là GUI exe (không có
//! console) nên khi bật đo, log được ghi vào file `%LOCALAPPDATA%\Rainglass\rainglass.log`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

/// Có bật đo không (cờ dòng lệnh hoặc biến môi trường).
pub fn enabled() -> bool {
    std::env::args().any(|a| a == "--stats") || std::env::var_os("RAINGLASS_STATS").is_some()
}

/// Thư mục chứa log: `%LOCALAPPDATA%\Rainglass`; máy khác Windows thì rơi về thư mục tạm.
pub fn log_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Rainglass").join("rainglass.log")
}

/// Mở file log ở chế độ nối thêm và ghi dòng đầu phiên. `None` nếu không mở được.
pub fn open_log() -> Option<Box<dyn Write + Send>> {
    let path = log_path();
    fs::create_dir_all(path.parent()?).ok()?;
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok()?;
    let _ = writeln!(
        f,
        "---- rainglass {} bắt đầu phiên đo ({} {}) ----",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    Some(Box::new(f))
}
