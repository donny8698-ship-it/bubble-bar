//! Watches Bubble Bar and brings the Windows taskbar back if it stops, freezes or is ended.
//! `bubble-guard --restore` brings it back by hand.
#![windows_subsystem = "windows"]
use bubble_bar::win::{taskbar, util::*};
use std::time::Duration;
use windows::{Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*}, core::*};

/// Another failure inside this time leaves the Windows taskbar in place.
const AGAIN: i64 = 600;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let pid = a.first().and_then(|s| s.parse::<u32>().ok());
    let Some(pid) = pid else { taskbar::restore(); return };
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, pid) else { taskbar::restore(); return };
        let mut quiet = 0;
        let clean = loop {
            if WaitForSingleObject(p, 1000) == WAIT_OBJECT_0 {
                let mut code = 1;
                break GetExitCodeProcess(p, &mut code).is_ok() && code == 0;
            }
            // three unanswered seconds in a row count as frozen
            quiet = if answers(pid) { 0 } else { quiet + 1 };
            if quiet >= 3 { let _ = TerminateProcess(p, 9); WaitForSingleObject(p, 2000); break false }
        };
        taskbar::restore();
        if clean { return }
        let log = data_dir().join("last-failure");
        let before = std::fs::read_to_string(&log).ok().and_then(|t| t.trim().parse::<i64>().ok()).unwrap_or(0);
        let _ = write_whole(&log, &now().to_string());
        if now() - before < AGAIN { return }
        std::thread::sleep(Duration::from_secs(1));
        if let Ok(me) = std::env::current_exe() {
            let _ = std::process::Command::new(me.with_file_name("bubble-bar.exe")).args(&a[1..]).spawn();
        }
    }
}

/// No window yet counts as an answer: the bar may still be starting.
fn answers(pid: u32) -> bool {
    unsafe {
        let mut last = None;
        while let Ok(h) = FindWindowExW(None, last, w!("BubbleBar"), None) {
            if h.is_invalid() { break }
            last = Some(h);
            if pid_of(h) == pid { return SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_BLOCK, 1000, None).0 != 0 }
        }
        true
    }
}
