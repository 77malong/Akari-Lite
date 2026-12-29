//! Send only a user-requested chat line, while the actual game owns focus.
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
    UI::{
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    },
};
static SENDING: AtomicBool = AtomicBool::new(false);
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        SENDING.store(false, Ordering::Release);
    }
}
fn foreground() -> Option<u32> {
    // SAFETY: query only, buffer size is in u16, handle is closed on both paths.
    unsafe {
        let win = GetForegroundWindow();
        if win.is_null() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(win, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(process);
        (ok != 0
            && String::from_utf16_lossy(&buf[..n as usize])
                .to_ascii_lowercase()
                .ends_with("\\league of legends.exe"))
        .then_some(pid)
    }
}
fn key(pid: u32, units: &[u16]) -> Result<(), String> {
    if foreground() != Some(pid) {
        return Err("游戏已切至后台，已停止发送".into());
    }
    let mut events = Vec::new();
    for &ch in units {
        for flag in [0, KEYEVENTF_KEYUP] {
            let ki = KEYBDINPUT {
                wVk: if ch == 0 { VK_RETURN } else { 0 },
                wScan: ch,
                dwFlags: flag | if ch != 0 { KEYEVENTF_UNICODE } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            };
            events.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki },
            });
        }
    }
    // SAFETY: all INPUTs initialized, buffer lives through this call.
    let n = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    if n == events.len() as u32 {
        Ok(())
    } else {
        Err("系统未允许发送按键".into())
    }
}
pub async fn send(text: &str) -> Result<(), String> {
    if SENDING.swap(true, Ordering::AcqRel) {
        return Err("正在发送".into());
    }
    let _guard = Guard;
    let pid = foreground().ok_or("请让游戏处于前台，再使用发送快捷键")?;
    key(pid, &[0])?;
    tokio::time::sleep(Duration::from_millis(85)).await;
    key(pid, &text.encode_utf16().collect::<Vec<_>>())?;
    tokio::time::sleep(Duration::from_millis(45)).await;
    key(pid, &[0])
}
