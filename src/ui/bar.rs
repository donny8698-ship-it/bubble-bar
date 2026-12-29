//! The pills along the bottom of one screen.
use super::{state::*, *};
use crate::{
    core::{anim::{Spring, track}, layout::{self, Part, Widths}, prefs::{Choice, Level, Switch}, tide::{Shown, shown}},
    win::{glass::*, shell::Panel, status::*, tray::{Click, Key}, util::now},
};
use std::time::Instant;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Hit { Start, Search, TaskView, App(String), More, Dash, Weather, Hidden, Tray(Key), Language, Status, Clock, Bell, Desktop }

struct Press { hit: Hit, x: f32, moved: bool }
pub struct Bar {
    pub glass: Glass,
    pub screen: Screen,
    hits: Vec<(Rect, Hit)>,
    pub hover: Option<Hit>,
    press: Option<Press>,
    size: HashMap<Hit, Spring>,
    hop: Option<(String, Instant)>,
    slide: HashMap<Part, (Spring, Spring)>,
    /// The drop of light behind the launch buttons: where, and how bright.
    bead: (Spring, Spring),
    pub focus: Option<usize>,
    pub open: Option<Hit>,
    pub dirty: bool,
    pub away: bool,
    /// From one app icon to the next.
    pitch: f32,
}

/// Colours for processor, memory, drive, 5-hour and weekly, then the far ends of the processor's and the 5-hour dial;
/// each for a dark and a light background.
pub fn rings(n: usize) -> [[Color; 2]; 7] {
    let c = |d: (u8, u8, u8), l: (u8, u8, u8)| [Color(d.0, d.1, d.2, 1.0), Color(l.0, l.1, l.2, 1.0)];
    match n {
        1 => [c((255, 122, 89), (214, 74, 38)), c((255, 110, 150), (206, 44, 98)), c((190, 140, 255), (128, 78, 214)), c((255, 150, 96), (208, 92, 32)), c((236, 104, 134), (188, 52, 90)), c((255, 196, 110), (190, 110, 10)), c((255, 210, 120), (178, 116, 16))],
        2 => [c((92, 200, 255), (0, 118, 190)), c((64, 224, 208), (0, 140, 130)), c((120, 236, 160), (30, 140, 76)), c((84, 190, 255), (0, 110, 196)), c((74, 216, 196), (0, 136, 122)), c((110, 240, 214), (0, 140, 120)), c((130, 236, 255), (0, 128, 168))],
        3 => { let g = |k: f32| [Color(255, 255, 255, k), Color(13, 15, 18, k)]; [g(0.95), g(0.72), g(0.52), g(0.95), g(0.62), g(0.95), g(0.95)] }
        _ => [c((76, 176, 255), (10, 120, 214)), c((69, 217, 189), (11, 156, 131)), c((179, 155, 255), (122, 87, 224)), c((240, 144, 107), (207, 95, 55)), c((189, 138, 120), (168, 105, 77)), c((111, 240, 224), (11, 143, 134)), c((255, 192, 138), (179, 112, 31))],
    }
}
const AMBER: [Color; 2] = [Color(255, 176, 46, 1.0), Color(194, 120, 0, 1.0)];
/// A meter's colour: its own, or amber once it is nearly full.
pub fn level_color(c: [Color; 2], v: f32, t: &Theme) -> Color { (if v >= 90.0 { AMBER } else { c })[!t.dark as usize] }

const TOP: f32 = 2.0;
const H: f32 = layout::PILL;
const PAD: f32 = 7.0;
/// One launch button, and the space at each end of their pill.
const LAUNCH: f32 = 44.0;
const ENDS: f32 = 5.0;

