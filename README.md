<p align="center">
  <img src="docs/assets/logo.svg" width="128" alt="Logo Islet">
</p>

<h1 align="center">Islet</h1>

<p align="center">
  Trợ lý giọng nói kiểu "dynamic island" cho GNOME 50 Wayland. Gọi bằng "hey neko" hoặc phím tắt, một hòn đảo nhỏ thả xuống từ mép trên màn hình.
</p>

<p align="center">
  <a href="https://github.com/hotamago/islet/actions/workflows/ci.yml"><img src="https://github.com/hotamago/islet/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="Giấy phép MIT">
  <img src="https://img.shields.io/badge/GNOME-50-4a86cf.svg" alt="GNOME 50">
  <img src="https://img.shields.io/badge/rust-1.90%2B-dea584.svg" alt="Rust 1.90+">
</p>

<p align="center">
  <img src="docs/assets/demo.gif" width="720" alt="Demo Islet">
</p>

## Tính năng

- ⚡ **Lệnh nhanh cục bộ:** nhận dạng tiếng Việt, khớp câu mẫu và đọc thành tiếng chạy ngay trên máy, không cần mạng.
- ⚙️ **Cửa sổ cài đặt:** chọn agent lớp 2 (Claude Code, omp hoặc Antigravity), model, effort và phiên; sửa từ đánh thức và nghe thử ngay trong đó.
- 🤖 **Lớp 2 chọn được agent:** câu không khớp lớp 1 được chuyển cho phiên cố định của Claude Code, omp, Antigravity hoặc agent ACP khai trong cấu hình.
- 🎙️ **Nghe thử từ đánh thức:** thấy chữ model đánh thức nghe được để chỉnh cách viết.
- 🎤 **Từ đánh thức theo giọng bạn:** ghi vài lần trong cửa sổ cài đặt, như voice match của trợ lý điện thoại; dò theo cách chính bạn phát âm.
- ✨ **Viền sáng theo giọng:** viền sáng chạy quanh viên thuốc, sáng và dày lên theo mức âm.
- 🔊 **Đọc thành tiếng:** kết quả lớp 1, câu hỏi lại và đoạn đầu câu trả lời được đọc bằng giọng chạy cục bộ.
- 🛑 **Huỷ mọi lúc:** nói "huỷ", bấm Esc hay nút đóng. Đang đọc thì nói "hey neko" để cắt lời.
- 🔒 **Riêng tư:** âm thanh xử lý cục bộ, chỉ câu rơi xuống lớp 2 mới được gửi lên agent.

## Ảnh chụp

<table>
  <tr>
    <td align="center"><img src="docs/assets/shot-listening.png" width="420" alt="Đang nghe"><br><b>Đang nghe:</b> sóng âm theo giọng nói.</td>
    <td align="center"><img src="docs/assets/shot-done.png" width="420" alt="Kết quả lớp 1"><br><b>Kết quả lớp 1:</b> "Đã chụp màn hình".</td>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/shot-answer.png" width="420" alt="Lớp 2 trả lời"><br><b>Lớp 2 trả lời:</b> chữ chảy dần vào hòn đảo.</td>
    <td align="center"><img src="docs/assets/shot-confirm.png" width="420" alt="Hỏi lại"><br><b>Hỏi lại:</b> lệnh nguy hiểm hỏi trước khi làm.</td>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/shot-light.png" width="420" alt="Chủ đề sáng"><br><b>Chủ đề sáng:</b> giao diện theo màu hệ thống.</td>
    <td align="center"><img src="docs/assets/prefs-agent.png" width="420" alt="Cài đặt Trợ lý"><br><b>Cài đặt Trợ lý:</b> chọn agent, model, effort và phiên.</td>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/prefs-wake.png" width="420" alt="Cài đặt Từ đánh thức"><br><b>Cài đặt Từ đánh thức:</b> nghe thử, thấy chữ model nghe được.</td>
    <td></td>
  </tr>
</table>

## Cách hoạt động

Một lần gọi đi qua các bước sau.

