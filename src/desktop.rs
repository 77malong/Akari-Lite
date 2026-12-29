//! Win32 tray and user-selected global shortcuts, separate from the drawing loop.
use crate::state::Bus;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    ptr::{null, null_mut},
    sync::mpsc,
    thread,
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};
const TRAY: u32 = WM_APP + 41;
const KEYS: u32 = WM_APP + 42;
const OPEN: u32 = WM_APP + 43;
const CLASS: *const u16 = w!("AkariNativeDesktopHost020");
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
        uCallbackMessage: TRAY,
        ..Default::default()
    };
    data.hIcon = unsafe { LoadIconW(GetModuleHandleW(null()), 1usize as *const u16) };
    let title = wide("Akari Native");
    data.szTip[..title.len()].copy_from_slice(&title);
    data
}
// Hotkey IDs are offsets from Ctrl+F5. Keep Ctrl+F9/F10 stable.
const HOTKEYS: [i32; 4] = [1, 2, 4, 5];
fn send(bus: &Bus, id: usize) {
    let op = match id {
        1 => "show",
        2 => "select",
        4 => "send",
        5 => "cancel",
        6 => "center",
        7 => "quit",
        8 => "toggle",
        _ => return,
    };
    bus.send(
        op,
        1,
        if id == 8 {
            "auto".into()
        } else {
            String::new()
        },
    )
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: this window lives on the tray thread; bus is pinned on its stack
    // between CreateWindowExW and DestroyWindow. No pointer is retained in UI callbacks.
    unsafe {
        let bus = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Bus;
        if bus.is_null() {
            return DefWindowProcW(hwnd, msg, w, l);
        }
        let bus = &*bus;
        match msg {
            TRAY if l as u32 == WM_LBUTTONUP => send(bus, 1),
            TRAY if l as u32 == WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                if menu.is_null() {
                    return 0;
                }
                for (id, label) in [
                    (1, "打开 Akari Native"),
                    (2, "选人助手"),
                    (8, "切换自动接受"),
                    (6, "重置窗口位置"),
                    (7, "退出"),
                ] {
                    AppendMenuW(menu, MF_STRING, id, wide(label).as_ptr());
                }
                let mut pos = POINT::default();
                GetCursorPos(&mut pos);
                SetForegroundWindow(hwnd);
                let command = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    pos.x,
                    pos.y,
                    0,
                    hwnd,
                    null(),
                ) as usize;
                DestroyMenu(menu);
                send(bus, command)
            }
            OPEN => send(bus, 1),
            WM_HOTKEY if (101..=109).contains(&w) => {
                bus.send("send-slot", (w - 100) as i32, String::new())
            }
            WM_HOTKEY => send(bus, w),
            KEYS => {
                let mut blocked = vec![];
                for i in HOTKEYS {
                    UnregisterHotKey(hwnd, i);
                    if w == 1
                        && RegisterHotKey(
                            hwnd,
                            i,
                            MOD_CONTROL | MOD_NOREPEAT,
                            VK_F6 as u32 + (i as u32 - 1),
                        ) == 0
                    {
                        blocked.push(format!("Ctrl+F{}", 5 + i))
                    }
                }
                for digit in 1..=9 {
                    UnregisterHotKey(hwnd, 100 + digit);
                    if w == 1
                        && (l as u32) & (1 << digit) != 0
                        && RegisterHotKey(
                            hwnd,
                            100 + digit,
                            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                            0x30 + digit as u32,
                        ) == 0
                    {
                        blocked.push(format!("Ctrl+Alt+{digit}"))
                    }
                }
                if !blocked.is_empty() {
                    bus.post(move |s| s.tip(format!("快捷键已占用 · {}", blocked.join("、"))))
                }
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
            }
            WM_DESTROY => {
                for i in 101..=109 {
                    UnregisterHotKey(hwnd, i);
                }
                for i in HOTKEYS {
                    UnregisterHotKey(hwnd, i);
                }
                Shell_NotifyIconW(NIM_DELETE, &tray_data(hwnd));
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        0
    }
}
pub fn existing() -> bool {
    unsafe {
        let h = FindWindowW(CLASS, null());
        if h.is_null() {
            return false;
        }
        PostMessageW(h, OPEN, 0, 0);
        true
    }
}
pub struct Tray {
    handle: usize,
    worker: Option<thread::JoinHandle<()>>,
}
impl Tray {
    pub fn new(bus: Bus, test: bool) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        let worker = thread::spawn(move || unsafe {
            let instance = GetModuleHandleW(null());
            let class = if test {
                w!("AkariNativeOfflineWindowTest")
            } else {
                CLASS
            };
            let wc = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: class,
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 {
                return;
            }
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                class,
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if hwnd.is_null() {
                return;
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, &bus as *const Bus as isize);
            if Shell_NotifyIconW(NIM_ADD, &tray_data(hwnd)) == 0 {
                DestroyWindow(hwnd);
                return;
            }
            let _ = tx.send(hwnd as usize);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            UnregisterClassW(class, instance);
            drop(bus);
        });
        Some(Self {
            handle: rx.recv().ok()?,
            worker: Some(worker),
        })
    }
    #[cfg(test)]
    pub fn exercise_click(&self) {
        unsafe {
            PostMessageW(self.handle as HWND, TRAY, 1, WM_LBUTTONUP as isize);
        }
    }
    pub fn keys(&self, enabled: bool, mask: u32) {
        unsafe {
            PostMessageW(self.handle as HWND, KEYS, enabled as usize, mask as isize);
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            PostMessageW(self.handle as HWND, WM_CLOSE, 0, 0);
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn hwnd(win: &slint::Window) -> Option<HWND> {
    let handle = win.window_handle();
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(w) => Some(w.hwnd.get() as HWND),
        _ => None,
    }
}
pub fn frame(win: &slint::Window, command: i32) {
    let Some(h) = hwnd(win) else { return };
    unsafe {
        match command {
            0 => {
                ReleaseCapture();
                PostMessageW(
                    h,
                    WM_NCLBUTTONDOWN,
                    HTCAPTION as usize,
                    GetMessagePos() as isize,
                );
            }
            1 => win.set_minimized(true),
            2 => win.set_maximized(!win.is_maximized()),
            3 => {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            4 => {
                ReleaseCapture();
                PostMessageW(h, WM_SYSCOMMAND, (SC_SIZE + WMSZ_BOTTOMRIGHT) as usize, 0);
            }
            _ => (),
        }
    }
}
pub fn place(win: &slint::Window, right: bool) {
    let mut size = win.size();
    let mut area = RECT::default();
    unsafe {
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0) == 0 {
            return;
        }
        let available = slint::PhysicalSize::new(
            ((area.right - area.left - 32).max(1) as u32).min(size.width),
            ((area.bottom - area.top - 62).max(1) as u32).min(size.height),
        );
        if available != size {
            win.set_size(available);
            size = available
        }
        let x = if right {
            area.right - size.width as i32 - 28
        } else {
            (area.right + area.left - size.width as i32) / 2
        };
        let y = if right {
            area.top + 12
        } else {
            (area.top + area.bottom - size.height as i32) / 2
        };
        win.set_position(slint::PhysicalPosition::new(
            x.max(area.left),
            y.max(area.top),
        ))
    }
}
#[cfg(test)]
pub fn check_popup(win: &slint::Window) -> bool {
    let Some(h) = hwnd(win) else { return false };
    let style = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32;
    style & WS_EX_TOPMOST != 0
}
pub fn foreground() -> usize {
    unsafe { GetForegroundWindow() as usize }
}
pub fn restore_focus(win: &slint::Window, old: usize) {
    if old != 0 && hwnd(win).is_some_and(|h| h as usize == foreground()) {
        unsafe {
            SetForegroundWindow(old as HWND);
        }
    }
}
pub fn focus(win: &slint::Window) {
    win.set_minimized(false);
    if let Some(h) = hwnd(win) {
        unsafe {
            SetForegroundWindow(h);
        }
    }
}
pub fn message(msg: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(msg).as_ptr(),
            w!("Akari Native"),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(test)]
#[path = "../tests/unit/desktop.rs"]
mod tests;
