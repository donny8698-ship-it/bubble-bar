//! The line at the right of a long list: drag it, or click anywhere along it to go there.
use super::*;
use crate::win::glass::{Pen, Theme};

/// How wide the part that takes the mouse is; the line itself is thinner.
const REACH: f32 = 16.0;
const EDGE: f32 = 4.0;

#[derive(Default)]
pub struct Rail {
    /// While held: how far below the handle's top it was taken, and where the mouse was last.
    grip: Option<(f32, f32)>,
    near: bool,
}
#[derive(Debug, PartialEq)]
pub enum Pull { /** Not for the line. */ No, /** For the line, with nothing to move. */ Kept, /** Scroll there, at once or gliding. */ To(f32, bool) }

/// The handle's top and height, for a list `long` in all that is scrolled down by `pos`.
fn handle(l: Rect, long: f32, pos: f32) -> Option<(f32, f32)> {
    if long <= l.h { return None }
    let h = (l.h * l.h / long).max(36.0);
    Some((l.y + EDGE + (l.h - h - 2.0 * EDGE) * (pos / (long - l.h)).clamp(0.0, 1.0), h))
}
fn scrolled(l: Rect, long: f32, top: f32, h: f32) -> f32 { ((top - l.y - EDGE) / (l.h - h - 2.0 * EDGE)).clamp(0.0, 1.0) * (long - l.h) }

/// Whether the mouse is over the line rather than over the list.
pub fn over(l: Rect, long: f32, x: f32, y: f32) -> bool { long > l.h && l.has(x, y) && x >= l.x + l.w - REACH }

impl Rail {
    pub fn lit(&self) -> bool { self.near || self.grip.is_some() }
    pub fn let_go(&mut self) { *self = Self::default() }
    pub fn event(&mut self, e: &Ev, (x, y): (f32, f32), l: Rect, long: f32, pos: f32) -> Pull {
        match e.msg {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if over(l, long, x, y) => {
                unsafe { SetCapture(hwnd(e.hwnd)); }
                self.press(y, l, long, pos)
            }
            // the button came up somewhere we were not told about
            WM_MOUSEMOVE if self.grip.is_some() && e.w & 1 == 0 => { self.grip = None; Pull::Kept }
            WM_MOUSEMOVE => { if self.grip.is_some() { return self.drag(y, l, long) } self.near = over(l, long, x, y); Pull::No }
            WM_MOUSELEAVE => { self.near = false; if self.grip.is_some() { Pull::Kept } else { Pull::No } }
            WM_LBUTTONUP if self.grip.take().is_some() => { unsafe { let _ = ReleaseCapture(); } self.near = over(l, long, x, y); Pull::Kept }
            WM_CAPTURECHANGED if self.grip.take().is_some() => Pull::Kept,
            _ => Pull::No,
        }
    }
    fn press(&mut self, y: f32, l: Rect, long: f32, pos: f32) -> Pull {
        let Some((top, h)) = handle(l, long, pos) else { return Pull::No };
        if (top..=top + h).contains(&y) { self.grip = Some((y - top, y)); return Pull::Kept }
        // beside the handle: it comes to the mouse, and can be dragged on from there
        self.grip = Some((h / 2.0, y));
        Pull::To(scrolled(l, long, y - h / 2.0, h), false)
    }
    fn drag(&mut self, y: f32, l: Rect, long: f32) -> Pull {
        let (Some((from, last)), Some((_, h))) = (self.grip, handle(l, long, 0.0)) else { return Pull::Kept };
        // Windows also reports the mouse when it has not moved, which would cut a glide short
        if y == last { return Pull::Kept }
        self.grip = Some((from, y));
        Pull::To(scrolled(l, long, y - from, h), true)
    }
    pub fn draw(&self, d: &Pen, t: &Theme, l: Rect, long: f32, pos: f32) {
        let Some((top, h)) = handle(l, long, pos) else { return };
        let w = if self.lit() { 8.0 } else { 4.0 };
        if self.lit() { d.fill(Rect::new(l.x + l.w - 3.0 - w, l.y + EDGE, w, l.h - 2.0 * EDGE), w / 2.0, t.line.fade(0.6)) }
        d.fill(Rect::new(l.x + l.w - 3.0 - w, top, w, h), w / 2.0, t.line.fade(if self.grip.is_some() { 4.0 } else if self.near { 3.0 } else { 2.0 }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const L: Rect = Rect { x: 10.0, y: 100.0, w: 300.0, h: 500.0 };
    #[test]
    fn dragging_reaches_both_ends_and_no_further() {
        let mut r = Rail::default();
        let (top, h) = handle(L, 2500.0, 0.0).unwrap();
        assert_eq!((top, h), (104.0, 100.0));
        // taken in its middle, it does not jump
        assert_eq!(r.press(150.0, L, 2500.0, 0.0), Pull::Kept);
        assert_eq!(r.drag(150.0, L, 2500.0), Pull::Kept);
        assert_eq!(r.drag(150.0 + 196.0, L, 2500.0), Pull::To(1000.0, true));
        assert_eq!(r.drag(9000.0, L, 2500.0), Pull::To(2000.0, true));
        assert_eq!(r.drag(-9000.0, L, 2500.0), Pull::To(0.0, true));
    }
    #[test]
    fn clicking_the_line_goes_there() {
        let mut r = Rail::default();
        assert_eq!(r.press(598.0, L, 2500.0, 0.0), Pull::To(2000.0, false));
        assert_eq!(r.press(102.0, L, 2500.0, 2000.0), Pull::To(0.0, false));
        // a very long list still has a handle large enough to take
        assert_eq!(handle(L, 90000.0, 0.0).unwrap().1, 36.0);
        assert!(over(L, 2500.0, 300.0, 300.0) && !over(L, 2500.0, 280.0, 300.0));
        // nothing to scroll, no line
        assert!(!over(L, 400.0, 300.0, 300.0) && handle(L, 400.0, 0.0).is_none());
    }
}
