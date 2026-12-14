//! Windows API: obszar roboczy monitora, DPI, wyszukiwanie okna Groka, "zawsze na wierzchu".
use crate::logic::Rect;

#[cfg(windows)]
mod imp {
    use super::Rect;
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, HDC, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetCursorPos, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
        GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetWindowPos, GW_OWNER, GWL_EXSTYLE,
        GWL_STYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_sys::Win32::Foundation::{CloseHandle, SYSTEMTIME};
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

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

    #[derive(Clone, Debug)]
    pub struct GrokScan {
        pub present: bool,
        /// okna, ktorych tytul pasuje do Groka, z decyzja (do dziennika)
        pub lines: Vec<String>,
    }

    unsafe fn window_text(hwnd: HWND) -> String {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 { return String::new(); }
        let mut buf = vec![0u16; (len + 1) as usize];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
        if n > 0 { String::from_utf16_lossy(&buf[..n as usize]) } else { String::new() }
    }

    unsafe fn class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let n = GetClassNameW(hwnd, buf.as_mut_ptr(), 256);
        if n > 0 { String::from_utf16_lossy(&buf[..n as usize]) } else { String::new() }
    }

    unsafe fn process_exe(pid: u32) -> String {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() { return String::new(); }
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(h);
        if ok == 0 { return String::new(); }
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        full.rsplit(['\\', '/']).next().unwrap_or("").to_string()
    }

    unsafe fn is_cloaked(hwnd: HWND) -> bool {
        let mut cloaked: u32 = 0;
        let hr = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32);
        hr == 0 && cloaked != 0
    }

    struct ScanCtx { own_pid: u32, screens: Vec<Rect>, out: GrokScan }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let s = &mut *(lparam as *mut ScanCtx);
        let title = window_text(hwnd);
        if title.is_empty() || !crate::logic::is_grok_title(&title) { return 1; }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == s.own_pid { return 1; }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut r);
        let info = crate::logic::WinInfo {
            title: title.clone(),
            class: class_name(hwnd),
            exe: process_exe(pid),
            visible: IsWindowVisible(hwnd) != 0,
            cloaked: is_cloaked(hwnd),
            minimized: IsIconic(hwnd) != 0,
            tool_window: ex & WS_EX_TOOLWINDOW != 0,
            app_window: ex & WS_EX_APPWINDOW != 0,
            has_owner: !GetWindow(hwnd, GW_OWNER).is_null(),
            has_caption: style & WS_CAPTION == WS_CAPTION,
            rect: Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top },
        };
        let reason = crate::logic::grok_reject_reason(&info, &s.screens);
        if reason.is_none() { s.out.present = true; }
        s.out.lines.push(format!(
            "{} tytul=\"{}\" klasa=\"{}\" exe=\"{}\" pid={} widoczne={} zasloniete={} zminimalizowane={} prostokat=({},{} {}x{})",
            match reason { None => "PASUJE  ", Some(_) => "pominieto" },
            info.title, info.class, info.exe, pid, info.visible, info.cloaked, info.minimized,
            info.rect.x, info.rect.y, info.rect.w, info.rect.h
        ) + &reason.map(|x| format!(" powod: {}", x)).unwrap_or_default());
        1
    }

    unsafe extern "system" fn monitor_cb(_m: HMONITOR, _dc: HDC, r: *mut RECT, lparam: LPARAM) -> BOOL {
        let v = &mut *(lparam as *mut Vec<Rect>);
        let r = &*r;
        v.push(Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top });
        1
    }

    unsafe extern "system" fn work_cb(m: HMONITOR, _dc: HDC, _r: *mut RECT, lparam: LPARAM) -> BOOL {
        let v = &mut *(lparam as *mut Vec<Rect>);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(m, &mut mi) != 0 {
            let w = mi.rcWork;
            v.push(Rect { x: w.left, y: w.top, w: w.right - w.left, h: w.bottom - w.top });
        }
        1
    }

    /// Prostokaty wszystkich monitorow i ich obszary robocze (w tej samej kolejnosci).
    pub fn all_monitors() -> (Vec<Rect>, Vec<Rect>) {
        let mut screens: Vec<Rect> = Vec::new();
        let mut works: Vec<Rect> = Vec::new();
        unsafe {
            EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(monitor_cb), &mut screens as *mut Vec<Rect> as LPARAM);
            EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(work_cb), &mut works as *mut Vec<Rect> as LPARAM);
        }
        (screens, works)
    }

    pub fn scan_grok() -> GrokScan {
        let mut screens: Vec<Rect> = Vec::new();
        unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(monitor_cb), &mut screens as *mut Vec<Rect> as LPARAM) };
        let mut ctx = ScanCtx { own_pid: std::process::id(), screens, out: GrokScan { present: false, lines: Vec::new() } };
        unsafe { EnumWindows(Some(enum_cb), &mut ctx as *mut ScanCtx as LPARAM) };
        ctx.out
    }

    pub fn log_path() -> Option<std::path::PathBuf> {
        std::env::var_os("LOCALAPPDATA").map(|p| std::path::PathBuf::from(p).join("Zasobnik").join("zasobnik.log"))
    }

    pub fn log_line(text: &str) {
        use std::io::Write;
        let Some(path) = log_path() else { return };
        if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
        // maly dziennik: po 200 KB zaczynamy od nowa (stary zostaje jako zasobnik.old.log)
        if std::fs::metadata(&path).map(|m| m.len() > 200_000).unwrap_or(false) {
            let _ = std::fs::rename(&path, path.with_file_name("zasobnik.old.log"));
        }
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
        let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
        // czas lokalny przez GetLocalTime
        unsafe { GetLocalTime(&mut st) };
        let stamp = if st.wYear > 0 {
            format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond)
        } else { format!("{}", secs) };
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "[{}] {}", stamp, text);
        }
    }

    pub fn open_log() {
        let Some(path) = log_path() else { return };
        if !path.exists() { log_line("dziennik utworzony"); }
        let _ = std::process::Command::new("notepad.exe").arg(&path).spawn();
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
    pub fn all_monitors() -> (Vec<Rect>, Vec<Rect>) { let r = Rect { x: 0, y: 0, w: 1920, h: 1080 }; (vec![r], vec![Rect { h: 1040, ..r }]) }
    #[derive(Clone, Debug)]
    pub struct GrokScan { pub present: bool, pub lines: Vec<String> }
    pub fn scan_grok() -> GrokScan { GrokScan { present: true, lines: vec![] } }
    pub fn log_line(_t: &str) {}
    pub fn open_log() {}
    pub fn force_topmost(_hwnd: *mut std::ffi::c_void) {}
    pub fn autostart_enabled() -> bool { false }
    pub fn set_autostart(_on: bool) -> bool { false }
}

pub use imp::*;