```mermaid
flowchart TD
    call["Gọi: hey neko hoặc phím tắt"] --> listen["Nghe, cắt câu khi im lặng (VAD)"]
    listen --> asr["Nhận dạng tiếng Việt, chạy cục bộ (ASR)"]
    asr --> match["Khớp câu mẫu (lớp 1)"]
    match -->|"khớp"| layer1["Chạy hành động, hiện và đọc kết quả ngắn"]
    match -->|"không khớp"| grace["Hiện câu 1,2 s cho kịp huỷ"]
    grace --> layer2["Gửi agent lớp 2"]
    layer2 --> answer["Chữ trả về chảy dần vào hòn đảo, đoạn đầu được đọc lên"]
    layer1 --> hide["Thu hòn đảo"]
    answer --> hide
    cancel["Huỷ: nói huỷ, Esc, nút đóng"] -.-> listen
    cancel -.-> grace
    cancel -.-> layer2
    cancel -.-> answer
    cancel -.-> hide
```

Daemon Rust chạy dưới systemd --user, giữ micro và các model. Extension GNOME Shell vẽ hòn đảo và làm các việc chỉ
shell làm được. Hai bên nói chuyện qua D-Bus.

```mermaid
flowchart LR
    subgraph daemon["Daemon Rust (systemd --user)"]
        core["islet: máy trạng thái, D-Bus, hành động"]
        audio["islet-audio: KWS, VAD, ASR, TTS"]
        nlu["islet-nlu: khớp câu mẫu"]
        claude["islet-claude: phiên Claude Code"]
        acp["islet-acp: omp, agy (ACP)"]
        core --- audio
        core --- nlu
        core --- claude
        core --- acp
    end
    mic["Micro (PipeWire)"] --> core
    core <-->|"D-Bus"| ext["Extension GNOME Shell: hòn đảo, phím tắt, hành động"]
    core --> speaker["Loa (giọng đọc cục bộ)"]
    core --> cli["claude CLI (stream-json)"]
    core --> acpcli["omp acp, agy acp (ACP)"]
```

## Cần gì

- GNOME Shell 50 trên Wayland. Chỉ hỗ trợ cấu hình này.
- Micro và loa (PipeWire).
- Rust để build.
- `libespeak-ng1` cho giọng đọc, cần espeak-ng 1.53 trở lên hoặc gói Debian/Ubuntu có bản vá từ 1.52.0+dfsg-5
  (Ubuntu 25.10 trở lên có bản vá; 24.04 có 1.51 nên không đọc được). Không có thì Islet chỉ không đọc.
- Claude Code CLI, omp hoặc agy cho lớp 2 (chọn trong cửa sổ cài đặt). Không có thì lớp 1 vẫn chạy.

## Cài đặt

1. Tải model. Script tải KWS, VAD, ASR tiếng Việt và giọng đọc về `/data/ai/islet/models`.

   ```sh
   scripts/fetch-models.sh
   ```

2. Cài. Script build bản release, cài binary vào `~/.local/bin`, dữ liệu vào `~/.local/share/islet`, cấu hình mẫu vào
   `~/.config/islet/config.toml`, module khử vọng PipeWire vào `~/.config/pipewire/pipewire.conf.d`, unit systemd
   --user, rồi bật daemon.

   ```sh
   scripts/install.sh
   ```

   Thêm `--no-start` nếu chưa muốn bật daemon, `--no-aec` nếu không muốn cài module khử vọng. Module khử vọng giúp
   "hey neko" vẫn bắt được khi loa đang đọc; nó có hiệu lực sau khi đăng nhập lại.

3. Bật extension. `install.sh` đã chép extension qua `scripts/install-extension.sh`.

   ```sh
   gnome-extensions enable islet@hotamago.github.io
   ```

   Có thể phải đăng xuất rồi đăng nhập lại thì extension mới hiện.

4. Kiểm lại: `islet doctor` in từng phần đã sẵn sàng hay còn thiếu gì.

## Dùng

Mở cửa sổ cài đặt bằng `gnome-extensions prefs islet@hotamago.github.io` hoặc từ app Extensions: trang Trợ lý chọn
agent lớp 2, model, effort và phiên; trang Từ đánh thức sửa cách viết, ngưỡng và nghe thử; trang Giao diện chỉnh màu,
vị trí và phím tắt.

Gọi bằng "hey neko" (hay "hi neko", "ok neko") hoặc phím tắt. Phím tắt mặc định là Super+Alt+Space, đổi trong cài đặt extension.

