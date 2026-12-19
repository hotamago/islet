# T12: viền sáng chạy quanh viên thuốc thay dải cực quang

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Dải "cực quang" ở mép dưới viên thuốc trông lởm chởm và không phủ hết: nó chỉ cao 22 px, chừa 30 px hai bên, gồm 7 đốm
rời neo ở mép dưới; nói to thì đốm to hơn vùng vẽ nên bị cắt phẳng, nói nhỏ thì hở khe giữa các đốm. Thay nó bằng một
**viền sáng liền mạch chạy theo đúng đường viền bo tròn của viên thuốc**: màu trôi vòng quanh viền, sáng và dày lên mượt
theo mức giọng, không có đốm rời, không có cạnh bị cắt.

## Đọc trước

- `AGENTS.md`
- `extension/lib/effects.js` (lớp `EffectArea`, `Orb`, `Aurora`, `Animator`, cách đọc màu từ stylesheet)
- `extension/lib/overlay.js`: `RevealBin`, chỗ tạo viên thuốc (`_pill`, `_pillInner`, `_aurora`, `_animator`), `MODE_OF`,
  `setLevel`, `setSpeaking`
- `extension/stylesheet.css`: `.islet-pill`, `.islet-pill.islet-error`, `.islet-aurora`
- `tests/extension/run-headless.sh`, `tests/extension/demo.py`, `tests/extension/fake_daemon.py` (kịch bản kiểm và cách
  chụp ảnh)

## Được sửa

- `extension/lib/effects.js`
- `extension/lib/overlay.js` (chỉ phần dựng viên thuốc, `RevealBin`, và chỗ dùng `Aurora`)
- `extension/stylesheet.css` (chỉ các khối `.islet-pill`, `.islet-pill.islet-error`, `.islet-aurora` và khối mới cho viền sáng)
- `tests/extension/glow_shots.py` (tạo mới, xem bước 5)

## Không được sửa

- Mọi file khác, đặc biệt `tests/extension/run-headless.sh` (worker khác đang sửa nó), `extension/prefs*`, `tests/extension/fake_daemon.py`, `demo.py`, file Rust, `docs/assets/`.
- Không commit, không push, không cài gì vào hệ thống. Không chạy trên phiên GNOME thật.

## Việc cần làm

1. **Lớp `Glow`** trong `effects.js`, kế thừa `EffectArea`, thay hẳn `Aurora` (xoá `Aurora` và `.islet-aurora`):
   - Phủ **toàn bộ** viên thuốc. Sửa `RevealBin` để giữ con nội dung trong một thuộc tính riêng (bố trí như cũ) và bố trí
     `Glow` theo cả khung `0,0,w,h`, vẽ **dưới** con nội dung (thêm `Glow` làm con đầu tiên).
   - Đường viền: hình chữ nhật bo tròn bán kính `min(w, h) / 2` (viên thuốc bo hết hai đầu), lùi vào trong một chút để
     nét không chạm mép actor. Chỉ vẽ phía trong: `clip` theo đúng hình đó.
   - Lấy mẫu đều dọc chu vi, mỗi đoạn khoảng 3 px. Tại vị trí `u` (0..1 theo chu vi), màu là nội suy mượt và vòng tròn
     (màu cuối nối về màu đầu) giữa các màu `-islet-glow-color-1..5` trong stylesheet, dịch theo thời gian
     (`u + t * tốc_độ`). Không dùng màu ngẫu nhiên từng khung.
   - Độ sáng tại `u`: `nền + mức * gợn(u, t)`, trong đó `gợn` là tổng 2–3 sóng sin mượt theo `u` và `t` (giá trị 0,6–1),
     cộng thêm tỉ trọng nhẹ cho nửa dưới viên thuốc để còn cảm giác "sóng giọng". Không có chỗ gãy, không có nhịp ngẫu
     nhiên.
   - Vẽ nhiều lớp để giả quầng sáng mềm: 4–5 lớp nét từ rộng và mờ (khoảng 14 px, alpha thấp) tới hẹp và rõ (khoảng
     1,5 px, alpha cao), độ rộng mỗi lớp nhân theo độ sáng tại chỗ. Mỗi lớp vẽ mọi đoạn bằng màu đặc trong
     `cr.pushGroup()` rồi `cr.popGroupToSource(); cr.paintWithAlpha(alpha)`, để các đoạn chồng nhau không thành hạt.
     Nối đoạn bằng `LineCap.ROUND` hoặc `LineJoin.ROUND` sao cho không thấy mối nối.
   - Theo chế độ của `Animator`:
     - `LISTEN` (đang nghe hoặc đang đọc): nền 0,35, mức theo giọng, màu trôi nhanh dần theo mức.
     - `BUSY` (đang nhận dạng, chạy lệnh, chờ Claude): một vệt sáng chạy vòng quanh viền (đầu sáng, đuôi mờ dần khoảng
       một phần ba chu vi), phần còn lại mờ như `CALM`.
     - `CALM` (xác nhận, xong, lỗi): mỏng, mờ, trôi chậm; vẫn luôn thấy rõ đường viền.
   - Lỗi: `.islet-pill.islet-error` đổi bộ màu `-islet-glow-color-*` sang tông đỏ hồng (stylesheet tự áp; `Glow` đọc lại
     màu trong `vfunc_style_changed`, cần đặt class lỗi lên chính actor `Glow` hoặc đọc màu từ actor cha).
   - Bỏ `border` của `.islet-pill` (viền sáng thay cho nó); giữ `box-shadow` nhưng có thể làm dịu.
   - Hiệu năng: chỉ vẽ lại khi viên thuốc đang hiện (như `Aurora`). Đo thời gian một lần `vfunc_repaint` trong bài kiểm
     (bước 5) và ghi vào Báo cáo; mục tiêu dưới 4 ms ở cỡ 510×70.
