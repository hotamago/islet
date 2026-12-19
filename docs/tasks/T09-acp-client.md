# T09: crate islet-acp, client Agent Client Protocol

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Viết crate mới `crates/islet-acp`: client giữ một tiến trình agent ACP (`omp acp`, `agy acp`) cho một phiên, giống
cách `crates/islet-claude` giữ tiến trình `claude`. Daemon sẽ dùng nó để lớp 2 chạy omp hoặc agy thay cho Claude Code
(việc nối vào daemon là việc khác, không làm ở đây).

## Đọc trước

- `AGENTS.md`
- `docs/design.md`, mục "Lớp 2: chọn agent" (những điều đã kiểm trên omp và agy thật)
- `crates/islet-claude/src/client.rs`, `error.rs`, `lib.rs`, `tests/client.rs`, `tests/fake_claude.py`: mẫu để bắt chước
  (actor chạy trong task tokio, kênh lệnh, kênh sự kiện, test với agent giả viết bằng Python)
- Đặc tả ACP: https://agentclientprotocol.com/protocol/overview (các trang Initialization, Session Setup, Prompt Turn,
  Tool Calls, Session Config Options, Session List)
- Kiểu dữ liệu: crate `agent-client-protocol-schema` 1.26, module `v1` (đã có trong `~/.cargo/registry/src/*/agent-client-protocol-schema-1.26.0/src/v1`).
  Đã kiểm: các kiểu `InitializeResponse`, `ListSessionsResponse`, `LoadSessionResponse`, `SessionNotification` đọc được
  mọi phản hồi thật trong `crates/islet-acp/tests/fixtures/`
- `crates/islet-acp/tests/fixtures/*`: phản hồi thật của omp và agy (đã làm sạch). `*.notifs.jsonl` là các
  `session/update` lúc `session/load` phát lại lịch sử

## Được sửa

- `crates/islet-acp/**` (tạo mới; không sửa các file trong `tests/fixtures/`)
- `Cargo.lock`

## Không được sửa

- Mọi file khác, đặc biệt `crates/islet`, `crates/islet-claude`, `Cargo.toml` gốc (workspace đã gồm `crates/*`).
- Không commit, không push, không cài gì vào hệ thống.
- Test không được chạy `omp` hay `agy` thật: chỉ dùng agent giả.

## Việc cần làm

1. `Cargo.toml` theo mẫu `crates/islet-claude/Cargo.toml` (các trường `.workspace = true`). Phụ thuộc:
   `agent-client-protocol-schema = { version = "1.26", default-features = false }`, `serde`, `serde_json`, `thiserror`,
   `tokio` (process, io-util, sync, time, rt, macros), `tracing`. Không dùng crate `agent-client-protocol` (SDK lớn,
   không cần).
2. Lớp JSON-RPC 2.0 tự viết, mỗi tin một dòng JSON qua stdin/stdout của tiến trình con:
   - Gửi request có `id` số tăng dần, chờ phản hồi đúng `id` (có hạn giờ `request_timeout`).
   - Nhận notification `session/update` và request từ agent (`session/request_permission`; method khác thì trả lỗi
     `-32601`).
   - Dòng không phải JSON thì bỏ qua và log ở mức debug.
   - Giữ 4 KB stderr cuối của tiến trình để báo khi nó thoát.
