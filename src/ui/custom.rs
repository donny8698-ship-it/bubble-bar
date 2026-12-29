//! The settings page. Every change shows on the real bar straight away, so the bar is the preview.
use super::{state::*, *};
use crate::{
    core::{anim::Spring, prefs::{Choice, Level, Prefs, Switch}, tide::Provider},
    win::{glass::*, signin, status::*},
};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Ctl { Tab(usize), Close, Reset, Pick(Choice, usize), Source(usize), Slide(Level), Flip(Switch), SignIn }
enum Drag { Level(Level), Window((i32, i32), (i32, i32)) }

pub struct Custom {
    pub glass: Glass,
    pub screen: Screen,
    tab: usize,
    spots: Vec<(Rect, Ctl)>,
    hover: Option<Ctl>,
    press: Option<Ctl>,
    focus: Option<Ctl>,
    drag: Option<Drag>,
    motion: HashMap<Ctl, Spring>,
    sign_in: bool,
    /// What "Back to defaults" replaced, until something else is changed.
    before: Option<Prefs>,
    born: Instant,
    pub dirty: bool,
}

const M: f32 = 24.0;
const W: f32 = 520.0;
const H: f32 = 488.0;
const HEAD: f32 = 58.0;
const ROW: f32 = 52.0;
const TABS: [&str; 4] = ["Glass", "Shape", "Buttons", "Behaviour"];
/// Colours mixed into the glass, in the order of the tint options. The first leaves it as it is.
pub const TINTS: [(u8, u8, u8); 7] = [(120, 130, 145), (24, 104, 196), (10, 142, 138), (112, 74, 214), (206, 58, 116), (212, 92, 30), (74, 136, 60)];
const BUTTONS: [(&str, Switch); 8] = [("Search", Switch::Search), ("Task View", Switch::Tasks), ("File Explorer", Switch::Files), ("PC usage", Switch::Pc), ("Tide", Switch::Tide), ("Weather", Switch::Weather), ("Date", Switch::Date), ("Bell", Switch::Bell)];

impl Custom {
    pub fn new(st: &State, screen: Screen, lift: f32) -> Result<Self> {
        let k = screen.scale;
        let (sw, sh) = ((screen.all.right - screen.all.left) as f32 / k, (screen.all.bottom - screen.all.top) as f32 / k);
        let (x, y) = (((sw - W) / 2.0).max(0.0) - M, (sh - FOOT - lift - 22.0 - H).max(0.0) - M);
        let at = (screen.all.left + (x * k) as i32, screen.all.top + (y * k) as i32);
        let glass = Glass::new(&st.g, POP, w!("Bubble Bar settings"), at, (W + 2.0 * M, H + 2.0 * M), k, WINDOW_EX_STYLE(0))?;
        super::solid(glass.hwnd, k, Some(&[Rect::new(M, M, W, H)]));
        Ok(Self { glass, screen, tab: 0, spots: vec![], hover: None, press: None, focus: None, drag: None, motion: HashMap::new(), sign_in: signin::on(), before: None, born: Instant::now(), dirty: true })
    }
    pub fn id(&self) -> isize { self.glass.hwnd.0 as isize }

