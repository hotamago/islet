# Islet

Trợ lý giọng nói kiểu "dynamic island" cho GNOME 50 Wayland. Gọi bằng "hey xbot" hoặc phím tắt, một hòn đảo nhỏ thả
xuống từ mép trên màn hình. Lớp 1 làm lệnh nhanh ngay trên máy. Lớp 2 chuyển câu không khớp cho một phiên Claude Code
cố định.

## Cách hoạt động

Một lần gọi đi qua các bước sau.

```
gọi: "hey xbot" hoặc phím tắt
  -> nghe, cắt câu khi im lặng (VAD)
  -> nhận dạng tiếng Việt, chạy cục bộ (ASR)
  -> khớp câu mẫu (lớp 1)
       khớp      -> chạy hành động, hiện kết quả ngắn
       không khớp -> hiện câu 1,2 s cho kịp huỷ, rồi gửi phiên Claude (lớp 2)
                     chữ trả về chảy dần vào hòn đảo
  -> huỷ được ở mọi bước: nói "huỷ", Esc, bấm nút đóng
```

Daemon Rust chạy dưới systemd --user, giữ micro và các model. Extension GNOME Shell vẽ hòn đảo và làm các việc chỉ
shell làm được. Hai bên nói chuyện qua D-Bus.

## Cần gì

- GNOME Shell 50 trên Wayland. Chỉ hỗ trợ cấu hình này.
- Micro.
- Rust để build.
- Claude Code CLI cho lớp 2. Không có thì lớp 1 vẫn chạy.

## Cài đặt

1. Tải model. Script tải KWS, VAD, ASR tiếng Việt về `/data/ai/islet/models`.

   ```sh
   scripts/fetch-models.sh
   ```

2. Cài. Script build bản release, cài binary vào `~/.local/bin`, dữ liệu vào `~/.local/share/islet`, cấu hình mẫu vào
   `~/.config/islet/config.toml`, unit systemd --user, rồi bật daemon.

   ```sh
   scripts/install.sh
   ```

   Thêm `--no-start` nếu chưa muốn bật daemon.

3. Bật extension.

   ```sh
   gnome-extensions enable islet@hotamago.github.io
   ```

   Có thể phải đăng xuất rồi đăng nhập lại thì extension mới hiện.

<!-- CHỜ: scripts/install-extension.sh chưa có trong repo; install.sh chỉ chép extension khi file đó tồn tại. Cần xác nhận cách cài extension. -->
<!-- CHỜ: data/config.example.toml chưa có trong repo; install.sh cần file này để tạo cấu hình. -->

## Dùng

Gọi bằng "hey xbot" hoặc phím tắt. Phím tắt mặc định là Super+Alt+Space, đổi trong cài đặt extension.

Nói câu lệnh. Vài ví dụ lớp 1:

| Nói | Làm |
|---|---|
| "chụp màn hình" | chụp màn hình vào `~/Pictures/Screenshots` |
| "tắt tiếng" | tắt tiếng loa |
| "chuyển cửa sổ" | chuyển cửa sổ như Alt+Tab |
| "khoá màn hình" | khoá màn hình |

Lệnh nguy hiểm như tắt máy, khởi động lại, đăng xuất thì hòn đảo hỏi lại trước. Trả lời bằng giọng hoặc bấm.

Huỷ ở mọi lúc: nói "huỷ", bấm Esc, hoặc bấm nút đóng.

Câu không khớp lớp 1 thì sang lớp 2. Hòn đảo hiện câu sẽ gửi trong 1,2 s. Huỷ trong lúc đó thì câu không được gửi.

## Lệnh CLI

Binary `islet` có các lệnh sau. Mọi lệnh nhận `--config <file>` để dùng file cấu hình khác.

| Lệnh | Việc |
|---|---|
| `islet run` | Chạy daemon (systemd --user gọi lệnh này). Có `--no-audio`, `--wav <file>`, `--no-claude` |
| `islet activate` | Bắt đầu nghe như vừa gọi từ đánh thức |
| `islet cancel` | Huỷ việc đang làm |
| `islet state` | In trạng thái hiện tại của daemon |
| `islet say <câu>` | Gửi một câu như vừa nói (bỏ qua micro) |
| `islet respond <request_id> <choice>` | Trả lời câu hỏi xác nhận đang chờ; `choice` là `allow` hoặc `deny` |
| `islet nlu <câu>` | Thử khớp câu ở lớp 1, không cần daemon |
| `islet session show` | In phiên đang ghim |
| `islet session pin <id> [--cwd <dir>]` | Ghim một phiên Claude Code có sẵn |
| `islet session new` | Bỏ ghim; lần gọi lớp 2 tiếp theo tạo phiên mới |
| `islet log unmatched [--limit <n>]` | Các câu rơi xuống lớp 2, nhiều nhất trước: ứng viên để thêm câu mẫu |
| `islet doctor` | Kiểm cấu hình, dữ liệu, model và kết nối |

## Cấu hình

| Đường dẫn | Là gì |
|---|---|
| `~/.config/islet/config.toml` | Cấu hình người dùng. Mẫu ở `data/config.example.toml` |
| `~/.local/share/islet/islet.db` | SQLite: phiên ghim, nhật ký các lần gọi |
| `/data/ai/islet/models` | Model KWS, VAD, ASR |
| `data/` trong repo | Thư viện câu, hành động, cấu hình mẫu. Ghi đè câu bằng `~/.config/islet/intents/*.yaml` |

## Thêm lệnh mới

Thêm câu mẫu vào `data/intents/vi/*.yaml` và hành động vào `data/actions.yaml`. Không cần sửa Rust, trừ khi cần một
loại hành động mới. Chi tiết ở `docs/intents.md`.

<!-- CHỜ: docs/intents.md chưa có trong repo; cần xác nhận tài liệu này sẽ được thêm. -->

## Phiên Claude (lớp 2)

Islet giữ một phiên Claude Code cố định, chạy trong một thư mục làm việc. Câu lớp 2 gửi vào phiên đó.

- `islet session show`: xem phiên đang ghim.
- `islet session pin <id> [--cwd <dir>]`: ghim một phiên có sẵn.
- `islet session new`: bỏ ghim, lần sau tạo phiên mới.

Đừng dùng cùng phiên trong terminal lúc Islet đang trả lời. Hai tiến trình cùng ghi một phiên thì lịch sử rẽ nhánh.
Islet cảnh báo khi thấy tiến trình khác đang giữ phiên.

## Riêng tư

Âm thanh xử lý cục bộ: dò từ đánh thức, cắt câu, nhận dạng đều chạy trên máy. Chỉ câu rơi xuống lớp 2 mới được gửi
lên Claude.

## Gỡ lỗi

| Việc | Lệnh |
|---|---|
| Kiểm cấu hình, dữ liệu, model, kết nối | `islet doctor` |
| Xem log daemon | `journalctl --user -u islet -f` |
| Xem câu rơi xuống lớp 2 | `islet log unmatched` |
| Extension không hiện | `journalctl --user -b /usr/bin/gnome-shell \| grep -i islet` |

Daemon chạy dưới systemd --user. Khởi động lại bằng `systemctl --user restart islet`.

## Bố cục repo

Mỗi thư mục một phần, mô tả ở `AGENTS.md`.
