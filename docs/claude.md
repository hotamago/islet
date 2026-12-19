# Lớp 2: giao thức Claude Code mà islet-claude dùng

Mọi điều dưới đây đã chạy thử trên Claude Code 2.1.352 (19/12/2026) với model haiku, trong thư mục nháp. Giao thức
stream-json hai chiều không có tài liệu chính thức đầy đủ; Agent SDK của Anthropic và crate `claude-codes` dùng cùng giao
thức này. CLI đổi bản thì chạy lại `cargo test -p islet-claude --test client -- --ignored` để kiểm.

## Vì sao không dùng crate có sẵn

`claude-codes` (bản theo đúng số bản CLI, 28 nghìn dòng) có kiểu cho mọi tin, nhưng Islet chỉ cần khoảng mười trường, và
phải tự lo vòng đời tiến trình (nhóm tiến trình, giết khi ngắt không được, mở lại khi rảnh). `islet-claude` chỉ đọc
những trường cần, bỏ qua loại tin và trường lạ, nên bản CLI mới thêm gì cũng không làm hỏng client.

## Lệnh chạy

```sh
claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages \
  --permission-prompt-tool stdio --permission-mode default \
  [--model haiku] (--resume <id> | --session-id <id>) \
  --system-prompt-file ~/.claude/system-prompt.md
```

- Chạy trong cwd của phiên. `claude` trong shell của user là alias thêm `--system-prompt-file`, nên daemon gọi thẳng
  `~/.local/bin/claude` và thêm cờ đó qua `extra_args` (đã thử: dùng được cùng `-p` và stream-json).
- `--permission-mode default` ghi đè `defaultMode: bypassPermissions` trong `~/.claude/settings.json`; đã thấy
  `permissionMode: "default"` trong tin `system/init` và mọi tool có tác dụng phụ đều hỏi quyền.
- Hook của user (`settings.json`) vẫn chạy; chúng in thêm tin `system/hook_started`, `system/hook_response`, bỏ qua được.

## Tin gửi vào (stdin, mỗi dòng một JSON)

```json
{"type":"control_request","request_id":"init-…","request":{"subtype":"initialize","hooks":null}}
{"type":"user","message":{"role":"user","content":"…"},"parent_tool_use_id":null,"session_id":"default"}
{"type":"control_request","request_id":"interrupt-…","request":{"subtype":"interrupt"}}
{"type":"control_response","response":{"subtype":"success","request_id":"<id của can_use_tool>",
  "response":{"behavior":"allow","updatedInput":{…input gốc…}}}}
{"type":"control_response","response":{"subtype":"success","request_id":"<id>",
  "response":{"behavior":"deny","message":"Người dùng từ chối qua Islet"}}}
```

- `initialize` trả `control_response` sau khoảng 0,5 s, có `claude_code_version`, `current_permission_mode`,
  `session_state`. Trong đó còn thông tin tài khoản: không ghi log.
- Nhiều tin `user` liên tiếp trong một tiến trình đều chạy được, giữ ngữ cảnh. Đóng stdin khi rảnh thì CLI thoát mã 0.
- Yêu cầu điều khiển khác (`hook_callback`, `mcp_message`…) phải trả `{"subtype":"error",…}`, không thì CLI chờ mãi.

## Tin nhận về (stdout)

| Tin | Dùng làm gì |
|---|---|
| `stream_event` có `event.delta.type == "text_delta"` | Chữ từng phần (`Event::TextDelta`). Bỏ qua tin có `parent_tool_use_id` khác null (của subagent) |
| `stream_event` `content_block_start` loại `thinking` | `Event::Thinking` |
| `assistant` có khối `tool_use` | `Event::ToolUse` với tóm tắt từ `input` |
| `user` có khối `tool_result` | `Event::ToolResult` |
| `control_request` `can_use_tool` | `Event::PermissionRequest`. Có `tool_name`, `display_name`, `input`, `description`, `tool_use_id` |
| `control_cancel_request` | CLI rút lại một lần xin quyền (ví dụ khi bị ngắt): `Event::PermissionCancelled` |
| `result` | Hết lượt: `subtype`, `is_error`, `result` (chữ cuối), `terminal_reason`, `total_cost_usd` (cộng dồn từ lúc tiến trình chạy), `model_usage_since_last_result.*.costUSD` (riêng lượt), `permission_denials` |

Mẫu đã thấy:

```json
{"type":"control_request","request_id":"4e472c46-…","request":{"subtype":"can_use_tool","tool_name":"Bash",
 "display_name":"Bash","input":{"command":"echo hello > made.txt","description":"Write hello into made.txt"},
 "description":"Write hello into made.txt","permission_suggestions":[…],"blocked_path":"…/made.txt",
 "tool_use_id":"toolu_01…"}}
{"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_streaming",…}
```

## Ngắt

- Gửi `interrupt` lúc đang chảy chữ: `control_response` thành công và `result` (`error_during_execution`,
  `terminal_reason: "aborted_streaming"`) đến trong 10 ms. Tiến trình dùng tiếp được.