3. API công khai (tên và kiểu đúng như sau; tài liệu `///` tiếng Việt như các crate khác):

   ```rust
   pub struct AcpConfig {
       pub command: Vec<String>,          // chương trình và đối số, ví dụ ["omp", "acp"]
       pub env: Vec<(String, String)>,
       pub startup_timeout: Duration,     // mặc định 30 s: initialize + mở phiên
       pub request_timeout: Duration,     // mặc định 30 s cho request thường (không áp cho session/prompt)
   }
   pub enum OpenMode { New, Load(String) }   // Load: id phiên có sẵn
   pub struct SessionInfo {
       pub session_id: String,
       pub cwd: PathBuf,
       pub agent_name: String,            // agentInfo.name, trống nếu agent không gửi
       pub agent_version: String,
   }
   pub struct ConfigOption {
       pub id: String,
       pub name: String,
       pub category: Option<String>,      // "model", "thought_level", "mode"…
       pub current: String,
       pub choices: Vec<(String, String)>,  // (value, name)
   }
   pub struct SessionSummary { pub id: String, pub title: String, pub cwd: PathBuf, pub updated_at: String }
   pub enum StopReason { EndTurn, Cancelled, MaxTokens, Refusal, Other(String) }
   pub enum Event {
       TurnStarted,
       TextDelta(String),                 // agent_message_chunk có content text
       Thinking,                          // agent_thought_chunk đầu tiên của lượt (chỉ phát một lần mỗi lượt)
       ToolCall { id: String, title: String, kind: String },
       ToolCallDone { id: String, failed: bool },   // tool_call_update có status completed hoặc failed
       PermissionRequest { request_id: String, title: String, detail: String },
       PermissionCancelled { request_id: String },
       OptionsChanged(Vec<ConfigOption>), // config_option_update
       TurnEnded { stop: StopReason, text: String },  // text: mọi TextDelta của lượt nối lại
       TurnFailed(String),                // session/prompt trả lỗi JSON-RPC
       Exited { code: Option<i32>, stderr: String },
   }
   pub struct Client { … }
   impl Client {
       pub async fn open(cfg: AcpConfig, cwd: PathBuf, mode: OpenMode)
           -> Result<(Client, tokio::sync::mpsc::UnboundedReceiver<Event>), Error>;
       pub fn info(&self) -> &SessionInfo;
       pub fn options(&self) -> Vec<ConfigOption>;          // bản mới nhất (cập nhật theo phản hồi và config_option_update)
       pub fn option_by_category(&self, category: &str) -> Option<ConfigOption>;
       pub async fn set_option(&self, category: &str, value: &str) -> Result<(), Error>;
       pub async fn list_sessions(&self) -> Result<Vec<SessionSummary>, Error>;
       pub async fn prompt(&self, blocks: Vec<String>) -> Result<(), Error>;  // mỗi chuỗi là một ContentBlock text
       pub async fn respond(&self, request_id: &str, allow: bool) -> Result<(), Error>;
       pub async fn cancel(&self) -> Result<(), Error>;
       pub fn is_busy(&self) -> bool;
       pub fn pid(&self) -> Option<u32>;
       pub async fn shutdown(self);
   }
   ```

4. Hành vi bắt buộc:
   - `open`: chạy `command` với `cwd`, `kill_on_drop`, stdin/stdout piped, stderr piped. Gửi `initialize` với
     `protocolVersion: 1`, `clientCapabilities` không khai `fs` và `terminal` (đều false), `clientInfo` tên `islet`.
     Rồi:
     - `OpenMode::New`: `session/new` với `cwd` và `mcpServers: []`.
     - `OpenMode::Load(id)`: nếu `agentCapabilities.sessionCapabilities.resume` có mặt thì `session/resume`, không thì
       `session/load` (cần `loadSession: true`, không có thì lỗi). Mọi `session/update` đến trước phản hồi của
       `session/load` là lịch sử phát lại: bỏ qua, không biến thành `Event`.
     - Lấy `configOptions` từ phản hồi. Quá `startup_timeout` thì giết tiến trình và trả `Error::Startup`.
   - `set_option(category, value)`: tìm lựa chọn có `category` đó (không so `id`), kiểm `value` có trong `choices`
     (không có thì `Error::InvalidOption`), gửi `session/set_config_option` với `configId` là `id` của lựa chọn, cập
     nhật bản lưu từ `configOptions` trong phản hồi.
   - `list_sessions`: `session/list` (không gửi `cwd`), theo `nextCursor` tới khi hết hoặc đủ 200 phiên. `title` trống
     nếu agent không gửi.
   - `prompt`: đang có lượt thì `Error::Busy`. Gửi `session/prompt` không chờ phản hồi trong hàm này (trả ngay khi đã
     gửi), phát `TurnStarted`. Phản hồi của `session/prompt` đến sau thì phát `TurnEnded` với `stopReason`, hoặc
     `TurnFailed` nếu là lỗi.
   - `respond(request_id, allow)`: `request_id` là `id` JSON-RPC của request `session/request_permission` (đổi thành
     chuỗi). Đồng ý: chọn lựa chọn `kind = allow_once`, không có thì lựa chọn `allow_*` đầu tiên. Từ chối: `reject_once`,
     không có thì `reject_*` đầu tiên. Trả `{"outcome":{"outcome":"selected","optionId":…}}`.
   - `PermissionRequest.title` là `toolCall.title` (trống thì `toolCall.kind`); `detail` là `rawInput` rút gọn: chuỗi
     JSON một dòng, cắt còn 200 ký tự.
   - `cancel`: gửi notification `session/cancel`. Mọi câu xin quyền đang chờ được trả `{"outcome":{"outcome":"cancelled"}}`
     và phát `PermissionCancelled`. Lượt kết thúc khi agent trả `stopReason: cancelled`.
   - Tiến trình thoát: phát `Exited` với mã và stderr. Lượt đang chạy thì phát `TurnFailed` trước.
   - Không log chữ người dùng hay chữ agent ở mức info (chỉ debug).
