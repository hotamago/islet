//! Phiên Claude Code trên đĩa: tìm file phiên, đọc cwd đã ghi, và các tiến trình khác đang giữ phiên.
//!
//! Claude Code lưu mỗi phiên ở `~/.claude/projects/<tên thư mục>/<id>.jsonl`. Tên thư mục là cwd, mọi đơn vị
//! UTF-16 không phải `[A-Za-z0-9]` đổi thành `-`. Tên dài quá 200 ký tự thì cắt ở 200 và nối `-<băm>`; thuật toán
//! băm không công khai, nên khi đó tìm theo tiền tố.
//! Mỗi tiến trình Claude đang chạy ghi `~/.claude/sessions/<pid>.json` (có `sessionId`, `cwd`, `procStart`);
//! file của tiến trình đã chết có thể còn sót, nên phải kiểm pid còn sống.

use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Độ dài tối đa của tên thư mục dự án trước khi Claude Code cắt và nối mã băm.
const MAX_DIR_NAME: usize = 200;

/// Một phiên Claude: id và thư mục làm việc. cwd quyết định tool chạy ở đâu và CLAUDE.md nào được nạp; file phiên
/// nằm trong thư mục dự án của cwd lúc tạo (CLI 2.1.352 vẫn resume được từ cwd khác, xem `docs/claude.md`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRef {
    pub id: String,
    pub cwd: PathBuf,
}

impl SessionRef {
    pub fn new(id: impl Into<String>, cwd: impl Into<PathBuf>) -> Self {
        Self { id: id.into(), cwd: cwd.into() }
    }

    /// Phiên mới với UUID ngẫu nhiên.
    pub fn generate(cwd: impl Into<PathBuf>) -> Self {
        Self::new(uuid::Uuid::new_v4().to_string(), cwd)
    }
}

/// Cách mở tiến trình cho một phiên.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    /// `--resume <id>`: phiên phải có sẵn.
    Resume,
    /// `--session-id <id>`: tạo phiên mới mang id này.
    Create,
    /// Có file phiên thì resume, không thì tạo.
    Auto,
}

/// Tên thư mục dự án Claude Code đặt cho `cwd` (phần trước khi cắt, nếu dài).
pub fn project_dir_name(cwd: &Path) -> String {
    let s = cwd.to_string_lossy();
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else {
            // Claude Code thay theo đơn vị UTF-16: ký tự ngoài BMP thành hai dấu "-".
            for _ in 0..c.len_utf16() {
                out.push('-');
            }
        }
    }
    out
}

/// Thư mục dự án của `cwd` trong `projects_dir`, nếu có.
pub fn project_dir(projects_dir: &Path, cwd: &Path) -> Option<PathBuf> {
    let name = project_dir_name(cwd);
    if name.len() <= MAX_DIR_NAME {
        let dir = projects_dir.join(&name);
        return dir.is_dir().then_some(dir);
    }
    let prefix = format!("{}-", &name[..MAX_DIR_NAME]);
    fs::read_dir(projects_dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_dir() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&prefix)))
}

/// File phiên `<id>.jsonl` của `session` trong đúng thư mục dự án của cwd.
pub fn session_file(projects_dir: &Path, session: &SessionRef) -> Option<PathBuf> {
    if !is_session_id(&session.id) {
        return None;
    }
    let file = project_dir(projects_dir, &session.cwd)?.join(format!("{}.jsonl", session.id));
    file.is_file().then_some(file)
}

/// Phiên còn resume được: có file trong đúng thư mục dự án của cwd.
pub fn session_exists(projects_dir: &Path, session: &SessionRef) -> bool {
    session_file(projects_dir, session).is_some()
}

/// Phiên có file ở bất kỳ thư mục dự án nào (thử đúng thư mục của cwd trước). Dùng để chọn `--resume` hay
/// `--session-id`: CLI tìm phiên theo id ở mọi thư mục, và báo "already in use" nếu tạo trùng id.
pub fn session_known(projects_dir: &Path, session: &SessionRef) -> bool {
    session_exists(projects_dir, session) || find_session(projects_dir, &session.id).is_some()
}

