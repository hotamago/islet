# Phát triển Islet

Dựng từ mã nguồn, chạy thử, kiểm và phát hành. Cài đặt cho người dùng: xem `README.md`.

## Gói cần cài

Ubuntu/Debian:

```sh
sudo apt install libasound2-dev libpulse-dev pkg-config libglib2.0-bin python3 libespeak-ng1
```

- `libasound2-dev`, `libpulse-dev`: `cpal` thu âm qua Pulse của PipeWire.
- `pkg-config`: build script của sherpa-onnx.
- `libglib2.0-bin`: có `glib-compile-schemas`, cần cho schema của extension.
- `python3`: test của `islet-claude` chạy `fake_claude.py`; `scripts/make-fixtures.py` sinh file wav.
- `libespeak-ng1`: giọng đọc lấy âm vị qua thư viện này, nạp lúc chạy nên không cần bản `-dev` để build. Cần espeak-ng
  1.53 trở lên hoặc gói Debian/Ubuntu có bản vá từ 1.52.0+dfsg-5 (Ubuntu 25.10 trở lên có bản vá; 24.04 có 1.51, thiếu
  hàm). Thiếu thì test giọng đọc tự bỏ qua.

Rust stable, bản 1.90 trở lên (edition 2024): `rustup toolchain install stable`.

Lần build đầu cần mạng: build script của sherpa-onnx tự tải thư viện dựng sẵn. Các lần sau dùng cache trong `target/`.

```sh
cargo build --workspace          # bản debug
cargo build --release -p islet   # bản release, như scripts/install.sh dùng
```

## Model

```sh
scripts/fetch-models.sh          # KWS, VAD, ASR tiếng Việt, giọng đọc Piper vais1000
scripts/fetch-models.sh --dev    # thêm các giọng TTS khác để sinh tests/fixtures
scripts/setup-tts.sh             # tạo venv /data/ai/islet/venv-tts cho Edge Neural & VieNeu-TTS v3 Turbo
```

`data/tts_worker.py` là worker Python bền vững (giao tiếp JSON-lines) phục vụ Edge Neural và VieNeu-TTS v3 Turbo;
`scripts/install.sh` tự chép file này vào `~/.local/share/islet/tts_worker.py`.

Model về `$ISLET_MODELS`, mặc định `/data/ai/islet/models`. Muốn để chỗ khác thì đặt biến này:

```sh
ISLET_MODELS=$HOME/islet-models scripts/fetch-models.sh
ISLET_MODELS=$HOME/islet-models cargo test -p islet-audio
```

## Chạy thử không cài

Daemon chạy thẳng từ `target/debug`, không cần systemd:

```sh
cargo run -p islet -- run --no-claude   # micro thật, lớp 2 tắt
cargo run -p islet -- run --no-audio    # không mở micro, chỉ nhận lệnh qua D-Bus
cargo run -p islet -- run --no-speech   # không đọc thành tiếng
cargo run -p islet -- run --wav tests/fixtures/vi_chup_man_hinh_vais.wav   # âm thanh từ file wav
```

`--wav` và `--no-audio` loại trừ nhau. Daemon chạy ở terminal này; CLI chạy ở terminal khác:

```sh
cargo run -p islet -- say "chụp màn hình"   # gửi câu như vừa nói, bỏ qua micro
cargo run -p islet -- state
cargo run -p islet -- doctor
cargo run -p islet -- speak --out /tmp/a.wav "xin chào"   # thử giọng đọc, ghi file thay vì phát
```

Câu gõ bằng `say` không được đọc (chỉ lượt gọi bằng giọng). Muốn nghe thử cả đường đọc mà không làm phiền ai, cho giọng
đọc ra một sink null tạm của PipeWire:

```sh
pw-cli -m create-node adapter '{ factory.name=support.null-audio-sink node.name=islet_null
  node.description="Islet null" media.class=Audio/Sink object.linger=false audio.position=[ FL FR ] }' &
printf '[audio.tts]\ndevice = "Islet null"\n[speech]\nspeak_typed = true\n' > /tmp/islet-null.toml
cargo run -p islet -- --config /tmp/islet-null.toml run --no-audio --no-claude
```

`islet nlu` thử khớp câu ở lớp 1, không cần daemon:

```sh
cargo run -p islet -- nlu "chụp màn hình"
```

Muốn cài thử vào máy thì dùng `scripts/install.sh` (xem `README.md`).

## Bố cục crate

| Crate | Thư mục | Việc |
|---|---|---|
| `islet-nlu` | `crates/islet-nlu` | Đọc thư viện câu mẫu YAML, chuẩn hoá tiếng Việt, khớp câu, trích slot, đọc `actions.yaml` |
| `islet-audio` | `crates/islet-audio` | Thu âm, dò từ đánh thức, cắt câu bằng VAD, nhận dạng tiếng Việt qua sherpa-onnx |
| `islet-claude` | `crates/islet-claude` | Giữ tiến trình `claude` stream-json, gửi câu, nhận chữ trả về từng phần, hỏi quyền, ngắt |
| `islet` | `crates/islet` | Binary `islet`: daemon, CLI, máy trạng thái, D-Bus, thực thi hành động, SQLite, cấu hình |
| extension | `extension/` | Extension GNOME Shell `islet@hotamago.github.io`: giao diện hòn đảo và hành động trong shell |

