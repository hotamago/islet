# T10: đổi từ đánh thức lúc đang chạy và chế độ nghe thử

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Cửa sổ cài đặt sắp có trang "Từ đánh thức": sửa các cách viết, chỉnh ngưỡng, và nghe thử để xem model đánh thức nghe
ra gì. Việc này làm phần trong crate `islet-audio` cho nó: kiểm cách viết, thay bộ dò từ đánh thức khi engine đang chạy,
và chế độ nghe thử giải mã micro bằng chính model KWS. Nối vào daemon và D-Bus là việc khác, không làm ở đây.

## Đọc trước

- `AGENTS.md`
- `docs/audio.md` (mục "Cấu hình", đoạn "Vì sao mặc định có nhiều cách viết", mục "Hành vi của engine")
- `docs/design.md`, các tín hiệu `WakeTest*` trong bảng interface `io.github.hotamago.Islet1.Settings` (để biết dữ liệu
  cần có)
- `crates/islet-audio/src/engine.rs`, `wake.rs`, `keywords.rs`, `config.rs`, `level.rs`, `vad.rs`, `lib.rs`
- `crates/islet-audio/tests/fixtures.rs`: mẫu test cần model (bỏ qua khi thiếu model, `ISLET_MODELS`)
- `OnlineRecognizer` của crate `sherpa-onnx` 2.0.4: `~/.cargo/registry/src/*/sherpa-onnx-2.0.4/src/online_asr.rs`

## Được sửa

- `crates/islet-audio/src/engine.rs`, `wake.rs`, `keywords.rs`, `lib.rs`
- `crates/islet-audio/src/probe.rs` (tạo mới)
- `crates/islet-audio/tests/wake_live.rs` (tạo mới)
- `crates/islet-audio/examples/wake_probe.rs` (tạo mới)

## Không được sửa

- Mọi file khác, đặc biệt `crates/islet`, `config.rs` của islet-audio (không đổi định dạng cấu hình), các file trong
  `tests/fixtures/`.
- Không commit, không push, không cài gì vào hệ thống. Không mở micro thật trong test.

## Việc cần làm

1. **Kiểm cách viết.** Hàm công khai, xuất ở `lib.rs`:

   ```rust
   pub struct KeywordCheck { pub phrase: String, pub result: Result<String, String> }  // Ok(token cách nhau bởi dấu cách), Err(câu báo tiếng Việt)
   pub fn check_keywords(wake: &WakeConfig, models_dir: &Path, keywords: &[Keyword]) -> Result<Vec<KeywordCheck>, AudioError>;
   ```

   Dùng đúng đường tách token của `keywords_buf` (cùng `Tokenizer`, cùng kiểm token có trong `tokens.txt`), nhưng báo
   từng cách viết thay vì dừng ở lỗi đầu. Lỗi chung (thiếu model) mới trả `Err`. Ví dụ `HEY NEKO` ra `▁HE Y ▁NE K O`.
   Với `Keyword::Detailed` có `tokens` thì kiểm chuỗi đó.
2. **Thay bộ dò khi đang chạy.** `Engine::set_wake(&self, wake: WakeConfig) -> Result<(), AudioError>`: gửi lệnh vào
   luồng engine, luồng engine tạo `WakeDetector` mới rồi trả kết quả qua kênh trả lời (chờ tối đa 10 s). Lỗi thì giữ bộ
   dò cũ. Thành công thì bộ dò mới dùng ngay (reset trạng thái cổng VAD như khi đổi chế độ).
3. **Nghe thử.** `Engine::start_wake_test(&self, wake: WakeConfig) -> Result<(), AudioError>` và
   `Engine::stop_wake_test(&self)`. Trong lúc thử:
   - Engine dò bằng bộ dò tạo từ `wake` được đưa vào (để thử cách viết chưa lưu). Bắt được thì **không** phát
     `AudioEvent::Wake`, **không** sang `Listen`; phát `AudioEvent::WakeTest(WakeTestEvent::Hit { keyword, phrase })`,
     `keyword` là nhãn KWS (`HEY_NEKO`), `phrase` là cách viết gốc tương ứng.
   - `probe.rs`: `WakeProbe` dùng `OnlineRecognizer` của sherpa-onnx với chính encoder, decoder, joiner, `tokens.txt`
     của model KWS (`greedy_search`, tắt endpoint của recognizer). Mọi mẫu đi qua cổng VAD như KWS: cổng mở thì đưa cả
     phần đệm trước như `spot()` đang làm rồi giải mã; mỗi khi chữ đổi thì phát
     `WakeTestEvent::Heard { text, tokens, is_final: false }`; cổng đóng thì phát lần cuối với `is_final: true` (nếu
     chữ không rỗng) rồi reset stream. `text` là chữ của recognizer (`HEY NECK O`), `tokens` là các token nối bằng dấu
     cách (`▁HE Y ▁NE CK ▁O`).
   - Phát `WakeTestEvent::Level(f32)` theo `LevelMeter` như lúc `Listen`.
   - Lệnh `set_mode` đến trong lúc thử thì lưu lại nhưng không xử lý câu; `stop_wake_test` bỏ bộ dò thử và probe, áp chế
     độ đã lưu, reset bộ dò thường. `Paused` trong lúc thử thì dừng thử luôn.
   - Probe chỉ nạp khi bắt đầu thử và giải phóng khi dừng.
   - Không log chữ nghe được ở mức info.
