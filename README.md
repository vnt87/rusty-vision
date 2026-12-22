# RustyVision

**Tiếng Việt** · [English](README.en.md)

Xưởng phim AI trên máy tính Windows, viết bằng Rust với [GPUI](https://www.gpui.rs/). Bạn dựng phim ngắn và truyện tranh động trên một bảng vẽ: kịch bản, hình ảnh, video, lồng tiếng và dựng phim.

RustyVision là bản fork của [OpenTV](https://github.com/nexu-io/opentv). Giao diện web và ứng dụng Electron được thay bằng ứng dụng Rust gốc; phần máy chủ Node của OpenTV được giữ lại.

![Trang chủ](docs/screenshots/vi-home.png)

## Tính năng

- **Bảng vẽ**: nối các nút văn bản, ảnh, video, âm thanh; chạy từng nút hoặc cả quy trình; hoàn tác; nhiều bảng vẽ trong một dự án.
- **Trợ lý**: mô tả điều bạn muốn, trợ lý dựng quy trình và hỏi trước khi tạo.
- **Phân cảnh và trình dựng phim**: cắt, ghép, chỉnh tốc độ và màu, phụ đề SRT, xuất phim.
- **Đạo diễn 3D**: xếp người mẫu, đạo cụ, ánh sáng và chụp khung hình làm tham chiếu.
- **Phim tương tác**: truyện phân nhánh, chơi thử trong ứng dụng, xuất HTML hoặc ZIP.
- **Chuyển thể**: phân tích một truyện hoặc video rồi dựng thành bảng vẽ.
- **Kết nối ứng dụng**: dùng với Claude Code, Codex, Cursor và các công cụ MCP khác.
- Giao diện **tiếng Việt** và **tiếng Anh**, theo ngôn ngữ của Windows hoặc theo lựa chọn trong Cài đặt.

| Bảng vẽ | Phim tương tác |
|---|---|
| ![Bảng vẽ](docs/screenshots/vi-canvas.png) | ![Phim tương tác](docs/screenshots/vi-interactive.png) |

![Kỹ năng](docs/screenshots/vi-skills.png)

## Cài đặt

Hiện chưa có bộ cài. Ứng dụng chạy từ mã nguồn.

Cần có:

- Windows 10 hoặc 11
- [Rust](https://rustup.rs/) và MSVC Build Tools
- [Node.js](https://nodejs.org/) 22.19 trở lên
- [FFmpeg](https://ffmpeg.org/) (gồm `ffplay`) trong `PATH`, để xem và xuất video

```powershell
git clone https://github.com/vnt87/rusty-vision.git
cd rusty-vision
$env:OPENTV_SKIP_YTDLP_DOWNLOAD = '1'; npm ci
cd rust/desktop
cargo run --release
```

## Bắt đầu

1. Mở **Cài đặt → Nhà cung cấp mô hình** và nhập API Key của bạn. Khóa đặt trong biến môi trường, như `GEMINI_API_KEY`, cũng được dùng.
2. Ở **Trang chủ**, chọn một mẫu hoặc tạo bảng vẽ mới.
3. Chọn mô hình trên từng nút rồi chạy.

Việc tạo nội dung gọi đến nhà cung cấp bạn chọn và có thể tính phí trên tài khoản của bạn.

Dữ liệu nằm trong `%USERPROFILE%\.rustyvision` và `%USERPROFILE%\RustyVisionProjects`.

## Giới hạn hiện tại

- Chỉ có bản Windows.
- Chưa được thử với nhà cung cấp thật; các bài kiểm tra dùng nhà cung cấp giả lập.
- Một số mẫu và nội dung dựng sẵn, như truyện phim tương tác, chỉ có tiếng Việt. Một số thông báo từ máy chủ chỉ có tiếng Anh.

Danh sách đầy đủ: [rust/MAP.md](rust/MAP.md).

## Phát triển

```powershell
npm run typecheck          # máy chủ
cd rust/desktop
cargo test                 # chạy máy chủ thật với nhà cung cấp giả lập
cargo clippy --all-targets -- -D warnings
```

Chuỗi giao diện nằm trong `rust/desktop/lang.txt`, mỗi dòng là `English|Tiếng Việt`. Xem thêm [rust/desktop/README.md](rust/desktop/README.md) và [rust/DECISIONS.md](rust/DECISIONS.md).

## Giấy phép

[Apache-2.0](LICENSE). RustyVision dựa trên OpenTV của OpenTV Contributors (OpenDesign); xem [NOTICE](NOTICE).
