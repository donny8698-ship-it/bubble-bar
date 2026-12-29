//! Icons as premultiplied BGRA pixels.
use super::util::*;
use windows::{Win32::{Foundation::*, Graphics::Gdi::*, UI::{Shell::*, WindowsAndMessaging::*}}, core::*};

#[derive(Clone, PartialEq)]
pub struct Image { pub w: u32, pub h: u32, pub px: Vec<u8> }

/// What a picture, film or document shows, when Windows can make a small picture of it.
pub fn large(path: &str, size: i32) -> Option<Image> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None).ok()?;
        let b = f.GetImage(SIZE { cx: size, cy: size }, SIIGBF_THUMBNAILONLY).ok()?;
        let i = from_bitmap(b);
        let _ = DeleteObject(b.into());
        i
    }
}
/// An icon at a large size. Old programs only have a small one, which Windows puts in the middle
/// of an empty frame; then the small one is better.
pub fn large_icon(key: &str, size: i32) -> Option<Image> { load(key, size).filter(|i| !framed(i)).or_else(|| load(key, 48)) }
fn framed(i: &Image) -> bool {
    let (w, h) = (i.w as usize, i.h as usize);
    let clear = |x: usize, y: usize| i.px[(y * w + x) * 4 + 3] < 8;
    // nothing at all between the frame at the edge and the middle half
    w > 64 && h > 64 && (h / 16..h - h / 16).all(|y| (w / 16..w - w / 16).all(|x| (w / 4..w - w / 4).contains(&x) && (h / 4..h - h / 4).contains(&y) || clear(x, y)))
}
/// `key` is an app id (AppsFolder name) or a path.
pub fn load(key: &str, size: i32) -> Option<Image> {
    let try_one = |name: String| -> Option<Image> {
        unsafe {
            let f: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(wide(&name).as_ptr()), None).ok()?;
            let b = f.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
            let i = from_bitmap(b);
            let _ = DeleteObject(b.into());
            i
        }
    };
    if key.get(1..3) == Some(":\\") || key.starts_with("\\\\") || key.starts_with("::") || key.starts_with("shell:") { try_one(key.into()) } else { try_one(format!("shell:AppsFolder\\{key}")) }
}

fn pixels(b: HBITMAP) -> Option<Image> {
    unsafe {
        let mut m = BITMAP::default();
        if GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some((&raw mut m).cast())) == 0 || m.bmWidth <= 0 || m.bmWidth > 1024 || m.bmHeight.abs() > 2048 { return None }
        let (w, h) = (m.bmWidth as u32, m.bmHeight.unsigned_abs());
        let mut px = vec![0u8; (w * h * 4) as usize];
        let mut i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let dc = GetDC(None);
        let n = GetDIBits(dc, b, 0, h, Some(px.as_mut_ptr().cast()), &mut i, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        (n > 0).then_some(Image { w, h, px })
    }
}
fn from_bitmap(b: HBITMAP) -> Option<Image> {
    let mut i = pixels(b)?;
    if i.px.as_chunks::<4>().0.iter().all(|p| p[3] == 0) { i.px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255) }
    // some handlers return colours that are not multiplied by opacity
    if i.px.as_chunks::<4>().0.iter().any(|p| p[0].max(p[1]).max(p[2]) > p[3]) { premultiply(&mut i.px) }
    Some(i)
}
fn premultiply(px: &mut [u8]) { for p in px.as_chunks_mut::<4>().0 { let a = p[3] as u32; for c in &mut p[..3] { *c = ((*c as u32 * a + 127) / 255) as u8 } } }

/// Copies an icon that belongs to another program.
pub fn from_icon(icon: isize) -> Option<Image> {
    unsafe {
        let copy = CopyIcon(HICON(icon as *mut _)).ok()?;
        let mut n = ICONINFO::default();
        let r = GetIconInfo(copy, &mut n).is_ok().then(|| {
            let mask = pixels(n.hbmMask);
            let out = if n.hbmColor.is_invalid() {
                // black and white icon: mask on top, picture below
                mask.and_then(|m| {
                    let h = m.h / 2;
                    let half = (m.w * h * 4) as usize;
                    let px = (0..half / 4).flat_map(|i| { let (a, x) = (m.px[i * 4], m.px[half + i * 4]); if a == 0 { [x, x, x, 255] } else if x != 0 { [255; 4] } else { [0; 4] } }).collect();
                    (h > 0).then_some(Image { w: m.w, h, px })
                })
            } else {
                pixels(n.hbmColor).map(|mut c| {
                    if c.px.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
                        for (i, p) in c.px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                            let clear = mask.as_ref().and_then(|m| m.px.get(i * 4)).is_some_and(|v| *v != 0);
                            if clear { p.fill(0) } else { p[3] = 255 }
                        }
                    } else { premultiply(&mut c.px) }
                    c
                })
            };
            let _ = DeleteObject(n.hbmMask.into());
            let _ = DeleteObject(n.hbmColor.into());
            out
        }).flatten();
        let _ = DestroyIcon(copy);
        r
    }
}

/// The icon a window gives itself, for programs without a shortcut.
pub fn from_window(h: isize) -> Option<Image> {
    unsafe {
        for kind in [ICON_BIG, ICON_SMALL2] {
            let mut o = 0usize;
            if SendMessageTimeoutW(hwnd(h), WM_GETICON, WPARAM(kind as usize), LPARAM(0), SMTO_ABORTIFHUNG, 200, Some(&mut o)).0 != 0 && o != 0 && let Some(i) = from_icon(o as isize) { return Some(i) }
        }
        let c = GetClassLongPtrW(hwnd(h), GCLP_HICON);
        (c != 0).then(|| from_icon(c as isize)).flatten()
    }
}
