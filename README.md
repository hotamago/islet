<p align="center">
  <img src="docs/assets/logo.svg" width="128" alt="Logo Islet">
</p>

<h1 align="center">Islet</h1>

<p align="center">
  Trợ lý giọng nói kiểu "dynamic island" cho GNOME 50 Wayland. Gọi bằng "hey neko" hoặc phím tắt, một hòn đảo nhỏ với mèo Neko thả xuống từ mép trên màn hình.
</p>

<p align="center">
  <a href="https://github.com/hotamago/islet/actions/workflows/ci.yml"><img src="https://github.com/hotamago/islet/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="Giấy phép MIT">
  <img src="https://img.shields.io/badge/GNOME-50-4a86cf.svg" alt="GNOME 50">
  <img src="https://img.shields.io/badge/rust-1.90%2B-dea584.svg" alt="Rust 1.90+">
  <a href="https://ko-fi.com/hotamago"><img src="https://img.shields.io/badge/Ko--fi-hotamago-ff5e5b?logo=ko-fi&amp;logoColor=white" alt="Ủng hộ trên Ko-fi"></a>
</p>

<p align="center">
  <img src="docs/assets/demo.gif" width="720" alt="Demo Islet">
</p>

## Tính năng

- 🐱 **Biểu tượng mèo Neko & viền sáng theo giọng:** mặc định là mèo Neko vẽ bằng Cairo (có thể chuyển sang quả cầu Orb trong cài đặt), kết hợp viền sáng chạy quanh viên thuốc sáng và dày lên theo mức âm.
- ⚡ **Lệnh nhanh cục bộ:** nhận dạng tiếng Việt, khớp câu mẫu và đọc dự phòng offline chạy ngay trên máy.
- 🔊 **Giọng đọc đa nguồn (Online + Offline):** mặc định **Online + Offline** dùng **Microsoft Edge Neural** (`Hoài My` / `Nam Minh`), hỗ trợ **ElevenLabs** (nhập API key, model và voice ID riêng) và **Google Translate**; tự động rơi về **Offline** (**VieNeu-TTS v3 Turbo** `Trúc Ly` / `Ngọc Huyền` mặc định, hoặc **Piper** nhẹ cho laptop) khi mất mạng, lỗi hoặc hết quota. Có tuỳ chọn **Chỉ Offline** để giữ 100% dữ liệu trên máy.
- ⚙️ **Cửa sổ cài đặt 4 trang:** **Trợ lý** (agent lớp 2, model, effort, phiên, chế độ **YOLO**), **Giọng đọc**, **Từ đánh thức** và **Giao diện** (chủ đề, mèo Neko / Orb, biểu tượng thanh trên cùng, vị trí, phím tắt).
- 🤖 **Lớp 2 chọn được agent & chế độ YOLO:** câu không khớp lớp 1 được chuyển cho phiên cố định của Claude Code, omp, Antigravity (`agy`) hoặc agent ACP khai trong cấu hình; câu xin quyền gọn gàng, bật **YOLO** để agent tự chạy tool không hỏi lại.
- 🧩 **Trải nghiệm dùng mượt mà:** thẻ bám sát hòn đảo (`10px`), thanh nút nhanh trên thẻ (chép, ghim, thu gọn, hỏi tiếp, tắt tiếng giữ thẻ), gõ chữ trực tiếp hoặc sửa nhanh câu vừa nghe, hội thoại nối tiếp tự mở micro sau câu hỏi, trạng thái công cụ đang chạy kèm đồng hồ, âm báo ngắn (earcon), Markdown phong phú và phím tắt nhanh (`Return` xác nhận, `Ctrl+C` chép khi rê chuột).
- 🧭 **Biểu tượng thanh trên cùng:** menu nhanh để tạm dừng micro, bật/tắt YOLO, gọi hòn đảo, gõ lệnh hoặc mở Cài đặt.
- 🎙️ **Nghe thử & mẫu giọng từ đánh thức:** thấy chữ model đánh thức nghe được để chỉnh cách viết, hoặc ghi vài lần giọng chính mình như voice match của trợ lý điện thoại.
- 🛑 **Huỷ và cắt lời mọi lúc:** nói "huỷ", bấm Esc, nút đóng, hoặc bấm nút tắt tiếng; đang đọc thì nói "hey neko" để cắt lời.
- 🔒 **Riêng tư:** thu âm, dò từ đánh thức, cắt câu và nhận dạng tiếng Việt luôn xử lý cục bộ. Khi dùng giọng đọc **Online + Offline**, chỉ phần chữ cần đọc gửi tới nhà cung cấp giọng online đã chọn; chọn **Chỉ Offline** để không gửi đi đâu.

