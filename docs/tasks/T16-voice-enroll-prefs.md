# T16: ghi mẫu giọng trong cửa sổ cài đặt

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Daemon đã có từ đánh thức theo mẫu giọng: người dùng nói từ đánh thức ("hey neko") vài lần để ghi mẫu, giống "Ok Google"
voice match, rồi bộ dò so âm thanh với các mẫu đó thay cho KWS. Việc này làm phần giao diện trong trang "Từ đánh thức"
của cửa sổ cài đặt: ghi mẫu theo từng bước, bật tắt, chỉnh ngưỡng, xoá, và nghe thử có hiện điểm khớp. Daemon thật đã
xong, hợp đồng D-Bus đã chốt; test dùng daemon giả.

## Đọc trước

- `AGENTS.md`
- `docs/design.md`: bảng interface `io.github.hotamago.Islet1.Settings`. Đọc kỹ các dòng `GetWake`, `SetWake`,
  `StartWakeTest`, `WakeTestScore`, `StartVoiceEnroll`, `StopVoiceEnroll`, `VoiceEnrollStep`, `VoiceEnrollDone`,
  `VoiceEnrollStopped`. Làm đúng tên, chữ ký, kiểu (`u` là uint32, `d` là double), lỗi.
- `extension/prefs/client.js` (lớp `SettingsClient`, XML interface, cách phát sự kiện), `extension/prefs/wakePage.js`
  (trang hiện có: nhóm Cách viết, Nghe thử, Câu đã nghe), `extension/prefs/agentPage.js` (mẫu banner, spinner, toast).
- `tests/extension/fake_settings_daemon.py`, `tests/extension/prefs_test.js`, `tests/extension/run-headless.sh` (chế độ
  `--prefs`), `docs/tasks/T11-prefs-window.md` (cách trang được làm và kiểm lần trước).
- Máy có GNOME 50, gjs 1.88, libadwaita 1.8.

## Được sửa

- `extension/prefs/client.js`
- `extension/prefs/wakePage.js`
- `extension/prefs/voiceEnroll.js` (tạo mới nếu muốn tách phần ghi mẫu ra khỏi `wakePage.js`)
- `tests/extension/fake_settings_daemon.py`
- `tests/extension/prefs_test.js`

## Không được sửa

- Mọi file khác. Đặc biệt mọi file Rust, `docs/**`, `extension/extension.js`, `extension/lib/**`,
  `tests/extension/real_daemon.py`, `tests/extension/fake_daemon.py`, `scripts/**`.
- Không commit, không push, không cài gì vào hệ thống. Không chạy trên phiên GNOME thật, không mở cửa sổ trên màn hình
  thật: chỉ dùng `tests/extension/run-headless.sh --prefs`.

## Việc cần làm

1. **`client.js`.** Thêm vào XML interface và lớp `SettingsClient`:
   - method `StartVoiceEnroll(a{sv} options) -> u` (hàm `startVoiceEnroll(options)` trả số lần cần nói),
     `StopVoiceEnroll()` (hàm `stopVoiceEnroll()`);
   - signal `WakeTestScore(d score, d threshold)`, `VoiceEnrollStep(b accepted, u count, s message)`,
     `VoiceEnrollDone(u count, d consistency)`, `VoiceEnrollStopped(s reason)`, phát sự kiện như các signal sẵn có.
   - `getWake()` đã trả cả dict; kiểm chuyển đúng các khoá mới (`voice_samples`, `voice_enabled`, `voice_active`,
     `voice_threshold`, `voice_default_threshold`). `setWake`, `startWakeTest` nhận các khoá mới: số thực gửi là `d`,
     `count` của `StartVoiceEnroll` gửi là `u` (`GLib.Variant.new_uint32`), bool là `b`. Xem hàm `variantDict` hiện có;
     sửa để chọn đúng kiểu cho `count`.
