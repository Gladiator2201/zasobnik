//! Windows API: obszar roboczy monitora, DPI, wyszukiwanie okna Groka, "zawsze na wierzchu".
use crate::logic::Rect;

#[cfg(windows)]
mod imp {
    use super::Rect;
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetCursorPos, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
        IsWindowVisible, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };

    pub fn cursor_pos() -> (i32, i32) {
        let mut p = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p) };
        (p.x, p.y)
    }

    pub fn work_area_at(x: i32, y: i32) -> (Rect, f64) {
        unsafe {
            let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            let mut r = Rect { x: 0, y: 0, w: 1280, h: 720 };
            if GetMonitorInfoW(mon, &mut mi) != 0 {
                let w: RECT = mi.rcWork;
                r = Rect { x: w.left, y: w.top, w: w.right - w.left, h: w.bottom - w.top };
            }
            let (mut dx, mut dy) = (96u32, 96u32);
            let scale = if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx > 0 {
                dx as f64 / 96.0
            } else { 1.0 };
            (r, scale)
        }
    }

    struct Search { own_pid: u32, found: bool }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let s = &mut *(lparam as *mut Search);
        if IsWindowVisible(hwnd) == 0 { return 1; }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == s.own_pid { return 1; }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 { return 1; }
        let mut buf = vec![0u16; (len + 1) as usize];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
        if n > 0 {
            let title = String::from_utf16_lossy(&buf[..n as usize]);
            if crate::logic::is_grok_title(&title) { s.found = true; return 0; }
        }
        1
    }

    pub fn grok_window_present() -> bool {
        let mut s = Search { own_pid: std::process::id(), found: false };
        unsafe { EnumWindows(Some(enum_cb), &mut s as *mut Search as LPARAM) };
        s.found
    }

    pub fn force_topmost(hwnd: *mut c_void) {
        unsafe {
            SetWindowPos(hwnd as HWND, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    // ---- autostart: HKCU\Software\Microsoft\Windows\CurrentVersion\Run (bez uprawnien administratora)
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
    };
    const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_NAME: &str = "Zasobnik na prompty";
    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

    pub fn autostart_enabled() -> bool {
        let (k, n) = (wide(RUN_KEY), wide(RUN_NAME));
        let mut size = 0u32;
        unsafe {
            RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), RRF_RT_REG_SZ,
                std::ptr::null_mut(), std::ptr::null_mut(), &mut size) == 0
        }
    }

    pub fn set_autostart(on: bool) -> bool {
        let (k, n) = (wide(RUN_KEY), wide(RUN_NAME));
        unsafe {
            if on {
                let exe = match std::env::current_exe() { Ok(p) => p, Err(_) => return false };
                let cmd = wide(&format!("\"{}\" --autostart", exe.display()));
                RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), REG_SZ,
                    cmd.as_ptr() as *const c_void, (cmd.len() * 2) as u32) == 0
            } else {
                let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr());
                r == 0 || r == 2
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Rect;
    pub fn cursor_pos() -> (i32, i32) { (0, 0) }
    pub fn work_area_at(_x: i32, _y: i32) -> (Rect, f64) { (Rect { x: 0, y: 0, w: 1920, h: 1040 }, 1.0) }
    pub fn grok_window_present() -> bool { true }
    pub fn force_topmost(_hwnd: *mut std::ffi::c_void) {}
    pub fn autostart_enabled() -> bool { false }
    pub fn set_autostart(_on: bool) -> bool { false }
}

pub use imp::*;
