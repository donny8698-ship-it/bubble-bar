//! Every app Windows lists, with its Start menu folder.
use super::util::*;
use std::collections::HashMap;
use windows::{Win32::{System::Com::*, UI::{Shell::*, WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow}}}, core::*};

#[derive(Clone, Debug)]
pub struct App { pub name: String, pub id: String, pub folder: String, /// Full path in lower case, when the id is one.
    pub path: String }

fn text(i: &IShellItem, k: SIGDN) -> Option<String> { unsafe { let p = i.GetDisplayName(k).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0.cast())); s } }

pub fn list() -> Vec<App> {
    let folders = shortcut_folders();
    let mut v = vec![];
    unsafe {
        let Ok(root) = SHCreateItemFromParsingName::<_, _, IShellItem>(w!("shell:AppsFolder"), None) else { return v };
        let Ok(e) = root.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return v };
        loop {
            let mut one = [None];
            let mut n = 0;
            if e.Next(&mut one, Some(&mut n)).is_err() || n == 0 { break }
            let Some(i) = one[0].take() else { break };
            let (Some(name), Some(id)) = (text(&i, SIGDN_NORMALDISPLAY), text(&i, SIGDN_PARENTRELATIVEPARSING)) else { continue };
            if name.is_empty() || name.starts_with("ms-resource:") { continue }
            let folder = folders.get(&name.to_lowercase()).cloned().unwrap_or_default();
            let path = expand(&id).unwrap_or_default();
            v.push(App { name, id, folder, path });
        }
    }
    v
}

/// "{folder id}\\App\\app.exe" to a full path in lower case.
pub fn expand(id: &str) -> Option<String> {
    if id.get(1..3) == Some(":\\") { return Some(id.to_lowercase()) }
    let (g, rest) = id.strip_prefix('{')?.split_once('}')?;
    let g = GUID::try_from(g).ok()?;
    unsafe {
        let p = SHGetKnownFolderPath(&g, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        Some(format!("{}{rest}", s?).to_lowercase())
    }
}

/// Shortcut name to the folder it sits in under Start Menu\Programs.
fn shortcut_folders() -> HashMap<String, String> {
    let mut m = HashMap::new();
    for base in ["ProgramData", "APPDATA"].iter().filter_map(std::env::var_os) {
        let root = std::path::PathBuf::from(base).join("Microsoft\\Windows\\Start Menu\\Programs");
        let mut todo = vec![root.clone()];
        while let Some(d) = todo.pop() {
            for f in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = f.path();
                if p.is_dir() { if todo.len() < 5000 { todo.push(p) } continue }
                if let Some(s) = p.file_stem().filter(|_| p.extension().is_some_and(|e| ["lnk", "url", "appref-ms"].iter().any(|x| e.eq_ignore_ascii_case(x)))) {
                    let rel = d.strip_prefix(&root).map(|r| r.to_string_lossy().into_owned()).unwrap_or_default();
                    // Windows files these under its own names; Start shows them loose
                    let rel = if rel.eq_ignore_ascii_case("Startup") { String::new() } else { rel };
                    m.insert(s.to_string_lossy().to_lowercase(), rel);
                }
            }
        }
    }
    m
}

#[derive(Clone, Copy, PartialEq)]
pub enum How { Normal, Admin }

pub fn task_manager() -> String { format!("{}\\System32\\Taskmgr.exe", std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())) }
/// Anything that is not a path or a link is an app id.
fn full(t: &str) -> String {
    if t.contains(":\\") || t.starts_with("\\\\") || ["shell:", "ms-", "::", "https://"].iter().any(|p| t.starts_with(p)) { t.into() } else { format!("shell:AppsFolder\\{t}") }
}

/// Opens an app id, file, folder or settings link. Runs on its own thread: the shell can be slow.
pub fn open(target: &str, how: How) {
    let t = full(target);
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let w = wide(&t);
        // a program finds its own files beside it, as when opened from its folder
        let dir = t.get(1..3).filter(|c| *c == ":\\").and_then(|_| std::path::Path::new(&t).parent()).map(|d| wide(&d.to_string_lossy()));
        let mut i = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI, lpVerb: if how == How::Admin { w!("runas") } else { PCWSTR::null() }, lpFile: PCWSTR(w.as_ptr()), lpDirectory: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())), nShow: 1, ..Default::default() };
        super::shell::claim_input();
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let _ = ShellExecuteExW(&mut i);
        CoUninitialize();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links_and_files_are_not_taken_for_apps() {
        for t in ["https://x.y/z", "ms-settings:display", "shell:Downloads", "::{20D04FE0}", "C:\\x\\y.exe", "\\\\server\\x.exe"] { assert_eq!(full(t), t) }
        assert_eq!(full("Chrome"), "shell:AppsFolder\\Chrome");
        assert!(std::path::Path::new(&task_manager()).exists() && full(&task_manager()) == task_manager());
    }
}
