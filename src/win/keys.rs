//! The Windows key opens our Start menu; Win+1 to 9, Win+S, Win+T and Win+B act on our bar.
//! Runs on its own thread so typing is never held up by drawing.
use super::{shell::{self, OURS}, util::Wake};
use std::sync::{OnceLock, atomic::{AtomicBool, AtomicU8, Ordering::Relaxed}, mpsc::Sender};
use windows::Win32::{Foundation::*, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key { Start, Search, App(usize), Apps, Tray }

static TO: OnceLock<(Sender<Key>, Wake)> = OnceLock::new();
/// 0: Windows key up. 1: down, nothing else pressed yet. 2: down and used with another key.
static WIN: AtomicU8 = AtomicU8::new(0);
/// Whether the Windows key alone opens our menu; if not, Windows opens its own.
pub static MENU: AtomicBool = AtomicBool::new(true);
const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

pub fn start(to: Sender<Key>, wake: Wake) {
    if TO.set((to, wake)).is_err() { return }
    std::thread::spawn(|| unsafe {
        let Ok(_h) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) else { return };
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {}
    });
}
fn tell(k: Key) { if let Some((s, w)) = TO.get() { let _ = s.send(k); w.now() } }

extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let next = || CallNextHookEx(None, code, w, l);
        if code < 0 { return next() }
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if k.dwExtraInfo == OURS { return next() }
        let (vk, down) = (VIRTUAL_KEY(k.vkCode as u16), matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN));
        if vk == VK_LWIN || vk == VK_RWIN {
            // a new press starts afresh, whatever a key-up missed on the lock screen left behind
            if down { if GetAsyncKeyState(vk.0 as i32) >= 0 { WIN.store(1, Relaxed) } else { let _ = WIN.compare_exchange(0, 1, Relaxed, Relaxed); } return next() }
            let alone = WIN.swap(0, Relaxed) == 1;
            if !alone || !MENU.load(Relaxed) { return next() }
            // an empty key in between stops Windows opening its own Start menu
            shell::send(&[shell::key(NOTHING, false), shell::key(NOTHING, true), shell::key(vk, true)]);
            tell(Key::Start);
            return LRESULT(1);
        }
        if WIN.load(Relaxed) == 0 { return next() }
        // a missed key-up, for example while the screen was locked
        if GetAsyncKeyState(VK_LWIN.0 as i32) >= 0 && GetAsyncKeyState(VK_RWIN.0 as i32) >= 0 { WIN.store(0, Relaxed); return next() }
        WIN.store(2, Relaxed);
        let held = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
        if held(VK_SHIFT) || held(VK_CONTROL) || held(VK_MENU) { return next() }
        let ours = match vk { VK_S => Key::Search, VK_T => Key::Apps, VK_B => Key::Tray, VIRTUAL_KEY(n @ 0x31..=0x39) => Key::App(n as usize - 0x31), _ => return next() };
        if down { shell::send(&[shell::key(NOTHING, false), shell::key(NOTHING, true)]); tell(ours) }
        LRESULT(1)
    }
}