    pub fn draw(&mut self, st: &State, dt: f32) -> Result<bool> {
        let t = &st.theme;
        let p = &st.prefs;
        let k = if st.look.motion { (self.born.elapsed().as_secs_f32() / 0.18).min(1.0) } else { 1.0 };
        let e = 1.0 - (1.0 - k).powi(3);
        let r = Rect::new(M, M + 10.0 * (1.0 - e), W, H);
        let skin = Shape::new(r, 26.0, e);
        self.glass.panes(&st.g, &[skin])?;

        // everything that glides: sliders, switches and the lit option
        let mut moving = k < 1.0;
        let mut glide = |c: Ctl, to: f32| -> f32 {
            let s = self.motion.entry(c).or_insert_with(|| Spring::new(to, 4.2, 0.62));
            s.target = to;
            if st.look.motion { moving |= s.step(dt) } else { s.snap(to) }
            s.pos
        };
        let tab_at = glide(Ctl::Tab(0), self.tab as f32);
        let mut at = |c: Ctl| match c {
            Ctl::Pick(x, _) => glide(Ctl::Pick(x, 0), p.choice(x) as f32),
            Ctl::Source(_) => glide(Ctl::Source(0), st.picked().map_or(0, |p| p as usize + 1) as f32),
            Ctl::Slide(l) => glide(c, p.share(l)),
            Ctl::Flip(s) => glide(c, p.on(s) as u8 as f32),
            Ctl::SignIn => glide(c, self.sign_in as u8 as f32),
            _ => 0.0,
        };
        let (tab, hover, press, focus) = (self.tab, self.hover, self.press, self.focus);
        let undo = self.before.is_some();
        let dragged = match self.drag { Some(Drag::Level(l)) => Some(l), _ => None };
        let mut spots: Vec<(Rect, Ctl)> = vec![];
        self.glass.draw(&st.g, |d| {
            d.shadow(skin, 20.0, 0.2);
            d.skin(skin, &Theme { tint: t.tint.fade(1.3), ..*t });
            d.group((0.0, 0.0), (1.0, 1.0), (0.0, r.y - M), e, || {
                d.text("Bubble Bar settings", Rect::new(M + 26.0, M + 10.0, 300.0, HEAD - 14.0), 17.0, true, t.ink, Align::Left);
                let x = Rect::new(M + W - 50.0, M + 15.0, 34.0, 34.0);
                if hover == Some(Ctl::Close) { d.fill(x, 17.0, t.hover) }
                d.icon("\u{E8BB}", x, 11.0, t.ink);

                let bar = Rect::new(M + 22.0, M + HEAD, W - 44.0, 34.0);
                spots.extend(options(d, t, bar, &TABS, tab, tab_at, hover, Ctl::Tab));

                let line = |n: usize| Rect::new(M + 26.0, M + HEAD + 48.0 + n as f32 * ROW, W - 52.0, ROW);
                let label = |r: Rect, name: &str, now: &str| {
                    let y = if now.is_empty() { r.y + (ROW - 18.0) / 2.0 } else { r.y + 8.0 };
                    d.text(name, Rect::new(r.x, y, 190.0, 18.0), 13.5, false, t.ink, Align::Left);
                    if !now.is_empty() { d.text(now, Rect::new(r.x, y + 18.0, 190.0, 16.0), 12.0, false, t.dim, Align::Left) }
                };
                let right = |r: Rect, w: f32, h: f32| Rect::new(r.x + r.w - w, r.y + (ROW - h) / 2.0, w, h);
                let choice = |r: Rect, c: Choice, at: f32| options(d, t, right(r, 288.0, 32.0), Prefs::options(c), p.choice(c), at, hover, |i| Ctl::Pick(c, i));
                match tab {
                    0 => {
                        let l = line(0);
                        label(l, "Light or dark", if p.choice(Choice::Theme) == 0 { "Same as Windows" } else { "" });
                        spots.extend(choice(l, Choice::Theme, at(Ctl::Pick(Choice::Theme, 0))));
                        let l = line(1);
                        let names = Prefs::options(Choice::Tint);
                        let seen = if let Some(Ctl::Pick(Choice::Tint, i)) = hover { i } else { p.choice(Choice::Tint) };
                        label(l, "Tint", names[seen]);
                        let r = right(l, 288.0, 36.0);
                        let on = at(Ctl::Pick(Choice::Tint, 0));
                        d.circle(r.x + 18.0 + on * 36.0, r.y + 18.0, 16.5, 2.0, t.ink);
                        for i in 0..names.len() {
                            let b = Rect::new(r.x + i as f32 * 36.0, r.y, 36.0, 36.0);
                            let (cx, cy) = b.mid();
                            let c = TINTS.get(i).copied().unwrap_or_else(accent);
                            droplet(d, cx, cy, if hover == Some(Ctl::Pick(Choice::Tint, i)) { 13.0 } else { 11.5 }, Color(c.0, c.1, c.2, if i == 0 { 0.45 } else { 0.95 }));
                            spots.push((b, Ctl::Pick(Choice::Tint, i)));
                        }
                        let l = line(2);
                        label(l, "Strength", "See-through to solid");
                        spots.push(slider(d, t, right(l, 288.0, 32.0), Level::Strength, at(Ctl::Slide(Level::Strength)), dragged, hover));
                        let l = line(3);
                        let names = Prefs::options(Choice::Rings);
                        let seen = if let Some(Ctl::Pick(Choice::Rings, i)) = hover { i } else { p.choice(Choice::Rings) };
                        label(l, "Ring colours", names[seen]);
                        let r = right(l, 288.0, 44.0);
                        let step = 288.0 / names.len() as f32;
                        let on = at(Ctl::Pick(Choice::Rings, 0));
                        d.fill(Rect::new(r.x + on * step, r.y, step, 44.0), 16.0, t.hover);
                        for i in 0..names.len() {
                            let b = Rect::new(r.x + i as f32 * step, r.y, step, 44.0);
                            if hover == Some(Ctl::Pick(Choice::Rings, i)) { d.fill(b, 16.0, t.sheet) }
                            let c = bar::rings(i);
                            let (cx, cy) = b.mid();
                            for (rad, n, k) in [(15.5, 0, 0.72), (11.6, 1, 0.56), (7.7, 2, 0.84)] { d.circle(cx, cy, rad, 2.6, t.line); d.arc(cx, cy, rad, 2.6, k, c[n][!t.dark as usize]) }
                            spots.push((b, Ctl::Pick(Choice::Rings, i)));
                        }
                    }
                    1 => {
                        let l = line(0);
                        label(l, "Position", "");
                        spots.extend(choice(l, Choice::Place, at(Ctl::Pick(Choice::Place, 0))));
                        for (n, (name, note, v)) in [("Corners", "Square to round", Level::Round), ("Space between", "Close to far apart", Level::Gap), ("App icons", "Small to large", Level::Icon)].into_iter().enumerate() {
                            let l = line(n + 1);
                            label(l, name, note);
                            spots.push(slider(d, t, right(l, 288.0, 32.0), v, at(Ctl::Slide(v)), dragged, hover));
                        }
                    }
                    2 => {
                        for (n, (name, s)) in BUTTONS.into_iter().enumerate() {
                            let l = line(n / 2);
                            let w = (l.w - 28.0) / 2.0;
                            let l = Rect::new(l.x + (n % 2) as f32 * (w + 28.0), l.y, w, ROW);
                            label(l, name, "");
                            toggle(d, t, right(l, 46.0, 26.0), at(Ctl::Flip(s)), hover == Some(Ctl::Flip(s)));
                            spots.push((l, Ctl::Flip(s)));
                        }
                        d.text("Start, your apps, the tray and the time always stay.", Rect::new(M + 26.0, line(4).y, W - 52.0, 30.0), 12.5, false, t.dim, Align::Left);
                    }
                    _ => {
                        let l = line(0);
                        label(l, "Bubbles move like", "");
                        spots.extend(choice(l, Choice::Feel, at(Ctl::Pick(Choice::Feel, 0))));
                        let l = line(1);
                        label(l, "Tide shows", if st.picked().is_none() { "Whichever you used last" } else { "" });
                        let names = ["Latest", Provider::ALL[0].name(), Provider::ALL[1].name(), Provider::ALL[2].name()];
                        spots.extend(options(d, t, right(l, 288.0, 32.0), &names, st.picked().map_or(0, |p| p as usize + 1), at(Ctl::Source(0)), hover, Ctl::Source));
                        for (n, (name, c)) in [("Icons grow when pointed at", Ctl::Flip(Switch::Grow)), ("Windows key opens this Start menu", Ctl::Flip(Switch::Keys)), ("Bubble Bar shows notifications", Ctl::Flip(Switch::Notes)), ("Open Bubble Bar when I sign in", Ctl::SignIn)].into_iter().enumerate() {
                            let l = line(n + 2);
                            d.text(name, Rect::new(l.x, l.y, 380.0, ROW), 13.5, false, t.ink, Align::Left);
                            toggle(d, t, right(l, 46.0, 26.0), at(c), hover == Some(c));
                            spots.push((l, c));
                        }
                    }
                }
                let y = M + H - 50.0;
                let b = Rect::new(M + 22.0, y, 150.0, 34.0);
                d.fill(b, 17.0, if press == Some(Ctl::Reset) { t.hover.fade(2.2) } else if hover == Some(Ctl::Reset) { t.hover.fade(1.7) } else { t.hover });
                d.text(if undo { "Undo" } else { "Back to defaults" }, b, 13.0, false, t.ink, Align::Center);
                spots.push((b, Ctl::Reset));
                spots.push((x, Ctl::Close));
                if let Some((r, _)) = spots.iter().find(|s| Some(s.1) == focus) { let r = if matches!(focus, Some(Ctl::Flip(_) | Ctl::SignIn)) { Rect::new(r.x - 10.0, r.y + 5.0, r.w + 20.0, r.h - 10.0) } else { r.grow(1.0) }; d.line(r, 15.0, 2.0, &d.gradient((r.x, 0.0), (r.x + r.w, 0.0), &[(0.0, t.accent), (1.0, t.accent)])) }
            });
        })?;
        self.spots = spots;
        self.dirty = moving;
        Ok(moving)
    }

