//! Small glass menus: app options, power, more apps, hidden icons.
use super::{state::*, *};
use crate::{core::clicks::{Clicks, Tap}, win::{glass::*, status::*, tray::{Click, Key}}};
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub enum Pic { None, Glyph(&'static str), App(String, String, isize) }
#[derive(Clone, Debug, PartialEq)]
pub enum Item { Do { text: String, pic: Pic, act: Act }, Line, Head(String) }
impl Item {
    pub fn new(text: &str, glyph: &'static str, act: Act) -> Self { Item::Do { text: text.into(), pic: if glyph.is_empty() { Pic::None } else { Pic::Glyph(glyph) }, act } }
    pub fn h(&self) -> f32 { match self { Item::Do { .. } => 34.0, Item::Line => 11.0, Item::Head(_) => 28.0 } }
}

pub enum Body { List(Vec<Item>), Icons }
pub struct Menu {
    pub glass: Glass,
    pub body: Body,
    pub screen: Screen,
    place: Place,
    size: (f32, f32),
    born: Instant,
    on: Option<usize>,
    pub dirty: bool,
    /// Opened from Start or the search, which stays open behind it.
    pub child: bool,
    clicks: Clicks<Key>,
}
const M: f32 = 14.0;
const CELL: f32 = 40.0;
const COLS: usize = 5;

/// Where a menu goes: centred over `x`, its lower edge at `bottom`, both in our units from the screen's top left.
pub struct Place { pub x: f32, pub bottom: f32 }

impl Menu {
    /// How large it is, and where its window goes in pixels.
    fn spot(st: &State, screen: &Screen, body: &Body, p: &Place) -> ((f32, f32), (i32, i32)) {
        let size = match body {
            Body::List(v) => {
                let w = v.iter().map(|i| match i { Item::Do { text, pic, .. } => st.g.measure(text, 13.0, false) + if *pic == Pic::None { 24.0 } else { 54.0 }, Item::Head(t) => st.g.measure(t, 12.0, true) + 24.0, _ => 0.0 }).fold(150.0, f32::max);
                (w.min(320.0) + 12.0, v.iter().map(Item::h).sum::<f32>() + 12.0)
            }
            Body::Icons => { let n = Self::hidden(st).len().max(1); (COLS.min(n) as f32 * CELL + 16.0, n.div_ceil(COLS) as f32 * CELL + 16.0) }
        };
        let (sw, sh) = screen.size();
        let size = (size.0, size.1.min(sh - FOOT - 40.0));
        let x = (p.x - size.0 / 2.0).clamp(8.0, (sw - size.0 - 8.0).max(8.0)) - M;
        let y = (p.bottom - size.1).max(8.0) - M;
        (size, (screen.all.left + (x * screen.scale) as i32, screen.all.top + (y * screen.scale) as i32))
    }
    pub fn new(st: &State, screen: Screen, body: Body, place: Place, child: bool) -> Result<Self> {
        let (size, at) = Self::spot(st, &screen, &body, &place);
        let glass = Glass::new(&st.g, POP, w!("Menu"), at, (size.0 + 2.0 * M, size.1 + 2.0 * M), screen.scale, WINDOW_EX_STYLE(0))?;
        super::solid(glass.hwnd, screen.scale, Some(&[Rect::new(M, M, size.0, size.1)]));
        Ok(Self { glass, body, screen, place, size, born: Instant::now(), on: None, dirty: true, child, clicks: Clicks::default() })
    }
    pub fn id(&self) -> isize { self.glass.hwnd.0 as isize }
    /// Makes room for as many hidden icons as there are now. False when there are none left.
    pub fn refit(&mut self, st: &State) -> bool {
        if Self::hidden(st).is_empty() { return false }
        let (size, at) = Self::spot(st, &self.screen, &self.body, &self.place);
        if size == self.size { return true }
        (self.size, self.on) = (size, None);
        super::solid(self.glass.hwnd, self.screen.scale, Some(&[Rect::new(M, M, size.0, size.1)]));
        self.glass.place(at, (size.0 + 2.0 * M, size.1 + 2.0 * M), self.screen.scale).is_ok()
    }

    fn rows(&self) -> Vec<(usize, Rect)> {
        let Body::List(v) = &self.body else { return vec![] };
        let mut y = M + 6.0;
        v.iter().enumerate().map(|(i, x)| { let r = Rect::new(M + 6.0, y, self.size.0 - 12.0, x.h()); y += x.h(); (i, r) }).collect()
    }
    fn cell(i: usize) -> Rect { Rect::new(M + 8.0 + (i % COLS) as f32 * CELL, M + 8.0 + (i / COLS) as f32 * CELL, CELL, CELL) }
    fn hidden(st: &State) -> Vec<&TrayIcon> { st.tray.iter().filter(|i| !i.shown).collect() }

    pub fn draw(&mut self, st: &State) -> Result<bool> {
        let t = &st.theme;
        let k = if st.look.motion { (self.born.elapsed().as_secs_f32() / 0.09).min(1.0) } else { 1.0 };
        let e = 1.0 - (1.0 - k).powi(3);
        let r = Rect::new(M, M + 8.0 * (1.0 - e), self.size.0, self.size.1);
        let s = Shape::new(r, 14.0, e);
        self.glass.panes(&st.g, &[s])?;
        let rows = self.rows();
        let on = self.on;
        let body = &self.body;
        self.glass.draw(&st.g, |d| {
            d.shadow(s, 12.0, 0.2);
            // denser than the panels: small text over anything must stay readable
            d.skin(s, &Theme { tint: t.tint.fade(1.3), ..*t });
            d.group((0.0, 0.0), (1.0, 1.0), (0.0, r.y - M), e, || match body {
                Body::List(v) => d.clipped(Rect::new(M, M, self.size.0, self.size.1), || for (i, r) in &rows {
                    match &v[*i] {
                        Item::Line => d.fill(Rect::new(r.x + 8.0, r.y + 5.0, r.w - 16.0, 1.0), 0.0, t.line),
                        Item::Head(s) => d.text(s, Rect::new(r.x + 12.0, r.y, r.w - 20.0, r.h), 12.0, true, t.dim, Align::Left),
                        Item::Do { text, pic, .. } => {
                            if on == Some(*i) { d.fill(*r, 9.0, t.hover) }
                            let x = match pic {
                                Pic::None => 12.0,
                                Pic::Glyph(g) => { d.icon(g, Rect::new(r.x + 10.0, r.y, 20.0, r.h), 14.0, t.ink); 42.0 }
                                Pic::App(id, exe, h) => { if let Some(b) = st.images.get(id, exe, *h) { d.image(&b, Rect::new(r.x + 10.0, r.y + 7.0, 20.0, 20.0), 1.0) } 42.0 }
                            };
                            d.text(text, Rect::new(r.x + x, r.y, r.w - x - 8.0, r.h), 13.0, false, t.ink, Align::Left);
                        }
                    }
                }),
                Body::Icons => for (i, x) in Self::hidden(st).iter().enumerate() {
                    let r = Self::cell(i);
                    if on == Some(i) { d.fill(r.grow(-2.0), 9.0, t.hover) }
                    if let Some(b) = &x.image { let (cx, cy) = r.mid(); d.image(b, Rect::new(cx - 8.0, cy - 8.0, 16.0, 16.0), 1.0) }
                },
            });
        })?;
        self.dirty = k < 1.0;
        Ok(k < 1.0)
    }

    pub fn event(&mut self, e: &Ev, st: &State) -> Option<Act> {
        let (x, y) = e.at(self.glass.scale);
        let at = match &self.body {
            Body::List(v) => self.rows().into_iter().find(|(i, r)| r.has(x, y) && matches!(v[*i], Item::Do { .. })).map(|x| x.0),
            Body::Icons => (0..Self::hidden(st).len()).find(|i| Self::cell(*i).has(x, y)),
        };
        let key = |i: Option<usize>| -> Option<Key> { Some(Self::hidden(st).get(i?)?.i.key) };
        let icon = |i: Option<usize>, c: Click| Some(Act::Tray(key(i)?, c));
        match (e.msg, &self.body) {
            (WM_MOUSEMOVE, _) => { self.set(at); None }
            (WM_MOUSELEAVE, _) => { self.set(None); None }
            (WM_LBUTTONUP, Body::Icons) => self.clicks.release(key(at)).map(|(k, t)| Act::Tray(k, if t == Tap::Twice { Click::Double } else { Click::Left })),
            (WM_LBUTTONDBLCLK, Body::Icons) => { self.clicks.double_press(key(at)); None }
            (WM_RBUTTONUP, Body::Icons) => icon(at, Click::Right),
            (WM_LBUTTONUP, Body::List(_)) => self.run(at),
            (WM_KEYDOWN, _) => match VIRTUAL_KEY(e.w as u16) {
                VK_ESCAPE => Some(Act::CloseMenu),
                VK_DOWN | VK_TAB | VK_RIGHT => { self.go(1, st); None }
                VK_UP | VK_LEFT => { self.go(-1, st); None }
                VK_RETURN | VK_SPACE => if matches!(self.body, Body::Icons) { icon(self.on, Click::Left) } else { self.run(self.on) },
                _ => None,
            },
            _ => None,
        }
    }
    fn set(&mut self, i: Option<usize>) { if self.on != i { self.on = i; self.dirty = true } }
    fn run(&self, i: Option<usize>) -> Option<Act> { let Body::List(v) = &self.body else { return None }; match v.get(i?)? { Item::Do { act, .. } => Some(act.clone()), _ => None } }
    fn go(&mut self, by: isize, st: &State) {
        let ok: Vec<usize> = match &self.body { Body::List(v) => (0..v.len()).filter(|i| matches!(v[*i], Item::Do { .. })).collect(), Body::Icons => (0..Self::hidden(st).len()).collect() };
        if ok.is_empty() { return }
        let at = self.on.and_then(|o| ok.iter().position(|x| *x == o));
        let n = match at { None if by > 0 => 0, None => ok.len() - 1, Some(a) => (a as isize + by).rem_euclid(ok.len() as isize) as usize };
        self.set(Some(ok[n]));
    }
    /// The name of the icon being pointed at.
    pub fn tip(&self, st: &State) -> Option<(f32, f32, String)> {
        let Body::Icons = self.body else { return None };
        let r = Self::cell(self.on?);
        let t = Self::hidden(st).get(self.on?)?.i.tip.clone();
        (!t.is_empty()).then_some((r.mid().0, r.y, t))
    }
}