/// Kết quả tìm một phiên theo id ở mọi thư mục dự án.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundSession {
    pub file: PathBuf,
    /// cwd ghi trong file phiên (bản ghi đầu tiên có trường `cwd`).
    pub cwd: Option<PathBuf>,
}

/// Tìm phiên theo id ở mọi thư mục dự án, đọc cwd đã ghi. Dùng khi ghim một phiên mà không biết cwd.
pub fn find_session(projects_dir: &Path, id: &str) -> Option<FoundSession> {
    if !is_session_id(id) {
        return None;
    }
    let name = format!("{id}.jsonl");
    let file = fs::read_dir(projects_dir).ok()?.flatten().map(|e| e.path().join(&name)).find(|p| p.is_file())?;
    let cwd = read_session_cwd(&file);
    Some(FoundSession { file, cwd })
}

/// Đọc trường `cwd` đầu tiên trong một file phiên (chỉ đọc tối đa 200 dòng đầu).
pub fn read_session_cwd(file: &Path) -> Option<PathBuf> {
    let reader = BufReader::new(fs::File::open(file).ok()?);
    for line in reader.lines().take(200) {
        let Ok(line) = line else { break };
        if !line.contains("\"cwd\"") {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line)
            && let Some(cwd) = v.get("cwd").and_then(|c| c.as_str())
        {
            return Some(PathBuf::from(cwd));
        }
    }
    None
}

/// Một tiến trình Claude Code khác đang giữ phiên.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    pub pid: u32,
    /// `interactive`… theo file đăng ký.
    pub kind: Option<String>,
    /// `cli` (terminal), `sdk-cli` (chạy qua stream-json)…
    pub entrypoint: Option<String>,
}

#[derive(Deserialize)]
struct Registration {
    pid: u32,
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    #[serde(rename = "procStart")]
    proc_start: Option<String>,
    kind: Option<String>,
    entrypoint: Option<String>,
}

/// Các tiến trình Claude Code còn sống đang mở phiên `id`, trừ những pid trong `exclude`.
///
/// Hai tiến trình cùng ghi một phiên thì lịch sử rẽ nhánh: mỗi bên chỉ thấy lượt của mình, lần resume sau chỉ theo
/// một nhánh. Daemon dùng hàm này để cảnh báo trước khi gửi.
pub fn session_holders(sessions_dir: &Path, id: &str, exclude: &[u32]) -> Vec<Holder> {
    let Ok(entries) = fs::read_dir(sessions_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for path in entries.flatten().map(|e| e.path()) {
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(reg) = serde_json::from_str::<Registration>(&text) else {
            continue;
        };
        if reg.session_id.as_deref() != Some(id) || exclude.contains(&reg.pid) {
            continue;
        }
        if !pid_alive(reg.pid, reg.proc_start.as_deref()) {
            continue;
        }
        out.push(Holder { pid: reg.pid, kind: reg.kind, entrypoint: reg.entrypoint });
    }
    out.sort_by_key(|h| h.pid);
    out
}

/// pid còn sống và (nếu biết) đúng là tiến trình đã đăng ký: so thời điểm khởi động trong `/proc/<pid>/stat`.
fn pid_alive(pid: u32, proc_start: Option<&str>) -> bool {
    let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let Some(expected) = proc_start.filter(|s| s.chars().all(|c| c.is_ascii_digit())) else {
        return true;
    };
    // Trường 22 (starttime); tên lệnh ở trường 2 nằm trong ngoặc và có thể chứa khoảng trắng.
    let after_comm = stat.rsplit_once(')').map(|(_, rest)| rest).unwrap_or("");
    after_comm.split_whitespace().nth(19) == Some(expected)
}

/// id phiên hợp lệ: chỉ chữ số hex và `-` (UUID). Chặn id lạ thành đường dẫn.
pub fn is_session_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// Đọc tối đa chừng này byte cuối file phiên để tìm tin nhắn cuối.
const TAIL_BYTES: u64 = 1 << 20;

/// File phiên của `session`: đúng thư mục dự án của cwd trước, không có thì tìm ở mọi thư mục.
pub fn locate_session_file(projects_dir: &Path, session: &SessionRef) -> Option<PathBuf> {
    session_file(projects_dir, session).or_else(|| find_session(projects_dir, &session.id).map(|f| f.file))
}

/// `uuid` của tin nhắn cuối (`user` hoặc `assistant`) trong file phiên. Giá trị này đổi nghĩa là phiên vừa có thêm
/// lượt; nếu lượt đó không phải của tiến trình mình thì lịch sử tiến trình mình đang giữ đã cũ.
pub fn last_message_uuid(file: &Path) -> Option<String> {
    let mut f = fs::File::open(file).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(TAIL_BYTES))).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    // Dòng đầu có thể bị cắt giữa chừng: không parse được thì bỏ qua.
    text.lines().rev().find_map(|line| {
        if !line.contains("\"uuid\"") {
            return None;
        }
        let v: serde_json::Value = serde_json::from_str(line).ok()?;
        match v.get("type")?.as_str()? {
            "user" | "assistant" => v.get("uuid")?.as_str().map(str::to_owned),
            _ => None,
        }
    })
}

