//! The apps used most, from the counts Windows keeps for its own Start menu.
use super::util::*;
use windows::{Win32::{Foundation::*, System::Registry::*}, core::*};

/// `(app id or path, times opened, last opened)`; folder ids are left as Windows writes them.
pub fn used() -> Vec<(String, u32, u64)> {
    let mut v = vec![];
    for g in ["{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}", "{F4E57C4B-2036-45F0-A9AB-443BCFE33D9F}"] {
        let key = wide(&format!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\UserAssist\\{g}\\Count"));
        unsafe {
            let mut h = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), None, KEY_READ, &mut h) != ERROR_SUCCESS { continue }
            for i in 0..4000 {
                let (mut name, mut n) = ([0u16; 1024], 1024u32);
                let (mut data, mut len) = ([0u8; 256], 256u32);
                let r = RegEnumValueW(h, i, Some(PWSTR(name.as_mut_ptr())), &mut n, None, None, Some(data.as_mut_ptr()), Some(&mut len));
                if r == ERROR_NO_MORE_ITEMS { break }
                if r == ERROR_SUCCESS && let Some((c, t)) = parse(&data[..len as usize]) { v.push((rot13(&String::from_utf16_lossy(&name[..n as usize])), c, t)) }
            }
            let _ = RegCloseKey(h);
        }
    }
    v
}
fn parse(d: &[u8]) -> Option<(u32, u64)> { Some((u32::from_le_bytes(d.get(4..8)?.try_into().ok()?), u64::from_le_bytes(d.get(60..68)?.try_into().ok()?))) }
fn rot13(s: &str) -> String {
    s.chars().map(|c| match c { 'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char, 'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char, _ => c }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decoding() {
        assert_eq!(rot13("Zvpebfbsg.Jvaqbjf.Rkcybere"), "Microsoft.Windows.Explorer");
        assert_eq!(parse(&[0; 10]), None);
        let mut d = [0u8; 72];
        d[4] = 7; d[60] = 9;
        assert_eq!(parse(&d), Some((7, 9)));
    }
}
