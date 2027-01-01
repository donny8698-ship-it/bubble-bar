//! The water bubble that comes up from the bar: the tide chart, notifications, or widgets.
use super::{almanac::Seen, rail::{Pull, Rail}, bar::Hit, board, gauges, state::*, *};
use crate::{core::{anim::{Spring, track}, prefs::Choice, tide::Provider}, win::{glass::*, status::*}};
use std::time::Instant;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Gauges, Notes, Widgets }

/// What can be pressed in a bubble, collected while drawing it.
#[derive(Default)]
pub struct Say { pub spots: Vec<(Rect, String, Act)>, pub clip: Option<Rect> }
impl Say {
    pub fn spot(&mut self, r: Rect, name: &str, act: Act) {
        let r = match self.clip { Some(c) => { let (y, b) = (r.y.max(c.y), (r.y + r.h).min(c.y + c.h)); Rect::new(r.x, y, r.w, b - y) } None => r };
        if r.h > 4.0 { self.spots.push((r, name.into(), act)) }
    }
    pub fn button(&mut self, d: &Pen, t: &Theme, r: Rect, name: &str, act: Act, hover: Option<&Act>) {
        d.fill(r, r.h / 2.0, if hover == Some(&act) { t.hover.fade(1.8) } else { t.hover });
        d.text(name, Rect::new(r.x + 8.0, r.y, r.w - 16.0, r.h), 13.0, false, t.ink, Align::Center);
        self.spot(r, name, act);
    }
    /// The one thing to do next.
    pub fn main_button(&mut self, d: &Pen, r: Rect, name: &str, act: Act, hover: Option<&Act>) {
        d.fill(r, r.h / 2.0, if hover == Some(&act) { Color(38, 124, 208, 1.0) } else { Color(23, 105, 184, 1.0) });
        d.text(name, Rect::new(r.x + 8.0, r.y, r.w - 16.0, r.h), 13.0, true, Color(255, 255, 255, 1.0), Align::Center);
        self.spot(r, name, act);
    }
    pub fn round(&mut self, d: &Pen, t: &Theme, r: Rect, glyph: &str, size: f32, name: &str, act: Act, hover: Option<&Act>) {
        if hover == Some(&act) { d.fill(r, r.h / 2.0, t.hover) }
        d.icon(glyph, r, size, t.ink);
        self.spot(r, name, act);
    }
}

pub struct Bubble {
    pub glass: Glass,
    pub kind: Kind,
    /// The button it came from.
    pub from: Hit,
    screen: Screen,
    anchor: f32,
    left: f32,
    size: (f32, f32),
    /// The most it may grow to.
    room: f32,
    born: Instant,
    ending: Option<Instant>,
    hover: Option<Act>,
    focus: Option<usize>,
    spots: Vec<(Rect, String, Act)>,
    /// The contents as a picture, while the bubble changes size.
    held: Option<ID2D1Bitmap1>,
    /// Which chart is shown, and since when: its lines are drawn from left to right.
    chart: ((Provider, gauges::View), Instant),
    mouse: Option<(f32, f32)>,
    /// A program with several windows, about to be closed.
    sure: Option<String>,
    scroll: Spring,
    rail: Rail,
    /// The height that would show everything.
    full: f32,
    /// Months away from this one that the calendar shows.
    pub month: i32,
    /// The day that the local calendars tell about.
    pub seen: Seen,
    pub dirty: bool,
}

const M: f32 = 36.0;
/// Seconds until the bubble has settled. Its text can be read after about half of this.
const OPEN: f32 = 0.34;
/// Seconds the lines of the chart take to be drawn.
const DRAWN: f32 = 0.55;

