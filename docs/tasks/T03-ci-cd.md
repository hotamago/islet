# T03: CI và phát hành trên GitHub Actions

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Repo public ở `github.com/hotamago/islet` chưa có CI. Thêm: (1) workflow kiểm mỗi push và pull request, (2) workflow
phát hành khi đẩy tag `v*`, tạo GitHub Release kèm gói cài dựng sẵn và file zip extension, (3) Dependabot. Mọi lệnh
kiểm gom vào một script để người đóng góp chạy được ở máy mình đúng như CI.

## Đọc trước

- `AGENTS.md`, `README.md` (cách cài), `Cargo.toml`, `crates/*/Cargo.toml`
- `scripts/install.sh`, `scripts/install-extension.sh` (xem `--pack-only` đóng gói những file nào), `scripts/fetch-models.sh`
- `crates/islet-audio/tests/fixtures.rs` (test cần model, thiếu model thì tự bỏ qua; biến `ISLET_MODELS`)
- `crates/islet-claude/tests/client.rs` (dùng `fake_claude.py`, cần `python3`)

## Được sửa

- `.github/workflows/ci.yml` (mới), `.github/workflows/release.yml` (mới), `.github/dependabot.yml` (mới)
- `scripts/check.sh` (mới), `scripts/package-release.sh` (mới)
- `scripts/install.sh`: chỉ thêm nhánh dùng binary dựng sẵn (bước 6 dưới đây), không đổi hành vi cũ
- `scripts/*.sh`, `tests/extension/*.sh`: chỉ để sửa cảnh báo shellcheck, không đổi hành vi. Ghi từng chỗ sửa vào Báo cáo

## Không được sửa

- Mọi file khác. Đặc biệt: mã Rust, `extension/`, `data/`, `docs/` (trừ file đề này), `Cargo.toml`, `Cargo.lock`.
- Không commit, không push, không cài gì vào hệ thống, không chạy `scripts/install.sh` thật (nó cài vào máy).

## Việc cần làm

1. `scripts/check.sh`: chạy lần lượt, dừng ở lỗi đầu tiên, in tiêu đề từng bước:
   - `cargo fmt --all --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - `glib-compile-schemas --strict --dry-run extension/schemas`
   - kiểm cú pháp mọi file `.js` trong `extension/` và `tests/extension/` bằng `node --check <file>` (Node 22+ tự
     nhận ra ES module; import `gi://` không bị phân giải khi chỉ kiểm cú pháp). Thử trước một file để chắc cách gọi đúng.
   - `shellcheck -S warning` cho `scripts/*.sh` và `tests/extension/*.sh`
   - `python3 -m py_compile` cho mọi file `.py` trong `scripts/`, `tests/`, `crates/islet-claude/tests/`
   Có cờ `--quick` bỏ qua clippy và test. Công cụ nào thiếu (node, shellcheck) thì in cảnh báo và bỏ bước đó, trừ khi
   có biến `CI=true` thì thiếu là lỗi.
2. `.github/workflows/ci.yml`: chạy khi push lên `main` và mọi pull request. `permissions: contents: read`,
   `concurrency` huỷ lần chạy cũ cùng nhánh. Runner `ubuntu-24.04`.
   - Job `check`: cài `libasound2-dev libpulse-dev pkg-config libglib2.0-bin shellcheck` bằng apt;
     `dtolnay/rust-toolchain@stable` kèm `rustfmt, clippy`; `Swatinem/rust-cache@v2`; `actions/setup-node@v4` Node 22;
     rồi `CI=true scripts/check.sh`.
   - Job `audio-models`: cần `check` xong; cache thư mục model bằng `actions/cache@v4` với khoá theo hash của
     `scripts/fetch-models.sh`; `ISLET_MODELS=$HOME/islet-models scripts/fetch-models.sh`; rồi
     `ISLET_MODELS=$HOME/islet-models cargo test -p islet-audio --test fixtures -- --nocapture`. Kiểm trong log rằng test
     thật sự chạy chứ không in "bỏ qua".
