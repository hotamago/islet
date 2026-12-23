# Thiết kế Islet

Islet là trợ lý giọng nói cho GNOME. Gọi bằng từ đánh thức ("hey neko") hoặc phím tắt, một "hòn đảo" nhỏ thả xuống
từ giữa mép trên màn hình, nghe câu lệnh rồi làm ngay (lớp 1) hoặc chuyển cho một phiên Claude Code cố định (lớp 2).
Kết quả và đoạn đầu câu trả lời được đọc thành tiếng.

## Mục tiêu và giới hạn

- **Nhẹ khi chờ:** lúc chờ chỉ chạy VAD Silero; có tiếng nói mới chạy mô hình dò từ khoá. Model nhận dạng chỉ nạp khi
  cần và bỏ khỏi RAM sau 5 phút không dùng. Đo ngày 2026-12-19 (`islet-audio` một mình, micro thật): khoảng 2 % một
  nhân và 62 MB RAM lúc chờ, thêm khoảng 140 MB khi model nhận dạng đang nạp. Chi tiết: `docs/audio.md`.
- **Lệnh nhanh không cần mạng:** nhận dạng tiếng nói, khớp câu và đọc thành tiếng chạy cục bộ. Chỉ lớp 2 gửi chữ lên
  Claude.
- **Thư viện câu là dữ liệu:** thêm lệnh mới bằng cách sửa YAML, không sửa code, trừ khi cần một loại hành động mới.
- **Huỷ được ở mọi trạng thái:** nói "huỷ", bấm Esc, bấm vào nút đóng, hoặc hết thời gian chờ. Lúc đang đọc, micro
  chỉ dò từ đánh thức nên nói "huỷ" không có tác dụng; dùng "hey neko", Esc hay nút đóng để cắt tiếng.
- **Chỉ GNOME Shell 50 trên Wayland.** Mutter không có layer-shell, nên app thường không ghim được một khung luôn nằm
  trên cùng ở giữa mép trên. Phần giao diện vì thế là extension GNOME Shell.

## Kiến trúc

```
              micro (PipeWire qua cpal)
                     |
   +-----------------v------------------+        D-Bus phiên        +---------------------------+
   | islet (daemon Rust, systemd --user)|  <-------------------->   | extension GNOME Shell     |
   |                                    |  io.github.hotamago.Islet  | islet@hotamago.github.io  |
   |  islet-audio: KWS, VAD, ASR, TTS   |                            |  - vẽ hòn đảo, hiệu ứng   |
   |  islet-nlu:   khớp câu mẫu          |  io.github.hotamago.       |  - phím tắt, Esc, bấm     |
   |  islet-claude: phiên Claude Code   |    Islet.Shell             |  - hành động trong shell: |
   |  actions, store SQLite, state máy  |  ------------------------> |    chụp màn hình, cửa sổ, |
   +------------------------------------+                            |    workspace, mở app      |
                     |                                               +---------------------------+
                     +-----> loa (giọng đọc VITS/Piper, cpal)
                     v
       claude -p (stream-json, chạy liên tục, --resume phiên đã ghim)
```

| Thành phần | Thư mục | Việc |
|---|---|---|
| `islet-nlu` | `crates/islet-nlu` | Đọc thư viện câu mẫu YAML (cú pháp hassil), chuẩn hoá tiếng Việt, khớp câu, trích slot |
| `islet-audio` | `crates/islet-audio` | Thu âm, đổi về 16 kHz mono, dò từ đánh thức, cắt câu bằng VAD, nhận dạng tiếng Việt; đọc thành tiếng |
| `islet-claude` | `crates/islet-claude` | Chạy và giữ tiến trình `claude` stream-json, gửi câu, nhận chữ trả về từng phần, hỏi quyền, ngắt |
| `islet` | `crates/islet` | Daemon và CLI: máy trạng thái, dịch vụ D-Bus, thực thi hành động, SQLite, cấu hình |
| extension | `extension/` | Giao diện hòn đảo và các hành động chỉ shell làm được |

Thư viện nền: `sherpa-onnx` (crate chính thức, bọc C API) cho KWS, VAD Silero, ASR Zipformer và giọng đọc VITS;
`libespeak-ng` (nạp lúc chạy) đổi chữ thành âm vị cho giọng đọc; `cpal` thu âm và phát;
`zbus` cho D-Bus; `tokio`; `rusqlite` (bundled); `serde_yaml_ng`/`toml` cho dữ liệu; `tracing` cho log.

## Luồng một lần gọi

1. **Chờ (idle):** audio chạy VAD; khi có tiếng nói thì chạy thêm bộ dò từ đánh thức. Bộ dò là mẫu giọng nếu người dùng
   đã ghi (và không tắt), không thì KWS theo cách viết; không chạy cả hai. Hòn đảo ẩn.
2. **Đánh thức:** bộ dò bắt từ đánh thức, hoặc extension gọi `Activate()` (phím tắt, bấm). Daemon phát
   `StateChanged("listening")`, hòn đảo thả xuống và hiện sóng âm theo tín hiệu `Level`. Phần nói liền sau từ khoá được
   đổ lại vào bước 3, VAD được mồi bằng 0,6 s cuối từ khoá để câu lệnh nói liền một hơi vẫn được cắt ra (phần nói liền
   sau mồi ngắn hơn 0,4 s là đuôi từ khoá, bỏ). Bộ dò báo trễ quá 1,5 s sau cuối từ khoá thì mốc đó không đáng tin, nghe
   bắt đầu từ lúc báo (log `warn`).
3. **Nghe:** VAD cắt câu. Hết câu khi im lặng `endpoint_silence_ms` (mặc định 700 ms), hoặc quá `max_utterance_ms`
   (mặc định 10 s), hoặc không nói gì trong `no_speech_timeout_ms` (mặc định 5 s, khi đó tự thu lại).
4. **Nhận dạng:** ASR Zipformer tiếng Việt chạy trên đoạn vừa cắt. Model đã bỏ khỏi RAM thì nạp lại ở luồng riêng từ
   bước 2 (khoảng 0,5–1,4 s, trong lúc người dùng còn đang nói), luồng âm thanh vẫn cắt câu và phát `Level`. Daemon
   phát `Transcript(text, true)`. Câu chỉ gồm lời gọi ("hây nê cô", "hay neco", intent `Recall`) thì nghe tiếp, không
   sang bước 5.
