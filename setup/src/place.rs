//! Everything the installer puts on the PC, and how it is taken away: a folder, a Start menu entry
//! and an entry in Windows' list of installed apps. All of it belongs to one person.
use crate::VERSION;
use bubble_bar::{ui, win::{connect, signin, taskbar, util::*}};
use std::{path::{Path, PathBuf}, time::Duration};
use windows::{Win32::{Foundation::*, Storage::Compression::*, System::{Com::*, Registry::*, Threading::*}, UI::Shell::*}, core::*};

const LIST: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\BubbleBar");
const UNINSTALL: &str = "uninstall.exe";
static FILES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/files.bin"));

pub fn windows_11() -> bool {
    text(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"), w!("CurrentBuildNumber")).and_then(|b| b.parse::<u32>().ok()).is_none_or(|b| b >= 22000)
}
pub fn folder() -> std::result::Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).filter(|p| p.is_absolute()).ok_or("Windows did not say where your apps go.")?;
    Ok(base.join("Programs").join("BubbleBar"))
}
/// The version that is installed now.
pub fn installed() -> Option<String> { text(HKEY_CURRENT_USER, LIST, w!("DisplayVersion")) }
pub fn opens_at_signin() -> bool { signin::any() }
pub fn open(dir: &Path) { let _ = std::process::Command::new(dir.join("bubble-bar.exe")).current_dir(home()).spawn(); }

fn text(root: HKEY, key: PCWSTR, name: PCWSTR) -> Option<String> {
    let mut b = [0u16; 512];
    let mut n = size_of_val(&b) as u32;
    let r = unsafe { RegGetValueW(root, key, name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)) };
    (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]))
}

/// The files the installer carries.
fn unpack() -> Option<Vec<(String, Vec<u8>)>> {
    let all = unsafe {
        let mut h = DECOMPRESSOR_HANDLE::default();
        CreateDecompressor(COMPRESS_ALGORITHM_LZMS, None, &mut h).ok()?;
        let mut n = 0;
        let _ = Decompress(h, Some(FILES.as_ptr().cast()), FILES.len(), None, 0, Some(&mut n));
        let mut b = vec![0u8; n];
        let r = Decompress(h, Some(FILES.as_ptr().cast()), FILES.len(), Some(b.as_mut_ptr().cast()), b.len(), Some(&mut n));
        let _ = CloseDecompressor(h);
        r.ok()?;
        b.truncate(n);
        b
    };
    let mut rest = &all[..];
    let mut part = || { let n = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize; let b = rest.get(4..4 + n)?.to_vec(); rest = &rest[4 + n..]; Some(b) };
    let mut out = vec![];
    while let Some(name) = part() { out.push((String::from_utf8(name).ok()?, part()?)) }
    (!out.is_empty()).then_some(out)
}

/// Closes whichever copy runs. True when one did.
fn close() -> std::result::Result<bool, String> {
    let runs = || unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("Local\\BubbleBar")).is_ok_and(|h| { let _ = CloseHandle(h); true }) };
    if !runs() { return Ok(false) }
    ui::quit_running();
    for _ in 0..100 { if !runs() { return Ok(true) } std::thread::sleep(Duration::from_millis(100)); }
    Err("Bubble Bar is open and did not close. Right-click an empty part of the bar, choose Close Bubble Bar, and try again.".into())
}

/// True when Bubble Bar was running and should be opened again.
pub fn install(dir: &Path, at_signin: bool) -> std::result::Result<bool, String> {
    let no = |what: &str, e: std::io::Error| format!("{what} could not be written: {e}");
    let mut files = unpack().ok_or("This download is damaged. Please download it again.")?;
    let me = std::env::current_exe().and_then(std::fs::read).map_err(|e| no(UNINSTALL, e))?;
    files.push((UNINSTALL.into(), me));
    std::fs::create_dir_all(dir).map_err(|e| no("The folder", e))?;
    // everything is on the disk before anything that works now is touched
    let new = |f: &str| dir.join(format!("{f}.new"));
    let old = |f: &str| dir.join(format!("{f}.old"));
    let tidy = |all: &[(String, Vec<u8>)]| for (f, _) in all { let _ = std::fs::remove_file(new(f)); };
    for (f, b) in &files { if let Err(e) = std::fs::write(new(f), b) { tidy(&files); return Err(no(f, e)) } }
    let running = match close() { Ok(r) => r, Err(e) => { tidy(&files); return Err(e) } };
    for (i, (f, _)) in files.iter().enumerate() {
        let to = dir.join(f);
        // a program can be renamed while it runs, but not replaced
        let _ = std::fs::remove_file(old(f));
        let had = std::fs::rename(&to, old(f)).is_ok();
        if let Err(e) = std::fs::rename(new(f), &to) {
            if had { let _ = std::fs::rename(old(f), &to); }
            for (g, _) in &files[..i] { if old(g).exists() { let _ = std::fs::remove_file(dir.join(g)); let _ = std::fs::rename(old(g), dir.join(g)); } }
            tidy(&files);
            if running { open(dir) }
            return Err(no(f, e));
        }
    }
    for (f, _) in &files { let _ = std::fs::remove_file(old(f)); }
    let size = files.iter().map(|f| f.1.len()).sum::<usize>() / 1024;
    // each of these is worth having without the others
    let (start, apps) = (shortcut(dir), list(dir, size as u32));
    // what another copy had been set up to do
    connect::follow(dir);
    if at_signin || signin::any() { signin::follow(dir); }
    let missed = match (start, apps) {
        (Err(e), _) => format!("Bubble Bar is in its folder, but could not be added to the Start menu: {}", e.message()),
        (_, Err(e)) => format!("Bubble Bar is in its folder, but could not be added to Windows' list of apps: {}", e.message()),
        _ => return Ok(running),
    };
    if running { open(dir) }
    Err(missed)
}