impl Bubble {
    pub fn new(st: &State, screen: Screen, kind: Kind, from: Hit, anchor: f32, lift: f32) -> Result<Self> {
        let k = screen.scale;
        let (sw, sh) = screen.size();
        let w = match kind { Kind::Gauges => gauges::W, Kind::Notes => board::NOTES_W, Kind::Widgets => board::WIDGETS_W };
        let left = (anchor - w / 2.0).clamp(12.0, (sw - w - 12.0).max(12.0));
        let room = (sh - FOOT - lift - 12.0 - 16.0).max(200.0);
        let full = height(st, kind);
        let h = full.min(room);
        let size = (w + 2.0 * M, h + M + 12.0 + FOOT);
        let at = (screen.all.left + ((left - M) * k) as i32, screen.all.bottom - ((size.1 + lift) * k).round() as i32);
        let title = match kind { Kind::Gauges => w!("PC and Tide"), Kind::Notes => w!("Notifications"), Kind::Widgets => w!("Widgets") };
        let glass = Glass::new(&st.g, POP, title, at, size, k, WINDOW_EX_STYLE(0))?;
        let b = Self { glass, kind, from, screen, anchor, left, size: (w, h), room, born: Instant::now(), ending: None, hover: None, focus: None, spots: vec![], held: None, chart: ((st.provider(), st.view), Instant::now() + std::time::Duration::from_millis(140)), mouse: None, sure: None, scroll: Spring::new(0.0, 5.0, 0.95), rail: Rail::default(), full, month: 0, seen: Seen::default(), dirty: true };
        super::solid(b.glass.hwnd, k, Some(&[b.skin()]));
        Ok(b)
    }
    fn skin(&self) -> Rect { Rect::new(M, self.glass.h - FOOT - 12.0 - self.size.1, self.size.0, self.size.1) }
    pub fn id(&self) -> isize { self.glass.hwnd.0 as isize }
    pub fn screen(&self) -> Screen { self.screen }
    pub fn ending(&self) -> bool { self.ending.is_some() }
    pub fn finish(&mut self) { if self.ending.is_none() { self.ending = Some(Instant::now()); self.dirty = true; super::solid(self.glass.hwnd, self.glass.scale, Some(&[])) } }
    /// Something it shows has changed.
    pub fn touch(&mut self) { self.dirty = true; self.held = None }
    pub fn over(&self, calm: bool) -> bool { self.ending.is_some_and(|e| calm || e.elapsed().as_secs_f32() > 0.12) }

    /// Where the line for scrolling is, and how long the whole is.
    fn line(&self, r: Rect) -> (Rect, f32) { if self.kind == Kind::Widgets { board::widgets_rail(r, self.full) } else { board::rail(r, self.full) } }
    /// The contents can need more or less room after news arrives.
    pub fn fit(&mut self, st: &State, lift: f32) -> Result<()> {
        self.touch();
        self.full = height(st, self.kind);
        let h = self.full.min(self.room);
        if h == self.size.1 { return Ok(()) }
        self.size.1 = h;
        let size = (self.size.0 + 2.0 * M, h + M + 12.0 + FOOT);
        let k = self.screen.scale;
        self.glass.place((self.screen.all.left + ((self.left - M) * k) as i32, self.screen.all.bottom - ((size.1 + lift) * k).round() as i32), size, k)?;
        super::solid(self.glass.hwnd, k, Some(&[self.skin()]));
        Ok(())
    }