3. `scripts/package-release.sh [VERSION]`: VERSION mặc định lấy từ `Cargo.toml` gốc (`workspace.package.version` hoặc
   `package.version`, xem file). Build `cargo build --release -p islet --locked`, rồi tạo trong `dist/`:
   - `islet-<VERSION>-x86_64-linux.tar.gz`, bên trong là thư mục `islet-<VERSION>/` gồm `bin/islet`, `data/`,
     `extension/` (không có `gschemas.compiled`), `packaging/`, `scripts/install.sh`, `scripts/install-extension.sh`,
     `scripts/fetch-models.sh`, `LICENSE`, `README.md`.
   - `islet@hotamago.github.io.shell-extension.zip`: cùng danh sách file như `scripts/install-extension.sh --pack-only`
     tạo ra (chạy lệnh đó ở máy này rồi `unzip -l` để so), nhưng đóng gói bằng `zip` để chạy được trên runner không có
     `gnome-extensions`.
   - `SHA256SUMS` cho hai file trên.
4. `.github/workflows/release.yml`: chạy khi push tag `v*` và `workflow_dispatch`. `permissions: contents: write`.
   Cài như job `check`, chạy `scripts/check.sh --quick`, rồi `scripts/package-release.sh "${GITHUB_REF_NAME#v}"`, rồi
   `gh release create "$GITHUB_REF_NAME" dist/* --generate-notes --verify-tag` với `GH_TOKEN: ${{ github.token }}`.
   Tag không khớp version trong `Cargo.toml` thì job lỗi với thông báo rõ.
5. `.github/dependabot.yml`: hệ `cargo` và `github-actions`, hằng tuần, gom bản cập nhật nhỏ vào một PR mỗi hệ.
6. `scripts/install.sh`: nếu có file `$ROOT/bin/islet` (bố cục gói phát hành) thì dùng nó, bỏ bước `cargo build`;
   không có thì giữ nguyên như cũ. Thêm một dòng chú thích ở đầu file.

## Kiểm

```sh
scripts/check.sh
CI=true scripts/check.sh --quick
scripts/package-release.sh && tar tzf dist/islet-*-x86_64-linux.tar.gz | head -40 && unzip -l dist/*.shell-extension.zip
(cd dist && sha256sum -c SHA256SUMS)
python3 -c "import yaml,sys; [yaml.safe_load(open(f)) for f in sys.argv[1:]]" .github/workflows/*.yml .github/dependabot.yml
git status --short
```

## Xong khi

- [ ] Mọi lệnh ở mục Kiểm chạy qua
- [ ] Danh sách file trong zip khớp `--pack-only` (ghi cả hai danh sách vào Báo cáo)
- [ ] `git status` chỉ có file trong mục Được sửa (và `dist/` nếu chưa bị gitignore: ghi vào Báo cáo, đừng xoá file khác)
- [ ] Đã ghi mục Báo cáo bên dưới

## Báo cáo

Đã làm đủ 6 bước. Không commit.

### File đã sửa

- `.github/workflows/ci.yml` (mới): job `check` (apt, rust-toolchain stable + rustfmt/clippy, rust-cache, Node 22,
  `CI=true scripts/check.sh`) và job `audio-models` (cần `check`, cache `~/islet-models` theo hash
  `scripts/fetch-models.sh`, tải model rồi chạy `cargo test -p islet-audio --test fixtures -- --nocapture`, lỗi nếu
  log có chữ "bỏ qua").
- `.github/workflows/release.yml` (mới): tag `v*` và `workflow_dispatch`, `contents: write`, cài như job `check`,
  `scripts/check.sh --quick`, `scripts/package-release.sh "${GITHUB_REF_NAME#v}"`, `gh release create … --generate-notes
  --verify-tag`. Tag lệch version thì `package-release.sh` dừng với thông báo `VERSION … không khớp version … trong
  Cargo.toml` (chú thích ngay trên bước Đóng gói).
- `.github/dependabot.yml` (mới): `cargo` và `github-actions`, hằng tuần, mỗi hệ một nhóm `minor` + `patch`.
- `scripts/check.sh` (mới): fmt, clippy `-D warnings`, test, `glib-compile-schemas --strict --dry-run`, `node --check`
  mọi `.js` trong `extension/` và `tests/extension/`, `shellcheck -S warning`, `python3 -m py_compile` mọi `.py` trong
  `scripts/`, `tests/`, `crates/islet-claude/tests/`. Dừng ở lỗi đầu tiên, in tiêu đề từng bước, `--quick` bỏ clippy và
  test. Thiếu node/shellcheck/glib-compile-schemas/python3 thì cảnh báo và bỏ bước, `CI=true` thì lỗi. Bytecode Python
  ghi ra thư mục tạm (`PYTHONPYCACHEPREFIX`) để không để `__pycache__` trong repo.
