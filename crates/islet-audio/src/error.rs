use std::path::{Path, PathBuf};

/// Lỗi của lớp âm thanh.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("không đọc được {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// Thiếu file model hoặc model không nạp được. Thường là chưa chạy `scripts/fetch-models.sh`.
    #[error("model: {0}")]
    Model(String),
    /// Từ khoá đánh thức không tách được thành token của model KWS.
    #[error("từ khoá \"{phrase}\": {reason}")]
    Keyword { phrase: String, reason: String },
    /// Không mở được micro hoặc luồng thu bị ngắt.
    #[error("thiết bị thu âm: {0}")]
    Input(String),
    /// Không mở được loa để đọc thành tiếng.
    #[error("thiết bị phát âm: {0}")]
    Output(String),
    #[error("cấu hình: {0}")]
    Config(String),
}

impl AudioError {
    pub(crate) fn io(path: &Path, source: std::io::Error) -> Self {
        Self::Io { path: path.to_path_buf(), source }
    }
}