## Ảnh chụp

### Hòn đảo trên desktop

<table>
  <tr>
    <td align="center"><img src="docs/assets/shot-listening.png" width="420" alt="Đang nghe"><br><b>Đang nghe:</b> mèo Neko và viền sáng theo giọng nói.</td>
    <td align="center"><img src="docs/assets/shot-done.png" width="420" alt="Kết quả lớp 1"><br><b>Kết quả lớp 1:</b> "Đã chụp màn hình".</td>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/shot-answer.png" width="420" alt="Lớp 2 trả lời"><br><b>Lớp 2 trả lời:</b> thẻ sát đảo, đồng hồ và nút nhanh.</td>
    <td align="center"><img src="docs/assets/shot-confirm.png" width="420" alt="Hỏi lại"><br><b>Hỏi lại:</b> lệnh nguy hiểm hỏi trước khi làm.</td>
  </tr>
  <tr>
    <td align="center" colspan="2"><img src="docs/assets/shot-light.png" width="420" alt="Chủ đề sáng"><br><b>Chủ đề sáng:</b> thẻ theo màu hệ thống, viên thuốc giữ màu tối.</td>
  </tr>
</table>

### Cửa sổ cài đặt

<table>
  <tr>
    <td align="center"><img src="docs/assets/prefs-agent.png" width="420" alt="Cài đặt Trợ lý"><br><b>Trợ lý:</b> agent, chế độ YOLO, model, effort và phiên.</td>
    <td align="center"><img src="docs/assets/prefs-speech.png" width="420" alt="Cài đặt Giọng đọc"><br><b>Giọng đọc:</b> Online + Offline, Edge, ElevenLabs, VieNeu, Piper.</td>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/prefs-wake.png" width="420" alt="Cài đặt Từ đánh thức"><br><b>Từ đánh thức:</b> mẫu giọng, nghe thử và cách viết.</td>
    <td align="center"><img src="docs/assets/prefs-appearance.png" width="420" alt="Cài đặt Giao diện"><br><b>Giao diện:</b> màu, mèo Neko / Orb, biểu tượng thanh trên cùng.</td>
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
    match -->|"không khớp"| grace["Hiện câu 1,2 s cho kịp huỷ hoặc sửa"]
    grace --> layer2["Gửi agent lớp 2"]
    layer2 --> answer["Chữ trả về chảy dần vào thẻ, các đoạn đầu được đọc lên"]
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
        audio["islet-audio: KWS, VAD, ASR, earcon, TTS đa nguồn"]
        nlu["islet-nlu: khớp câu mẫu"]
        claude["islet-claude: phiên Claude Code"]
        acp["islet-acp: omp, agy (ACP)"]
        core --- audio
        core --- nlu
        core --- claude
        core --- acp
    end
    mic["Micro (PipeWire)"] --> core
    core <-->|"D-Bus"| ext["Extension GNOME Shell: hòn đảo, chỉ báo, phím tắt"]
    core --> speaker["Loa (Edge / ElevenLabs / Google → VieNeu / Piper)"]
    core --> cli["claude CLI (stream-json)"]
    core --> acpcli["omp acp, agy acp (ACP)"]
