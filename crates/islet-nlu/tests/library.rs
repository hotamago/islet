//! Test trên thư viện câu thật trong `data/`.

use std::path::PathBuf;
use std::time::Instant;

use islet_nlu::{ActionCatalog, ListValue, Nlu, RenderedKind};

/// Ngưỡng điểm daemon dùng mặc định (`min_score`).
const MIN_SCORE: f32 = 0.75;

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn nlu() -> Nlu {
    Nlu::from_dirs(&[data_dir().join("intents/vi")]).expect("nạp thư viện câu")
}

fn catalog() -> ActionCatalog {
    ActionCatalog::from_file(&data_dir().join("actions.yaml")).expect("nạp actions.yaml")
}

/// (câu, intent, các slot cần có: (tên, giá trị)).
type Case = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

const MATCHES: &[Case] = &[
    // Huỷ, đồng ý, từ chối
    ("huỷ", "Cancel", &[]),
    ("hủy đi", "Cancel", &[]),
    ("Thôi, không cần nữa!", "Cancel", &[]),
    ("dừng lại", "Cancel", &[]),
    ("bỏ qua đi", "Cancel", &[]),
    ("thôi khỏi", "Cancel", &[]),
    ("im đi", "Cancel", &[]),
    ("nhầm rồi", "Cancel", &[]),
    ("đồng ý", "Confirm", &[]),
    ("ok làm đi", "Confirm", &[]),
    ("ừ được", "Confirm", &[]),
    ("vâng ạ", "Confirm", &[]),
    ("chắc chắn rồi", "Confirm", &[]),
    ("không", "Deny", &[]),
    ("không được", "Deny", &[]),
    ("đừng làm thế", "Deny", &[]),
    ("khoan đã", "Deny", &[]),
    ("làm lại lần nữa", "Repeat", &[]),
    ("bạn làm được những gì", "Help", &[]),
    ("có những lệnh gì", "Help", &[]),
    ("có lệnh nào", "Help", &[]),
    ("hướng dẫn sử dụng", "Help", &[]),
    ("có gì làm được", "Help", &[]),
    ("câm mồm", "Cancel", &[]),
    ("thôi bỏ qua", "Cancel", &[]),
    ("bỏ qua hết", "Cancel", &[]),
    // Giờ, ngày
    ("mấy giờ rồi", "Time", &[]),
    ("bây giờ là mấy giờ", "Time", &[]),
    ("cho tôi biết giờ", "Time", &[]),
    ("hôm nay là ngày mấy", "Date", &[]),
    ("hôm nay thứ mấy", "Date", &[]),
    ("hôm nay là ngày bao nhiêu tháng mấy", "Date", &[]),
    ("cho tôi biết hôm nay thứ mấy", "Date", &[]),
    ("năm nay là năm nào", "Date", &[]),
    ("bây giờ là thứ mấy", "Date", &[]),
    ("ngày bao nhiêu rồi", "Date", &[]),
    ("thứ bao nhiêu", "Date", &[]),
    ("thời gian bây giờ", "Time", &[]),
    ("đồng hồ mấy giờ", "Time", &[]),
    ("giờ giấc thế nào", "Time", &[]),
    ("thời gian hiện tại", "Time", &[]),
    ("cho tôi biết thời gian hiện tại", "Time", &[]),
    // Chụp màn hình
    ("chụp màn hình", "Screenshot", &[("mode", "screen")]),
    ("chụp màn hình đi", "Screenshot", &[("mode", "screen")]),
    (
        "làm ơn chụp lại toàn bộ màn hình nhé",
        "Screenshot",
        &[("mode", "screen")],
    ),
    ("chụp ảnh màn hình", "Screenshot", &[("mode", "screen")]),
    ("chụp", "Screenshot", &[("mode", "screen")]),
    ("screenshot", "Screenshot", &[("mode", "screen")]),
    ("chụp cửa sổ này", "Screenshot", &[("mode", "window")]),
    (
        "chụp ảnh cửa sổ hiện tại",
        "Screenshot",
        &[("mode", "window")],
    ),
    ("chụp một vùng màn hình", "Screenshot", &[("mode", "area")]),
    ("chọn vùng để chụp", "Screenshot", &[("mode", "area")]),
    ("chụp màn hình toàn bộ", "Screenshot", &[("mode", "screen")]),
    ("chụp màn hình lại", "Screenshot", &[("mode", "screen")]),
    ("chụp màn hình máy tính", "Screenshot", &[("mode", "screen")]),
    ("chụp ảnh màn hình lại", "Screenshot", &[("mode", "screen")]),
    ("chụp màn hình lại giúp tôi", "Screenshot", &[("mode", "screen")]),
    ("chụp màn hình máy tính giúp tôi", "Screenshot", &[("mode", "screen")]),
    ("chụp màn hình toàn bộ đi", "Screenshot", &[("mode", "screen")]),
    ("chụp góc màn hình", "Screenshot", &[("mode", "area")]),
    // Cửa sổ, app
    ("chuyển cửa sổ", "SwitchWindow", &[("target", "next")]),
    (
        "chuyển sang cửa sổ khác",
        "SwitchWindow",
        &[("target", "next")],
    ),
    ("alt tab", "SwitchWindow", &[("target", "next")]),
    (
        "quay lại cửa sổ trước",
        "SwitchWindow",
        &[("target", "previous")],
    ),
    (
        "chuyển sang chrome",
        "FocusApp",
        &[("app", "google-chrome.desktop")],
    ),
    (
        "qua trình duyệt",
        "FocusApp",
        &[("app", "google-chrome.desktop")],
    ),
    ("quay lại zalo", "FocusApp", &[("app", "ctdozlite.desktop")]),
    (
        "mở trình duyệt",
        "LaunchApp",
        &[("app", "google-chrome.desktop")],
    ),
    (
        "bật terminal lên",
        "LaunchApp",
        &[("app", "org.gnome.Ptyxis.desktop")],
    ),
    (
        "mở cài đặt",
        "LaunchApp",
        &[("app", "org.gnome.Settings.desktop")],
    ),
    (
        "mở máy tính bỏ túi",
        "LaunchApp",
        &[("app", "org.gnome.Calculator.desktop")],
    ),
    ("đóng cửa sổ này", "CloseWindow", &[]),
    ("tắt ứng dụng này đi", "CloseWindow", &[]),
    ("thu nhỏ cửa sổ", "MinimizeWindow", &[]),
    ("phóng to cửa sổ lên", "MaximizeWindow", &[]),
    ("phóng to", "MaximizeWindow", &[]),
    ("bỏ phóng to cửa sổ", "RestoreWindow", &[]),
    ("toàn màn hình", "FullscreenWindow", &[]),
    ("thoát chế độ toàn màn hình", "FullscreenWindow", &[]),
    (
        "chuyển sang workspace tiếp theo",
        "SwitchWorkspace",
        &[("target", "next")],
    ),
    (
        "về không gian làm việc trước",
        "SwitchWorkspace",
        &[("target", "previous")],
    ),
    (
        "chuyển sang workspace số hai",
        "SwitchWorkspace",
        &[("target", "2")],
    ),
    ("workspace 3", "SwitchWorkspace", &[("target", "3")]),
    ("mở tổng quan", "ShowOverview", &[]),
    ("hiện tất cả cửa sổ", "ShowOverview", &[]),
    ("đóng tổng quan", "HideOverview", &[]),
    ("mở danh sách ứng dụng", "ShowApps", &[]),
    ("thu nhỏ lại", "MinimizeWindow", &[]),
    ("thu nhỏ cửa sổ lại", "MinimizeWindow", &[]),
    ("cửa sổ sau", "SwitchWindow", &[("target", "next")]),
    ("cửa sổ kế", "SwitchWindow", &[("target", "next")]),
    ("cửa sổ bên cạnh", "SwitchWindow", &[("target", "next")]),
    ("đóng cửa sổ lại", "CloseWindow", &[]),
    // Âm thanh
    ("tắt tiếng", "Mute", &[("mute", "1")]),
    ("tắt âm thanh đi", "Mute", &[("mute", "1")]),
    ("bật tiếng lên", "Mute", &[("mute", "0")]),
    ("mở loa", "Mute", &[("mute", "0")]),
    ("tăng âm lượng", "VolumeUp", &[]),
    ("tăng âm lượng lên một chút", "VolumeUp", &[]),
    ("to lên", "VolumeUp", &[]),
    (
        "tăng âm lượng thêm hai mươi phần trăm",
        "VolumeUp",
        &[("step", "20")],
    ),
    ("tăng âm lượng 15%", "VolumeUp", &[("step", "15")]),
    (
        "tăng âm lượng lên hai mươi phần trăm",
        "VolumeSet",
        &[("percent", "20")],
    ),
    ("tăng âm lượng lên mười", "VolumeSet", &[("percent", "10")]),
    ("âm lượng tối đa", "VolumeSet", &[("percent", "100")]),
    (
        "tăng âm lượng lên tối đa",
        "VolumeSet",
        &[("percent", "100")],
    ),
    ("vặn nhỏ loa lại", "VolumeDown", &[]),
    ("nhỏ tiếng thôi", "VolumeDown", &[]),
    ("giảm âm lượng bớt 5%", "VolumeDown", &[("step", "5")]),
    ("giảm âm lượng", "VolumeDown", &[]),
    ("nhỏ lại chút", "VolumeDown", &[]),
    (
        "giảm âm lượng xuống mười lăm phần trăm",
        "VolumeSet",
        &[("percent", "15")],
    ),
    (
        "đặt âm lượng năm mươi phần trăm",
        "VolumeSet",
        &[("percent", "50")],
    ),
    (
        "chỉnh âm lượng về ba mươi",
        "VolumeSet",
        &[("percent", "30")],
    ),
    ("âm lượng 75%", "VolumeSet", &[("percent", "75")]),
    (
        "để âm lượng ở mức một trăm phần trăm",
        "VolumeSet",
        &[("percent", "100")],
    ),
    ("phát nhạc", "MediaControl", &[("op", "play")]),
    ("tạm dừng", "MediaControl", &[("op", "pause")]),
    ("dừng nhạc", "MediaControl", &[("op", "pause")]),
    ("bài tiếp theo", "MediaControl", &[("op", "next")]),
    ("chuyển bài khác", "MediaControl", &[("op", "next")]),
    ("quay lại bài trước", "MediaControl", &[("op", "previous")]),
    ("vặn to hết cỡ", "VolumeSet", &[("percent", "100")]),
    ("vặn âm lượng to hết cỡ", "VolumeSet", &[("percent", "100")]),
    ("vặn to lên", "VolumeUp", &[]),
    ("giảm bớt âm lượng", "VolumeDown", &[]),
    ("mở nhạc lên", "MediaControl", &[("op", "play")]),
    ("bật nhạc lên", "MediaControl", &[("op", "play")]),
    ("mở bài hát lên", "MediaControl", &[("op", "play")]),
    ("phát nhạc lên", "MediaControl", &[("op", "play")]),
    ("phát lại nhạc", "MediaControl", &[("op", "play")]),
    ("nghe lại nhạc", "MediaControl", &[("op", "play")]),
    ("nghe nhạc", "MediaControl", &[("op", "play")]),
    ("dừng phát nhạc", "MediaControl", &[("op", "pause")]),
    // Hệ thống
    ("khoá màn hình", "LockScreen", &[]),
    ("khóa máy lại", "LockScreen", &[]),
    ("cho máy ngủ", "Suspend", &[]),
    ("tắt máy", "PowerOff", &[]),
    ("tắt máy tính luôn", "PowerOff", &[]),
    ("khởi động lại máy", "Reboot", &[]),
    ("đăng xuất", "Logout", &[]),
    ("bật chế độ tối", "DarkMode", &[("scheme", "prefer-dark")]),
    (
        "chuyển sang giao diện sáng",
        "DarkMode",
        &[("scheme", "default")],
    ),
    (
        "bật không làm phiền",
        "DoNotDisturb",
        &[("banners", "false")],
    ),
    (
        "tắt chế độ không làm phiền",
        "DoNotDisturb",
        &[("banners", "true")],
    ),
    ("bật ánh sáng đêm", "NightLight", &[("enabled", "true")]),
    (
        "mở thư mục tải về",
        "OpenFolder",
        &[("folder", "~/Downloads")],
    ),
    (
        "mở thư mục ảnh chụp màn hình",
        "OpenFolder",
        &[("folder", "~/Pictures/Screenshots")],
    ),
    (
        "mở youtube",
        "OpenWebsite",
        &[("website", "https://www.youtube.com")],
    ),
    (
        "vào trang gmail",
        "OpenWebsite",
        &[("website", "https://mail.google.com")],
    ),
    ("khởi động lại", "Reboot", &[]),
    ("tắt wifi", "Wifi", &[("state", "off")]),
    ("bật bluetooth", "Bluetooth", &[("state", "on")]),
    ("đăng xuất tài khoản", "Logout", &[]),
    ("đăng xuất khỏi máy", "Logout", &[]),
    ("bật dark mode", "DarkMode", &[("scheme", "prefer-dark")]),
    ("bật light mode", "DarkMode", &[("scheme", "default")]),
    ("bật wifi lên", "Wifi", &[("state", "on")]),
    ("bật bluetooth lên", "Bluetooth", &[("state", "on")]),
    ("sập nguồn", "PowerOff", &[]),
    ("khoá màn hình máy tính", "LockScreen", &[]),
    ("máy ngủ đi", "Suspend", &[]),
    ("dừng nhạc lại", "MediaControl", &[("op", "pause")]),
    ("mở lại bài trước", "MediaControl", &[("op", "previous")]),
    ("thôi được rồi cảm ơn", "Cancel", &[]),
    ("cảm ơn nhé", "Cancel", &[]),
    // Lời lịch sự, từ đệm, từ đánh thức còn sót
    (
        "xbot ơi chụp màn hình giúp tôi",
        "Screenshot",
        &[("mode", "screen")],
    ),
    ("hey xbot tắt tiếng", "Mute", &[("mute", "1")]),
    ("làm ơn tăng âm lượng lên nhé", "VolumeUp", &[]),
];

