//! Tìm file trong thư mục model của sherpa-onnx. Tên file khác nhau giữa các bản phát hành
//! (`encoder.int8.onnx`, `encoder-epoch-12-avg-8.int8.onnx`…), nên tìm theo tiền tố thay vì ghi cứng.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::AudioError;

/// Đường dẫn thư mục model: tuyệt đối thì giữ nguyên, không thì nằm trong `models_dir`.
pub(crate) fn model_dir(models_dir: &Path, name: &str) -> Result<PathBuf, AudioError> {
    let p = Path::new(name);
    let dir = if p.is_absolute() { p.to_path_buf() } else { models_dir.join(p) };
    if !dir.is_dir() {
        return Err(AudioError::Model(format!(
            "không thấy thư mục model {} (chạy scripts/fetch-models.sh)",
            dir.display()
        )));
    }
    Ok(dir)
}

/// Chọn file `.onnx` bắt đầu bằng `stem`. `variant` lọc theo phần tên; `prefer_int8` chọn bản lượng tử hoá nếu có.
pub(crate) fn pick_onnx(
    dir: &Path,
    stem: &str,
    variant: Option<&str>,
    prefer_int8: bool,
) -> Result<PathBuf, AudioError> {
    let mut cands: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| AudioError::io(dir, e))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            name.starts_with(stem)
                && name.ends_with(".onnx")
                && variant.is_none_or(|v| name.contains(v))
        })
        .collect();
    cands.sort();
    let is_int8 = |p: &PathBuf| p.to_string_lossy().contains(".int8.");
    let chosen = cands
        .iter()
        .find(|p| is_int8(p) == prefer_int8)
        .or_else(|| cands.first())
        .cloned();
    chosen.ok_or_else(|| {
        AudioError::Model(format!("không thấy {stem}*.onnx trong {}", dir.display()))
    })
}

/// File phải có trong thư mục model.
pub(crate) fn require(dir: &Path, name: &str) -> Result<PathBuf, AudioError> {
    let p = dir.join(name);
    if p.is_file() {
        Ok(p)
    } else {
        Err(AudioError::Model(format!("thiếu {}", p.display())))
    }
}

/// Tập token của model (cột đầu `tokens.txt`).
pub(crate) fn token_set(tokens_txt: &Path) -> Result<HashSet<String>, AudioError> {
    let text = std::fs::read_to_string(tokens_txt).map_err(|e| AudioError::io(tokens_txt, e))?;
    Ok(text
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .map(str::to_owned)
        .collect())
}

pub(crate) fn path_str(p: &Path) -> Option<String> {
    Some(p.to_string_lossy().into_owned())
}

/// Bật log chi tiết của sherpa-onnx khi đặt biến môi trường `ISLET_SHERPA_DEBUG`.
pub(crate) fn sherpa_debug() -> bool {
    std::env::var_os("ISLET_SHERPA_DEBUG").is_some()
}
