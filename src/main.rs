#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use bubble_bar::{ui::app::{self, Options}, win::taskbar};
use windows::{Win32::{Foundation::*, System::Threading::CreateMutexW, UI::HiDpi::*}, core::*};

fn main() -> std::process::ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| a.iter().any(|x| x == f);
    let mut opt = Options { beside: has("--beside"), dry: has("--dry"), seconds: a.iter().find_map(|x| x.strip_prefix("--seconds=")?.parse().ok()) };
    bubble_bar::win::status::LIGHT.store(has("--light"), std::sync::atomic::Ordering::Relaxed);
    if has("--quit") { return if bubble_bar::ui::quit_running() { 0 } else { 1 }.into() }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // one at a time
        let _one = CreateMutexW(None, true, w!("Local\\BubbleBar"));
        if GetLastError() == ERROR_ALREADY_EXISTS { if a.is_empty() { bubble_bar::ui::show_running() } return 0.into() }
        if !opt.beside && !has("--unguarded") {
            let guard = std::env::current_exe().and_then(|me| std::process::Command::new(me.with_file_name("bubble-guard.exe")).arg(std::process::id().to_string()).args(&a).spawn());
            // never hide the Windows taskbar without someone to bring it back
            if let Err(e) = guard {
                opt.beside = true;
                let _ = std::fs::write(bubble_bar::win::util::data_dir().join("last-error.txt"), format!("bubble-guard.exe did not start ({e}), so the Windows taskbar was left in place"));
            }
        }
        let beside = opt.beside;
        let old = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |p| {
            if !beside { taskbar::restore(); }
            let _ = std::fs::write(bubble_bar::win::util::data_dir().join("last-error.txt"), p.to_string());
            old(p);
            // a broken background thread must not leave half a bar behind
            std::process::exit(101);
        }));
        match app::run(opt) {
            Ok(()) => 0.into(),
            Err(e) => { let _ = std::fs::write(bubble_bar::win::util::data_dir().join("last-error.txt"), e.to_string()); eprintln!("{e}"); 1.into() }
        }
    }
}