/// Câu ASR nghe sai nhẹ (mất dấu, lệch một chữ) vẫn phải khớp, có trừ điểm.
const FUZZY: Case = ("chup man hinh", "Screenshot", &[("mode", "screen")]);
const FUZZY_CASES: &[Case] = &[
    FUZZY,
    ("tat tieng", "Mute", &[("mute", "1")]),
    ("tăng âm luợng", "VolumeUp", &[]),
    ("khởi đông lại máy", "Reboot", &[]),
    ("chụb màn hình", "Screenshot", &[("mode", "screen")]),
    ("huy", "Cancel", &[]),
];

/// Câu tự do phải rơi xuống lớp 2 (không intent nào đạt ngưỡng).
const UNMATCHED: &[&str] = &[
    "hôm nay thời tiết thế nào",
    "viết giúp tôi một email xin nghỉ phép",
    "chụp màn hình rồi gửi cho claude phân tích",
    "mở file báo cáo hôm qua và tóm tắt giúp tôi",
    "không tắt máy",
    "đừng tắt máy",
    "tại sao máy tính chạy chậm",
    "giải thích cho tôi về rust",
    "tắt cái đèn phòng khách",
    "mở youtube tìm bài hát mới nhất của sơn tùng",
    "bây giờ ở new york là mấy giờ",
    "tắt máy tính lúc mười giờ",
    "chụp màn hình và lưu vào thư mục tải về",
    "mở nhạc sơn tùng",
    "tắt",
    "mở",
    "chụp màn hình gửi zalo cho mẹ",
    "mở chrome và tìm kiếm thời tiết hà nội",
    "tắt tiếng zalo",
    "đặt báo thức sáu giờ sáng",
    "nhắc tôi uống nước sau mười phút",
    "kiểm tra dung lượng ổ cứng còn bao nhiêu",
    "khởi động lại dịch vụ docker",
    "làm sao để chụp màn hình trên windows",
    "đừng tắt máy nhé",
    "tại sao máy tôi hay tự ngủ",
    "âm lượng bao nhiêu thì hại tai",
    "không tắt máy đâu",
    "chưa muốn đăng xuất",
    "máy tôi bị làm sao thế",
    "làm thế nào để đổi hình nền",
    "tôi muốn biết cách cài đặt wifi",
    "tại sao wifi chậm thế",
    "có nên tắt máy thường xuyên không",
    "đừng mở chrome nữa",
    "không cần mở nhạc",
    "tôi không muốn tắt máy",
    "máy tính của tôi có bao nhiêu ram",
    "ổ cứng còn trống bao nhiêu",
    "pin còn bao nhiêu phần trăm",
    "hướng dẫn tôi cách dùng bluetooth",
    "tại sao âm lượng tự nhỏ đi",
    "đừng khoá máy nhé",
    "không tắt wifi",
    "tại sao màn hình tối thế",
    "làm sao để tăng âm lượng trên youtube",
    "cách chụp màn hình iphone",
    "máy tôi tự khởi động lại",
    "kể cho tôi nghe một câu chuyện",
    "nói lại",
    "thứ gì",
    "ngày nào",
    "mở tối đa",
    "dịch câu này sang tiếng anh",
    "tìm giúp tôi quán cà phê gần đây",
    "đừng tắt wifi nhé",
    "không muốn nghe nhạc",
    "",
    "   ",
];