Model KWS không bắt được giọng mình, hay bắt nhầm tiếng video thì ghi mẫu giọng: Cài đặt, trang Từ đánh thức, "Ghi mẫu giọng".

Nói câu lệnh. Vài ví dụ lớp 1:

| Nói | Làm |
|---|---|
| "chụp màn hình" | chụp màn hình vào `~/Pictures/Screenshots` |
| "tắt tiếng" | tắt tiếng loa |
| "chuyển cửa sổ" | chuyển cửa sổ như Alt+Tab |
| "khoá màn hình" | khoá màn hình |

Lệnh nguy hiểm như tắt máy, khởi động lại, đăng xuất thì hòn đảo hỏi lại trước. Trả lời bằng giọng hoặc bấm.

Huỷ được: nói "huỷ", bấm Esc, hoặc bấm nút đóng. Lúc đang đọc thì "hey neko", Esc hay nút đóng cắt tiếng; nói "huỷ"
dùng được khi không đọc.

Câu không khớp lớp 1 thì sang lớp 2. Hòn đảo hiện câu sẽ gửi trong 1,2 s. Huỷ trong lúc đó thì câu không được gửi.

Lượt gọi bằng giọng nói được đọc thành tiếng: kết quả lớp 1, câu hỏi lại, và đoạn đầu câu trả lời của agent lớp 2 (thẻ
vẫn hiện đủ). Lượt gõ chữ thì không đọc. Nói "hey neko", bấm Esc hay nút đóng để cắt lời đọc. Tắt hẳn bằng
`[speech] enabled = false` trong cấu hình.

## Lệnh CLI

Binary `islet` có các lệnh sau. Mọi lệnh nhận `--config <file>` để dùng file cấu hình khác.

| Lệnh | Việc |
|---|---|
| `islet run` | Chạy daemon (systemd --user gọi lệnh này). Có `--no-audio`, `--wav <file>`, `--no-claude`, `--no-speech` |
| `islet activate` | Bắt đầu nghe như vừa gọi từ đánh thức |
| `islet cancel` | Huỷ việc đang làm |
| `islet state` | In trạng thái hiện tại của daemon |
| `islet say <câu>` | Gửi một câu như vừa nói (bỏ qua micro) |
| `islet respond <request_id> <choice>` | Trả lời câu hỏi xác nhận đang chờ; `choice` là `allow` hoặc `deny` |
| `islet nlu <câu>` | Thử khớp câu ở lớp 1, không cần daemon |
| `islet speak [--out <file.wav>] <câu>` | Đọc thử một câu bằng giọng đã cấu hình, không cần daemon |
| `islet session show [--agent <id>]` | In phiên đang ghim của agent (mặc định `claude`) |
| `islet session pin <id> [--cwd <dir>] [--agent <id>]` | Ghim một phiên có sẵn cho agent |
| `islet session new [--agent <id>]` | Bỏ ghim; lần gọi lớp 2 tiếp theo tạo phiên mới |
| `islet log unmatched [--limit <n>]` | Các câu rơi xuống lớp 2, nhiều nhất trước: ứng viên để thêm câu mẫu |
| `islet doctor` | Kiểm cấu hình, dữ liệu, model và kết nối |

## Cấu hình

| Đường dẫn | Là gì |
|---|---|
| `~/.config/islet/config.toml` | Cấu hình người dùng. Mẫu ở `data/config.example.toml` |
| `~/.local/share/islet/islet.db` | SQLite: phiên ghim theo agent, cài đặt chỉnh trong cửa sổ cài đặt, nhật ký các lần gọi |
| `/data/ai/islet/models` | Model KWS, VAD, ASR và giọng đọc |
| `~/.config/pipewire/pipewire.conf.d/islet-echo-cancel.conf` | Module khử vọng; xoá file này rồi đăng nhập lại để gỡ |
| `data/` trong repo | Thư viện câu, hành động, cấu hình mẫu |
| `~/.config/islet/intents/*.yaml` | Câu mẫu riêng, nạp sau thư viện chính |
| `~/.config/islet/actions.yaml` | Hành động riêng; intent trùng tên thì bản này thắng |

## Thêm lệnh mới