5. **Lớp 1:** `islet-nlu` khớp câu. Khớp đủ điểm (`min_score`, mặc định 0.75) thì chạy hành động tương ứng, hòn đảo hiện
   kết quả ngắn rồi thu lại. Hành động có `confirm` thì hỏi lại trước ("Tắt máy nhé?"), trả lời bằng giọng hoặc bấm.
6. **Lớp 2:** không khớp thì hòn đảo hiện câu sẽ gửi trong `claude_grace_ms` (mặc định 1200 ms) để còn kịp huỷ, rồi gửi
   cho phiên Claude. Chữ trả về chảy dần vào hòn đảo (`ReplyDelta`). Claude xin quyền dùng tool thì hòn đảo hỏi
   (`StateChanged("confirm")`).
7. **Huỷ:** ở mọi trạng thái. Trong lúc Claude đang chạy, micro vẫn nghe ở chế độ "chen ngang": chỉ khớp nhóm câu huỷ.
   Nói lại từ đánh thức cũng huỷ việc đang làm và bắt đầu lượt mới. Lúc đang đọc, micro chỉ dò từ đánh thức nên nói
   "huỷ" không có tác dụng; dùng "hey neko", Esc hay nút đóng để cắt tiếng.
8. **Đọc thành tiếng:** kết quả lớp 1 và đoạn đầu câu trả lời của Claude được đọc; xem mục dưới.

## Đọc thành tiếng

Daemon tự đọc, không qua extension hay Claude: mặc định chế độ `auto` (`[audio.tts] mode = "auto"`), ưu tiên giọng
online (mặc định **Microsoft Edge Neural `vi-VN-HoaiMyNeural`**, chọn được thêm **ElevenLabs** với API key lưu tại
`~/.config/agent-secrets/elevenlabs.apikey` quyền `0600` hoặc **Google Translate**) và tự động rơi về giọng offline
khi mất mạng, lỗi kết nối hoặc hết quota (trong 30 s tiếp theo tạm dùng offline để không chờ timeout mỗi câu).
Giọng offline mặc định là **VieNeu-TTS v3 Turbo int8** (hai giọng lưu sẵn: **`Trúc Ly`** và **`Ngọc Huyền`**), có thể
chuyển sang **Piper VITS** (nhẹ hơn cho laptop) hoặc bật chế độ `offline` (**Chỉ Offline**). Chỉ lượt gọi bằng giọng
nói (từ đánh thức hoặc phím tắt rồi nói) được đọc. Lượt gõ chữ (`SubmitText`, `islet say`) không đọc, kể cả khi gõ vào
một lượt đang mở bằng giọng; bật `[speech] speak_typed` để đọc cả lượt gõ.

| Lúc | Đọc gì |
|---|---|
| Lớp 1 xong | `message` của `done` ("Đã chụp màn hình", "11 giờ 49 phút"), các câu báo "Không nghe rõ", "Chưa có lệnh này" |
| Hỏi lại lớp 1 | Chỉ câu hỏi ("Tắt máy nhé?"), không đọc "nói đồng ý hoặc huỷ" |
| Agent xin quyền | Câu ngắn theo loại công cụ ("omp xin chạy lệnh.", "Claude xin sửa tệp."); không đọc lệnh thô, URL hay JSON và không chứa từ "đồng ý" |
| Agent trả lời | Đọc các đoạn chữ thường nối tiếp (bỏ qua dòng trống) tới khi gặp tiêu đề/khối mã mới hoặc đạt `[speech] max_chars` ký tự (mặc định 500), cắt ở hết câu. Đọc từng câu ngay khi câu đó về đủ, không chờ hết câu trả lời |
| Lỗi | Lỗi ngắn, dễ hiểu thì đọc nguyên; lỗi kỹ thuật chỉ đọc "Không làm được, xem chi tiết trên màn hình." |

Chữ đọc được bỏ markdown (đậm, mã, liên kết, bảng, gạch đầu dòng); đường link đọc là "đường link". Thẻ trên hòn đảo vẫn
hiện đủ câu trả lời.

**Lời dặn cho Claude.** Tiến trình `claude` của daemon được chạy thêm `--append-system-prompt` với `[claude]
voice_prompt`: mở đầu bằng một hai câu ngắn trả lời thẳng, viết như lời nói, chi tiết đặt sau dòng trống. Lời dặn chỉ
áp cho tiến trình của Islet; mở cùng phiên trong terminal thì không có. Đặt `voice_prompt = ""` để bỏ.

**Không tự nghe mình.** Trong lúc đọc, micro chỉ dò từ đánh thức (chế độ `WaitWake`), không nhận dạng câu, nên câu đang
đọc không thành lệnh và "đồng ý" không tự trả lời câu hỏi. Đọc xong (thêm 350 ms cho đuôi tiếng trong bộ đệm loa) micro
mới về chế độ của trạng thái: `confirm` bắt đầu nghe câu trả lời từ đó. Câu hỏi đọc lên vì thế tránh chứa từ đồng ý.
Bộ đọc báo xong kèm số thứ tự của lần đưa câu cuối cùng, và lõi chỉ coi là đọc xong khi đó là lần đưa câu mới nhất:
báo xong của câu trước không cắt ngang câu sau vừa đưa vào.
Từ đánh thức vẫn bắt được khi loa đang phát nhờ module khử vọng của PipeWire (`packaging/pipewire`, chạy trong
`islet-echo-cancel.service` sống chết theo daemon): daemon tự dùng nguồn "Islet echo-cancel" khi có
(`[audio.input] prefer_aec`). Thiếu module thì tiếng loa to có thể làm trượt từ đánh thức, khi đó dùng phím tắt hay Esc
để ngắt.

**Ngắt.** "hey neko", "huỷ" (gõ hoặc bấm), Esc, nút đóng, hay một câu gõ mới cắt tiếng ngay, bỏ các câu đang chờ.

**Thu hòn đảo.** Quá `done_hide_ms` mà còn đang đọc thì daemon chờ đọc xong, giữ thêm `[speech] linger_ms` rồi mới phát
`idle`. Bộ đọc treo không báo xong thì sau 30 s vẫn thu và cắt tiếng.

