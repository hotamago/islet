/// Lỗi của client ACP.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Không chạy được tiến trình agent.
    #[error("không chạy được agent ACP: {0}")]
    Spawn(#[source] std::io::Error),

    /// Agent chết hoặc báo lỗi trước khi mở phiên xong. Kèm phần cuối stderr.
    #[error("agent ACP không khởi động được: {0}")]
    Startup(String),

    /// Đang có một lượt chạy; phải huỷ trước khi gửi câu mới.
    #[error("đang có một lượt chạy")]
    Busy,

    /// Không có lựa chọn cấu hình mang category này, hoặc giá trị không nằm trong danh sách.
    #[error("lựa chọn cấu hình không hợp lệ: {0}")]
    InvalidOption(String),

    /// Không có lần xin quyền nào mang id này (đã trả lời, đã bị huỷ, hoặc sai id).
    #[error("không có yêu cầu quyền {0}")]
    UnknownRequest(String),

    /// Agent trả lỗi JSON-RPC cho một request.
    #[error("agent ACP trả lỗi {code}: {message}")]
    Rpc { code: i64, message: String },

    /// Phản hồi không đúng kiểu của giao thức.
    #[error("giao thức ACP sai: {0}")]
    Protocol(String),

    /// Quá hạn chờ phản hồi một request.
    #[error("agent ACP không trả lời sau {0} ms")]
    Timeout(u64),

    /// Ghi vào stdin của tiến trình thất bại.
    #[error("ghi vào agent ACP thất bại: {0}")]
    Io(#[from] std::io::Error),

    /// Client đã đóng.
    #[error("client ACP đã đóng")]
    Closed,
}