    pub fn draw(&mut self, st: &State, dt: f32) -> Result<bool> {
        let calm = !st.look.motion;
        let t = &st.theme;
        let age = if calm { 9.0 } else { self.born.elapsed().as_secs_f32() };
        let skin = self.skin();
        let about = (M + self.anchor - self.left, skin.y + skin.h + 32.0);
        // growing out of the button, then settling with a wobble
        let k = age / OPEN + 0.12;
        let (mut sx, mut sy) = (track(&[(0.0, 0.07), (0.22, 0.5), (0.42, 1.07), (0.58, 0.965), (0.74, 1.02), (0.88, 0.995), (1.0, 1.0)], k), track(&[(0.0, 0.07), (0.22, 0.62), (0.42, 0.96), (0.58, 1.04), (0.74, 0.985), (0.88, 1.005), (1.0, 1.0)], k));
        // calm has no overshoot, jelly has more of it; a large bubble wobbles less, so it covers the same distance
        let feel = [0.0, 1.0, 2.3][st.prefs.choice(Choice::Feel)] * (340.0 / skin.w.max(skin.h)).min(1.0);
        let much = 1.0 + (feel - 1.0) * ((k - 0.2) / 0.22).clamp(0.0, 1.0);
        for s in [&mut sx, &mut sy] { if *s > 1.0 || k > 0.42 { *s = 1.0 + (*s - 1.0) * much } }
        let mut a = 1.0;
        if let Some(e) = self.ending {
            let p = e.elapsed().as_secs_f32() / 0.11;
            let s = track(&[(0.0, 1.0), (0.45, 1.02), (1.0, 1.06)], p);
            (sx, sy, a) = (sx * s, sy * s, track(&[(0.0, 1.0), (0.45, 0.85), (1.0, 0.0)], p));
        }
        let r = Rect::new(about.0 + (skin.x - about.0) * sx, about.1 + (skin.y - about.1) * sy, skin.w * sx, skin.h * sy);
        let w = age / (OPEN * 1.3);
        let half = (r.w / 2.0, r.h / 2.0);
        let end = if self.kind == Kind::Gauges { 44.0 } else { 32.0 };
        let round = |v: &[(f32, f32)], h: f32| { let p = track(v, w); if p > 1.0 { p } else { h * p } };
        // below 1 the figure is a share of the half size, above 1 it is a length
        let rx = if w < 0.42 { half.0 * track(&[(0.2, 1.0), (0.42, 0.9)], w) } else { round(&[(0.42, 90.0), (0.58, end + 18.0), (0.74, end + 2.0), (1.0, end)], half.0) };
        let ry = if w < 0.42 { half.1 * track(&[(0.2, 1.0), (0.42, 0.9)], w) } else { round(&[(0.42, 100.0), (0.58, end + 8.0), (0.74, end + 8.0), (0.88, end - 1.0), (1.0, end)], half.1) };
        let shape = Shape { r, rx, ry, a };
        self.glass.panes(&st.g, &[Shape { r: r.grow(-0.4), ..shape }])?;
        let inside = match self.ending { Some(e) => (1.0 - e.elapsed().as_secs_f32() / 0.06).max(0.0), None => ((age - 0.07) / 0.11).clamp(0.0, 1.0) };

        let mut moving = !calm && (self.ending.is_some() || age < OPEN * 1.3 + 0.1);
        if self.kind == Kind::Gauges {
            if self.chart.0 != (st.provider(), st.view) { self.chart = ((st.provider(), st.view), Instant::now()) }
            // a program that has closed since needs no answer
            if self.sure.as_ref().is_some_and(|f| !st.top.iter().any(|h| h.file == *f) || st.windows_of(f).len() < 2) { self.sure = None }
        }
        let drawn = if calm { 1.0 } else { let k = (self.chart.1.elapsed().as_secs_f32() / DRAWN).min(1.0); moving |= k < 1.0 && self.kind == Kind::Gauges; 1.0 - (1.0 - k).powi(3) };
        if calm { let y = self.scroll.target; self.scroll.snap(y) } else { moving |= self.scroll.step(dt) & !self.scroll.land() }

        let drops = if calm { vec![] } else { self.drops(about, skin) };
        moving |= !drops.is_empty();
        let mut say = Say::default();
        let (hover, kind, month, focus) = (self.hover.as_ref(), self.kind, self.month, self.focus);
        let (mouse, sure, scroll) = (self.mouse, self.sure.as_deref(), self.scroll.pos);
        let (rail, line, seen) = (&self.rail, self.line(skin), self.seen);
        let contents = |d: &Pen, say: &mut Say| {
            match kind {
                Kind::Gauges => gauges::large(d, st, skin, gauges::Seen { drawn, mouse, sure }, hover, say),
                Kind::Notes => { board::notes(d, st, skin, scroll, month, hover, say); rail.draw(d, t, line.0, line.1, scroll) }
                // on a low screen it does not all fit, and scrolls
                Kind::Widgets => { let room = skin.grow(-1.0); say.clip = Some(room); d.clipped(room, || board::widgets(d, st, Rect { y: skin.y - scroll, ..skin }, month, seen, hover, say)); say.clip = None; rail.draw(d, t, line.0, line.1, scroll) }
            }
            if let Some((r, ..)) = focus.and_then(|f| say.spots.get(f)) { let r = r.grow(-1.0); d.edge(r, 15.0, 2.0, t.accent) }
        };
        // the lines are drawn while the chart opens, so it is drawn afresh each time; its text is plain
        let sizing = !calm && (sx != 1.0 || sy != 1.0 || inside < 1.0);
        if sizing && kind != Kind::Gauges { if self.held.is_none() { self.held = Some(self.glass.hold(&st.g, |d| contents(d, &mut say))?); self.spots = std::mem::take(&mut say.spots) } } else { self.held = None }
        let (held, size) = (self.held.as_ref(), (self.glass.w, self.glass.h));
        self.glass.draw(&st.g, |d| {
            if a > 0.0 {
                d.shadow(shape, 14.0, 0.17);
                d.skin(shape, &Theme { tint: if t.dark && st.look.clear { t.tint.fade(0.9) } else { t.tint }, ..*t });
                // the bright patch that makes it look wet
                let (top, low) = ((30.0 / r.h).min(0.5), (1.0 - 30.0 / r.h).max(0.5));
                let white = |k: f32| Color(255, 255, 255, k * a);
                d.fill_shape(Shape { r: r.grow(-1.0), ..shape }, &d.gradient((r.x, r.y), (r.x, r.y + r.h), &[(0.0, white(0.15)), (top, white(0.0)), (low, white(0.0)), (1.0, white(0.09))]));
            }
            let rise = (0.0, 6.0 * (1.0 - inside));
            match held { Some(b) => d.held(b, size, about, (sx, sy), rise, inside), None => d.group(about, (sx, sy), rise, inside, || contents(d, &mut say)) }
            for (x, y, r, a) in &drops {
                d.dot(*x, *y, *r, Color(255, 255, 255, 0.16 * a));
                d.dot(*x - r * 0.3, *y - r * 0.35, r * 0.34, Color(255, 255, 255, 0.75 * a));
                d.circle(*x, *y, *r, 1.0, if t.dark { Color(255, 255, 255, 0.65 * a) } else { Color(20, 60, 100, 0.35 * a) });
            }
        })?;
        if self.held.is_none() { self.spots = say.spots }
        self.dirty = moving;
        Ok(moving)
    }