Hợp đồng giữa các phần: `docs/design.md`.

## Test

```sh
cargo test --workspace
cargo test -p islet-nlu        # khớp câu trên thư viện thật trong data/
cargo test -p islet-audio      # cần model
cargo test -p islet-claude     # dùng fake_claude.py, không cần CLI thật
cargo test -p islet-acp        # dùng fake_agent.py, không cần omp hay agy thật
```

- Test `islet-audio` cần model. Thiếu model thì test in `bỏ qua: thiếu model …` và coi là đạt. Muốn chạy thật: tải model rồi đặt `ISLET_MODELS`.
- Test `islet-acp` dùng agent ACP giả `crates/islet-acp/tests/fake_agent.py`; không chạy `omp` hay `agy` thật.
- Đặt `ISLET_REQUIRE_TTS=1` thì test giọng đọc (`tests/tts.rs` và test `phonemize`) panic thay vì bỏ qua khi thiếu model
  hay `libespeak-ng`; CI dùng biến này cho job `audio-models`.
- Test `islet-claude` với CLI thật bị `#[ignore]`: `cargo test -p islet-claude --test client -- --ignored`. Chạy lại khi Claude Code CLI đổi bản.

## Thử extension

```sh
tests/extension/run-headless.sh          # daemon giả
tests/extension/run-headless.sh --real   # daemon thật, tự build
tests/extension/run-headless.sh --prefs  # cửa sổ cài đặt, daemon giả Settings
ISLET_TEST_DRIVER=$PWD/tests/extension/glow_shots.py tests/extension/run-headless.sh target/extension-glow
```

Script chạy GNOME Shell ẩn, không đụng phiên đang dùng. Công cụ chạy shell ẩn chưa nằm trong repo; script lấy đường dẫn từ `GNOME_HEADLESS_TEST`, mặc định `~/work/personal/tools/gnome-headless-test/gnome-headless-test.sh`. Kịch bản kiểm và kết quả: `docs/extension.md`.

`--prefs` dựng cửa sổ cài đặt trong phiên ẩn với daemon giả `tests/extension/fake_settings_daemon.py`, chạy `tests/extension/prefs_test.js`, lưu ảnh từng trang vào `target/extension-prefs/`. `ISLET_TEST_DRIVER` thay kịch bản của chế độ giả: `tests/extension/glow_shots.py` chụp viên thuốc ở các mức âm và trạng thái để xem viền sáng, ghi thời gian vẽ vào `checks.txt`.

## Kiểm trước khi gửi PR

```sh
scripts/check.sh          # fmt, clippy -D warnings, test, schema, cú pháp JS, shellcheck, py_compile
scripts/check.sh --quick  # bỏ clippy và test
```

Script dừng ở lỗi đầu tiên và in tiêu đề từng bước. CI chạy đúng script này.

## Phát hành

1. Sửa `version` trong `[workspace.package]` của `Cargo.toml`.
2. Cập nhật `CHANGELOG.md`: chuyển mục `[Unreleased]` thành mục version mới kèm ngày.
3. Commit, rồi đẩy tag: `git tag vX.Y.Z && git push origin vX.Y.Z`.
4. Workflow `release.yml` chạy khi push lên nhánh `release` hoặc tag `v*`: kiểm nhanh, gọi `scripts/package-release.sh` (tạo `.tar.gz`, extension `.zip` kèm `prefs`, `.deb` qua `package-deb.sh`, `.AppImage` qua `package-appimage.sh` và `SHA256SUMS`), rồi tạo/cập nhật GitHub Release.

## Ảnh trong README

Ảnh và GIF trong `docs/assets` chụp từ GNOME Shell ẩn với daemon giả, không chụp màn hình thật:

```sh
tests/extension/run-headless.sh --demo                         # kịch bản tests/extension/demo.py, ra target/extension-demo
python3 -I scripts/make-readme-media.py target/extension-demo  # cắt, bo góc, đổ bóng, ghi docs/assets
tests/extension/run-headless.sh --prefs                        # ảnh cửa sổ cài đặt, ra target/extension-prefs
cp target/extension-prefs/prefs-agent.png docs/assets/prefs-agent.png
cp target/extension-prefs/prefs-speech.png docs/assets/prefs-speech.png
cp target/extension-prefs/prefs-wake-test.png docs/assets/prefs-wake.png
cp target/extension-prefs/prefs-appearance.png docs/assets/prefs-appearance.png
cp docs/assets/shot-answer.png docs/images/extension-answer.png
cp docs/assets/shot-confirm.png docs/images/extension-confirm.png
```

Ảnh hòn đảo phải thấy viền sáng. Giữ mỗi ảnh dưới 400 KB. Logo `docs/assets/logo.svg` vẽ tay, sửa trực tiếp.
