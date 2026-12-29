//! Makes Explorer's taskbars invisible and brings them back.
//! They stay in place, so Windows keeps reserving their space and nothing on the desktop moves.
use super::util::*;
use windows::{Win32::{Foundation::*, UI::WindowsAndMessaging::*}, core::*};

/// Explorer's own taskbars, main screen first. Never our tray window, which shares the class name.
pub fn bars() -> Vec<HWND> {
    let mut v = vec![];
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut last = None;
        while let Ok(h) = unsafe { FindWindowExW(None, last, class, None) } {
            if h.is_invalid() || v.len() > 32 { break }
            last = Some(h);
            if exe_of(pid_of(h)).is_some_and(|e| e.to_lowercase().ends_with("\\explorer.exe")) { v.push(h) }
        }
    }
    v
}

pub fn hide() -> usize {
    let b = bars();
    for h in &b { unsafe {
        let ex = GetWindowLongPtrW(*h, GWL_EXSTYLE);
        SetWindowLongPtrW(*h, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
        let _ = SetLayeredWindowAttributes(*h, COLORREF(0), 0, LWA_ALPHA);
    } }
    b.len()
}

/// Safe to call at any time, any number of times.
pub fn restore() -> usize {
    let b = bars();
    for h in &b { unsafe {
        let ex = GetWindowLongPtrW(*h, GWL_EXSTYLE);
        if ex & WS_EX_LAYERED.0 as isize != 0 {
            let _ = SetLayeredWindowAttributes(*h, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongPtrW(*h, GWL_EXSTYLE, ex & !(WS_EX_LAYERED.0 as isize));
        }
        let _ = ShowWindowAsync(*h, SW_SHOWNA);
    } }
    b.len()
}

/// True when every one of Explorer's taskbars is invisible.
pub fn all_hidden() -> bool {
    bars().iter().all(|h| unsafe {
        let (mut a, mut f) = (255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
        GetWindowLongPtrW(*h, GWL_EXSTYLE) & WS_EX_LAYERED.0 as isize != 0 && GetLayeredWindowAttributes(*h, None, Some(&mut a), Some(&mut f)).is_ok() && f.contains(LWA_ALPHA) && a == 0
    })
}
