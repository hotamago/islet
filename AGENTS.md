# Islet: hướng dẫn cho agent

Trợ lý giọng nói kiểu "dynamic island" cho GNOME 50 Wayland: daemon Rust và extension GNOME Shell nói chuyện qua
D-Bus. Đọc `docs/design.md` trước khi sửa: nó là hợp đồng giữa các phần (trạng thái, D-Bus, định dạng YAML).

## Bố cục

| Đường dẫn | Là gì |
|---|---|
| `crates/islet-nlu` | Khớp câu mẫu (cú pháp hassil) và chuẩn hoá tiếng Việt. Thuần Rust, không I/O ngoài đọc file |
| `crates/islet-audio` | Thu âm, KWS, VAD, ASR, đọc thành tiếng qua sherpa-onnx; âm vị qua libespeak-ng |
| `crates/islet-claude` | Giữ tiến trình `claude` stream-json, ghim phiên |
| `crates/islet-acp` | Client Agent Client Protocol: giữ tiến trình `omp acp`, `agy acp` hoặc agent ACP khác |
| `crates/islet` | Binary `islet`: daemon (`islet run`) và CLI điều khiển |
| `extension/` | Extension GNOME Shell `islet@hotamago.github.io`: giao diện, hành động trong shell và cửa sổ cài đặt (`prefs.js`, `prefs/`) |
| `data/` | Thư viện câu `intents/vi`, `actions.yaml`, cấu hình mẫu |
| `packaging/` | Unit systemd --user, module khử vọng PipeWire |
| `scripts/` | Tải model, cài đặt, chạy thử |
| `docs/` | Thiết kế và hướng dẫn |

## Lệnh hay dùng

```sh
cargo test --workspace                    # test mọi crate
cargo run -p islet -- nlu "chụp màn hình" # thử khớp câu, không cần micro
scripts/fetch-models.sh                   # tải model về /data/ai/islet/models
scripts/install.sh                        # build release, cài binary, unit systemd --user và extension
journalctl --user -u islet -f             # xem log daemon
```

## Giao việc cho worker

Việc dễ và trung bình (thêm câu mẫu và ca test, tài liệu, script nhỏ, code theo phần đã chia) giao cho worker omp v-llm,
tối đa 2–3 worker cùng lúc. Gọi thẳng CLI `omp -p --cwd <repo>` chạy nền, không qua Orca orchestration. Lệnh đầy đủ ở
`~/work/personal/docs/workers.md`. Mỗi việc một file đề trong `docs/tasks/`, chép từ `docs/tasks/TEMPLATE.md`.
Worker đọc file này và file đề, chỉ sửa các file đề cho phép, chạy lệnh kiểm, ghi mục "Báo cáo" trong file đề, không
commit. Claude review diff, chạy lại test, sửa rồi mới commit.

## Quy tắc

- **Đổi hợp đồng thì sửa `docs/design.md` cùng lúc** (D-Bus, trạng thái, YAML). Interface D-Bus có số phiên bản; đổi
  không tương thích thì thêm interface mới.
- **Thêm lệnh lớp 1:** thêm câu vào `data/intents/vi/*.yaml` và hành động vào `data/actions.yaml`, thêm ca test khớp câu
  trong `crates/islet-nlu/tests`. Chỉ sửa Rust khi cần loại hành động mới.
- **Extension không chặn shell:** không gọi đồng bộ ra ngoài, không đọc file lớn trong luồng chính. Lỗi trong extension
  phải bắt và log, không để văng ra làm hỏng shell.
- **Thử extension** trong `~/work/personal/tools/gnome-headless-test` trước khi bật trong phiên thật.
- **Không ghi chữ người dùng nói vào log ở mức info.** Không in token, mật khẩu.
- **Test không phát tiếng ra loa thật:** thử giọng đọc bằng `islet speak --out`, ví dụ `speak --asr`, hoặc một sink
  null của PipeWire.
- Commit không ghi attribution AI.