impl Bar {
    pub fn new(st: &State, screen: Screen, lift: f32) -> Result<Self> {
        let (at, size) = Self::spot(&screen, lift);
        let glass = Glass::new(&st.g, BAR, w!("Bubble Bar"), at, size, screen.scale, WS_EX_NOACTIVATE)?;
        Ok(Self { glass, screen, hits: vec![], hover: None, press: None, size: HashMap::new(), hop: None, slide: HashMap::new(), bead: (Spring::new(0.0, 3.6, 0.62), Spring::new(0.0, 4.0, 0.95)), focus: None, open: None, dirty: true, away: false, pitch: layout::PITCH })
    }
    fn spot(s: &Screen, lift: f32) -> ((i32, i32), (f32, f32)) {
        ((s.all.left, s.all.bottom - ((FOOT + lift) * s.scale).round() as i32), ((s.all.right - s.all.left) as f32 / s.scale, FOOT))
    }
    pub fn id(&self) -> isize { self.glass.hwnd.0 as isize }

    /// Centre of a button, in our units from the screen's left edge.
    pub fn anchor(&self, h: &Hit) -> f32 { self.hits.iter().find(|x| x.1 == *h).map_or(self.glass.w / 2.0, |x| x.0.mid().0) }
    pub fn hit(&self, x: f32, y: f32) -> Option<&Hit> { self.hits.iter().find(|h| h.0.has(x, y)).map(|h| &h.1) }
    pub fn spots(&self) -> &[(Rect, Hit)] { &self.hits }
    pub fn hop(&mut self, id: &str) { self.hop = Some((id.into(), Instant::now())); self.dirty = true }

