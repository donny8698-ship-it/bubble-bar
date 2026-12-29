//! Notifications as they arrive: our own cards in the corner, for as long as Windows shows its one.
use super::{board, bubble::Say, state::*, *};
use crate::{core::{anim::track, prefs::Choice}, win::{glass::*, notes::{Card, Press}, status::*}};
use std::time::Instant;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

struct One { card: Card, born: Instant, ending: Option<Instant>, h: f32, over: bool }
pub struct Cards {
    pub glass: Glass,
    screen: Screen,
    lift: f32,
    all: Vec<One>,
    hover: Option<Act>,
    held: Option<ID2D1Bitmap1>,
    spots: Vec<(Rect, String, Act)>,
    pub dirty: bool,
}

const M: f32 = 26.0;
const W: f32 = 364.0;
const GAP: f32 = 10.0;
const MOST: usize = 4;

fn tall(st: &State, c: &Card) -> f32 { board::note_height(&st.g, &c.title, &c.body, W - 32.0) + 28.0 + if c.buttons.is_empty() { 0.0 } else { 43.0 } }

impl Cards {
    pub fn new(st: &State, screen: Screen, lift: f32) -> Result<Self> {
        let glass = Glass::new(&st.g, POP, w!("New notification from Bubble Bar"), (screen.all.right - 10, screen.all.bottom - 10), (10.0, 10.0), screen.scale, WS_EX_NOACTIVATE)?;
        Ok(Self { glass, screen, lift, all: vec![], hover: None, held: None, spots: vec![], dirty: false })
    }
    pub fn id(&self) -> isize { self.glass.hwnd.0 as isize }
    pub fn touch(&mut self) { self.held = None; self.dirty = !self.all.is_empty() }

    /// What Windows shows now. A card under the pointer stays until the pointer leaves.
    pub fn set(&mut self, st: &State, v: Vec<Card>) -> Result<()> {
        for o in &mut self.all {
            match v.iter().find(|c| c.key == o.card.key) {
                // it may have been on its way out
                Some(c) => { (o.over, o.ending) = (false, None); if *c != o.card { o.card = c.clone(); o.h = tall(st, c) } }
                None => o.over = true, // its buttons can no longer be pressed
            }
        }
        for c in v { if !self.all.iter().any(|o| o.card.key == c.key) { let h = tall(st, &c); self.all.push(One { card: c, born: Instant::now(), ending: None, h, over: false }) } }
        while self.all.len() > MOST { self.all.remove(0); }
        self.sweep();
        self.fit()
    }
    fn on(&self, key: &[i32]) -> bool { matches!(&self.hover, Some(Act::Card(k, _)) if k == key) }
    fn sweep(&mut self) {
        let gone: Vec<bool> = self.all.iter().map(|o| o.over && !self.on(&o.card.key)).collect();
        self.held = None;
        for (o, g) in self.all.iter_mut().zip(gone) { if g && o.ending.is_none() { o.ending = Some(Instant::now()) } }
        self.dirty = true;
    }
    /// Takes one away at once, after it was pressed.
    pub fn drop(&mut self, key: &[i32]) { for o in &mut self.all { if o.card.key == key && o.ending.is_none() { o.ending = Some(Instant::now()) } } self.hover = None; self.dirty = true }
    pub fn app_of(&self, key: &[i32]) -> Option<(&Card, bool)> { self.all.iter().find(|o| o.card.key == key).map(|o| (&o.card, o.over)) }
    pub fn clear(&mut self) { for o in &mut self.all { if o.ending.is_none() { o.ending = Some(Instant::now()) } } self.dirty = true }

    fn fit(&mut self) -> Result<()> {
        if self.all.is_empty() { self.glass.show(false); return Ok(()) }
        let k = self.screen.scale;
        let h = self.all.iter().map(|o| o.h + GAP).sum::<f32>() + 2.0 * M;
        let size = (W + 2.0 * M, h);
        let at = (self.screen.all.right - ((16.0 + W + M) * k) as i32, self.screen.all.bottom - ((FOOT + self.lift + 12.0 - GAP - M + h) * k) as i32);
        self.glass.place(at, size, k)?;
        let r: Vec<Rect> = self.places().into_iter().map(|p| p.1).collect();
        super::solid(self.glass.hwnd, k, Some(&r));
        self.glass.show(true);
        self.held = None;
        self.dirty = true;
        Ok(())
    }
    /// The newest is lowest, next to the bar.
    fn places(&self) -> Vec<(usize, Rect)> {
        let mut y = M;
        self.all.iter().enumerate().map(|(i, o)| { let r = Rect::new(M, y, W, o.h); y += o.h + GAP; (i, r) }).collect()
    }

