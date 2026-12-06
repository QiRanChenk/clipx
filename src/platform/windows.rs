use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, RECT};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits,
    ClientToScreen, GetMonitorInfoW, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::StationsAndDesktops::{CloseDesktop, DESKTOP_SWITCHDESKTOP, OpenInputDesktop, DESKTOP_CONTROL_FLAGS};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL,
    VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, GUITHREADINFO, GWL_EXSTYLE, GetGUIThreadInfo, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_NOACTIVATE, GetCursorPos, GetForegroundWindow, GetIconInfo, GetWindowRect,
    GetWindowTextLengthW, GetWindowThreadProcessId, HICON, ICONINFO, IsWindowVisible, PrivateExtractIconsW,
    SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos,
};
use windows::core::{BOOL, PCWSTR};

use super::{Anchor, FrontApp, PasteBlock};

static PREV_FOREGROUND: AtomicIsize = AtomicIsize::new(0);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn preferred_language() -> Option<String> {
    let lang = unsafe { GetUserDefaultUILanguage() };
    // PRIMARYLANGID == LANG_CHINESE (0x04)
    Some(if lang & 0x3ff == 0x04 { "zh".into() } else { "en".into() })
}

fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn file_description(path: &str) -> Option<String> {
    unsafe {
        let w = wide(path);
        let size = GetFileVersionInfoSizeW(PCWSTR(w.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(w.as_ptr()), Some(0), size, data.as_mut_ptr() as *mut _).ok()?;
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        let q = wide("\\VarFileInfo\\Translation");
        if !VerQueryValueW(data.as_ptr() as *const _, PCWSTR(q.as_ptr()), &mut ptr, &mut len).as_bool() || len < 4 {
            return None;
        }
        let pair = std::slice::from_raw_parts(ptr as *const u16, 2);
        let q = wide(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", pair[0], pair[1]));
        if !VerQueryValueW(data.as_ptr() as *const _, PCWSTR(q.as_ptr()), &mut ptr, &mut len).as_bool() || len == 0 {
            return None;
        }
        let s = std::slice::from_raw_parts(ptr as *const u16, len as usize);
        let s = String::from_utf16_lossy(s).trim_end_matches('\0').trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }
}

fn app_for_pid(pid: u32) -> Option<FrontApp> {
    let path = process_path(pid)?;
    let stem = std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let name = file_description(&path).unwrap_or_else(|| {
        let mut c = stem.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    });
    Some(FrontApp { key: path.to_lowercase(), name, path, pid: pid as i64 })
}

pub fn frontmost_app() -> Option<FrontApp> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        app_for_pid(pid)
    }
}

pub fn own_app_key() -> String {
    app_for_pid(unsafe { GetCurrentProcessId() }).map(|a| a.key).unwrap_or_default()
}

pub fn running_apps() -> Vec<FrontApp> {
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let pids = &mut *(lparam.0 as *mut Vec<u32>);
            if IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 {
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if !pids.contains(&pid) {
                    pids.push(pid);
                }
            }
        }
        BOOL(1)
    }
    let mut pids: Vec<u32> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut pids as *mut _ as isize));
    }
    let own = unsafe { GetCurrentProcessId() };
    let mut out: Vec<FrontApp> = Vec::new();
    for pid in pids.into_iter().filter(|p| *p != own) {
        if let Some(a) = app_for_pid(pid) {
            if !out.iter().any(|o| o.key == a.key) {
                out.push(a);
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

unsafe fn hicon_to_image(icon: HICON, size: i32) -> Option<image::RgbaImage> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let dc = CreateCompatibleDC(None);
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buf = vec![0u8; (size * size * 4) as usize];
        let lines = GetDIBits(dc, info.hbmColor, 0, size as u32, Some(buf.as_mut_ptr() as *mut _), &mut bmi, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
        }
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
        }
        if lines == 0 {
            return None;
        }
        let has_alpha = buf.chunks(4).any(|p| p[3] != 0);
        for p in buf.chunks_mut(4) {
            p.swap(0, 2); // BGRA -> RGBA
            if !has_alpha {
                p[3] = 255;
            }
        }
        image::RgbaImage::from_raw(size as u32, size as u32, buf)
    }
}

pub fn save_app_icon(path: &str, out: &std::path::Path) -> bool {
    if path.is_empty() {
        return false;
    }
    unsafe {
        let w = wide(path);
        let mut name = [0u16; 260];
        for (i, c) in w.iter().take(259).enumerate() {
            name[i] = *c;
        }
        let mut icon = [HICON::default()];
        let n = PrivateExtractIconsW(&name, 0, 64, 64, Some(&mut icon), None, 0);
        if n == 0 || icon[0].is_invalid() {
            return false;
        }
        let img = hicon_to_image(icon[0], 64);
        let _ = DestroyIcon(icon[0]);
        match img {
            Some(img) => super::save_icon_png(image::DynamicImage::ImageRgba8(img), out),
            None => false,
        }
    }
}

