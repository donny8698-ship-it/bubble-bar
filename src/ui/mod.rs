//! What you see. Window messages are only queued here; `app` handles them one at a time,
//! so nothing is ever drawn or changed half-way through something else.
pub mod app;
pub mod bar;
pub mod board;
pub mod bubble;
pub mod cards;
pub mod custom;
pub mod find;
pub mod gauges;
pub mod menu;
pub mod preview;
pub mod rail;
pub mod start;
pub mod state;

use crate::win::{glass::Rect, util::hwnd};
use std::{cell::RefCell, collections::{HashMap, VecDeque}};
use windows::{Win32::{Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}, core::*};

pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const BAR: PCWSTR = w!("BubbleBar");
pub const POP: PCWSTR = w!("BubbleBarPop");
/// Sent with WM_CLOSE by `bubble-bar --quit`, so an ordinary Alt+F4 does not end the bar.
pub const QUIT: usize = 0xB0BB1E;
/// Sent the same way when Bubble Bar is opened a second time.
pub const SHOW: usize = 0xB0BB1F;
/// Height kept free at the bottom of each screen, as Windows does.
pub const FOOT: f32 = 48.0;

#[derive(Clone, Copy, Debug)]
pub struct Ev { pub hwnd: isize, pub msg: u32, pub w: usize, pub l: isize }
impl Ev {
    /// Pointer position inside the window, in our units.
    pub fn at(&self, scale: f32) -> (f32, f32) { (self.l as i16 as f32 / scale, (self.l >> 16) as i16 as f32 / scale) }
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static SOLID: RefCell<HashMap<isize, Vec<RECT>>> = RefCell::new(HashMap::new());
    static CREATED: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
}
pub fn next_event() -> Option<Ev> { QUEUE.with_borrow_mut(|q| q.pop_front()) }
pub fn is_taskbar_created(m: u32) -> bool { CREATED.with(|c| *c == m) }

/// Which parts of a window take the pointer; the rest lets it through. None: all of it.
pub fn solid(h: HWND, scale: f32, parts: Option<&[Rect]>) {
    SOLID.with_borrow_mut(|s| match parts {
        Some(p) => { s.insert(h.0 as isize, p.iter().map(|r| RECT { left: (r.x * scale) as i32, top: (r.y * scale) as i32, right: ((r.x + r.w) * scale) as i32, bottom: ((r.y + r.h) * scale) as i32 }).collect()); }
        None => { s.remove(&(h.0 as isize)); }
    })
}

pub fn register() -> Result<()> {
    unsafe {
        for name in [BAR, POP] {
            let c = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(None)?.into(), hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: name, ..Default::default() };
            if RegisterClassW(&c) == 0 { return Err(Error::from_thread()) }
        }
        Ok(())
    }
}

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let push = || QUEUE.with_borrow_mut(|q| {
        // only the latest pointer position matters
        if m == WM_MOUSEMOVE && q.back().is_some_and(|e| e.msg == m && e.hwnd == h.0 as isize) { q.pop_back(); }
        q.push_back(Ev { hwnd: h.0 as isize, msg: m, w: w.0, l: l.0 })
    });
    unsafe {
        match m {
            WM_NCHITTEST => {
                let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
                let _ = ScreenToClient(h, &mut p);
                let through = SOLID.with_borrow(|s| s.get(&(h.0 as isize)).is_some_and(|v| !v.iter().any(|r| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom)));
                LRESULT(if through { HTTRANSPARENT as isize } else { HTCLIENT as isize })
            }
            WM_MOUSEACTIVATE => LRESULT(if GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0 { MA_NOACTIVATE } else { MA_ACTIVATE } as isize),
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                push();
                LRESULT(0)
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONUP | WM_RBUTTONDOWN | WM_MBUTTONUP | WM_MOUSEWHEEL | WM_MOUSELEAVE | WM_CAPTURECHANGED | WM_CHAR | WM_KEYDOWN | WM_CLOSE => { push(); LRESULT(0) }
            WM_ACTIVATE | WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED | WM_ENDSESSION | WM_THEMECHANGED => { push(); DefWindowProcW(h, m, w, l) }
            WM_NCDESTROY => { SOLID.with_borrow_mut(|s| s.remove(&(h.0 as isize))); DefWindowProcW(h, m, w, l) }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => { let _ = ValidateRect(Some(h), None); LRESULT(0) }
            _ => { if is_taskbar_created(m) { push() } DefWindowProcW(h, m, w, l) }
        }
    }
}