2. **Nhóm "Giọng của bạn"** trong `wakePage.js`, đặt trên nhóm "Cách viết":
   - Mô tả ngắn: "Ghi vài lần bạn nói từ đánh thức để Islet nhận theo giọng bạn. Giọng khác (video, người bên cạnh) khó
     làm nó bật nhầm."
   - Dòng trạng thái: chưa ghi ("Chưa ghi mẫu giọng: đang dò bằng cách viết"), hoặc "Đang dùng N mẫu giọng", hoặc khi tắt
     "Có N mẫu giọng, đang tắt".
   - `Adw.SwitchRow` "Dùng mẫu giọng" (chỉ hiện khi `voice_samples > 0`), đổi thì `SetWake({voice_enabled})`.
   - `Adw.SpinRow` "Ngưỡng mẫu giọng" 0,60–0,95, bước 0,01, hai chữ số; phụ đề "Cao: khó bắt nhầm nhưng dễ lỡ". Áp khi
     đổi xong (chờ khoảng 600 ms không đổi nữa thì `SetWake({voice_threshold})`), không cần nút Lưu.
   - Nút "Ghi mẫu giọng" (chưa có mẫu) hoặc "Ghi lại" (đã có), và nút "Xoá mẫu giọng" (hỏi lại bằng `Adw.AlertDialog`
     trước khi `SetWake({voice_delete: true})`).
   - Khi mẫu giọng đang dùng (`voice_active`), nhóm "Cách viết" hiện thêm một dòng nhắc: "Đang dò bằng mẫu giọng; cách
     viết chỉ dùng khi tắt mẫu giọng." (không khoá nhóm).
3. **Bước ghi mẫu.** Bấm "Ghi mẫu giọng" thì gọi `StartVoiceEnroll({})`, nhận số lần cần nói N, và hiện khu vực ghi
   (trong nhóm, hoặc một `Adw.Dialog`; chọn cách gọn và test được):
   - Hướng dẫn: "Nói "hey neko" như bình thường, rồi dừng một chút. Lần k/N." (k = số mẫu đã nhận + 1).
   - Thanh mức micro từ `WakeTestLevel` (giống phần Nghe thử).
   - Mỗi `VoiceEnrollStep`: nhận thì tăng tiến độ (ví dụ N chấm tròn, chấm đã nhận tô màu, hoặc "Đã nhận k/N"); không
     nhận thì hiện `message` (màu cảnh báo) và giữ nguyên lần đó.
   - Nút "Huỷ" gọi `StopVoiceEnroll()`.
   - `VoiceEnrollDone(count, consistency)`: đóng khu vực ghi, toast "Đã lưu {count} mẫu giọng", tải lại `GetWake()`. Nếu
     `consistency` nhỏ hơn `voice_threshold` hiện tại thì hiện thêm dòng cảnh báo trong nhóm: "Các lần nói khác nhau khá
     nhiều (độ đều 0,74). Nên ghi lại, nói đều giọng như lúc gọi thật." Rồi gợi ý dùng Nghe thử.
   - `VoiceEnrollStopped(reason)`: đóng khu vực ghi; `reason` trống thì thôi, `timeout` thì toast "Hết giờ ghi mẫu",
     khác thì toast nội dung `reason`.
   - Lỗi khi gọi `StartVoiceEnroll` (Busy, Failed): toast câu báo, không mở khu vực ghi.
   - Đang ghi thì khoá nút Nghe thử; đang nghe thử thì khoá nút Ghi. Đóng trang hay cửa sổ khi đang ghi thì gọi
     `StopVoiceEnroll()` (giống cách trang dừng nghe thử khi đóng).
4. **Nghe thử khi dùng mẫu giọng.** Khi `voice_active`, mỗi `WakeTestScore(score, threshold)` thêm một dòng vào nhóm
   "Câu đã nghe": tiêu đề "Điểm 0,83 (ngưỡng 0,80)", phụ đề "bắt được" hoặc "chưa đủ". `WakeTestHit` với `keyword`
   `VOICE` (phrase trống) hiện "Bắt được (mẫu giọng)" thay cho cách viết. Nút thêm cách viết trên dòng chỉ có khi là
   `WakeTestHeard` như cũ. Số thực hiện dấu phẩy thập phân kiểu Việt (0,83).
5. **Daemon giả** (`fake_settings_daemon.py`): thêm đủ method và signal mới theo hợp đồng.
   - Giữ trạng thái `voice_samples`, `voice_enabled`, `voice_threshold` (mặc định 0,8), `voice_default_threshold` 0,8;
     `voice_active` = có mẫu và bật. `SetWake` kiểm như daemon thật: `voice_threshold` ngoài 0,6–0,95 hay
     `voice_enabled = true` khi chưa có mẫu thì lỗi `org.freedesktop.DBus.Error.InvalidArgs`; `voice_delete` xoá mẫu;
     `reset` đưa `voice_threshold` về mặc định nhưng giữ mẫu.
   - `StartVoiceEnroll({count?})`: trả `count` (mặc định 4), rồi theo lịch phát: `WakeTestLevel`, một
     `VoiceEnrollStep(false, 0, "Ngắn quá: nói đủ cả từ đánh thức")`, rồi `VoiceEnrollStep(true, k, "")` với k = 1..N,
     rồi `VoiceEnrollDone(N, 0.86)` và đặt `voice_samples = N`, `voice_enabled = true`. Có chế độ (biến môi trường hoặc
     tham số dòng lệnh, ví dụ `FAKE_ENROLL_LOW=1`) cho `consistency` thấp 0,7 để test cảnh báo. `StopVoiceEnroll` huỷ lịch
     và phát `VoiceEnrollStopped("")`.
   - `StartWakeTest` khi `voice_active`: phát `WakeTestScore(0.62, thr)` rồi `WakeTestHit("VOICE", "")` và
     `WakeTestScore(0.88, thr)`, thay cho chuỗi `WakeTestHeard` của KWS.
