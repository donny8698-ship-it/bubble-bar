//! The water bubble: PC usage, or Tide.
use super::{bar::*, state::*, *};
use crate::{
    core::{anim::track, prefs::Choice, tide::{self, Limit, Provider, SHORT_LEN, Shown, WEEK_LEN, shown, span}},
    win::{glass::*, status::*, util::now},
};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Pc, Tide }

struct Vessel { value: Option<f32>, color: [Color; 2], fade: f32, name: &'static str, a: String, b: String }
struct Text { note: Option<String>, head: Option<&'static str>, rows: Vec<(String, String)>, act: Option<(String, Act)> }

#[derive(Clone, Copy, PartialEq)]
enum Spot { Tab(Provider), Act }

pub struct Bubble {
    pub glass: Glass,
    pub kind: Kind,
    screen: Screen,
    anchor: f32,
    left: f32,
    size: (f32, f32),
    born: Instant,
    filled: Instant,
    ending: Option<Instant>,
    hover: Option<Spot>,
    spots: Vec<(Rect, Spot)>,
    pub dirty: bool,
}

const M: f32 = 36.0;
const ROW: f32 = 22.0;
/// Seconds until the bubble has settled. Its text can be read after about half of this.
const OPEN: f32 = 0.34;

impl Bubble {
    pub fn new(st: &State, screen: Screen, kind: Kind, anchor: f32, lift: f32) -> Result<Self> {
        let w = match kind { Kind::Pc => 344.0, Kind::Tide => 304.0 };
        let sw = (screen.all.right - screen.all.left) as f32 / screen.scale;
        let left = (anchor - w / 2.0).clamp(12.0, (sw - w - 12.0).max(12.0));
        let h = height(st, kind);
        let size = (w + 2.0 * M, h + M + 12.0 + FOOT);
        let at = (screen.all.left + ((left - M) * screen.scale) as i32, screen.all.bottom - ((size.1 + lift) * screen.scale).round() as i32);
        let glass = Glass::new(&st.g, POP, if kind == Kind::Pc { w!("PC usage") } else { w!("Tide") }, at, size, screen.scale, WINDOW_EX_STYLE(0))?;
        let now = Instant::now();
        let b = Self { glass, kind, screen, anchor, left, size: (w, h), born: now, filled: now, ending: None, hover: None, spots: vec![], dirty: true };
        super::solid(b.glass.hwnd, screen.scale, Some(&[b.skin()]));
        Ok(b)
    }
    fn skin(&self) -> Rect { Rect::new(M, self.glass.h - FOOT - 12.0 - self.size.1, self.size.0, self.size.1) }
    pub fn id(&self) -> isize { self.glass.hwnd.0 as isize }
    pub fn screen(&self) -> Screen { self.screen }
    pub fn ending(&self) -> bool { self.ending.is_some() }
    pub fn finish(&mut self) { if self.ending.is_none() { self.ending = Some(Instant::now()); super::solid(self.glass.hwnd, self.glass.scale, Some(&[])) } }
    pub fn over(&self, calm: bool) -> bool { self.ending.is_some_and(|e| calm || e.elapsed().as_secs_f32() > 0.12) }

    /// The text can need more or less room after a refresh or another app is chosen.
    pub fn fit(&mut self, st: &State, lift: f32) -> Result<()> {
        self.dirty = true;
        let h = height(st, self.kind);
        if h == self.size.1 { return Ok(()) }
        self.size.1 = h;
        let size = (self.size.0 + 2.0 * M, h + M + 12.0 + FOOT);
        let k = self.screen.scale;
        self.glass.place((self.screen.all.left + ((self.left - M) * k) as i32, self.screen.all.bottom - ((size.1 + lift) * k).round() as i32), size, k)?;
        super::solid(self.glass.hwnd, k, Some(&[self.skin()]));
        Ok(())
    }