/// Một phiên trong `~/.claude/projects`, để cửa sổ cài đặt chọn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSummary {
    pub id: String,
    pub title: String,
    pub cwd: PathBuf,
    pub updated_at: String,
}

/// Liệt kê các phiên `*.jsonl` trong mọi thư mục con của `projects_dir`, mới nhất theo mtime trước.
pub fn list_sessions(projects_dir: &Path, limit: usize) -> Vec<SessionSummary> {
    let mut files = Vec::new();
    collect_jsonl(projects_dir, &mut files);
    let mut out: Vec<(SystemTime, SessionSummary)> = files
        .into_iter()
        .filter_map(|file| {
            let id = file.file_stem()?.to_str()?.to_owned();
            if !is_session_id(&id) {
                return None;
            }
            let mtime = fs::metadata(&file).ok()?.modified().ok()?;
            let cwd = read_session_cwd(&file).unwrap_or_default();
            let title = session_title(&file);
            Some((mtime, SessionSummary { id, title, cwd, updated_at: iso8601(mtime) }))
        })
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.0));
    out.into_iter().take(limit).map(|(_, s)| s).collect()
}

fn collect_jsonl(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_jsonl(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            out.push(path);
        }
    }
}

/// Tiêu đề: chữ của tin `user` đầu tiên có nội dung chữ thật (bỏ tin của lệnh, tin meta), gọn một dòng.
fn session_title(file: &Path) -> String {
    let Ok(f) = fs::File::open(file) else { return String::new() };
    for line in BufReader::new(f).lines().take(500) {
        let Ok(line) = line else { break };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
        if value.get("type").and_then(|t| t.as_str()) != Some("user") {
            continue;
        }
        let Some(text) = message_text(&value) else { continue };
        if is_command_or_meta(&value, &text) {
            continue;
        }
        let title = one_line(&text);
        if title.is_empty() {
            continue;
        }
        return truncate_title(&title);
    }
    String::new()
}

fn message_text(value: &serde_json::Value) -> Option<String> {
    let content = value.get("message")?.get("content")?;
    match content {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Array(blocks) => {
            let mut out = String::new();
            for block in blocks {
                if block.get("type").and_then(|t| t.as_str()) == Some("text")
                    && let Some(text) = block.get("text").and_then(|t| t.as_str())
                {
                    out.push_str(text);
                }
            }
            (!out.is_empty()).then_some(out)
        }
        _ => None,
    }
}