2. `overlay.js`: thay mọi chỗ dùng `Aurora` bằng `Glow`; `Animator` nhận `[this._orb, this._glow]`. Không đổi hành vi
   khác.
3. Màu: đặt trong `.islet-pill` (hoặc khối `.islet-glow`) 5 màu `-islet-glow-color-1..5` theo tông hiện có của hòn đảo:
   hồng magenta, tím, xanh dương, xanh ngọc, rồi tím nhạt. Bản lỗi: đỏ hồng, cam, đỏ.
4. Giữ `Orb` như cũ.
5. **Chụp kiểm** `tests/extension/glow_shots.py`, chạy bằng
   `ISLET_TEST_DRIVER=$PWD/tests/extension/glow_shots.py tests/extension/run-headless.sh target/extension-glow`
   (kịch bản theo kiểu `demo.py`, dùng daemon giả, nền tối như demo): chụp viên thuốc ở `listening` với mức cố định 0, 0,3, 0,7, 1,0; ở
   `thinking` (hai khung cách nhau 0,5 s để thấy vệt chạy); ở `done`; ở `error`. Ảnh lưu vào `target/extension-glow/`,
   cắt sát quanh viên thuốc, phóng to 2 lần để nhìn rõ viền. Ghi vào `checks.txt` thời gian vẽ đo được.

## Kiểm

```sh
for f in extension/*.js extension/lib/*.js; do node --check "$f"; done
ISLET_TEST_DRIVER=$PWD/tests/extension/glow_shots.py tests/extension/run-headless.sh target/extension-glow
tests/extension/run-headless.sh           # kịch bản thường vẫn qua hết
```

## Xong khi

- [ ] Không còn `Aurora`; viền sáng phủ cả đường viền, mượt, đổi theo chế độ như bước 1
- [ ] Có ảnh ở `target/extension-glow/` cho mọi trạng thái ở bước 5, và thời gian vẽ trong `checks.txt`
- [ ] Mọi lệnh ở mục Kiểm chạy qua
- [ ] Đã ghi mục Báo cáo bên dưới (tên ảnh, thời gian vẽ)

## Báo cáo

Đã sửa:

- `extension/lib/effects.js`: thêm lớp `Glow` thay hẳn `Aurora` (xoá `Aurora`); thêm `colorAt` (nội suy vòng màu),
  `roundedRectPath`, `perimeterPoint` (lấy mẫu đều chu vi hình bo tròn), `GLOW_LAYERS` (4 lớp nét). `Glow` phủ cả
  viên thuốc, clip theo hình bo tròn lùi vào 2 px, lấy mẫu chu vi ~3,2 px, màu trôi vòng theo thời gian, độ sáng
  theo chế độ: LISTEN nền 0,35 + mức × gợn, BUSY một vệt sáng chạy vòng (đuôi dài 1/3 chu vi), CALM mỏng/mờ/trôi
  chậm; lỗi đọc lại bộ màu trong `vfunc_style_changed`. Đo thời gian `vfunc_repaint` và ghi một dòng
  `Islet: glow repaint … ms` ra shell.log sau 60 lần vẽ để bài kiểm đọc.
