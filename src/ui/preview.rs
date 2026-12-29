//! Live pictures of an app's windows, and the small name labels.
use super::{state::*, *};
use crate::win::{glass::*, status::*, util::hwnd};
use std::time::Instant;
use windows::Win32::Graphics::Dwm::*;

struct Card { win: isize, title: String, thumb: isize, size: (f32, f32) }
impl Drop for Card { fn drop(&mut self) { if self.thumb != 0 { unsafe { let _ = DwmUnregisterThumbnail(self.thumb); } } } }

pub struct Preview { pub glass: Glass, pub app: String, cards: Vec<Card>, born: Instant, on: Option<(usize, bool)>, pub dirty: bool, w: f32 }
const M: f32 = 14.0;
const CW: f32 = 208.0;
const PIC: (f32, f32) = (192.0, 112.0);
const CH: f32 = 34.0 + PIC.1 + 12.0;

impl Preview {
    pub fn new(st: &State, screen: Screen, app: &str, anchor: f32, lift: f32) -> Result<Option<Self>> {
        let Some(g) = st.group(app).filter(|g| !g.wins.is_empty()) else { return Ok(None) };
        let sw = (screen.all.right - screen.all.left) as f32 / screen.scale;
        let fit = ((sw - 40.0) / CW) as usize;
        let n = g.wins.len().min(fit.max(1));
        let w = n as f32 * CW + 8.0;
        let left = (anchor - w / 2.0).clamp(8.0, (sw - w - 8.0).max(8.0)) - M;
        let h = CH + 2.0 * M;
        let k = screen.scale;
        let at = (screen.all.left + (left * k) as i32, screen.all.bottom - ((h + FOOT + lift - M + 8.0) * k) as i32);
        let glass = Glass::new(&st.g, POP, w!("Window previews"), at, (w + 2.0 * M, h), k, WS_EX_NOACTIVATE)?;
        super::solid(glass.hwnd, k, Some(&[Rect::new(M, M, w, CH)]));
        let cards = g.wins.iter().take(n).map(|x| unsafe {
            let thumb = DwmRegisterThumbnail(glass.hwnd, hwnd(x.hwnd)).unwrap_or(0);
            let s = if thumb != 0 { DwmQueryThumbnailSourceSize(thumb).unwrap_or_default() } else { Default::default() };
            Card { win: x.hwnd, title: x.title.clone(), thumb, size: (s.cx as f32, s.cy as f32) }
        }).collect();
        Ok(Some(Self { glass, app: app.into(), cards, born: Instant::now(), on: None, dirty: true, w }))
    }
    pub fn id(&self) -> isize { self.glass.hwnd.0 as isize }
    /// False once the windows shown are no longer the app's windows.
    pub fn current(&self, st: &State) -> bool { st.group(&self.app).is_some_and(|g| !g.wins.is_empty() && self.cards.iter().all(|c| g.wins.iter().any(|w| w.hwnd == c.win)) && (g.wins.len() == self.cards.len() || g.wins.len() > self.cards.len() && self.cards.len() > 4)) }
    fn card(i: usize) -> Rect { Rect::new(M + 4.0 + i as f32 * CW, M + 4.0, CW, CH - 8.0) }
    fn close(i: usize) -> Rect { let r = Self::card(i); Rect::new(r.x + r.w - 32.0, r.y + 3.0, 26.0, 24.0) }

