# T01: README cho người dùng Islet

Trạng thái: mới

## Mục tiêu

Viết `README.md` cho repo Islet ở `/home/hotamago/work/personal/project/islet`. Người đọc là chủ máy: biết Linux, chưa
đọc code. Đọc xong phải biết Islet là gì, cài thế nào, dùng thế nào, sửa lỗi thường gặp ra sao.

## Đọc trước

- `/home/hotamago/work/personal/project/islet/AGENTS.md`
- `/home/hotamago/work/personal/project/islet/docs/design.md` (nguồn sự thật về cách hoạt động)
- `/home/hotamago/work/personal/project/islet/crates/islet/src/main.rs` (danh sách lệnh CLI: enum `Cmd`, `SessionCmd`, `LogCmd`)
- `/home/hotamago/work/personal/project/islet/scripts/install.sh`
- `/home/hotamago/work/personal/project/islet/packaging/systemd/islet.service`
- Mẫu văn phong: `/home/hotamago/work/personal/docs/storage.md`

## Được sửa

- `/home/hotamago/work/personal/project/islet/README.md` (tạo mới)
- Mục "Báo cáo" ở cuối file này

## Không được sửa

- Mọi file khác trong repo, kể cả `docs/design.md`, `AGENTS.md`, code Rust, extension.
- Không chạy `scripts/install.sh`, không cài gì, không bật dịch vụ, không commit, không push.

## Việc cần làm

1. Viết `README.md` bằng tiếng Việt có dấu đầy đủ, theo các mục:
   - Islet là gì: hai, ba câu. Gọi bằng "hey xbot" hoặc phím tắt, hòn đảo thả xuống từ mép trên. Lớp 1 làm lệnh nhanh
     cục bộ, lớp 2 hỏi phiên Claude Code cố định.
   - Cách hoạt động: luồng một lần gọi, tóm từ design.md. Có một sơ đồ chữ ngắn.
   - Cần gì: GNOME Shell 50 Wayland, micro, Rust để build, Claude Code CLI cho lớp 2.
   - Cài đặt: `scripts/fetch-models.sh` (tải model về `/data/ai/islet/models`), rồi `scripts/install.sh`. Bật extension
     bằng `gnome-extensions enable islet@hotamago.github.io`; có thể phải đăng xuất và đăng nhập lại.
   - Dùng: gọi, nói lệnh, huỷ (nói "huỷ", Esc, bấm nút đóng), xác nhận lệnh nguy hiểm. Vài ví dụ câu lệnh lớp 1: chụp
     màn hình, tắt tiếng, chuyển cửa sổ, khoá màn hình. Câu không khớp thì sang Claude, có 1,2 s để huỷ trước khi gửi.
   - Lệnh CLI: bảng mọi lệnh con trong `main.rs`, mỗi lệnh một dòng mô tả lấy từ doc comment của nó.
   - Cấu hình: các đường dẫn trong design.md mục "Lưu trữ và cấu hình". Không liệt kê khoá cấu hình chi tiết, chỉ trỏ
     tới `data/config.example.toml`.
   - Thêm lệnh mới: trỏ tới `docs/intents.md`.
   - Phiên Claude: ghim phiên, `islet session show|pin|new`. Cảnh báo không dùng cùng phiên trong terminal lúc Islet đang
     trả lời.
   - Riêng tư: âm thanh xử lý cục bộ; chỉ câu rơi xuống lớp 2 được gửi lên Claude.
   - Gỡ lỗi: `islet doctor`, `journalctl --user -u islet -f`, `islet log unmatched`, extension không hiện thì xem
     `journalctl --user -b /usr/bin/gnome-shell | grep -i islet`.
   - Bố cục repo: một câu, trỏ tới `AGENTS.md`.
2. Không bịa tính năng. Điều gì design.md và code chưa nói rõ thì ghi `<!-- CHỜ: <điều cần xác nhận> -->` tại chỗ đó.
3. Văn phong: câu ngắn, mỗi câu một ý. Không dùng gạch ngang dài (—). Bảng cho danh sách lệnh. Không emoji.

## Kiểm

```sh
cd /home/hotamago/work/personal/project/islet
test -s README.md && echo có-file
for c in run activate cancel state say respond nlu session log doctor; do grep -q "islet $c" README.md || echo "THIẾU lệnh: $c"; done
grep -n '—' README.md || echo không-có-gạch-dài
```

## Xong khi

- [ ] README.md có đủ các mục ở bước 1
- [ ] Vòng kiểm không in dòng "THIẾU"
- [ ] Không có ký tự "—"
- [ ] Đã ghi mục Báo cáo bên dưới

## Báo cáo

Đã tạo `README.md` với đủ các mục: Islet là gì, Cách hoạt động (sơ đồ chữ), Cần gì, Cài đặt, Dùng, Lệnh CLI (bảng 12
lệnh con lấy doc comment từ `main.rs`), Cấu hình, Thêm lệnh mới, Phiên Claude, Riêng tư, Gỡ lỗi, Bố cục repo.

Lệnh kiểm: `test -s README.md` in `có-file`; vòng `grep` cho 10 lệnh không in dòng `THIẾU`; `grep '—'` in
`không-có-gạch-dài`.

Chỗ còn nghi ngờ, đã ghi `<!-- CHỜ: ... -->` trong README:

- `data/config.example.toml` chưa có trong repo, nhưng `install.sh` cần file này để tạo `~/.config/islet/config.toml`.
- `docs/intents.md` chưa có trong repo, dù `data/actions.yaml` và đề bài đều trỏ tới.
- `scripts/install-extension.sh` chưa có trong repo; `install.sh` chỉ chép extension khi file đó tồn tại, nên bước
  `gnome-extensions enable islet@hotamago.github.io` có thể chưa chạy được ngay.

Phím tắt mặc định Super+Alt+Space lấy từ `extension/schemas/org.gnome.shell.extensions.islet.gschema.xml`. Không chạy
`scripts/install.sh`, không cài gì, không commit.

