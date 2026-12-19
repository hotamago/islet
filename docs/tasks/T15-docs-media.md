# T15: tài liệu và ảnh README cho cửa sổ cài đặt, chọn agent, nghe thử, viền sáng

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Islet vừa có bốn thứ mới, code đã có trong worktree (chưa commit): cửa sổ cài đặt của extension (`extension/prefs.js`,
`extension/prefs/`), lớp 2 chọn được agent Claude Code, omp hoặc agy (crate `crates/islet-acp`, phần nối vào daemon đang
được làm song song theo `docs/tasks/T14-daemon-agents.md`), sửa từ đánh thức và nghe thử ngay trong cửa sổ cài đặt
(`docs/tasks/T10-wake-live-test.md`, `T13-daemon-wake-settings.md`), và viền sáng chạy quanh viên thuốc thay dải cực quang
(`docs/tasks/T12-edge-glow.md`). Cập nhật tài liệu cho đúng, và làm lại ảnh trong README.

## Đọc trước

- `AGENTS.md`, `README.md`, `CHANGELOG.md`
- `docs/design.md` (đã cập nhật: interface `io.github.hotamago.Islet1.Settings`, mục "Lớp 2: chọn agent", "Cài đặt và
  thứ tự ưu tiên"): đây là nguồn đúng, tài liệu khác dẫn về nó thay vì chép lại
- `docs/tasks/T09`–`T14` (mục tiêu, Báo cáo, Review)
- `docs/extension.md`, `docs/audio.md`, `docs/development.md`, `docs/claude.md`
- `extension/prefs/*.js`, `extension/lib/effects.js` (lớp `Glow`), `extension/stylesheet.css` (`.islet-glow`)
- `crates/islet-audio/examples/wake_probe.rs`, `tests/extension/run-headless.sh` (chế độ `--prefs`, biến
  `ISLET_TEST_DRIVER`), `tests/extension/glow_shots.py`
- `scripts/make-readme-media.py`, mục "Ảnh trong README" của `docs/development.md`

## Được sửa

- `README.md`, `CHANGELOG.md` (mục `[Unreleased]`), `AGENTS.md` (bảng bố cục: thêm `crates/islet-acp`, sửa dòng
  `extension/`)
- `docs/extension.md`, `docs/audio.md`, `docs/development.md`
- `docs/assets/*.png`, `docs/assets/demo.gif` (làm lại bằng script), `docs/assets/prefs-*.png` (mới)
- `extension/lib/overlay.js` dòng chú thích đầu file (còn nhắc "dải cực quang"), không sửa dòng nào khác

## Không được sửa

- Mọi file khác: code Rust, JS (ngoài dòng chú thích ở trên), `docs/design.md`, `docs/tasks/*` (trừ Báo cáo của file
  này), `docs/assets/logo.svg`, script.
- Không commit, không push, không cài gì vào hệ thống. Không chạy trên phiên GNOME thật.
- Nội dung ảnh và tài liệu phải chung chung: không có đường dẫn, tên người, email hay phiên thật của máy.

## Việc cần làm

1. **README.md**
   - Mục Tính năng: thêm cửa sổ cài đặt (chọn agent Claude Code, omp hoặc Antigravity, model, effort, phiên), sửa và
     nghe thử từ đánh thức (thấy chữ model đánh thức nghe được để chỉnh), viền sáng theo giọng.
   - Mục Ảnh chụp: thêm ảnh trang Trợ lý và trang Từ đánh thức đang nghe thử (bước 4), chú thích tiếng Việt.
   - Sơ đồ kiến trúc Mermaid: thêm `islet-acp` (omp, agy) bên cạnh `islet-claude`.
   - Mục "Phiên Claude (lớp 2)": đổi thành lớp 2 chọn agent, nói ngắn cách chọn trong cửa sổ cài đặt hoặc `[agent]` trong
     cấu hình, phiên ghim theo agent, và lưu ý quyền: omp và agy tự quyết có xin quyền hay không theo cài đặt của chính
     chúng. Dẫn tới `docs/design.md`.
   - Mục Dùng: mở cửa sổ cài đặt bằng `gnome-extensions prefs islet@hotamago.github.io` hoặc từ app Extensions.
2. **CHANGELOG.md** `[Unreleased]`: mục Thêm và Đổi cho các thay đổi trên (cả: cách viết có chữ có dấu bị từ chối vì model
   không nghe ra; bảng `claude_session` chuyển thành `agent_session`; `islet session … --agent`).
3. **docs/**
   - `docs/extension.md`: `lib/effects.js` giờ là quả cầu và viền sáng; mô tả viền sáng (chạy theo đường viền, màu trôi,
     dày và sáng theo giọng, vệt chạy vòng lúc chờ, tông đỏ khi lỗi, vẽ 30 khung mỗi giây); bảng biến CSS đổi
     `-islet-aurora-color-*` thành `-islet-glow-color-1..5` và bản lỗi; thêm mục cửa sổ cài đặt (các file trong `prefs/`,
     nói chuyện với daemon qua interface Settings, không dùng `St`).
   - `docs/audio.md`: mục mới "Nghe thử từ đánh thức" (cửa sổ cài đặt; ví dụ `wake_probe` với lệnh chạy; một bảng nhỏ
     kết quả lấy từ Báo cáo của T10); sửa đoạn "Vì sao mặc định có nhiều cách viết" để nói giờ làm việc đó ngay trong cửa
     sổ cài đặt; ghi rằng cách viết chỉ dùng chữ A–Z không dấu.
   - `docs/development.md`: chế độ `run-headless.sh --prefs`, biến `ISLET_TEST_DRIVER` với `glow_shots.py`, test của
     `islet-acp` dùng agent giả, cách làm lại ảnh README có thêm ảnh cửa sổ cài đặt.
4. **Ảnh**
   - Làm lại GIF demo và ảnh chụp hòn đảo bằng đúng cách ghi ở `docs/development.md` (chạy `run-headless.sh --demo` rồi
     `scripts/make-readme-media.py`). Ảnh mới phải thấy viền sáng.
   - Chạy `tests/extension/run-headless.sh --prefs`, chép `target/extension-prefs/prefs-agent.png` và
     `prefs-wake-test.png` thành `docs/assets/prefs-agent.png` và `docs/assets/prefs-wake.png`. Nếu ảnh có đường dẫn
     thật của máy thì dừng và ghi vào Báo cáo, không chép.
   - Giữ dung lượng mỗi ảnh dưới 400 KB (nén bằng công cụ có sẵn như `optipng` nếu có, không cài thêm).

## Kiểm

```sh
scripts/check.sh --quick
ls -la docs/assets
grep -rn -i "aurora\|cực quang" README.md docs/*.md extension/lib/overlay.js   # không còn kết quả
```

## Xong khi

- [ ] README, CHANGELOG, AGENTS.md, ba file docs cập nhật đúng với code và `docs/design.md`
- [ ] Ảnh và GIF mới trong `docs/assets/` có viền sáng; có hai ảnh cửa sổ cài đặt
- [ ] Mọi lệnh ở mục Kiểm chạy qua
- [ ] Đã ghi mục Báo cáo bên dưới

## Báo cáo

**Đã sửa**

- `README.md`: mục Tính năng thêm cửa sổ cài đặt, lớp 2 chọn agent, nghe thử từ đánh thức, viền sáng; mục Ảnh chụp
  thêm `prefs-agent.png` và `prefs-wake.png`; sơ đồ Mermaid thêm `islet-acp` (omp, agy) và mũi tên `omp acp, agy acp
  (ACP)`; mục Dùng thêm cách mở cửa sổ cài đặt; bảng CLI thêm `--agent`; mục "Phiên Claude (lớp 2)" đổi thành "Lớp 2:
  chọn agent" (chọn trong cửa sổ cài đặt hoặc `[agent] default`, phiên ghim theo agent, quyền của omp/agy, dẫn
  `docs/design.md`); mục Riêng tư nói "agent lớp 2".
- `CHANGELOG.md` `[Unreleased]`: thêm cửa sổ cài đặt, chọn agent, nghe thử, viền sáng, bộ kiểm mới; Đổi thêm cách viết
  chỉ dùng A–Z không dấu, lớp 2 dùng tên agent, bảng `agent_session` thay `claude_session`, `islet session … --agent`.
- `AGENTS.md`: bảng bố cục thêm `crates/islet-acp`, sửa dòng `extension/` (có cửa sổ cài đặt).
- `docs/extension.md`: `lib/effects.js` là quả cầu và viền sáng; mô tả viền sáng (theo đường viền bo tròn, màu trôi,
  dày và sáng theo mức âm, vệt chạy vòng lúc chờ, tông đỏ khi lỗi, 30 khung/giây); bảng biến CSS đổi
  `-islet-aurora-color-1..4` thành `-islet-glow-color-1..5` kèm bản lỗi; thêm mục "Cửa sổ cài đặt" (các file trong
  `prefs/`, nói chuyện với daemon qua interface Settings, không dùng `St`); thêm `--prefs` vào mục Kiểm thử.
- `docs/audio.md`: thêm mục "Nghe thử từ đánh thức" (cửa sổ cài đặt, lệnh `wake_probe`, bảng kết quả trên các file
  `en_wake_*` lấy từ Báo cáo của T10); đoạn "Vì sao mặc định có nhiều cách viết" nói việc chỉnh giờ làm trong cửa sổ
  cài đặt; ghi cách viết chỉ dùng chữ A–Z không dấu.
- `docs/development.md`: thêm `run-headless.sh --prefs`, `ISLET_TEST_DRIVER` với `glow_shots.py`, test `islet-acp` dùng
  agent giả, cách làm lại ảnh README kèm hai ảnh cửa sổ cài đặt.
- `extension/lib/overlay.js`: chỉ dòng chú thích đầu file, "dải cực quang" → "viền sáng".
- `docs/assets/`: làm lại `demo.gif` và 5 ảnh `shot-*.png` bằng `run-headless.sh --demo` rồi
  `scripts/make-readme-media.py`; thêm `prefs-agent.png` và `prefs-wake.png` (chép từ `target/extension-prefs/`,
  `prefs-wake.png` là ảnh `prefs-wake-test.png` lúc đang nghe thử).

**Lệnh kiểm và kết quả** (chạy sau lần sửa cuối)

- `scripts/check.sh --quick` — qua, exit 0 (fmt, schema, node --check, shellcheck, py_compile). Không gặp lỗi do code
  Rust đang sửa dở ở `crates/islet`.
- `ls -la docs/assets` — có `demo.gif`, 5 ảnh `shot-*.png`, `prefs-agent.png`, `prefs-wake.png`, `logo.svg`. Mọi ảnh
  dưới 400 KB (lớn nhất `demo.gif` 319,8 KB); `optipng` không có trên máy nên dùng `optimize=True` của PIL trong
  `make-readme-media.py`, không cài thêm.
- `grep -rn -i "aurora\|cực quang" README.md docs/*.md extension/lib/overlay.js` — không còn kết quả (exit 1).
- `tests/extension/run-headless.sh --demo` — `TỔNG: 7/7 đạt`, exit 0; shell.log có `Islet: glow repaint 3.64 ms`.
- `tests/extension/run-headless.sh --prefs` — `TỔNG: 30/30 đạt`, exit 0.
- Đã xem ảnh: `shot-listening.png` và khung GIF thấy viền sáng quanh viên thuốc; `prefs-agent.png` và
  `prefs-wake.png` chỉ có đường dẫn chung chung (`/home/user/...`), không có đường dẫn hay tên thật của máy.

**Chỗ còn nghi ngờ / chưa làm**

- Phần nối agent vào daemon (T14) đang làm song song; tài liệu viết theo hợp đồng trong `docs/design.md`, chưa chạy
  thử daemon thật với omp/agy.
- `docs/claude.md` vẫn nói riêng về Claude Code (đúng phạm vi file đó); các chỗ khác đã đổi sang "agent lớp 2".
- Không chạy trên phiên GNOME thật (đúng như đề).
