# T14: lớp 2 chọn được agent (Claude, omp, agy), model, effort, phiên

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Lớp 2 đang chỉ chạy Claude Code. Cho daemon chạy được agent ACP (`omp acp`, `agy acp`, hoặc agent khai trong cấu hình)
qua crate `islet-acp`, và phục vụ phần agent của interface `io.github.hotamago.Islet1.Settings` để cửa sổ cài đặt chọn
agent, model, effort, phiên. Đổi lúc đang chạy, không phải khởi động lại daemon.

## Đọc trước

- `AGENTS.md`
- `docs/design.md`: bảng `io.github.hotamago.Islet1.Settings` (các thành viên `ListAgents`, `GetAgent`, `AgentOptions`,
  `ListSessions`, `SetAgent`, `AgentChanged`), mục "Lớp 2: phiên Claude cố định", "Lớp 2: chọn agent", "Cài đặt và thứ
  tự ưu tiên"
- `crates/islet-acp` (API công khai trong `src/lib.rs`, agent giả `tests/fake_agent.py`)
- `crates/islet-claude/src/session.rs`, `config.rs`, `tests/fake_claude.py`
- `crates/islet/src/glue/claude.rs` (worker hiện tại), `glue/mod.rs`, `core.rs` (`ClaudePort`, `ClaudeEvt`,
  `Input::Claude`, các câu chữ có "Claude"), `bus.rs`, `settings.rs`, `store.rs`, `main.rs`, `config.rs`, `doctor.rs`
- `docs/tasks/T13-daemon-wake-settings.md` (việc trước, đã xong: bảng `setting`, `agent_session`, dịch vụ D-Bus phần từ
  đánh thức; làm phần agent theo cùng kiểu)

## Được sửa

- `crates/islet/src/**`, `crates/islet/Cargo.toml`
- `crates/islet-claude/src/session.rs`, `crates/islet-claude/src/lib.rs` (chỉ để thêm liệt kê phiên), test của nó
- `data/config.example.toml` (thêm mục `[agent]`)
- `tests/extension/real_daemon.py` (chỉ thêm kiểm)

## Không được sửa

- `crates/islet-acp/**`, `crates/islet-audio/**`, `extension/**`, `docs/design.md`.
- Không commit, không push, không cài gì vào hệ thống. Test không chạy `claude`, `omp` hay `agy` thật và không đụng phiên
  Claude thật: chỉ dùng agent giả và thư mục tạm.

## Việc cần làm

1. **Đổi tên trong lõi** cho đúng nghĩa: `ClaudePort` thành `AgentPort`, `ClaudeEvt` thành `AgentEvt`, `Input::Claude`
   thành `Input::Agent`, `no_claude`/`start_claude` thành `no_agent`/`start_agent`. `AgentPort` thêm `fn label(&self) ->
   String` (tên hiển thị của agent đang dùng). Câu chữ người dùng thấy hay nghe mà đang nói "Claude" về lớp 2 thì dùng
   `label` ("Gửi omp…", "omp muốn dùng {tool}", đọc "omp xin dùng {tool}."). Sửa test của lõi theo.
2. **Cấu hình** (`config.rs`, `data/config.example.toml`): mục `[agent]` với `default` (mặc định `"claude"`) và
   `[agent.acp.<id>]` gồm `command` (mảng), `label`, `env` (bảng). Có sẵn `omp` (`["omp", "acp"]`, tên "omp") và `agy`
   (`["agy", "acp"]`, tên "Antigravity"); cấu hình người dùng ghi đè được. Tìm chương trình theo `PATH` rồi
   `~/.local/bin` (daemon chạy dưới systemd --user, `PATH` không có `~/.local/bin`). Giữ nguyên mục `[claude]`.
3. **Liệt kê phiên Claude** (`islet-claude/src/session.rs`): `list_sessions(projects_dir, limit) ->
   Vec<SessionSummary { id, title, cwd, updated_at }>`: các file `*.jsonl` trong mọi thư mục con, mới nhất theo mtime,
   tiêu đề là chữ của tin `user` đầu tiên có nội dung chữ thật (bỏ tin của lệnh, tin meta), gọn một dòng, tối đa 80 ký tự,
   `updated_at` ISO 8601. Có test với thư mục tạm.