    pub fn draw(&mut self, st: &State, dt: f32) -> Result<bool> {
        let main = self.screen.main;
        let t = &st.theme;
        let g = &st.g;
        // measure
        let temp = st.shell.weather.as_ref().map(|w| w.split_whitespace().take(if w.split_whitespace().next().is_some_and(|x| x.contains('°')) { 1 } else { 2 }).collect::<String>());
        let tw = |s: &str, b: bool| g.measure(s, 13.0, b).ceil();
        let shown_icons: Vec<&TrayIcon> = if main { st.tray.iter().filter(|i| i.shown).collect() } else { vec![] };
        let any_hidden = main && st.tray.iter().any(|i| !i.shown);
        let (time, date) = (tw(&st.clock.0, true), tw(&st.clock.1, false) + 9.0);
        let lang = tw(&st.language, false) + 16.0;
        let status = 16.0 + 16.0 + 13.0 + 16.0 + if st.battery.is_some() { 29.0 } else { 0.0 };
        let tray = 2.0 * PAD + if any_hidden { 28.0 } else { 0.0 } + shown_icons.len() as f32 * 28.0 + if main { lang + status } else { 0.0 } + time + 16.0;
        let p = &st.prefs;
        let (rad, icon) = (p.level(Level::Round), p.level(Level::Icon));
        let pitch = icon + 14.0;
        self.pitch = pitch;
        let mut launch = vec![Hit::Start];
        for (s, h) in [(Switch::Search, Hit::Search), (Switch::Tasks, Hit::TaskView), (Switch::Files, Hit::App(EXPLORER.into()))] { if p.on(s) { launch.push(h) } }
        let (pc, tide) = (main && p.on(Switch::Pc), main && p.on(Switch::Tide));
        let bars = if pc { gauges::BARS } else { 0.0 };
        let l = layout::layout(self.glass.w, st.groups.len(), Widths { launch: 2.0 * ENDS + LAUNCH * launch.len() as f32, dash: gauges::CELL * (pc as u32 + tide as u32) as f32 + bars, bars, weather: if !p.on(Switch::Weather) { 0.0 } else { temp.as_ref().filter(|s| !s.is_empty()).map_or(H, |s| 2.0 * PAD + 40.0 + tw(s, false)) }, tray, date: if p.on(Switch::Date) { date } else { 0.0 }, bell: p.on(Switch::Bell), gap: p.level(Level::Gap), pitch, place: p.choice(Choice::Place) });

        // glide to new places
        let mut moving = false;
        self.slide.retain(|p, _| l.pills.iter().any(|x| x.0 == *p));
        let mut pills = vec![];
        for (p, x, w) in &l.pills {
            let s = self.slide.entry(*p).or_insert_with(|| (Spring::new(*x, 2.6, 0.86), Spring::new(*w, 2.6, 0.86)));
            (s.0.target, s.1.target) = (*x, *w);
            // a new minute changes the clock by a hair; that is not worth a glide
            let hair = (s.0.pos - *x).abs() < 3.0 && (s.1.pos - *w).abs() < 3.0 && s.0.still() && s.1.still();
            if !st.look.motion || hair { s.0.snap(*x); s.1.snap(*w) }
            moving |= s.0.step(dt) & !s.0.land() | s.1.step(dt) & !s.1.land();
            pills.push((*p, Rect::new(s.0.pos, TOP, s.1.pos.max(H), H)));
        }
        // buttons
        self.hits.clear();
        for (p, r) in &pills {
            match p {
                Part::Launch => for (i, h) in launch.iter().enumerate() { self.hits.push((Rect::new(r.x + ENDS + i as f32 * LAUNCH, TOP, LAUNCH, H), h.clone())) },
                Part::Dash => self.hits.push((*r, Hit::Dash)),
                Part::Weather => self.hits.push((*r, Hit::Weather)),
                Part::Bell => self.hits.push((*r, Hit::Bell)),
                Part::Apps => {
                    for (i, a) in st.groups.iter().take(l.apps).enumerate() { self.hits.push((Rect::new(r.x + PAD + i as f32 * pitch, TOP, pitch, H), Hit::App(a.id.clone()))) }
                    if l.more { self.hits.push((Rect::new(r.x + PAD + l.apps as f32 * pitch, TOP, pitch, H), Hit::More)) }
                }
                Part::Tray => {
                    let mut x = r.x + PAD;
                    let mut add = |w: f32, h: Hit| { self.hits.push((Rect::new(x, TOP, w, H), h)); x += w };
                    if any_hidden { add(28.0, Hit::Hidden) }
                    for i in &shown_icons { add(28.0, Hit::Tray(i.i.key)) }
                    if main { add(lang, Hit::Language); add(status, Hit::Status) }
                    add(time + 16.0 + if l.date { date } else { 0.0 }, Hit::Clock);
                }
            }
        }
        if main { self.hits.push((Rect::new(self.glass.w - 12.0, 0.0, 12.0, FOOT), Hit::Desktop)) }

        // icon sizes
        for (_, h) in &self.hits {
            let first = launch.contains(h);
            let want = if !matches!(h, Hit::App(_) | Hit::More) && !first || !st.look.motion { 1.0 }
                else if self.press.as_ref().is_some_and(|p| p.hit == *h && !p.moved) { 0.9 }
                else if self.hover.as_ref() == Some(h) && st.prefs.on(Switch::Grow) { if first { 1.14 } else { 1.2 } } else { 1.0 };
            if let Some(s) = self.size.get_mut(h) { s.target = want; moving |= s.step(dt) }
            else if want != 1.0 { let mut s = Spring::new(1.0, 3.4, 0.5); s.target = want; moving |= s.step(dt); self.size.insert(h.clone(), s); }
        }
        self.size.retain(|_, s| !(s.settled() && s.target == 1.0));
        let hop = self.hop.as_ref().map(|(id, at)| (id.clone(), at.elapsed().as_secs_f32() / 0.5));
        if hop.as_ref().is_some_and(|h| h.1 >= 1.0) || !st.look.motion { self.hop = None } else if hop.is_some() { moving = true }

        // the light slides to whichever launch button is pointed at, or open
        let lit = |h: &Option<Hit>| h.as_ref().and_then(|h| launch.iter().position(|l| l == h));
        let at = lit(&self.hover).or(lit(&self.open));
        if let Some(i) = at { let x = i as f32 * LAUNCH; if self.bead.1.pos < 0.05 || !st.look.motion { self.bead.0.snap(x) } self.bead.0.target = x }
        self.bead.1.target = at.is_some() as u8 as f32;
        if !st.look.motion { let a = self.bead.1.target; self.bead.1.snap(a) }
        moving |= self.bead.0.step(dt) & !self.bead.0.land() | self.bead.1.step(dt);
        let bead = (self.bead.0.pos, self.bead.1.pos.clamp(0.0, 1.0));

        let shapes: Vec<Shape> = pills.iter().map(|p| Shape::new(p.1, rad, 1.0)).collect();
        self.glass.panes(g, &shapes)?;
        let (hits, hover, open, size, focus, press) = (&self.hits, &self.hover, &self.open, &self.size, self.focus, &self.press);
        let (gw, ink, dim) = (self.glass.w, t.ink, t.dim);
        self.glass.draw(g, |d| {
            for s in &shapes { d.shadow(*s, 5.0, 0.16); d.skin(*s, t) }
            if bead.1 > 0.01 && let Some((_, r)) = pills.iter().find(|p| p.0 == Part::Launch) { drop_of_light(d, t, Rect::new(r.x + ENDS + bead.0, TOP + 3.0, LAUNCH, H - 6.0), rad - 3.0, bead.1) }
            for (n, (r, h)) in hits.iter().enumerate() {
                let (mx, my) = r.mid();
                let lit = hover.as_ref() == Some(h) || open.as_ref() == Some(h);
                if lit && !matches!(h, Hit::App(_) | Hit::Start | Hit::Search | Hit::TaskView | Hit::Desktop) { if r.w == H { d.fill(*r, rad, t.hover) } else { d.fill(Rect::new(r.x, r.y + 3.0, r.w, r.h - 6.0), (rad - 3.0).max(4.0), t.hover) } }
                let k = size.get(h).map_or(1.0, |s| s.pos);
                let boxed = |s: f32| Rect::new(mx - s / 2.0, my - s / 2.0, s, s);
                match h {
                    Hit::Start | Hit::Search | Hit::TaskView => d.group((mx, my), (k, k), (0.0, 0.0), 1.0, || launch_icon(d, h, mx - 12.0, my - 12.0)),
                    Hit::App(id) if id == EXPLORER && st.files_apart() => {
                        d.group((mx, my), (k, k), (0.0, 0.0), 1.0, || launch_icon(d, h, mx - 12.0, my - 12.0));
                        let g = &st.files;
                        if st.is_front(g) { d.fill(Rect::new(mx - 8.0, r.y + r.h - 5.0, 16.0, 3.0), 1.5, t.accent) }
                        else if !g.wins.is_empty() { d.fill(Rect::new(mx - 2.0, r.y + r.h - 5.0, 4.0, 3.0), 1.5, dim) }
                    }
                    Hit::Bell => {
                        d.icon("\u{EA8F}", *r, 16.0, ink);
                        if st.unread > 0 { d.dot(mx + 7.0, my - 7.0, 3.5, t.accent) }
                    }
                    Hit::More => d.icon("\u{E712}", *r, 16.0, ink),
                    Hit::Hidden => d.icon("\u{E70E}", *r, 12.0, ink),
                    Hit::Desktop => if lit { d.fill(Rect::new(gw - 5.0, 12.0, 1.5, 24.0), 0.7, dim) },
                    Hit::App(id) => {
                        let Some(a) = st.group(id) else { continue };
                        let drag = press.as_ref().is_some_and(|p| p.hit == *h && p.moved);
                        if a.flash { d.fill(Rect::new(r.x + 2.0, r.y + 3.0, r.w - 4.0, r.h - 6.0), rad.min(12.0), AMBER[!t.dark as usize].fade(0.38)) }
                        let (mut lift, mut grow) = (0.0, k);
                        if let Some((hid, at)) = &hop && hid == id && st.look.motion {
                            lift = track(&[(0.0, 0.0), (0.35, -11.0), (0.7, 0.0), (0.84, -3.0), (1.0, 0.0)], *at);
                            grow *= track(&[(0.0, 1.0), (0.35, 1.06), (0.7, 1.0)], *at);
                        }
                        d.group((mx, my + 10.0), (grow, grow), (0.0, lift), if drag { 0.6 } else { 1.0 }, || match st.group_icon(a) {
                            Some(b) => d.image(&b, boxed(icon), 1.0),
                            None => d.icon("\u{ECAA}", *r, 22.0, dim),
                        });
                        if st.is_front(a) { d.fill(Rect::new(mx - 8.0, r.y + r.h - 5.0, 16.0, 3.0), 1.5, t.accent) }
                        else if !a.wins.is_empty() { d.fill(Rect::new(mx - 2.0, r.y + r.h - 5.0, 4.0, 3.0), 1.5, dim) }
                    }
                    Hit::Dash => gauges::small(d, st, *r, pc, tide, l.bars),
                    Hit::Weather => {
                        if r.w <= H { d.icon("\u{E80A}", *r, 15.0, ink); continue }
                        d.icon(weather_glyph(st.shell.weather.as_deref().unwrap_or("")), Rect::new(r.x + PAD + 8.0, r.y, 16.0, r.h), 16.0, ink);
                        d.text(temp.as_deref().unwrap_or(""), Rect::new(r.x + PAD + 32.0, r.y, r.w, r.h), 13.0, false, ink, Align::Left);
                    }
                    Hit::Tray(key) => if let Some(b) = st.tray.iter().find(|i| i.i.key == *key).and_then(|i| i.image.as_ref()) { d.image(b, boxed(16.0), 1.0) },
                    Hit::Language => d.text(&st.language, *r, 13.0, false, ink, Align::Center),
                    Hit::Status => {
                        d.icon(net_glyph(st.net), Rect::new(r.x + 8.0, r.y, 16.0, r.h), 16.0, ink);
                        d.icon(volume_glyph(st.volume), Rect::new(r.x + 37.0, r.y, 16.0, r.h), 16.0, ink);
                        if let Some((n, c)) = st.battery { d.icon(&battery_glyph(n, c), Rect::new(r.x + 66.0, r.y, 16.0, r.h), 16.0, ink) }
                    }
                    Hit::Clock => {
                        d.text(&st.clock.0, Rect::new(r.x, r.y, r.w - 8.0, r.h), 13.0, true, ink, Align::Right);
                        if l.date { d.text(&st.clock.1, Rect::new(r.x + 8.0, r.y, date, r.h), 13.0, false, dim, Align::Left) }
                    }
                }
                if focus == Some(n) { let r = r.grow(-1.5); d.line(r, rad, 2.0, &d.gradient((r.x, 0.0), (r.x + r.w, 0.0), &[(0.0, t.accent), (1.0, t.accent)])) }
            }
        })?;
        self.dirty = false;
        Ok(moving)
    }

