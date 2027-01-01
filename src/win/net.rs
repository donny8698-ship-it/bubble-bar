//! Loads a file from the internet, over an encrypted connection and nothing else.
use super::util::wide;
use windows::{Win32::Networking::WinHttp::*, core::*};

/// Closes itself.
struct Handle(*mut core::ffi::c_void);
impl Handle { fn new(h: *mut core::ffi::c_void) -> Option<Self> { (!h.is_null()).then_some(Self(h)) } }
impl Drop for Handle { fn drop(&mut self) { unsafe { let _ = WinHttpCloseHandle(self.0); } } }

/// The largest file taken.
const MOST: usize = 3 << 20;

/// The answer's number and its text. None when there was no answer. It sends the app's name, and no cookies.
pub fn get(host: &str, path: &str) -> Option<(u32, String)> {
    unsafe {
        let s = Handle::new(WinHttpOpen(w!("Bubble Bar"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 10_000, 10_000, 15_000, 20_000).ok()?;
        let c = Handle::new(WinHttpConnect(s.0, PCWSTR(wide(host).as_ptr()), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let r = Handle::new(WinHttpOpenRequest(c.0, w!("GET"), PCWSTR(wide(path).as_ptr()), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        // only the address asked for, and nothing kept between visits
        WinHttpSetOption(Some(r.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&(WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION).to_ne_bytes())).ok()?;
        // some of the sources answer in a second kind that Windows then cannot read
        let _ = WinHttpSetOption(Some(r.0), WINHTTP_OPTION_DECOMPRESSION, Some(&WINHTTP_DECOMPRESSION_FLAG_GZIP.to_ne_bytes()));
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).ok()?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some((&raw mut code).cast()), &mut n, std::ptr::null_mut()).ok()?;
        let (mut all, mut b) = (vec![], vec![0u8; 65536]);
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr().cast(), b.len() as u32, &mut n).ok()?;
            if n == 0 { break }
            all.extend_from_slice(&b[..n as usize]);
            if all.len() > MOST { return None }
        }
        Some((code, String::from_utf8_lossy(&all).into_owned()))
    }
}
/// Text as it may stand in an address.
pub fn escape(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() { assert_eq!(escape("São Paulo & co"), "S%C3%A3o%20Paulo%20%26%20co") }
    /// Needs a connection, so it runs only when asked for.
    #[test]
    #[ignore]
    fn the_sources_answer() {
        for (host, path) in [("marine-api.open-meteo.com", "/v1/marine?latitude=50.80&longitude=-0.10&hourly=sea_level_height_msl&past_days=1&forecast_days=8&timeformat=unixtime&cell_selection=sea"), ("geocoding-api.open-meteo.com", "/v1/search?name=Brighton&count=2"), ("calendar.google.com", "/calendar/ical/en.th%23holiday%40group.v.calendar.google.com/public/basic.ics"), ("cdn.jsdelivr.net", "/npm/lunar-javascript@1.8.3/lunar.js")] {
            let t = std::time::Instant::now();
            let a = get(host, path);
            println!("{host}: {:?} in {:?}, {}", a.as_ref().map(|a| (a.0, a.1.len())), t.elapsed(), a.as_ref().map_or(windows::core::Error::from_thread().to_string(), |a| a.1.chars().take(60).collect()));
            assert_eq!(a.unwrap().0, 200);
        }
    }
}
