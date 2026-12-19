# T05: sửa tài liệu "huỷ" lúc đang đọc, CI không được bỏ qua test giọng đọc

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Commit mới nhất thêm đọc thành tiếng. Có hai chỗ cần làm cho đúng:

1. **Tài liệu hứa sai về "huỷ".** Trong lúc daemon đang đọc, micro chỉ dò từ đánh thức (chế độ `WaitWake`), nên *nói*
   "huỷ" không có tác dụng; chỉ "hey xbot", Esc, nút đóng, hay câu gõ (huỷ gõ, câu gõ mới) mới cắt lời đọc. Đọc xong thì
   nói "huỷ" lại dùng được như cũ. Vài chỗ trong tài liệu vẫn nói "nói huỷ ở mọi bước" mà không trừ lúc đang đọc.
2. **CI có thể "xanh" mà không chạy test giọng đọc.** `crates/islet-audio/tests/tts.rs` và test `phonemize` tự `return`
   (coi như qua) khi thiếu model hoặc thiếu `libespeak-ng`. Job `audio-models` trong CI chạy trên ubuntu-24.04; cần chắc
   là test thật sự chạy ở đó.

## Đọc trước

- `AGENTS.md`
- `docs/design.md` mục "Đọc thành tiếng" (đã đúng, dùng làm chuẩn)
- `crates/islet-audio/src/phonemize.rs` (cách nạp `libespeak-ng.so.1` và các hàm dùng tới)
- `crates/islet-audio/tests/tts.rs`, `.github/workflows/ci.yml` job `audio-models`

## Được sửa

- `README.md`, `docs/design.md`, `docs/audio.md`, `docs/development.md`
- `crates/islet-audio/tests/tts.rs`, `crates/islet-audio/src/phonemize.rs` (chỉ phần test và thông báo lỗi)
- `.github/workflows/ci.yml`
- File đề này (mục Báo cáo)

## Không được sửa

- Mọi file khác. Đặc biệt: code ngoài phần test của `islet-audio`, crate `islet`, extension.
- Không commit, không push, không cài gì vào hệ thống. Không phát tiếng ra loa (không chạy ví dụ `speak` mà không có
  `--out` hay `--asr`).

## Việc cần làm

1. Tìm mọi câu trong `README.md`, `docs/design.md` (mục Mục tiêu, Luồng một lần gọi bước 7), `docs/audio.md` hứa nói
   "huỷ" được ở mọi bước. Sửa cho đúng: lúc đang đọc thì nói "hey xbot", bấm Esc hay nút đóng để ngắt; nói "huỷ" dùng được
   khi không đọc. Giữ văn phong hiện có: câu ngắn, tiếng Việt đủ dấu, không gạch ngang dài.
2. Thêm biến môi trường `ISLET_REQUIRE_TTS`: đặt là `1` thì test giọng đọc (cả `tests/tts.rs` và test trong
   `phonemize.rs`) **panic** thay vì bỏ qua khi thiếu model hay thiếu thư viện, kèm lý do. Không đặt thì bỏ qua như cũ.
3. Trong `ci.yml` job `audio-models`, đặt `ISLET_REQUIRE_TTS: "1"` cho bước test, và chạy cả test đơn vị của
   `phonemize` (ví dụ thêm `--lib phonemize`), để thiếu espeak trên runner thì job đỏ.
4. Kiểm phiên bản `libespeak-ng1` của ubuntu-24.04 (tra packages.ubuntu.com hoặc changelog) và hàm
   `espeak_TextToPhonemesWithTerminator` có từ bản nào của espeak-ng (tra mã nguồn espeak-ng trên GitHub). Ghi kết quả có
   nguồn vào mục Báo cáo. Nếu bản trên 24.04 không có hàm đó thì ghi phiên bản tối thiểu vào `README.md` (mục Cần gì),
   `docs/development.md` và thông báo lỗi trong `phonemize.rs` khi không tìm thấy hàm; không tự đổi runner.
5. Ghi `docs/development.md`: biến `ISLET_REQUIRE_TTS`.

## Kiểm

```sh
cargo test -p islet-audio --test tts
ISLET_REQUIRE_TTS=1 cargo test -p islet-audio --test tts --lib phonemize
ISLET_MODELS=/nonexistent ISLET_REQUIRE_TTS=1 cargo test -p islet-audio --test tts   # phải FAIL
scripts/check.sh --quick
```

## Xong khi

- [ ] Không còn câu nào hứa nói "huỷ" ngắt được lời đọc
- [ ] `ISLET_REQUIRE_TTS=1` làm test thiếu model/thư viện thất bại, không đặt thì bỏ qua
- [ ] CI đặt biến đó cho job `audio-models`
- [ ] Đã tra phiên bản espeak-ng trên ubuntu-24.04, có nguồn
- [ ] Mọi lệnh ở mục Kiểm chạy đúng như mô tả
- [ ] Đã ghi mục Báo cáo bên dưới

## Báo cáo

Đã làm xong, không commit, không push, không cài gì vào hệ thống. File đã sửa: `README.md`, `docs/design.md`,
`docs/development.md`, `crates/islet-audio/tests/tts.rs`, `crates/islet-audio/src/phonemize.rs`,
`.github/workflows/ci.yml`, file đề này.

### Tài liệu "huỷ"

- `README.md`: sơ đồ luồng và mục "Dùng" không còn nói "huỷ" ngắt được lời đọc. Lúc đang đọc thì "hey xbot", Esc hay nút
  đóng cắt tiếng; nói "huỷ" dùng được khi không đọc.
