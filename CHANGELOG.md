# Changelog

Mọi thay đổi đáng chú ý ghi ở đây. Định dạng theo [Keep a Changelog](https://keepachangelog.com/vi/1.1.0/), phiên bản theo [Semantic Versioning](https://semver.org/lang/vi/).

## [Unreleased]

### Thêm

- Đọc thành tiếng bằng giọng Piper `vi_VN-vais1000-medium` chạy cục bộ: kết quả lớp 1, câu hỏi lại, câu xin quyền của Claude và đoạn đầu câu trả lời (đọc từng câu khi chữ còn đang về). Chỉ lượt gọi bằng giọng nói được đọc.
- Tín hiệu D-Bus `Speaking(b)`; trong lúc đọc, `Level` là mức giọng đọc và quả cầu trên hòn đảo nhịp theo nó.
- Lời dặn `[claude] voice_prompt` cho tiến trình Claude của Islet (`--append-system-prompt`): mở đầu ngắn, viết như lời nói.
- Module khử vọng PipeWire `packaging/pipewire/islet-echo-cancel.conf`, `scripts/install.sh` cài sẵn (`--no-aec` để bỏ); daemon tự dùng nguồn "Islet echo-cancel" khi có.
- Lệnh `islet speak`, cờ `islet run --no-speech`, mục giọng đọc, loa và khử vọng trong `islet doctor`.
- Mục cấu hình `[speech]`, `[audio.tts]`, `[audio.input] prefer_aec`.

### Đổi

- Từ đánh thức đổi từ "hey xbot" sang "hey neko" (cả "hi neko", "ok neko"). Model KWS tiếng Anh gần như không bắt được "hey xbot" đọc giọng Việt (0/14 đoạn giọng thật). Mặc định khai thêm các cách model nghe "nê cô" (NECK, NEGO, NICK, NECO, NAKO) ghép với HEY, HI, HIGH, OKAY, OK, ngưỡng 0,3: giọng thật bắt 14/15, không bắt nhầm trên các mẫu âm. Thư viện câu nhận "neko", "nê cô", "neco" làm lời gọi. Cấu hình cũ còn ghi `keywords` thì phải sửa tay (`data/config.example.toml`).
- Trong lúc đọc, micro chỉ dò từ đánh thức; hòn đảo chờ đọc xong mới thu. "hey neko", huỷ, Esc hay câu gõ mới cắt lời đọc ngay.
- `scripts/fetch-models.sh` tải cả giọng đọc trong bộ mặc định. Giọng đọc cần `libespeak-ng1` lúc chạy.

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