4. **Bộ giám sát agent** (`glue/agent.rs`): một task giữ agent đang chạy và:
   - nhận lệnh lớp 2 từ lõi (`send`, `respond`, `interrupt`) và chuyển cho agent đang chạy;
   - nhận yêu cầu từ dịch vụ D-Bus (`list_agents`, `get_agent`, `agent_options`, `list_sessions`, `set_agent`) kèm kênh
     trả lời;
   - biết đang có lượt hay không (từ `send` tới khi xong, lỗi, ngắt hay tiến trình thoát); `set_agent` trong lúc có lượt
     thì trả lỗi `Busy`;
   - sau mỗi thay đổi hay khi mở phiên xong hoặc lỗi thì phát tín hiệu `AgentChanged` (thêm biến thể `UiMsg`).
   Agent đang dùng lấy từ khoá `agent` trong bảng `setting`, không có thì `[agent] default`; agent đã lưu không còn dùng
   được thì `warn` và dùng `default`.
5. **Agent Claude** (`glue/claude.rs` sửa thành một loại agent của bộ giám sát): giữ mọi hành vi đang có (phiên ghim,
   nạp lại khi phiên có lượt mới, cảnh báo phiên đang mở nơi khác). Model từ `agent.claude.model` đè `[claude.process]
   model`; effort từ `agent.claude.effort` thêm `--effort <mức>`. Đổi model hay effort thì đóng tiến trình, lần mở sau
   dùng `--resume`. `AgentOptions`: model `fable`, `opus`, `sonnet` (các tên tắt `claude --help` nêu), `custom_model =
   true`; effort `low`, `medium`, `high`, `xhigh`, `max`.
6. **Agent ACP** (`glue/acp.rs`): dùng `islet_acp::Client`.
   - Mở phiên ghim của agent (`OpenMode::Load`); chưa có, hoặc mở lỗi vì phiên không còn, thì `OpenMode::New` ở
     `default_cwd` rồi ghim id mới.
   - Sau khi mở, áp `agent.<id>.model` và `agent.<id>.effort` bằng `set_option("model", …)` và
     `set_option("thought_level", …)`. Giá trị không còn trong danh sách thì `warn` và bỏ qua.
   - Lần `prompt` đầu tiên sau mỗi lần mở tiến trình gửi thêm một khối chữ `voice_prompt` trước câu hỏi; các lần sau chỉ
     có câu hỏi.
   - Chuyển `Event` thành `AgentEvt` như `glue/claude.rs` làm với Claude: `TextDelta` thành `Delta`, `Thinking` thành
     `Notice("Đang suy nghĩ…")`, `ToolCall` thành `Tool`, `PermissionRequest` thành `Permission`,
     `PermissionCancelled`, `TurnEnded` thành `Done` (bị huỷ thì không báo, như Claude), `TurnFailed` và `Exited` thành
     `Error`.
   - `AgentOptions`: `models` và `efforts` lấy từ lựa chọn có `category` `model` và `thought_level` của phiên đang mở;
     chưa mở thì mở trước (tối đa 30 s). `custom_model = false`.
   - `ListSessions`: `Client::list_sessions`, mới nhất trước, tối đa 50.
7. **`SetAgent`** theo hợp đồng: kiểm `agent` có và dùng được; `model`, `effort` có trong lựa chọn (trừ model gõ tay khi
   `custom_model`); `session` có trong `ListSessions` hoặc là `new`. Lưu vào bảng `setting` (`agent`,
   `agent.<id>.model`, `agent.<id>.effort`) hoặc `agent_session`, rồi áp: đổi agent thì đóng agent cũ, mở phiên ghim của
   agent mới; đổi phiên thì mở phiên đó; `new` thì mở phiên mới ở `default_cwd` và ghim. Trả về như `GetAgent`.
8. **D-Bus** (`bus.rs`): thêm vào interface `io.github.hotamago.Islet1.Settings` đã có các thành viên agent đúng hợp
   đồng (tên, chữ ký, khoá trong `a{sv}`, lỗi `Busy`, `InvalidArgs`, `Failed`).