/// Has a running Bubble Bar open its settings, so that opening it again does something to see.
pub fn show_running() {
    unsafe {
        let Ok(h) = FindWindowW(BAR, None) else { return };
        let _ = AllowSetForegroundWindow(crate::win::util::pid_of(h));
        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(SHOW), LPARAM(0));
    }
}
/// Asks a running Bubble Bar to end, and waits up to five seconds for it.
pub fn quit_running() -> bool {
    let find = || unsafe { FindWindowW(BAR, None).ok().filter(|h| !h.is_invalid()) };
    let Some(h) = find() else { return false };
    unsafe { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(QUIT), LPARAM(0)); }
    (0..100).any(|_| { std::thread::sleep(std::time::Duration::from_millis(50)); find().is_none() })
}

/// Gives a window of ours the keyboard. Windows only allows it to the program that had the
/// last key press or click, so an empty key press of our own comes first when needed.
pub fn focus(h: HWND) {
    unsafe {
        if GetForegroundWindow() == h { return }
        if !SetForegroundWindow(h).as_bool() || GetForegroundWindow() != h {
            crate::win::shell::send(&[crate::win::shell::key(VIRTUAL_KEY(0xE8), false), crate::win::shell::key(VIRTUAL_KEY(0xE8), true)]);
            let _ = SetForegroundWindow(h);
        }
        let _ = SetFocus(Some(h));
    }
}
pub fn is_front(h: isize) -> bool { unsafe { GetForegroundWindow() == hwnd(h) } }

/// Everything a click or key can ask for.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Start, Search, Panel(crate::win::shell::Panel),
    App(String, How), Bubble(bubble::Kind, bar::Hit), Pick(crate::core::tide::Provider),
    Tray(crate::win::tray::Key, crate::win::tray::Click),
    AppMenu(String, bool), BarMenu, MoreApps, HiddenIcons, PowerMenu,
    Open(String), OpenAdmin(String), RunBox, FindFiles(String), /** Shows a file in its folder. */ Reveal(String),
    /** Something from a file's menu. */ File(FileDo, String), /** The search box's menu. */ Field(Field), /** A menu over a panel: its lines, and where, in units from the screen's top left. */ MenuAt(Vec<menu::Item>, (f32, f32)),
    Pin(String), Unpin(String), StartPin(String), StartUnpin(String), Move(String, usize),
    Window(isize), CloseWindow(isize), CloseApp(String),
    Power(Power), Volume(f32), Mute, CloseMenu, Quit,
    /// The settings page: open it, close it, a change (and whether to keep it), whose usage Tide shows.
    /// Notifications: open the app, remove one or all, press something on a card. The calendar's month. Music.
    OpenNote(u32), Dismiss(u32), ClearNotes, Card(Vec<i32>, crate::win::notes::Press), Month(i32), Media(crate::win::media::Do),
    Custom, CloseCustom, Prefs(crate::core::prefs::Prefs, bool), Source(Option<crate::core::tide::Provider>),
    /// Connecting an AI company's own program, and undoing it.
    Tide(crate::win::connect::Ask),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileDo { With, Copy, CopyPath, Bin, Properties }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field { Paste, Copy, All, Clear }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How { Click, New, Admin }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power { ShutDown, Restart, SignOut, Lock, Sleep, SwitchUser }
