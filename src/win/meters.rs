//! Processor, memory and drive use, and which apps use the most memory.
use super::util::*;
use std::collections::HashMap;
use windows::{Win32::{Foundation::*, Storage::FileSystem::GetDiskFreeSpaceExW, System::{ProcessStatus::*, Registry::*, SystemInformation::*, Threading::*}}, core::*};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load { pub cpu: f32, pub mem_used: u64, pub mem_total: u64, pub disk_free: u64, pub disk_total: u64 }
impl Load {
    pub fn mem(&self) -> f32 { share(self.mem_used, self.mem_total) }
    pub fn disk(&self) -> f32 { share(self.disk_total.saturating_sub(self.disk_free), self.disk_total) }
}
fn share(a: u64, b: u64) -> f32 { if b == 0 { 0.0 } else { (a as f64 * 100.0 / b as f64) as f32 } }

#[derive(Default)]
pub struct Meter { last: Option<(u64, u64)>, disk: Option<(i64, u64, u64)> }
impl Meter {
    pub fn read(&mut self) -> Load {
        let mut l = Load::default();
        unsafe {
            let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
            let (mut i, mut k, mut u) = Default::default();
            if GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)).is_ok() {
                let t = (n(i), n(k) + n(u)); // kernel time includes idle time
                if let Some((oi, ot)) = self.last { let d = t.1.saturating_sub(ot); if d > 0 { l.cpu = (100.0 - share(t.0.saturating_sub(oi), d)).clamp(0.0, 100.0) } }
                self.last = Some(t);
            }
            let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            if GlobalMemoryStatusEx(&mut m).is_ok() { (l.mem_total, l.mem_used) = (m.ullTotalPhys, m.ullTotalPhys - m.ullAvailPhys) }
            if self.disk.is_none_or(|d| now() - d.0 >= 60) {
                let (mut f, mut t) = (0, 0);
                if GetDiskFreeSpaceExW(w!("C:\\"), None, Some(&mut t), Some(&mut f)).is_ok() { self.disk = Some((now(), f, t)) }
            }
            if let Some((_, f, t)) = self.disk { (l.disk_free, l.disk_total) = (f, t) }
        }
        l
    }
}

/// A program and the memory all of it uses. `file` is its file name in lower case.
#[derive(Clone, Debug, PartialEq)]
pub struct Heavy { pub name: String, pub file: String, pub bytes: u64 }
/// Largest first. Only worked out while the bubble is open.
pub fn top_apps(n: usize) -> Vec<Heavy> {
    let mut ids = vec![0u32; 4096];
    let mut got = 0;
    unsafe { if EnumProcesses(ids.as_mut_ptr(), (ids.len() * 4) as u32, &mut got).is_err() { return vec![] } }
    let mut sum: HashMap<String, (u64, String)> = HashMap::new();
    for pid in ids.into_iter().take(got as usize / 4).filter(|p| *p > 4) {
        unsafe {
            let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { continue };
            let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
            let ok = GetProcessMemoryInfo(p, (&raw mut c).cast(), size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32).is_ok();
            let _ = CloseHandle(p);
            if !ok { continue }
            let Some(exe) = exe_of(pid) else { continue };
            let file = exe.rsplit('\\').next().unwrap_or("").to_string();
            if file.eq_ignore_ascii_case("svchost.exe") { continue }
            sum.entry(file.to_lowercase()).or_insert((0, exe)).0 += c.PrivateUsage as u64;
        }
    }
    let mut v: Vec<_> = sum.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1.0));
    v.into_iter().take(n).map(|(file, (bytes, exe))| Heavy { name: nice_name(&exe), file, bytes }).collect()
}

