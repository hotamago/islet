# Bảo mật

## Báo lỗ hổng

Báo riêng qua GitHub Security Advisories: https://github.com/hotamago/islet/security/advisories/new

Không mở issue công khai cho lỗ hổng. Chúng tôi xem báo cáo, sửa rồi công bố advisory khi có bản vá.

## Phạm vi đáng chú ý

- **Lệnh `exec` trong `actions.yaml`:** chạy argv trên máy, không qua shell. File người dùng `~/.config/islet/actions.yaml` ghi đè được hành động.
- **Quyền tool của Claude:** lớp 2 chạy Claude Code với `permission_mode` cấu hình được. Mặc định mọi tool cần quyền đều hỏi qua hòn đảo.
- **D-Bus phiên người dùng:** daemon và extension nói chuyện trên bus phiên. Extension chỉ nhận lệnh từ tiến trình đang giữ tên `io.github.hotamago.Islet`.
- **Dữ liệu giọng nói:** âm thanh xử lý cục bộ, không gửi đi. Chỉ câu rơi xuống lớp 2 mới được gửi cho Claude.

## Bản hỗ trợ

Chỉ bản mới nhất. Lỗ hổng được sửa trong bản mới, không backport.