    /// Droplets: up from the button on opening, outwards on popping. `(x, y, radius, opacity)`.
    fn drops(&self, from: (f32, f32), skin: Rect) -> Vec<(f32, f32, f32, f32)> {
        let one = |x: f32, y: f32, s: f32, dx: f32, dy: f32, len: f32, t: f32| {
            let k = t / len;
            if !(0.0..1.0).contains(&k) { return None }
            let e = 1.0 - (1.0 - k).powi(3);
            Some((x + dx * e, y + dy * e, s / 2.0 * (0.3 + 0.7 * e), if k < 0.25 { k * 4.0 } else { (1.0 - k) / 0.75 }))
        };
        if let Some(e) = self.ending {
            let t = e.elapsed().as_secs_f32() - 0.04;
            let (cx, cy) = skin.mid();
            return (0..9).filter_map(|i| { let (s, c) = (i as f32 / 9.0 * std::f32::consts::TAU + 0.3).sin_cos(); one(cx + c * skin.w * 0.46, cy + s * skin.h * 0.44, 5.0 + (i % 3) as f32 * 3.0, c * 26.0, s * 22.0 + 8.0, 0.42, t) }).collect();
        }
        let t = self.born.elapsed().as_secs_f32();
        let y = self.glass.h - FOOT;
        [(-9.0, 4.0, 7.0, -12.0, -46.0, 0.7, 0.02), (8.0, 6.0, 10.0, 16.0, -58.0, 0.8, 0.1), (1.0, 4.0, 5.0, -3.0, -34.0, 0.6, 0.2), (15.0, 8.0, 5.0, 26.0, -30.0, 0.7, 0.26)]
            .into_iter().filter_map(|(x, dy, s, dx, up, len, late)| one(from.0 + x, y + dy, s, dx, up, len, t - late)).collect()
    }