5. `tests/fake_agent.py`: agent ACP giả, chạy bằng `python3 -I`. Kịch bản chọn bằng biến môi trường
   `FAKE_ACP_SCENARIO`: trả lời thường (vài `agent_message_chunk` rồi `end_turn`), có `agent_thought_chunk` và
   `tool_call`, xin quyền (chờ client trả lời, phát chữ khác nhau theo optionId nhận được), lượt dài chờ `session/cancel`
   rồi trả `cancelled`, `session/load` có phát lại lịch sử, chết giữa lượt (thoát mã 3, in gì đó ra stderr). Dùng
   `configOptions` giống fixture của omp (`category` `model` với id `model`, `thought_level` với id `thinking`).
   Ghi mọi tin nhận được ra file nếu có `FAKE_ACP_LOG` để test kiểm client gửi gì.
6. `tests/client.rs` (tokio test, theo mẫu `crates/islet-claude/tests/client.rs`): mỗi hành vi ở bước 4 một test.
   Thêm `tests/fixtures.rs`: đọc từng fixture bằng kiểu của crate schema (đã biết là đọc được) và bằng phần chuyển đổi
   của crate này (ví dụ `ConfigOption` từ `configOptions` của omp và agy: omp có `thought_level` id `thinking`, agy id
   `thought_level`; danh sách phiên agy có tiêu đề).

## Kiểm

```sh
cargo fmt --all -- --check
cargo clippy -p islet-acp --all-targets -- -D warnings
cargo test -p islet-acp
cargo test --workspace
```

## Xong khi

- [ ] API đúng như bước 3, hành vi đúng như bước 4, mỗi hành vi có test
- [ ] Test không gọi omp hay agy thật
- [ ] Mọi lệnh ở mục Kiểm chạy qua
- [ ] Đã ghi mục Báo cáo bên dưới

## Báo cáo

Đã làm:

- Tạo crate `crates/islet-acp`: `Cargo.toml`, `src/lib.rs`, `src/error.rs`, `src/protocol.rs`, `src/client.rs`.
  Lớp JSON-RPC 2.0 tự viết (mỗi tin một dòng), actor chạy trong task tokio, kênh lệnh và kênh sự kiện.
- `tests/fake_agent.py`: agent ACP giả chạy bằng `python3 -I`, kịch bản qua `FAKE_ACP_SCENARIO` (normal,
  thought_tool, permission, long, crash, options, garbage, unknown_request, load, no_load, hang_init,
  hang_set_option), ghi mọi tin nhận được ra `FAKE_ACP_LOG`.
- `tests/client.rs`: 20 test cho các hành vi ở bước 4 (open New/Load/resume/không hỗ trợ, prompt, Busy, Thinking
  một lần, tool, xin quyền cho phép/từ chối/huỷ, title và detail, set_option theo category, list_sessions theo
  cursor, config_option_update, tiến trình chết, dòng rác, request lạ, quá hạn bắt tay, quá hạn request,
  shutdown, thiếu chương trình).
- `tests/fixtures.rs`: 4 test đọc fixture omp/agy bằng kiểu của crate schema và phần chuyển đổi của crate
  (`ConfigOption` từ `configOptions`, `SessionSummary` từ `session/list`, `SessionNotification` từ `*.notifs.jsonl`).
- `Cargo.lock`: thêm `agent-client-protocol-schema` 1.26 và các phụ thuộc của nó.

Lệnh kiểm:

- `cargo fmt --all -- --check`: qua (exit 0).
- `cargo clippy -p islet-acp --all-targets -- -D warnings`: qua.
- `cargo test -p islet-acp`: qua, 24 test (20 ở `tests/client.rs`, 4 ở `tests/fixtures.rs`).
- `cargo test --workspace`: **không qua**, lỗi ngoài phạm vi: `crates/islet/src/glue/audio.rs:66` không xử lý
  `AudioEvent::WakeTest(_)` do `crates/islet-audio/src/engine.rs` vừa thêm biến thể này (worker T10 đang sửa).
  `cargo test --workspace --exclude islet` cũng hỏng ở `crates/islet-audio/tests/wake_live.rs` (test mới của
  worker T10). `cargo test -p islet-claude -p islet-nlu` qua.

Chỗ còn nghi ngờ / chưa làm:

- `ToolCallDone` chỉ phát từ `tool_call_update` có status completed/failed đúng như đề; fixture agy có `tool_call`
  mang status completed mà không có `tool_call_update` nên trường hợp đó không phát `ToolCallDone`.
- `set_option` với lựa chọn kiểu boolean gửi `{"type":"boolean","value":bool}`; đề chỉ nói value là chuỗi, phần
  này suy ra từ kiểu của crate schema.
- `open` với `OpenMode::Load` đặt cờ bỏ qua `session/update` cho cả `session/resume` (resume không phát lại, bỏ
  qua tin đến trước phản hồi là an toàn).
- `cancel` khi không có lượt vẫn gửi `session/cancel` (đề không cấm).
- Chưa nối vào daemon (đề nói việc khác).
