//! `islet-acp`: client Agent Client Protocol (ACP) cho lớp 2 của Islet.
//!
//! - [`Client::open`] chạy một tiến trình agent ACP (`omp acp`, `agy acp`…) cho một phiên, bắt tay
//!   `initialize` rồi `session/new`, `session/resume` hoặc `session/load`.
//! - [`Client::prompt`] gửi một câu; chữ, suy nghĩ, tool và câu xin quyền chảy về qua kênh [`Event`].
//! - [`Client::respond`] trả lời một lần xin quyền, [`Client::cancel`] huỷ lượt đang chạy.
//! - [`Client::set_option`] đổi model hay mức suy nghĩ theo `category` của `configOptions`.
//!
//! Giao thức đã kiểm trên omp 19.8 và agy 1.6, ghi trong `docs/design.md` mục "Lớp 2: chọn agent".

mod client;
mod error;
mod protocol;

pub use client::{AcpConfig, Client, ConfigOption, Event, OpenMode, SessionInfo, SessionSummary, StopReason};
pub use error::Error;

#[doc(hidden)]
pub mod convert {
    //! Chuyển kiểu của crate schema sang kiểu công khai của crate này (dùng cho test fixture).

    pub use crate::protocol::{config_option, session_summary};
}