    pub fn event(&mut self, e: &Ev, st: &State) -> Option<Act> {
        let (x, y) = e.at(self.glass.scale);
        let hit = self.spots.iter().find(|s| s.0.has(x, y)).map(|s| s.1);
        match e.msg {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                self.dirty = true;
                self.focus = None;
                unsafe { SetCapture(self.glass.hwnd); }
                match hit {
                    Some(Ctl::Slide(l)) => { self.drag = Some(Drag::Level(l)); return self.slide(l, x, st, false) }
                    None if y < M + HEAD => {
                        let (mut p, mut r) = (POINT::default(), RECT::default());
                        unsafe { let _ = GetCursorPos(&mut p); let _ = GetWindowRect(self.glass.hwnd, &mut r); }
                        self.drag = Some(Drag::Window((p.x, p.y), (r.left, r.top)));
                    }
                    c => self.press = c,
                }
                None
            }
            WM_MOUSEMOVE => match self.drag {
                Some(Drag::Level(l)) => self.slide(l, x, st, false),
                Some(Drag::Window(from, at)) => {
                    let mut p = POINT::default();
                    unsafe { let _ = GetCursorPos(&mut p); let _ = SetWindowPos(self.glass.hwnd, None, at.0 + p.x - from.0, at.1 + p.y - from.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
                    None
                }
                None => { if self.hover != hit { self.hover = hit; self.dirty = true } None }
            },
            WM_MOUSELEAVE => { if self.drag.is_none() && self.hover.take().is_some() { self.dirty = true } None }
            WM_LBUTTONUP => {
                self.dirty = true;
                let (drag, press) = (self.drag.take(), self.press.take());
                unsafe { let _ = ReleaseCapture(); }
                match drag {
                    Some(Drag::Level(l)) => self.slide(l, x, st, true),
                    Some(_) => None,
                    None => if hit.is_some() && press == hit { self.run(hit?, st) } else { None },
                }
            }
            // something else took the pointer: keep what was chosen so far
            WM_CAPTURECHANGED => { self.press = None; self.dirty = true; matches!(self.drag.take(), Some(Drag::Level(_))).then_some(Act::Prefs(st.prefs, true)) }
            WM_KEYDOWN => self.key(VIRTUAL_KEY(e.w as u16), st),
            _ => None,
        }
    }
    fn slide(&mut self, l: Level, x: f32, st: &State, done: bool) -> Option<Act> {
        self.dirty = true;
        self.before = None;
        let r = self.spots.iter().find(|s| s.1 == Ctl::Slide(l))?.0;
        Some(Act::Prefs(st.prefs.set_share(l, (x - r.x - KNOB) / (r.w - 2.0 * KNOB)), done))
    }
    fn run(&mut self, c: Ctl, st: &State) -> Option<Act> {
        self.dirty = true;
        if matches!(c, Ctl::Pick(..) | Ctl::Flip(_)) { self.before = None }
        match c {
            Ctl::Tab(n) => { self.tab = n; None }
            Ctl::Close => Some(Act::CloseCustom),
            Ctl::Reset => match self.before.take() {
                Some(p) => Some(Act::Prefs(p, true)),
                None if st.prefs == Prefs::default() => None,
                None => { self.before = Some(st.prefs); Some(Act::Prefs(Prefs::default(), true)) }
            },
            Ctl::Pick(c, n) => Some(Act::Prefs(st.prefs.choose(c, n), true)),
            Ctl::Source(n) => Some(Act::Source(n.checked_sub(1).map(|i| Provider::ALL[i]))),
            Ctl::Flip(s) => Some(Act::Prefs(st.prefs.flip(s), true)),
            // show what Windows has really stored, not what was asked for
            Ctl::SignIn => { signin::set(!self.sign_in); self.sign_in = signin::on(); None }
            Ctl::Slide(_) => None,
        }
    }
    fn key(&mut self, k: VIRTUAL_KEY, st: &State) -> Option<Act> {
        self.dirty = true;
        let n = self.spots.len();
        let i = self.focus.and_then(|f| self.spots.iter().position(|s| s.1 == f));
        let back = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let by = match k {
            VK_ESCAPE => return Some(Act::CloseCustom),
            VK_TAB if back => -1,
            VK_UP => -1,
            VK_TAB | VK_DOWN => 1,
            VK_LEFT | VK_RIGHT => {
                let way = if k == VK_RIGHT { 1 } else { -1 };
                if let Some(Ctl::Slide(l)) = self.focus { self.before = None; return Some(Act::Prefs(st.prefs.set_share(l, st.prefs.share(l) + way as f32 * Prefs::step(l)), true)) }
                way
            }
            VK_RETURN | VK_SPACE => return self.run(self.focus?, st),
            _ => return None,
        };
        if n > 0 { self.focus = Some(self.spots[match i { Some(i) => (i as isize + by).rem_euclid(n as isize) as usize, None if by > 0 => 0, None => n - 1 }].1) }
        None
    }
}

const KNOB: f32 = 12.0;

/// A row of words with the chosen one lit; `at` glides from the old one to the new.
#[allow(clippy::too_many_arguments)]
fn options(d: &Pen, t: &Theme, r: Rect, names: &[&str], on: usize, at: f32, hover: Option<Ctl>, ctl: impl Fn(usize) -> Ctl) -> Vec<(Rect, Ctl)> {
    let w = r.w / names.len() as f32;
    let round = r.h / 2.0;
    d.fill(r, round, t.sheet);
    d.fill(Rect::new(r.x + at.clamp(-0.1, names.len() as f32 - 0.9) * w, r.y, w, r.h), round, t.hover.fade(1.4));
    names.iter().enumerate().map(|(i, n)| {
        let b = Rect::new(r.x + i as f32 * w, r.y, w, r.h);
        let c = ctl(i);
        d.text(n, b, 12.5, i == on, if i == on || hover == Some(c) { t.ink } else { t.dim }, Align::Center);
        (b, c)
    }).collect()
}
/// A tube of water with a bubble floating at its end.
fn slider(d: &Pen, t: &Theme, r: Rect, l: Level, at: f32, dragged: Option<Level>, hover: Option<Ctl>) -> (Rect, Ctl) {
    let at = at.clamp(-0.02, 1.02);
    let tube = Rect::new(r.x, r.y + r.h / 2.0 - 7.0, r.w, 14.0);
    let x = r.x + KNOB + at * (r.w - 2.0 * KNOB);
    d.fill(tube, 7.0, t.sheet);
    d.line(tube.grow(-0.5), 6.5, 1.0, &d.gradient((r.x, 0.0), (r.x + r.w, 0.0), &[(0.0, t.line), (1.0, t.line)]));
    let full = Rect::new(tube.x + 1.5, tube.y + 1.5, (x - tube.x + 4.0).max(11.0), 11.0);
    d.fill_with(full, 5.5, &d.gradient((full.x, 0.0), (full.x + full.w, 0.0), &[(0.0, t.accent.fade(0.45)), (1.0, t.accent.fade(0.9))]));
    let size = if dragged == Some(l) { 13.5 } else if hover == Some(Ctl::Slide(l)) { 12.5 } else { 11.5 };
    droplet(d, x, tube.mid().1, size, t.accent);
    (r, Ctl::Slide(l))
}
fn toggle(d: &Pen, t: &Theme, r: Rect, at: f32, lit: bool) {
    d.fill(r, r.h / 2.0, if lit { t.hover } else { t.sheet });
    d.fill(r, r.h / 2.0, t.accent.fade(0.75 * at.clamp(0.0, 1.0)));
    d.line(r.grow(-0.5), r.h / 2.0, 1.0, &d.gradient((r.x, 0.0), (r.x + r.w, 0.0), &[(0.0, t.line), (1.0, t.line)]));
    let x = r.x + 13.0 + at.clamp(-0.08, 1.08) * (r.w - 26.0);
    droplet(d, x, r.y + r.h / 2.0, 9.0, if t.dark { Color(255, 255, 255, 0.55 + 0.4 * at.clamp(0.0, 1.0)) } else { Color(255, 255, 255, 1.0) });
}
/// A drop of coloured water with the light on its upper left.
fn droplet(d: &Pen, x: f32, y: f32, r: f32, c: Color) {
    d.dot(x, y + 1.0, r + 0.8, Color(0, 0, 0, 0.18));
    d.dot(x, y, r, c);
    d.dot(x + r * 0.12, y + r * 0.3, r * 0.62, Color(255, 255, 255, 0.10));
    d.dot(x - r * 0.32, y - r * 0.38, r * 0.27, Color(255, 255, 255, 0.72));
    d.circle(x, y, r - 0.5, 1.0, Color(255, 255, 255, 0.45));
}
