# Changelog

Mọi thay đổi đáng chú ý ghi ở đây. Định dạng theo [Keep a Changelog](https://keepachangelog.com/vi/1.1.0/), phiên bản theo [Semantic Versioning](https://semver.org/lang/vi/).

## [Unreleased]

## [0.1.0] - 2026-12-19

### Thêm

- Daemon Rust chạy dưới systemd --user: dò từ đánh thức "hey xbot", cắt câu bằng VAD, nhận dạng tiếng Việt cục bộ qua sherpa-onnx.
- Lớp 1: khớp câu mẫu tiếng Việt theo cú pháp hassil, chạy hành động `exec`, `shell` hoặc `builtin`. Hành động nguy hiểm hỏi lại trước.
- Lớp 2: giữ một phiên Claude Code cố định, chữ trả về chảy dần vào hòn đảo, hỏi quyền tool qua hòn đảo, huỷ được ở mọi bước.
- Extension GNOME Shell 50: hòn đảo thả xuống từ mép trên, phím tắt, Esc, chụp màn hình, chuyển cửa sổ, thao tác cửa sổ, workspace, mở app.
- CLI `islet`: `run`, `activate`, `cancel`, `state`, `say`, `respond`, `nlu`, `session`, `log unmatched`, `doctor`.
- Thư viện câu lớp 1 cho chụp màn hình, cửa sổ, app, workspace, âm lượng, trình phát nhạc, giờ, ngày, khoá màn hình, tắt máy, Wi-Fi, Bluetooth, giao diện tối, không làm phiền.
- Cấu hình TOML, SQLite lưu phiên ghim và nhật ký các lần gọi.
- Script tải model, cài đặt, cài extension; bộ kiểm extension trong GNOME Shell ẩn.
