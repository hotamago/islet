//! Các lần ghi mẫu giọng cho từ đánh thức theo giọng: file wav 16 kHz mono trong thư mục cạnh cơ sở dữ liệu
//! (`~/.local/share/islet/voice/`), thư mục 0700, file 0600. Giữ nguyên âm thanh chứ không chỉ đặc trưng, để đổi
//! thuật toán sau này không phải ghi lại.

use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Các file mẫu, xếp theo tên. Thư mục chưa có thì rỗng.
pub fn sample_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "wav"))
        .collect();
    files.sort();
    files
}

/// Thay toàn bộ mẫu cũ bằng `clips`: ghi vào thư mục tạm cạnh đó rồi đổi tên, lỗi giữa chừng thì mẫu cũ còn nguyên.
pub fn save(dir: &Path, clips: &[Vec<f32>]) -> Result<Vec<PathBuf>> {
    let parent = dir.parent().context("thư mục mẫu giọng không có thư mục cha")?;
    fs::create_dir_all(parent).with_context(|| format!("tạo {}", parent.display()))?;
    let name = dir.file_name().context("tên thư mục mẫu giọng")?.to_string_lossy().into_owned();
    let tmp = parent.join(format!(".{name}.new"));
    let old = parent.join(format!(".{name}.old"));
    let _ = fs::remove_dir_all(&tmp);
    let _ = fs::remove_dir_all(&old);
    fs::DirBuilder::new().mode(0o700).create(&tmp).with_context(|| format!("tạo {}", tmp.display()))?;
    for (i, clip) in clips.iter().enumerate() {
        let path = tmp.join(format!("sample-{}.wav", i + 1));
        islet_audio::write_wav(&path, clip, islet_audio::SAMPLE_RATE)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    }
    if dir.exists() {
        fs::rename(dir, &old).with_context(|| format!("đổi tên {}", dir.display()))?;
    }
    if let Err(e) = fs::rename(&tmp, dir) {
        let _ = fs::rename(&old, dir);
        return Err(e).with_context(|| format!("đổi tên {}", tmp.display()));
    }
    let _ = fs::remove_dir_all(&old);
    Ok(sample_files(dir))
}

/// Xoá mọi mẫu.
pub fn delete(dir: &Path) -> Result<()> {
    match fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("xoá {}", dir.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "islet-voice-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn save_replaces_and_restricts_permissions() {
        let root = temp_dir();
        let dir = root.join("voice");
        assert!(sample_files(&dir).is_empty());
        let clip = vec![0.1f32; 8000];
        let files = save(&dir, &[clip.clone(), clip.clone(), clip.clone()]).unwrap();
        assert_eq!(files.len(), 3);
        assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(&files[0]).unwrap().permissions().mode() & 0o777, 0o600);
        let back = islet_audio::read_wav(&files[0]).unwrap();
        assert_eq!(back.len(), clip.len());
        let files = save(&dir, &[clip.clone(), clip]).unwrap();
        assert_eq!(files.len(), 2, "lần ghi mới thay hết mẫu cũ");
        assert!(!root.join(".voice.old").exists() && !root.join(".voice.new").exists());
        delete(&dir).unwrap();
        assert!(sample_files(&dir).is_empty());
        delete(&dir).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }
}