4. `AudioEvent` thêm biến thể `WakeTest(WakeTestEvent)`; `WakeTestEvent { Heard { text, tokens, is_final }, Hit { keyword, phrase }, Level(f32) }`
   xuất ở `lib.rs`. Cập nhật mọi chỗ `match AudioEvent` trong crate này (không sửa crate khác; nếu crate `islet` không
   còn biên dịch vì match thiếu nhánh thì ghi vào Báo cáo, không sửa).
5. `examples/wake_probe.rs`: `cargo run -p islet-audio --example wake_probe -- <file.wav> [--keyword "HEY NEKO"]...
   [--threshold 0.3]`, chạy engine trên file ở chế độ nghe thử và in từng dòng nghe được (chỉ dòng `final`) và từng lần
   bắt được. Thêm một dòng hướng dẫn dùng nó vào doc comment đầu file.
6. `tests/wake_live.rs` (cần model, bỏ qua như `tests/fixtures.rs` khi thiếu):
   - `check_keywords` ra đúng token cho `HEY NEKO`, `HEY NECK`, và báo lỗi cho một `Keyword::Detailed` có token không
     tồn tại.
   - `set_wake` với cách viết hỏng trả lỗi và bộ dò cũ vẫn bắt `tests/fixtures/en_wake_hey_neko_amy.wav`.
   - `set_wake` chỉ còn `["OKAY NEKO"]`: file `en_wake_hey_neko_amy.wav` không đánh thức nữa, `en_wake_okay_neko_amy.wav`
     thì có.
   - Nghe thử trên `en_wake_hey_neko_amy.wav`: có `Hit`, có `Heard` với `is_final: true` và chữ chứa `NE` hoặc `NI`;
     không có `AudioEvent::Wake` và không có `ModeChanged(Listen)`.
   - Làm test chắc chắn, không phụ thuộc thứ tự luồng: lệnh phải tới engine trước khi âm thanh chạy (ví dụ dùng file
     `realtime`, hoặc ghi một file wav tạm có 1 s im lặng ở đầu).

## Kiểm

```sh
cargo fmt --all -- --check
cargo clippy -p islet-audio --all-targets -- -D warnings
cargo test -p islet-audio
cargo run -q -p islet-audio --example wake_probe -- tests/fixtures/en_wake_hi_neko_ryan.wav
```

## Xong khi

- [ ] Ba API ở bước 1–3 đúng tên và hành vi, có test ở bước 6 chạy thật với model (không bị bỏ qua trên máy này)
- [ ] Ví dụ `wake_probe` in được chữ nghe ra và lần bắt được
- [ ] Mọi lệnh ở mục Kiểm chạy qua
- [ ] Đã ghi mục Báo cáo bên dưới, kèm kết quả ví dụ `wake_probe` trên vài file `en_wake_*`

## Báo cáo

**Đã sửa**

- `crates/islet-audio/src/keywords.rs`: thêm `KeywordCheck`, `check_keywords` (dùng chung đường tách token với
  `keywords_buf` qua helper `variants_of`; báo từng cách viết, lỗi chung mới trả `Err`).
- `crates/islet-audio/src/probe.rs` (mới): `WakeProbe` — `OnlineRecognizer` với encoder/decoder/joiner/`tokens.txt` của
  model KWS, `greedy_search`, tắt endpoint; `accept` phát `Heard` khi chữ đổi, `finish` phát `is_final: true` rồi reset.
