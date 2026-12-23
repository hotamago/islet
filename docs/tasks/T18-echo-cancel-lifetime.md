# T18: gỡ Islet thì bộ khử vọng phải tắt theo

Trạng thái: mới

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn tính từ thư mục này. Bạn không chạy được lệnh: đọc lại kỹ code đã sửa thay cho chạy thử.

## Vấn đề

`packaging/pipewire/islet-echo-cancel.conf` được chép vào `~/.config/pipewire/pipewire.conf.d/`, nên module khử vọng nằm
TRONG tiến trình `pipewire` chung của user. Tắt daemon, tắt extension hay gỡ gói Islet thì module vẫn chạy và file vẫn
nạp lại ở mỗi lần đăng nhập. Một máy đã gỡ Islet vẫn mất 58 % một nhân CPU cho nó. Islet cũng chưa có đường gỡ nào.

## Thiết kế (đã chốt, không đổi)

1. Module chạy trong một tiến trình `pipewire` riêng do systemd --user quản, sống chết theo `islet.service`.
   - `packaging/pipewire/islet-echo-cancel.conf` thành file cấu hình ĐỘC LẬP cho `pipewire -c <file>`, theo mẫu
     `/usr/share/pipewire/filter-chain.conf` (đọc file này): `context.properties`, `context.spa-libs`, và `context.modules` gồm
     rt, protocol-native, client-node, adapter, rồi module echo-cancel hiện có. Giữ nguyên mọi tham số và chú thích của khối
     echo-cancel hiện có (cả `flags = [ ifexists nofail ]`). Sửa phần chú thích đầu file về cách cài và gỡ cho đúng cách mới.
   - File mới `packaging/systemd/islet-echo-cancel.service`:
     `Description`, `PartOf=islet.service pipewire.service`, `After=pipewire.service wireplumber.service`, `Before=islet.service`;
     `ExecStartPre=-/usr/bin/rm -f %E/pipewire/pipewire.conf.d/islet-echo-cancel.conf` (dọn bản cài kiểu cũ, kèm chú thích lý do);
     `ExecStart=/usr/bin/pipewire -c %h/.local/share/islet/pipewire/islet-echo-cancel.conf`; `Restart=on-failure`, `RestartSec=2`;
     `[Install] WantedBy=islet.service`. Theo văn phong của `packaging/systemd/islet.service`.
2. Ba đường cài đều bỏ việc chép vào `pipewire.conf.d`, thay bằng: chép conf vào `$DATA_DIR/pipewire/`, chép unit, và
   `systemctl --user enable islet-echo-cancel.service` khi không có `--no-aec`; có `--no-aec` thì `disable --now` (lỗi thì bỏ qua). Khởi động
   nó cùng lúc với islet.service, trước islet. Xoá file kiểu cũ trong `pipewire.conf.d` nếu có, và khi đã xoá thì in một dòng: bản cũ
   còn chạy trong pipewire tới lần đăng nhập sau, muốn tắt ngay thì `systemctl --user restart pipewire`. KHÔNG tự khởi động lại pipewire.
   - `scripts/install.sh`
   - `scripts/install-all.sh` (nhánh AppImage)
   - `islet-setup` sinh trong `scripts/package-deb.sh`. Gói .deb đặt unit ở `/usr/lib/systemd/user/` với ExecStart trỏ
     `/usr/share/islet/packaging/pipewire/islet-echo-cancel.conf` (dùng sed như đang làm với islet.service).
3. Đường gỡ, một file mới `scripts/uninstall.sh` (bash, `set -euo pipefail`, chạy lại nhiều lần vẫn an toàn):
   - `systemctl --user disable --now islet.service islet-echo-cancel.service` (lỗi thì bỏ qua), tắt extension bằng `gnome-extensions disable`;
   - xoá: `~/.local/bin/islet`, hai unit trong `$XDG_CONFIG_HOME/systemd/user`, file kiểu cũ trong `pipewire.conf.d`, extension trong
     `~/.local/share/gnome-shell/extensions/islet@hotamago.github.io`, `$DATA_DIR/data` và `$DATA_DIR/pipewire`; rồi `daemon-reload`;
   - giữ `~/.config/islet`, model, venv giọng đọc và ghim phiên; `--purge` thì xoá thêm `~/.config/islet` và cả `$DATA_DIR`. Không bao giờ xoá
     `/data/ai/islet/models`: chỉ in đường dẫn;
   - in đúng dòng nhắc về pipewire như trên khi có xoá file kiểu cũ.
   - Kèm nó trong `scripts/package-release.sh` và `scripts/package-appimage.sh` (cạnh `install.sh`), và trong gói .deb ở `/usr/share/islet/scripts/`.
     `islet-setup --uninstall [--purge]` gọi file đó để dọn phần của user; bản .deb thì `~/.local/bin/islet` có thể không có, bỏ qua.
4. Gói .deb: thêm `DEBIAN/prerm`. Khi `$1` là `remove` hoặc `deconfigure`: dừng `islet.service` và `islet-echo-cancel.service` của mọi user
   đang đăng nhập bằng `deb-systemd-invoke --user stop …` nếu có lệnh đó, mọi lỗi đều bỏ qua (`|| true`). Khi `upgrade` thì không dừng. Và
   `DEBIAN/postrm`: khi `remove`/`purge` in một dòng nhắc phần còn lại trong home và cách xoá.
5. `crates/islet/src/doctor.rs`: sửa câu nhắc quanh dòng 196 cho đúng cách mới (bật `islet-echo-cancel.service`), và thêm một
   cảnh báo khi còn file kiểu cũ trong `pipewire.conf.d`: nói nó làm module chạy hai lần và cách xoá. Theo cách viết của các mục khác.
6. Tài liệu: `docs/audio.md` (quanh dòng 265), `docs/design.md` (dòng 107 và 432), `README.md` (dòng 116–155, 325) và bản tiếng Anh nếu có
   đoạn tương ứng, mục Gỡ cài đặt dùng `scripts/uninstall.sh` và `islet-setup --uninstall`, `CHANGELOG.md` mục chưa phát hành.
7. Test: thêm `tests/uninstall.sh` chạy với HOME giả, `systemctl` và `gnome-extensions` giả trong PATH (ghi lại tham số ra file):
   dựng cây cài kiểu cũ và kiểu mới, chạy `scripts/uninstall.sh`, kiểm mọi file đã nêu đều mất, cấu hình còn, và lệnh dừng cả hai unit đã được gọi;
   chạy lần hai vẫn mã 0; `--purge` thì cấu hình mất. Gọi nó từ `scripts/check.sh` cạnh các bước test không cần cargo.

## Được sửa

Đúng các file nêu trên. Không sửa file khác. Không commit.

## Xong khi

- [ ] `grep -rn pipewire.conf.d` chỉ còn ở chỗ dọn bản cũ, doctor, tài liệu và test.
- [ ] Script qua được shellcheck (tự soát: trích dẫn biến, không `cd` không kiểm).
- [ ] Đã ghi mục Report bên dưới: sửa gì, chỗ nào không chắc.

## Report

Làm đủ các mục. Khác đề ở gói .deb: `islet-setup` chỉ bật unit có sẵn trong `/usr/lib/systemd/user`, không chép thêm bản
thứ hai vào home.

Đã kiểm: `scripts/check.sh`, `tests/uninstall.sh`, và cấu hình chạy với một PipeWire riêng không có WirePlumber (ba node
khử vọng xuất hiện khi tiến trình chạy, mất hết khi nó tắt). Chưa kiểm: chạy cùng WirePlumber và loa thật, cài và gỡ gói
.deb thật.