- Ngắt lúc đang chờ quyền: CLI gửi `control_cancel_request` cho lần xin quyền đó rồi `result` với
  `terminal_reason: "aborted_tools"`.
- Ngắt không kết thúc lượt trong `interrupt_timeout_ms` thì `islet-claude` giết cả nhóm tiến trình (tiến trình chạy trong
  nhóm riêng để tool con cũng chết). Đã thử giết bằng SIGKILL giữa lượt: `--resume` sau đó vẫn chạy và nhớ ngữ cảnh.

## Phiên

| Trường hợp | CLI trả gì |
|---|---|
| `--session-id <id>` mới | Tạo phiên; file `.jsonl` có sau tin `user` đầu |
| `--session-id <id>` đã có file | stderr `Error: Session ID <id> is already in use.`, mã 1, stdout trống → `Error::SessionExists` |
| `--resume <id>` không có | `result` với `startup_failure_reason: "resume_target_not_found"`, mã 1, trước cả trả lời `initialize` → `Error::SessionNotFound` |
| `--resume <id>` ở cwd khác | Vẫn tìm được phiên ở thư mục dự án cũ, giữ ngữ cảnh, ghi tiếp vào file cũ; nhưng tool chạy ở cwd mới. Vì vậy daemon luôn chạy trong cwd đã ghim |

- **Thư mục phiên:** `~/.claude/projects/<cwd đổi tên>/<id>.jsonl`. Mọi đơn vị UTF-16 không phải `[A-Za-z0-9]` thành
  `-` (đã thử với `.`, `_`, dấu cách, `ệ`, `~`). Tên dài hơn 200 ký tự thì cắt ở 200 và nối `-<mã băm 6 ký tự>`; mã băm
  không tái tạo được nên tìm theo tiền tố. `session::find_session` tìm theo id ở mọi thư mục và đọc `cwd` ghi trong file. Chọn `--resume` hay `--session-id`
  dựa vào `session_known` (có file ở bất kỳ thư mục nào), vì tạo trùng id thì CLI báo lỗi.
- **Tiến trình đang chạy:** mỗi tiến trình Claude ghi `~/.claude/sessions/<pid>.json` với `sessionId`, `cwd`, `kind`,
  `entrypoint` (`cli` là terminal, `sdk-cli` là stream-json), `procStart` (trường 22 của `/proc/<pid>/stat`). File của
  tiến trình đã chết có thể còn sót, nên `session_holders` kiểm pid còn sống và đúng thời điểm khởi động.

## Rủi ro khi user mở cùng phiên trong terminal

Đã thử hai tiến trình `--resume` cùng một phiên: mỗi bên ghi lượt của mình vào cùng file nhưng theo nhánh riêng, bên này
không thấy lượt của bên kia, và lần `--resume` sau chỉ theo một nhánh (nhánh ghi sau cùng). Lượt ở nhánh kia vẫn trong
file nhưng không còn trong ngữ cảnh.

Cách giảm:

- Trước mỗi câu hỏi, daemon so `uuid` của tin nhắn cuối trong file phiên (`session::last_message_uuid`) với lần cuối
  tiến trình của nó thấy (lúc mở và lúc xong mỗi lượt). Khác nghĩa là nơi khác vừa thêm lượt: daemon đóng tiến trình và
  `--resume` lại, nên câu hỏi bằng giọng nối sau lượt mới nhất của terminal chứ không rẽ nhánh từ lịch sử cũ. Đã thử
  2026-12-19: thêm một lượt bằng `claude -p --resume` rồi hỏi qua daemon, câu trả lời thấy lượt đó; câu sau không bị mở
  lại thừa.
- Daemon gọi `session_holders(id, &[client.pid()])` trước khi gửi; có `entrypoint: "cli"` thì hòn đảo cảnh báo rằng
  terminal không thấy lượt giọng nói và nói tiếp ở terminal sẽ rẽ nhánh (terminal giữ lịch sử của nó trong bộ nhớ).
- `idle_timeout_ms` đóng tiến trình của daemon khi rảnh, nên terminal mở phiên sau đó sẽ thấy các lượt giọng nói, và lần
  gọi giọng nói sau cũng thấy các lượt gõ trong terminal (mỗi lần mở lại đọc file mới nhất).
- Không dùng cả hai cùng lúc trên một phiên. Muốn làm việc song song thì ghim phiên riêng cho giọng nói
  (`islet session new`).

## API của crate

```rust
let (client, mut events) = Client::open(cfg, SessionRef::new(id, cwd), OpenMode::Auto).await?;
client.send("câu hỏi").await?;            // Error::Busy nếu đang có lượt
while let Some(ev) = events.recv().await { /* TextDelta, ToolUse, PermissionRequest, TurnEnded, Exited… */ }
client.respond(&request_id, Decision::Allow).await?;
client.interrupt().await?;                 // kết quả đến qua TurnEnded(Interrupted)
client.shutdown().await;
```

`session::{session_exists, find_session, session_holders, project_dir_name}` dùng cho việc ghim phiên.