9. **`doctor.rs`:** dòng agent đang dùng, chương trình tìm thấy ở đâu, và phiên ghim.
10. **Test:**
    - bộ giám sát với agent giả: `crates/islet-acp/tests/fake_agent.py` (khai trong cấu hình test như một agent ACP) và
      `crates/islet-claude/tests/fake_claude.py`; đổi agent lưu và ghim đúng; `Busy` khi đang có lượt; đổi model hay
      effort của agent ACP gửi `session/set_config_option` đúng `configId` (đọc log của agent giả); `voice_prompt` chỉ đi
      kèm lần gửi đầu; câu xin quyền mang tên agent;
    - `list_sessions` của islet-claude;
    - `tests/extension/real_daemon.py` gọi `ListAgents` và `GetAgent` trên daemon thật trong phiên ẩn.

## Kiểm

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
tests/extension/run-headless.sh --real
```

## Xong khi

- [ ] Chạy được lớp 2 bằng agent ACP, đổi agent, model, effort, phiên lúc đang chạy, đúng hợp đồng D-Bus
- [ ] Hành vi cũ với Claude giữ nguyên, test cũ vẫn qua
- [ ] Mọi lệnh ở mục Kiểm chạy qua
- [ ] Đã ghi mục Báo cáo bên dưới

## Báo cáo

**Đã sửa**

- `crates/islet/src/glue/agent.rs` (mới): bộ giám sát agent. Một task giữ agent đang chạy (`Running::Claude` /
  `Running::Acp`), nhận lệnh lớp 2 từ lõi (`send`, `respond`, `interrupt`) và yêu cầu D-Bus (`list_agents`,
  `get_agent`, `agent_options`, `list_sessions`, `set_agent`) kèm kênh trả lời. Theo dõi đang có lượt (`busy`) từ
  `send` tới `Done`/`Error`/ngắt/tiến trình thoát; `set_agent` lúc bận trả `Busy`. Agent đang dùng lấy từ khoá `agent`
  trong bảng `setting`, không có thì `[agent] default`; agent đã lưu không dùng được thì `warn` và dùng `default`.
  Phát `UiMsg::AgentChanged` sau mỗi thay đổi và khi mở phiên xong/lỗi. `catalog()` liệt kê `claude`, `omp`, `agy` và
  agent ACP khai thêm; `resolve_command()` tìm chương trình theo `PATH` rồi `~/.local/bin`. `SetAgent` kiểm agent,
  model/effort (trừ model gõ tay khi `custom_model`), phiên (có trong `ListSessions` hoặc `new`), lưu vào `setting` /
  `agent_session`, rồi áp: đổi agent thì đóng agent cũ và mở phiên ghim của agent mới; đổi phiên thì mở phiên đó;
  `new` thì mở phiên mới ở `default_cwd` và ghim.
- `crates/islet/src/glue/acp.rs` (mới): `AcpAgent` dùng `islet_acp::Client`. Mở phiên ghim bằng `OpenMode::Load`;
  chưa có hoặc mở lỗi thì `OpenMode::New` ở `default_cwd` rồi ghim id mới. Sau khi mở, áp `agent.<id>.model` và
  `agent.<id>.effort` bằng `set_option("model", …)` / `set_option("thought_level", …)`; giá trị không còn trong lựa
  chọn thì `warn` và bỏ qua. Lần `prompt` đầu sau mỗi lần mở tiến trình gửi thêm khối `voice_prompt` trước câu hỏi.
  Chuyển `Event` thành `AgentEvt` như Claude (`TextDelta`→`Delta`, `Thinking`→`Notice("Đang suy nghĩ…")`,
  `ToolCall`→`Tool`, `PermissionRequest`→`Permission`, `PermissionCancelled`, `TurnEnded`→`Done` (bị huỷ thì không
  báo), `TurnFailed`/`Exited`→`Error`). `AgentOptions` lấy từ `category` `model` / `thought_level` của phiên đang mở
  (chưa mở thì mở trước, hạn bắt tay 30 s), `custom_model = false`. `ListSessions` dùng `Client::list_sessions`, mới
  nhất trước, tối đa 50.
- `crates/islet/src/glue/claude.rs`: `ClaudeAgent` là một loại agent của bộ giám sát, giữ nguyên hành vi cũ (phiên
  ghim, nạp lại khi phiên có lượt mới, cảnh báo phiên đang mở nơi khác). Model từ `agent.claude.model` đè
  `[claude.process] model`; effort thêm `--effort <mức>`. Đổi model/effort thì đóng tiến trình, lần mở sau dùng
  `--resume`. `AgentOptions`: model `fable`, `opus`, `sonnet`, `custom_model = true`; effort `low`, `medium`, `high`,
  `xhigh`, `max`. `find`/`exists`/`proc_config` giữ cho CLI và doctor.
- `crates/islet/src/core.rs`: đổi tên `ClaudePort`→`AgentPort` (thêm `label()`), `ClaudeEvt`→`AgentEvt`,
  `Input::Claude`→`Input::Agent`, `Ports.claude`→`Ports.agent`, `claude_enabled`→`agent_enabled`,
  `TimerKind::ClaudeGrace`→`AgentGrace`, `Pending::Permission { claude_id }`→`agent_id`, `send_to_claude`→
  `send_to_agent`, `on_claude`→`on_agent`, `abort_claude_work`→`abort_agent_work`. Câu chữ người dùng thấy/nghe dùng
  `label`: "Gửi {label}…", "{label} muốn dùng {tool}", "{label} xin dùng {tool}.". Test lõi đổi theo, thêm test
  `permission_message_uses_agent_label`.
- `crates/islet/src/config.rs`: mục `[agent]` với `default` (mặc định `"claude"`) và `[agent.acp.<id>]` gồm `command`,
  `label`, `env`. Có sẵn `omp` (`["omp","acp"]`, tên "omp") và `agy` (`["agy","acp"]`, tên "Antigravity"); cấu hình
  người dùng ghi đè được (gộp theo id). Giữ nguyên `[claude]`. Test mặc định và ghi đè.
- `crates/islet/src/bus.rs`: thêm vào interface `io.github.hotamago.Islet1.Settings` các thành viên agent đúng hợp
  đồng: `ListAgents() -> a(ssbs)`, `GetAgent() -> a{sv}`, `AgentOptions() -> a{sv}`, `ListSessions() -> a(ssss)`,
  `SetAgent(a{sv}) -> a{sv}`, tín hiệu `AgentChanged(a{sv})`. Lỗi `Busy`/`InvalidArgs`/`Failed` qua `SettingsError`.
  `UiMsg` thêm `AgentChanged`, `run_emitter` phát tín hiệu.
- `crates/islet/src/settings.rs`: bỏ `#[allow(dead_code)]` cho khoá agent; `invalid`/`failed` thành `pub(crate)`;
  thêm `From<AgentError> for SettingsError`.
