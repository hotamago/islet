<div align="center">
  <img src="docs/assets/banner.svg" alt="Islet — Trợ lý giọng nói Dynamic Island cho GNOME 50 Wayland" width="100%" />

  <p>
    <img src="https://img.shields.io/badge/GNOME-50%20%C2%B7%20Wayland-4a86cf?style=flat-square&logo=gnome&logoColor=white" alt="GNOME 50 Wayland" />
    <a href="https://github.com/hotamago/islet/releases/latest"><img src="https://img.shields.io/github/v/release/hotamago/islet?style=flat-square&color=8a5cff" alt="Release" /></a>
    <a href="https://github.com/hotamago/islet/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/hotamago/islet/ci.yml?branch=main&style=flat-square&label=CI" alt="CI" /></a>
    <img src="https://img.shields.io/badge/Rust-1.90%2B-dea584?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.90+" />
    <img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="Giấy phép MIT" />
    <a href="https://github.com/hotamago/islet"><img src="https://img.shields.io/github/stars/hotamago/islet?style=social" alt="GitHub stars" /></a>
    <a href="https://ko-fi.com/hotamago"><img src="https://img.shields.io/badge/Ko--fi-hotamago-ff5e5b?style=flat-square&logo=ko-fi&logoColor=white" alt="Ko-fi" /></a>
  </p>

  <p><b>Trợ lý giọng nói kiểu Dynamic Island cho GNOME 50 Wayland — gọi “hey neko”, mèo Neko thả xuống từ mép trên màn hình.</b></p>

  <p>
    <a href="#điểm-nổi-bật">Tính năng</a> ·
    <a href="#cài-đặt-nhanh">Cài đặt</a> ·
    <a href="#ảnh-chụp">Ảnh chụp</a> ·
    <a href="#agent-và-giọng-nói">Agent &amp; Giọng nói</a> ·
    <a href="#tài-liệu">Tài liệu</a> ·
    <a href="#ủng-hộ">Ủng hộ</a>
  </p>

  <p><b>Nếu Islet giúp ích cho workflow của bạn, hãy <a href="https://github.com/hotamago/islet">tặng một ⭐ sao</a> nhé — điều đó giúp nhiều người biết tới dự án hơn!</b></p>

  <p>
    <b>Tiếng Việt</b> ·
    <a href="docs/readme/README.en.md">English</a>
  </p>
</div>

---

Điều khiển desktop Linux bằng giọng nói thường phải đánh đổi: hoặc chạy lệnh cứng nhắc, hoặc gửi mọi âm thanh lên cloud và mất focus cửa sổ đang làm việc. **Islet** kết hợp cả hai: thu âm, dò từ đánh thức **“hey neko”**, cắt câu và nhận dạng tiếng Việt đều chạy cục bộ ngay trên máy. Lệnh nhanh (chụp màn hình, âm lượng, cửa sổ, khoá máy…) thực thi tức thì qua lớp 1.

Khi câu hỏi vượt ngoài từ điển lớp 1, Islet tự chuyển sang **phiên cố định của agent lớp 2** bạn chọn (**Claude Code**, **omp**, **Antigravity** hoặc bất kỳ agent ACP nào). Kết quả chảy dần trên một viên thuốc không cướp focus, có nút nhanh, giọng đọc tự nhiên, chế độ **YOLO** và hỗ trợ song ngữ **Việt / Anh**.

<div align="center">
  <img src="docs/assets/demo.gif" width="760" alt="Demo Islet hoạt động trên GNOME 50 Wayland" />
  <br />
  <sub>Gọi bằng “hey neko” hoặc <code>Super+Alt+Space</code> — trả lời chảy dần, không cướp focus.</sub>
</div>

<br />

<div align="center">
  <h3>Thích Islet? Tiếp sức cho dự án mã nguồn mở này nhé.</h3>
  <p>Islet hoàn toàn miễn phí và mã nguồn mở. Một ly cà phê (hoặc một sao GitHub) giúp thêm nhiều tính năng mới.</p>
  <p>
    <a href="https://ko-fi.com/hotamago"><img src="https://img.shields.io/badge/Ủng_hộ_trên_Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Ủng hộ trên Ko-fi" height="40" /></a>
    &nbsp;
    <a href="https://github.com/hotamago/islet"><img src="https://img.shields.io/badge/Tặng_sao_GitHub-181717?style=for-the-badge&logo=github&logoColor=white" alt="Star on GitHub" height="40" /></a>
  </p>