    /// What a pointer or key event on the bar asks for.
    pub fn event(&mut self, e: &Ev, st: &State) -> Option<Act> {
        let (x, y) = e.at(self.glass.scale);
        match e.msg {
            WM_MOUSEMOVE => {
                if let Some(p) = &mut self.press {
                    if (x - p.x).abs() > 8.0 && matches!(&p.hit, Hit::App(a) if st.groups.iter().any(|g| g.id == *a)) { p.moved = true; self.dirty = true }
                    if p.moved && let Hit::App(id) = &p.hit {
                        let first = self.hits.iter().find(|h| matches!(&h.1, Hit::App(a) if st.groups.iter().any(|g| g.id == *a)))?.0.x;
                        let to = (((x - first) / self.pitch).floor().max(0.0) as usize).min(st.groups.len().saturating_sub(1));
                        if st.groups.iter().position(|g| g.id == *id) != Some(to) { return Some(Act::Move(id.clone(), to)) }
                        return None;
                    }
                }
                self.focus = None;
                self.point(self.hit(x, y).cloned());
                None
            }
            WM_MOUSELEAVE => { self.point(None); None }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let h = self.hit(x, y).cloned();
                self.dirty = true;
                if e.msg == WM_LBUTTONDBLCLK && let Some(Hit::Tray(k)) = &h { return Some(Act::Tray(*k, Click::Double)) }
                // panels answer the press itself; waiting for the release feels slow
                if let Some(h @ (Hit::Start | Hit::Search | Hit::Dash | Hit::Bell | Hit::Clock | Hit::Weather)) = &h { return self.click(h, How::Click) }
                self.press = h.map(|hit| Press { hit, x, moved: false });
                if self.press.is_some() { unsafe { SetCapture(self.glass.hwnd); } } else { return Some(Act::CloseMenu) }
                None
            }
            WM_LBUTTONUP => {
                let p = self.press.take()?;
                self.dirty = true;
                unsafe { let _ = ReleaseCapture(); }
                let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
                let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
                (!p.moved && self.hit(x, y) == Some(&p.hit)).then(|| self.click(&p.hit, if shift && ctrl { How::Admin } else if shift { How::New } else { How::Click })).flatten()
            }
            WM_CAPTURECHANGED => { if self.press.take().is_some() { self.dirty = true } None }
            WM_MBUTTONUP => match self.hit(x, y)? { Hit::App(id) => Some(Act::App(id.clone(), How::New)), Hit::Tray(k) => Some(Act::Tray(*k, Click::Middle)), Hit::Status => Some(Act::Mute), _ => None },
            WM_RBUTTONUP => match self.hit(x, y) { Some(Hit::App(id)) => Some(Act::AppMenu(id.clone(), false)), Some(Hit::Tray(k)) => Some(Act::Tray(*k, Click::Right)), _ => Some(Act::BarMenu) },
            // wheel positions are given on the desktop, so use the button already pointed at
            WM_MOUSEWHEEL => (self.hover == Some(Hit::Status)).then_some(Act::Volume((e.w >> 16) as i16 as f32 / 120.0 * 0.02)),
            WM_KEYDOWN => {
                let n = self.hits.len();
                let f = self.focus?;
                self.dirty = true;
                match VIRTUAL_KEY(e.w as u16) {
                    VK_RIGHT | VK_TAB => { self.focus = Some((f + 1) % n); None }
                    VK_LEFT => { self.focus = Some((f + n - 1) % n); None }
                    VK_RETURN | VK_SPACE => { let h = self.hits.get(f)?.1.clone(); self.focus = None; self.click(&h, How::Click) }
                    VK_APPS => { let h = self.hits.get(f)?.1.clone(); self.focus = None; Some(match h { Hit::App(id) => Act::AppMenu(id, false), _ => Act::BarMenu }) }
                    VK_ESCAPE => { self.focus = None; None }
                    _ => None,
                }
            }
            _ => None,
        }
    }
    fn point(&mut self, h: Option<Hit>) { if h != self.hover { self.hover = h; self.dirty = true } }
    pub fn dragging(&self) -> bool { self.press.as_ref().is_some_and(|p| p.moved) }

    fn click(&self, h: &Hit, how: How) -> Option<Act> {
        Some(match h {
            Hit::Start => Act::Start,
            Hit::Search => Act::Search,
            Hit::TaskView => Act::Panel(Panel::TaskView),
            Hit::App(id) => Act::App(id.clone(), how),
            Hit::More => Act::MoreApps,
            Hit::Dash => Act::Bubble(bubble::Kind::Gauges, h.clone()),
            Hit::Weather => Act::Bubble(bubble::Kind::Widgets, h.clone()),
            Hit::Hidden => Act::HiddenIcons,
            Hit::Tray(k) => Act::Tray(*k, Click::Left),
            Hit::Language => Act::Panel(Panel::Input),
            Hit::Status => Act::Panel(Panel::Quick),
            Hit::Clock | Hit::Bell => Act::Bubble(bubble::Kind::Notes, h.clone()),
            Hit::Desktop => Act::Panel(Panel::Desktop),
        })
    }
    /// The words shown when the pointer rests on a button, and read by screen readers.
    pub fn words(&self, h: &Hit, st: &State) -> String {
        let pct = |n: &str, l: Option<crate::core::tide::Limit>, at: i64| match shown(l, at, now()) { Shown::Fresh(v) | Shown::Stale(v) => format!("{n} {v:.0}%"), Shown::Unknown => format!("{n} –") };
        match h {
            Hit::Start => "Start".into(),
            Hit::Search => "Search".into(),
            Hit::TaskView => "Task View".into(),
            Hit::App(id) => st.group(id).map(|g| match g.wins.as_slice() { [] => g.name.clone(), [w] => w.title.clone(), w => format!("{}, {} windows", g.name, w.len()) }).unwrap_or_default(),
            Hit::More => "More apps".into(),
            Hit::Dash => {
                let p = st.provider();
                let r = st.tide[p as usize];
                let at = r.map_or(0, |r| r.read_at);
                format!("CPU {:.0}%   RAM {:.0}%   C: {:.0}%\n{}   {}   {}", st.load.cpu, st.load.mem(), st.load.disk(), p.name(), pct("5-hour", r.and_then(|r| r.short), at), pct("Weekly", r.and_then(|r| r.week), at))
            }
            Hit::Weather => st.shell.weather.clone().filter(|w| !w.is_empty()).unwrap_or_else(|| "Widgets".into()),
            Hit::Hidden => "Hidden icons".into(),
            Hit::Tray(k) => st.tray.iter().find(|i| i.i.key == *k).map(|i| i.i.tip.clone()).unwrap_or_default(),
            Hit::Language => "Keyboard language".into(),
            Hit::Status => {
                let net = match st.net { Net::None => "Not connected".into(), Net::NoInternet => "No internet".into(), _ if st.shell.network.is_empty() => "Connected".into(), _ => st.shell.network.clone() };
                let vol = match st.volume { Some((_, true)) => "Muted".into(), Some((v, _)) => format!("Volume {:.0}%", v * 100.0), None => "No sound device".into() };
                format!("{net}\n{vol}{}", st.battery.map_or(String::new(), |b| format!("\nBattery {}%", b.0)))
            }
            Hit::Clock => st.clock.2.clone(),
            Hit::Bell => "Notifications".into(),
            Hit::Desktop => "Show desktop".into(),
        }
    }
}