- `scripts/package-release.sh` (mới): VERSION mặc định đọc `workspace.package.version` (hoặc `package.version`) trong
  `Cargo.toml` gốc; build `cargo build --release -p islet --locked`; tạo `dist/islet-<VERSION>-x86_64-linux.tar.gz`
  (thư mục `islet-<VERSION>/` gồm `bin/islet`, `data/`, `extension/` không có `gschemas.compiled`, `packaging/`,
  `scripts/install.sh`, `scripts/install-extension.sh`, `scripts/fetch-models.sh`, `LICENSE`, `README.md`),
  `dist/islet@hotamago.github.io.shell-extension.zip` bằng `zip`, và `dist/SHA256SUMS`.
- `scripts/install.sh`: thêm dòng chú thích đầu file; có `$ROOT/bin/islet` thì dùng luôn và bỏ `cargo build`, không có
  thì giữ nguyên hành vi cũ (vẫn cài từ `target/release/islet`).

### Sửa cảnh báo shellcheck

Không phải sửa chỗ nào: `shellcheck -S warning scripts/*.sh tests/extension/*.sh` đã sạch trước khi thêm file mới
(shellcheck 0.11.0 ở máy này), và hai script mới cũng sạch.

### Lệnh kiểm và kết quả

- `scripts/check.sh`: qua hết (fmt, clippy, test — 35 + 10 + 9 + 13 + 11 + 17 + 10 test và 1 doc-test đều ok, 1 test
  `real_cli_haiku` ignored theo thiết kế; glib, node, shellcheck, py_compile). Máy này có model nên 9 test fixtures chạy
  thật, không in "bỏ qua".
- `CI=true scripts/check.sh --quick`: qua.
- `scripts/package-release.sh && tar tzf … | head -40 && unzip -l …`: qua; tarball đúng bố cục trên, zip 13 mục.
- `(cd dist && sha256sum -c SHA256SUMS)`: cả hai file `OK`.
- `python3 -c "import yaml…"` cho 3 file YAML: qua.
- `git status --short`: chỉ có `scripts/install.sh` (sửa), `.github/`, `scripts/check.sh`, `scripts/package-release.sh`
  và file đề này. `dist/` không hiện vì commit `af2de93` của worker tài liệu đã thêm `/dist/` và `__pycache__/` vào
  `.gitignore`; tôi không sửa `.gitignore`.

### Danh sách file trong zip

`scripts/install-extension.sh --pack-only` và `scripts/package-release.sh` tạo danh sách giống hệt nhau (`diff` rỗng,
13 mục, cùng thứ tự nội dung khác nhau):

```
metadata.json
extension.js
stylesheet.css
lib/
lib/markdown.js
lib/daemon.js
lib/shellService.js
lib/overlay.js
lib/dbus.js
lib/actions.js
lib/effects.js
schemas/
schemas/org.gnome.shell.extensions.islet.gschema.xml
```

### Ghi chú

- Job `audio-models` được thêm bước apt `libasound2-dev libpulse-dev pkg-config`: `islet-audio` phụ thuộc `cpal`
  (pulseaudio) và `alsa-sys`, không có ba gói này thì job không build được. Đề chỉ ghi apt cho job `check`.
- Kiểm tag lệch version nằm trong `package-release.sh` (một chỗ đọc version duy nhất) thay vì lặp lại logic đọc
  `Cargo.toml` trong workflow; job vẫn lỗi rõ ràng.
- Lúc tôi chạy thử `python3 -m py_compile` tay, một file `.pyc` lọt vào commit `5e7a515` của người khác; commit
  `af2de93` đã bỏ nó khỏi repo và thêm `__pycache__/` vào `.gitignore`. `scripts/check.sh` giờ không tạo `__pycache__`
  nên không tái diễn. Tôi không sửa gì trong hai commit đó.
- Chưa chạy được trên GitHub Actions thật (không push); YAML chỉ được kiểm cú pháp bằng PyYAML.


## Review (Claude)

Nhận. Sửa hai chỗ: bước test âm thanh trong `ci.yml` thêm `shell: bash` để có `pipefail` (không thì `tee` che lỗi của
`cargo test`); job phát hành chỉ chạy khi ref là tag `v*`, vì chạy tay trên nhánh sẽ lấy tên nhánh làm version.