    pub fn event(&mut self, e: &Ev, st: &State) -> Option<Act> {
        if self.ending() { return None }
        let (x, y) = e.at(self.glass.scale);
        if self.kind != Kind::Gauges {
            let lit = self.rail.lit();
            let (l, long) = self.line(self.skin());
            match self.rail.event(e, (x, y), l, long, self.scroll.pos) {
                Pull::To(y, now) => { if now { self.scroll.snap(y) } else { self.scroll.target = y } self.hover = None; self.dirty = true; return None }
                Pull::Kept => { self.hover = None; self.dirty = true; return None }
                Pull::No => if lit != self.rail.lit() { self.dirty = true },
            }
        }
        // later ones are drawn on top
        let hit = self.spots.iter().rfind(|s| s.0.has(x, y)).map(|s| s.2.clone());
        match e.msg {
            WM_MOUSEMOVE => { if self.kind == Kind::Gauges { self.mouse = Some((x, y)); self.dirty = true }
                if hit != self.hover { self.hover = hit; self.dirty = true }
                if self.focus.take().is_some() { self.dirty = true } None }
            WM_MOUSELEAVE => { (self.hover, self.mouse) = (None, None); self.dirty = true; None }
            WM_LBUTTONUP => self.ask(hit, st),
            WM_MOUSEWHEEL => { self.roll((e.w >> 16) as i16 as f32 / -120.0 * 90.0); None }
            WM_KEYDOWN => {
                let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
                let n = self.spots.len();
                self.dirty = true;
                match VIRTUAL_KEY(e.w as u16) {
                    VK_ESCAPE => return Some(Act::CloseMenu),
                    VK_TAB if n > 0 => { self.focus = Some(match (self.focus, shift) { (None, false) => 0, (None, true) => n - 1, (Some(f), false) => (f + 1) % n, (Some(f), true) => (f + n - 1) % n }) }
                    VK_RETURN | VK_SPACE => { let a = self.focus.and_then(|f| self.spots.get(f)).map(|s| s.2.clone()); return self.ask(a, st) }
                    k @ (VK_LEFT | VK_RIGHT) if self.kind == Kind::Gauges => { let i = st.provider() as usize + if k == VK_RIGHT { 1 } else { 2 }; return Some(Act::Pick(Provider::ALL[i % 3])) }
                    k @ (VK_LEFT | VK_RIGHT) => return Some(Act::Month(if k == VK_RIGHT { 1 } else { -1 })),
                    VK_DOWN => self.roll(60.0),
                    VK_UP => self.roll(-60.0),
                    _ => {}
                }
                None
            }
            _ => None,
        }
    }
    /// Whether the pointer is on a button that closes a program.
    pub fn closing(&self) -> bool { matches!(self.hover, Some(Act::CloseHeavy(_))) }
    /// Closing several windows at once takes a second press.
    fn ask(&mut self, a: Option<Act>, st: &State) -> Option<Act> {
        let was = self.sure.take();
        self.dirty = true;
        if let Some(Act::CloseHeavy(f)) = &a && st.windows_of(f).len() > 1 && was.as_ref() != Some(f) { self.sure = Some(f.clone()); return None }
        a
    }
    fn roll(&mut self, by: f32) {
        if self.kind == Kind::Gauges { return }
        self.scroll.target = (self.scroll.target + by).clamp(0.0, (self.full - self.size.1).max(0.0));
        self.dirty = true;
    }
    /// Keeps the list from being scrolled past its new end.
    pub fn settle(&mut self) { self.roll(0.0) }
}

fn height(st: &State, k: Kind) -> f32 { match k { Kind::Gauges => gauges::H, Kind::Notes => board::notes_height(st), Kind::Widgets => board::widgets_height(st) } }
