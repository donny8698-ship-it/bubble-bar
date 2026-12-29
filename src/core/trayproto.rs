//! Tray icon requests, as programs send them to the window called Shell_TrayWnd.
//! Microsoft does not document this layout; every read is bounds-checked.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb { Add, Modify, Delete, Focus, Version }

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub verb: Verb,
    pub hwnd: u32,
    pub uid: u32,
    pub guid: Option<u128>,
    pub callback: Option<u32>,
    pub icon: Option<u32>,
    pub tip: Option<String>,
    /// Some(true) when the program asks for its icon to be hidden.
    pub hidden: Option<bool>,
    pub version: Option<u32>,
}

const SIGNATURE: u32 = 0x3475_3423;

pub fn decode(b: &[u8]) -> Option<Request> {
    let u = |o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    let text = |o: usize, chars: usize| {
        let s: Vec<u16> = b.get(o..)?.as_chunks::<2>().0.iter().take(chars).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
        Some(String::from_utf16_lossy(&s))
    };
    if u(0)? != SIGNATURE { return None }
    let verb = match u(4)? { 0 => Verb::Add, 1 => Verb::Modify, 2 => Verb::Delete, 3 => Verb::Focus, 4 => Verb::Version, _ => return None };
    const N: usize = 8;
    let flags = u(N + 12)?;
    let has = |bit: u32| flags & bit != 0;
    let guid = if has(0x20) { b.get(N + 936..N + 952).map(|x| u128::from_le_bytes(x.try_into().unwrap())).filter(|g| *g != 0) } else { None };
    let hidden = if has(8) { let (s, m) = (u(N + 280)?, u(N + 284)?); (m & 1 != 0).then_some(s & 1 != 0) } else { None };
    Some(Request {
        verb, hwnd: u(N + 4)?, uid: u(N + 8)?, guid,
        callback: if has(1) { u(N + 16) } else { None },
        icon: if has(2) { u(N + 20) } else { None },
        tip: if has(4) { text(N + 24, 128) } else { None },
        hidden,
        version: if verb == Verb::Version { u(N + 800) } else { None },
    })
}

impl Request {
    pub fn key(&self) -> (u32, u32, u128) { match self.guid { Some(g) => (0, 0, g), None => (self.hwnd, self.uid, 0) } }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn msg(verb: u32, flags: u32) -> Vec<u8> {
        let mut b = vec![0u8; 8 + 956];
        let mut p = |o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
        p(0, SIGNATURE); p(4, verb); p(8, 956); p(12, 0x1234); p(16, 7); p(20, flags); p(24, 0x8001); p(28, 0x99);
        for (i, c) in "Hi there".encode_utf16().enumerate() { b[32 + i * 2..34 + i * 2].copy_from_slice(&c.to_le_bytes()) }
        b
    }
    #[test]
    fn add_with_everything() {
        let r = decode(&msg(0, 7)).unwrap();
        assert_eq!((r.verb, r.hwnd, r.uid, r.callback, r.icon, r.tip.as_deref()), (Verb::Add, 0x1234, 7, Some(0x8001), Some(0x99), Some("Hi there")));
        assert_eq!(r.key(), (0x1234, 7, 0));
    }
    #[test]
    fn only_flagged_fields_are_read() {
        let r = decode(&msg(1, 0)).unwrap();
        assert!(r.callback.is_none() && r.icon.is_none() && r.tip.is_none() && r.hidden.is_none());
    }
    #[test]
    fn guid_icons_are_keyed_by_guid() {
        let mut b = msg(0, 0x20);
        b[8 + 936] = 5;
        assert_eq!(decode(&b).unwrap().key(), (0, 0, 5));
    }
    #[test]
    fn hidden_state_and_version() {
        let mut b = msg(1, 8);
        b[8 + 280] = 1; b[8 + 284] = 1;
        assert_eq!(decode(&b).unwrap().hidden, Some(true));
        let mut b = msg(4, 0);
        b[8 + 800] = 4;
        assert_eq!(decode(&b).unwrap().version, Some(4));
    }
    #[test]
    fn rubbish_is_refused_at_every_length() {
        let mut bad = msg(0, 7); bad[0] = 0;
        assert!(decode(&bad).is_none() && decode(&msg(9, 0)).is_none());
        let good = msg(0, 0x2f);
        for n in 0..good.len() { let _ = decode(&good[..n]); }
        assert!(decode(&good[..20]).is_none());
    }
}
