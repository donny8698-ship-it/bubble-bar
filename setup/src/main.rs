//! `bubblebar.exe`: puts Bubble Bar in a folder of its own for the person who opens it, and in their
//! Start menu. The same program, kept in that folder as `uninstall.exe`, takes it all away again.
#![windows_subsystem = "windows"]
mod ask;
mod place;
use ask::{Answer, ask};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> std::process::ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| a.iter().any(|x| x == f);
    let me = std::env::current_exe().unwrap_or_default();
    let away = has("--uninstall") || me.file_name().is_some_and(|n| n.eq_ignore_ascii_case("uninstall.exe"));
    let quiet = has("--quiet");
    let r = if away { remove(quiet, has("--settings")) } else { install(quiet) };
    match r {
        Ok(()) => 0.into(),
        Err(e) => { if quiet { eprintln!("{e}") } else { ask("Bubble Bar", if away { "Bubble Bar could not be removed" } else { "Bubble Bar could not be installed" }, &e, &["Close"], None); } 1.into() }
    }
}

fn install(quiet: bool) -> Result<(), String> {
    if !place::windows_11() { return Err("It needs Windows 11.".into()) }
    let dir = place::folder()?;
    let old = place::installed();
    let mut signin = false;
    if !quiet {
        let (head, go) = match &old { Some(v) if v != VERSION => (format!("Update Bubble Bar from {v} to {VERSION}?"), "Update"), Some(_) => (format!("Install Bubble Bar {VERSION} again?"), "Install"), None => (format!("Install Bubble Bar {VERSION}?"), "Install") };
        let text = format!("While it runs, Bubble Bar takes the place of the Windows taskbar. Close it and the Windows taskbar is back.\n\nIt is installed for you only, in\n{}\n\nYou can remove it at any time in Windows Settings, under Installed apps.", dir.display());
        match ask("Bubble Bar", &head, &text, &[go, "Cancel"], (!place::opens_at_signin()).then_some("Open Bubble Bar when I sign in to Windows")) { Answer { button: 0, ticked } => signin = ticked, _ => return Ok(()) }
    }
    let was_running = place::install(&dir, signin)?;
    if quiet { if was_running { place::open(&dir) } return Ok(()) }
    if was_running { place::open(&dir); ask("Bubble Bar", "Bubble Bar is up to date", &format!("Version {VERSION} is running."), &["Close"], None); return Ok(()) }
    if ask("Bubble Bar", "Bubble Bar is installed", "You can also open it from the Start menu.\n\nTo close it and get the Windows taskbar back, right-click an empty part of the bar and choose Close Bubble Bar.", &["Open Bubble Bar", "Not now"], None).button == 0 { place::open(&dir) }
    Ok(())
}

fn remove(quiet: bool, mut settings: bool) -> Result<(), String> {
    let dir = place::folder()?;
    if !quiet {
        match ask("Bubble Bar", "Remove Bubble Bar?", "The Windows taskbar comes back. If you connected Claude or Gemini, that is undone too.", &["Remove", "Cancel"], Some("Also delete my Bubble Bar settings")) { Answer { button: 0, ticked } => settings = ticked, _ => return Ok(()) }
    }
    place::remove(&dir, settings)?;
    if !quiet { ask("Bubble Bar", "Bubble Bar is removed", if settings { "Your settings were deleted too." } else { "Your settings were kept, in case you install it again." }, &["Close"], None); }
    Ok(())
}