    pub fn draw(&mut self, st: &State) -> Result<bool> {
        let calm = !st.look.motion;
        let before = self.all.len();
        self.all.retain(|o| o.ending.is_none_or(|e| !calm && e.elapsed().as_secs_f32() < 0.12));
        if self.all.len() != before { self.fit()? }
        if self.all.is_empty() { self.dirty = false; return Ok(false) }
        let t = &st.theme;
        let feel = [0.0, 1.0, 1.8][st.prefs.choice(Choice::Feel)];
        let mut moving = false;
        let parts: Vec<(usize, Rect, f32, f32)> = self.places().into_iter().map(|(i, r)| {
            let o = &self.all[i];
            let age = if calm { 9.0 } else { o.born.elapsed().as_secs_f32() / 0.3 };
            let mut s = track(&[(0.0, 0.5), (0.3, 0.95), (0.55, 1.0 + 0.022 * feel), (0.78, 1.0 - 0.004 * feel), (1.0, 1.0)], age);
            let mut a = (age / 0.3).min(1.0);
            if let Some(e) = o.ending { let k = e.elapsed().as_secs_f32() / 0.12; s *= 1.0 + 0.04 * k; a *= 1.0 - k }
            moving |= age < 1.0 || o.ending.is_some();
            (i, r, s, a.clamp(0.0, 1.0))
        }).collect();
        let about = |r: &Rect| (r.x + r.w * 0.8, r.y + r.h * 1.1);
        let shape = |r: &Rect, s: f32, a: f32| { let c = about(r); Shape::new(Rect::new(c.0 + (r.x - c.0) * s, c.1 + (r.y - c.1) * s, r.w * s, r.h * s), 26.0 * s, a) };
        let shapes: Vec<Shape> = parts.iter().map(|(_, r, s, a)| { let q = shape(r, *s, *a); Shape { r: q.r.grow(-0.4), ..q } }).collect();
        self.glass.panes(&st.g, &shapes)?;
        let (all, hover) = (&self.all, self.hover.as_ref());
        let mut say = Say::default();
        let contents = |d: &Pen, say: &mut Say| for (i, r, ..) in &parts {
            let c = &all[*i].card;
            let live = !all[*i].over;
            let act = |p: Press| Act::Card(c.key.clone(), p);
            say.spot(*r, &format!("{}, {}, {}", c.app, c.title, c.body), act(Press::Open));
            let icon = if c.icon.is_empty() { st.app_named(&[&c.app]).map_or(String::new(), |a| a.id.clone()) } else { c.icon.clone() };
            board::note(d, st, Rect::new(r.x + 16.0, r.y + 14.0, r.w - 32.0, r.h), &c.app, &icon, "now", &c.title, &c.body);
            say.round(d, t, Rect::new(r.x + r.w - 36.0, r.y + 10.0, 24.0, 24.0), "\u{E711}", 9.0, "Dismiss", act(Press::Away), hover);
            let n = c.buttons.len() as f32;
            let w = (r.w - 32.0 - (n - 1.0) * 8.0) / n;
            for (j, b) in c.buttons.iter().enumerate() {
                let q = Rect::new(r.x + 16.0 + j as f32 * (w + 8.0), r.y + r.h - 14.0 - 32.0, w, 32.0);
                if live { say.button(d, t, q, b, act(Press::Button(j)), hover) } else { d.fill(q, 16.0, t.sheet); d.text(b, q, 13.0, false, t.dim.fade(0.5), Align::Center) }
            }
        };
        // all of it drawn once; each card then shows its own part of the picture
        if self.held.is_none() { self.held = Some(self.glass.hold(&st.g, |d| contents(d, &mut say))?); self.spots = std::mem::take(&mut say.spots) }
        let (held, size) = (self.held.as_ref().unwrap(), (self.glass.w, self.glass.h));
        self.glass.draw(&st.g, |d| {
            for (_, r, s, a) in &parts {
                let q = shape(r, *s, *a);
                d.shadow(q, 14.0, 0.17);
                d.skin(q, &Theme { tint: t.tint.fade(1.05), ..*t });
                d.clipped(q.r, || d.held(held, size, about(r), (*s, *s), (0.0, 0.0), *a));
            }
        })?;
        self.dirty = moving;
        Ok(moving)
    }

    pub fn event(&mut self, e: &Ev) -> Option<Act> {
        let (x, y) = e.at(self.glass.scale);
        let hit = self.spots.iter().rfind(|s| s.0.has(x, y)).map(|s| s.2.clone());
        match e.msg {
            WM_MOUSEMOVE => { if hit != self.hover { self.hover = hit; self.sweep() } None }
            WM_MOUSELEAVE => { self.hover = None; self.sweep(); None }
            WM_LBUTTONUP => hit,
            _ => None,
        }
    }
}
