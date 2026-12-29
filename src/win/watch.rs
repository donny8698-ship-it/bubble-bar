//! Keeps the list of open windows up to date without asking Windows more often than needed.
use super::{util::*, windows::{self as wins, Win}};
use std::{cell::RefCell, sync::mpsc::Sender};
use windows::{Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::{Accessibility::*, WindowsAndMessaging::*}}, core::*};

/// A window wants attention (`HSHELL_REDRAW` with the high bit set).
const HSHELL_FLASH: u32 = 0x8006;

pub enum Seen { Windows(Vec<Win>), Front(isize), Flash(isize), Toast }

struct Watch { to: Sender<Seen>, wake: Wake, last: Vec<Win>, front: isize, shell: u32, hwnd: HWND, due: bool }
thread_local! { static W: RefCell<Option<Watch>> = const { RefCell::new(None) }; }

pub fn start(to: Sender<Seen>, wake: Wake) {
    std::thread::spawn(move || { let _ = run(to, wake); });
}

fn run(to: Sender<Seen>, wake: Wake) -> Result<()> {
    unsafe {
        let _ = ::windows::Win32::System::Com::CoInitializeEx(None, ::windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("BubbleBarWatch"), ..Default::default() });
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("BubbleBarWatch"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
        W.with_borrow_mut(|w| *w = Some(Watch { to, wake, last: vec![], front: 0, shell: RegisterWindowMessageW(w!("SHELLHOOK")), hwnd: h, due: false }));
        let _ = RegisterShellHookWindow(h);
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        for (a, b) in [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND), (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE), (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE), (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED)] {
            SetWinEventHook(a, b, None, Some(event), 0, 0, flags);
        }
        look();
        front();
        // a slow safety net for changes that raise no event
        SetTimer(Some(h), 2, 5000, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
        Ok(())
    }
}

/// Collects a burst of changes into one look.
fn soon() {
    W.with_borrow_mut(|w| if let Some(w) = w && !w.due { w.due = true; unsafe { SetTimer(Some(w.hwnd), 1, 50, None); } });
}
fn look() {
    let now = wins::list();
    W.with_borrow_mut(|w| if let Some(w) = w && now != w.last { w.last = now.clone(); let _ = w.to.send(Seen::Windows(now)); w.wake.now() });
}
fn front() {
    let h = unsafe { GetForegroundWindow() };
    if h.is_invalid() || pid_of(h) == std::process::id() { return }
    let root = unsafe { GetAncestor(h, GA_ROOTOWNER) }.0 as isize;
    W.with_borrow_mut(|w| if let Some(w) = w && w.front != root { w.front = root; let _ = w.to.send(Seen::Front(root)); w.wake.now() });
}

extern "system" fn event(_: HWINEVENTHOOK, e: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || child != 0 { return }
    if e == EVENT_SYSTEM_FOREGROUND { front(); soon(); return }
    if e == EVENT_OBJECT_UNCLOAKED && super::taskbar::popup() == Some(h) { W.with_borrow(|w| if let Some(w) = w { let _ = w.to.send(Seen::Toast); w.wake.now() }); return }
    // only whole windows matter, and only visible ones can change the taskbar by renaming
    unsafe {
        if e != EVENT_OBJECT_DESTROY && GetAncestor(h, GA_ROOT) != h { return }
        if e == EVENT_OBJECT_NAMECHANGE && !IsWindowVisible(h).as_bool() { return }
        if e == EVENT_OBJECT_DESTROY && !W.with_borrow(|w| w.as_ref().is_some_and(|w| w.last.iter().any(|x| x.hwnd == h.0 as isize))) { return }
    }
    soon();
}

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_TIMER {
            if w.0 == 1 { let _ = KillTimer(Some(h), 1); W.with_borrow_mut(|w| if let Some(w) = w { w.due = false }); }
            look();
            front();
            return LRESULT(0);
        }
        let flash = W.with_borrow(|x| x.as_ref().filter(|x| x.shell == m && w.0 as u32 == HSHELL_FLASH).map(|x| (x.to.clone(), x.wake)));
        if let Some((to, wake)) = flash { let _ = to.send(Seen::Flash(l.0)); wake.now(); return LRESULT(0) }
        DefWindowProcW(h, m, w, l)
    }
}