- `crates/islet/src/main.rs`: dựng bộ giám sát agent (`glue::start_agent`) và truyền `AgentControl` cho
  `SettingsIface`; `Ports.agent`; câu "lớp 2 (Claude)" trong `islet nlu` đổi thành "lớp 2 (agent)".
- `crates/islet/src/doctor.rs`: mục "Lớp 2 (agent)" in agent đang dùng, chương trình tìm thấy ở đâu (hoặc lý do không
  dùng được) và phiên ghim; giữ kiểm `--version` và `extra_args` khi agent đang dùng là Claude.
- `crates/islet/Cargo.toml`: thêm `islet-acp` (path) và `tempfile` (dev-dependency cho test bộ giám sát).
- `crates/islet-claude/src/session.rs`: `SessionSummary { id, title, cwd, updated_at }` và
  `list_sessions(projects_dir, limit)`: mọi file `*.jsonl` trong các thư mục con, mới nhất theo mtime, tiêu đề là chữ
  của tin `user` đầu tiên có nội dung chữ thật (bỏ tin lệnh/meta), gọn một dòng, tối đa 80 ký tự, `updated_at` ISO
  8601 (UTC). Test với thư mục tạm (thứ tự mới nhất, tiêu đề, cwd, giới hạn, cắt 80 ký tự).
- `crates/islet-claude/src/lib.rs`: re-export `list_sessions`, `SessionSummary`.
- `data/config.example.toml`: thêm mục `[agent]` và ví dụ `[agent.acp.omp]`.
- `tests/extension/real_daemon.py`: thêm kiểm `ListAgents` (có `claude`, `omp`, `agy`; mỗi mục có tên và chi tiết) và
  `GetAgent` (đủ khoá, agent mặc định `claude`) trên daemon thật trong phiên ẩn.