Giọng chỉ nạp lần đầu cần đọc (khoảng 0,8 s, nạp sẵn ngay khi một lượt giọng nói bắt đầu) và bỏ khỏi RAM sau
`[audio.tts] unload_after_s` không dùng; loa đóng sau 3 s im lặng. Thiếu giọng hay `libespeak-ng` thì daemon vẫn chạy,
chỉ không đọc (`islet doctor` báo).

## Trạng thái

`idle`, `listening`, `transcribing`, `executing`, `thinking` (đang chờ agent lớp 2), `answering` (agent đang trả chữ),
`confirm` (chờ đồng ý/huỷ), `done` (hiện kết quả rồi tự thu), `error`. `thinking` và `answering` luôn kèm `agent`: tên
hiển thị của agent đang dùng ("Claude", "omp", "Antigravity"), để hòn đảo ghi "Đang hỏi omp…" thay vì luôn ghi Claude.

Daemon hiện không phát `transcribing`: ASR giải mã một câu lệnh trong 15–25 ms, nên trạng thái này không kịp hiện.
Giao diện vẫn nhận nó, để dành cho model nhận dạng chậm hơn. `confirm` luôn kèm đủ `layer`, `request_id`, `message`;
lớp 1 thêm `intent`, `transcript` (câu đã nói) và `detail`.

`StateChanged` có thể phát lại với cùng trạng thái chỉ để cập nhật `data`: `message` khi Claude đang dùng tool, hay lời
nhắc trong `confirm`. Giao diện cập nhật nội dung, không xoá chữ trả lời đã hiện, không chạy lại hiệu ứng thả xuống.
Trong lần phát lại, `message` và `icon` theo lần mới (thiếu là bỏ); `layer`, `intent`, `transcript`, `detail`,
`request_id`, `agent` thiếu thì giữ của lần trước. `thinking` đến hai lần ở lớp 2: lần đầu kèm `message` "Gửi Claude…" (đang
chờ `claude_grace_ms` để còn huỷ), lần sau không có `message` là đã gửi.

Daemon quyết định lúc thu: hiện `done`/`error` rồi phát `idle` sau `[ui] done_hide_ms` (lỗi gấp đôi, câu trả lời của
Claude theo độ dài), hoặc khi đọc xong nếu lúc đó còn đang đọc. Extension thu khi nhận `idle`, trừ khi chuột đang rê lên hòn đảo (thu khi rời chuột). `icon` gửi
lúc `executing`; `done` cùng lượt không kèm `icon` thì giao diện dùng lại icon đó.

Một lượt mới có thể bắt đầu thẳng bằng `executing`, `thinking` hay `confirm` (câu gõ) mà không qua `listening`. Khi đó
daemon phát `Transcript(text, true)` trước trạng thái đầu của lượt; giao diện dựa vào nó (hoặc `transcript` trong `data`
đổi) để xoá chữ của lượt cũ. Người dùng đóng (Esc, nút đóng, phím tắt) thì extension gọi `Cancel()` và thu lại luôn;
daemon đang `idle` thì `Cancel()` không phát gì.

## Giao diện D-Bus

Mọi tên dùng tiền tố `io.github.hotamago.Islet`. Số `1` ở cuối tên interface là phiên bản; đổi không tương thích thì
tạo interface `…2`.

### Daemon: `io.github.hotamago.Islet`, object `/io/github/hotamago/Islet`, interface `io.github.hotamago.Islet1`

| Thành viên | Chữ ký | Ý nghĩa |
|---|---|---|
| `Activate()` | method | Bắt đầu nghe như vừa nghe từ đánh thức |
| `Cancel()` | method | Huỷ việc đang làm ở mọi trạng thái, đưa về `idle` |
| `Respond(s request_id, s choice)` | method | Trả lời câu hỏi đang chờ; `choice` là `allow` hoặc `deny` |
| `SubmitText(s text)` | method | Đưa thẳng một câu vào bước 5, bỏ qua micro (gõ phím, kiểm thử). Đang bận thì câu huỷ huỷ việc đang làm, câu khác dừng việc đó rồi mở lượt mới (khác câu nói, lúc bận chỉ nhận câu huỷ) |
| `StopSpeaking()` | method | Cắt tiếng TTS đang đọc ngay nhưng giữ nguyên trạng thái và thẻ trên màn hình |
| `SetMicPaused(b paused)` | method | Tạm tắt hoặc bật lại micro khi rảnh (chế độ riêng tư) |
| `State` | property `s` | Trạng thái hiện tại |
| `MicPaused` | property `b` | Trạng thái tạm tắt micro hiện tại |
| `StateChanged(s state, a{sv} data)` | signal | Đổi trạng thái. Khoá có thể có trong `data`: `transcript` (s), `intent` (s), `message` (s), `icon` (s, tên icon theme), `request_id` (s), `detail` (s), `layer` (u: 1 hoặc 2), `agent` (s), `followup` (b) |
| `Level(d level)` | signal | Mức âm 0..1, khoảng 20–25 lần mỗi giây. Phát khi `listening` (mức micro) và khi đang đọc (mức giọng đọc) |
| `Transcript(s text, b final)` | signal | Chữ nhận dạng được |
| `ReplyDelta(s text)` | signal | Phần chữ Claude vừa trả thêm |
| `Speaking(b speaking)` | signal | Bắt đầu (`true`) hoặc thôi (`false`) đọc thành tiếng. Giữa hai lần, `Level` là mức giọng đọc; giao diện cho quả cầu nhịp theo nó |
| `MicPaused(b paused)` | signal | Phát khi trạng thái tạm tắt micro thay đổi |

### Daemon: cài đặt, interface `io.github.hotamago.Islet1.Settings` (cùng tên bus và object)

Cửa sổ cài đặt của extension (`prefs.js`) chỉ đọc và ghi cài đặt qua interface này; daemon là nơi duy nhất giữ cài đặt
(xem "Cài đặt và thứ tự ưu tiên"). Lỗi trả bằng lỗi D-Bus, câu báo tiếng Việt để hiện thẳng lên:
`org.freedesktop.DBus.Error.InvalidArgs` khi giá trị sai, `io.github.hotamago.Islet.Error.Busy` khi đang có lượt
chạy, `org.freedesktop.DBus.Error.Failed` cho lỗi khác.

