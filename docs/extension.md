# Extension GNOME Shell

`extension/` là extension `islet@hotamago.github.io` cho GNOME Shell 50 (Wayland). Nó chỉ vẽ trạng thái daemon gửi
sang, nhận phím và bấm, và làm các việc mà chỉ shell làm được. Mọi quyết định nằm ở daemon. Hợp đồng D-Bus:
`docs/design.md`.

![Thẻ trả lời của agent lớp 2](images/extension-answer.png)

## Bố cục mã

| File | Việc |
|---|---|
| `extension.js` | Nối các phần: phím tắt, Esc, chủ đề sáng/tối, chặn thông báo khi hòn đảo hiện |
| `prefs.js` | Cửa sổ cài đặt: lớp `ExtensionPreferences` mỏng, dựng ba trang trong `prefs/` |
| `prefs/` | Các trang của cửa sổ cài đặt: `client.js` (D-Bus Settings), `agentPage.js`, `wakePage.js`, `appearancePage.js` |
| `lib/overlay.js` | Viên thuốc và thẻ trả lời: dựng widget, hiện theo trạng thái, hiệu ứng, tự thu |
| `lib/effects.js` | Quả cầu kiểu Siri và viền sáng chạy quanh viên thuốc, vẽ bằng Cairo theo mức âm |
| `lib/markdown.js` | Đổi Markdown của agent lớp 2 (đậm, nghiêng, mã, gạch đầu dòng) sang Pango markup |
| `lib/daemon.js` | Theo dõi daemon trên bus, proxy tới `io.github.hotamago.Islet1` |
| `lib/shellService.js` | Dịch vụ `io.github.hotamago.Islet.Shell1`, chặn mọi người gọi trừ daemon |
| `lib/actions.js` | Các hành động: chụp màn hình, chuyển cửa sổ, thao tác cửa sổ, workspace, Overview, mở app |
| `lib/dbus.js` | Tên và XML interface |
| `stylesheet.css` | Mọi màu, cỡ, khoảng cách |
| `schemas/` | Cài đặt: phím tắt, chủ đề, vị trí |

## Giao diện

- **Viên thuốc** ở giữa, ngay dưới thanh trên cùng (khi thanh ẩn vì cửa sổ toàn màn hình thì tính từ mép màn hình).
  Bên trái là quả cầu, giữa là chữ trạng thái hoặc câu đang nghe, phải là icon kết quả và nút đóng.
- **Viền sáng** chạy theo đúng đường viền bo tròn của viên thuốc: màu trôi vòng quanh viền, dày và sáng lên theo mức
  âm khi đang nghe. Lúc chờ (nhận dạng, chạy lệnh, chờ agent) một vệt sáng chạy vòng; lúc xác nhận, xong hay lỗi thì
  mỏng, mờ, trôi chậm, và lỗi chuyển sang tông đỏ. Vẽ 30 khung mỗi giây.
- **Thẻ trả lời** nằm riêng bên dưới, hiện khi có chữ của agent lớp 2, khi chờ agent (câu hỏi kèm ba chấm), khi hỏi
  xác nhận (tiêu đề, chi tiết, lời nhắc, nút Huỷ/Đồng ý) và khi lỗi có chi tiết. Cao quá giới hạn thì cuộn, tự bám
  đáy khi chữ đang chảy trừ lúc người dùng đã cuộn lên.
- **Hiệu ứng:** hiện lên là một chấm tròn rơi xuống có nảy nhẹ rồi nở thành viên thuốc; thu lại thì co về chấm và bay lên.
  Chiều cao thẻ đổi mượt khi chữ chảy thêm.
- **Lớp 1** chỉ dùng viên thuốc: icon và câu kết quả. Lệnh cần hỏi lại (tắt máy…) mở thẻ với câu đã nói, câu hỏi và
  nút Huỷ/Đồng ý.
- **Lớp 2** hiện thẻ.
- **Lúc thu do daemon quyết định:** hòn đảo thu khi daemon phát `idle` (cấu hình `[ui]` của daemon). Rê chuột lên
  viên thuốc hoặc thẻ thì giữ tới khi rời chuột. Daemon kẹt không gửi `idle` thì 2 phút sau tự thu.
- **Lượt mới** (bắt đầu nghe, hoặc đang hiện kết quả mà daemon chuyển sang việc khác) xoá chữ của lượt trước. `done`
  không kèm `icon` thì dùng icon daemon gửi lúc `executing`.
- **Cập nhật cùng trạng thái** (ví dụ `message` khi agent đang chạy tool, lời nhắc trong `confirm`) chỉ đổi nội dung,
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
| `-islet-glow-color-1..5` | | Màu viền sáng; `.islet-glow.islet-error` đổi sang tông đỏ |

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

## Cửa sổ cài đặt

`prefs.js` là lớp `ExtensionPreferences` mỏng; ba trang nằm trong `prefs/`:

| File | Trang |
|---|---|
| `prefs/client.js` | `SettingsClient`: bọc interface `io.github.hotamago.Islet1.Settings` bằng `Gio.DBusProxy`, chỉ gọi async, theo dõi daemon có chạy không |
| `prefs/agentPage.js` | Trợ lý: agent lớp 2, model, effort, phiên |
| `prefs/wakePage.js` | Từ đánh thức: cách viết, ngưỡng, nghe thử |
| `prefs/appearancePage.js` | Giao diện: màu, vị trí, phím tắt (GSettings) |