/// HMONITOR under the cursor; matches gpui's Windows `DisplayId`.
pub fn cursor_display_id() -> Option<u64> {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p).ok()?;
        let m = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        if m.is_invalid() { None } else { Some(m.0 as usize as u64) }
    }
}

pub fn needs_accessibility() -> bool {
    false
}

pub fn accessibility_trusted(_prompt: bool) -> bool {
    true
}

pub fn open_accessibility_settings() {}

pub fn screen_locked() -> bool {
    unsafe {
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_SWITCHDESKTOP) {
            Ok(d) => {
                let _ = CloseDesktop(d);
                false
            }
            Err(_) => true,
        }
    }
}

pub fn remember_foreground() {
    let h = unsafe { GetForegroundWindow() };
    PREV_FOREGROUND.store(h.0 as isize, Ordering::SeqCst);
}

pub fn restore_foreground() {
    let h = PREV_FOREGROUND.load(Ordering::SeqCst);
    if h != 0 {
        unsafe {
            let _ = SetForegroundWindow(HWND(h as *mut _));
        }
    }
}

fn token_elevated(process: HANDLE) -> Option<bool> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let mut elev = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let r = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elev as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        );
        let _ = CloseHandle(token);
        r.ok()?;
        Some(elev.TokenIsElevated != 0)
    }
}

pub fn can_paste() -> Result<(), PasteBlock> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return Err(PasteBlock::NoTarget);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return Err(PasteBlock::NoTarget);
        }
        let ours = token_elevated(GetCurrentProcess()).unwrap_or(false);
        let theirs = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(h) => {
                let e = token_elevated(h);
                let _ = CloseHandle(h);
                e
            }
            Err(_) => None,
        };
        // Can't even open the token of the target: almost always an elevated process.
        if !ours && theirs.unwrap_or(true) {
            return Err(PasteBlock::Elevated);
        }
        Ok(())
    }
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub fn simulate_paste() {
    let mut inputs = Vec::new();
    // Release modifiers the user may still be holding (e.g. Shift from ⇧↵).
    for vk in [VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN] {
        inputs.push(key(vk, true));
    }
    inputs.push(key(VK_CONTROL, false));
    inputs.push(key(VK_V, false));
    inputs.push(key(VK_V, true));
    inputs.push(key(VK_CONTROL, true));
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn focus_released() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid != GetCurrentProcessId()
    }
}

/// Hand the foreground back to the user's app while our window stays visible.
pub fn yield_focus(_window: &gpui::Window) {
    restore_foreground();
}

fn hwnd_of(window: &gpui::Window) -> Option<HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// Sticky notes must never take the foreground, so clicks keep the caret in the user's app.
pub fn make_no_activate(window: &gpui::Window) {
    if let Some(hwnd) = hwnd_of(window) {
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE.0 as isize);
        }
    }
}

fn logical_anchor(x: i32, y: i32, w: i32, h: i32) -> Option<Anchor> {
    unsafe {
        let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        if m.is_invalid() {
            return None;
        }
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let scale = dx as f32 / 96.0;
        Some(Anchor {
            display: m.0 as usize as u64,
            x: x as f32 / scale,
            y: y as f32 / scale,
            w: w as f32 / scale,
            h: h as f32 / scale,
        })
    }
}

/// Text caret of the foreground thread (works for Win32 / WPF / many editors;
/// Chromium-based apps don't expose it and fall back to the mouse).
pub fn caret_anchor() -> Option<Anchor> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return None;
        }
        let tid = GetWindowThreadProcessId(fg, None);
        let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(tid, &mut info).ok()?;
        if info.hwndCaret.0.is_null() {
            return None;
        }
        let r = info.rcCaret;
        if r.bottom <= r.top {
            return None;
        }
        let mut p = POINT { x: r.left, y: r.top };
        if !ClientToScreen(info.hwndCaret, &mut p).as_bool() {
            return None;
        }
        logical_anchor(p.x, p.y, (r.right - r.left).max(1), r.bottom - r.top)
    }
}

pub fn pointer_anchor() -> Option<Anchor> {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p).ok()?;
        logical_anchor(p.x, p.y, 1, 16)
    }
}

pub fn set_window_width_centered(window: &gpui::Window, width: f32) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::Win32(h) = handle.as_raw() else { return };
    let hwnd = h.hwnd.get() as isize;
    let scale = window.scale_factor();
    // From another thread + SWP_ASYNCWINDOWPOS the move is posted to the window's
    // own message loop instead of re-entering gpui synchronously.
    std::thread::spawn(move || unsafe {
        let hwnd = HWND(hwnd as *mut _);
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_err() {
            return;
        }
        let cur_w = r.right - r.left;
        let new_w = (width * scale).round() as i32;
        let mut x = r.left + (cur_w - new_w) / 2;
        let m = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut mi).as_bool() {
            x = x.min(mi.rcWork.right - new_w - 8).max(mi.rcWork.left + 8);
        }
        let _ = SetWindowPos(hwnd, None, x, r.top, new_w, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
    });
}