| Thành viên | Chữ ký | Ý nghĩa |
|---|---|---|
| `ListAgents() -> a(ssbs)` | method | Các agent lớp 2: (`id`, tên hiển thị, dùng được không, chi tiết). `id` là `claude`, `omp`, `agy` hoặc agent ACP khai thêm trong cấu hình. Chi tiết là đường dẫn chương trình, hoặc lý do không dùng được |
| `GetAgent() -> a{sv}` | method | Agent đang dùng, gồm `agent` (s), `label` (s), `model` (s, trống là mặc định của CLI), `effort` (s, trống là mặc định), `session` (s, id phiên đang ghim, trống nếu chưa có), `cwd` (s), `ready` (b, đã mở được phiên), `error` (s, lỗi mở phiên gần nhất, trống nếu không lỗi), `yolo` (b, tự động cho phép agent chạy công cụ mà không hỏi xác nhận) |
| `AgentOptions() -> a{sv}` | method | Lựa chọn của agent đang dùng: `models` và `efforts` (a(ss), từng cặp giá trị và tên hiển thị), `model` và `effort` (s, giá trị hiện tại), `custom_model` (b, true thì nhận cả tên model gõ tay). Agent ACP lấy từ `configOptions` của phiên đang mở, nên chưa mở thì daemon mở trước (chờ tối đa 30 s) |
| `ListSessions() -> a(ssss)` | method | Phiên của agent đang dùng, mới nhất trước, tối đa 50: (`id`, tiêu đề, `cwd`, thời điểm cập nhật ISO 8601). Tiêu đề có thể trống |
| `SetAgent(a{sv} changes) -> a{sv}` | method | Mọi khoá đều tuỳ chọn: `agent` (s), `model` (s, trống là mặc định), `effort` (s), `session` (s, id có trong `ListSessions`, hoặc `new` để mở phiên mới ở `default_cwd`), `yolo` (b, lưu và áp ngay kể cả khi đang có lượt chạy). Daemon kiểm, lưu, áp ngay rồi trả về như `GetAgent`. Đổi agent thì đóng tiến trình cũ và mở phiên đã ghim của agent mới. Đang có lượt lớp 2 thì báo `Busy` (trừ khi chỉ đổi `yolo`) |
| `AgentChanged(a{sv} agent)` | signal | Như `GetAgent`, phát sau mỗi thay đổi, kể cả khi mở phiên xong hay lỗi |
| `GetWake() -> a{sv}` | method | `enabled` (b, bật/tắt từ đánh thức, mặc định true), `keywords` (as), `threshold` (d), `default_keywords` (as), `default_threshold` (d), `custom` (b, true khi đã chỉnh trong cửa sổ cài đặt), `voice_samples` (u, số mẫu giọng đã ghi), `voice_enabled` (b, cho dùng mẫu giọng, mặc định true), `voice_active` (b, đang dò bằng mẫu giọng: có mẫu và được dùng), `voice_threshold` (d), `voice_default_threshold` (d) |
| `GetGeneral() -> a{sv}` | method | Cài đặt chung & cập nhật: `language` (`vi`/`en`/`auto`), `check_updates` (b), `current_version`, `latest_version`, `update_available` (b), `release_url`, `update_error` |
| `SetGeneral(a{sv} changes) -> a{sv}` | method | Lưu và áp ngay `language` và `check_updates`; trả về như `GetGeneral` |
| `CheckUpdate() -> a{sv}` | method | Kiểm tra bản phát hành mới trên GitHub Releases ngay lập tức; trả về như `GetGeneral` |
| `UpdateAvailable(s version, s url)` | signal (trên `Islet1`) | Phát khi tác vụ nền phát hiện phiên bản mới trên GitHub Releases (khi `check_updates = true`) |
| `GetAsr() -> a{sv}` | method | Cấu hình nhận dạng giọng nói (ASR) hiệu lực: `mode` (`offline`/`auto`/`online`), `online_provider` (`groq`/`elevenlabs`), `groq_model`, `groq_has_key` (b, không bao giờ trả API key), `elevenlabs_model`, `elevenlabs_has_key` (b), `language` (`""`/`"vi"`/`"en"`), `offline_model`, `offline_models` (as), `online_error` (s, lỗi ASR online gần nhất nếu có) |
| `SetAsr(a{sv} changes) -> a{sv}` | method | Lưu và áp ngay cấu hình ASR (`mode`, `online_provider`, `groq_model`, `groq_api_key` chỉ ghi ra `~/.config/agent-secrets/groq.apikey` quyền `0600`, `groq_clear_key` (b), `elevenlabs_model`, `language`, `offline_model`); trả về như `GetAsr` |
| `GetSpeech() -> a{sv}` | method | Cấu hình giọng đọc hiệu lực: `enabled` (b, bật/tắt đọc thành tiếng), `mode` (`auto`/`online`/`offline`), `online_provider` (`edge`/`elevenlabs`/`google`), `edge_voice`, `elevenlabs_model`, `elevenlabs_voice`, `elevenlabs_has_key` (b, không bao giờ trả API key), `offline_provider` (`vieneu`/`piper`), `vieneu_voice`, `piper_model`, `piper_models` (as), `edge_ready` (b), `vieneu_ready` (b), `online_error` (s, lỗi TTS online gần nhất nếu có) |
| `SetSpeech(a{sv} changes) -> a{sv}` | method | Lưu và áp ngay cấu hình giọng đọc (`enabled` (b), `mode`, `online_provider`, `edge_voice`, `elevenlabs_model`, `elevenlabs_voice`, `elevenlabs_api_key` chỉ ghi ra file secret quyền `0600`, `elevenlabs_clear_key` (b), `offline_provider`, `vieneu_voice`, `piper_model`); trả về như `GetSpeech` |
| `TestSpeech(s text)` | method | Đọc thử câu `text` (rỗng thì đọc câu mặc định) bằng cấu hình hiện tại; đang có lượt chạy thì báo `Busy` |
| `CheckKeywords(as keywords) -> a(sbs)` | method | Kiểm từng cách viết: (cách viết, được không, chuỗi token như `▁HE Y ▁NE K O` hoặc câu báo lỗi) |
| `SetWake(a{sv} changes) -> a{sv}` | method | `enabled` (b, bật/tắt từ đánh thức ngay khi đang chạy), `keywords` (as), `threshold` (d, 0,05–0,95), `voice_threshold` (d, 0,6–0,95), `voice_enabled` (b; true khi chưa có mẫu thì `InvalidArgs`), `voice_delete` (b, xoá mọi mẫu giọng và về KWS; đang ghi mẫu thì `Busy`), `reset` (b, true thì bỏ cách viết, ngưỡng và ngưỡng mẫu giọng đã chỉnh, về `config.toml` hoặc mặc định; không xoá mẫu giọng). Kiểm hết rồi mới lưu, áp ngay không cần khởi động lại; trả về như `GetWake` |
| `StartWakeTest(a{sv} options)` | method | Bắt đầu nghe thử. Mọi khoá tuỳ chọn, để thử giá trị chưa lưu; bỏ trống thì dùng cài đặt hiện tại: `keywords` (as), `threshold` (d), `voice_threshold` (d, 0,6–0,95), `voice` (b: true thử bằng mẫu giọng, lỗi `InvalidArgs` nếu chưa ghi; false thử bằng KWS dù mẫu giọng đang bật). Trong lúc thử, bắt được từ đánh thức không mở lượt và hòn đảo không hiện. Đang có lượt thì báo `Busy`. Đang ghi mẫu giọng thì bỏ lần ghi đó (phát `VoiceEnrollStopped("")`). Thử dừng khi gọi `StopWakeTest`, sau 120 s, hoặc khi tiến trình đã gọi rời bus |
| `StopWakeTest()` | method | Dừng nghe thử, về chế độ chờ từ đánh thức với cài đặt đã lưu |
| `WakeTestHeard(s text, s tokens, b final)` | signal | Model đánh thức giải mã như một bộ nhận dạng thường: `text` là chữ (`HEY NECK O`), `tokens` là token (`▁HE Y ▁NE CK ▁O`). Phát nhiều lần với `final = false` trong lúc nói, rồi một lần `final = true` khi VAD thấy hết câu |
| `WakeTestHit(s keyword, s phrase)` | signal | Bắt được: nhãn KWS (`HEY_NECK`) và cách viết gốc (`HEY NECK`) |
| `WakeTestLevel(d level)` | signal | Mức micro 0..1, khoảng 25 lần mỗi giây, chỉ trong lúc thử |
| `WakeTestStopped(s reason)` | signal | Đã dừng thử: trống khi dừng bình thường, `timeout`, hoặc câu báo lỗi |
| `WakeTestScore(d score, d threshold)` | signal | Chỉ khi thử bằng mẫu giọng: điểm khớp cao nhất (0..1) của câu vừa nói xong và ngưỡng đang thử. Bắt được thì `WakeTestHit("VOICE", "")` phát trước |
| `StartVoiceEnroll(a{sv} options) -> u` | method | Bắt đầu ghi mẫu giọng: người dùng nói từ đánh thức vài lần, mỗi lần một câu (dừng ngắt hơi giữa các lần). `count` (u, 3–8, mặc định 4) tuỳ chọn. Trả số lần cần nói. Trong lúc ghi không dò từ đánh thức. Đang có lượt thì `Busy`; đang nghe thử thì dừng thử (phát `WakeTestStopped("")`). Dừng khi đủ mẫu, khi gọi `StopVoiceEnroll`, sau 120 s, khi tiến trình đã gọi rời bus, hoặc khi Islet được gọi bằng phím tắt |
| `StopVoiceEnroll()` | method | Dừng ghi, bỏ các mẫu đã nhận trong lần này; mẫu đã lưu từ trước giữ nguyên |
| `VoiceEnrollStep(b accepted, u count, s message)` | signal | Một lần nói đã được xét. `accepted` true thì `count` là số mẫu đã nhận, `message` trống. False thì `message` là lý do để hiện thẳng (nhỏ quá, ngắn quá, dài quá, khác hẳn các lần trước, hoặc khi đủ mẫu thì một lần khác hẳn các lần còn lại đã bị bỏ) và `count` là số mẫu đang có. Mức micro đi qua `WakeTestLevel` |
| `VoiceEnrollDone(u count, d consistency)` | signal | Đủ mẫu: daemon đã lưu (thay toàn bộ mẫu cũ), bật mẫu giọng và áp ngay. `consistency` (0..1) là điểm thấp nhất khi so mỗi mẫu với các mẫu còn lại; thấp hơn ngưỡng mẫu giọng thì chính người đó nói cũng có lần không bắt, nên gợi ý ghi lại |
| `VoiceEnrollStopped(s reason)` | signal | Dừng mà không lưu: trống khi dừng bình thường, `timeout`, hoặc câu báo lỗi (cả lỗi lưu file) |

