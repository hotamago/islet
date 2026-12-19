# T11: cửa sổ cài đặt của extension

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Extension chưa có cửa sổ cài đặt. Làm cửa sổ cài đặt (`prefs.js`, GTK4 + libadwaita) với ba trang: chọn agent lớp 2
(agent, model, effort, phiên), từ đánh thức (sửa cách viết, ngưỡng, nghe thử có chữ model nghe được), và giao diện (các
khoá GSettings sẵn có). Cửa sổ nói chuyện với daemon qua interface D-Bus `io.github.hotamago.Islet1.Settings`. Daemon
chưa có interface này (việc khác đang làm song song), nên test dùng daemon giả.

## Đọc trước

- `AGENTS.md`
- `docs/design.md`: bảng interface `io.github.hotamago.Islet1.Settings` (hợp đồng, làm đúng tên, chữ ký, lỗi), mục
  "Lớp 2: chọn agent", "Cài đặt và thứ tự ưu tiên"
- `docs/audio.md`: phần từ đánh thức (để viết chữ hướng dẫn trong trang cho đúng)
- `extension/schemas/org.gnome.shell.extensions.islet.gschema.xml`, `extension/metadata.json`
- `scripts/install-extension.sh`, `tests/extension/run-headless.sh`, `tests/extension/gtk_window.py`
- Hướng dẫn prefs của GNOME 45+: https://gjs.guide/extensions/development/preferences.html (lớp `ExtensionPreferences`,
  `fillPreferencesWindow`, không được import `St`, `Clutter`, `Shell` hay file trong `extension/lib/` có dùng chúng)
- Máy có GNOME 50, gjs 1.88

## Được sửa

- `extension/prefs.js` (tạo mới)
- `extension/prefs/**` (tạo mới: các module của cửa sổ)
- `scripts/install-extension.sh` (chỉ để cài và đóng gói thêm `prefs.js` và `prefs/`)
- `tests/extension/fake_settings_daemon.py` (tạo mới)
- `tests/extension/prefs_test.js` (tạo mới)
- `tests/extension/run-headless.sh` (chỉ thêm chế độ `--prefs`)

## Không được sửa

- Mọi file khác, đặc biệt `extension/extension.js`, `extension/lib/**`, `extension/stylesheet.css`, schema GSettings,
  `tests/extension/fake_daemon.py`, `demo.py`, mọi file Rust, `docs/design.md`.
- Không commit, không push, không cài gì vào hệ thống. Không chạy trên phiên GNOME thật.

## Việc cần làm

1. **Bố cục mã.** `prefs.js` chỉ là lớp `ExtensionPreferences` mỏng gọi các module trong `extension/prefs/`:
   - `client.js`: lớp `SettingsClient` bọc interface D-Bus bằng `Gio.DBusProxy` (XML interface viết trong file; chỉ dùng
     lời gọi async, trả Promise). Có các hàm cho từng method, sự kiện cho từng signal, và theo dõi daemon có chạy không
     (`g-name-owner`). Lỗi D-Bus chuyển thành `Error` có câu báo tiếng Việt lấy từ lỗi (bỏ tiền tố `GDBus.Error:…`).
   - `agentPage.js`, `wakePage.js`, `appearancePage.js`: mỗi file một `Adw.PreferencesPage`, nhận `client` (và
     `settings` GSettings cho trang giao diện) qua tham số, để test dựng được trang mà không cần lớp `ExtensionPreferences`.
   - Mọi chữ trên giao diện tiếng Việt có dấu.
