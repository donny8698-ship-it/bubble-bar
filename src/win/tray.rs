//! The notification area. Programs send icon requests to a window called Shell_TrayWnd;
//! ours sits in front of Explorer's, notes each request and passes it on unchanged.
use super::{icons::{self, Image}, taskbar, util::*};
use crate::core::trayproto::{self, Verb};
use std::{cell::RefCell, collections::BTreeMap, sync::mpsc::Sender};
use windows::{Win32::{Foundation::*, System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW}, UI::{Shell::*, WindowsAndMessaging::*}}, core::*};

pub type Key = (u32, u32, u128);
#[derive(Clone)]
pub struct Icon { pub key: Key, pub hwnd: u32, pub uid: u32, pub callback: u32, pub version: u32, pub tip: String, pub hidden: bool, pub exe: String, pub order: u32, pub image: Option<Image>, pub image_no: u32 }

struct Host { icons: BTreeMap<Key, Icon>, send: Sender<Vec<Icon>>, wake: Wake, next: u32, dirty: bool }
thread_local! { static REAL: std::cell::Cell<isize> = const { std::cell::Cell::new(0) }; }
thread_local! { static HOST: RefCell<Option<Host>> = const { RefCell::new(None) }; }

pub fn start(send: Sender<Vec<Icon>>, wake: Wake) {
    std::thread::spawn(move || {
        HOST.with_borrow_mut(|h| *h = Some(Host { icons: BTreeMap::new(), send, wake, next: 0, dirty: false }));
        let _ = run();
    });
}

fn ask_again() { unsafe { let m = RegisterWindowMessageW(w!("TaskbarCreated")); let _ = SendNotifyMessageW(HWND_BROADCAST, m, WPARAM(0), LPARAM(0)); } }

fn run() -> Result<()> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("Shell_TrayWnd"), ..Default::default() });
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Shell_TrayWnd"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
        // programs running with fewer rights than us may still send icons
        let _ = ChangeWindowMessageFilterEx(h, WM_COPYDATA, MSGFLT_ALLOW, None);
        front(h);
        lend(h);
        SetTimer(Some(h), 1, 500, None);
        REAL.set(taskbar::bars().first().map_or(0, |b| b.0 as isize));
        ask_again();
        // some programs are slow to answer, or start with us at sign-in
        for (id, s) in [(2, 3), (3, 12), (4, 40)] { SetTimer(Some(h), id, s * 1000, None); }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
        Ok(())
    }
}
/// Programs showing progress or badges look up Explorer's button list through this property,
/// on whichever tray window they find first. Lending it to ours keeps those calls going to Explorer.
fn lend(h: HWND) {
    let Some(real) = taskbar::bars().first().copied() else { return };
    unsafe {
        // programs also look here to place their menus; the window itself is never shown
        let (mut r, mut o) = (RECT::default(), RECT::default());
        if GetWindowRect(real, &mut r).is_ok() && GetWindowRect(h, &mut o).is_ok() && r != o { let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); }
        let p = GetPropW(real, w!("TaskbandHWND"));
        if !p.is_invalid() && GetPropW(h, w!("TaskbandHWND")) != p { let _ = SetPropW(h, w!("TaskbandHWND"), Some(p)); }
    }
}
fn front(h: HWND) { unsafe { let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } }

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_COPYDATA => {
                let Some(c) = (l.0 as *const COPYDATASTRUCT).as_ref() else { return LRESULT(0) };
                let answer = forward(m, w, l);
                if c.dwData == 1 && !c.lpData.is_null() {
                    note(std::slice::from_raw_parts(c.lpData.cast(), c.cbData as usize));
                }
                answer
            }
            WM_TIMER => {
                if w.0 == 1 {
                    // Explorer's window must not get back in front of ours, or requests go straight to it
                    if FindWindowW(w!("Shell_TrayWnd"), None).ok() != Some(h) { front(h) }
                    // Explorer has restarted: programs gave their icons to its new taskbar, so ask again
                    let real = taskbar::bars().first().map_or(0, |b| b.0 as isize);
                    if real != 0 && REAL.replace(real) != real {
                        front(h);
                        for (id, ms) in [(5, 1000), (6, 5000)] { SetTimer(Some(h), id, ms, None); }
                    }
                    lend(h);
                    sweep();
                } else { let _ = KillTimer(Some(h), w.0); ask_again(); }
                LRESULT(0)
            }
            // requests meant for Explorer's own taskbar, such as "minimise everything"
            WM_COMMAND | WM_USER..=0x7FFF => forward(m, w, l),
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}
unsafe fn forward(m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(real) = taskbar::bars().first().copied() else { return LRESULT(0) };
    let mut o = 0usize;
    unsafe { if SendMessageTimeoutW(real, m, w, l, SMTO_ABORTIFHUNG, 1500, Some(&mut o)).0 != 0 { LRESULT(o as isize) } else { LRESULT(0) } }
}