Chữ nghe được trong lúc thử chỉ đi qua tín hiệu, không ghi log ở mức info. Âm thanh ghi mẫu chỉ nằm trong thư mục mẫu
giọng, không ghi log.

### Extension: `io.github.hotamago.Islet.Shell`, object `/io/github/hotamago/Islet/Shell`, interface `io.github.hotamago.Islet.Shell1`

Extension sở hữu tên này trên bus phiên. Chỉ nhận lệnh từ tiến trình đang giữ tên `io.github.hotamago.Islet`
(so unique name của người gọi), gọi từ nơi khác thì báo lỗi `org.freedesktop.DBus.Error.AccessDenied`.
Hành động không có thì lỗi `io.github.hotamago.Islet.Shell.Error.UnknownAction`; hành động ném lỗi thì
`io.github.hotamago.Islet.Shell.Error.Failed`. Lỗi phía người dùng (không thấy app, không có cửa sổ) không phải lỗi
D-Bus: trả `ok = false` kèm `message` để hiện lên.

| Thành viên | Chữ ký | Ý nghĩa |
|---|---|---|
| `Run(s action, a{sv} args) -> a{sv}` | method | Chạy một hành động trong shell. Kết quả luôn có `ok` (b), có thể có `message` (s), `path` (s) |
| `ListApps() -> a(ss)` | method | Danh sách app cài sẵn: (id desktop, tên hiển thị). Daemon dùng làm giá trị cho slot `{app}` |

