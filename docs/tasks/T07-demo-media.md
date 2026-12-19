# T07: ảnh và GIF demo cho README, chụp từ GNOME Shell ẩn

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

README cần ảnh chụp và một GIF demo đẹp, trực quan của hòn đảo. Bộ kiểm `tests/extension/run-headless.sh` đã chạy
extension thật trong một GNOME Shell ẩn (dconf, thư mục tạm, không đụng phiên thật) và chụp được màn hình qua probe
(`d.snap(...)`). Việc này: thêm chế độ demo với nội dung chọn sẵn và hình nền đẹp, rồi một script dựng ảnh cho README.

## Đọc trước

- `AGENTS.md`
- `tests/extension/run-headless.sh`, `tests/extension/fake_daemon.py` (lớp `Daemon`, `set_state`, `level`, `reply`,
  `speaking`, `snap`, cách kịch bản `yield`), `tests/extension/probe/extension.js` (`Snap`, cài đặt)
- `~/work/personal/tools/gnome-headless-test/gnome-headless-test.sh` (môi trường ẩn)
- `docs/design.md` mục Trạng thái, Giao diện D-Bus (khoá `data` của `StateChanged`)

## Được sửa

- `tests/extension/run-headless.sh` (thêm `--demo`), file mới `tests/extension/demo.py`
- `tests/extension/probe/extension.js` (chỉ thêm, ví dụ đặt hình nền trong phiên ẩn, chụp nhiều khung)
- File mới `scripts/make-readme-media.py`
- File mới trong `docs/assets/` (trừ `logo*`, Claude làm logo)
- File đề này (mục Báo cáo)

## Không được sửa

- Mọi file khác, đặc biệt `README.md` (worker khác làm), extension, crate Rust.
- Không commit, không push, không cài gì vào hệ thống. Không đổi gsettings/dconf của phiên thật: mọi cài đặt chỉ làm
  trong phiên ẩn. Không chụp màn hình thật.

## Việc cần làm

1. `run-headless.sh --demo [THƯ_MỤC]`: chạy `tests/extension/demo.py` với daemon giả (dùng lại lớp `Daemon` của
   `fake_daemon.py`, đừng chép cả file), kết quả mặc định ở `target/extension-demo`.
2. Trong phiên ẩn, đặt hình nền đẹp: sinh ảnh gradient 1920x1080 bằng PIL (xanh đêm sang tím, có chút ánh sáng mềm, hợp
   màu hòn đảo: `#050a26`, `#2a1aa8`, `#8a5cff`, `#3fd8ff`) và đặt `org.gnome.desktop.background picture-uri` và
   `picture-uri-dark` trong phiên ẩn (qua probe bằng `Gio.Settings`). Bỏ các cửa sổ thử "Cửa sổ A/B" nếu demo mở chúng.
3. Kịch bản demo, nội dung tiếng Việt chung chung, không tên người, công ty, dự án hay đường dẫn riêng:
   - Lớp 1: `listening` có sóng âm (`level` dao động), `Transcript("chụp màn hình")`, `executing` icon
     `camera-photo-symbolic`, `done` "Đã chụp màn hình".
   - Lớp 2: câu "tóm tắt giúp tôi tin tức công nghệ hôm nay" → `thinking` (lần đầu `message` "Gửi Claude…", rồi lần
     không message) → `answering` chữ chảy dần, câu trả lời ngắn có **đậm** và gạch đầu dòng → `done` layer 2, phát
     `Speaking(true)` với `level` dao động rồi `Speaking(false)`.
   - Hỏi lại: "tắt máy" → `confirm` lớp 1 "Tắt máy nhé?" có nút.
   - Một thẻ trả lời ở chủ đề sáng (cài đặt extension như `fake_daemon.py` đang làm).
   Ảnh tĩnh: `snap` ở mỗi trạng thái chính. GIF: chụp chuỗi khung dày (khoảng 8–12 khung/giây) cho lượt lớp 1 và đầu lượt
   lớp 2, gồm cả hiệu ứng thả xuống; nếu `Snap` chậm quá thì nói rõ trong Báo cáo khung/giây đạt được.
4. `scripts/make-readme-media.py` (PIL, ffmpeg có sẵn; chạy `python3 -I`): từ thư mục demo, cắt vùng giữa phía trên
   chứa hòn đảo và thẻ (bỏ thanh trên cùng nếu không cần), bo góc nhẹ, đổ bóng mềm, xuất:
   - `docs/assets/demo.gif`: rộng khoảng 900 px, lặp mãi, dưới 4 MB (ffmpeg `palettegen`/`paletteuse`).
   - `docs/assets/shot-listening.png`, `shot-done.png`, `shot-answer.png`, `shot-confirm.png`, `shot-light.png`: rộng
     khoảng 1200 px, PNG tối ưu (`optimize=True`), mỗi ảnh dưới 600 KB.
   Script chạy lại được, ghi đè file cũ.
