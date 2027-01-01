//! Open windows, grouped the way the taskbar groups them.
use super::util::*;
use windows::{
    Win32::{
        Foundation::*, Graphics::Dwm::*, Storage::{EnhancedStorage::PKEY_AppUserModel_ID, Packaging::Appx::GetApplicationUserModelId},
        System::{Com::StructuredStorage::PropVariantToStringAlloc, Com::CoTaskMemFree, Threading::*},
        UI::{Shell::PropertiesSystem::*, WindowsAndMessaging::*},
    },
    core::*,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Win { pub hwnd: isize, pub title: String, pub app: String, pub exe: String, pub min: bool }

pub fn list() -> Vec<Win> {
    extern "system" fn each(h: HWND, l: LPARAM) -> BOOL { unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) }; true.into() }
    let mut all: Vec<HWND> = vec![];
    unsafe { let _ = EnumWindows(Some(each), LPARAM((&raw mut all) as isize)); }
    let me = std::process::id();
    all.into_iter().filter(|h| on_taskbar(*h) && pid_of(*h) != me).filter_map(describe).collect()
}

fn on_taskbar(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() { return false }
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        if !ex.contains(WS_EX_APPWINDOW) {
            if ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE) { return false }
            if GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) { return false }
        }
        // windows on other virtual desktops and suspended Store apps are "cloaked"
        !cloaked(h) && !matches!(class_of(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow")
    }
}

/// The window whose button stands for this one: itself, or else the nearest of its owners that has a button.
pub fn with_button(h: HWND) -> HWND {
    unsafe {
        let mut at = GetAncestor(h, GA_ROOT);
        while !on_taskbar(at) || title(at).is_none() {
            match GetWindow(at, GW_OWNER) { Ok(o) if !o.is_invalid() => at = o, _ => return GetAncestor(h, GA_ROOTOWNER) }
        }
        at
    }
}

fn title(h: HWND) -> Option<String> {
    let mut b = [0u16; 512];
    // InternalGetWindowText never waits for the window, so a hung program cannot stall us
    let n = unsafe { InternalGetWindowText(h, &mut b) };
    (n > 0).then(|| String::from_utf16_lossy(&b[..n as usize]))
}
fn describe(h: HWND) -> Option<Win> {
    let title = title(h)?;
    let pid = pid_of(h);
    let exe = exe_of(pid).unwrap_or_default();
    let app = window_id(h).or_else(|| process_id(pid)).unwrap_or_else(|| exe.clone());
    if app.is_empty() { return None }
    Some(Win { hwnd: h.0 as isize, title, app, exe, min: unsafe { IsIconic(h).as_bool() } })
}

fn window_id(h: HWND) -> Option<String> {
    unsafe {
        let s: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let v = s.GetValue(&PKEY_AppUserModel_ID).ok()?;
        if v.is_empty() { return None }
        let p = PropVariantToStringAlloc(&v).ok()?;
        let t = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        t.filter(|t| !t.is_empty())
    }
}
fn process_id(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = [0u16; 256];
        let mut n = 256;
        let r = GetApplicationUserModelId(p, &mut n, Some(PWSTR(b.as_mut_ptr())));
        let _ = CloseHandle(p);
        (r == ERROR_SUCCESS && n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1]))
    }
}

/// Brings a window forward without ever waiting for its program.
pub fn show(h: isize) {
    let h = hwnd(h);
    unsafe {
        if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
        let h = GetLastActivePopup(h);
        if !SetForegroundWindow(h).as_bool() { super::shell::claim_input(); let _ = SetForegroundWindow(h); }
    }
}
pub fn minimise(h: isize) { unsafe { let _ = ShowWindowAsync(hwnd(h), SW_MINIMIZE); } }
pub fn close(h: isize) { unsafe { let _ = AllowSetForegroundWindow(pid_of(hwnd(h))); let _ = PostMessageW(Some(hwnd(h)), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)); } }

fn cloaked(h: HWND) -> bool {
    let mut c = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut u32 as *mut _, 4) }.is_ok() && c != 0
}

/// True when the top window on this screen covers all of it, taskbar included. It need not have
/// the keyboard: a film on one screen stays clear while you work on the other.
pub fn full_screen(on: &RECT) -> bool {
    unsafe {
        let mut next = GetTopWindow(None).ok();
        while let Some(h) = next.filter(|h| !h.is_invalid()) {
            next = GetWindow(h, GW_HWNDNEXT).ok();
            let mut r = RECT::default();
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || GetWindowRect(h, &mut r).is_err() { continue }
            // only what lies on this screen, and nothing as small as a label or icon
            let (w, t) = (r.right.min(on.right) - r.left.max(on.left), r.bottom.min(on.bottom) - r.top.max(on.top));
            if w < 200 || t < 200 { continue }
            // overlays that clicks pass through, and helpers that never take the keyboard
            if GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & (WS_EX_TRANSPARENT.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 { continue }
            if cloaked(h) || pid_of(h) == std::process::id() { continue }
            if matches!(class_of(h).as_str(), "Progman" | "WorkerW") { return false }
            if matches!(class_of(h).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow" | "WindowsDashboard" | "ControlCenterWindow" | "ForegroundStaging" | "MultitaskingViewFrame") { continue }
            // a maximised window with borders overhangs the screen but stops above the taskbar
            return r.left <= on.left && r.top <= on.top && r.right >= on.right && r.bottom >= on.bottom
                && !(IsZoomed(h).as_bool() && GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0);
        }
        false
    }
}