Các `action` của `Run`:

| action | args | Làm gì |
|---|---|---|
| `screenshot` | `mode`: `screen`, `window`, `area` | `screen`/`window` chụp ngay như phím Print của GNOME (thư mục ảnh chụp màn hình, clipboard, thông báo), trả `path`; hòn đảo được giấu khỏi ảnh. `area` mở giao diện chụp của GNOME |
| `switch-window` | `target`: `next`, `previous` | Chuyển cửa sổ như Alt+Tab |
| `focus-app` | `app`: id desktop hoặc tên | Đưa cửa sổ của app lên; chưa chạy thì mở |
| `launch-app` | `app` | Mở app |
| `window` | `op`: `close`, `minimize`, `maximize`, `unmaximize`, `fullscreen` | Thao tác cửa sổ đang focus |
| `workspace` | `target`: `next`, `previous`, hoặc số | Chuyển workspace |
| `overview` | `show`: b | Mở hoặc đóng Overview |
| `show-apps` | | Mở lưới app |

## Thư viện câu mẫu (lớp 1)

Crate `islet-nlu`. Theo cú pháp mẫu câu của hassil (Home Assistant), để dùng lại được tài liệu và kinh nghiệm sẵn có.
Chưa có port Rust của hassil dùng được, nên crate tự cài phần cú pháp và bộ khớp. Chi tiết và cách thêm lệnh:
`docs/intents.md`.

| Cú pháp | Nghĩa | Ví dụ |
|---|---|---|
| `(a\|b)` | Chọn một | `(tắt\|bật) tiếng` |
| `[a]` | Có thể bỏ | `[xin] chào` |
| `[a\|b]` | Chọn một hoặc bỏ | `[làm ơn\|giúp tôi] chụp màn hình` |
| `(a;b)` | Đủ các phần, thứ tự tuỳ ý (tối đa 4 phần) | `(tắt;tiếng)` |
| `{list}` | Giá trị lấy từ `lists.list`, slot cùng tên | `mở {app}` |
| `{list:slot}` | Như trên, nhưng slot tên khác | `workspace {workspace_number:target}` |
| `<luật>` | Mở rộng bằng `expansion_rules.luật` | `<lịch_sự> chụp màn hình` |

File `data/intents/vi/*.yaml`, nạp theo thứ tự tên file rồi gộp: intent cùng tên thì cộng câu, list và luật cùng tên
thì file sau thay file trước, `skip_words` cộng dồn. Thư mục người dùng `~/.config/islet/intents/` nạp sau cùng nên ghi
đè được.

```yaml
language: vi
intents:
  Screenshot:
    data:
      - sentences:
          - "[<lịch_sự>] chụp [ảnh] màn hình"
        slots: { mode: screen }            # slot cố định cho mọi câu trong khối
      - sentences:
          - "[<lịch_sự>] chụp [ảnh] cửa sổ [này]"
        slots: { mode: window }
        expansion_rules: { ... }           # luật riêng của khối, che luật chung cùng tên
lists:
  mute:
    values:
      - in: "(tắt|câm)"                    # `in` là mẫu câu, `out` là giá trị
        out: "1"
      - in: "(bật|mở)"
        out: "0"
  color:
    values: ["đỏ", "xanh"]                 # chữ nói cũng là giá trị
  app:
    values: [...]                          # tên gọi khác; daemon nạp thêm tên app thật lúc chạy
  workspace_number:
    range: { from: 1, to: 10, step: 1 }    # nhận chữ số và số đọc bằng chữ
  query:
    wildcard: true                         # nuốt một hay nhiều từ bất kỳ, bị trừ điểm mỗi từ
expansion_rules:
  lịch_sự: "(làm ơn|giúp tôi|cho tôi|hãy)"
skip_words: ["ơi", "nhé", "nha", "đi", "giùm", "giúp"]
```

- **List lúc chạy:** daemon gọi `Nlu::set_list_values("app", …)` với tên lấy từ `ListApps`, mỗi khi
  `io.github.hotamago.Islet.Shell` xuất hiện trên bus và mỗi 10 phút (chỉ biên dịch lại khi danh sách đổi). Giá trị lúc chạy là chữ
  thường, không phải mẫu câu, nên tên có dấu ngoặc vẫn an toàn. `app` không dùng wildcard: tên app lạ rơi xuống lớp 2,
  để câu như "mở file báo cáo rồi tóm tắt" không bị nhận nhầm là mở app.
- **Chuẩn hoá:** chữ thường, NFC, bỏ dấu câu, `%` thành "phần trăm", tách số khỏi chữ, gộp khoảng trắng. Hai cách đặt
  dấu thanh ("huỷ", "hủy") coi là một. Số đọc bằng chữ ("hai mươi lăm", "một trăm linh năm", "ba lăm") chỉ được đọc
  thành số ở chỗ có slot `range`, nên chữ "một" trong "một chút" vẫn là chữ.
- **Từ đệm:** bỏ qua ở bất cứ đâu trong câu nghe được, phạt rất nhỏ. Không có từ phủ định trong danh sách.
- **Khớp chặt:** mọi từ trong câu phải được mẫu câu hoặc từ đệm dùng hết, nên câu dài hơn mẫu không khớp và rơi xuống
  lớp 2 ("chụp màn hình rồi gửi cho Claude" không phải lệnh chụp).
- **Điểm:** `1 - tổng phạt / số từ của câu`. Phạt mỗi từ: khác dấu thanh 0.12; khác dấu mũ, móc, trăng hay đ/d 0.18;
  lệch một chữ cái 0.35 (chỉ với từ từ 4 chữ cái, cùng phụ âm đầu); từ đệm 0.01; mỗi từ wildcard nuốt 0.08. Daemon
  so với `min_score` (mặc định 0.75).
- **Chọn kết quả:** điểm cao nhất; hoà thì mẫu có nhiều từ cố định hơn, rồi ít từ wildcard hơn, rồi mẫu khai báo trước.
- **Khớp giới hạn:** chế độ chen ngang chỉ xét các intent có `builtin: cancel`; lúc chờ xác nhận chỉ xét intent có
  `builtin` là `allow`, `deny` hoặc `cancel`. Daemon lấy danh sách intent theo builtin trong `actions.yaml`, nên đổi
  tên intent không làm hỏng việc này.
