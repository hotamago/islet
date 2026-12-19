//! Chuyển chữ thành âm vị IPA cho giọng Piper, như `piper-phonemize` làm.
//!
//! Từ bản 2.0, sherpa-onnx không còn tự gọi espeak-ng cho giọng Piper mà nhận âm vị từ ngoài
//! (`GenerationConfig::phoneme_codepoints`). Islet mở `libespeak-ng.so.1` lúc chạy (dlopen), nên không cần gói
//! phát triển lúc build; trên Ubuntu thư viện này đã có sẵn cùng speech-dispatcher (gói `libespeak-ng1`).

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::sync::{Mutex, OnceLock};

use unicode_normalization::UnicodeNormalization;

use crate::AudioError;

const LIB: &str = "libespeak-ng.so.1";
/// `AUDIO_OUTPUT_SYNCHRONOUS`: không phát gì, chỉ dùng để lấy âm vị.
const AUDIO_OUTPUT_SYNCHRONOUS: c_int = 2;
const CHARS_UTF8: c_int = 1;
const PHONEMES_IPA: c_int = 0x02;

// Kiểu kết thúc mệnh đề espeak trả về (lấy theo piper-phonemize).
const CLAUSE_INTONATION_FULL_STOP: c_int = 0x0000_0000;
const CLAUSE_INTONATION_COMMA: c_int = 0x0000_1000;
const CLAUSE_INTONATION_QUESTION: c_int = 0x0000_2000;
const CLAUSE_INTONATION_EXCLAMATION: c_int = 0x0000_3000;
const CLAUSE_TYPE_CLAUSE: c_int = 0x0004_0000;
const CLAUSE_TYPE_SENTENCE: c_int = 0x0008_0000;
const CLAUSE_PERIOD: c_int = 40 | CLAUSE_INTONATION_FULL_STOP | CLAUSE_TYPE_SENTENCE;
const CLAUSE_COMMA: c_int = 20 | CLAUSE_INTONATION_COMMA | CLAUSE_TYPE_CLAUSE;
const CLAUSE_QUESTION: c_int = 40 | CLAUSE_INTONATION_QUESTION | CLAUSE_TYPE_SENTENCE;
const CLAUSE_EXCLAMATION: c_int = 45 | CLAUSE_INTONATION_EXCLAMATION | CLAUSE_TYPE_SENTENCE;
const CLAUSE_COLON: c_int = 30 | CLAUSE_INTONATION_FULL_STOP | CLAUSE_TYPE_CLAUSE;
const CLAUSE_SEMICOLON: c_int = 30 | CLAUSE_INTONATION_COMMA | CLAUSE_TYPE_CLAUSE;

type InitFn = unsafe extern "C" fn(c_int, c_int, *const c_char, c_int) -> c_int;
type SetVoiceFn = unsafe extern "C" fn(*const c_char) -> c_int;
type ToPhonemesFn = unsafe extern "C" fn(*mut *const c_void, c_int, c_int, *mut c_int) -> *const c_char;

struct Espeak {
    set_voice: SetVoiceFn,
    to_phonemes: ToPhonemesFn,
    voice: Option<String>,
}

// SAFETY: chỉ dùng qua Mutex bên dưới; espeak-ng giữ trạng thái toàn cục nên mọi lần gọi phải tuần tự.
unsafe impl Send for Espeak {}

static ESPEAK: OnceLock<Result<Mutex<Espeak>, String>> = OnceLock::new();

fn load() -> Result<Mutex<Espeak>, String> {
    let name = CString::new(LIB).expect("không có NUL");
    // SAFETY: dlopen/dlsym với tên hằng; con trỏ hàm ép đúng chữ ký trong speak_lib.h của espeak-ng.
    unsafe {
        let h = libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
        if h.is_null() {
            return Err(format!("không mở được {LIB}: cài gói libespeak-ng1 (Debian/Ubuntu) hoặc espeak-ng"));
        }
        let sym = |s: &str, hint: &str| {
            let c = CString::new(s).expect("không có NUL");
            let p = libc::dlsym(h, c.as_ptr());
            if p.is_null() { Err(format!("{LIB} thiếu hàm {s} ({hint})")) } else { Ok(p) }
        };
        let init: InitFn = std::mem::transmute(sym("espeak_Initialize", "cần espeak-ng")?);
        let set_voice: SetVoiceFn = std::mem::transmute(sym("espeak_SetVoiceByName", "cần espeak-ng")?);
        let to_phonemes: ToPhonemesFn = std::mem::transmute(sym(
            "espeak_TextToPhonemesWithTerminator",
            "cần espeak-ng 1.53 trở lên, hoặc gói Debian/Ubuntu có bản vá từ 1.52.0+dfsg-5",
        )?);
        // Đường dẫn NULL: dùng thư mục dữ liệu của chính thư viện, luôn khớp phiên bản.
        if init(AUDIO_OUTPUT_SYNCHRONOUS, 0, std::ptr::null(), 0) <= 0 {
            return Err(format!("{LIB}: espeak_Initialize lỗi (thiếu espeak-ng-data?)"));
        }
        Ok(Mutex::new(Espeak { set_voice, to_phonemes, voice: None }))
    }
}