/// The program's own description, such as "Google Chrome", or its file name.
pub fn nice_name(exe: &str) -> String {
    use windows::Win32::Storage::FileSystem::*;
    let stem = exe.rsplit('\\').next().unwrap_or(exe).trim_end_matches(".exe").to_string();
    unsafe {
        let p = wide(exe);
        let n = GetFileVersionInfoSizeW(PCWSTR(p.as_ptr()), None);
        if n == 0 { return stem }
        let mut b = vec![0u8; n as usize];
        if GetFileVersionInfoW(PCWSTR(p.as_ptr()), None, n, b.as_mut_ptr().cast()).is_err() { return stem }
        let (mut q, mut len) = (std::ptr::null_mut(), 0u32);
        if !VerQueryValueW(b.as_ptr().cast(), w!("\\VarFileInfo\\Translation"), &mut q, &mut len).as_bool() || len < 4 { return stem }
        let (lang, page) = (*(q as *const u16), *(q as *const u16).add(1));
        let key = wide(&format!("\\StringFileInfo\\{lang:04x}{page:04x}\\FileDescription"));
        if !VerQueryValueW(b.as_ptr().cast(), PCWSTR(key.as_ptr()), &mut q, &mut len).as_bool() || len < 2 { return stem }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(q as *const u16, len as usize)).trim_end_matches('\0').trim().to_string();
        if s.is_empty() || s.len() > 40 { stem } else { s }
    }
}

/// The processor's short name and its number of cores.
pub fn processor() -> (String, u32) {
    let name = reg_text(HKEY_LOCAL_MACHINE, "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0", "ProcessorNameString").unwrap_or_default();
    let mut s = name.replace("(R)", "").replace("(TM)", "").replace("CPU", "");
    if let Some(i) = s.find('@') { s.truncate(i) }
    let s = s.split_whitespace().filter(|w| !["Intel", "AMD", "Processor"].contains(w) && !w.ends_with("-Core")).collect::<Vec<_>>().join(" ");
    let mut n = 0u32;
    let cores = unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut n);
        let mut b = vec![0u64; n as usize / 8 + 1];
        if GetLogicalProcessorInformationEx(RelationProcessorCore, Some(b.as_mut_ptr().cast()), &mut n).is_err() { 0 } else {
            let (mut at, mut c) = (0usize, 0);
            while at + 8 <= n as usize { let sz = *(b.as_ptr().cast::<u8>().add(at + 4) as *const u32) as usize; if sz == 0 { break } at += sz; c += 1 }
            c
        }
    };
    (s, cores)
}

pub fn reg_text(root: HKEY, key: &str, value: &str) -> Option<String> {
    unsafe {
        let mut b = [0u16; 512];
        let mut n = 1024u32;
        let (k, v) = (wide(key), wide(value));
        (RegGetValueW(root, PCWSTR(k.as_ptr()), PCWSTR(v.as_ptr()), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)) == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
    }
}
pub fn reg_num(key: &str, value: &str) -> Option<u32> {
    unsafe {
        let (mut d, mut n) = (0u32, 4u32);
        let (k, v) = (wide(key), wide(value));
        (RegGetValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(v.as_ptr()), RRF_RT_REG_DWORD, None, Some((&raw mut d).cast()), Some(&mut n)) == ERROR_SUCCESS).then_some(d)
    }
}

/// Tray icons set to "always show" in Windows' settings, as Windows writes their paths.
pub fn promoted_icons() -> Vec<String> {
    let base = "Control Panel\\NotifyIconSettings";
    let mut v = vec![];
    unsafe {
        let mut h = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(wide(base).as_ptr()), None, KEY_READ, &mut h) != ERROR_SUCCESS { return v }
        for i in 0..1000 {
            let (mut b, mut n) = ([0u16; 256], 256u32);
            if RegEnumKeyExW(h, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) != ERROR_SUCCESS { break }
            let k = format!("{base}\\{}", String::from_utf16_lossy(&b[..n as usize]));
            if reg_num(&k, "IsPromoted") == Some(1) && let Some(p) = reg_text(HKEY_CURRENT_USER, &k, "ExecutablePath") { v.push(p) }
        }
        let _ = RegCloseKey(h);
    }
    v
}