    pub fn draw(&mut self, st: &State) -> Result<bool> {
        let t = &st.theme;
        let k = if st.look.motion { (self.born.elapsed().as_secs_f32() / 0.16).min(1.0) } else { 1.0 };
        let e = 1.0 - (1.0 - k).powi(3);
        let dy = 10.0 * (1.0 - e);
        let s = Shape::new(Rect::new(M, M + dy, self.w, CH), 16.0, e);
        self.glass.panes(&st.g, &[s])?;
        let (cards, on) = (&self.cards, self.on);
        let g = st.group(&self.app);
        self.glass.draw(&st.g, |d| {
            d.shadow(s, 12.0, 0.2);
            d.skin(s, t);
            d.group((0.0, 0.0), (1.0, 1.0), (0.0, dy), e, || for (i, c) in cards.iter().enumerate() {
                let r = Self::card(i);
                let lit = on.is_some_and(|o| o.0 == i);
                if lit { d.fill(r, 12.0, t.hover) }
                if let Some(b) = g.and_then(|g| st.group_icon(g)) { d.image(&b, Rect::new(r.x + 10.0, r.y + 7.0, 16.0, 16.0), 1.0) }
                d.text(&c.title, Rect::new(r.x + 33.0, r.y + 2.0, r.w - 41.0 - if lit { 28.0 } else { 0.0 }, 26.0), 12.0, false, t.ink, Align::Left);
                if lit {
                    let x = Self::close(i);
                    let red = on == Some((i, true));
                    if red { d.fill(x, 7.0, Color(196, 43, 28, 1.0)) }
                    d.icon("\u{E8BB}", x, 10.0, if red { Color(255, 255, 255, 1.0) } else { t.ink });
                }
                if c.thumb == 0 { d.icon("\u{E7F4}", Rect::new(r.x, r.y + 30.0, r.w, PIC.1), 30.0, t.dim) }
            });
        })?;
        for (i, c) in self.cards.iter().enumerate().filter(|c| c.1.thumb != 0) {
            let r = Self::card(i);
            let z = self.glass.scale;
            let f = if c.size.0 > 0.0 && c.size.1 > 0.0 { (PIC.0 * z / c.size.0).min(PIC.1 * z / c.size.1).min(1.0) } else { continue };
            let (w, h) = (c.size.0 * f, c.size.1 * f);
            let (x, y) = ((r.x + r.w / 2.0) * z - w / 2.0, (r.y + 30.0 + PIC.1 / 2.0 + dy) * z - h / 2.0);
            let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY, rcDestination: RECT { left: x as i32, top: y as i32, right: (x + w) as i32, bottom: (y + h) as i32 }, opacity: (e * 255.0) as u8, fVisible: true.into(), ..Default::default() };
            unsafe { let _ = DwmUpdateThumbnailProperties(c.thumb, &p); }
        }
        self.dirty = k < 1.0;
        Ok(k < 1.0)
    }
    pub fn event(&mut self, e: &Ev) -> Option<Act> {
        let (x, y) = e.at(self.glass.scale);
        let at = (0..self.cards.len()).find(|i| Self::card(*i).has(x, y)).map(|i| (i, Self::close(i).has(x, y)));
        match e.msg {
            WM_MOUSEMOVE => { if at != self.on { self.on = at; self.dirty = true } None }
            WM_MOUSELEAVE => { self.on = None; self.dirty = true; None }
            WM_LBUTTONUP => { let (i, close) = at?; Some(if close { Act::CloseWindow(self.cards[i].win) } else { Act::Window(self.cards[i].win) }) }
            WM_MBUTTONUP => Some(Act::CloseWindow(self.cards[at?.0].win)),
            _ => None,
        }
    }
}

/// A name label.
pub struct Tip { pub glass: Glass, text: String, size: (f32, f32), pub dirty: bool }
const TM: f32 = 8.0;
impl Tip {
    /// `x`, `bottom`: middle of the lower edge, from the screen's top left in our units.
    pub fn new(st: &State, screen: Screen, text: &str, x: f32, bottom: f32) -> Result<Self> {
        let text: String = text.lines().take(4).map(|l| l.chars().take(90).collect::<String>()).collect::<Vec<_>>().join("\n");
        let w = text.lines().map(|l| st.g.measure(l, 12.0, false)).fold(0.0, f32::max).ceil() + 24.0;
        let h = text.lines().count().max(1) as f32 * 17.0 + 13.0;
        let sw = (screen.all.right - screen.all.left) as f32 / screen.scale;
        let left = (x - w / 2.0).clamp(6.0, (sw - w - 6.0).max(6.0)) - TM;
        let k = screen.scale;
        let at = (screen.all.left + (left * k) as i32, screen.all.top + ((bottom - h - TM) * k) as i32);
        let glass = Glass::new(&st.g, POP, w!("Name"), at, (w + 2.0 * TM, h + 2.0 * TM), k, WS_EX_NOACTIVATE | WS_EX_TRANSPARENT)?;
        super::solid(glass.hwnd, k, Some(&[]));
        Ok(Self { glass, text, size: (w, h), dirty: true })
    }
    pub fn draw(&mut self, st: &State) -> Result<()> {
        let s = Shape::new(Rect::new(TM, TM, self.size.0, self.size.1), 11.0, 1.0);
        self.glass.panes(&st.g, &[s])?;
        let t = &st.theme;
        self.glass.draw(&st.g, |d| {
            d.shadow(s, 6.0, 0.18);
            d.skin(s, &Theme { tint: t.tint.fade(1.3), ..*t });
            for (i, l) in self.text.lines().enumerate() { d.text(l, Rect::new(TM + 12.0, TM + 6.0 + 17.0 * i as f32, self.size.0, 17.0), 12.0, false, t.ink, Align::Left) }
        })?;
        self.dirty = false;
        Ok(())
    }
}
