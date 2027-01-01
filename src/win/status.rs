//! Clock, keyboard language, volume, network, battery, theme and screens.
use super::{meters, util::*};
use windows::{
    Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation},
    Win32::{
        Foundation::*, Globalization::*, Graphics::Gdi::*, Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        Storage::FileSystem::FileTimeToLocalFileTime,
        System::{Com::*, Power::*, Time::{FileTimeToSystemTime, SystemTimeToFileTime}},
        UI::{HiDpi::*, Input::KeyboardAndMouse::GetKeyboardLayout, WindowsAndMessaging::*},
    },
    core::*,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen { pub all: RECT, pub main: bool, pub scale: f32 }

impl Screen {
    /// Width and height in our units.
    pub fn size(&self) -> (f32, f32) { ((self.all.right - self.all.left) as f32 / self.scale, (self.all.bottom - self.all.top) as f32 / self.scale) }
}

/// Main screen first, then left to right.
pub fn screens() -> Vec<Screen> {
    extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL { unsafe { (*(l.0 as *mut Vec<HMONITOR>)).push(m) }; true.into() }
    let mut v: Vec<HMONITOR> = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM((&raw mut v) as isize)); }
    let mut s: Vec<Screen> = v.into_iter().filter_map(|m| unsafe {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        GetMonitorInfoW(m, &mut i).as_bool().then_some(Screen { all: i.rcMonitor, main: i.dwFlags & 1 != 0, scale: x as f32 / 96.0 })
    }).collect();
    s.sort_by_key(|s| (!s.main, s.all.left, s.all.top));
    s
}

fn text(f: impl Fn(Option<&mut [u16]>) -> i32) -> String {
    let mut b = [0u16; 128];
    let n = f(Some(&mut b));
    String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize])
}
/// `(time, short date, long date)` in the user's own formats.
pub fn clock() -> (String, String, String) {
    unsafe {
        (text(|b| GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, None, PCWSTR::null(), b)),
         text(|b| GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), None, w!("ddd d MMM"), b, PCWSTR::null())),
         text(|b| GetDateFormatEx(PCWSTR::null(), DATE_LONGDATE, None, PCWSTR::null(), b, PCWSTR::null())))
    }
}
/// Year, month and day.
pub fn today() -> (i32, u32, u32) { let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }; (t.wYear as i32, t.wMonth as u32, t.wDay as u32) }
/// "December 2026" in the user's language.
pub fn month_name(y: i32, m: u32) -> String {
    let t = SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDay: 1, ..Default::default() };
    text(|b| unsafe { GetDateFormatEx(PCWSTR::null(), DATE_YEARMONTH, Some(&t), PCWSTR::null(), b, PCWSTR::null()) })
}
/// The day the week starts on (Monday 0) and the short names of the days from there.
pub fn week_days() -> (u32, [String; 7]) {
    let get = |k: u32| text(|b| unsafe { GetLocaleInfoEx(PCWSTR::null(), k, b) });
    let first = get(LOCALE_IFIRSTDAYOFWEEK).parse::<u32>().unwrap_or(0) % 7;
    (first, std::array::from_fn(|i| get(LOCALE_SSHORTESTDAYNAME1 + (first + i as u32) % 7)))
}
fn local(unix: i64) -> SYSTEMTIME {
    let n = (unix + 11_644_473_600) as u64 * 10_000_000;
    let (mut l, mut s) = Default::default();
    unsafe {
        let _ = FileTimeToLocalFileTime(&FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 }, &mut l);
        let _ = FileTimeToSystemTime(&l, &mut s);
    }
    s
}
/// A Unix time as local "5:20 PM", with the weekday when it is not today.
pub fn when(unix: i64, now: i64) -> String {
    let (a, b) = (local(unix), local(now));
    unsafe {
        let t = text(|b| GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&a), PCWSTR::null(), b));
        if (a.wYear, a.wMonth, a.wDay) == (b.wYear, b.wMonth, b.wDay) { return t }
        let far = (unix - now).abs() > 6 * 86400;
        let d = text(|b| GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(&a), if far { w!("d MMM") } else { w!("ddd") }, b, PCWSTR::null()));
        if far { d } else { format!("{d} {t}") }
    }
}

