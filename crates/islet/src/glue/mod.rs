//! Nối các crate islet-nlu, islet-audio, islet-claude vào các cổng của lõi.
//! Bản tạm cho âm thanh: cổng rỗng, thay bằng bản thật khi islet-audio xong.

pub mod claude;
pub mod nlu;

pub use nlu::{Nlu, load_actions, load_nlu, watch_shell_apps};

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use tokio::sync::mpsc::UnboundedSender;

use crate::actions::Actions;
use crate::config::Config;
use crate::core::{AudioMode, AudioPort, ClaudePort, Input};
use crate::store::Store;

struct NoAudio;
impl AudioPort for NoAudio {
    fn set_mode(&mut self, _mode: AudioMode) {}
}

pub fn no_audio() -> Box<dyn AudioPort> {
    Box::new(NoAudio)
}

pub fn start_audio(
    _cfg: &Config,
    _wav: Option<PathBuf>,
    _actions: &Actions,
    _nlu: &Arc<Nlu>,
    _inputs: UnboundedSender<Input>,
) -> Result<Box<dyn AudioPort>> {
    Ok(no_audio())
}

struct NoClaude;
impl ClaudePort for NoClaude {
    fn available(&self) -> bool {
        false
    }
    fn send(&mut self, _text: String) {}
    fn respond(&mut self, _id: String, _allow: bool) {}
    fn interrupt(&mut self) {}
}

pub fn no_claude() -> Box<dyn ClaudePort> {
    Box::new(NoClaude)
}

pub fn start_claude(cfg: &Config, store: &Arc<Store>, inputs: UnboundedSender<Input>) -> Box<dyn ClaudePort> {
    claude::start(cfg, store, inputs)
}

pub async fn doctor(_cfg: &Config) -> Result<()> {
    Ok(())
}
