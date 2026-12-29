//! Things only Explorer can do, reached through the buttons of its hidden taskbar:
//! opening its panels, the weather text and the pinned list.
use super::{taskbar, util::*};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::{Foundation::RECT, Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow}, System::{Com::*, Threading::GetCurrentThreadId}, UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::{GetForegroundWindow, GetWindowRect}}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel { Calendar, Quick, Widgets, TaskView, Input, Desktop }

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Read { pub weather: Option<String>, pub pins: Vec<String>, pub network: String }

/// Which panel, a point on the wanted screen, and whether that is the main one.
pub enum Ask { Open(Panel, i32, bool) }

pub fn start(news: Sender<Read>, wake: Wake) -> Sender<Ask> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        run(rx, news, wake);
    });
    tx
}

fn run(rx: Receiver<Ask>, news: Sender<Read>, wake: Wake) {
    let _ = unsafe { GetCurrentThreadId() };
    let mut next = Instant::now();
    loop {
        match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(Ask::Open(p, x, main)) => {
                // Windows' shortcuts open and close panels properly, but only on the main screen
                let by_key = matches!(p, Panel::TaskView | Panel::Desktop) || main && p != Panel::Input;
                if by_key { fallback(p) } else if is_open(p, x) { send(&[key(VK_ESCAPE, false), key(VK_ESCAPE, true)]) } else if !press(p, x) { fallback(p) }
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                let r = read();
                // Explorer needs a while after it restarts
                next = Instant::now() + Duration::from_secs(if r.is_some() { 120 } else { 5 });
                if let Some(r) = r { if news.send(r).is_err() { return } wake.now() }
            }
        }
    }
}

struct Found { e: IUIAutomationElement, id: String, class: String, name: String }

fn buttons(screen_x: i32) -> Vec<Found> {
    let mut v = vec![];
    unsafe {
        let Ok(ui) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else { return v };
        let bars = taskbar::bars();
        let on = |h: &&windows::Win32::Foundation::HWND| { let mut r = Default::default(); windows::Win32::UI::WindowsAndMessaging::GetWindowRect(**h, &mut r).is_ok() && screen_x >= r.left && screen_x < r.right };
        let Some(h) = bars.iter().find(on).or(bars.first()) else { return v };
        let Ok(root) = ui.ElementFromHandle(*h) else { return v };
        let Ok(c) = ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &windows::Win32::System::Variant::VARIANT::from(UIA_ButtonControlTypeId.0)) else { return v };
        let Ok(all) = root.FindAll(TreeScope_Descendants, &c) else { return v };
        for i in 0..all.Length().unwrap_or(0) {
            let Ok(e) = all.GetElement(i) else { continue };
            let t = |b: windows::core::Result<windows::core::BSTR>| b.map(|b| String::from_utf16_lossy(&b)).unwrap_or_default();
            v.push(Found { id: t(e.CurrentAutomationId()), class: t(e.CurrentClassName()), name: t(e.CurrentName()), e });
        }
    }
    v
}

fn read() -> Option<Read> {
    let b = buttons(0);
    if !b.iter().any(|f| f.id == "StartButton") { return None }
    let mut r = Read::default();
    // only these English words tell a pinned app from one that is merely open; without them, import none
    let clear = b.iter().any(|f| f.name.ends_with(" pinned") || f.name.contains(" running window"));
    for f in &b {
        if f.id == "WidgetsButton" { r.weather = Some(weather(&f.name)) }
        else if f.class == "SystemTray.AccentButton" && r.network.is_empty() { r.network = f.name.lines().next().unwrap_or("").trim().to_string() }
        else if let Some(id) = f.id.strip_prefix("Appid: ") && clear && !f.name.contains(" running window") | f.name.ends_with(" pinned") { r.pins.push(id.to_string()) }
    }
    Some(r)
}

/// "Widgets 32°C Mostly cloudy" to "32°C Mostly cloudy"; empty when there is no temperature.
pub fn weather(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    match words.iter().position(|w| w.contains('°')) {
        Some(i) => {
            let from = if i > 0 && words[i].starts_with('°') { i - 1 } else { i };
            words[from..].join(" ")
        }
        None => String::new(),
    }
}

/// Whether this panel is in front on the screen holding `x`. Pressing its button again would only reopen it.
fn is_open(p: Panel, x: i32) -> bool {
    let class = match p { Panel::Calendar => "Windows.UI.Core.CoreWindow", Panel::Quick => "ControlCenterWindow", _ => return false };
    unsafe {
        let h = GetForegroundWindow();
        let mut r = RECT::default();
        // Start and Search share the calendar's window class, but not its program
        let host = p != Panel::Calendar || exe_of(pid_of(h)).is_some_and(|e| e.to_lowercase().ends_with("shellexperiencehost.exe"));
        class_of(h) == class && host && GetWindowRect(h, &mut r).is_ok() && {
            let m = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(m, &mut i).as_bool() && (i.rcMonitor.left..i.rcMonitor.right).contains(&x)
        }
    }
}

fn press(p: Panel, screen_x: i32) -> bool {
    let b = buttons(screen_x);
    let class = |c: &str| b.iter().rfind(|f| f.class == c);
    let hit = match p {
        Panel::Calendar => class("SystemTray.OmniButton"),
        Panel::Quick => class("SystemTray.AccentButton").or(class("SystemTray.OmniButtonRight")),
        Panel::Widgets => b.iter().find(|f| f.id == "WidgetsButton"),
        Panel::TaskView => b.iter().find(|f| f.id == "TaskViewButton"),
        // the hidden-icons arrow comes first, the keyboard list after it
        Panel::Input => b.iter().filter(|f| f.class == "SystemTray.NormalButton").nth(1),
        Panel::Desktop => class("SystemTray.ShowDesktopButton"),
    };
    let Some(f) = hit else { return false };
    unsafe {
        if let Ok(i) = f.e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) && i.Invoke().is_ok() { return true }
        f.e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId).is_ok_and(|t| t.Toggle().is_ok())
    }
}

fn fallback(p: Panel) {
    win_plus(match p { Panel::Calendar => VK_N, Panel::Quick => VK_A, Panel::Widgets => VK_W, Panel::TaskView => VK_TAB, Panel::Input => VK_SPACE, Panel::Desktop => VK_D });
}

/// Marks key presses we make ourselves, so our own keyboard hook ignores them.
pub const OURS: usize = 0xB0BB1E;
pub fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, dwExtraInfo: OURS, ..Default::default() } } }
}
pub fn send(k: &[INPUT]) { unsafe { SendInput(k, size_of::<INPUT>() as i32); } }
/// A key that types nothing. Windows lets only the program that had the last input bring a window
/// forward, and a shortcut caught by our keyboard hook does not count as ours.
pub fn claim_input() { send(&[key(VIRTUAL_KEY(0xE8), false), key(VIRTUAL_KEY(0xE8), true)]) }
pub fn win_plus(vk: VIRTUAL_KEY) { send(&[key(VK_LWIN, false), key(vk, false), key(vk, true), key(VK_LWIN, true)]) }

#[cfg(test)]
mod tests {
    #[test]
    fn weather_text() {
        assert_eq!(super::weather("Widgets 32°C Mostly cloudy"), "32°C Mostly cloudy");
        assert_eq!(super::weather("Widgets 32 °C Sunny"), "32 °C Sunny");
        assert_eq!(super::weather("Widgets"), "");
        assert_eq!(super::weather(""), "");
    }
}