2. **Trang Trợ lý.**
   - Nhóm Agent: `Adw.ComboRow` từ `ListAgents` (agent không dùng được thì hiện kèm "(không có)" và chọn vào thì báo lý
     do, không gọi `SetAgent`). Đổi thì gọi `SetAgent({agent})`, hiện đang chờ (spinner) tới khi xong, rồi tải lại model và
     phiên. Một dòng trạng thái: "Sẵn sàng", hoặc nội dung `error`.
   - Nhóm Model: `Adw.ComboRow` Model từ `AgentOptions.models`, thêm lựa chọn đầu "Mặc định của CLI" (giá trị trống).
     `custom_model = true` thì có thêm `Adw.EntryRow` "Tên model khác" (áp khi Enter). `Adw.ComboRow` Effort từ `efforts`,
     cũng có "Mặc định". Đổi thì `SetAgent({model})` hoặc `SetAgent({effort})`.
   - Nhóm Phiên: mỗi phiên một `Adw.ActionRow` (tiêu đề, không có thì 8 ký tự đầu của id; phụ đề là cwd và thời gian
     tương đối như "5 phút trước"), dấu tích ở phiên đang ghim. Bấm thì `SetAgent({session: id})`. Một dòng "Phiên mới"
     (`session: "new"`), nút tải lại. Hiện 15 phiên đầu, có dòng "Xem thêm".
   - Daemon không chạy: `Adw.Banner` "Daemon Islet không chạy" và các nhóm bị khoá; daemon chạy lại thì tự tải. Nghe
     `AgentChanged` để cập nhật. Lỗi (kể cả `Busy`) hiện bằng `Adw.Toast`.
3. **Trang Từ đánh thức.**
   - Nhóm Cách viết: mỗi cách viết một dòng có phụ đề là chuỗi token lấy từ `CheckKeywords` (cách viết lỗi thì phụ đề là
     câu báo lỗi và có icon cảnh báo), nút xoá ở cuối dòng. Một `Adw.EntryRow` "Thêm cách viết" (chữ in hoa hoá khi thêm).
     `Adw.SpinRow` Ngưỡng 0,05–0,95, bước 0,05, phụ đề "Thấp: dễ bắt hơn nhưng dễ bắt nhầm". Nút "Lưu" (chỉ bật khi có
     thay đổi và mọi cách viết hợp lệ) gọi `SetWake({keywords, threshold})`. Nút "Khôi phục mặc định" hỏi lại bằng
     `Adw.AlertDialog` rồi gọi `SetWake({reset: true})`. Một dòng cho biết đang dùng mặc định hay bản đã chỉnh (`custom`).
     Một đoạn ngắn giải thích: model đánh thức học tiếng Anh, nên ghi theo cách nó nghe giọng mình; dùng phần Nghe thử để
     biết.
   - Nhóm Nghe thử: nút "Bắt đầu nghe thử" / "Dừng" gọi `StartWakeTest` với danh sách và ngưỡng đang sửa (kể cả chưa
     lưu) hoặc `StopWakeTest`. `Gtk.LevelBar` theo `WakeTestLevel`. Một dòng chữ mờ cho phần đang nghe (`final = false`).
     Danh sách câu đã nghe xong (`final = true`), mới nhất ở trên, tối đa 30: chữ, phụ đề là token, và nếu trong câu đó có
     `WakeTestHit` thì gắn nhãn nổi bật "Bắt được: <cách viết>". Mỗi câu có nút "Thêm" để thêm chữ đó thành cách viết
     mới. Chú thích: "Lúc nghe thử, hòn đảo không bật." `WakeTestStopped` với lý do thì hiện toast (`timeout` là
     "Hết 2 phút nghe thử"). Đóng cửa sổ hay rời trang thì dừng thử.
4. **Trang Giao diện.** Theo các khoá trong schema: `theme` (`Adw.ComboRow` Tự động/Tối/Sáng), `top-offset`
   (`Adw.SpinRow` 0–200), `activate-shortcut` (`Adw.EntryRow` chuỗi phím như `<Super><Alt>space`, kiểm bằng
   `Gtk.accelerator_parse`, sai thì báo và không lưu). Ghi thẳng vào GSettings.
