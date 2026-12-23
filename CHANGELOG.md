# Changelog

Mọi thay đổi đáng chú ý ghi ở đây. Định dạng theo [Keep a Changelog](https://keepachangelog.com/vi/1.1.0/), phiên bản theo [Semantic Versioning](https://semver.org/lang/vi/).

## [Unreleased]

### Thêm

- `scripts/uninstall.sh` (gói .deb: `islet-setup --uninstall`) gỡ Islet cho user, giữ cấu hình, phiên ghim, mẫu giọng và model. `--purge` xoá cả cấu hình và `~/.local/share/islet`.
- `islet doctor` cảnh báo khi còn file khử vọng của bản cài cũ trong `pipewire.conf.d`.

### Sửa

- Module khử vọng không còn chạy mãi trong tiến trình `pipewire` chung sau khi tắt hay gỡ Islet. Nó chạy trong `islet-echo-cancel.service`, tắt theo daemon. Cài lại bằng bất kỳ đường nào cũng tự xoá file cũ; module cũ dừng hẳn sau lần đăng nhập kế tiếp hoặc `systemctl --user restart pipewire`.
- Gỡ gói .deb thì dừng daemon và module khử vọng của mọi user đang đăng nhập.

## [0.2.0] - 2026-12-19

### Thêm

- Đa ngôn ngữ Tiếng Việt (`vi`), English (`en`) và theo hệ thống (`auto`) dùng chung cho cả daemon (`crates/islet/src/i18n.rs`), extension Shell và toàn bộ 5 trang Cài đặt (`extension/lib/i18n.js`). Đổi ngôn ngữ áp dụng ngay không cần khởi động lại.
- Kiểm tra cập nhật tự động dựa trên `https://github.com/hotamago/islet/releases` (`crates/islet/src/updater.rs`), báo nhanh qua thông báo hệ thống và mục menu thanh trên cùng khi có bản mới (có công tắc tắt trong trang **Chung**).
- Công tắc bật/tắt **đọc thành tiếng (TTS)** và bật/tắt **từ đánh thức (Hey Neko)** áp dụng ngay không cần khởi động lại (tắt từ đánh thức thì micro nghỉ khi chờ, vẫn gọi bằng phím tắt hoặc menu).
- Trang **Chung** (gộp cài đặt ngôn ngữ, tự kiểm tra cập nhật và giao diện hòn đảo) cùng trang **Giới thiệu** (logo Neko, phiên bản, tác giả `hotamago`, kiểm tra cập nhật, Ko-fi, GitHub và báo lỗi); cửa sổ cài đặt giờ có 5 trang theo thứ tự: **Chung → Trợ lý → Giọng nói → Từ đánh thức → Giới thiệu**.
- Đọc thành tiếng bằng giọng Piper `vi_VN-vais1000-medium` chạy cục bộ: kết quả lớp 1, câu hỏi lại, câu xin quyền của Claude và đoạn đầu câu trả lời (đọc từng câu khi chữ còn đang về). Chỉ lượt gọi bằng giọng nói được đọc.
- Tín hiệu D-Bus `Speaking(b)`; trong lúc đọc, `Level` là mức giọng đọc và quả cầu trên hòn đảo nhịp theo nó.
- Lời dặn `[claude] voice_prompt` cho tiến trình Claude của Islet (`--append-system-prompt`): mở đầu ngắn, viết như lời nói.
- Module khử vọng PipeWire `packaging/pipewire/islet-echo-cancel.conf`, `scripts/install.sh` cài sẵn (`--no-aec` để bỏ); daemon tự dùng nguồn "Islet echo-cancel" khi có.
- Lệnh `islet speak`, cờ `islet run --no-speech`, mục giọng đọc, loa và khử vọng trong `islet doctor`.
- Mục cấu hình `[speech]`, `[audio.tts]`, `[audio.input] prefer_aec`.
- Ủng hộ dự án qua Ko-fi (`https://ko-fi.com/hotamago`, `.github/FUNDING.yml` và badge trong README).
- Bộ cài một lệnh `scripts/install-all.sh` (tự cài gói hệ thống, tải bản phát hành hoặc build nguồn, tải model, cài venv TTS không bắt buộc `uv`, bật extension và daemon) cùng đường dẫn mặc định tương thích máy không có `/data`.
- Đóng gói `.deb` (`scripts/package-deb.sh`, kèm `islet-setup`) và `.AppImage` (`scripts/package-appimage.sh`); workflow `release.yml` tự build và đăng cả 4 gói (`.tar.gz`, extension `.zip` đầy đủ `prefs`, `.deb`, `.AppImage`) khi push nhánh `release` hoặc tag `v*`.
- Thông báo hướng dẫn rõ ràng trên hòn đảo và qua TTS khi câu lệnh nằm ngoài từ điển lớp 1 mà máy chưa cài CLI agent lớp 2 nào (`Claude Code`, `omp` hoặc `Antigravity`).
- Nhận dạng giọng nói (ASR) đa nguồn cho câu mix Việt–Anh (mặc định giữ `Chỉ Offline` + Zipformer VI): hỗ trợ thêm model offline Whisper ONNX (`--whisper-base`, `--whisper-small`, `--whisper-turbo`), **Groq Whisper** miễn phí (`~/.config/agent-secrets/groq.apikey`) và **ElevenLabs Scribe** (`scribe_v2`/`scribe_v1`, dùng chung key ElevenLabs), tích hợp vào trang **Giọng nói** (gộp ASR + TTS, giữ 4 tab) và D-Bus `GetAsr`/`SetAsr`.
- Giọng đọc đa nguồn (`mode = "auto"` / `online` / `offline`): mặc định **Online + Offline** dùng Microsoft Edge Neural (`vi-VN-HoaiMyNeural`, `vi-VN-NamMinhNeural`), hỗ trợ **ElevenLabs** (API key lưu tại `~/.config/agent-secrets/elevenlabs.apikey`, tuỳ chọn model và voice ID) và **Google Translate**; tự rơi về Offline (**VieNeu-TTS v3 Turbo** `int8` 48 kHz với `Trúc Ly` / `Ngọc Huyền` mặc định, hoặc **Piper** nhẹ cho laptop) khi mất mạng, lỗi hoặc hết quota. Kèm `scripts/setup-tts.sh`, `data/tts_worker.py` và D-Bus `GetSpeech`/`SetSpeech`/`TestSpeech`.
- Cửa sổ cài đặt thêm trang thứ tư **Giọng đọc** (`prefs/speechPage.js`), công tắc **Chế độ YOLO** trên trang **Trợ lý**, và lựa chọn **Mèo Neko / Quả cầu Orb** cùng **biểu tượng thanh trên cùng** trên trang **Giao diện**.
- Giao diện & UX mới: biểu tượng mèo Neko mặc định vẽ bằng Cairo (`extension/lib/effects.js`), thẻ trả lời bám sát viên thuốc (`10px`, rộng `720px`), thanh nút nhanh (chép, ghim, thu gọn, hỏi tiếp), nút tắt tiếng giữ nguyên thẻ (`StopSpeaking()`), sửa câu vừa nghe và gõ trực tiếp (`SubmitText`), âm báo ngắn thuần Rust (`Earcon::{Wake, Confirm, Error}`), hội thoại nối tiếp (`[speech] followup`), đồng hồ thời gian & trạng thái công cụ, Markdown phong phú hơn (liên kết, mã inline/khối, tiêu đề, trích dẫn), phím tắt nhanh (`Return` xác nhận, `Ctrl+C` chép khi rê chuột) và menu thanh trên cùng (`lib/indicator.js` với tạm dừng micro `SetMicPaused`/`MicPaused` và bật/tắt YOLO).
- Logo `docs/assets/logo.svg` cập nhật hình mèo Neko neon và bộ ảnh đại diện mới trong `docs/assets/` và `docs/images/`.
- Cửa sổ cài đặt của extension (GTK4/libadwaita) bốn trang: Trợ lý (agent, YOLO, model, effort, phiên), Giọng đọc, Từ đánh thức (cách viết, ngưỡng, nghe thử), Giao diện. Nói chuyện với daemon qua interface `io.github.hotamago.Islet1.Settings`; mở bằng `gnome-extensions prefs islet@hotamago.github.io`, biểu tượng thanh trên cùng hoặc app Extensions.
- Lớp 2 chọn được agent: Claude Code, omp, Antigravity (`agy`) hoặc agent ACP khai trong `[agent.acp.<id>]`; model, effort và phiên đổi lúc daemon đang chạy, không phải khởi động lại.
- Agent ACP tự thử gọi model lại (omp gửi `_omp/retry/start`) thì hòn đảo hiện "omp thử lại 2/10: <lỗi>" thay vì đứng mãi ở "đang nghĩ".
- Nghe thử từ đánh thức trong cửa sổ cài đặt: thấy chữ model đánh thức nghe được, bấm Thêm để ghi thành cách viết; ví dụ `wake_probe` thử trên file wav.
- Từ đánh thức theo mẫu giọng: ghi từ đánh thức vài lần trong cửa sổ cài đặt (nhóm Giọng của bạn), có mẫu thì dò theo mẫu thay KWS, không phụ thuộc ngôn ngữ của model. D-Bus `StartVoiceEnroll`, `StopVoiceEnroll`, `VoiceEnrollStep`, `VoiceEnrollDone`, `VoiceEnrollStopped`; `GetWake`/`SetWake` có khoá `voice_*`; nghe thử có `WakeTestScore`.
- Viền sáng chạy quanh viên thuốc thay dải sáng ở mép dưới: màu trôi vòng theo đường viền bo tròn, dày và sáng lên theo mức âm, vệt chạy vòng lúc chờ, tông đỏ khi lỗi.
- Bộ kiểm: `run-headless.sh --prefs` cho cửa sổ cài đặt, `glow_shots.py` cho viền sáng, test `islet-acp` với agent giả.

### Đổi

- Câu trả lời có nhiều đoạn được đọc đầy đủ thay vì dừng ở dòng trống đầu tiên; mặc định `max_chars` tăng từ 300 lên 500.
- Yêu cầu xin quyền dùng tool của agent ACP rút gọn tiêu đề và chi tiết dễ đọc thay vì JSON thô; lời đọc TTS ngắn gọn tiếng Việt.
- Từ đánh thức đổi từ "hey xbot" sang "hey neko" (cả "hi neko", "ok neko"). Model KWS tiếng Anh gần như không bắt được "hey xbot" đọc giọng Việt (0/14 đoạn giọng thật). Mặc định khai thêm các cách model nghe "nê cô" (NECK, NEGO, NICK, NECO, NAKO) ghép với HEY, HI, HIGH, OKAY, OK, ngưỡng 0,3: giọng thật bắt 14/15, không bắt nhầm trên các mẫu âm. Thư viện câu nhận "neko", "nê cô", "neco" làm lời gọi. Cấu hình cũ còn ghi `keywords` thì phải sửa tay (`data/config.example.toml`).
- Trong lúc đọc, micro chỉ dò từ đánh thức; hòn đảo chờ đọc xong mới thu. "hey neko", huỷ, Esc hay câu gõ mới cắt lời đọc ngay.
- `scripts/fetch-models.sh` tải cả giọng đọc trong bộ mặc định. Giọng đọc cần `libespeak-ng1` lúc chạy.
- Cách viết từ đánh thức chỉ dùng chữ A–Z không dấu; cách viết có chữ có dấu bị từ chối vì model không nghe ra.
- Lớp 2 không còn chỉ Claude: câu chữ người dùng thấy dùng tên agent đang dùng ("Gửi omp…", "omp xin dùng …").
- Bảng `claude_session` chuyển thành `agent_session` (mỗi agent một phiên ghim); `islet session show|pin|new` nhận `--agent <id>`.

### Sửa

- Câu lệnh nói liền một hơi sau từ đánh thức ("hey neko bật nhạc") không còn bị mất: VAD được mồi bằng 0,6 s cuối từ khoá, phần nói liền sau mồi ngắn hơn 0,4 s coi là đuôi từ khoá và bỏ.
- Gọi lại vì chưa thấy hòn đảo ("hây nê cô" lần hai) không còn bị coi là câu lệnh và gửi Claude: câu chỉ gồm lời gọi (intent `Recall`, builtin `recall`) thì hòn đảo nghe tiếp.
- Từ đánh thức báo trễ bất thường (quá 1,5 s sau cuối từ khoá) thì không đổ lại phần âm thanh cũ vào câu lệnh; log `warn` kèm độ trễ, log debug ghi mốc thời gian của KWS để tìm nguyên nhân.
- Lâu không dùng (ASR đã bỏ khỏi RAM), lần gọi đầu nạp lại ASR ở luồng riêng: sóng âm và cắt câu không còn đứng khoảng 1,4 s.
- Hòn đảo ghi đúng agent đang dùng ("Đang hỏi omp…", "omp đang trả lời…") thay vì luôn ghi Claude: daemon gửi `agent` kèm `thinking` và `answering`.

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
