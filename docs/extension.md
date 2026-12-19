# Extension GNOME Shell

`extension/` là extension `islet@hotamago.github.io` cho GNOME Shell 50 (Wayland). Nó chỉ vẽ trạng thái daemon gửi
sang, nhận phím và bấm, và làm các việc mà chỉ shell làm được. Mọi quyết định nằm ở daemon. Hợp đồng D-Bus:
`docs/design.md`.

![Thẻ trả lời của Claude](images/extension-answer.png)

## Bố cục mã

| File | Việc |
|---|---|
| `extension.js` | Nối các phần: phím tắt, Esc, chủ đề sáng/tối, chặn thông báo khi hòn đảo hiện |
| `lib/overlay.js` | Viên thuốc và thẻ trả lời: dựng widget, hiện theo trạng thái, hiệu ứng, tự thu |
| `lib/effects.js` | Quả cầu kiểu Siri và dải cực quang, vẽ bằng Cairo theo mức âm |
| `lib/markdown.js` | Đổi Markdown của Claude (đậm, nghiêng, mã, gạch đầu dòng) sang Pango markup |
| `lib/daemon.js` | Theo dõi daemon trên bus, proxy tới `io.github.hotamago.Islet1` |
| `lib/shellService.js` | Dịch vụ `io.github.hotamago.Islet.Shell1`, chặn mọi người gọi trừ daemon |
| `lib/actions.js` | Các hành động: chụp màn hình, chuyển cửa sổ, thao tác cửa sổ, workspace, Overview, mở app |
| `lib/dbus.js` | Tên và XML interface |
| `stylesheet.css` | Mọi màu, cỡ, khoảng cách |
| `schemas/` | Cài đặt: phím tắt, chủ đề, vị trí, thời gian hiện kết quả |

## Giao diện

- **Viên thuốc** ở giữa, ngay dưới thanh trên cùng (khi thanh ẩn vì cửa sổ toàn màn hình thì tính từ mép màn hình).
  Bên trái là quả cầu, giữa là chữ trạng thái hoặc câu đang nghe, phải là icon kết quả và nút đóng. Dải cực quang dọc
  mép dưới sáng và rộng ra theo mức âm khi đang nghe.
- **Thẻ trả lời** nằm riêng bên dưới, hiện khi có chữ của Claude, khi chờ Claude (câu hỏi kèm ba chấm), khi hỏi xác nhận
  (tiêu đề, chi tiết, lời nhắc, nút Huỷ/Đồng ý) và khi lỗi có chi tiết. Cao quá giới hạn thì cuộn, tự bám đáy khi chữ
  đang chảy trừ lúc người dùng đã cuộn lên.
- **Hiệu ứng:** hiện lên là một chấm tròn rơi xuống có nảy nhẹ rồi nở thành viên thuốc; thu lại thì co về chấm và bay lên.
  Chiều cao thẻ đổi mượt khi chữ chảy thêm.
- **Lớp 1** chỉ dùng viên thuốc: icon và câu kết quả, tự thu sau `result-timeout-ms`.
- **Lớp 2** hiện thẻ. Xong thì giữ để đọc: khoảng 55 ms mỗi ký tự, trong khoảng `reply-min-timeout-ms` đến
  `reply-max-timeout-ms`. Rê chuột lên viên thuốc hoặc thẻ thì chưa thu.
- **Cập nhật cùng trạng thái** (ví dụ `message` khi Claude đang chạy tool, lời nhắc trong `confirm`) chỉ đổi nội dung,
  không xoá chữ trả lời, không chạy lại hiệu ứng.
- Viên thuốc luôn tối như một "hòn đảo". Thẻ theo chủ đề: `theme` = `auto` (theo `color-scheme` của hệ thống),
  `dark` hoặc `light`.

Màu, cỡ chữ, kích thước, khoảng cách chỉnh trong `stylesheet.css`. Các thuộc tính `-islet-*` do JS đọc:

| Thuộc tính | Mặc định | Ý nghĩa |
|---|---|---|
| `-islet-pill-width`, `-islet-pill-height` | 510px, 70px | Cỡ viên thuốc khi nở hết |
| `-islet-pill-max-fraction` | 0.6 | Không rộng quá phần này của màn hình |
| `-islet-card-width`, `-islet-card-max-fraction` | 1080px, 0.9 | Rộng thẻ, co theo màn hình |
| `-islet-card-gap` | 115px | Khoảng cách từ đáy viên thuốc tới thẻ |
| `-islet-card-max-height`, `-islet-card-max-fraction-height` | 640px, 0.8 | Giới hạn cao của thẻ |
| `-islet-orb-color-1..6` | | Màu quả cầu |
| `-islet-aurora-color-1..4` | | Màu dải cực quang |