- **Hotwords cho ASR:** `Nlu::hotwords()` trả các cụm từ cố định trong mẫu câu và giá trị list.

## Hành động (`data/actions.yaml`)

Cũng do `islet-nlu` đọc và kiểm (`ActionCatalog`); daemon thực thi. Khoá là tên intent, mỗi mục đúng một loại:

```yaml
Screenshot:
  shell: screenshot                 # gọi Run("screenshot", args) của extension
  args: { mode: "{mode}" }          # giá trị giữ kiểu: chuỗi, số, bool (→ D-Bus s, x, b)
  title: Chụp màn hình              # mô tả cho builtin help
  reply: Đã chụp                    # chữ hiện trên hòn đảo khi xong
VolumeUp:
  exec: [wpctl, set-volume, -l, "1.0", "@DEFAULT_AUDIO_SINK@", "{step}%+"]   # argv, không qua shell
  defaults: { step: "10" }          # dùng khi câu không nói slot đó
  reply: "Tăng {step}%"
OpenFolder:
  exec: [xdg-open, "{folder}"]      # `~/` đầu phần tử được đổi thành home
  reply: "Mở {folder.text}"         # {slot} là giá trị, {slot.text} là chữ người dùng nói
PowerOff:
  exec: [systemctl, poweroff]
  confirm: "Tắt máy nhé?"           # hỏi lại trước khi làm
Cancel:
  builtin: cancel
```

- `shell`: extension làm, qua `Run(action, args)`.
- `exec`: daemon chạy argv. Không có `args`; slot điền thẳng vào từng phần tử.
- `builtin`: daemon tự làm. Tên hợp lệ nằm trong `islet_nlu::BUILTINS`: `cancel`, `allow` (đồng ý câu đang hỏi),
  `deny`, `help` (liệt kê `title`), `time`, `date`, `media` (`args.op`: `play`, `pause`, `next`, `previous`; qua
  MPRIS vì máy không có playerctl), `repeat` (làm lại hành động lớp 1 vừa rồi), `recall` (câu chỉ gồm lời gọi như "hây nê cô" lúc đang nghe: nghe
  tiếp câu lệnh, không gửi lớp 2; câu gõ thì không tính).
- Thiếu slot mà không có `defaults` thì `render` báo lỗi `MissingSlot`. Test `every_intent_has_an_action_and_back`
  bảo đảm intent và hành động khớp nhau một đối một.

## Lớp 2: phiên Claude cố định

Chi tiết giao thức đã kiểm trên CLI thật: `docs/claude.md`.

- Daemon giữ một tiến trình
  `claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages --permission-prompt-tool stdio --permission-mode <mode> --resume <id> <extra_args>`
  chạy trong thư mục `cwd` của phiên. Mỗi câu lớp 2 là một tin `user` gửi vào stdin. Mỗi lúc chỉ một lượt: đang có lượt
  thì phải ngắt trước khi gửi câu mới.
- **Cấu hình `[claude]`:** `bin` (mặc định `~/.local/bin/claude`, vì PATH của systemd --user không có `~/.local/bin`),
  `extra_args` (mặc định `["--system-prompt-file", "~/.claude/system-prompt.md"]` để phiên chạy cùng system prompt như
  trong terminal), `model`, `permission_mode`, `idle_timeout_ms`. `~` trong `bin` và trong phần tử `extra_args` được mở
  rộng.
- **Rảnh thì đóng:** sau `idle_timeout_ms` (mặc định 10 phút) không có lượt nào, tiến trình được đóng; câu sau mở lại bằng
  `--resume`. Vừa đỡ RAM, vừa thu hẹp lúc hai tiến trình cùng mở một phiên.
- **Ghim phiên:** bảng `claude_session` trong SQLite giữ (`id`, `cwd`, `pinned_at`). Phiên được lưu ở
  `~/.claude/projects/<tên thư mục>/<id>.jsonl`, tên thư mục là cwd với mọi ký tự ngoài `[A-Za-z0-9]` đổi thành `-`
  (dài quá 200 ký tự thì Claude Code cắt và nối mã băm; `islet-claude` tìm theo tiền tố).
  - DB chưa có phiên ghim mà cấu hình có `claude.initial_session` (id và cwd) thì ghim phiên đó trước. Mặc định là
    phiên Claude Code của workspace `~/work/personal` mà user chọn.
  - Có phiên ghim và file còn: `--resume <id>`.
  - Chưa có phiên ghim, hoặc file không còn: tạo UUID mới, chạy `--session-id <uuid>` trong `default_cwd`, ghim nó.
  - `islet session pin <id> [--cwd DIR]` ghim một phiên có sẵn (không đưa cwd thì đọc cwd ghi trong file phiên);
    `islet session new` bỏ ghim để tạo phiên mới.
- **Phiên đang mở ở nơi khác:** hai tiến trình cùng ghi một phiên thì lịch sử rẽ nhánh (đã thử: mỗi bên chỉ thấy lượt
  của mình, lần resume sau chỉ theo một nhánh). Trước khi gửi, daemon kiểm `~/.claude/sessions/<pid>.json` bằng
  `session_holders`; có tiến trình khác (ví dụ terminal của user) đang giữ phiên thì hòn đảo cảnh báo.
- **Quyền:** mặc định `permission_mode = "default"`. Claude xin dùng tool thì hòn đảo hiện tên tool và tóm tắt, người
  dùng nói "đồng ý" / "huỷ" hoặc bấm. Hết `confirm_timeout_ms` (mặc định 20 s) thì từ chối.
- **Huỷ khi Claude đang chạy:** gửi `control_request` `interrupt`; CLI rút lại các lần xin quyền đang chờ và kết thúc lượt
  ngay. Không kết thúc trong `interrupt_timeout_ms` (mặc định 2 s) thì giết cả nhóm tiến trình, lần sau mở lại bằng
  `--resume`.

## Lớp 2: chọn agent

Lớp 2 chạy một trong các agent sau; chọn trong cửa sổ cài đặt hoặc `[agent] default` trong `config.toml`.

