# P0 — kết quả đo (2026-12-11, MacBook M1 Pro, máy đang tải nặng: load average 42–60 do phiên khác build)

Chạy: `RAINGLASS_STATS=1 RAINGLASS_SYNTH_CURSOR=1 ../aurum/target/release/rainglass` (con trỏ ảo Lissajous + mưa 120 BPM),
thẻ 960×600 logic trên màn Retina 2x (render full device px = 1920×1200).

| Tiêu chí cổng P0 | Kết quả |
|---|---|
| Bộ nhớ phẳng sau 5 phút | **ĐẠT** — 10 327 khung trong 5 phút, RSS 75–94 MB không tăng dần; `live=2` suốt (created − dropped = 2). |
| Atlas không phình | **ĐẠT** — tối đa 2 ảnh khung sống; drop_image sau khi paint ảnh mới. |
| ≥ 60 fps | **CHƯA KẾT LUẬN trên Mac** — lúc máy rảnh: 60–70 fps, render 7.9–8.9 ms, upload 1.3–1.5 ms; lúc máy bận: ~30 fps (render 10–36 ms do tranh CPU). Cửa sổ bị che thì macOS ngừng vẽ (App Nap), số fps lúc đó vô nghĩa. |
| Upload ≤ ~2 ms | **ĐẠT** — 1.3–1.6 ms ở 1920×1200 (một lần 23 ms lúc cửa sổ vừa hiện lại). |
| Lặng thì CPU ~0 | Theo code (tick trả về sớm khi energy < ε và không có giọt chờ); chưa đo riêng vì con trỏ ảo luôn bật. |
| Windows (7800X3D) ≥ 60 fps | **Chờ user chạy trên PC**: `cargo run --release -p rainglass` (thêm `RAINGLASS_STATS=1` để in số đo). |

Nhìn bằng mắt (ảnh chụp): sóng khúc xạ nền + điểm loé + vòng giọt đọc ra chất "mặt nước". Cần chỉnh ở P1: nền ao vẽ code có
hoa văn quá dày làm sóng khó đọc (dùng ảnh nền thật sẽ rõ hơn nhiều); cột tối bên trái gần như không thấy tối (tăng `dark_*`).