5. Mở `.gitignore` nếu cần để `docs/assets/` không bị bỏ qua (không được sửa file khác: nếu cần sửa `.gitignore`, ghi
   vào Báo cáo thay vì sửa).

## Kiểm

```sh
tests/extension/run-headless.sh --demo
python3 -I scripts/make-readme-media.py target/extension-demo
ls -la docs/assets/
python3 -I -c "from PIL import Image; import glob; [print(f, Image.open(f).size) for f in sorted(glob.glob('docs/assets/*'))]"
tests/extension/run-headless.sh            # bộ kiểm cũ vẫn qua
scripts/check.sh --quick
```

## Xong khi

- [ ] Có đủ 6 file trong `docs/assets/` đúng tên, kích thước, dung lượng ở trên
- [ ] Nội dung demo không có thông tin riêng
- [ ] Bộ kiểm extension cũ vẫn 75/75
- [ ] Đã ghi mục Báo cáo (kèm khung/giây của GIF, chỗ chưa ưng)

## Báo cáo

Đã làm:

- `tests/extension/probe/extension.js`: thêm method `SetWallpaper(uri)` (chỉ thêm) đặt `picture-uri`, `picture-uri-dark`
  và `picture-options` của `org.gnome.desktop.background` trong phiên ẩn.
- `tests/extension/demo.py` (mới): dùng lại `Daemon`, `wait_owner` của `fake_daemon.py` (không chép file). Sinh nền
  gradient 1920x1080 bằng PIL (#050a26 → #2a1aa8, quầng #8a5cff và #3fd8ff, vignette), đặt nền qua probe. Kịch bản:
  lớp 1 (nghe "chụp màn hình", thực hiện, xong), lớp 2 ("tóm tắt giúp tôi tin tức công nghệ hôm nay" → thinking hai
  lần → trả lời có đậm và gạch đầu dòng → done → đọc thành tiếng), hỏi lại "tắt máy", thẻ chủ đề sáng. Ghi ảnh tĩnh,
  khung GIF và `geometry.json` (hình học hòn đảo/thẻ, `panelBottom`, fps). Nội dung chung chung, không tên người,
  công ty, dự án hay đường dẫn riêng.
- `tests/extension/run-headless.sh`: thêm `--demo` (mặc định `target/extension-demo`, driver `demo.py`, 240 s), dọn
  thêm `frames/`, `geometry.json`, `wallpaper.png`.
- `scripts/make-readme-media.py` (mới): đọc `geometry.json`, cắt vùng giữa phía trên (bỏ thanh trên cùng), bo góc 22 px,
  đổ bóng mềm, xuất 5 PNG 1200 px (`optimize=True`) và GIF 900 px bằng ffmpeg `palettegen`/`paletteuse`, lặp mãi.
- `docs/assets/`: `demo.gif`, `shot-listening.png`, `shot-done.png`, `shot-answer.png`, `shot-confirm.png`,
  `shot-light.png`. Không đụng `logo.svg`.

Kết quả kiểm:

- `tests/extension/run-headless.sh --demo`: 7/7 đạt, exit 0. GIF 70 khung, **10,7 khung/giây** (trong khoảng 8–12).
- `python3 -I scripts/make-readme-media.py target/extension-demo`: exit 0.
- `docs/assets/demo.gif`: 900x285, 326 KB, 70 khung, `loop=0` (lặp mãi).
- `shot-listening.png` 1200x337 (70 KB), `shot-done.png` 1200x337 (67 KB), `shot-answer.png` 1200x616 (162 KB),
  `shot-confirm.png` 1200x450 (77 KB), `shot-light.png` 1200x404 (98 KB). Tất cả dưới 600 KB.
- `tests/extension/run-headless.sh` (bộ cũ): **75/75 đạt**, exit 0.
- `scripts/check.sh --quick`: exit 0.

Chỗ chưa ưng / cần biết:

- Lệnh kiểm PIL trong đề (`glob.glob('docs/assets/*')`) vướng `docs/assets/logo.svg` (Claude làm, không phải ảnh
  bitmap) nên `PIL.UnidentifiedImageError`. Chạy cùng lệnh nhưng bỏ `*.svg` thì ra đúng 6 file ở trên. Không sửa
  `logo.svg` vì không thuộc phạm vi.
- `.gitignore` không bỏ qua `docs/assets/`, không cần sửa.
- Khung đầu của GIF là nền trống (hiệu ứng thả xuống bắt đầu từ một chấm vô hình); ảnh tĩnh chỉ có viên thuốc
  (`shot-listening`, `shot-done`) còn khoảng trống phía dưới vì không có thẻ.
- Nền gradient hơi ngả xanh ở bên phải; vẫn trong bảng màu của đề.

## Review

Nhận. Claude cắt sát ảnh chỉ có viên thuốc (782 px thay vì 1200 px nhiều khoảng trống) và chỉ phóng nhỏ, không phóng to.
