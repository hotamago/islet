use std::path::PathBuf;

/// Lỗi của client Claude.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Không tìm thấy chương trình `claude`.
    #[error("không tìm thấy chương trình claude ({0})")]
    ProgramNotFound(PathBuf),

    /// Không chạy được tiến trình.
    #[error("không chạy được claude: {0}")]
    Spawn(#[source] std::io::Error),

    /// `--resume` một phiên không còn (CLI báo `resume_target_not_found`).
    #[error("không có phiên {0}")]
    SessionNotFound(String),

    /// `--session-id` trùng một phiên đã có.
    #[error("phiên {0} đã tồn tại")]
    SessionExists(String),

    /// Tiến trình chết hoặc báo lỗi trước khi bắt tay xong. Kèm phần cuối stderr.
    #[error("claude không khởi động được: {0}")]
    Startup(String),

    /// Quá thời gian chờ bắt tay `initialize`.
    #[error("claude không trả lời initialize sau {0} ms")]
    StartupTimeout(u64),

    /// Đang có một lượt chạy; phải ngắt trước khi gửi câu mới.
    #[error("đang có một lượt Claude chạy")]
    Busy,

    /// Không có lần xin quyền nào mang id này (đã trả lời, đã bị CLI rút lại, hoặc sai id).
    #[error("không có yêu cầu quyền {0}")]
    UnknownRequest(String),

    /// Ghi vào stdin của tiến trình thất bại.
    #[error("ghi vào claude thất bại: {0}")]
    Io(#[from] std::io::Error),

    /// Client đã đóng.
    #[error("client Claude đã đóng")]
    Closed,
}