    pub fn draw(&mut self, st: &State) -> Result<bool> {
        let calm = !st.look.motion;
        let t = &st.theme;
        let age = if calm { 9.0 } else { self.born.elapsed().as_secs_f32() };
        let skin = self.skin();
        let about = (M + self.anchor - self.left, skin.y + skin.h + 32.0);
        // growing out of the button, then settling with a wobble
        let k = age / OPEN + 0.12;
        let (mut sx, mut sy) = (track(&[(0.0, 0.07), (0.22, 0.5), (0.42, 1.07), (0.58, 0.965), (0.74, 1.02), (0.88, 0.995), (1.0, 1.0)], k), track(&[(0.0, 0.07), (0.22, 0.62), (0.42, 0.96), (0.58, 1.04), (0.74, 0.985), (0.88, 1.005), (1.0, 1.0)], k));
        // calm has no overshoot, jelly has more of it; eased in so nothing jumps
        let feel = [0.0, 1.0, 2.3][st.prefs.choice(Choice::Feel)];
        let much = 1.0 + (feel - 1.0) * ((k - 0.2) / 0.22).clamp(0.0, 1.0);
        for s in [&mut sx, &mut sy] { if *s > 1.0 || k > 0.42 { *s = 1.0 + (*s - 1.0) * much } }
        let mut a = 1.0;
        if let Some(e) = self.ending {
            let p = e.elapsed().as_secs_f32() / 0.11;
            let s = track(&[(0.0, 1.0), (0.45, 1.05), (1.0, 1.13)], p);
            (sx, sy, a) = (sx * s, sy * s, track(&[(0.0, 1.0), (0.45, 0.85), (1.0, 0.0)], p));
        }
        let r = Rect::new(about.0 + (skin.x - about.0) * sx, about.1 + (skin.y - about.1) * sy, skin.w * sx, skin.h * sy);
        let w = age / (OPEN * 1.3);
        let half = (r.w / 2.0, r.h / 2.0);
        let round = |v: &[(f32, f32)], h: f32| { let p = track(v, w); if p > 1.0 { p } else { h * p } };
        // below 1 the figure is a share of the half size, above 1 it is a length
        let rx = if w < 0.42 { half.0 * track(&[(0.2, 1.0), (0.42, 0.9)], w) } else { round(&[(0.42, 90.0), (0.58, 56.0), (0.74, 40.0), (0.88, 40.0), (1.0, 38.0)], half.0) };
        let ry = if w < 0.42 { half.1 * track(&[(0.2, 1.0), (0.42, 0.9)], w) } else { round(&[(0.42, 100.0), (0.58, 46.0), (0.74, 46.0), (0.88, 37.0), (1.0, 38.0)], half.1) };
        let shape = Shape { r, rx, ry, a };
        self.glass.panes(&st.g, &[Shape { r: r.grow(-0.4), ..shape }])?;
        let inside = if self.ending.is_some() { (1.0 - self.ending.unwrap().elapsed().as_secs_f32() / 0.06).max(0.0) } else { ((age - 0.07) / 0.11).clamp(0.0, 1.0) };
        let level = if calm { 1.0 } else { track(&[(0.0, 0.0), (0.6, 1.06), (0.82, 0.985), (1.0, 1.0)], (self.filled.elapsed().as_secs_f32() - 0.06) / 0.6) };
        let vessels = vessels(st, self.kind);
        let text = text(st, self.kind);
        let mut spots = vec![];
        let (hover, wave) = (self.hover, if calm { 0.0 } else { self.born.elapsed().as_secs_f32() });
        let drops = self.drops(about, skin);
        self.glass.draw(&st.g, |d| {
            if a > 0.0 {
                d.shadow(shape, 14.0, 0.17);
                d.skin(shape, &Theme { tint: if t.dark && st.look.clear { t.tint.fade(0.81) } else { t.tint }, ..*t });
                // the bright patch that makes it look wet
                let (top, low) = ((30.0 / r.h).min(0.5), (1.0 - 30.0 / r.h).max(0.5));
                let white = |k: f32| Color(255, 255, 255, k * a);
                d.fill_shape(Shape { r: r.grow(-1.0), ..shape }, &d.gradient((r.x, r.y), (r.x, r.y + r.h), &[(0.0, white(0.17)), (top, white(0.0)), (low, white(0.0)), (1.0, white(0.10))]));
            }
            d.group(about, (sx, sy), (0.0, 6.0 * (1.0 - inside)), inside, || {
                let mut y = skin.y + 20.0;
                if self.kind == Kind::Tide {
                    let w = (skin.w - 36.0) / 3.0;
                    d.fill(Rect::new(skin.x + 18.0, y - 4.0, skin.w - 36.0, 30.0), 15.0, t.sheet);
                    for (i, p) in Provider::ALL.into_iter().enumerate() {
                        let r = Rect::new(skin.x + 18.0 + w * i as f32, y - 4.0, w, 30.0);
                        let on = st.provider() == p;
                        if on || hover == Some(Spot::Tab(p)) { d.fill(r, 15.0, if on { t.hover } else { t.sheet }) }
                        d.text(p.name(), r, 12.5, on, if on { t.ink } else { t.dim }, Align::Center);
                        spots.push((r, Spot::Tab(p)));
                    }
                    y += 40.0;
                }
                let step = (skin.w - 36.0) / vessels.len() as f32;
                for (i, v) in vessels.iter().enumerate() {
                    let cx = skin.x + 18.0 + step * (i as f32 + 0.5);
                    d.dot(cx, y + 40.0, 39.5, if t.dark { Color(0, 0, 0, 0.22) } else { Color(255, 255, 255, 0.55) });
                    if let Some(n) = v.value { d.water(cx, y + 40.0, 40.0, (n / 100.0).max(0.02) * level, wave, level_color(v.color, n, t).fade(v.fade)) }
                    d.circle(cx, y + 40.0, 39.5, 1.0, t.line);
                    let s = v.value.map_or("–".into(), |n| format!("{n:.0}%"));
                    let box_ = Rect::new(cx - 40.0, y, 80.0, 80.0);
                    let halo = if t.dark { Color(0, 0, 0, 0.22) } else { Color(255, 255, 255, 0.5) };
                    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] { d.text(&s, Rect::new(box_.x + dx, box_.y + dy, 80.0, 80.0), 19.0, true, halo, Align::Center) }
                    d.text(&s, box_, 19.0, true, t.ink, Align::Center);
                    let line = |s: &str, dy: f32, size: f32, bold: bool, c: Color| d.text(s, Rect::new(cx - step / 2.0, y + dy, step, 17.0), size, bold, c, Align::Center);
                    line(v.name, 87.0, 13.0, true, t.ink);
                    line(&v.a, 104.0, 12.0, false, t.dim);
                    line(&v.b, 120.0, 12.0, false, t.dim);
                }
                y += 138.0 + 12.0;
                d.fill(Rect::new(skin.x + 22.0, y, skin.w - 44.0, 1.0), 0.0, t.line);
                y += 10.0;
                let line = |y: f32| Rect::new(skin.x + 22.0, y, skin.w - 44.0, ROW);
                if let Some(n) = &text.note { for s in n.lines() { d.text(s, line(y), 12.5, false, t.dim, Align::Left); y += ROW - 3.0 } }
                if let Some(h) = text.head { d.text(h, line(y), 12.0, false, t.dim, Align::Left); y += ROW }
                for (a, b) in &text.rows { d.text(a, line(y), 12.5, false, t.dim, Align::Left); d.text(b, line(y), 12.5, false, t.ink, Align::Right); y += ROW }
                if let Some((s, _)) = &text.act {
                    let r = Rect::new(skin.x + 18.0, skin.y + skin.h - 48.0, skin.w - 36.0, 36.0);
                    d.fill(r, 18.0, if hover == Some(Spot::Act) { t.hover.fade(1.7) } else { t.hover });
                    d.text(s, r, 13.0, false, t.ink, Align::Center);
                    spots.push((r, Spot::Act));
                }
            });
            for (x, y, r, a) in &drops {
                d.dot(*x, *y, *r, Color(255, 255, 255, 0.16 * a));
                d.dot(*x - r * 0.3, *y - r * 0.35, r * 0.34, Color(255, 255, 255, 0.75 * a));
                d.circle(*x, *y, *r, 1.0, if t.dark { Color(255, 255, 255, 0.65 * a) } else { Color(20, 60, 100, 0.35 * a) });
            }
        })?;
        self.spots = spots;
        self.dirty = false;
        // the water keeps moving while the bubble is open
        Ok(!calm)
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
        let hit = self.spots.iter().find(|s| s.0.has(x, y)).map(|s| s.1);
        match e.msg {
            WM_MOUSEMOVE => { self.hover = hit; None }
            WM_MOUSELEAVE => { self.hover = None; None }
            WM_LBUTTONUP => match hit? { Spot::Tab(p) => Some(self.pick(p, st)), Spot::Act => text(st, self.kind).act.map(|a| a.1) },
            WM_KEYDOWN => match VIRTUAL_KEY(e.w as u16) {
                VK_ESCAPE => Some(Act::CloseMenu),
                VK_RETURN | VK_SPACE => text(st, self.kind).act.map(|a| a.1),
                k @ (VK_LEFT | VK_RIGHT) if self.kind == Kind::Tide => { let i = st.provider() as usize + if k == VK_RIGHT { 1 } else { 2 }; Some(self.pick(Provider::ALL[i % 3], st)) }
                _ => None,
            },
            _ => None,
        }
    }
    fn pick(&mut self, p: Provider, st: &State) -> Act { if p != st.provider() { self.filled = Instant::now() - std::time::Duration::from_millis(200) } Act::Pick(p) }
}

fn height(st: &State, k: Kind) -> f32 {
    let t = text(st, k);
    20.0 + if k == Kind::Tide { 40.0 } else { 0.0 } + 138.0 + 22.0 + t.note.as_ref().map_or(0.0, |n| n.lines().count() as f32 * (ROW - 3.0)) + if t.head.is_some() { ROW } else { 0.0 } + t.rows.len() as f32 * ROW + if t.act.is_some() { 11.0 + 48.0 } else { 14.0 }
}

fn vessels(st: &State, k: Kind) -> Vec<Vessel> {
    let c = rings(st.prefs.choice(Choice::Rings));
    match k {
        Kind::Pc => {
            let l = &st.load;
            vec![
                Vessel { value: Some(l.cpu), color: c[0], fade: 1.0, name: "Processor", a: st.cpu.0.clone(), b: if st.cpu.1 > 0 { format!("{} cores", st.cpu.1) } else { String::new() } },
                Vessel { value: Some(l.mem()), color: c[1], fade: 1.0, name: "Memory", a: format!("{} in use", gb(l.mem_used)), b: format!("of {}", gb(l.mem_total)) },
                Vessel { value: Some(l.disk()), color: c[2], fade: 1.0, name: "Drive C:", a: format!("{} free", gb(l.disk_free)), b: format!("of {}", gb(l.disk_total)) },
            ]
        }
        Kind::Tide => {
            let r = st.tide[st.provider() as usize];
            let one = |l: Option<Limit>, color, name| {
                let t = now();
                let (value, fade) = match shown(l, r.map_or(0, |r| r.read_at), t) { Shown::Fresh(v) => (Some(v), 1.0), Shown::Stale(v) => (Some(v), 0.55), Shown::Unknown => (None, 1.0) };
                let at = l.and_then(|l| l.resets_at).filter(|_| value.is_some());
                Vessel { value, color, fade, name, a: at.map_or("not available".into(), |a| format!("resets {}", when(a, t))), b: at.map_or(String::new(), |a| format!("in {}", span(a - t))) }
            };
            vec![one(r.and_then(|r| r.short), c[3], "5-hour limit"), one(r.and_then(|r| r.week), c[4], "Weekly limit")]
        }
    }
}

fn text(st: &State, k: Kind) -> Text {
    if k == Kind::Pc {
        let rows = if st.top.is_empty() { vec![(" ".into(), String::new()); 4] } else { st.top.iter().map(|(n, b)| (n.clone(), gb(*b))).collect() };
        return Text { note: None, head: Some("Using the most memory"), rows, act: Some(("Open Task Manager".into(), Act::Open(crate::win::apps::task_manager()))) };
    }
    let p = st.provider();
    let act = st.provider_app(p).map(|a| (format!("Open {}", a.name), Act::Open(a.id.clone())));
    let t = now();
    let Some(r) = st.tide[p as usize] else {
        let note = match p {
            Provider::Claude => "No figures yet. They appear here after\nClaude Code runs in a terminal with\nbubble-tide as its status line.",
            Provider::ChatGpt => "No figures yet. They appear here after\nyou use Codex on this PC.",
            Provider::Gemini => "No figures yet. They appear here after\nGoogle's Antigravity runs in a terminal\nwith bubble-tide as its status line.",
        };
        return Text { note: Some(note.into()), head: None, rows: vec![], act };
    };
    let live = |l: Option<Limit>| l.filter(|_| shown(l, r.read_at, t) != Shown::Unknown);
    let mut rows = vec![];
    for (n, l, len) in [("5-hour period passed", live(r.short), SHORT_LEN), ("Week passed", live(r.week), WEEK_LEN)] {
        if let Some(v) = l.and_then(|l| tide::passed(l, len, t)) { rows.push((n.to_string(), format!("{v:.0}%"))) }
    }
    let note = rows.is_empty().then(|| "The limits have started again since the\nlast reading, so it no longer applies.".to_string());
    rows.push(("Last read".into(), if t - r.read_at < 60 { "just now".into() } else if t - r.read_at < 86400 { format!("{} ago", span(t - r.read_at)) } else { when(r.read_at, t) }));
    Text { note, head: None, rows, act }
}
