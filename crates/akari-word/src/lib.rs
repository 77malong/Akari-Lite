//! Chinese word boundaries for the Windows build. English, graphemes and
//! line breaking stay on Parley's Unicode path. Only Han spans reach ICU.
use std::ffi::{c_char, c_void};
use std::sync::OnceLock;
use windows_sys::Win32::{
    Foundation::FreeLibrary,
    System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
};

type Open = unsafe extern "C" fn(i32, *const c_char, *const u16, i32, *mut i32) -> *mut c_void;
type Next = unsafe extern "C" fn(*mut c_void) -> i32;
type Close = unsafe extern "C" fn(*mut c_void);
struct Icu {
    open: Open,
    first: Next,
    next: Next,
    close: Close,
}

fn system_icu() -> Option<&'static Icu> {
    static API: OnceLock<Option<Icu>> = OnceLock::new();
    API.get_or_init(|| {
        for file in ["icu.dll", "icuuc.dll", "icuin.dll"] {
            let name: Vec<u16> = file.encode_utf16().chain([0]).collect();
            // SAFETY: NUL-terminated strings. Only use the system copy, never an
            // adjacent DLL. Retain the successful module for the lifetime of API.
            unsafe {
                let module = LoadLibraryExW(
                    name.as_ptr(),
                    std::ptr::null_mut(),
                    LOAD_LIBRARY_SEARCH_SYSTEM32,
                );
                if module.is_null() {
                    continue;
                }
                let symbol = |s: &std::ffi::CStr| GetProcAddress(module, s.as_ptr().cast());
                if let (Some(open), Some(first), Some(next), Some(close)) = (
                    symbol(c"ubrk_open"),
                    symbol(c"ubrk_first"),
                    symbol(c"ubrk_next"),
                    symbol(c"ubrk_close"),
                ) {
                    // Signatures per ICU4C ubrk.h. UChar = u16 on Windows.
                    return Some(Icu {
                        open: std::mem::transmute::<_, Open>(open),
                        first: std::mem::transmute::<_, Next>(first),
                        next: std::mem::transmute::<_, Next>(next),
                        close: std::mem::transmute::<_, Close>(close),
                    });
                }
                FreeLibrary(module);
            }
        }
        None
    })
    .as_ref()
}

pub fn is_han(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff |
        0x20000..=0x2a6df | 0x2a700..=0x2ee5f | 0x2f800..=0x2fa1f | 0x30000..=0x3347f)
}

impl Icu {
    fn split(&self, run: &str, out: &mut Vec<usize>) -> bool {
        const UBRK_WORD: i32 = 1;
        let utf16: Vec<u16> = run.encode_utf16().collect();
        let Ok(length) = i32::try_from(utf16.len()) else {
            return false;
        };
        let mut status = 0;
        // SAFETY: the iterator borrows utf16 until close. No iterator or pointer
        // escapes, and the text buffer stays alive throughout this block.
        unsafe {
            let it = (self.open)(
                UBRK_WORD,
                c"zh_CN".as_ptr(),
                utf16.as_ptr(),
                length,
                &mut status,
            );
            if it.is_null() {
                return false;
            }
            // Negative UErrorCode values are successful lookups with warnings.
            let mut valid = status <= 0 && (self.first)(it) == 0;
            if valid {
                let mut boundary = (self.next)(it);
                let mut pos = 0;
                for (byte, ch) in run.char_indices() {
                    if pos == boundary {
                        out.push(byte);
                        boundary = (self.next)(it);
                    }
                    pos += ch.len_utf16() as i32;
                }
                valid = boundary == length;
            }
            (self.close)(it);
            valid
        }
    }
}

// Stripped systems may lack ICU. Keep a small domain vocabulary there and
// fall back to one grapheme for unknown words, never to arbitrary byte offsets.
fn fallback(run: &str, out: &mut Vec<usize>) {
    const TERMS: &[&str] = &[
        "英雄联盟",
        "召唤师",
        "大乱斗",
        "备战席",
        "海克斯",
        "战绩",
        "查询",
        "英雄",
        "选择",
        "对局",
        "实时",
        "队友",
        "玩家",
        "打野",
        "中文",
        "分词",
        "测试",
        "游戏",
        "设置",
        "推荐",
        "技能",
        "奖励",
        "领取",
    ];
    let mut i = 0;
    while i < run.len() {
        let suffix = &run[i..];
        i += TERMS
            .iter()
            .find(|s| suffix.starts_with(**s))
            .map_or_else(|| suffix.chars().next().unwrap().len_utf8(), |s| s.len());
        if i < run.len() {
            out.push(i);
        }
    }
}

// Layout repeats hero names and UI labels across cards and redraws. Cache
// only short Han runs in memory, never whole paragraphs or files. Each bit
// is a UTF-8 byte offset within the run, independent of its place in a label.
const MAX_LABELS: usize = 256;
const SHORT: usize = u64::BITS as usize;
thread_local! {
    static LABELS: std::cell::RefCell<std::collections::HashMap<String, u64>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn split(run: &str, breaks: &mut Vec<usize>) {
    breaks.clear();
    if !system_icu().is_some_and(|api| api.split(run, breaks)) {
        breaks.clear();
        fallback(run, breaks);
    }
}

fn label_mask(run: &str, scratch: &mut Vec<usize>) -> u64 {
    LABELS.with(|cache| {
        if let Some(&mask) = cache.borrow().get(run) {
            return mask;
        }
        split(run, scratch);
        let mask = scratch
            .iter()
            .fold(0u64, |bits, &index| bits | (1u64 << index));
        let mut cache = cache.borrow_mut();
        if cache.len() >= MAX_LABELS {
            cache.clear();
        }
        cache.insert(run.into(), mask);
        mask
    })
}

/// One cursor per paragraph. The caller visits Han grapheme starts in order.
/// No Windows API calls or allocations for ASCII or a single ideograph.
#[derive(Default)]
pub struct HanWords {
    start: usize,
    end: usize,
    mask: u64,
    breaks: Vec<usize>,
}
impl HanWords {
    pub fn is_start(&mut self, text: &str, byte: usize) -> bool {
        if byte >= self.end {
            let tail = &text[byte..];
            let run = &tail[..tail.find(|ch| !is_han(ch)).unwrap_or(tail.len())];
            self.start = byte;
            self.end = byte + run.len();
            self.mask = 0;
            if run.len() > SHORT {
                split(run, &mut self.breaks);
            } else if run.chars().nth(1).is_some() {
                self.mask = label_mask(run, &mut self.breaks);
            }
            return true;
        }
        let offset = byte - self.start;
        if self.end - self.start <= SHORT {
            self.mask & (1u64 << offset) != 0
        } else {
            self.breaks.binary_search(&offset).is_ok()
        }
    }
}
#[cfg(test)]
#[path = "../../../tests/unit/words.rs"]
mod tests;