/// Explorer's own volume, network and battery icons; the bar draws those itself.
fn is_systems(guid: u128) -> bool { matches!(guid as u32, 0x7820AE73..=0x7820AE75) && guid >> 32 == 0x9C5B_7DB6_1CE4_C182_4229_23E3 }

fn note(b: &[u8]) {
    let Some(r) = trayproto::decode(b) else { return };
    HOST.with_borrow_mut(|h| {
        let Some(h) = h else { return };
        let k = r.key();
        if is_systems(k.2) { return }
        if r.verb == Verb::Delete { h.dirty |= h.icons.remove(&k).is_some(); return }
        if !matches!(r.verb, Verb::Add | Verb::Modify | Verb::Version) { return }
        let added = !h.icons.contains_key(&k);
        if added {
            if r.verb == Verb::Version { return }
            h.next += 1;
            let exe = exe_of(pid_of(hwnd(r.hwnd as isize))).unwrap_or_default();
            h.icons.insert(k, Icon { key: k, hwnd: r.hwnd, uid: r.uid, callback: 0, version: 0, tip: String::new(), hidden: false, exe, order: h.next, image: None, image_no: 0 });
        }
        let i = h.icons.get_mut(&k).unwrap();
        let before = (i.image_no, i.hidden, i.tip.clone(), i.callback, i.version, i.uid, i.hwnd);
        if r.hwnd != 0 { i.hwnd = r.hwnd }
        i.uid = r.uid;
        if let Some(c) = r.callback { i.callback = c }
        if let Some(t) = r.tip { i.tip = t }
        if let Some(x) = r.hidden { i.hidden = x }
        if let Some(v) = r.version { i.version = v }
        if let Some(ic) = r.icon {
            // some programs send the same picture twice a second
            let new = if ic == 0 { None } else { icons::from_icon(ic as i32 as isize) };
            if new != i.image { i.image = new; i.image_no += 1 }
        }
        let after = (i.image_no, i.hidden, i.tip.clone(), i.callback, i.version, i.uid, i.hwnd);
        h.dirty |= added || before != after;
    });
}

/// Drops icons whose program has gone, and tells the bar at most twice a second.
fn sweep() {
    HOST.with_borrow_mut(|h| {
        let Some(h) = h else { return };
        let n = h.icons.len();
        h.icons.retain(|_, i| i.hwnd == 0 || unsafe { IsWindow(Some(hwnd(i.hwnd as i32 as isize))).as_bool() });
        if h.dirty || h.icons.len() != n {
            h.dirty = false;
            let mut v: Vec<_> = h.icons.values().filter(|i| !i.hidden && i.image.is_some()).cloned().collect();
            // by program first, so the order is the same each time the bar starts
            v.sort_by_cached_key(|i| (i.exe.to_lowercase(), i.uid, i.order));
            if h.send.send(v).is_ok() { h.wake.now() }
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click { Left, Double, Right, Middle, Hover, Leave }

/// Passes a click to the program that owns the icon, in the form its version expects.
pub fn click(i: &Icon, c: Click, x: i32, y: i32) {
    let h = hwnd(i.hwnd as i32 as isize);
    let post = |msg: u32| unsafe {
        let (w, l) = if i.version >= 4 {
            ((x as u16 as usize) | ((y as u16 as usize) << 16), ((msg & 0xffff) as isize) | ((i.uid as u16 as isize) << 16))
        } else { (i.uid as usize, msg as isize) };
        let _ = SendNotifyMessageW(h, i.callback, WPARAM(w), LPARAM(l));
    };
    if i.callback == 0 { return }
    unsafe { if !matches!(c, Click::Hover | Click::Leave) { let _ = AllowSetForegroundWindow(pid_of(h)); } }
    match c {
        Click::Left => { post(WM_LBUTTONDOWN); post(WM_LBUTTONUP); if i.version >= 3 { post(NIN_SELECT) } }
        Click::Double => { post(WM_LBUTTONDBLCLK); post(WM_LBUTTONUP) }
        Click::Right => { post(WM_RBUTTONDOWN); post(WM_RBUTTONUP); if i.version >= 3 { post(WM_CONTEXTMENU) } }
        Click::Middle => { post(WM_MBUTTONDOWN); post(WM_MBUTTONUP) }
        Click::Hover => { post(WM_MOUSEMOVE); if i.version >= 4 { post(NIN_POPUPOPEN) } }
        Click::Leave => if i.version >= 4 { post(NIN_POPUPCLOSE) },
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn system_icons_are_known() {
        // {7820AE73-23E3-4229-82C1-E41CB67D5B9C} as it lies in memory
        let g = [0x73, 0xAE, 0x20, 0x78, 0xE3, 0x23, 0x29, 0x42, 0x82, 0xC1, 0xE4, 0x1C, 0xB6, 0x7D, 0x5B, 0x9C];
        assert!(super::is_systems(u128::from_le_bytes(g)));
        assert!(!super::is_systems(0) && !super::is_systems(u128::from_le_bytes(g) + 9) && !super::is_systems(0x7820AE73));
    }
}