```

## Cần gì

- GNOME Shell 50 trên Wayland. Chỉ hỗ trợ cấu hình này.
- Micro và loa (PipeWire).
- Rust để build.
- Python 3.12 (cùng `uv` hoặc `venv`) để dùng **Edge Neural** và **VieNeu-TTS v3 Turbo** qua `scripts/setup-tts.sh` (bỏ qua nếu chỉ dùng Piper).
- `libespeak-ng1` cho giọng dự phòng Piper, cần espeak-ng 1.53 trở lên hoặc gói Debian/Ubuntu có bản vá từ 1.52.0+dfsg-5 (Ubuntu 25.10 trở lên có bản vá; 24.04 có 1.51 nên không đọc được Piper).
- Claude Code CLI, omp hoặc agy cho lớp 2 (chọn trong cửa sổ cài đặt). Không có thì lớp 1 vẫn chạy.

## Cài đặt

### Cài nhanh một lệnh (khuyên dùng cho người dùng mới)

Tự động cài gói hệ thống, tải bản phát hành mới nhất, tải model, cài giọng đọc Edge Neural & VieNeu-TTS v3 Turbo,
bật extension GNOME Shell và khởi động daemon (tự dùng `/data/ai/islet` nếu có `/data`, ngược lại `~/.local/share/islet`):

```sh
curl -fsSL https://raw.githubusercontent.com/hotamago/islet/main/scripts/install-all.sh | bash
```

Ngoài ra, mỗi lần cập nhật nhánh `release` GitHub Actions sẽ tự xuất sẵn gói **`.deb`**, **`.AppImage`**, tarball và
extension zip tại [Releases](https://github.com/hotamago/islet/releases):

- **Gói `.deb` (Ubuntu/Debian):** `sudo apt install ./islet_*_amd64.deb` rồi chạy `islet-setup` bằng user thường.
- **Gói `.AppImage`:** `chmod +x Islet-*-x86_64.AppImage && ./Islet-*-x86_64.AppImage` (chạy cài đặt cho user hiện tại).

> **Lưu ý:** nếu máy chưa cài CLI agent lớp 2 nào (`claude`, `omp`, `agy`), các lệnh nhanh cục bộ (lớp 1) vẫn chạy bình
> thường; khi nói câu ngoài từ điển, hòn đảo sẽ hiện thông báo nhắc cài ít nhất một CLI agent hỗ trợ.

### Cài thủ công từ mã nguồn

1. Tải model cục bộ. Script tải KWS, VAD, ASR tiếng Việt và giọng đọc Piper về `/data/ai/islet/models`.

   ```sh
   scripts/fetch-models.sh
   ```

2. Cài môi trường giọng đọc mặc định (**Edge Neural** & **VieNeu-TTS v3 Turbo** với `Trúc Ly` và `Ngọc Huyền`) vào `/data/ai/islet/venv-tts`. Bỏ qua bước này nếu chỉ muốn dùng Piper nhẹ cho laptop.

   ```sh
   scripts/setup-tts.sh
   ```

3. Cài Islet. Script build bản release, cài binary vào `~/.local/bin`, dữ liệu (gồm `tts_worker.py`) vào `~/.local/share/islet`, cấu hình mẫu vào `~/.config/islet/config.toml`, module khử vọng PipeWire vào `~/.config/pipewire/pipewire.conf.d`, unit systemd --user, rồi bật daemon.

   ```sh
   scripts/install.sh
   ```

   Thêm `--no-start` nếu chưa muốn bật daemon, `--no-aec` nếu không muốn cài module khử vọng. Module khử vọng giúp
   "hey neko" vẫn bắt được khi loa đang đọc; nó có hiệu lực sau khi đăng nhập lại.

4. Bật extension. `install.sh` đã chép extension qua `scripts/install-extension.sh`.

   ```sh
   gnome-extensions enable islet@hotamago.github.io
   ```

   Có thể phải đăng xuất rồi đăng nhập lại thì extension mới hiện.

5. Kiểm lại: `islet doctor` in từng phần đã sẵn sàng hay còn thiếu gì.

## Dùng

Mở cửa sổ cài đặt bằng `gnome-extensions prefs islet@hotamago.github.io`, từ biểu tượng trên thanh trên cùng hoặc app
Extensions:

- **Trợ lý:** chọn agent lớp 2, chế độ YOLO, model, effort và phiên.
- **Giọng nói:** gồm cả **Nhận dạng giọng nói (ASR)** (`Chỉ Offline` mặc định với Zipformer VI, có thể thêm Whisper Base/Turbo bằng `scripts/fetch-models.sh --whisper-base` / `--whisper-turbo`, hoặc bật `Online + Offline` với **Groq Whisper** miễn phí / **ElevenLabs Scribe**) và **Giọng đọc (TTS)** (`Online + Offline` hoặc `Chỉ Offline`, Edge Neural, ElevenLabs kèm API key/model/voice ID, Google Translate, VieNeu-TTS v3 Turbo `Trúc Ly`/`Ngọc Huyền` hoặc Piper, và nút **Nghe thử**).
- **Từ đánh thức:** ghi mẫu giọng, sửa cách viết, chỉnh ngưỡng và nghe thử.
- **Giao diện:** chọn màu (tự động / tối / sáng), biểu tượng (mèo Neko / quả cầu Orb), bật/tắt biểu tượng thanh trên cùng, vị trí và phím tắt.

Gọi bằng "hey neko" (hay "hi neko", "ok neko") hoặc phím tắt (mặc định Super+Alt+Space). Có thể bấm biểu tượng bàn
phím trên viên thuốc hoặc chọn từ menu thanh trên cùng để gõ trực tiếp; bấm vào câu đang chờ để sửa lại trước khi gửi.

Model KWS không bắt được giọng mình, hay bắt nhầm tiếng video thì ghi mẫu giọng: Cài đặt → Từ đánh thức → "Ghi mẫu giọng".

Nói câu lệnh. Vài ví dụ lớp 1:

| Nói | Làm |
|---|---|
| "chụp màn hình" | chụp màn hình vào `~/Pictures/Screenshots` |
| "tắt tiếng" | tắt tiếng loa |
| "chuyển cửa sổ" | chuyển cửa sổ như Alt+Tab |
| "khoá màn hình" | khoá màn hình |

Lệnh nguy hiểm như tắt máy, khởi động lại, đăng xuất thì hòn đảo hỏi lại trước. Trả lời bằng giọng, bấm nút hoặc nhấn `Return`.

Trên thẻ trả lời có các nút nhanh: **chép** (`Ctrl+C` khi rê chuột), **ghim** để không tự thu, **thu gọn** về viên thuốc,
**hỏi tiếp** bằng micro, và **tắt tiếng** (giữ nguyên thẻ). Lúc đang đọc có thể nói "hey neko", bấm Esc hay nút đóng để cắt lời.

Câu không khớp lớp 1 thì sang lớp 2. Hòn đảo hiện câu sẽ gửi trong 1,2 s. Huỷ trong lúc đó thì câu không được gửi.

Lượt gọi bằng giọng nói được đọc thành tiếng: kết quả lớp 1, câu hỏi lại, và các đoạn đầu câu trả lời của agent lớp 2
(mặc định tối đa 500 ký tự, thẻ vẫn hiện đủ). Lượt gõ chữ thì không đọc. Tắt hẳn bằng `[speech] enabled = false` trong cấu hình.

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
| `islet doctor` | Kiểm cấu hình, dữ liệu, model, TTS và kết nối |

## Cấu hình

| Đường dẫn | Là gì |
|---|---|
| `~/.config/islet/config.toml` | Cấu hình người dùng. Mẫu ở `data/config.example.toml` |
| `~/.config/agent-secrets/elevenlabs.apikey` | API key ElevenLabs cho TTS và Scribe STT (nếu dùng; thư mục `700`, file `600`, không lưu trong TOML/SQLite) |
| `~/.config/agent-secrets/groq.apikey` | API key Groq Whisper STT miễn phí (nếu dùng; thư mục `700`, file `600`, không lưu trong TOML/SQLite) |
| `~/.local/share/islet/islet.db` | SQLite: phiên ghim theo agent, cài đặt chỉnh trong cửa sổ cài đặt (gồm YOLO và giọng đọc), nhật ký các lần gọi |
| `/data/ai/islet/models` | Model KWS, VAD, ASR và giọng đọc Piper |
| `/data/ai/islet/venv-tts` | Môi trường Python dùng chung cho Edge Neural và VieNeu-TTS v3 Turbo |
| `~/.config/pipewire/pipewire.conf.d/islet-echo-cancel.conf` | Module khử vọng; xoá file này rồi đăng nhập lại để gỡ |
| `data/` trong repo | Thư viện câu, hành động, `tts_worker.py`, cấu hình mẫu |
| `~/.config/islet/intents/*.yaml` | Câu mẫu riêng, nạp sau thư viện chính |
| `~/.config/islet/actions.yaml` | Hành động riêng; intent trùng tên thì bản này thắng |

## Thêm lệnh mới

Thêm câu mẫu vào `data/intents/vi/*.yaml` và hành động vào `data/actions.yaml`. Không cần sửa Rust, trừ khi cần một
loại hành động mới. Chi tiết ở `docs/intents.md`.

## Lớp 2: chọn agent

Islet giữ một phiên cố định cho agent lớp 2, chạy trong một thư mục làm việc. Câu lớp 2 gửi vào phiên đó. Agent chọn
trong cửa sổ cài đặt (trang Trợ lý) hoặc bằng `[agent] default` trong cấu hình: Claude Code, omp, Antigravity (`agy`),
hoặc agent ACP khai trong `[agent.acp.<id>]`. Model, effort, phiên và chế độ **YOLO** đổi được lúc daemon đang chạy,
không phải khởi động lại. Phiên ghim theo từng agent:

- `islet session show [--agent <id>]`: xem phiên đang ghim.
- `islet session pin <id> [--cwd <dir>] [--agent <id>]`: ghim một phiên có sẵn.
- `islet session new [--agent <id>]`: bỏ ghim, lần sau tạo phiên mới.

Quyền: khi tắt YOLO, Claude xin quyền dùng tool qua hòn đảo; omp và agy chỉ hiện câu xin quyền khi agent gửi lên, và
nội dung được rút gọn dễ đọc thay vì JSON thô. Khi bật **YOLO** (trong trang Trợ lý hoặc menu thanh trên cùng), Islet
tự đồng ý yêu cầu gọi tool để agent làm liền mạch tới câu trả lời cuối (lệnh nguy hiểm ở lớp 1 như tắt máy vẫn luôn hỏi lại).
Hợp đồng chi tiết ở `docs/design.md`, mục "Lớp 2: chọn agent".

Đừng dùng cùng phiên trong terminal lúc Islet đang trả lời. Hai tiến trình cùng ghi một phiên thì lịch sử rẽ nhánh.
Islet cảnh báo khi thấy tiến trình khác đang giữ phiên.

## Riêng tư

- Thu âm, dò từ đánh thức, cắt câu và nhận dạng tiếng Việt luôn chạy cục bộ trên máy.
- Mẫu giọng chỉ lưu trên máy, ở `~/.local/share/islet/voice/`; xoá được trong cửa sổ cài đặt.
- Câu rơi xuống lớp 2 được gửi lên agent lớp 2 bạn chọn.
- Ở chế độ giọng đọc **Online + Offline** (mặc định), phần chữ cần đọc được gửi tới nhà cung cấp online đang chọn
  (Microsoft Edge Neural, ElevenLabs hoặc Google Translate). Chọn **Chỉ Offline** trong trang **Giọng đọc** để mọi thứ
  (cả giọng đọc) chạy 100% cục bộ bằng VieNeu-TTS v3 Turbo hoặc Piper.
- API key ElevenLabs chỉ lưu trong `~/.config/agent-secrets/elevenlabs.apikey` (quyền `600`).

## Gỡ lỗi

| Việc | Lệnh |
|---|---|
| Kiểm cấu hình, dữ liệu, model, TTS, kết nối | `islet doctor` |
| Xem log daemon | `journalctl --user -u islet -f` |
| Xem câu rơi xuống lớp 2 | `islet log unmatched` |
| Extension không hiện | `journalctl --user -b /usr/bin/gnome-shell \| grep -i islet` |
| Thử giọng đọc, loa | `islet speak "xin chào"` |

Daemon chạy dưới systemd --user. Khởi động lại bằng `systemctl --user restart islet`.

## Tài liệu

| File | Nội dung |
|---|---|
| `docs/design.md` | Thiết kế và hợp đồng giữa các phần: trạng thái, D-Bus, định dạng YAML |
| `docs/audio.md` | Lớp âm thanh: KWS, mẫu giọng, VAD, ASR, earcon và TTS đa nguồn |
| `docs/intents.md` | Cú pháp câu mẫu, danh sách lệnh, cách thêm lệnh |
| `docs/claude.md` | Cầu nối tới Claude Code và phiên ghim |
| `docs/extension.md` | Extension GNOME Shell: giao diện, mèo Neko, chỉ báo, cài đặt, cách thử |
| `docs/development.md` | Dựng từ mã nguồn, chạy thử, test, kiểm trước PR, phát hành |
| `CONTRIBUTING.md` | Cách đóng góp, quy trình PR, cách thêm lệnh lớp 1 |
| `SECURITY.md` | Báo lỗ hổng riêng, phạm vi bảo mật |
| `CODE_OF_CONDUCT.md` | Quy tắc ứng xử |
| `CHANGELOG.md` | Thay đổi theo phiên bản |
| `AGENTS.md` | Bố cục repo, lệnh build/test, quy tắc cho người và agent sửa code |

## Đóng góp

Báo lỗi, thêm câu lệnh tiếng Việt, sửa code: xem `CONTRIBUTING.md`. Dựng và chạy thử: `docs/development.md`.

## Ủng hộ

Nếu Islet hữu ích với bạn, có thể mời mình một ly cà phê qua [Ko-fi](https://ko-fi.com/hotamago).

## Giấy phép

MIT, xem `LICENSE`. File âm thanh trong `tests/fixtures` sinh bằng giọng Piper `en_US-amy-low` (dữ liệu Mimic 3 của
Mycroft) và `vi_VN-vais1000-medium` (bộ VAIS-1000, CC BY 4.0). Giọng đọc dự phòng Piper cũng là `vi_VN-vais1000-medium`,
tải về lúc cài, không nằm trong repo.
