use std::path::PathBuf;
use windows::{Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*}, core::*};

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
pub fn hwnd(h: isize) -> HWND { HWND(h as *mut _) }
pub fn now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) }
pub fn home() -> PathBuf { std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\")) }
/// Settings and saved state. Not in AppData, so it is the same folder for every way of starting the app.
pub fn data_dir() -> PathBuf { let d = home().join(".bubble-bar"); let _ = std::fs::create_dir_all(&d); d }

/// Writes a file so that a reader never sees half of it.
pub fn write_whole(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    // on the disk before it takes the old file's place, or a power cut could leave it empty
    std::fs::File::create(&tmp).and_then(|mut f| { std::io::Write::write_all(&mut f, text.as_bytes())?; f.sync_all() })?;
    std::fs::rename(&tmp, path).inspect_err(|_| { let _ = std::fs::remove_file(&tmp); })
}

pub fn class_of(h: HWND) -> String { let mut b = [0u16; 256]; let n = unsafe { GetClassNameW(h, &mut b) }; String::from_utf16_lossy(&b[..n.max(0) as usize]) }
pub fn pid_of(h: HWND) -> u32 { let mut p = 0; unsafe { GetWindowThreadProcessId(h, Some(&mut p)) }; p }
pub fn exe_of(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
}

/// Wakes the UI thread after a worker has sent it something.
#[derive(Clone, Copy)]
pub struct Wake(pub u32);
impl Wake { pub fn now(self) { unsafe { let _ = PostThreadMessageW(self.0, WM_NULL, WPARAM(0), LPARAM(0)); } } }