5. **Cài và đóng gói:** `scripts/install-extension.sh` chép thêm `prefs.js` và thư mục `prefs/`; `--pack-only` thêm
   `--extra-source` cho chúng. Kiểm bằng `scripts/install-extension.sh --pack-only` rồi xem file zip có đủ.
6. **Daemon giả** `tests/extension/fake_settings_daemon.py` (Python, `gi.repository.Gio`, theo phong cách
   `fake_daemon.py`): giữ tên `io.github.hotamago.Islet`, phục vụ interface Settings đúng hợp đồng với dữ liệu giả chung
   chung (ba agent `claude`, `omp`, `agy`; `agy` không dùng được; vài model và effort; vài phiên có và không có tiêu đề;
   cách viết mặc định là 5 lời gọi `HEY HI HIGH OKAY OK` ghép với `NEKO NECK NEGO NECO NICK NICKO NAKO`). `CheckKeywords`
   giả: chữ hoa A–Z và dấu cách thì hợp lệ (token giả), có chữ khác thì lỗi. `StartWakeTest` phát một chuỗi
   `WakeTestLevel`, `WakeTestHeard` (vài lần chưa xong rồi một lần xong) và `WakeTestHit`. Ghi mọi lời gọi ra file JSON
   lines để test đọc.
7. **Test** `tests/extension/prefs_test.js` (`gjs -m`) và chế độ `tests/extension/run-headless.sh --prefs`: trong phiên
   GNOME ẩn, chạy daemon giả, dựng cả ba trang trong một `Adw.PreferencesWindow` dùng `SettingsClient` thật nối tới daemon
   giả, rồi điều khiển bằng mã (đổi lựa chọn của ComboRow, phát `clicked`, gõ vào EntryRow…) và kiểm:
   - mở xong thì đã gọi `ListAgents`, `GetAgent`, `AgentOptions`, `ListSessions`, `GetWake`, `CheckKeywords`;
   - đổi agent, model, effort, chọn phiên, phiên mới gọi đúng `SetAgent` với đúng khoá;
   - chọn agent không dùng được thì không gọi `SetAgent`;
   - thêm cách viết hợp lệ rồi lưu gọi `SetWake` đúng danh sách và ngưỡng; thêm cách viết lỗi thì nút Lưu bị khoá;
   - nghe thử: `StartWakeTest` nhận danh sách đang sửa; câu nghe được hiện ra, có nhãn bắt được; bấm "Thêm" thêm cách viết;
     dừng gọi `StopWakeTest`;
   - daemon giả thoát thì banner hiện; chạy lại thì banner ẩn;
   - trang giao diện ghi GSettings (dùng schema đã biên dịch vào thư mục tạm, `GSETTINGS_SCHEMA_DIR`).
   Lưu ảnh PNG của từng trang (và của trang nghe thử khi đang có câu nghe được) vào `target/extension-prefs/` để người
   review xem bằng mắt. Kết quả kiểm ghi ra `target/extension-prefs/checks.txt` giống chế độ khác.

## Kiểm

```sh
scripts/install-extension.sh --pack-only
tests/extension/run-headless.sh --prefs
tests/extension/run-headless.sh            # chế độ thường vẫn qua
node --check extension/prefs.js && for f in extension/prefs/*.js; do node --check "$f"; done
python3 -m py_compile tests/extension/fake_settings_daemon.py
```

## Xong khi

- [ ] Ba trang đúng mô tả ở bước 2–4, đúng hợp đồng D-Bus
- [ ] `run-headless.sh --prefs` qua mọi kiểm ở bước 7, có ảnh từng trang trong `target/extension-prefs/`
- [ ] Mọi lệnh ở mục Kiểm chạy qua
- [ ] Đã ghi mục Báo cáo bên dưới (kèm danh sách kiểm qua và tên các ảnh)

## Báo cáo

Đã làm xong cửa sổ cài đặt ba trang, daemon giả và bộ kiểm headless.