/// Marks for a line of time: whole hours `step` apart as "5 PM" or "17:00", days as "Mon", or as "4 Jan" when they are further apart.
pub fn marks(from: i64, to: i64, step: i64) -> Vec<(i64, String)> {
    // clocks differ from world time by quarters of an hour at the finest
    let Some(first) = (0..=step * 4).map(|i| (from.div_euclid(900) + 1 + i) * 900).find(|t| { let l = local(*t); l.wMinute == 0 && l.wHour as i64 % step.min(24) == 0 }) else { return vec![] };
    (0..).map(|i| first + i * step * 3600).take_while(|t| *t <= to).map(|t| {
        // a little into the day, so that a change to summer time does not name the one before
        let l = local(if step >= 24 { t + 7200 } else { t });
        let day = |f: PCWSTR| text(|b| unsafe { GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(&l), f, b, PCWSTR::null()) });
        (t, match step { ..24 => { let s = text(|b| unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&l), PCWSTR::null(), b) }); if s.contains([' ', '\u{202f}', '\u{a0}']) { s.replace(":00", "") } else { s } } 24 => day(w!("ddd")), _ => day(w!("d MMM")) })
    }).collect()
}
/// Minutes after midnight as the user's clock writes them: "7 PM", "7:15 PM" or "19:15".
pub fn clock_at(minutes: u32) -> String {
    let t = SYSTEMTIME { wYear: 2027, wMonth: 1, wDay: 1, wHour: (minutes / 60 % 24) as u16, wMinute: (minutes % 60) as u16, ..Default::default() };
    let s = text(|b| unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&t), PCWSTR::null(), b) });
    if s.contains([' ', '\u{202f}', '\u{a0}']) { s.replace(":00", "") } else { s }
}
/// Seconds that clocks in a place are ahead of world time. The place is a name like "Asia/Tokyo"; empty is this PC's own.
pub fn zone(name: &str, unix: i64) -> i64 {
    let ahead = || -> Result<i64> {
        let c = windows::Globalization::Calendar::new()?;
        c.ChangeCalendarSystem(h!("GregorianCalendar"))?;
        c.ChangeClock(h!("24HourClock"))?;
        if !name.is_empty() { c.ChangeTimeZone(&HSTRING::from(name))? }
        c.SetDateTime(windows::Foundation::DateTime { universal_time: (unix + 11_644_473_600) * 10_000_000 })?;
        let day = crate::core::month::number(c.Year()?, c.Month()? as u32, c.Day()? as u32);
        Ok(day * 86400 + c.Hour()? as i64 * 3600 + c.Minute()? as i64 * 60 - unix.div_euclid(60) * 60)
    };
    ahead().unwrap_or(0)
}
/// "at 5:20 PM" today, "on Mon 5:20 PM" on another day.
pub fn at(unix: i64, now: i64) -> String { format!("{} {}", if day(unix, now) == "Today" { "at" } else { "on" }, when(unix, now)) }

/// The day something changed: "Today", "Yesterday", "12 Dec", or "12 Dec 24" for other years.
pub fn day(unix: i64, now: i64) -> String {
    if unix <= 0 { return String::new() }
    let number = |s: &SYSTEMTIME| unsafe {
        let mut f = FILETIME::default();
        let _ = SystemTimeToFileTime(&SYSTEMTIME { wYear: s.wYear, wMonth: s.wMonth, wDay: s.wDay, ..Default::default() }, &mut f);
        (((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) / 864_000_000_000) as i64
    };
    let (a, b) = (local(unix), local(now));
    match number(&b) - number(&a) {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => unsafe { text(|o| GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(&a), if a.wYear == b.wYear { w!("d MMM") } else { w!("d MMM yy") }, o, PCWSTR::null())) },
    }
}

