# T06: báo "đọc xong" đúng lần đưa câu cuối, cắt tiếng không phụ thuộc cờ của lõi

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Bộ đọc (`Speaker` trong `crates/islet-audio/src/tts.rs`) báo `Finished(id)` với `id` là epoch của lượt. Lõi
(`crates/islet/src/core.rs`, hàm `on_speech`) coi `Finished(id == epoch)` là đọc xong. Có hai chỗ hở:

1. **Báo xong cũ nuốt mất câu mới cùng lượt.** Câu A đọc xong, bộ đệm cạn, monitor gửi `Finished(epoch)`. Ngay sau đó
   (trước khi lõi nhận sự kiện) lõi `say` câu B cùng epoch. Lõi nhận `Finished` của A, tưởng đã đọc hết, tắt cờ đọc và
   cho micro nghe lại trong khi B đang phát; `Finished` thật của B sau đó bị bỏ qua vì cờ đã tắt.
2. **`stop_speaking` chỉ gọi `speech.stop()` khi cờ `speaking` của lõi bật**, nên nếu cờ lệch với bộ đọc (như trường hợp
   1) thì Esc hay lượt mới không cắt được tiếng.

## Đọc trước

- `AGENTS.md`
- `docs/design.md` mục "Đọc thành tiếng"
- `crates/islet-audio/src/tts.rs` (`Speaker::say`, `stop`, `warm`, luồng monitor, `SpeakEvent`)
- `crates/islet/src/core.rs`: `SpeechPort`, `SpeechEvt`, `say_now`, `stop_speaking`, `on_speech`, `speaking_ended`, module
  `fakes` (`FakeSpeech`) và các test có `H::speaking()`
- `crates/islet/src/glue/speech.rs`, `crates/islet/src/main.rs` hàm `speak`

## Được sửa

- `crates/islet-audio/src/tts.rs`, `crates/islet-audio/tests/tts.rs`
- `crates/islet/src/core.rs`, `crates/islet/src/glue/speech.rs`, `crates/islet/src/main.rs`
- `docs/design.md` (chỉ mục "Đọc thành tiếng", nếu cần ghi cách báo xong)
- File đề này (mục Báo cáo)

## Không được sửa

- Mọi file khác. Không đổi tín hiệu D-Bus hay extension.
- Không commit, không push, không cài gì vào hệ thống. **Không phát tiếng ra loa**: không chạy `islet speak` không có
  `--out`, không chạy ví dụ `speak` không có `--out`/`--asr`. Test không mở thiết bị phát.

## Việc cần làm

1. Đánh số mỗi lần `say`: `say(...)` trả về (hoặc lõi tự giữ) một số thứ tự tăng dần; `Finished` mang số thứ tự của lần
   `say` cuối cùng mà nó đã đọc xong. Cách gợi ý: `SpeechPort::say(&mut self, id: u64, text: &str)` giữ nguyên chữ ký,
   lõi tự đếm `speech_seq` mỗi lần `say_now`, truyền số đó làm `id` (thay cho epoch); `Speaker` ghi `id` của lần `say`
   mới nhất và monitor báo `Finished(id_mới_nhất)`. Lõi chỉ coi là đọc xong khi `id == speech_seq` hiện tại. Có thể
   chọn cách khác nếu gọn hơn, miễn đóng được chỗ hở 1.
2. `stop_speaking` luôn gọi `self.p.speech.stop()` khi có thể đang đọc (ví dụ cờ bật hoặc đã `say` trong lượt), không
   phụ thuộc chỉ vào cờ; vẫn chỉ phát `UiMsg::Speaking(false)` khi cờ đang bật. Đừng gọi `stop()` vô ích mỗi lần đổi
   trạng thái nếu chưa từng `say`.
3. Sửa `FakeSpeech` và helper `speech_done()` trong test cho hợp cách đánh số mới. Thêm test lõi cho chỗ hở 1:
   `say` A, rồi `say` B, rồi lõi nhận `Finished` của A → vẫn đang đọc, micro vẫn `WaitWake`; nhận `Finished` của B → hết
   đọc, micro về chế độ của trạng thái.
4. Mọi test hiện có phải qua (`cargo test -p islet`, `cargo test -p islet-audio --test tts`).

## Kiểm

```sh
cargo test -p islet
cargo test -p islet-audio --test tts
scripts/check.sh --quick
```

## Xong khi

- [ ] Báo xong của câu trước không làm lõi tưởng đã đọc hết khi còn câu sau
- [ ] `stop_speaking` cắt tiếng kể cả khi cờ của lõi lệch
- [ ] Có test mới cho hai điều trên
- [ ] Mọi lệnh ở mục Kiểm chạy qua
- [ ] Đã ghi mục Báo cáo bên dưới

## Báo cáo

Đã làm xong, không commit.

**Cách sửa**

- `crates/islet/src/core.rs`: thêm `speech_seq` (số thứ tự lần `say`) và `speech_used` (đã `say` từ lần `stop` gần
  nhất). `say_now` tăng `speech_seq` rồi truyền số đó làm `id` thay cho `epoch`; `on_speech` chỉ coi `Finished(id)` là
  đọc xong khi `id == speech_seq` hiện tại, nên báo xong của câu trước không cắt ngang câu sau vừa đưa vào.
- `stop_speaking` gọi `speech.stop()` khi `speaking || speech_used`, không chỉ khi cờ `speaking` bật; vẫn chỉ phát
  `UiMsg::Speaking(false)` khi cờ đang bật. `speech_used` xoá sau mỗi lần `stop`, nên không gọi `stop()` vô ích khi
  lượt chưa từng `say`.
- `crates/islet-audio/src/tts.rs`: logic đã đúng (luồng `say` ghi `id` của lần gọi mới nhất, monitor báo `Finished(id)`
  đó), chỉ cập nhật chú thích `SpeakEvent::Finished`, `Ctl::id`, `Speaker::say` cho khớp cách đánh số mới.
- `docs/design.md` mục "Đọc thành tiếng": thêm một câu ghi cách báo xong kèm số thứ tự.

**Test**

- Helper `speech_done()` dùng `self.core.speech_seq`; các assert `speech:say:{epoch}` đổi sang `speech_seq`; test câu
  trả lời Claude nay nhận hai id liên tiếp (`id`, `id + 1`); test báo xong cũ dùng `speech_seq` cũ thay cho `epoch`.
- Thêm `finish_of_an_earlier_sentence_does_not_end_a_later_one`: `say` A, `say` B, nhận `Finished(A)` → vẫn đọc, micro
  `WaitWake`; nhận `Finished(B)` → hết đọc, micro về `Barge` (trạng thái `answering`).
- Thêm `stop_cuts_sound_even_when_the_speaking_flag_is_off`: bộ đọc báo `Error` (lõi tắt cờ đọc) rồi `Cancel` vẫn gọi
  `speech:stop` đúng một lần.
- `FakeSpeech` giữ nguyên: log `speech:say:{id}:{text}` đã mang id mới, không cần đổi cấu trúc.

**Kiểm**

- `cargo test -p islet`: 52 passed, 0 failed.
- `cargo test -p islet-audio --test tts`: 3 passed, 0 failed.
- `scripts/check.sh --quick`: xong (cargo fmt, glib-compile-schemas, node --check, shellcheck, py_compile đều qua).

## Review

Nhận cả. Đã chạy lại daemon thật ra sink null trước khi giao việc; cách đánh số không đổi đường đi đó.