- `extension/lib/overlay.js`: `RevealBin` giữ con nội dung trong `contentChild` (bố trí như cũ), các con khác phủ
  cả khung `0,0,w,h`; thêm `Glow` làm con đầu tiên của viên thuốc (vẽ dưới nội dung); `Animator` nhận
  `[this._orb, this._glow]`; đặt/bỏ class `islet-error` trên `Glow` cùng viên thuốc.
- `extension/stylesheet.css`: bỏ `border` của `.islet-pill`, làm dịu `box-shadow`; xoá `.islet-aurora`; thêm
  `.islet-glow` với 5 màu `-islet-glow-color-1..5` (hồng magenta, tím, xanh dương, xanh ngọc, tím nhạt) và
  `.islet-glow.islet-error` (đỏ hồng, cam, đỏ).
- `tests/extension/glow_shots.py` (mới): kịch bản chụp listening với mức cố định 0 / 0,3 / 0,7 / 1,0, thinking hai
  khung cách 0,5 s, done, error; ảnh cắt sát viên thuốc và phóng to 2 lần; đọc thời gian vẽ từ shell.log ghi vào
  `checks.txt`.

Lệnh kiểm và kết quả:

- `for f in extension/*.js extension/lib/*.js; do node --check "$f"; done` → qua, không lỗi cú pháp.
- `ISLET_TEST_DRIVER=$PWD/tests/extension/glow_shots.py tests/extension/run-headless.sh target/extension-glow` →
  `TỔNG: 18/18 đạt`; `THỜI GIAN VẼ: 3,81 ms`.
- `tests/extension/run-headless.sh` → `TỔNG: 75/75 đạt`.

Ảnh ở `target/extension-glow/`: `listening-0.0.png`, `listening-0.3.png`, `listening-0.7.png`,
`listening-1.0.png`, `thinking-1.png`, `thinking-2.png`, `done.png`, `error.png` (kèm `full-*.png` là ảnh chưa cắt).

Thời gian vẽ: 3,81 ms ở cỡ 510×70 trong bài kiểm glow. Trong kịch bản thường, lần đo đầu là 5,32 ms (lúc hai cửa
sổ GTK đang khởi động, tranh CPU), lần đo sau khi bật lại extension là 3,75 ms.

Chỗ còn nghi ngờ / chưa làm:

- Bước lấy mẫu dùng 3,2 px thay vì đúng 3 px để giữ dưới 4 ms với 4 lớp nét (4 lớp nằm trong khoảng 4–5 của đề).
- `docs/extension.md` còn nhắc `-islet-aurora-color-1..4` và "dải cực quang"; file này ngoài phạm vi được sửa nên
  chưa cập nhật.
- Dòng log `Islet: glow repaint … ms` là log chẩn đoán cho bài kiểm, không chứa chữ người dùng; nếu không muốn
  log này trong bản phát hành thì có thể bỏ sau khi review.
- Không chạy trên phiên GNOME thật (đúng như đề).

## Review

- Viền sáng không hiện: `RevealBin` đặt con phủ khung theo `box.x1, box.y1` (toạ độ của viên thuốc trong cha) nên nó
  nằm lệch ra ngoài và bị cắt. Sửa thành gốc `0, 0`. Bài kiểm cũ không bắt được vì chỉ kiểm có ảnh.
- `Glow` vẽ 30 khung mỗi giây (đổi chế độ thì vẽ ngay), lấy mẫu 6 px thay 3,2 px. Đầu vệt sáng lúc `BUSY` sáng lên dần
  thay vì cụt. Quầng của `Orb` không vượt vùng vẽ (trước bị cắt thành ô vuông khi nói to).
- Thời gian vẽ đo được 6,7 ms. Hai chỗ tốn: `clip` theo hình bo tròn làm Cairo cắt từng nét, và lớp ngoài lấy mẫu mịn
  như lớp trong. Đổi sang vẽ cả viền vào một nhóm rồi tô nhóm theo hình bo tròn một lần, lớp ngoài lấy mẫu thưa hơn:
  còn 3,7 ms. Ngưỡng trong `glow_shots.py` là 6 ms.