fn is_command_or_meta(value: &serde_json::Value, text: &str) -> bool {
    if value.get("isMeta").and_then(|v| v.as_bool()) == Some(true) {
        return true;
    }
    let text = text.trim_start();
    text.starts_with("<command-")
        || text.starts_with("<local-command")
        || text.starts_with("<bash-input>")
        || text.starts_with("[Request interrupted")
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_title(title: &str) -> String {
    const MAX: usize = 80;
    if title.chars().count() <= MAX {
        return title.to_owned();
    }
    let mut out: String = title.chars().take(MAX - 1).collect();
    out.push('…');
    out
}

/// Thời điểm ISO 8601 (UTC) từ mtime.
fn iso8601(time: SystemTime) -> String {
    let secs = time.duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rem / 3600, (rem % 3600) / 60, rem % 60)
}

/// Ngày dương lịch từ số ngày kể từ 1970-01-01 (thuật toán của Howard Hinnant).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dir_name_matches_claude_code() {
        // Các cặp dưới đây đã quan sát trên Claude Code 2.1.352.
        assert_eq!(project_dir_name(Path::new("/home/hotamago/work/personal")), "-home-hotamago-work-personal");
        assert_eq!(project_dir_name(Path::new("/tmp/x/pt/a.b_c d")), "-tmp-x-pt-a-b-c-d");
        assert_eq!(project_dir_name(Path::new("/tmp/x/pt/việt~x")), "-tmp-x-pt-vi-t-x");
        // Ký tự ngoài BMP là hai đơn vị UTF-16.
        assert_eq!(project_dir_name(Path::new("/a/😀")), "-a---");
    }

    #[test]
    fn long_dir_found_by_prefix() {
        let tmp = tempfile::tempdir().unwrap();
        let cwd = PathBuf::from(format!("/t/{}/{}", "x".repeat(120), "y".repeat(120)));
        let name = project_dir_name(&cwd);
        assert!(name.len() > MAX_DIR_NAME);
        let real = tmp.path().join(format!("{}-vb7ffw", &name[..MAX_DIR_NAME]));
        fs::create_dir(&real).unwrap();
        fs::write(real.join("0a-1.jsonl"), "{}\n").unwrap();
        assert_eq!(project_dir(tmp.path(), &cwd), Some(real));
        assert!(session_exists(tmp.path(), &SessionRef::new("0a-1", &cwd)));
    }

    #[test]
    fn find_and_read_cwd() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("-w");
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join("abc-1.jsonl"),
            "{\"type\":\"queue-operation\"}\n{\"type\":\"user\",\"cwd\":\"/w\",\"sessionId\":\"abc-1\"}\n",
        )
        .unwrap();
        let found = find_session(tmp.path(), "abc-1").unwrap();
        assert_eq!(found.cwd.as_deref(), Some(Path::new("/w")));
        assert!(find_session(tmp.path(), "abc-2").is_none());
        assert!(find_session(tmp.path(), "../etc").is_none());
    }

    #[test]
    fn holders_skip_dead_and_excluded() {
        let tmp = tempfile::tempdir().unwrap();
        let me = std::process::id();
        let stat = fs::read_to_string(format!("/proc/{me}/stat")).unwrap();
        let start = stat.rsplit_once(')').unwrap().1.split_whitespace().nth(19).unwrap().to_string();
        let write = |name: &str, pid: u32, sid: &str, start: &str| {
            fs::write(
                tmp.path().join(name),
                format!(
                    "{{\"pid\":{pid},\"sessionId\":\"{sid}\",\"procStart\":\"{start}\",\"kind\":\"interactive\",\"entrypoint\":\"cli\"}}"
                ),
            )
            .unwrap();
        };
        write("a.json", me, "s-1", &start);
        write("b.json", me, "s-2", &start);
        write("c.json", 999_999_999, "s-1", "1"); // pid không tồn tại
        write("d.json", me, "s-3", "1"); // pid bị dùng lại: thời điểm khởi động khác
        let h = session_holders(tmp.path(), "s-1", &[]);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].pid, me);
        assert_eq!(h[0].entrypoint.as_deref(), Some("cli"));
        assert!(session_holders(tmp.path(), "s-1", &[me]).is_empty());
        assert!(session_holders(tmp.path(), "s-3", &[]).is_empty());
    }

    #[test]
    fn last_message_uuid_skips_metadata_and_partial_lines() {
        let dir = std::env::temp_dir().join(format!("islet-last-uuid-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.jsonl");
        fs::write(
            &file,
            concat!(
                "{\"type\":\"user\",\"uuid\":\"u1\",\"message\":{\"role\":\"user\",\"content\":\"hi\"}}\n",
                "{\"type\":\"assistant\",\"uuid\":\"a1\",\"message\":{\"content\":[{\"type\":\"text\"}]}}\n",
                "{\"type\":\"tools-used\",\"tools\":[\"Bash\"]}\n",
                "{\"type\":\"summary\",\"uuid\":\"x\"}\n",
            ),
        )
        .unwrap();
        assert_eq!(last_message_uuid(&file).as_deref(), Some("a1"));
        assert_eq!(last_message_uuid(&dir.join("missing.jsonl")), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn list_sessions_newest_first_with_titles() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("-w1");
        let b = tmp.path().join("-w2");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        let s1 = a.join("aaaa-1.jsonl");
        fs::write(
            &s1,
            concat!(
                "{\"type\":\"queue-operation\"}\n",
                "{\"type\":\"user\",\"cwd\":\"/w1\",\"message\":{\"role\":\"user\",\"content\":\"<command-name>/clear</command-name>\"}}\n",
                "{\"type\":\"user\",\"cwd\":\"/w1\",\"message\":{\"role\":\"user\",\"content\":\"Xin chào thế giới\"}}\n",
            ),
        )
        .unwrap();
        let s2 = b.join("bbbb-2.jsonl");
        fs::write(
            &s2,
            "{\"type\":\"user\",\"cwd\":\"/w2\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"Viết báo cáo\"}]}}\n",
        )
        .unwrap();
        let older = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let newer = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_100);
        fs::File::options().write(true).open(&s1).unwrap().set_modified(older).unwrap();
        fs::File::options().write(true).open(&s2).unwrap().set_modified(newer).unwrap();

        let sessions = list_sessions(tmp.path(), 10);
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].id, "bbbb-2");
        assert_eq!(sessions[0].title, "Viết báo cáo");
        assert_eq!(sessions[0].cwd, PathBuf::from("/w2"));
        assert!(sessions[0].updated_at.starts_with("2023-11-14T"), "{}", sessions[0].updated_at);
        assert_eq!(sessions[1].id, "aaaa-1");
        assert_eq!(sessions[1].title, "Xin chào thế giới");
        assert_eq!(sessions[1].cwd, PathBuf::from("/w1"));
        assert_eq!(list_sessions(tmp.path(), 1).len(), 1);
    }

    #[test]
    fn session_title_is_one_line_and_at_most_80_chars() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("cccc-3.jsonl");
        let long = format!("dòng một\n\ndòng hai {}", "x".repeat(100));
        fs::write(
            &file,
            format!(
                "{{\"type\":\"user\",\"isMeta\":true,\"message\":{{\"content\":\"bỏ qua\"}}}}\n\
                 {{\"type\":\"user\",\"message\":{{\"content\":{}}}}}\n",
                serde_json::to_string(&long).unwrap()
            ),
        )
        .unwrap();
        let sessions = list_sessions(tmp.path(), 10);
        assert_eq!(sessions.len(), 1);
        let title = &sessions[0].title;
        assert!(title.starts_with("dòng một dòng hai xxx"), "{title}");
        assert_eq!(title.chars().count(), 80);
        assert!(title.ends_with('…'), "{title}");
    }
}
