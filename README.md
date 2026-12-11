# Rainglass

Spike P0 của một trình phát nhạc viết bằng Rust + GPUI, trong đó thẻ kính là một mặt nước: con trỏ và nhịp mưa tạo
sóng khúc xạ lên nền phía sau. Bản hiện tại chỉ đo hiệu năng (chưa phát nhạc). Kế hoạch: `docs/plans/v1.md`, kết quả
đo trên Mac: `docs/p0-results.md`.

## Cài đặt (Windows 10/11, x64)

1. Tải `rainglass-<phiên bản>-windows-x64-setup.exe` ở trang Releases của repo, hoặc từ artifact `rainglass-release`
   của lần chạy workflow `release` trong tab Actions (giữ 14 ngày). Có thêm bản portable `.zip` (exe + LICENSE).
2. Chạy file cài đặt. Cài theo từng người dùng, không cần quyền quản trị.
3. Bộ cài chưa được ký số, nên Windows SmartScreen sẽ báo "Windows protected your PC": bấm **More info**, rồi
   **Run anyway**.

## Phím điều khiển

| Phím | Tác dụng |
|---|---|
| `R` | bật/tắt mưa |
| `T` | đổi độ phân giải vẽ (render scale) |
| `S` | đổi độ phân giải mô phỏng (sim res) |
| `Ctrl+Q` | thoát |

Rê chuột qua thẻ để tạo sóng.

## Chạy bài đo hiệu năng

1. Mở shortcut **Rainglass (performance test)** trong Start menu (chạy `rainglass.exe --stats`). Hoặc đặt
   `RAINGLASS_STATS=1` trước khi chạy exe.
2. Để cửa sổ hiện rõ vài phút, rê chuột qua thẻ, thử `R`/`T`/`S`. Số fps hiện ngay trên cửa sổ.
3. Đóng cửa sổ, mở file log: `%LOCALAPPDATA%\Rainglass\rainglass.log` (dán `%LOCALAPPDATA%\Rainglass` vào
   thanh địa chỉ Explorer). Cứ mỗi 0,5 s có một dòng `stats fps=... frame_ms=... sim_ms=... render_ms=...
   upload_ms=...`. Gửi file này lại để chốt cổng P0 (mục tiêu: >= 60 fps).

Bản release là ứng dụng GUI (không có cửa sổ console), nên log chỉ ghi ra file khi bật `--stats`.

## Tự build

```
cargo run --release -p rainglass            # thêm -- --stats để ghi log
cargo test --workspace
```

Toolchain được ghim trong `rust-toolchain.toml`. Bộ cài Windows dựng bằng Inno Setup: `installer/rainglass.iss`
(workflow `.github/workflows/release.yml`; chạy tay bằng `workflow_dispatch`, tag `v*` thì tạo GitHub release).

Giấy phép: MIT.