6. **Test** (`prefs_test.js`, chạy qua `run-headless.sh --prefs`): thêm ca cho
   - trang hiện "Chưa ghi mẫu giọng" khi daemon giả chưa có mẫu, nút "Ghi mẫu giọng" có;
   - bấm ghi: nhận các bước, hiện lý do từ chối, xong thì toast và trạng thái thành "Đang dùng 4 mẫu giọng", nút thành
     "Ghi lại", công tắc hiện và bật;
   - consistency thấp thì có dòng cảnh báo độ đều;
   - tắt công tắc gọi `SetWake` với `voice_enabled = false` (xem log của daemon giả) và trạng thái đổi;
   - nghe thử khi dùng mẫu giọng hiện dòng điểm và "Bắt được (mẫu giọng)";
   - xoá mẫu (bấm xác nhận trong dialog) về trạng thái chưa ghi;
   - huỷ giữa chừng gọi `StopVoiceEnroll`.
   Theo cách các ca hiện có tìm widget và kiểm.

## Kiểm

```sh
tests/extension/run-headless.sh --prefs
python3 -m py_compile tests/extension/fake_settings_daemon.py
```

## Xong khi

- [ ] Đủ các phần 1–6, chữ tiếng Việt có dấu, không chặn luồng chính (mọi lời gọi D-Bus async, lỗi bắt và báo).
- [ ] Ca test cũ của `prefs_test.js` vẫn qua, ca mới qua.
- [ ] Mọi lệnh ở mục Kiểm chạy qua
- [ ] Đã ghi mục Báo cáo bên dưới

## Báo cáo

Đã sửa:

- `extension/prefs/client.js`: thêm XML và lớp `SettingsClient` cho `StartVoiceEnroll`/`StopVoiceEnroll`, các signal
  `WakeTestScore`, `VoiceEnrollStep`, `VoiceEnrollDone`, `VoiceEnrollStopped`; `variantDict` gửi `count` kiểu `u`.
- `extension/prefs/wakePage.js`: nhóm "Giọng của bạn" (trạng thái, công tắc, ngưỡng có debounce 600 ms, nút ghi/xoá,
  hộp hỏi lại khi xoá), khu vực ghi mẫu theo bước (hướng dẫn, thanh mức, tiến độ, lý do từ chối, huỷ), cảnh báo độ đều,
  dòng nhắc trong nhóm "Cách viết" khi `voice_active`, dòng điểm `WakeTestScore` và nhãn "Bắt được (mẫu giọng)" cho
  `WakeTestHit("VOICE", "")`, khoá chéo nút Nghe thử/Ghi, dừng ghi khi đóng cửa sổ hay rời trang.
- `tests/extension/fake_settings_daemon.py`: thêm method/signal mới, trạng thái mẫu giọng, kiểm `SetWake` như hợp đồng,
  lịch phát bước ghi mẫu, chế độ `FAKE_ENROLL_LOW=1` cho độ đều 0,7, nghe thử bằng mẫu giọng phát điểm thay cho KWS.
- `tests/extension/prefs_test.js`: thêm ca cho trạng thái chưa ghi, huỷ giữa chừng, ghi đủ bước + toast + trạng thái,
  tắt/bật công tắc, nghe thử bằng mẫu giọng, đổi ngưỡng, xoá mẫu, cảnh báo độ đều thấp (daemon chạy lại với
  `FAKE_ENROLL_LOW=1`).

Lệnh kiểm:

- `tests/extension/run-headless.sh --prefs` → `TỔNG: 53/53 đạt` (gồm toàn bộ ca cũ và ca mới).
- `python3 -m py_compile tests/extension/fake_settings_daemon.py` → qua.

Chỗ còn nghi ngờ: không. Ghi chú nhỏ: `StopVoiceEnroll` của daemon giả chỉ phát `VoiceEnrollStopped("")` khi thật sự
đang ghi (trang chỉ gọi lúc đang ghi); ca xoá mẫu tự đóng `Adw.AlertDialog` sau khi phát `response` trong test.