| `id` | Chương trình | Cách nối |
|---|---|---|
| `claude` | Claude Code | `islet-claude` (stream-json), như mục trên. Model qua `--model`, effort qua `--effort`; đổi một trong hai thì mở lại tiến trình bằng `--resume` |
| `omp` | `omp acp` | `islet-acp` (Agent Client Protocol qua stdio) |
| `agy` | `agy acp` | `islet-acp` |
| khác | `[agent.acp.<id>] command = [...]` | `islet-acp`, cho agent ACP bất kỳ |

Những điều đã kiểm trên omp 19.8 và agy 1.6 (2026-12-19):

- **Model và effort** nằm trong `configOptions` của phiên, tìm theo `category`: `model` và `thought_level`. `id` của lựa
  chọn khác nhau giữa các agent (omp `thinking`, agy `thought_level`), nên không so theo `id`. Đổi bằng
  `session/set_config_option`, có hiệu lực ngay, không phải mở lại phiên. Trường `models` riêng của agy gộp effort vào
  tên model, không dùng.
- **Phiên:** `session/list` trả id, cwd, thời điểm cập nhật, agy có thêm tiêu đề. `session/load` phát lại toàn bộ lịch sử
  bằng `session/update` trước khi trả lời; client bỏ qua các tin đó. Có `session/resume` thì dùng nó, không phát lại.
- **Lượt:** chữ về bằng `agent_message_chunk`, suy nghĩ bằng `agent_thought_chunk`, tool bằng `tool_call` và
  `tool_call_update`. `session/cancel` kết thúc lượt với `stopReason: cancelled`.
- **Thử lại:** model lỗi thì omp không trả lỗi mà tự thử lại, mỗi lần gửi notification mở rộng `_omp/retry/start`
  (`sessionId`, `attempt`, `maxAttempts`, `errorMessage`). Client nhận mọi `_<agent>/retry/start` của phiên mình và hòn
  đảo hiện "omp thử lại 2/10: <lỗi>", để người dùng thấy và huỷ thay vì chờ mãi ở "đang nghĩ".
- **Quyền:** `session/request_permission` đưa lên hòn đảo như câu xin quyền của Claude. Đồng ý chọn lựa chọn
  `allow_once`, từ chối chọn `reject_once`; huỷ lượt thì trả `cancelled` cho mọi câu đang chờ. Agent có tự xin quyền hay
  không là do cài đặt của chính nó: omp để `tools.approvalMode = yolo` và agy mặc định đều ghi file không hỏi.
- **Lời dặn giọng nói:** `omp acp` không nhận cờ thêm system prompt, nên lần gửi đầu tiên sau mỗi lần mở tiến trình có
  thêm một khối chữ chứa `voice_prompt` trước câu hỏi.
- **Client không khai** `fs` hay `terminal`: agent tự đọc ghi file và chạy lệnh.

**Ghim phiên theo agent:** bảng `agent_session` (`agent`, `id`, `cwd`, `pinned_at`) thay bảng `claude_session`; dòng cũ
chuyển thành dòng của `claude`. Agent chưa có phiên ghim thì mở phiên mới ở `default_cwd` và ghim nó.

## Cài đặt và thứ tự ưu tiên

Cài đặt chỉnh trong cửa sổ cài đặt nằm trong bảng `setting` (khoá, giá trị JSON) của SQLite và đè lên `config.toml`.
Daemon không viết vào `config.toml`.

| Khoá | Đè lên |
|---|---|
| `agent` | `[agent] default` |
| `agent.<id>.model`, `agent.<id>.effort` | `[claude.process] model` với Claude; mặc định của CLI với agent khác |
| `wake.keywords`, `wake.threshold` | `[audio.wake] keywords`, `threshold` |
| `wake.voice_threshold` | `[audio.wake] voice_threshold` |
| `wake.voice_enabled` | Không có: mặc định true. Mẫu giọng ghi trong cửa sổ cài đặt thay `[audio.wake] voice_samples` |

Giá trị đã lưu mà không dùng được nữa (agent bị gỡ, cách viết có token lạ sau khi đổi model) thì daemon ghi cảnh báo và
dùng giá trị từ `config.toml`, không dừng.

## Lưu trữ và cấu hình

| Đường dẫn | Là gì |
|---|---|
| `~/.config/islet/config.toml` | Cấu hình người dùng; mẫu ở `data/config.example.toml` |
| `~/.local/share/islet/islet.db` | SQLite: phiên ghim, nhật ký các lần gọi (câu nghe được, intent, điểm, lớp, độ trễ) |
| `~/.local/share/islet/voice/sample-N.wav` | Các lần ghi mẫu giọng (16 kHz mono), thư mục 0700, file 0600. Giữ âm thanh chứ không chỉ đặc trưng, để đổi thuật toán không phải ghi lại |
| `/data/ai/islet/models` | Model KWS, VAD, ASR và giọng đọc; tải bằng `scripts/fetch-models.sh` (đồ nặng để trên /data) |
| `~/.local/share/islet/pipewire/islet-echo-cancel.conf` | Cấu hình module khử vọng của PipeWire, chạy trong tiến trình `pipewire -c` riêng do `islet-echo-cancel.service` quản; `scripts/install.sh` chép từ `packaging/pipewire` |
| `data/` trong repo | Thư viện câu, hành động, cấu hình mẫu. Người dùng thêm câu bằng `~/.config/islet/intents/*.yaml` và ghi đè hành động bằng `~/.config/islet/actions.yaml` (intent trùng tên thì bản người dùng thắng) |

Nhật ký các câu rơi xuống lớp 2 là nguồn để bổ sung câu mẫu: `islet log unmatched` liệt kê chúng.

## Quy ước mã

- Crate thư viện trả `Result<_, thiserror enum>`, binary dùng `anyhow`. Không `unwrap()` ngoài test.
- Log bằng `tracing`, mức qua `RUST_LOG`. Không ghi chữ người dùng nói vào log ở mức `info`; chỉ `debug`.
- Mỗi crate tự kiểm được: `islet-nlu` có test thuần; `islet-audio` có test với file wav trong `tests/fixtures`;
  `islet-claude` có test với một `claude` giả in stream-json; extension thử trong `tools/gnome-headless-test`.