/// The light behind a launch button.
fn drop_of_light(d: &Pen, t: &Theme, r: Rect, round: f32, a: f32) {
    let w = |k: f32| Color(255, 255, 255, k * a);
    d.fill(r, round, if t.dark { w(0.12) } else { Color(10, 20, 35, 0.07 * a) });
    let top = if t.dark { 0.26 } else { 0.9 };
    d.fill_with(r.grow(-1.0), round - 1.0, &d.gradient((0.0, r.y), (0.0, r.y + r.h), &[(0.0, w(top)), (0.5, w(0.0)), (0.82, w(0.0)), (1.0, w(top * 0.6))]));
    let rim = if t.dark { w(0.24) } else { Color(10, 20, 35, 0.13 * a) };
    d.line(r.grow(-0.5), round, 1.0, &d.gradient((r.x, r.y), (r.x, r.y + 1.0), &[(0.0, rim), (1.0, rim)]));
}

/// Our own icons for the launch buttons, 24 units square.
fn launch_icon(d: &Pen, h: &Hit, x: f32, y: f32) {
    let c = |r, g, b| Color(r, g, b, 1.0);
    let at = |a: f32, b: f32, w: f32, h: f32| Rect::new(x + a, y + b, w, h);
    let run = |r: Rect, a: Color, b: Color, k: f32| d.gradient((r.x, r.y), (r.x + r.w, r.y + r.h), &[(0.0, a.fade(k)), (1.0, b.fade(k))]);
    match h {
        Hit::Start => {
            // one run of colour across all four panes
            for (a, b, k) in [(2.0, 2.0, 1.0), (12.7, 2.0, 0.82), (2.0, 12.7, 0.82), (12.7, 12.7, 0.62)] { d.fill_with(at(a, b, 9.3, 9.3), 2.6, &run(at(2.0, 2.0, 20.0, 20.0), c(127, 220, 255), c(10, 132, 224), k)) }
        }
        Hit::Search => {
            let ring = at(3.3, 3.3, 14.2, 14.2);
            d.stroke((x + 16.0, y + 16.0), (x + 21.2, y + 21.2), 3.4, c(23, 163, 184));
            d.fill_with(ring, 7.1, &run(ring, c(143, 245, 228), c(23, 163, 184), 0.26));
            d.line(ring, 7.1, 2.6, &run(ring, c(143, 245, 228), c(23, 163, 184), 1.0));
            d.sweep(x + 10.6, y + 10.6, 4.1, 1.5, 194.0, 62.0, Color(255, 255, 255, 0.85));
        }
        Hit::TaskView => {
            let (back, front) = (at(7.4, 2.2, 14.6, 12.6), at(2.0, 7.4, 15.8, 13.6));
            d.fill_with(back, 3.2, &run(back, c(217, 198, 255), c(125, 91, 234), 0.55));
            d.fill_with(front, 3.4, &run(front, c(217, 198, 255), c(125, 91, 234), 1.0));
            d.fill(at(4.8, 10.2, 10.2, 2.0), 1.0, Color(255, 255, 255, 0.8));
        }
        _ => {
            let back = Color(240, 160, 32, 0.92);
            d.fill(at(2.0, 3.8, 9.8, 7.0), 2.6, back);
            d.fill(at(2.0, 6.1, 20.0, 7.0), 2.6, back);
            let front = at(2.0, 8.6, 20.0, 12.2);
            d.fill_with(front, 3.0, &d.gradient((0.0, front.y), (0.0, front.y + front.h), &[(0.0, c(255, 224, 138)), (1.0, c(245, 166, 35))]));
            d.fill(at(8.4, 16.4, 7.2, 2.0), 1.0, Color(255, 255, 255, 0.75));
        }
    }
}