/// The keyboard language of the window in front, as Windows abbreviates it.
pub fn language() -> String {
    unsafe {
        let t = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let id = GetKeyboardLayout(t).0 as usize as u32 & 0xffff;
        let s = text(|b| GetLocaleInfoW(id, LOCALE_SISO639LANGNAME2, b));
        if s == "zho" { "中".into() } else { s.to_uppercase() }
    }
}

#[derive(Default)]
pub struct Volume(Option<IAudioEndpointVolume>, i64);
impl Volume {
    /// `(0 to 1, muted)`. Looks for the current device again every 10 seconds.
    pub fn get(&mut self) -> Option<(f32, bool)> {
        unsafe {
            if now() - self.1 >= 10 {
                self.1 = now();
                self.0 = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL).and_then(|e| e.GetDefaultAudioEndpoint(eRender, eMultimedia)).and_then(|d| d.Activate(CLSCTX_ALL, None)).ok();
            }
            let v = self.0.as_ref()?;
            Some((v.GetMasterVolumeLevelScalar().ok()?, v.GetMute().ok()?.as_bool()))
        }
    }
    pub fn nudge(&self, by: f32) { unsafe { if let Some(v) = &self.0 && let Ok(n) = v.GetMasterVolumeLevelScalar() { let _ = v.SetMasterVolumeLevelScalar((n + by).clamp(0.0, 1.0), std::ptr::null()); } } }
    pub fn mute(&self) { unsafe { if let Some(v) = &self.0 && let Ok(m) = v.GetMute() { let _ = v.SetMute(!m.as_bool(), std::ptr::null()); } } }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Net { #[default] Unknown, None, Wired, Wifi(u8), NoInternet }
pub fn network() -> Net {
    let Ok(p) = NetworkInformation::GetInternetConnectionProfile() else { return Net::None };
    if p.GetNetworkConnectivityLevel().is_ok_and(|l| l != NetworkConnectivityLevel::InternetAccess) { return Net::NoInternet }
    if p.IsWlanConnectionProfile().unwrap_or(false) { Net::Wifi(p.GetSignalBars().and_then(|b| b.Value()).unwrap_or(4)) } else { Net::Wired }
}

/// `(percent, charging)`, or None on a PC without a battery.
pub fn battery() -> Option<(u8, bool)> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100).then_some((s.BatteryLifePercent, s.ACLineStatus == 1))
}

const LOOK: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look { pub light: bool, pub clear: bool, pub motion: bool }
/// Set by `--light`, to see the light look without changing Windows.
pub static LIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn look() -> Look {
    let mut on = BOOL(1);
    unsafe { let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)); }
    Look { light: LIGHT.load(std::sync::atomic::Ordering::Relaxed) || meters::reg_num(LOOK, "SystemUsesLightTheme") == Some(1), clear: meters::reg_num(LOOK, "EnableTransparency") != Some(0), motion: on.as_bool() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clocks_elsewhere() {
        let winter = crate::core::month::number(2027, 1, 1) * 86400;
        assert_eq!([zone("Asia/Kuala_Lumpur", winter), zone("Europe/London", winter), zone("Europe/London", winter + 190 * 86400), zone("America/New_York", winter), zone("Asia/Kolkata", winter)], [28800, 0, 3600, -18000, 19800]);
        assert!(clock_at(19 * 60 + 15).contains(":15") && !clock_at(0).is_empty());
    }
    #[test]
    fn reads_this_pc_without_failing() {
        let s = screens();
        assert!(!s.is_empty() && s[0].main && s.iter().filter(|x| x.main).count() == 1);
        let (t, d, l) = clock();
        assert!(!t.is_empty() && !d.is_empty() && l.len() >= d.len());
        assert!(!language().is_empty());
        assert!(!when(now() + 60, now()).is_empty() && when(now() + 86400 * 30, now()) != when(now(), now()));
    }
}