fn check(nlu: &Nlu, (text, intent, slots): &Case) -> Result<f32, String> {
    let m = nlu
        .recognize(text)
        .ok_or_else(|| format!("\"{text}\": không khớp gì"))?;
    if m.intent != *intent {
        return Err(format!(
            "\"{text}\": khớp nhầm {} ({:.2}) mẫu \"{}\"",
            m.intent, m.score, m.template
        ));
    }
    if m.score < MIN_SCORE {
        return Err(format!("\"{text}\": điểm {:.2} dưới ngưỡng", m.score));
    }
    for (k, v) in *slots {
        let got = m.slots.get(*k).map(|s| s.value.as_str());
        if got != Some(*v) {
            return Err(format!("\"{text}\": slot {k} = {got:?}, cần {v}"));
        }
    }
    Ok(m.score)
}

/// Chạy mọi ca rồi báo tất cả ca hỏng một lần.
fn check_all(nlu: &Nlu, cases: &[Case], extra: impl Fn(&Case, f32) -> Option<String>) {
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|c| match check(nlu, c) {
            Ok(score) => extra(c, score),
            Err(e) => Some(e),
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} ca hỏng:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn exact_sentences_match() {
    check_all(&nlu(), MATCHES, |c, score| {
        (score <= 0.95).then(|| format!("\"{}\": câu đúng chính tả mà điểm chỉ {score:.2}", c.0))
    });
}

#[test]
fn slightly_misheard_sentences_match_with_penalty() {
    check_all(&nlu(), FUZZY_CASES, |c, score| {
        (score >= 1.0).then(|| format!("\"{}\": khớp mờ phải bị trừ điểm", c.0))
    });
}

#[test]
fn free_questions_fall_through() {
    let nlu = nlu();
    let wrong: Vec<String> = UNMATCHED
        .iter()
        .filter_map(|text| {
            nlu.recognize(text)
                .filter(|m| m.score >= MIN_SCORE)
                .map(|m| (text, m))
        })
        .map(|(text, m)| {
            format!(
                "\"{text}\": khớp {} ({:.2}) mẫu \"{}\"",
                m.intent, m.score, m.template
            )
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "câu lẽ ra rơi xuống lớp 2:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn restricted_matching() {
    let nlu = nlu();
    // Chế độ chen ngang: chỉ bắt câu huỷ.
    assert_eq!(
        nlu.recognize_among("thôi dừng lại", &["Cancel"])
            .unwrap()
            .intent,
        "Cancel"
    );
    assert!(nlu.recognize_among("chụp màn hình", &["Cancel"]).is_none());
    // Chờ xác nhận.
    let confirm = ["Confirm", "Deny", "Cancel"];
    assert_eq!(
        nlu.recognize_among("ok", &confirm).unwrap().intent,
        "Confirm"
    );
    assert_eq!(
        nlu.recognize_among("không", &confirm).unwrap().intent,
        "Deny"
    );
    assert!(nlu.recognize_among("tắt máy", &confirm).is_none());
}

#[test]
fn runtime_app_list() {
    let mut nlu = nlu();
    assert!(
        nlu.recognize("mở visual studio code")
            .is_none_or(|m| m.score < MIN_SCORE)
    );
    nlu.set_list_values(
        "app",
        vec![
            ListValue {
                text: "Visual Studio Code".into(),
                value: "code.desktop".into(),
            },
            ListValue {
                text: "Text Editor (Beta)".into(),
                value: "te.desktop".into(),
            },
        ],
    )
    .unwrap();
    let m = nlu.recognize("mở visual studio code").unwrap();
    assert_eq!(
        (m.intent.as_str(), m.slots["app"].value.as_str()),
        ("LaunchApp", "code.desktop")
    );
    assert_eq!(m.slots["app"].text, "visual studio code");
    // Giá trị tĩnh trong YAML vẫn còn.
    assert_eq!(
        nlu.recognize("mở trình duyệt").unwrap().slots["app"].value,
        "google-chrome.desktop"
    );
    // Dấu ngoặc trong tên app không bị hiểu là cú pháp mẫu câu.
    assert_eq!(
        nlu.recognize("mở text editor beta").unwrap().slots["app"].value,
        "te.desktop"
    );
}

#[test]
fn every_intent_has_an_action_and_back() {
    let nlu = nlu();
    let cat = catalog();
    let problems = cat.check_against(&nlu);
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn every_match_renders() {
    let nlu = nlu();
    let cat = catalog();
    for (text, ..) in MATCHES.iter().chain(FUZZY_CASES) {
        let m = nlu.recognize(text).unwrap();
        let r = cat.render(&m).unwrap_or_else(|e| panic!("\"{text}\": {e}"));
        if let RenderedKind::Exec { argv } = &r.kind {
            assert!(
                argv.iter().all(|a| !a.contains('{') && !a.starts_with('~')),
                "\"{text}\": {argv:?}"
            );
        }
    }
}

#[test]
fn exec_tools_exist_on_this_machine() {
    let cat = catalog();
    let path = std::env::var_os("PATH").unwrap_or_default();
    for intent in cat.intents() {
        if let islet_nlu::ActionKind::Exec(argv) = cat.get(intent).unwrap().kind() {
            let found = std::env::split_paths(&path).any(|d| d.join(&argv[0]).is_file());
            assert!(found, "{intent}: không có lệnh `{}` trên PATH", argv[0]);
        }
    }
}

#[test]
fn hotwords_and_vocabulary() {
    let nlu = nlu();
    let hw = nlu.hotwords();
    assert!(hw.iter().any(|h| h == "màn hình"), "{hw:?}");
    assert!(hw.iter().any(|h| h == "âm lượng"));
    assert!(hw.iter().all(|h| !h.is_empty() && !h.contains('(')));
    assert!(nlu.vocabulary().iter().any(|w| w == "chụp"));
}

#[test]
fn matching_is_fast() {
    let mut nlu = nlu();
    // Giả lập khoảng 150 app nạp lúc chạy, như máy thật.
    let apps = (0..150).map(|i| ListValue {
        text: format!("ứng dụng thử số {i}"),
        value: format!("app{i}.desktop"),
    });
    nlu.set_list_values("app", apps.collect()).unwrap();
    let sentences: Vec<&str> = MATCHES
        .iter()
        .map(|c| c.0)
        .chain(UNMATCHED.iter().copied())
        .collect();
    // Làm nóng.
    for s in &sentences {
        let _ = nlu.recognize(s);
    }
    let rounds = 20;
    let start = Instant::now();
    for _ in 0..rounds {
        for s in &sentences {
            let _ = nlu.recognize(s);
        }
    }
    let per = start.elapsed() / (rounds * sentences.len() as u32);
    eprintln!(
        "{} mẫu câu, {} trạng thái NFA, trung bình {:?} mỗi câu",
        nlu.template_count(),
        nlu.state_count(),
        per
    );
    // Build debug chậm hơn release nhiều lần; ngưỡng ở đây là chặn hồi quy lớn, số thật xem ví dụ bench.
    assert!(per.as_millis() < 20, "khớp chậm: {per:?} mỗi câu");
}