</div>

## Mục lục

- [Điểm nổi bật](#điểm-nổi-bật)
- [Cài đặt nhanh](#cài-đặt-nhanh)
- [Agent và giọng nói](#agent-và-giọng-nói)
- [Ảnh chụp](#ảnh-chụp)
- [Bắt đầu nhanh](#bắt-đầu-nhanh)
- [Cách hoạt động](#cách-hoạt-động)
- [Lệnh CLI và cấu hình](#lệnh-cli-và-cấu-hình)
- [Riêng tư](#riêng-tư)
- [Gỡ lỗi](#gỡ-lỗi)
- [Tài liệu](#tài-liệu)
- [Đóng góp](#đóng-góp)
- [Star history](#star-history)
- [Ủng hộ](#ủng-hộ)
- [Giấy phép](#giấy-phép)

## Điểm nổi bật

- 🐱 **Mèo Neko neon & viền sáng theo giọng:** avatar mèo Neko vẽ bằng Cairo (chuyển được sang quả cầu **Orb**) cùng viền sáng chạy quanh viên thuốc theo mức âm.
- ⚡ **Lệnh nhanh 100% cục bộ (lớp 1):** khớp câu mẫu tiếng Việt, điều khiển cửa sổ, chụp màn hình, âm lượng, khoá máy tức thì mà không cần internet.
- 🤖 **Lớp 2 đa agent & chế độ YOLO:** nối phiên cố định của **Claude Code**, **omp**, **Antigravity (`agy`)** hoặc agent ACP tuỳ chỉnh; bật **YOLO** để agent tự chạy tool không hỏi lại.
- 🎙️ **ASR mix Việt–Anh tuỳ chọn:** mặc định **Chỉ Offline** (Zipformer VI); thêm Whisper ONNX hoặc bật **Online + Offline** với **Groq Whisper** miễn phí / **ElevenLabs Scribe**.
- 🔊 **TTS đa nguồn, tự dự phòng Offline:** mặc định **Microsoft Edge Neural** (`Hoài My` / `Nam Minh`), hỗ trợ **ElevenLabs** & **Google Translate**, tự rơi về **VieNeu-TTS v3 Turbo** hoặc **Piper** nhẹ.
- 🎛️ **Cửa sổ cài đặt 5 trang GTK4/libadwaita:** **Chung**, **Trợ lý**, **Giọng nói**, **Từ đánh thức**, **Giới thiệu** — bật/tắt sống **TTS** và **từ đánh thức** không cần khởi động lại.
- 🌐 **Đa ngôn ngữ & tự kiểm tra cập nhật:** đổi **Tiếng Việt / English / Theo hệ thống** áp dụng tức thì; tự báo khi có bản mới trên GitHub Releases (có thể tắt).
- 🔒 **Riêng tư & kiểm soát toàn diện:** chế độ **Chỉ Offline** cho cả ASR và TTS, công tắc tạm tắt micro trên thanh trên cùng, nói “huỷ” / `Esc` / cắt lời bất kỳ lúc nào.

## Cài đặt nhanh

### Một lệnh tự động (khuyên dùng)

Tự cài gói hệ thống, tải bản phát hành mới nhất, tải model, cài giọng **Edge Neural** & **VieNeu-TTS v3 Turbo**, bật extension GNOME Shell và khởi động daemon (tự dùng `/data/ai/islet` nếu có `/data`, ngược lại `~/.local/share/islet`):

```sh
curl -fsSL https://raw.githubusercontent.com/hotamago/islet/main/scripts/install-all.sh | bash
```

### Tải gói dựng sẵn ([GitHub Releases](https://github.com/hotamago/islet/releases/latest))

Mỗi lần cập nhật nhánh `release`, GitHub Actions tự xuất sẵn `.deb`, `.AppImage`, `.tar.gz` và gói extension `.zip`:

```sh
# Debian / Ubuntu (.deb)
sudo apt install ./islet_*_amd64.deb
islet-setup                              # chạy bằng user thường để tải model & bật extension

# AppImage (mọi bản Linux có GNOME 50 Wayland)
chmod +x Islet-*-x86_64.AppImage
./Islet-*-x86_64.AppImage
```

> **Lưu ý:** nếu máy chưa cài CLI agent lớp 2 nào (`claude`, `omp`, `agy`), các lệnh nhanh cục bộ (lớp 1) vẫn chạy bình thường; khi nói câu ngoài từ điển, hòn đảo sẽ nhắc cài ít nhất một CLI agent hỗ trợ.

<details>
<summary><b>Yêu cầu hệ thống &amp; cài thủ công từ mã nguồn</b></summary>

**Yêu cầu:**
- **GNOME Shell 50 trên Wayland** (chỉ hỗ trợ cấu hình này).
- Micro và loa (PipeWire).
- **Rust 1.90+** để build từ mã nguồn.
- **Python 3.12** (`uv` hoặc `venv`) cho **Edge Neural** và **VieNeu-TTS v3 Turbo** (bỏ qua nếu chỉ dùng Piper).
- `libespeak-ng1` cho Piper (Ubuntu 25.10+ / espeak-ng 1.53+).
- Tuỳ chọn: `claude`, `omp` hoặc `agy` cho lớp 2.

**Các bước cài từ mã nguồn:**

```sh
git clone https://github.com/hotamago/islet.git
cd islet

# 1. Tải model cục bộ (KWS, VAD, ASR Zipformer VI, Piper)
scripts/fetch-models.sh
# Tuỳ chọn model mix Việt–Anh offline:
# scripts/fetch-models.sh --whisper-base   # hoặc --whisper-turbo

# 2. Cài môi trường Edge Neural & VieNeu-TTS v3 Turbo (Trúc Ly, Ngọc Huyền)
scripts/setup-tts.sh

# 3. Build release, cài binary, dữ liệu, khử vọng PipeWire, systemd --user & extension
scripts/install.sh            # thêm --no-start hoặc --no-aec nếu muốn

# 4. Bật extension và kiểm tra (lần đầu có thể cần đăng xuất rồi đăng nhập lại)
gnome-extensions enable islet@hotamago.github.io
islet doctor
```

</details>

<details>
<summary><b>Gỡ cài đặt</b></summary>

```sh
scripts/uninstall.sh            # dừng dịch vụ, tắt extension; xoá binary, unit, khử vọng, extension và dữ liệu
scripts/uninstall.sh --purge    # xoá thêm ~/.config/islet và toàn bộ ~/.local/share/islet
```

Gói .deb: chạy `islet-setup --uninstall [--purge]` trước khi gỡ gói — nó gọi `scripts/uninstall.sh` đã cài trong
`/usr/share/islet` để dọn phần của user. Cấu hình, phiên ghim, mẫu giọng, model (ở `/data/ai/islet/models`, không bao giờ
bị xoá) và môi trường giọng đọc được giữ lại để cài lại vẫn còn.

</details>

## Agent và giọng nói

### Agent lớp 2 hỗ trợ

Đổi agent, model, effort, phiên ghim và chế độ **YOLO** ngay trong **Cài đặt → Trợ lý** mà không cần khởi động lại daemon.

| Agent | Giao thức | Ghi chú |
| --- | --- | --- |
| **Claude Code** (`claude`) | `stream-json` | Giữ phiên cố định, xin quyền dùng tool qua hòn đảo |
| **omp** | ACP | Tự báo khi model retry (`omp thử lại 2/10…`), rút gọn lời xin quyền |
| **Antigravity** (`agy`) | ACP | Chuyển đổi nhanh với Claude/omp trong cùng giao diện |
| **Agent ACP khác** | ACP | Khai báo thêm trong `[agent.acp.<id>]` của `config.toml` |

### Nhận dạng giọng nói (ASR)

| Chế độ | Nhà cung cấp | Ghi chú |
| --- | --- | --- |
| **Offline** *(mặc định)* | **Zipformer VI** | Nhẹ, nhanh, chạy 100% cục bộ cho tiếng Việt |
| **Offline** *(tuỳ chọn)* | **Whisper ONNX** | `base` / `small` / `turbo` — tốt cho câu mix Việt–Anh |
| **Online + Offline** | **Groq Whisper** | Gói miễn phí (`~/.config/agent-secrets/groq.apikey`), tự rơi về Offline |
| **Online + Offline** | **ElevenLabs Scribe** | `scribe_v2` / `scribe_v1`, dùng chung API key ElevenLabs |

### Giọng đọc (TTS)

| Chế độ | Nhà cung cấp | Giọng mặc định / ghi chú |
| --- | --- | --- |
| **Online** *(mặc định)* | **Microsoft Edge Neural** | `Hoài My` (Nữ) / `Nam Minh` (Nam), tự nhiên, miễn phí |
| **Online** | **ElevenLabs** | Nhập API key, model & Voice ID riêng (dùng giọng mặc định trên gói free) |
| **Online** | **Google Translate** | Dự phòng nhanh, không cần API key |
| **Offline** *(mặc định)* | **VieNeu-TTS v3 Turbo** | `Trúc Ly` / `Ngọc Huyền` (48 kHz, chạy cục bộ) |
| **Offline** *(nhẹ)* | **Piper** | `vi_VN-vais1000-medium`, tối ưu cho laptop |

> Mọi chế độ Online đều **tự động rơi về Offline** khi mất mạng, lỗi kết nối hoặc hết quota. Bật **Chỉ Offline** hoặc tắt hẳn TTS ngay trên trang **Giọng nói**.

## Ảnh chụp

### Hòn đảo trên desktop

<table align="center">
  <tr>
    <td align="center" width="50%"><img src="docs/assets/shot-listening.png" width="410" alt="Đang nghe" /><br /><sub><b>Đang nghe</b> — mèo Neko và viền sáng nhịp theo giọng nói</sub></td>
    <td align="center" width="50%"><img src="docs/assets/shot-done.png" width="410" alt="Kết quả lớp 1" /><br /><sub><b>Lớp 1 tức thì</b> — “Đã chụp màn hình”</sub></td>
  </tr>
  <tr>
    <td align="center" width="50%"><img src="docs/assets/shot-answer.png" width="410" alt="Lớp 2 trả lời" /><br /><sub><b>Lớp 2 trả lời</b> — thẻ sát đảo, đồng hồ và thanh nút nhanh</sub></td>
    <td align="center" width="50%"><img src="docs/assets/shot-confirm.png" width="410" alt="Hỏi xác nhận" /><br /><sub><b>Hỏi lại</b> — lệnh nguy hiểm luôn xác nhận trước</sub></td>
  </tr>
  <tr>
    <td align="center" colspan="2"><img src="docs/assets/shot-light.png" width="440" alt="Chủ đề sáng" /><br /><sub><b>Chủ đề sáng</b> — thẻ theo màu hệ thống, viên thuốc giữ màu tối</sub></td>
  </tr>
</table>

### Cửa sổ cài đặt (5 trang)

<table align="center">
  <tr>
    <td align="center" width="50%"><img src="docs/assets/prefs-general.png" width="410" alt="Trang Chung" /><br /><sub><b>Chung</b> — ngôn ngữ, kiểm tra cập nhật, màu, Neko / Orb</sub></td>
    <td align="center" width="50%"><img src="docs/assets/prefs-agent.png" width="410" alt="Trang Trợ lý" /><br /><sub><b>Trợ lý</b> — agent lớp 2, chế độ YOLO, model, effort và phiên</sub></td>
  </tr>
  <tr>
    <td align="center" width="50%"><img src="docs/assets/prefs-speech.png" width="410" alt="Trang Giọng nói" /><br /><sub><b>Giọng nói</b> — ASR &amp; TTS, công tắc bật/tắt TTS sống</sub></td>
    <td align="center" width="50%"><img src="docs/assets/prefs-wake.png" width="410" alt="Trang Từ đánh thức" /><br /><sub><b>Từ đánh thức</b> — bật/tắt Hey Neko, mẫu giọng &amp; nghe thử</sub></td>
  </tr>
  <tr>
    <td align="center" colspan="2"><img src="docs/assets/prefs-about.png" width="440" alt="Trang Giới thiệu" /><br /><sub><b>Giới thiệu</b> — logo Neko, phiên bản, kiểm tra cập nhật &amp; Ko-fi</sub></td>
  </tr>
</table>

## Bắt đầu nhanh

1. **Gọi Islet:** nói **“hey neko”** (hoặc “hi neko”, “ok neko”), nhấn `Super+Alt+Space`, hoặc bấm biểu tượng trên thanh trên cùng.
2. **Ghi mẫu giọng (khuyên dùng):** mở **Cài đặt → Từ đánh thức → Ghi mẫu giọng** để Islet nhận đúng giọng bạn và tránh bật nhầm bởi tiếng video.
3. **Nói lệnh nhanh lớp 1** hoặc gõ trực tiếp bằng biểu tượng bàn phím trên viên thuốc:

| Nói | Hành động |
| --- | --- |
| “chụp màn hình” | Chụp màn hình vào `~/Pictures/Screenshots` |
| “tắt tiếng” | Tắt tiếng loa |
| “chuyển cửa sổ” | Chuyển cửa sổ như `Alt+Tab` |
| “khoá màn hình” | Khoá màn hình ngay |

4. **Điều khiển nhanh trên thẻ trả lời:** **chép** (`Ctrl+C` khi rê chuột), **ghim** giữ thẻ, **thu gọn**, **hỏi tiếp**, **tắt tiếng** (giữ nguyên thẻ), `Return` xác nhận, và `Esc` / nói “huỷ” / nói “hey neko” để cắt lời bất cứ lúc nào.

> Câu không khớp lớp 1 sẽ hiện trong **1,2 giây** (bấm vào để sửa hoặc huỷ) trước khi gửi tới agent lớp 2. Lượt gọi bằng giọng nói được đọc thành tiếng; lượt gõ chữ thì không.

## Cách hoạt động

```mermaid
flowchart TD
    call["Gọi: hey neko hoặc phím tắt"] --> listen["Nghe, cắt câu khi im lặng (VAD)"]
    listen --> asr["Nhận dạng tiếng Việt (ASR)"]
    asr --> match["Khớp câu mẫu (lớp 1)"]
    match -->|"khớp"| layer1["Chạy hành động, hiện và đọc kết quả ngắn"]
    match -->|"không khớp"| grace["Hiện câu 1,2 s cho kịp huỷ hoặc sửa"]
    grace --> layer2["Gửi agent lớp 2"]
    layer2 --> answer["Chữ trả về chảy dần vào thẻ, đọc các đoạn đầu"]
    layer1 --> hide["Thu hòn đảo"]
    answer --> hide
    cancel["Huỷ: nói huỷ, Esc, nút đóng"] -.-> listen
    cancel -.-> grace
    cancel -.-> layer2
    cancel -.-> answer
    cancel -.-> hide
```

<details>
<summary><b>Kiến trúc daemon &amp; extension GNOME Shell</b></summary>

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

</details>

## Lệnh CLI và cấu hình

<details>
<summary><b>Bảng lệnh <code>islet</code></b></summary>

Mọi lệnh đều nhận `--config <file>` để chỉ định file cấu hình riêng.

| Lệnh | Công dụng |
| --- | --- |
| `islet run` | Chạy daemon (`--no-audio`, `--wav <file>`, `--no-claude`, `--no-speech`) |
| `islet activate` | Bắt đầu nghe như vừa gọi từ đánh thức |
| `islet cancel` | Huỷ tác vụ đang chạy |
| `islet state` | In trạng thái hiện tại của daemon |
| `islet say <câu>` | Gửi một câu như vừa nói (bỏ qua micro) |
| `islet respond <request_id> <choice>` | Trả lời xác nhận đang chờ (`allow` hoặc `deny`) |
| `islet nlu <câu>` | Thử khớp câu ở lớp 1, không cần daemon |
| `islet speak [--out <file.wav>] <câu>` | Đọc thử một câu bằng giọng đã cấu hình |
| `islet session show [--agent <id>]` | Xem phiên đang ghim của agent (mặc định `claude`) |
| `islet session pin <id> [--cwd <dir>] [--agent <id>]` | Ghim phiên có sẵn cho agent |
| `islet session new [--agent <id>]` | Bỏ ghim; lượt lớp 2 tiếp theo tạo phiên mới |
| `islet log unmatched [--limit <n>]` | Xem câu rơi xuống lớp 2 để bổ sung câu mẫu |
| `islet doctor` | Kiểm cấu hình, dữ liệu, model, TTS và kết nối |

</details>

<details>
<summary><b>Đường dẫn cấu hình &amp; thêm lệnh lớp 1 riêng</b></summary>

| Đường dẫn | Vai trò |
| --- | --- |
| `~/.config/islet/config.toml` | Cấu hình người dùng (mẫu tại `data/config.example.toml`) |
| `~/.config/agent-secrets/elevenlabs.apikey` | API key ElevenLabs cho TTS và Scribe STT (`700` / `600`) |
| `~/.config/agent-secrets/groq.apikey` | API key Groq Whisper miễn phí (`700` / `600`) |
| `~/.local/share/islet/islet.db` | SQLite: phiên ghim theo agent, cài đặt giao diện & nhật ký |
| `/data/ai/islet/models` | Model KWS, VAD, ASR và Piper (hoặc `~/.local/share/islet/models`) |
| `/data/ai/islet/venv-tts` | Môi trường Python cho Edge Neural & VieNeu-TTS v3 Turbo |
| `~/.local/share/islet/pipewire/islet-echo-cancel.conf` | Cấu hình module khử vọng PipeWire, chạy trong `islet-echo-cancel.service` |
| `~/.config/islet/intents/*.yaml` | Câu mẫu lớp 1 riêng, nạp sau thư viện chính |
| `~/.config/islet/actions.yaml` | Hành động riêng (intent trùng tên sẽ thắng bản mặc định) |

Xem cú pháp chi tiết và cách thêm lệnh mới không cần sửa Rust tại [`docs/intents.md`](docs/intents.md).

</details>

## Riêng tư

- Thu âm, dò từ đánh thức, cắt câu và nhận dạng mặc định luôn chạy **cục bộ trên máy**.
- Mẫu giọng chỉ lưu trên máy tại `~/.local/share/islet/voice/`; xoá bất cứ lúc nào trong **Cài đặt → Từ đánh thức**.
- Câu rơi xuống lớp 2 được gửi tới agent bạn chọn. Khi bật **Online + Offline**, chỉ phần audio (ASR) hoặc chữ cần đọc (TTS) mới gửi tới nhà cung cấp online đã chọn; chọn **Chỉ Offline** (hoặc tắt TTS) để giữ 100% cục bộ.
- API key chỉ lưu trong `~/.config/agent-secrets/` (quyền `700`/`600`), không bao giờ lưu vào TOML hay SQLite.
- Kiểm tra cập nhật chỉ gửi một GET ẩn danh tới GitHub Releases API; có thể tắt trong **Chung → Tự động kiểm tra cập nhật**.

## Gỡ lỗi

| Việc cần làm | Lệnh |
| --- | --- |
| Kiểm toàn bộ cấu hình, model, TTS, kết nối | `islet doctor` |
| Theo dõi log daemon | `journalctl --user -u islet -f` |
| Khởi động lại daemon | `systemctl --user restart islet` |
| Xem câu rơi xuống lớp 2 | `islet log unmatched` |
| Kiểm lỗi extension GNOME Shell | `journalctl --user -b /usr/bin/gnome-shell \| grep -i islet` |
| Thử giọng đọc và loa | `islet speak "xin chào"` |

## Tài liệu

| Tài liệu | Nội dung |
| --- | --- |
| [`docs/design.md`](docs/design.md) | Thiết kế và hợp đồng trạng thái, D-Bus, YAML |
| [`docs/audio.md`](docs/audio.md) | Lớp âm thanh: KWS, mẫu giọng, VAD, ASR, earcon và TTS |
| [`docs/intents.md`](docs/intents.md) | Cú pháp câu mẫu, danh sách lệnh và cách mở rộng |
| [`docs/claude.md`](docs/claude.md) | Cầu nối tới Claude Code và phiên ghim |
| [`docs/extension.md`](docs/extension.md) | Extension GNOME Shell, mèo Neko, 5 tab cài đặt và test headless |
| [`docs/development.md`](docs/development.md) | Dựng từ mã nguồn, kiểm thử và quy trình phát hành |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`SECURITY.md`](SECURITY.md) · [`CHANGELOG.md`](CHANGELOG.md) | Đóng góp, bảo mật và lịch sử phiên bản |

## Đóng góp

Rất hoan nghênh báo lỗi, thêm câu lệnh tiếng Việt, dịch thuật hay PR tính năng! Hãy xem [`CONTRIBUTING.md`](CONTRIBUTING.md) và [`docs/development.md`](docs/development.md) trước khi bắt đầu.

## Star history

<div align="center">
  <a href="https://star-history.com/#hotamago/islet&Date">
    <img src="https://api.star-history.com/svg?repos=hotamago/islet&type=Date" width="680" alt="Star History Chart" />
  </a>
</div>

## Ủng hộ

Nếu Islet giúp bạn làm việc vui hơn và nhanh hơn, hãy [mời mình một ly cà phê trên Ko-fi](https://ko-fi.com/hotamago) hoặc tặng một ⭐ sao trên GitHub nhé!

## Giấy phép

Phát hành theo giấy phép [MIT](LICENSE). File âm thanh mẫu trong `tests/fixtures` sinh bằng giọng Piper `en_US-amy-low` (Mimic 3 của Mycroft) và `vi_VN-vais1000-medium` (VAIS-1000, CC BY 4.0). Giọng đọc dự phòng Piper cũng là `vi_VN-vais1000-medium`, được tải về lúc cài đặt và không nằm trong repo.

<div align="center">
  <sub>Làm với ❤️ cho cộng đồng GNOME &amp; Linux.</sub>
</div>
