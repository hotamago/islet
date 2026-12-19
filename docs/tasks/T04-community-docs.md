# T04: Tài liệu cho người dùng và người đóng góp

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Repo vừa public ở `github.com/hotamago/islet`. Thêm bộ tài liệu chuẩn của một dự án mã nguồn mở để người ngoài cài,
báo lỗi và đóng góp được. Viết tiếng Việt như phần còn lại của repo, có dấu đầy đủ. Văn phong theo `README.md` và
`docs/design.md`: câu ngắn, mỗi câu một ý, không dùng dấu gạch ngang dài (—).

## Đọc trước

- `README.md`, `AGENTS.md`, `docs/design.md`, `docs/intents.md`, `docs/audio.md`, `docs/claude.md`, `docs/extension.md`
- `LICENSE` (MIT), `Cargo.toml`, `scripts/` (tên script và dòng chú thích đầu file), `tests/extension/run-headless.sh`
- `git log --oneline` (để viết CHANGELOG)

## Được sửa

- `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, `CHANGELOG.md` (đều mới, ở gốc repo)
- `docs/development.md` (mới)
- `.github/ISSUE_TEMPLATE/bug_report.yml`, `.github/ISSUE_TEMPLATE/feature_request.yml`,
  `.github/ISSUE_TEMPLATE/new_command.yml`, `.github/ISSUE_TEMPLATE/config.yml`, `.github/pull_request_template.md` (mới)
- `README.md`: chỉ (a) thêm một dòng badge CI ngay dưới tiêu đề:
  `[![CI](https://github.com/hotamago/islet/actions/workflows/ci.yml/badge.svg)](https://github.com/hotamago/islet/actions/workflows/ci.yml)`,
  (b) thêm hàng cho các file mới vào bảng ở mục "Tài liệu", (c) thêm mục ngắn "Đóng góp" trỏ tới `CONTRIBUTING.md`
  ngay trước mục "Giấy phép". Không sửa phần khác của README.

## Không được sửa

- Mọi file khác. Đặc biệt: mã nguồn, `data/`, `extension/`, `scripts/`, `.github/workflows/` (worker khác đang viết),
  các file trong `docs/` đã có.
- Không commit, không push, không cài gì.

## Việc cần làm

1. `docs/development.md`: dựng từ mã nguồn trên Ubuntu/Debian (gói apt cần: `libasound2-dev libpulse-dev pkg-config`,
   Rust stable, `python3`, `glib-compile-schemas`; build script của sherpa-onnx tự tải thư viện dựng sẵn khi build lần
   đầu nên cần mạng); tải model (`scripts/fetch-models.sh`, biến `ISLET_MODELS`); chạy daemon thử không cài
   (`cargo run -p islet -- run --no-claude`, `islet say`, `islet nlu`, `--wav`: lấy đúng cờ từ `crates/islet/src/main.rs`);
   bố cục crate; cách chạy test, kể cả test cần model tự bỏ qua; thử extension trong GNOME Shell ẩn
   (`tests/extension/run-headless.sh`, biến `GNOME_HEADLESS_TEST` trỏ tới công cụ chạy shell ẩn: ghi rằng công cụ này
   chưa nằm trong repo); lệnh kiểm gộp `scripts/check.sh` (worker khác đang viết; nó chạy fmt, clippy `-D warnings`,
   test, schema, cú pháp JS, shellcheck, py_compile; cờ `--quick` bỏ clippy và test); phát hành: sửa version trong
   `Cargo.toml`, cập nhật `CHANGELOG.md`, đẩy tag `vX.Y.Z`, workflow `release.yml` tạo GitHub Release.
2. `CONTRIBUTING.md`: đóng góp cách nào (báo lỗi, thêm câu lệnh tiếng Việt, sửa code); quy trình PR (fork, nhánh,
   `scripts/check.sh` phải qua, một PR một việc, commit message tiếng Việt hoặc tiếng Anh, ngắn, thể mệnh lệnh);
   mục riêng "Thêm lệnh lớp 1" tóm tắt từ `AGENTS.md` và `docs/intents.md` (thêm câu vào `data/intents/vi/*.yaml`,
   hành động vào `data/actions.yaml`, ca test vào `crates/islet-nlu/tests/library.rs`, cả ca phải rơi xuống lớp 2);
   quy tắc: đổi hợp đồng D-Bus/trạng thái/YAML thì sửa `docs/design.md` cùng PR; extension không được chặn luồng chính
   của shell; không ghi lời người dùng nói vào log mức info; trỏ tới `docs/development.md`.
3. `SECURITY.md`: báo lỗ hổng riêng qua GitHub Security Advisories (`https://github.com/hotamago/islet/security/advisories/new`),
   không mở issue công khai. Phạm vi đáng chú ý: lệnh `exec` trong `actions.yaml`, quyền tool của Claude, D-Bus phiên
   người dùng, dữ liệu giọng nói (xử lý cục bộ, không gửi đi trừ câu rơi xuống lớp 2 gửi cho Claude). Chỉ hỗ trợ bản
   mới nhất.
4. `CODE_OF_CONDUCT.md`: dùng Contributor Covenant 2.1, viết bản tóm tắt tiếng Việt ngắn và dẫn link bản đầy đủ
   `https://www.contributor-covenant.org/version/2/1/code_of_conduct/`; liên hệ qua Security Advisories hoặc issue.
5. `CHANGELOG.md`: theo Keep a Changelog. Mục `[Unreleased]` không có gì, mục `[0.1.0]` (lấy version thật trong
   `Cargo.toml`) tóm tắt tính năng hiện có theo nhóm, viết từ `git log` và README, không bịa tính năng.
6. Mẫu issue dạng form YAML của GitHub: báo lỗi (phiên bản, GNOME Shell, bản phân phối, `islet doctor` dán vào,
   log `journalctl --user -u islet`, các bước tái hiện; nhắc xoá thông tin riêng trước khi dán); đề xuất tính năng;
   "lệnh mới" (câu nói mẫu, hành động mong muốn, câu không được bắt nhầm). `config.yml`: tắt issue trống, link tới
   Security Advisories. PR template: mô tả, việc đã kiểm (`scripts/check.sh`), checklist hợp đồng và tài liệu.

## Kiểm

```sh
python3 -c "import yaml,sys; [yaml.safe_load(open(f)) for f in sys.argv[1:]]" .github/ISSUE_TEMPLATE/*.yml
/usr/bin/grep -rn "—" CONTRIBUTING.md SECURITY.md CODE_OF_CONDUCT.md CHANGELOG.md docs/development.md .github/ || echo "không có gạch dài"
git status --short
```

## Xong khi

- [ ] Mọi đường dẫn, lệnh, cờ nhắc tới trong tài liệu có thật trong repo (đã kiểm bằng `ls`/`grep`)
- [ ] Mọi lệnh ở mục Kiểm chạy qua, không có dấu gạch dài
- [ ] `git status` chỉ có file trong mục Được sửa
- [ ] Đã ghi mục Báo cáo bên dưới

## Báo cáo

Đã sửa:

- Mới: `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, `CHANGELOG.md`, `docs/development.md`,
  `.github/ISSUE_TEMPLATE/bug_report.yml`, `.github/ISSUE_TEMPLATE/feature_request.yml`,
  `.github/ISSUE_TEMPLATE/new_command.yml`, `.github/ISSUE_TEMPLATE/config.yml`, `.github/pull_request_template.md`.
- `README.md`: thêm badge CI ngay dưới tiêu đề, 5 hàng mới trong bảng "Tài liệu", mục "Đóng góp" trước "Giấy phép".
  Không sửa phần khác.
- `CHANGELOG.md`: mục `[Unreleased]` trống, mục `[0.1.0] - 2026-12-19` (version trong `Cargo.toml`) tóm tắt tính năng
  hiện có theo nhóm, viết từ `git log` và README.

Kiểm (chạy sau lần sửa cuối):

- `python3 -c "import yaml,sys; ..." .github/ISSUE_TEMPLATE/*.yml`: qua, cả 4 file đọc được.
- `/usr/bin/grep -rn "—" CONTRIBUTING.md SECURITY.md CODE_OF_CONDUCT.md CHANGELOG.md docs/development.md .github/`:
  không có gạch dài.
- `git status --short`: chỉ có file trong mục Được sửa, cộng thay đổi của worker T03 đang chạy cùng
  (`M scripts/install.sh`, `?? scripts/check.sh`, `?? scripts/package-release.sh`,
  `D crates/islet-claude/tests/__pycache__/fake_claude.cpython-314.pyc`) và hai file đề T03/T04.

Đã đối chiếu bằng `ls`/`grep`: mọi đường dẫn, lệnh, cờ nhắc tới trong tài liệu có thật trong repo. `scripts/check.sh` và
`.github/workflows/release.yml` do worker T03 viết; lúc tôi viết tài liệu chúng chưa có, cuối buổi đã xuất hiện và tôi
đọc lại cả hai để mô tả đúng: `check.sh` có `--quick` bỏ clippy và test; `release.yml` chạy khi tag `v*` và tạo GitHub
Release.

Nghi ngờ: không. Công cụ chạy GNOME Shell ẩn nằm ngoài repo, tài liệu đã ghi rõ như đề yêu cầu.