- `crates/islet-audio/src/engine.rs`: `WakeTestEvent`, `AudioEvent::WakeTest`; `Engine::set_wake`,
  `Engine::start_wake_test`, `Engine::stop_wake_test` (lệnh qua kênh, trả lời tối đa 10 s); `TestState` trong `Core`
  (bộ dò thử, probe, map nhãn→cách viết, chế độ chờ); `process_test`/`test_feed`/`test_close`; `set_mode` lưu lại khi
  đang thử, `Paused` dừng thử; `end_of_input` phát lần cuối của probe; xử lý lệnh mới ở cả hai vòng lặp của `run`.
- `crates/islet-audio/src/lib.rs`: xuất `WakeTestEvent`, `KeywordCheck`, `check_keywords`; thêm `mod probe`.
- `crates/islet-audio/examples/wake_probe.rs` (mới): chạy engine ở chế độ nghe thử trên file, in dòng `final` và lần bắt.
- `crates/islet-audio/tests/wake_live.rs` (mới): 4 test ở bước 6.

**Lệnh kiểm và kết quả** (chạy sau lần sửa cuối)

- `cargo fmt --all -- --check` — qua.
- `cargo clippy -p islet-audio --all-targets -- -D warnings` — qua.
- `cargo test -p islet-audio` — qua: lib unit test, `fixtures` 9/9, `tts` 3/3, `wake_live` 4/4 (chạy thật với model,
  không bị bỏ qua).
- `cargo run -q -p islet-audio --example wake_probe -- tests/fixtures/en_wake_hi_neko_ryan.wav` — in
  `bắt: HIGH_NECO (HIGH NECO)` và `nghe: HIGH NIKO   ( HIGH   N I K O)`.

**Kết quả `wake_probe` trên vài file `en_wake_*`**

| File | Bắt | Nghe (final) |
|---|---|---|
| `en_wake_hey_neko_amy.wav` | `HEY_NICK` (`HEY NICK`) | `PAYNECO` (`PA Y NE CO`) |
| `en_wake_okay_neko_amy.wav` | `OKAY_NEGO` (`OKAY NEGO`) | `OKAY NIKO` (`OKAY N I K O`) |
| `en_wake_hey_neko_ryan.wav` | `HEY_NICKO` (`HEY NICKO`) | `PAIN ECO` (`PA IN E CO`) |
| `en_wake_okay_neko_ryan.wav` | `OKAY_NICKO` (`OKAY NICKO`) | `OKAY NIKO` (`OKAY N I K O`) |
| `en_wake_hi_neko_ryan.wav` | `HIGH_NECO` (`HIGH NECO`) | `HIGH NIKO` (`HIGH N I K O`) |

**Chỗ lệch đề / cần review**

- **Test `set_wake` chỉ còn `["OKAY NEKO"]` không chạy được với model này.** Model KWS nghe `en_wake_okay_neko_amy.wav`
  thành `OKAY_NEGO` (và bản ryan thành `OKAY_NICKO`), không phải `OKAY_NEKO`; đã đo bằng `eval --keyword "OKAY NEKO"`
  (bỏ sót) và bằng `wake_probe` (nghe `OKAY NIKO`). Vì vậy test dùng `["OKAY NEKO", "OKAY NEGO"]` cho file amy: file
  hey không đánh thức, file okay thì có. Nếu muốn đúng nguyên văn đề thì phải dùng một model/fixture khác.
- **KWS cần âm thanh sau từ khoá mới chốt.** Chạy engine trên file gốc (không có đuôi im lặng) thì
  `en_wake_okay_neko_amy.wav` và `en_wake_hi_neko_ryan.wav` không bắt được, dù `WakeDetector` trực tiếp (như `eval`,
  vốn thêm 1 s im lặng ở cuối) thì bắt. Vì vậy test và `wake_probe` thêm 1 s im lặng ở **cuối** file (không phải đầu:
  im lặng ở đầu làm lệch khung đặc trưng, đã đo 0,6–0,95 s đầu thì bắt chập chờn).
- **Crate `islet` không còn biên dịch** vì `crates/islet/src/glue/audio.rs` match `AudioEvent` thiếu nhánh
  `WakeTest(_)` (`cargo check -p islet` báo E0004). Theo đề, không sửa crate khác — cần người làm phần daemon thêm nhánh.
- `Cargo.lock` bị `cargo` cập nhật khi build vì workspace có member mới `crates/islet-acp` (worker khác đang tạo); không
  sửa tay. Nếu worker đó tự cập nhật lock thì phần thêm này trùng với việc của họ.
- `examples/listen.rs` có nhánh `other => …` nên không phải sửa; `WakeTest` ở đó chỉ in bằng `Debug`.
