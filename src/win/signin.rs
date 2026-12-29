//! Opening Bubble Bar at sign-in, for this user only. Off until switched on in its settings page.
use super::util::*;
use windows::{Win32::{Foundation::ERROR_SUCCESS, System::Registry::*}, core::*};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("Bubble Bar");

fn command() -> Option<String> { Some(format!("\"{}\"", std::env::current_exe().ok()?.display())) }

/// True when Windows will open this copy of the program.
pub fn on() -> bool { is_on(RUN) }
fn is_on(key: PCWSTR) -> bool {
    let mut b = [0u16; 1024];
    let mut n = size_of_val(&b) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, NAME, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)) };
    let len = b.iter().position(|c| *c == 0).unwrap_or(0);
    r == ERROR_SUCCESS && command().is_some_and(|c| c.eq_ignore_ascii_case(&String::from_utf16_lossy(&b[..len])))
}
/// Whether any copy of the program is opened at sign-in.
pub fn any() -> bool { unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS } }
/// Opens the copy in this folder from now on.
pub fn follow(dir: &std::path::Path) -> bool { write(RUN, &format!("\"{}\"", dir.join("bubble-bar.exe").display())) }
/// True when it worked.
pub fn set(want: bool) -> bool { put(RUN, want) }
fn put(key: PCWSTR, want: bool) -> bool {
    unsafe {
        if !want { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME); return !is_on(key) }
        command().is_some_and(|c| write(key, &c))
    }
}
fn write(key: PCWSTR, c: &str) -> bool { let c = wide(c); unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, NAME, REG_SZ.0, Some(c.as_ptr().cast()), (c.len() * 2) as u32) == ERROR_SUCCESS } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn turns_on_and_off_again() {
        // a key of its own, so nothing really opens at sign-in
        let k = w!("Software\\Bubble Bar test");
        assert!(!is_on(k) && put(k, true) && is_on(k) && put(k, true) && put(k, false) && !is_on(k) && put(k, false));
        unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, k); }
    }
}