**File đã sửa/tạo**
- `extension/prefs.js` (mới): lớp `ExtensionPreferences` mỏng, dựng `SettingsClient` và ba trang.
- `extension/prefs/client.js` (mới): `SettingsClient` bọc `io.github.hotamago.Islet1.Settings` bằng `Gio.DBusProxy`, chỉ gọi async, có hàm cho từng method, sự kiện cho từng signal, theo dõi `g-name-owner`; lỗi D-Bus thành `Error` tiếng Việt (bỏ tiền tố `GDBus.Error:…`).
- `extension/prefs/agentPage.js` (mới): trang Trợ lý (agent, model, effort, phiên, banner, toast, spinner).
- `extension/prefs/wakePage.js` (mới): trang Từ đánh thức (cách viết, ngưỡng, lưu/khôi phục, nghe thử, câu đã nghe).
- `extension/prefs/appearancePage.js` (mới): trang Giao diện (theme, top-offset, activate-shortcut).
- `tests/extension/fake_settings_daemon.py` (mới): daemon giả giữ tên `io.github.hotamago.Islet`, phục vụ interface Settings, ghi lời gọi ra `settings-calls.jsonl`.
- `tests/extension/prefs_test.js` (mới): bộ kiểm `gjs -m`, dựng ba trang trong `Adw.PreferencesWindow`, điều khiển bằng mã, lưu ảnh PNG và `checks.txt`.
- `scripts/install-extension.sh`: chép thêm `prefs.js` và `prefs/`; `--pack-only` thêm `--extra-source` cho chúng.
- `tests/extension/run-headless.sh`: thêm chế độ `--prefs` (schema biên dịch vào thư mục tạm, extension thăm dò tạm chạy `prefs_test.js` trong phiên GNOME ẩn).

**Lệnh kiểm và kết quả**
- `scripts/install-extension.sh --pack-only` → qua; zip có `prefs.js` và `prefs/{client,agentPage,wakePage,appearancePage}.js`.
- `tests/extension/run-headless.sh --prefs` → `TỔNG: 30/30 đạt`, exit 0. Ảnh trong `target/extension-prefs/`: `prefs-agent.png`, `prefs-wake.png`, `prefs-wake-test.png`, `prefs-appearance.png`.
- `tests/extension/run-headless.sh` (chế độ thường) → `TỔNG: 75/75 đạt`, exit 0.
- `node --check extension/prefs.js` và `node --check` từng file trong `extension/prefs/` → qua.
- `python3 -m py_compile tests/extension/fake_settings_daemon.py` → qua.
- Thêm: `shellcheck -S warning scripts/install-extension.sh tests/extension/run-headless.sh` → qua; `glib-compile-schemas --strict --dry-run extension/schemas` → qua.

**Chỗ còn nghi ngờ / chưa làm**
- Chưa thử cửa sổ cài đặt trong phiên GNOME thật (đề cấm); mới kiểm trong phiên ẩn.
- Daemon giả dùng `Gio.DBusConnection.register_object` nên Python in `DeprecationWarning` (giống `fake_daemon.py`), không ảnh hưởng kết quả.
- `tests/extension/run-headless.sh` đang có thêm thay đổi `ISLET_TEST_DRIVER` của worker khác; tôi không sửa phần đó.
- Nút "Khôi phục mặc định" có `Adw.AlertDialog` nhưng bộ kiểm chưa đi qua nhánh bấm đồng ý (đề không yêu cầu); các nhánh còn lại đều có kiểm.

## Review

- Đưa nhóm Nghe thử và Câu đã nghe lên trước danh sách cách viết (mặc định 35 dòng), thêm mô tả cách dùng cho nhóm
  Nghe thử. Nhãn "Bắt được" dùng class `success`. Icon trang Giao diện đổi sang `preferences-desktop-appearance-symbolic`
  (icon cũ không có trong Adwaita).
- Daemon giả dùng đường dẫn chung chung thay đường dẫn thật của máy.
- `run-headless.sh --prefs` chạy lại: 30/30.