Thêm câu mẫu vào `data/intents/vi/*.yaml` và hành động vào `data/actions.yaml`. Không cần sửa Rust, trừ khi cần một
loại hành động mới. Chi tiết ở `docs/intents.md`.

## Lớp 2: chọn agent

Islet giữ một phiên cố định cho agent lớp 2, chạy trong một thư mục làm việc. Câu lớp 2 gửi vào phiên đó. Agent chọn
trong cửa sổ cài đặt (trang Trợ lý) hoặc bằng `[agent] default` trong cấu hình: Claude Code, omp, Antigravity (`agy`),
hoặc agent ACP khai trong `[agent.acp.<id>]`. Model, effort và phiên đổi được lúc daemon đang chạy, không phải khởi
động lại. Phiên ghim theo từng agent:

- `islet session show [--agent <id>]`: xem phiên đang ghim.
- `islet session pin <id> [--cwd <dir>] [--agent <id>]`: ghim một phiên có sẵn.
- `islet session new [--agent <id>]`: bỏ ghim, lần sau tạo phiên mới.

Quyền: Claude xin quyền dùng tool qua hòn đảo. omp và agy tự quyết có xin quyền hay không theo cài đặt của chính
chúng, nên Islet chỉ hiện câu xin quyền khi agent gửi lên. Hợp đồng chi tiết ở `docs/design.md`, mục "Lớp 2: chọn
agent".

Đừng dùng cùng phiên trong terminal lúc Islet đang trả lời. Hai tiến trình cùng ghi một phiên thì lịch sử rẽ nhánh.
Islet cảnh báo khi thấy tiến trình khác đang giữ phiên.

## Riêng tư

Âm thanh xử lý cục bộ: dò từ đánh thức, cắt câu, nhận dạng, đọc thành tiếng đều chạy trên máy. Chỉ câu rơi xuống lớp 2
mới được gửi lên agent lớp 2. Mẫu giọng chỉ lưu trên máy, ở `~/.local/share/islet/voice/`; xoá được trong cửa sổ cài
đặt.

## Gỡ lỗi

| Việc | Lệnh |
|---|---|
| Kiểm cấu hình, dữ liệu, model, kết nối | `islet doctor` |
| Xem log daemon | `journalctl --user -u islet -f` |
| Xem câu rơi xuống lớp 2 | `islet log unmatched` |
| Extension không hiện | `journalctl --user -b /usr/bin/gnome-shell \| grep -i islet` |
| Thử giọng đọc, loa | `islet speak "xin chào"` |

Daemon chạy dưới systemd --user. Khởi động lại bằng `systemctl --user restart islet`.

## Tài liệu

| File | Nội dung |
|---|---|
| `docs/design.md` | Thiết kế và hợp đồng giữa các phần: trạng thái, D-Bus, định dạng YAML |
| `docs/intents.md` | Cú pháp câu mẫu, danh sách lệnh, cách thêm lệnh |
| `docs/claude.md` | Cầu nối tới Claude Code và phiên ghim |
| `docs/extension.md` | Extension GNOME Shell: giao diện, hành động, cách thử |
| `docs/development.md` | Dựng từ mã nguồn, chạy thử, test, kiểm trước PR, phát hành |
| `CONTRIBUTING.md` | Cách đóng góp, quy trình PR, cách thêm lệnh lớp 1 |
| `SECURITY.md` | Báo lỗ hổng riêng, phạm vi bảo mật |
| `CODE_OF_CONDUCT.md` | Quy tắc ứng xử |
| `CHANGELOG.md` | Thay đổi theo phiên bản |
| `AGENTS.md` | Bố cục repo, lệnh build/test, quy tắc cho người và agent sửa code |

## Đóng góp

Báo lỗi, thêm câu lệnh tiếng Việt, sửa code: xem `CONTRIBUTING.md`. Dựng và chạy thử: `docs/development.md`.

## Giấy phép

MIT, xem `LICENSE`. File âm thanh trong `tests/fixtures` sinh bằng giọng Piper `en_US-amy-low` (dữ liệu Mimic 3 của
Mycroft) và `vi_VN-vais1000-medium` (bộ VAIS-1000, CC BY 4.0). Giọng đọc mặc định cũng là `vi_VN-vais1000-medium`, tải
về lúc cài, không nằm trong repo.
