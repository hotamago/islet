# T13: daemon lưu cài đặt, đổi từ đánh thức và nghe thử qua D-Bus

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Daemon phục vụ phần từ đánh thức của interface `io.github.hotamago.Islet1.Settings` (cửa sổ cài đặt đã viết xong và
gọi đúng interface này), lưu cài đặt vào SQLite đè lên `config.toml`, và đổi cấu trúc bảng phiên ghim thành theo từng
agent. Phần agent của interface là việc sau (T14), không làm ở đây.

## Đọc trước

- `AGENTS.md`
- `docs/design.md`: bảng `io.github.hotamago.Islet1.Settings` (các thành viên về từ đánh thức: `GetWake`,
  `CheckKeywords`, `SetWake`, `StartWakeTest`, `StopWakeTest`, `WakeTest*`), mục "Lớp 2: chọn agent" (đoạn "Ghim phiên
  theo agent"), mục "Cài đặt và thứ tự ưu tiên"
- `docs/tasks/T10-wake-live-test.md` và API đã có trong `crates/islet-audio`: `check_keywords`, `Engine::set_wake`,
  `Engine::start_wake_test`, `Engine::stop_wake_test`, `AudioEvent::WakeTest`
- `crates/islet/src/store.rs`, `bus.rs`, `main.rs`, `glue/audio.rs`, `glue/mod.rs`, `glue/claude.rs`, `config.rs`,
  `doctor.rs`, phần đầu `core.rs` (các `Port`, `Input`, `UiMsg`)
- Lỗi D-Bus tự đặt tên với zbus 5: `#[derive(zbus::DBusError)]`

## Được sửa

- `crates/islet/src/store.rs`, `bus.rs`, `main.rs`, `glue/audio.rs`, `glue/mod.rs`, `glue/claude.rs` (chỉ chỗ gọi API
  phiên ghim), `doctor.rs`, `config.rs` (nếu cần hàm phụ)
- `crates/islet/src/settings.rs` (tạo mới)
- `crates/islet/Cargo.toml` (chỉ nếu cần thêm tính năng của crate đã có)
- `tests/extension/real_daemon.py` (chỉ thêm kiểm, không bỏ kiểm cũ)

## Không được sửa

- Mọi file khác, đặc biệt `core.rs` (ngoài thêm biến thể `UiMsg` nếu `UiMsg` nằm ở `bus.rs`), crate `islet-audio`,
  `islet-acp`, `islet-claude`, `extension/**`, `docs/design.md`.
- Không commit, không push, không cài gì vào hệ thống. Không chạy daemon thật trên bus phiên thật ngoài cách
  `run-headless.sh --real` vẫn làm (nó dùng bus riêng của phiên ẩn).

## Việc cần làm

1. **SQLite** (`store.rs`), thêm migration thứ hai, không sửa migration cũ:
   - Tạo `agent_session (agent TEXT PRIMARY KEY, id TEXT NOT NULL, cwd TEXT NOT NULL, pinned_at TEXT NOT NULL)`, chép
     dòng của `claude_session` sang với `agent = 'claude'`, xoá `claude_session`.
   - Tạo `setting (key TEXT PRIMARY KEY, value TEXT NOT NULL)`, giá trị là JSON.
   - API: `pinned_session(agent)`, `pin_session(agent, id, cwd)`, `unpin_session(agent)`, `setting(key) ->
     Option<serde_json::Value>`, `set_setting(key, &Value)`, `delete_setting(key)`. Sửa mọi chỗ gọi (`glue/claude.rs`
     dùng `"claude"`; lệnh `islet session …` trong `main.rs` thêm `--agent <id>`, mặc định `claude`).
   - Test: DB ở phiên bản 1 có phiên ghim, mở lại thì thành dòng `claude` của `agent_session`; đọc ghi `setting`.
2. **`settings.rs`:** hằng tên khoá (`wake.keywords`, `wake.threshold`, và để sẵn `agent`, `agent.<id>.model`,
   `agent.<id>.effort` cho T14). Hàm tính cấu hình từ đánh thức hiệu lực: lấy `[audio.wake]` của `config.toml` rồi đè
   `keywords` (mỗi chuỗi là `Keyword::Phrase`) và `threshold` từ bảng `setting`. Giá trị đã lưu mà `check_keywords` báo
   lỗi hoặc ngưỡng ngoài 0,05–0,95 thì ghi `warn` và dùng giá trị của `config.toml`, không dừng daemon. Có test.
3. **Nối engine** (`glue/audio.rs`): engine khởi động với cấu hình hiệu lực ở bước 2. Đưa ra một tay cầm cho dịch vụ
   cài đặt (ví dụ `WakeControl`): kiểm cách viết, áp cấu hình mới (`Engine::set_wake`), bắt đầu và dừng nghe thử, và biết
   đang thử hay không. Sự kiện `AudioEvent::WakeTest(…)` không đi vào lõi mà thành tín hiệu D-Bus (thêm biến thể vào
   `UiMsg` và `run_emitter`). Lõi đổi chế độ sang `Listen` trong lúc đang thử (ví dụ bấm phím tắt) thì dừng thử trước và
   phát `WakeTestStopped("Islet được gọi nên dừng nghe thử")`.
4. **D-Bus** (`bus.rs`, `main.rs`): interface `io.github.hotamago.Islet1.Settings` phục vụ ở cùng object
   `/io/github/hotamago/Islet`, gồm đúng các thành viên về từ đánh thức trong `docs/design.md`, đúng tên, chữ ký, ý nghĩa:
   - `GetWake`, `CheckKeywords`, `SetWake` (kiểm hết rồi mới lưu và áp; `reset: true` xoá khoá đã lưu rồi áp cấu hình từ
     `config.toml`; trả về như `GetWake`), `StartWakeTest`, `StopWakeTest`, và bốn tín hiệu `WakeTestHeard`,
     `WakeTestHit`, `WakeTestLevel`, `WakeTestStopped`.
   - Lỗi: `org.freedesktop.DBus.Error.InvalidArgs` khi giá trị sai (câu báo kể ra cách viết hỏng và lý do),
     `io.github.hotamago.Islet.Error.Busy` khi `StartWakeTest` lúc trạng thái lõi khác `idle`, `Failed` khi lớp âm thanh
     không chạy (`--no-audio` hay engine lỗi).
   - Nghe thử tự dừng sau 120 s (phát `WakeTestStopped("timeout")`) và khi tiến trình đã gọi `StartWakeTest` rời bus
     (theo dõi tên unique của người gọi lấy từ header).
   - Không ghi chữ nghe được ở mức info.
   Tách phần logic khỏi lớp zbus (một struct dịch vụ có hàm thường) để test được không cần bus.
5. **`doctor.rs`:** dòng từ đánh thức cho biết đang dùng cách viết của cửa sổ cài đặt hay của `config.toml`, và báo nếu
   giá trị đã lưu bị bỏ vì lỗi.
6. **Kiểm tích hợp:** thêm vào `tests/extension/real_daemon.py` một đoạn gọi `GetWake`, `CheckKeywords(["HEY NEKO",
   "HÂY"])`, `SetWake` với ngưỡng mới rồi `reset`, kiểm giá trị trả về đúng (daemon thật trong phiên ẩn chạy
   `--no-audio` hay không thì xem file; nếu không có âm thanh thì kiểm các lời gọi cần engine trả `Failed`).

## Kiểm

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
tests/extension/run-headless.sh --real
```

## Xong khi

- [ ] Migration, API store, settings hiệu lực, D-Bus phần từ đánh thức đúng hợp đồng, có test
- [ ] Mọi lệnh ở mục Kiểm chạy qua
- [ ] Đã ghi mục Báo cáo bên dưới

## Báo cáo

**Đã sửa**

- `crates/islet/src/store.rs`: migration 2 (`agent_session` chép dòng `claude_session` rồi xoá bảng cũ, `setting`
  khoá/giá trị JSON); API `pinned_session(agent)`, `pin_session(agent, id, cwd)`, `unpin_session(agent)`,
  `setting`, `set_setting`, `delete_setting`. Test: ghim theo từng agent, migration từ DB phiên bản 1, đọc ghi cài đặt.
- `crates/islet/src/settings.rs` (mới): hằng khoá `wake.keywords`, `wake.threshold`, `agent`, `agent.<id>.model`,
  `agent.<id>.effort`; `wake_settings` lấy `[audio.wake]` rồi đè giá trị đã lưu (kiểm bằng `check_keywords`, ngưỡng
  0,05–0,95; giá trị hỏng thì `warn` và dùng `config.toml`); `SettingsService` (logic thuần, test không cần bus) cho
  `GetWake`, `CheckKeywords`, `SetWake` (kiểm hết rồi lưu và áp, `reset` xoá khoá), `StartWakeTest`/`StopWakeTest`;
  `SettingsError` với `Busy` tên riêng và lỗi chuẩn D-Bus. Test: không có/ có giá trị lưu, keyword hỏng, ngưỡng ngoài
  khoảng, lưu/reset, lỗi `InvalidArgs`, `Busy`/`Failed`.
- `crates/islet/src/glue/audio.rs`: `WakeControl` (kiểm cách viết, `apply` = `Engine::set_wake`, `start_test` +
  hẹn giờ 120 s, `stop`/`stop_if`, `testing`, `core_mode`); engine khởi động với cấu hình hiệu lực; `AudioEvent::WakeTest`
  thành `UiMsg::WakeTest*` (không vào lõi, không log chữ nghe được ở mức info); lõi sang `Listen` lúc đang thử thì dừng
  thử và phát `WakeTestStopped("Islet được gọi nên dừng nghe thử")`.
- `crates/islet/src/bus.rs`: interface `io.github.hotamago.Islet1.Settings` ở cùng object, đúng các thành viên phần từ
  đánh thức; `StartWakeTest` lấy tên unique người gọi từ header và theo dõi `NameOwnerChanged` để dừng khi họ rời bus;
  `UiMsg` thêm bốn biến thể, `run_emitter` phát trên interface cài đặt.
- `crates/islet/src/main.rs`: phục vụ interface cài đặt, dựng `WakeControl` (kể cả `--no-audio`), engine dùng cấu hình
  hiệu lực; `islet session show|pin|new` thêm `--agent <id>` (mặc định `claude`).
- `crates/islet/src/glue/claude.rs`, `glue/mod.rs`: gọi API phiên ghim theo `"claude"`; `start_audio` trả thêm
  `WakeControl`.
- `crates/islet/src/doctor.rs`: dòng từ đánh thức dùng cấu hình hiệu lực, ghi rõ "cách viết của cửa sổ cài đặt" hay
  "của config.toml", và `warn` từng giá trị đã lưu bị bỏ.
- `crates/islet/Cargo.toml`: thêm `serde_json = "1"` (giá trị cài đặt là JSON; các crate khác trong workspace đã dùng).
- `tests/extension/real_daemon.py`: thêm đoạn gọi `GetWake`, `CheckKeywords(["HEY NEKO", "HÂY"])`, `SetWake` ngưỡng
  0,55 rồi `GetWake`, `SetWake` ngưỡng 2,0 (mong `InvalidArgs`), `SetWake` `reset`, `StartWakeTest` (daemon chạy
  `--no-audio`, mong `Failed`).

**Lệnh kiểm và kết quả** (chạy sau lần sửa cuối)

- `cargo fmt --all -- --check` — qua.
- `cargo clippy --workspace --all-targets -- -D warnings` — qua.
- `cargo test --workspace` — qua: `islet` 64 unit test (gồm 9 test mới của `settings`/`store`), các crate khác cũng
  qua (`islet-audio` `wake_live` 4/4 chạy thật với model).
- `tests/extension/run-headless.sh --real` — qua, `TỔNG: 79/79 đạt`, gồm 11 kiểm mới của phần cài đặt từ đánh thức.
- `islet doctor` với `XDG_DATA_HOME`/`XDG_CONFIG_HOME` tạm: dòng từ đánh thức ghi "cách viết của config.toml"; khi
  chèn `wake.threshold = 0.99` thì báo `!` đúng lý do và vẫn dùng `config.toml`.

**Chỗ cần review / ghi chú**

- `serde_json` là phụ thuộc mới của crate `islet` (đề chỉ cho thêm tính năng của crate đã có). Cần nó để lưu giá trị
  JSON trong bảng `setting`; `serde_json` đã có trong workspace (islet-audio, islet-claude, islet-acp).
- `custom` = true chỉ khi giá trị đã lưu thực sự được dùng; giá trị lưu hỏng bị bỏ thì `custom` = false (cửa sổ cài
  đặt hiện "Đang dùng mặc định" đúng với cái đang chạy).
- Nếu `check_keywords` lỗi chung (thiếu model), cách viết đã lưu được giữ nguyên kèm `warn` thay vì rơi về
  `config.toml`: không kiểm được thì không kết luận là hỏng; lớp âm thanh sẽ báo lỗi model riêng.
- `CheckKeywords` với model BPE mặc định chấp nhận gần như mọi chuỗi (`HÂY` ra `▁ H <unk> Y`, `<unk>` có trong
  `tokens.txt`), nên kiểm tích hợp chỉ khẳng định `HEY NEKO` ra `▁HE Y …` và `HÂY` có kết quả dùng được; muốn có ca
  lỗi từng cách viết phải dùng `Keyword::Detailed` với token lạ (như `wake_live` đang làm), mà `CheckKeywords` chỉ
  nhận chuỗi.
- Người gọi `StartWakeTest` rời bus thì phát `WakeTestStopped("")` (dừng bình thường), không phải câu báo lỗi.
- Trong worktree có thay đổi của worker khác ở `extension/**`, `crates/islet-audio/**`, `crates/islet-acp/**`; tôi
  không sửa các file đó.