- `docs/design.md`: mục "Mục tiêu" và bước 7 "Luồng một lần gọi" thêm câu giải thích: lúc đang đọc micro chỉ dò từ đánh
  thức nên nói "huỷ" không có tác dụng.
- `docs/audio.md`: không có câu nào hứa "huỷ" ngắt được lời đọc (mục "Đọc thành tiếng" đã đúng), nên không sửa.

### `ISLET_REQUIRE_TTS`

- `crates/islet-audio/tests/tts.rs`: thêm `require_tts()` và `skip_or_fail()`. Đặt `ISLET_REQUIRE_TTS=1` thì thiếu model
  hay thiếu thư viện (qua `Voice::check`) là panic kèm lý do; không đặt thì in `bỏ qua: …` như cũ.
- `crates/islet-audio/src/phonemize.rs`: test `vietnamese_sentences_and_numbers` panic kèm lỗi của `check()` khi đặt
  `ISLET_REQUIRE_TTS=1`; không đặt thì bỏ qua như cũ.
- `.github/workflows/ci.yml`: job `audio-models` đặt `ISLET_REQUIRE_TTS: "1"` cho bước test và chạy thêm
  `cargo test -p islet-audio --lib phonemize`. Dùng lệnh riêng vì thêm `--lib phonemize` vào lệnh cũ sẽ lọc mất test
  của `fixtures` và `tts` (cargo áp bộ lọc tên test cho mọi target được chọn).

### Phiên bản espeak-ng

- Ubuntu 24.04 (noble) có `libespeak-ng1` **1.51+dfsg-12build1**
  (https://packages.ubuntu.com/noble/libespeak-ng1; Launchpad publishing history, noble published 2024-04-16). Tải
  `.deb` của noble và xem bảng ký hiệu: chỉ có `espeak_TextToPhonemes`, **không có**
  `espeak_TextToPhonemesWithTerminator`.
- Hàm `espeak_TextToPhonemesWithTerminator` được thêm vào espeak-ng upstream **1.53.0** (ChangeLog 1.53.0: "added
  espeak_TextToPhonemesWithTerminator API function -- Jonathan McDowell",
  https://github.com/espeak-ng/espeak-ng/blob/master/ChangeLog.md; PR espeak-ng#2127, merge 2025-03-03,
  https://github.com/espeak-ng/espeak-ng/pull/2127).
- Debian đưa bản vá vào **1.52.0+dfsg-5** (changelog Debian 2025-03-31: "patches/piper: Port upstream addition of
  espeak_TextToPhonemesWithTerminator for piper (Closes: Bug#1100093)",
  https://metadata.ftp-master.debian.org/changelogs/main/e/espeak-ng/espeak-ng_1.52.0+dfsg-5_changelog). Ubuntu 25.10
  (questing) có 1.52.0+dfsg-5, 26.04 (resolute) có 1.52.0+dfsg-5build1, cả hai đều có hàm (Launchpad publishing
  history). Máy này (Ubuntu 26.04) có 1.52.0+dfsg-5build1, ký hiệu có trong thư viện.
- Vì bản trên 24.04 không có hàm, đã ghi phiên bản tối thiểu vào `README.md` (mục "Cần gì"), `docs/development.md` và
  thông báo lỗi trong `phonemize.rs` ("cần espeak-ng 1.53 trở lên, hoặc gói Debian/Ubuntu có bản vá từ 1.52.0+dfsg-5").
  Không đổi runner.
- **Hệ quả cần biết:** sau thay đổi này, job `audio-models` trên ubuntu-24.04 sẽ đỏ vì espeak-ng 1.51 của noble thiếu
  hàm. Đây là đúng ý "thiếu espeak thì job đỏ"; cần người duyệt quyết định nâng runner (25.10 trở lên) hay cài
  espeak-ng mới hơn trong job.

### Kiểm

Đã chạy sau lần sửa mã cuối:

1. `cargo test -p islet-audio --test tts` → 3 passed.
2. `ISLET_REQUIRE_TTS=1 cargo test -p islet-audio --test tts --lib phonemize` →
   `phonemize::tests::vietnamese_sentences_and_numbers` passed; target `tts` chạy 0 test vì bộ lọc `phonemize` áp cho
   mọi target (xem ghi chú ở trên).
3. `ISLET_MODELS=/nonexistent ISLET_REQUIRE_TTS=1 cargo test -p islet-audio --test tts` → FAILED (exit 101), panic
   `ISLET_REQUIRE_TTS=1 nhưng thiếu model tts-vi-vais1000 (chạy scripts/fetch-models.sh)`. Đúng như yêu cầu.
4. `scripts/check.sh --quick` → exit 0.

Kiểm thêm:

- `ISLET_MODELS=/nonexistent cargo test -p islet-audio --test tts` → pass (bỏ qua như cũ).
- Giả lập thiếu hàm bằng một `libespeak-ng.so.1` giả (chỉ có `espeak_Initialize`, `espeak_SetVoiceByName`) qua
  `LD_LIBRARY_PATH`: đặt `ISLET_REQUIRE_TTS=1` thì test `phonemize` panic với lý do "thiếu hàm
  espeak_TextToPhonemesWithTerminator (cần espeak-ng 1.53 trở lên, …)"; không đặt thì bỏ qua, pass.
- `cargo clippy -p islet-audio --all-targets -- -D warnings` → sạch.
- `ci.yml` đọc được bằng YAML parser.


## Review

Nhận cả. Job `audio-models` chuyển sang chạy trong container `ubuntu:26.04` (libespeak-ng1 1.52.0+dfsg-5build1 có hàm
cần), thay vì để đỏ trên 24.04.