## Hành vi với phần còn lại của shell

- **Không cướp focus.** Hòn đảo nằm trên mọi cửa sổ nhưng không nhận bàn phím; bấm nút không đổi cửa sổ đang chọn.
- **Esc** chỉ bị giữ khi hòn đảo đang hiện (`grab_accelerator`), ẩn đi thì trả lại cho ứng dụng.
- **Phím tắt** mặc định Super+Alt+Space: đang ẩn hoặc chỉ đang hiện kết quả thì bắt đầu nghe (`Activate`), đang
  nghe hay đang làm thì huỷ. Daemon chưa chạy thì báo lỗi ngay trên viên thuốc.
- **Thông báo GNOME** (banner ở giữa mép trên) chờ tới khi hòn đảo thu lại rồi mới hiện.
- **Cửa sổ toàn màn hình:** khi hòn đảo hiện, tắt unredirect để nó hiện được trên game và video.
- **Chụp màn hình** giấu hòn đảo trong khung hình được chụp. Ảnh lưu như phím Print của GNOME: thư mục ảnh chụp màn
  hình, clipboard, kèm thông báo.
- **Daemon biến mất** thì hòn đảo thu lại ngay. Daemon lên lại giữa chừng thì đọc thuộc tính `State` để hiện đúng.

## Cài đặt

```sh
scripts/install-extension.sh             # chép vào ~/.local/share/gnome-shell/extensions, biên dịch schema
# lần đầu: đăng xuất, đăng nhập lại, rồi
gnome-extensions enable islet@hotamago.github.io
scripts/install-extension.sh --uninstall # gỡ
scripts/install-extension.sh --pack-only # chỉ đóng gói zip vào target/extension
```

Đổi cài đặt (đường dẫn schema vì extension cài cho user):

```sh
S=~/.local/share/gnome-shell/extensions/islet@hotamago.github.io/schemas
gsettings --schemadir $S set org.gnome.shell.extensions.islet activate-shortcut "['<Super><Alt>space']"
gsettings --schemadir $S set org.gnome.shell.extensions.islet theme dark      # auto | dark | light
gsettings --schemadir $S set org.gnome.shell.extensions.islet top-offset 12
```

## Kiểm thử

```sh
tests/extension/run-headless.sh                               # shell ẩn, chỉ Islet
ISLET_TEST_WITH_USER_EXTS=1 tests/extension/run-headless.sh   # kèm các extension đang bật ở phiên thật
```

Script cài extension bằng chính `install-extension.sh` vào thư mục tạm, chạy GNOME Shell ẩn qua
`~/work/personal/tools/gnome-headless-test`, không đụng phiên đang dùng. Extension thăm dò `tests/extension/probe`
nạp Islet và chạy daemon giả `tests/extension/fake_daemon.py`. Daemon giả đi qua mọi trạng thái, gọi mọi hành động
trên hai cửa sổ GTK thật, bấm phím và chuột ảo, tắt/bật lại extension, rồi biến mất khỏi bus. Kết quả ở
`target/extension-test/`: `checks.txt` (PASS/FAIL từng mục), ảnh chụp từng trạng thái, `shell.log`.

Mẹo khi viết thêm ca kiểm: sự kiện đầu tiên của thiết bị ảo có thể bị bỏ qua, và chuột ảo đặt ở góc dưới trái
sẽ vướng rào của shell. Extension thăm dò đã gửi trước một sự kiện ở giữa màn hình.

## Còn mở

- Chưa thử trên phiên thật với micro và daemon thật.
- Nhiều màn hình: hòn đảo luôn ở màn hình chính, chưa theo màn hình đang có con trỏ.
- `launch-app`/`focus-app` với app có thật chưa có ca kiểm tự động (chỉ kiểm ca không tìm thấy), để tránh mở app thật
  trong shell ẩn.
- Lịch (date menu) cũng chặn thông báo. Mở lịch trong lúc hòn đảo hiện rồi đóng lịch trước khi hòn đảo thu thì thông
  báo được hiện lại sớm hơn một chút. Không ảnh hưởng gì khác.
