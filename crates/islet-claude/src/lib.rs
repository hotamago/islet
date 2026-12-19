//! Lớp 2 của Islet: giữ một tiến trình Claude Code chạy liên tục ở chế độ stream-json.
//!
//! - [`Client::open`] mở tiến trình `claude -p --input-format stream-json …` cho một phiên ([`SessionRef`]),
//!   bằng `--resume` hoặc `--session-id` ([`OpenMode`]), và bắt tay `initialize`.
//! - [`Client::send`] gửi một câu; kết quả chảy về qua kênh [`Event`]: chữ từng phần, tool đang dùng, xin quyền,
//!   kết thúc lượt.
//! - [`Client::respond`] trả lời một lần xin quyền, [`Client::interrupt`] ngắt lượt đang chạy
//!   (quá `interrupt_timeout` thì giết tiến trình; lần gửi sau tự mở lại bằng `--resume`).
//! - Module [`session`] tìm file phiên trong `~/.claude/projects` và các tiến trình Claude khác đang giữ phiên.
//!
//! Giao thức đã kiểm trên Claude Code 2.1.352, ghi trong `docs/claude.md`.

mod client;
mod config;
mod error;
mod protocol;
pub mod session;
mod summary;

pub use client::{Client, Decision, Event, SessionInfo, TurnOutcome, TurnSummary};
pub use config::{ClaudeConfig, expand_tilde};
pub use error::Error;
pub use session::{OpenMode, SessionRef, SessionSummary, list_sessions};
pub use summary::summarize_tool;