Cửa sổ chỉ đọc và ghi cài đặt qua daemon (interface Settings); daemon là nơi duy nhất giữ cài đặt và áp ngay, không
phải khởi động lại. Riêng trang Giao diện ghi thẳng GSettings của extension. Cửa sổ chạy trong tiến trình riêng của
`gnome-extensions prefs`, nên không dùng `St`, `Clutter`, `Shell` hay file trong `lib/` có dùng chúng.

Mở bằng `gnome-extensions prefs islet@hotamago.github.io` hoặc từ app Extensions. Daemon không chạy thì banner báo và
các nhóm bị khoá; daemon lên lại thì tự tải.

Trang Từ đánh thức có nhóm Giọng của bạn. Bấm Ghi mẫu giọng rồi nói từ đánh thức 4 lần, mỗi lần một câu, ngắt hơi giữa
các lần. Từng lần hiện ngay: nhận được thì đếm thêm, không nhận thì kèm lý do (nhỏ quá, ngắn quá, dài quá, khác các
lần trước, một lần khác hẳn các lần còn lại đã bị bỏ). Đủ mẫu thì daemon lưu, bật mẫu giọng và áp ngay; độ đều thấp
hơn ngưỡng mẫu giọng thì cửa sổ cảnh báo nên ghi lại. Công tắc Dùng mẫu giọng bật tắt việc dò bằng mẫu; có mẫu thì nó
thay KWS. Ngưỡng mẫu giọng chỉnh 0,60–0,95, áp ngay không cần khởi động lại. Xoá mẫu hỏi lại trước khi xoá, xoá xong
thì về KWS. Nghe thử trong lúc dùng mẫu giọng hiện điểm khớp của từng câu thay cho chữ model nghe được.

## Kiểm thử

```sh
tests/extension/run-headless.sh                               # daemon giả, shell ẩn, chỉ Islet
tests/extension/run-headless.sh --real                        # daemon thật (tự build), không daemon giả
tests/extension/run-headless.sh --prefs                       # cửa sổ cài đặt, daemon giả Settings
ISLET_TEST_WITH_USER_EXTS=1 tests/extension/run-headless.sh   # kèm các extension đang bật ở phiên thật
```

Script cài extension bằng chính `install-extension.sh` vào thư mục tạm, chạy GNOME Shell ẩn qua
`~/work/personal/tools/gnome-headless-test`, không đụng phiên đang dùng. Extension thăm dò `tests/extension/probe`
nạp Islet và chạy daemon giả `tests/extension/fake_daemon.py`. Daemon giả đi qua mọi trạng thái, gọi mọi hành động
trên hai cửa sổ GTK thật, bấm phím và chuột ảo, tắt/bật lại extension, rồi biến mất khỏi bus. Kết quả ở
`target/extension-test/`: `checks.txt` (PASS/FAIL từng mục), ảnh chụp từng trạng thái, `shell.log`.

`--real` chạy `tests/extension/real_daemon.py`: tạo một app thử mà thư viện câu chưa biết, chạy `islet run --no-audio
--no-claude` trên bus của shell ẩn, rồi mới nạp extension (đường "extension xuất hiện sau daemon"). Câu gửi bằng
`islet say`, câu hỏi lại chỉ được từ chối (`islet respond … deny`, `islet cancel`, Esc, nút Huỷ, nói "huỷ", hết giờ).
Daemon chạy với `PATH` chỉ gồm lệnh giả, nên mọi `exec` (tắt máy, âm lượng, mạng…) chỉ ghi vào `exec-shim.log` rồi
báo lỗi, không đụng máy; mỗi câu còn được thử bằng `islet nlu` trước, câu ra `exec` không hỏi lại thì không gửi. Bằng
chứng ở `target/extension-test-real/`: `states.log` (mọi `StateChanged` daemon phát), `daemon.log`, `exec-shim.log`
(phải rỗng), `checks.txt`. Ảnh chụp thử của shell ẩn rơi vào `~/Screenshots` và được xoá sau khi chạy.

Ghi mẫu giọng qua daemon thật, từ D-Bus tới file trên đĩa, không cần shell hay micro:

```sh
cargo build --release -p islet
dbus-run-session -- python3 tests/daemon/voice_enroll.py
```

Daemon chạy `--wav` với bốn lần "hey neko" tổng hợp rồi một lần gọi kèm câu lệnh; script gọi `StartVoiceEnroll`,
chờ `VoiceEnrollDone`, kiểm `GetWake`, quyền file mẫu (0700, 0600), kiểm lần gọi sau đó đánh thức bằng mẫu vừa ghi,
rồi xoá mẫu. Thư mục cấu hình và dữ liệu là thư mục tạm, `PATH` của daemon trống.

Mẹo khi viết thêm ca kiểm: sự kiện đầu tiên của thiết bị ảo có thể bị bỏ qua, và chuột ảo đặt ở góc dưới trái
sẽ vướng rào của shell. Extension thăm dò đã gửi trước một sự kiện ở giữa màn hình.

## Còn mở

- Chưa thử trên phiên thật với micro.
- Nhiều màn hình: hòn đảo luôn ở màn hình chính, chưa theo màn hình đang có con trỏ.
- `focus-app` với app có thật chưa có ca kiểm tự động (`launch-app` đã kiểm bằng app thử trong `--real`).
- Lịch (date menu) cũng chặn thông báo. Mở lịch trong lúc hòn đảo hiện rồi đóng lịch trước khi hòn đảo thu thì thông
  báo được hiện lại sớm hơn một chút. Không ảnh hưởng gì khác.