pub fn provider_icon(d: &Pen, st: &State, p: crate::core::tide::Provider, r: Rect) {
    match st.provider_app(p).and_then(|a| st.images.get(&a.id, "", 0)) {
        Some(b) => d.image(&b, r, 1.0),
        None => d.text(&p.name()[..1], r, r.h * 0.8, true, st.theme.ink, Align::Center),
    }
}
fn weather_glyph(s: &str) -> &'static str {
    let s = s.to_lowercase();
    if s.contains("thunder") || s.contains("storm") { "\u{E945}" } else if s.contains("sun") || s.contains("clear") { "\u{E706}" } else { "\u{E753}" }
}
fn net_glyph(n: Net) -> &'static str {
    match n { Net::Wifi(0 | 1) => "\u{E872}", Net::Wifi(2) => "\u{E873}", Net::Wifi(3) => "\u{E874}", Net::Wifi(_) => "\u{E701}", Net::Wired => "\u{E839}", Net::NoInternet => "\u{F384}", Net::None => "\u{F384}", Net::Unknown => "\u{E774}" }
}
fn volume_glyph(v: Option<(f32, bool)>) -> &'static str {
    match v { None | Some((_, true)) => "\u{E74F}", Some((v, _)) if v <= 0.0 => "\u{E992}", Some((v, _)) if v < 0.34 => "\u{E993}", Some((v, _)) if v < 0.67 => "\u{E994}", _ => "\u{E995}" }
}
fn battery_glyph(n: u8, charging: bool) -> String { char::from_u32(if charging { 0xEBAB } else { 0xEBA0 } + (n as u32 / 10).min(10)).unwrap_or('\u{EBAA}').to_string() }