- `docs/tasks/T14-daemon-agents.md`: đổi trạng thái và ghi báo cáo này.

**Lệnh kiểm và kết quả** (chạy sau lần sửa cuối)

- `cargo fmt --all -- --check` — qua.
- `cargo clippy --workspace --all-targets -- -D warnings` — qua.
- `cargo test --workspace` — qua: `islet` 72 unit test (gồm 6 test bộ giám sát với agent giả), `islet-claude` 21 test
  (gồm 2 test `list_sessions`), các crate khác cũng qua.
- `tests/extension/run-headless.sh --real` — qua, `TỔNG: 83/83 đạt`, gồm 4 kiểm mới của phần agent.

**Chỗ cần review / ghi chú**

- `no_agent()` (đổi tên từ `no_claude`) là cổng lõi khi lớp 2 tắt: nó giữ kênh lệnh để bộ giám sát còn sống và phục
  vụ interface cài đặt (`--no-claude` / `[claude] enabled = false`). Khi lớp 2 tắt, `ListAgents` báo mọi agent không
  dùng được, `GetAgent` vẫn trả trạng thái, `SetAgent`/`AgentOptions`/`ListSessions` trả `Failed`.
- `SetAgent` đổi cả agent lẫn phiên trong một lời gọi thì mở phiên ghim của agent mới trước rồi mới mở phiên được
  chọn (hai lần mở). Nếu mở phiên được chọn lỗi, agent mới đã được áp trong bộ nhớ nhưng chưa lưu vào `setting`;
  lần khởi động sau quay về agent cũ. Có thể kiểm phiên trước khi đổi agent nếu cần chặt hơn.
- `islet session pin --agent <id>` vẫn chỉ tìm phiên trong `~/.claude/projects` (hành vi cũ); ghim phiên ACP bằng CLI
  chưa làm, chỉ ghim qua `SetAgent`/`session` trong cửa sổ cài đặt.
- `updated_at` của `list_sessions` (Claude) là ISO 8601 UTC; `ListSessions` của ACP giữ nguyên chuỗi agent trả về.
- Test chỉ dùng agent giả (`fake_agent.py`, `fake_claude.py`) và thư mục tạm; không chạy `claude`, `omp`, `agy` thật.
- Trong worktree có thay đổi của worker khác ở `extension/**`, `crates/islet-audio/**`, `crates/islet-acp/**`,
  `docs/design.md`, `docs/tasks/T09…T13`, `T15`; tôi không sửa các file đó.

## Review

- `SetAgent` đổi agent kèm phiên: agent mới giờ được lưu ngay sau khi đổi, phát `AgentChanged`, rồi mới mở phiên. Mở
  phiên lỗi thì agent đang chạy và agent đã lưu vẫn khớp nhau. Test `switch_is_saved_even_if_the_chosen_session_is_missing`.
- Đổi riêng effort (hoặc model) của agent ACP từng mở lại cả tiến trình khi lựa chọn kia đang rỗng (mất khoảng 25 s
  với omp). Giờ chỉ gọi `set_config_option` cho lựa chọn vừa đổi; chỉ mở lại khi một lựa chọn được đặt về rỗng.
  Test `changing_only_effort_keeps_the_process`.
- Thử thật (bus D-Bus riêng, DB tạm, thư mục làm việc vứt đi): omp mở phiên 0,3 s, đổi model sang VitaCode và effort
  ngay, trả lời sau 2,6 s; agy mở phiên 1,5 s, trả lời sau 5,7 s; `ListSessions` của cả hai chạy được. Model mặc định
  của omp trên máy là model cục bộ: khi server đó không chạy, omp im lặng và thử lại mãi, hòn đảo đứng ở "đang nghĩ"
  tới khi người dùng huỷ.
- Thêm: omp gặp model lỗi thì tự thử lại và chỉ gửi `_omp/retry/start`, nên hòn đảo đứng mãi ở "đang nghĩ". Client ACP
  nay phát `Event::Retry` cho `_<agent>/retry/start` của phiên mình; hòn đảo hiện "omp thử lại 2/10: <lỗi>". Test
  `retry_notification_of_this_session_becomes_an_event` (kịch bản `retry` của agent giả) và `retry_notice_is_short`.