/// Kiểm espeak-ng dùng được (để `islet doctor` báo sớm).
pub fn check() -> Result<(), AudioError> {
    ESPEAK.get_or_init(load).as_ref().map(|_| ()).map_err(|e| AudioError::Model(e.clone()))
}

/// Âm vị của `text` theo giọng espeak `voice`, mỗi câu một dãy mã Unicode, kèm dấu câu như Piper khi huấn luyện.
pub fn phonemize(voice: &str, text: &str) -> Result<Vec<Vec<i32>>, AudioError> {
    let m = ESPEAK.get_or_init(load).as_ref().map_err(|e| AudioError::Model(e.clone()))?;
    let mut e = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if e.voice.as_deref() != Some(voice) {
        let v = CString::new(voice).map_err(|_| AudioError::Config(format!("tên giọng espeak lạ: {voice:?}")))?;
        // SAFETY: chuỗi C hợp lệ trong suốt lần gọi.
        if unsafe { (e.set_voice)(v.as_ptr()) } != 0 {
            return Err(AudioError::Model(format!("espeak-ng không có giọng \"{voice}\"")));
        }
        e.voice = Some(voice.to_owned());
    }
    let input = CString::new(text.replace('\0', " ")).expect("đã bỏ NUL");
    let mut ptr = input.as_ptr().cast::<c_void>();
    let mut sentences = Vec::new();
    let mut cur: Vec<i32> = Vec::new();
    while !ptr.is_null() {
        let mut term: c_int = 0;
        // SAFETY: `ptr` trỏ vào `input` còn sống; espeak tiến con trỏ và đặt NULL khi hết chữ. Chuỗi trả về
        // thuộc espeak, sao chép ngay trước lần gọi sau.
        let clause = unsafe {
            let r = (e.to_phonemes)(&mut ptr, CHARS_UTF8, PHONEMES_IPA, &mut term);
            if r.is_null() { String::new() } else { CStr::from_ptr(r).to_string_lossy().into_owned() }
        };
        cur.extend(clause.nfd().map(|c| c as i32));
        match term & 0x000F_FFFF {
            CLAUSE_PERIOD => cur.push('.' as i32),
            CLAUSE_QUESTION => cur.push('?' as i32),
            CLAUSE_EXCLAMATION => cur.push('!' as i32),
            CLAUSE_COMMA => cur.extend([',' as i32, ' ' as i32]),
            CLAUSE_COLON => cur.extend([':' as i32, ' ' as i32]),
            CLAUSE_SEMICOLON => cur.extend([';' as i32, ' ' as i32]),
            _ => {}
        }
        if term & CLAUSE_TYPE_SENTENCE == CLAUSE_TYPE_SENTENCE && !cur.is_empty() {
            sentences.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        sentences.push(cur);
    }
    Ok(sentences)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ISLET_REQUIRE_TTS=1`: thiếu thư viện là lỗi, không bỏ qua.
    fn require_tts() -> bool {
        std::env::var("ISLET_REQUIRE_TTS").as_deref() == Ok("1")
    }

    #[test]
    fn vietnamese_sentences_and_numbers() {
        if let Err(e) = check() {
            if require_tts() {
                panic!("ISLET_REQUIRE_TTS=1 nhưng {e}");
            }
            eprintln!("bỏ qua: {e}");
            return;
        }
        let s = phonemize("vi", "Bây giờ là 10 giờ, xong chưa? Rồi.").unwrap();
        let text: Vec<String> =
            s.iter().map(|v| v.iter().filter_map(|c| char::from_u32(*c as u32)).collect()).collect();
        assert_eq!(text.len(), 2, "{text:?}");
        assert!(text[0].contains(", ") && text[0].ends_with('?'), "{text:?}");
        assert!(text[1].ends_with('.'), "{text:?}");
        // "10" được đọc thành chữ.
        assert!(text[0].contains("mˈyə"), "{text:?}");
    }
}