fn shortcut_file() -> Result<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_CREATE, None)?;
        let s = p.to_string();
        CoTaskMemFree(Some(p.0.cast()));
        Ok(PathBuf::from(s.map_err(|_| Error::from(E_FAIL))?).join("Bubble Bar.lnk"))
    }
}
fn shortcut(dir: &Path) -> Result<()> {
    let exe = HSTRING::from(dir.join("bubble-bar.exe").as_os_str());
    let file = shortcut_file()?;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&exe)?;
        l.SetIconLocation(&exe, 0)?;
        l.SetDescription(w!("A glass taskbar with a Start menu that lists everything"))?;
        l.SetWorkingDirectory(&HSTRING::from(home().as_os_str()))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(file.as_os_str()), true)
    }
}
fn list(dir: &Path, kb: u32) -> Result<()> {
    let at = |f: &str| dir.join(f).display().to_string();
    let put = |name: PCWSTR, kind: REG_VALUE_TYPE, b: &[u8]| unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, LIST, name, kind.0, Some(b.as_ptr().cast()), b.len() as u32).ok() };
    for (name, v) in [
        (w!("DisplayName"), "Bubble Bar".to_string()), (w!("DisplayVersion"), VERSION.into()), (w!("Publisher"), "donny8698-ship-it".into()),
        (w!("DisplayIcon"), at("bubble-bar.exe")), (w!("InstallLocation"), dir.display().to_string()), (w!("URLInfoAbout"), "https://github.com/donny8698-ship-it/bubble-bar".into()),
        (w!("UninstallString"), format!("\"{}\" --uninstall", at(UNINSTALL))), (w!("QuietUninstallString"), format!("\"{}\" --uninstall --quiet", at(UNINSTALL))),
    ] { put(name, REG_SZ, &wide(&v).into_iter().flat_map(u16::to_le_bytes).collect::<Vec<_>>())? }
    for (name, n) in [(w!("EstimatedSize"), kb), (w!("NoModify"), 1), (w!("NoRepair"), 1)] { put(name, REG_DWORD, &n.to_le_bytes())? }
    Ok(())
}

pub fn remove(dir: &Path, settings: bool) -> std::result::Result<(), String> {
    // a folder that is somebody's current one cannot be deleted
    let _ = std::env::set_current_dir(std::env::temp_dir());
    close()?;
    taskbar::restore();
    connect::leave();
    signin::set(false);
    if let Ok(f) = shortcut_file() { let _ = std::fs::remove_file(f); }
    let me = std::env::current_exe().unwrap_or_default();
    let mut left = vec![];
    for f in unpack().unwrap_or_default().into_iter().map(|f| f.0).chain([UNINSTALL.into()]) {
        for f in [dir.join(&f), dir.join(format!("{f}.old")), dir.join(format!("{f}.new"))] {
            if !f.exists() { continue }
            // a program cannot delete itself, but it can move out of the way; Windows clears the temporary folder
            if f == me && std::fs::rename(&f, std::env::temp_dir().join(format!("bubble-bar-removed-{}.exe", std::process::id()))).is_ok() { continue }
            // the watching program and the status line take a moment to end
            if !(0..30).any(|_| std::fs::remove_file(&f).is_ok() || { std::thread::sleep(Duration::from_millis(100)); false }) { left.push(f) }
        }
    }
    // only when nothing else is in it
    let _ = std::fs::remove_dir(dir);
    if settings { let d = home().join(".bubble-bar"); if d.is_dir() && !d.is_symlink() { let _ = std::fs::remove_dir_all(d); } }
    if let Some(f) = left.first() { return Err(format!("This file is in use and is still there: {}", f.display())) }
    unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, LIST); }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn carries_whole_programs() {
        let f = super::unpack().unwrap();
        assert_eq!(f.len(), 6);
        for (n, b) in f { if n.ends_with(".exe") { assert_eq!(&b[..2], b"MZ", "{n}") } else { assert!(b.len() > 500, "{n}") } }
    }
}
