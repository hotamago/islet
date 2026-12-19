# Đóng góp cho Islet

Cảm ơn bạn muốn giúp. Dự án nhỏ, mọi đóng góp đều được xem.

## Cách đóng góp

- **Báo lỗi:** mở issue theo mẫu "Báo lỗi". Kèm phiên bản, GNOME Shell, bản phân phối, đầu ra `islet doctor` và log.
- **Thêm câu lệnh tiếng Việt:** việc nhẹ nhất, không cần sửa Rust. Xem mục "Thêm lệnh lớp 1".
- **Sửa code:** mở issue trước với thay đổi lớn để bàn hướng làm.
- **Lỗ hổng bảo mật:** không mở issue công khai, xem `SECURITY.md`.

## Quy trình PR

1. Fork repo, tạo nhánh từ `main`: `git switch -c them-lenh-am-luong`.
2. Sửa, chạy `scripts/check.sh` cho qua.
3. Commit message tiếng Việt hoặc tiếng Anh, ngắn, thể mệnh lệnh: "Thêm câu tắt tiếng", "Fix wake word threshold".
4. Mở PR vào `main`, điền mẫu PR.
5. Một PR một việc. PR trộn nhiều thay đổi không liên quan sẽ bị yêu cầu tách.

## Thêm lệnh lớp 1

1. Thêm câu vào file hợp chủ đề trong `data/intents/vi/*.yaml`. Nghĩ nhiều cách nói: có/không lời nhờ, từ đồng nghĩa, cách ASR nghe tên tiếng Anh.
2. Thêm hành động cùng tên intent vào `data/actions.yaml`. Dùng `exec` khi có lệnh sẵn trên máy, `shell` khi chỉ GNOME Shell làm được.
3. Thêm ca vào `crates/islet-nlu/tests/library.rs`: `MATCHES` cho câu nên khớp, `UNMATCHED` cho câu phải rơi xuống lớp 2. Câu gần giống nhưng không phải lệnh phải nằm trong `UNMATCHED`.
4. Chạy `cargo test -p islet-nlu` và `scripts/check.sh`.

Cú pháp mẫu câu, cách chấm điểm, danh sách hành động: `docs/intents.md`.

## Quy tắc

- Đổi hợp đồng D-Bus, trạng thái hay định dạng YAML thì sửa `docs/design.md` trong cùng PR.
- Extension không được chặn luồng chính của shell: không gọi đồng bộ ra ngoài, không đọc file lớn trong luồng chính, lỗi phải bắt và log.
- Không ghi lời người dùng nói vào log ở mức `info`. Chỉ `debug`.
- Commit không ghi attribution AI.
- Dựng, chạy thử, test: `docs/development.md`.
