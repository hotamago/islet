# T08: README trực quan: đầu trang có logo, demo, sơ đồ

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Viết lại phần trình bày của `README.md` cho đẹp, trực quan trên GitHub, giữ nguyên nội dung kỹ thuật hiện có (cài đặt,
lệnh, cấu hình, giấy phép…). Ảnh do người khác làm song song, dùng đúng tên file dưới đây dù lúc làm chưa có.

## Đọc trước

- `AGENTS.md`, `README.md` hiện tại, `docs/design.md` (Kiến trúc, Luồng một lần gọi, Đọc thành tiếng)

## Được sửa

- `README.md`
- File đề này (mục Báo cáo)

## Không được sửa

- Mọi file khác. Không commit, không push.

## Việc cần làm

1. Đầu trang căn giữa bằng HTML GitHub cho phép: `<p align="center">` logo `docs/assets/logo.svg` (rộng 128), tên
   **Islet**, một câu giới thiệu ngắn, hàng badge (CI hiện có, giấy phép MIT, GNOME 50, Rust), rồi GIF
   `docs/assets/demo.gif` (rộng 720).
2. Mục "Tính năng" ngắn dạng gạch đầu dòng có emoji vừa phải: lệnh nhanh cục bộ, Claude Code lớp 2, đọc thành tiếng,
   huỷ mọi lúc, riêng tư.
3. Bảng ảnh 2 cột (`<table>` hoặc markdown) dùng `docs/assets/shot-listening.png`, `shot-done.png`, `shot-answer.png`,
   `shot-confirm.png`, `shot-light.png`, mỗi ảnh có chú thích ngắn.
4. Thay sơ đồ chữ ở "Cách hoạt động" bằng sơ đồ Mermaid (`flowchart`) GitHub tự vẽ: gọi → nghe (VAD) → ASR → khớp câu
   mẫu → lớp 1 hay lớp 2 (Claude) → hiện và đọc → thu; nhánh huỷ. Thêm một sơ đồ Mermaid kiến trúc nhỏ: daemon Rust
   (islet-audio, islet-nlu, islet-claude) ↔ D-Bus ↔ extension GNOME Shell; daemon → `claude` CLI; daemon → loa/micro.
   Nhãn tiếng Việt, đặt trong ngoặc kép để Mermaid không lỗi dấu.
5. Giữ mọi mục kỹ thuật hiện có, đúng nội dung; được sắp lại cho dễ đọc. Văn phong: tiếng Việt đủ dấu, câu ngắn, không
   gạch ngang dài, không quảng cáo quá đà, không AI attribution.

## Kiểm

```sh
python3 -I -c "import re,sys; t=open('README.md').read(); assert t.count('\`\`\`mermaid')>=2; [print(m) for m in re.findall(r'docs/assets/[\w.-]+', t)]"
scripts/check.sh --quick
```

Kiểm cú pháp Mermaid nếu có cách không cần cài gì (ví dụ đọc kỹ), ghi cách đã kiểm vào Báo cáo.

## Xong khi

- [ ] Đầu trang có logo, badge, GIF; có mục Tính năng, bảng ảnh, hai sơ đồ Mermaid
- [ ] Mọi nội dung kỹ thuật cũ còn đủ
- [ ] Đã ghi mục Báo cáo

## Báo cáo

Đã viết lại `README.md`:

- Đầu trang căn giữa: logo `docs/assets/logo.svg` (rộng 128), tên Islet, một câu giới thiệu, hàng badge CI (giữ link
  cũ), MIT, GNOME 50, Rust 1.90+, rồi GIF `docs/assets/demo.gif` (rộng 720).
- Thêm mục "Tính năng": 5 gạch đầu dòng có emoji (lệnh nhanh cục bộ, Claude Code lớp 2, đọc thành tiếng, huỷ mọi
  lúc, riêng tư).
- Thêm bảng ảnh 2 cột bằng `<table>` với 5 ảnh `shot-listening.png`, `shot-done.png`, `shot-answer.png`,
  `shot-confirm.png`, `shot-light.png`, mỗi ảnh một chú thích ngắn.
- Thay sơ đồ chữ ở "Cách hoạt động" bằng hai sơ đồ Mermaid: luồng một lần gọi (gọi, VAD, ASR, khớp câu mẫu, lớp 1
  hay lớp 2, hiện và đọc, thu, nhánh huỷ) và kiến trúc (daemon Rust với `islet-audio`, `islet-nlu`, `islet-claude`,
  D-Bus, extension GNOME Shell, `claude` CLI, loa, micro). Nhãn tiếng Việt đặt trong ngoặc kép.
- Giữ nguyên mọi mục kỹ thuật: Cần gì, Cài đặt, Dùng, Lệnh CLI, Cấu hình, Thêm lệnh mới, Phiên Claude (lớp 2),
  Riêng tư, Gỡ lỗi, Tài liệu, Đóng góp, Giấy phép. Câu giới thiệu dài ở đầu cũ được rút ngắn cho đúng "một câu giới
  thiệu ngắn"; nội dung của nó nằm trong mục Tính năng.

Kiểm:

- `python3 -I -c "..."` (lệnh trong đề): qua. Có 2 khối `mermaid`, in đủ 7 đường dẫn `docs/assets/...`.
- `scripts/check.sh --quick`: qua hết các bước (cargo fmt, glib-compile-schemas, node --check, shellcheck,
  py_compile), kết thúc bằng "xong".
- Cú pháp Mermaid: máy không có `mmdc` hay gói mermaid nên không render thử được. Đã đọc kỹ từng khối và đối chiếu
  với bộ test của mermaid: dạng `subgraph id["tiêu đề"]` có trong `subgraph.spec.js` và e2e của mermaid, nên tiêu đề
  có ngoặc và dấu tiếng Việt đặt trong ngoặc kép là hợp lệ. Mọi nhãn nút và nhãn cạnh đều trong ngoặc kép, không có
  ký tự đặc biệt nằm ngoài ngoặc kép.

Ghi chú:

- Lúc làm, `docs/assets/` mới có `logo.svg` (Claude làm song song); `demo.gif` và 5 ảnh `shot-*.png` do T07 làm.
  README dùng đúng tên file đã định, ảnh sẽ hiện khi T07 xong.
- `.gitignore` không bỏ qua `docs/assets/`, không cần sửa.
- Không commit, không push.


## Review

Nhận. Claude sửa dòng "Huỷ mọi lúc" cho khớp việc nói huỷ không cắt được lời đọc.
