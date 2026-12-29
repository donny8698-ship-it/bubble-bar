//! The Start menu: pinned and most used apps, All Programs, places, search and power.
use super::{rail::{self, Pull, Rail}, state::*, *};
use crate::{core::{anim::Spring, edit::Edit, search, tree::{Node, letter}}, win::{glass::*, status::*}};
use std::{collections::HashSet, time::Instant};
use windows::Win32::{System::{DataExchange::*, Memory::*}, UI::Input::Ime::*};

#[derive(Clone, Debug, PartialEq)]
enum Kind { App(usize), Folder { path: String, name: String, open: bool }, Setting(usize), Files, Line, Head(&'static str), Note(String) }
#[derive(Clone, Debug)]
struct Row { kind: Kind, y: f32, h: f32, depth: usize, letter: Option<char> }
impl Row { fn picks(&self) -> bool { !matches!(self.kind, Kind::Line | Kind::Head(_) | Kind::Note(_)) } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View { Home, All, Hits }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot { Row(usize), Toggle, Side(usize), Power, More }

/// `(name, icon or app, what it opens)`; an empty name is a dividing line.
const SIDE: [(&str, &str, &str); 12] = [
    ("", "shell:Profile", "shell:Profile"), ("Documents", "shell:Personal", "shell:Personal"), ("Downloads", "shell:Downloads", "shell:Downloads"), ("Pictures", "shell:My Pictures", "shell:My Pictures"), ("Music", "shell:My Music", "shell:My Music"), ("-", "", ""),
    ("This PC", "shell:MyComputerFolder", "shell:MyComputerFolder"), ("-", "", ""), ("Control Panel", "shell:ControlPanelFolder", "shell:ControlPanelFolder"), ("Settings", "", "ms-settings:"), ("Run…", "", "run"), ("-", "", ""),
];
/// Our own settings page, among Windows' own.
const OWN: &str = "bubble-bar";
pub const SETTINGS: [(&str, &str); 31] = [
    ("Bubble Bar settings", OWN),
    ("Display settings", "display"), ("Night light", "nightlight"), ("Sound settings", "sound"), ("Notifications", "notifications"), ("Power settings", "powersleep"), ("Storage settings", "storagesense"), ("Clipboard settings", "clipboard"), ("About this PC", "about"),
    ("Bluetooth and devices", "bluetooth"), ("Printers and scanners", "printers"), ("Mouse settings", "mousetouchpad"), ("Keyboard settings", "easeofaccess-keyboard"), ("Network and internet", "network"), ("Wi-Fi settings", "network-wifi"), ("VPN settings", "network-vpn"),
    ("Personalisation", "personalization"), ("Background and wallpaper", "personalization-background"), ("Colours", "personalization-colors"), ("Themes", "themes"), ("Lock screen", "lockscreen"), ("Taskbar settings", "taskbar"), ("Installed apps", "appsfeatures"), ("Default apps", "defaultapps"),
    ("Startup apps", "startupapps"), ("Your account", "yourinfo"), ("Sign-in options", "signinoptions"), ("Date and time", "dateandtime"), ("Language and region", "regionlanguage"), ("Windows Update", "windowsupdate"), ("Accessibility", "easeofaccess"),
];

const M: f32 = 26.0;
const FACE: f32 = 34.0;
const GAP: f32 = 10.0;
const W: f32 = 590.0;
const SHEET: f32 = 368.0;

pub struct Start {
    pub glass: Glass,
    screen: Screen,
    lift: f32,
    h: f32,
    pub open: bool,
    show: Spring,
    view: View,
    slide: (Instant, f32),
    rows: Vec<Row>,
    long: f32,
    scroll: Spring,
    rail: Rail,
    unfolded: HashSet<String>,
    edit: Edit,
    /// The first half of a character that arrives in two.
    half: u16,
    blink: Instant,
    /// Which half of its blinking the caret was last drawn in.
    half_drawn: u128,
    hover: Option<Spot>,
    pick: Option<Spot>,
    held: Option<Spot>,
    pub dirty: bool,
    pub shown_at: Instant,
}

impl Start {
    pub fn new(st: &State, screen: Screen, lift: f32) -> Result<Self> {
        let (at, size, h) = Self::spot(&screen, 12.0, lift);
        let glass = Glass::new(&st.g, POP, w!("Start"), at, size, screen.scale, WINDOW_EX_STYLE(0))?;
        let s = Self { glass, screen, lift, h, open: false, show: Spring::new(0.0, 7.5, 0.95), view: View::Home, slide: (Instant::now(), 0.0), rows: vec![], long: 0.0, scroll: Spring::new(0.0, 3.4, 0.98), rail: Rail::default(), unfolded: HashSet::new(), edit: Edit::default(), half: 0, blink: Instant::now(), half_drawn: 0, hover: None, pick: None, held: None, dirty: true, shown_at: Instant::now() };
        s.outline();
        Ok(s)
    }
    fn spot(s: &Screen, left: f32, lift: f32) -> ((i32, i32), (f32, f32), f32) {
        let k = s.scale;
        let (sw, sh) = ((s.all.right - s.all.left) as f32 / k, (s.all.bottom - s.all.top) as f32 / k);
        let h = 664.0_f32.min(sh - FOOT - lift - 54.0);
        let left = left.clamp(12.0, (sw - W - 12.0).max(12.0));
        let size = (W + 2.0 * M, M + FACE + h + GAP);
        ((s.all.left + ((left - M) * k) as i32, s.all.bottom - ((size.1 + FOOT + lift) * k).round() as i32), size, h)
    }
    fn outline(&self) { super::solid(self.glass.hwnd, self.glass.scale, Some(&[self.panel(), self.face()])) }
    pub fn id(&self) -> isize { self.glass.hwnd.0 as isize }
    pub fn screen(&self) -> Screen { self.screen }
    fn panel(&self) -> Rect { Rect::new(M, M + FACE, W, self.h) }
    fn face(&self) -> Rect { let p = self.panel(); Rect::new(p.x + p.w - 78.0 - 68.0, p.y - 34.0, 68.0, 68.0) }
    fn sheet(&self) -> Rect { let p = self.panel(); Rect::new(p.x + 8.0, p.y + 8.0, SHEET, p.h - 16.0 - 42.0 - 8.0) }
    /// The scrolling part of the sheet.
    fn list(&self) -> Rect { let s = self.sheet(); Rect::new(s.x, s.y, s.w, s.h - 51.0) }
    fn toggle(&self) -> Rect { let s = self.sheet(); Rect::new(s.x + 6.0, s.y + s.h - 44.0, s.w - 12.0, 38.0) }
    fn field(&self) -> Rect { let p = self.panel(); Rect::new(p.x + 8.0, p.y + p.h - 50.0, SHEET, 42.0) }
    fn power(&self) -> (Rect, Rect) { let p = self.panel(); let r = Rect::new(p.x + 8.0 + SHEET + 12.0, p.y + p.h - 50.0, 190.0, 42.0); (Rect::new(r.x, r.y, r.w - 38.0, r.h), Rect::new(r.x + r.w - 38.0, r.y, 38.0, r.h)) }
    fn side(&self) -> Vec<(usize, Rect)> {
        let p = self.panel();
        let mut y = p.y + 8.0 + 44.0;
        SIDE.iter().enumerate().take(11).map(|(i, s)| { let h = if s.0 == "-" { 13.0 } else { 35.0 }; let r = Rect::new(p.x + 8.0 + SHEET + 12.0, y, 190.0, h); y += h; (i, r) }).collect()
    }
    /// Where the power options open from: middle and bottom edge, in our units from the screen's top left.
    pub fn power_place(&self) -> (f32, f32) {
        let (_, m) = self.power();
        let k = self.screen.scale;
        let mut r = RECT::default();
        unsafe { let _ = GetWindowRect(self.glass.hwnd, &mut r); }
        ((r.left - self.screen.all.left) as f32 / k + m.x - 60.0, (r.top - self.screen.all.top) as f32 / k + m.y - 8.0)
    }

    pub fn show(&mut self, st: &State, screen: Screen, left: f32) -> Result<()> {
        let (at, size, h) = Self::spot(&screen, left, self.lift);
        (self.screen, self.h) = (screen, h);
        self.glass.place(at, size, screen.scale)?;
        self.outline();
        self.open = true;
        self.shown_at = Instant::now();
        self.edit.clear();
        (self.hover, self.pick, self.held) = (None, None, None);
        self.unfolded.clear();
        self.view = View::Home;
        self.slide.1 = 0.0;
        self.fill(st);
        self.show.target = 1.0;
        // the first picture is already half there, so the click is answered at once
        self.show.pos = self.show.pos.max(0.45);
        if !st.look.motion { self.show.snap(1.0) }
        self.dirty = true;
        self.draw(st, 0.0)?;
        self.glass.show(true);
        Ok(())
    }
    pub fn hide(&mut self) {
        if !self.open { return }
        self.open = false;
        self.rail.let_go();
        self.show.target = 0.0;
        self.dirty = true;
    }
    /// Fetches the pictures of the first view ahead of time, so they are there when the menu opens.
    pub fn warm(&mut self, st: &State) {
        if self.open { return }
        self.edit.clear();
        self.view = View::Home;
        self.fill(st);
        for r in &self.rows { if let Kind::App(a) = r.kind && let Some(a) = st.apps.get(a) { let _ = st.images.get(&a.id, &a.path, 0); } }
    }
    pub fn refresh(&mut self, st: &State) { if self.open { let y = self.scroll.target; self.fill(st); self.scroll_to(y, true); self.dirty = true } }

    /// Works out the rows for the current view.
    fn fill(&mut self, st: &State) {
        let mut v: Vec<Row> = vec![];
        let mut y = 6.0;
        let mut add = |kind: Kind, h: f32, depth: usize, letter: Option<char>| { v.push(Row { kind, y, h, depth, letter }); y += h };
        let q = self.edit.text();
        let q = q.trim();
        self.view = if !q.is_empty() { View::Hits } else if self.view == View::Hits { View::Home } else { self.view };
        match self.view {
            View::Home => {
                let pins: Vec<usize> = st.start_pins.iter().filter_map(|p| st.find(p, "")).collect();
                let room = ((self.list().h - 12.0 - 13.0) / 38.0) as usize;
                for i in &pins { add(Kind::App(*i), 38.0, 0, None) }
                let rest: Vec<usize> = st.used.iter().copied().filter(|i| !pins.contains(i)).take(room.saturating_sub(pins.len())).collect();
                if !pins.is_empty() && !rest.is_empty() { add(Kind::Line, 13.0, 0, None) }
                for i in rest { add(Kind::App(i), 38.0, 0, None) }
                if st.apps.is_empty() { add(Kind::Note("Finding your apps…".into()), 40.0, 0, None) }
            }
            View::All => {
                fn walk(n: &[Node], path: &str, depth: usize, open: &HashSet<String>, add: &mut dyn FnMut(Kind, f32, usize, Option<char>)) {
                    let mut last = None;
                    for x in n {
                        let l = letter(x.name());
                        let show = (depth == 0 && last != Some(l)).then_some(l);
                        last = Some(l);
                        match x {
                            Node::App { id, .. } => add(Kind::App(*id), 32.0, depth, show),
                            Node::Folder { name, kids } => {
                                let p = format!("{path}\\{name}");
                                let o = open.contains(&p);
                                add(Kind::Folder { path: p.clone(), name: name.clone(), open: o }, 32.0, depth, show);
                                if o { walk(kids, &p, depth + 1, open, add) }
                            }
                        }
                    }
                }
                walk(&st.tree, "", 0, &self.unfolded, &mut add);
            }
            View::Hits => {
                let apps = st.search(q, 30);
                let sets = search::find(&SETTINGS, |s| s.0, q, 6);
                if !apps.is_empty() { add(Kind::Head("Apps"), 28.0, 0, None) }
                for i in &apps { add(Kind::App(*i), 38.0, 0, None) }
                if !sets.is_empty() { add(Kind::Head("Settings"), 28.0, 0, None) }
                for i in &sets { add(Kind::Setting(*i), 38.0, 0, None) }
                if apps.is_empty() && sets.is_empty() { add(Kind::Note(format!("No apps or settings match “{q}”.")), 40.0, 0, None) }
                add(Kind::Head("Files"), 28.0, 0, None);
                add(Kind::Files, 38.0, 0, None);
            }
        }
        self.long = y + 6.0;
        self.rows = v;
        self.scroll_to(0.0, true);
        self.pick = if self.view == View::Hits { self.rows.iter().position(Row::picks).map(Spot::Row) } else { None };
        self.dirty = true;
    }
    fn scroll_to(&mut self, y: f32, now: bool) { let y = y.clamp(0.0, (self.long - self.list().h).max(0.0)); if now { self.scroll.snap(y) } else { self.scroll.target = y } }
    fn go(&mut self, v: View, st: &State) {
        self.edit.clear();
        self.slide = (Instant::now(), if v == View::All { 36.0 } else { -36.0 });
        self.view = v;
        self.fill(st);
    }

    pub fn draw(&mut self, st: &State, dt: f32) -> Result<bool> {
        let t = &st.theme;
        self.half_drawn = self.blink.elapsed().as_millis() / 530;
        if !st.look.motion { let x = self.show.target; self.show.snap(x); let y = self.scroll.target; self.scroll.snap(y) }
        let mut moving = self.show.step(dt) | self.scroll.step(dt);
        let k = self.show.pos.clamp(0.0, 1.0);
        if !self.open && (k < 0.01 || !moving) {
            if self.open != unsafe { IsWindowVisible(self.glass.hwnd).as_bool() } { self.glass.show(false) }
            self.dirty = false;
            return Ok(false);
        }
        let dy = 12.0 * (1.0 - k);
        let at = |r: Rect| Rect::new(r.x, r.y + dy, r.w, r.h);
        let panel = Shape::new(at(self.panel()), 22.0, k);
        let face = Shape::new(at(self.face()), 20.0, k);
        self.glass.panes(&st.g, &[panel, face])?;
        let s = if st.look.motion { (self.slide.0.elapsed().as_secs_f32() / 0.13).min(1.0) } else { 1.0 };
        moving |= s < 1.0 && self.slide.1 != 0.0;
        let ease = 1.0 - (1.0 - s).powi(3);
        let caret_on = self.open && self.blink.elapsed().as_millis() % 1060 < 530;
        let (list, toggle, field, power, side, sheet, scroll) = (self.list(), self.toggle(), self.field(), self.power(), self.side(), self.sheet(), self.scroll.pos.round());
        let lit = |x: Spot| self.hover == Some(x) || self.pick == Some(x);
        let q = self.edit.text();
        let me = person();
        let settings = st.app_named(&["Settings"]).map(|a| a.id.clone());
        let picture = match self.hover.or(self.pick) { Some(Spot::Row(i)) => match self.rows.get(i).map(|r| &r.kind) { Some(Kind::App(a)) => st.apps.get(*a).and_then(|a| st.images.get(&a.id, &a.path, 0)), _ => None }, _ => None };
        self.glass.draw(&st.g, |d| {
            d.shadow(panel, 22.0, 0.17);
            d.skin(panel, t);
            d.shadow(face, 9.0, 0.17);
            d.skin(face, t);
            d.group((0.0, 0.0), (1.0, 1.0), (0.0, dy), k, || {
                // picture
                let f = self.face();
                match &picture { Some(b) => d.image(b, f.grow(-12.0), 1.0), None => d.icon("\u{E77B}", f, 32.0, t.ink) }
                // sheet
                d.fill(sheet, 14.0, t.sheet);
                d.clipped(list, || d.group((0.0, 0.0), (1.0, 1.0), (self.slide.1 * (1.0 - ease), 0.0), ease.max(if self.slide.1 == 0.0 { 1.0 } else { 0.0 }), || {
                    let small = self.view == View::All;
                    for (i, r) in self.rows.iter().enumerate() {
                        let y = list.y + r.y - scroll;
                        if y > list.y + list.h || y + r.h < list.y { continue }
                        let b = Rect::new(list.x + 6.0, y, list.w - 12.0, r.h);
                        if r.picks() && lit(Spot::Row(i)) { d.fill(b, 9.0, t.hover) }
                        let x = b.x + if small { 28.0 + 30.0 * r.depth as f32 } else { 10.0 };
                        let size = if small { 20.0 } else { 24.0 };
                        let name = |s: &str, end: f32| d.text(s, Rect::new(x + size + 11.0, b.y, b.x + b.w - x - size - 11.0 - end, b.h), 14.0, false, t.ink, Align::Left);
                        let pic = Rect::new(x, b.y + (b.h - size) / 2.0, size, size);
                        if let Some(l) = r.letter { d.text(&l.to_string(), Rect::new(b.x + 6.0, b.y, 18.0, b.h), 12.0, true, t.dim, Align::Center) }
                        match &r.kind {
                            Kind::App(a) => if let Some(a) = st.apps.get(*a) {
                                match st.images.get(&a.id, &a.path, 0) { Some(b) => d.image(&b, pic, 1.0), None => d.fill(pic.grow(-3.0), 5.0, t.line) }
                                name(&a.name, 8.0);
                            },
                            Kind::Folder { name: n, open, .. } => {
                                if let Some(b) = st.images.get("::{folder}", &std::env::var("PUBLIC").unwrap_or("C:\\".into()), 0) { d.image(&b, pic, 1.0) } else { d.icon("\u{E8B7}", pic, size * 0.8, t.dim) }
                                name(n, 30.0);
                                d.icon(if *open { "\u{E70D}" } else { "\u{E76C}" }, Rect::new(b.x + b.w - 28.0, b.y, 20.0, b.h), 11.0, t.dim);
                            }
                            Kind::Setting(i) => { if let Some(b) = settings.as_ref().and_then(|s| st.images.get(s, "", 0)) { d.image(&b, pic, 1.0) } else { d.icon("\u{E713}", pic, 18.0, t.ink) } name(SETTINGS[*i].0, 8.0) }
                            Kind::Files => { d.icon("\u{E721}", pic, 16.0, t.ink); name(&format!("Look for “{}” in files", q.trim()), 8.0) }
                            Kind::Line => d.fill(Rect::new(b.x + 10.0, b.y + 6.0, b.w - 20.0, 1.0), 0.0, t.line),
                            Kind::Head(s) => d.text(s, Rect::new(b.x + 10.0, b.y + 4.0, b.w - 20.0, b.h - 4.0), 12.0, true, t.dim, Align::Left),
                            Kind::Note(s) => d.text(s, Rect::new(b.x + 10.0, b.y, b.w - 20.0, b.h), 13.5, false, t.dim, Align::Left),
                        }
                    }
                }));
                self.rail.draw(d, t, list, self.long, scroll);
                d.fill(Rect::new(sheet.x, list.y + list.h, sheet.w, 1.0), 0.0, t.line);
                if lit(Spot::Toggle) { d.fill(toggle, 9.0, t.hover) }
                let back = self.view != View::Home;
                d.icon(if back { "\u{E76B}" } else { "\u{E76C}" }, Rect::new(toggle.x + 10.0, toggle.y, 24.0, toggle.h), 13.0, t.ink);
                d.text(if back { "Back" } else { "All Programs" }, Rect::new(toggle.x + 45.0, toggle.y, toggle.w - 50.0, toggle.h), 14.0, true, t.ink, Align::Left);
                // places
                for (i, r) in &side {
                    let s = SIDE[*i];
                    if s.0 == "-" { d.fill(Rect::new(r.x + 10.0, r.y + 6.0, r.w - 20.0, 1.0), 0.0, t.line); continue }
                    if lit(Spot::Side(*i)) { d.fill(*r, 9.0, t.hover) }
                    d.text(if *i == 0 { &me } else { s.0 }, Rect::new(r.x + 12.0, r.y, r.w - 20.0, r.h), 14.0, *i == 0, t.ink, Align::Left);
                }
                // search box
                d.fill(field, 14.0, if t.dark { Color(0, 0, 0, 0.28) } else { Color(255, 255, 255, 0.55) });
                let edge = |r: Rect, c: Color| d.line(r.grow(-0.5), 13.5, 1.0, &d.gradient((r.x, 0.0), (r.x + 1.0, 0.0), &[(0.0, c), (1.0, c)]));
                edge(field, t.line);
                d.fill(Rect::new(field.x + 14.0, field.y + field.h - 2.0, field.w - 28.0, 2.0), 1.0, t.accent);
                d.icon("\u{E721}", Rect::new(field.x + 12.0, field.y, 18.0, field.h), 16.0, t.ink);
                let tr = Rect::new(field.x + 41.0, field.y, field.w - 54.0, field.h);
                let cx = d.g.measure(&self.edit.before(), 14.0, false);
                let push = (cx - tr.w + 4.0).max(0.0);
                d.clipped(tr, || {
                    if q.is_empty() { d.text("Search apps, settings and files", tr, 14.0, false, t.dim, Align::Left) }
                    if self.edit.all && !q.is_empty() { d.fill(Rect::new(tr.x - push, tr.y + 10.0, d.g.measure(&q, 14.0, false), 22.0), 3.0, t.accent.fade(0.45)) }
                    d.text(&q, Rect::new(tr.x - push, tr.y, 4000.0, tr.h), 14.0, false, t.ink, Align::Left);
                    if caret_on { d.fill(Rect::new(tr.x + cx - push, tr.y + 12.0, 1.5, 18.0), 0.7, t.accent) }
                });
                // power
                let whole = Rect::new(power.0.x, power.0.y, 190.0, 42.0);
                if lit(Spot::Power) { d.clipped(power.0, || d.fill(whole, 14.0, t.hover)) }
                if lit(Spot::More) { d.clipped(power.1, || d.fill(whole, 14.0, t.hover)) }
                edge(whole, t.line);
                d.fill(Rect::new(power.1.x, whole.y, 1.0, whole.h), 0.0, t.line);
                d.text("Shut down", Rect::new(power.0.x + 14.0, whole.y, 120.0, whole.h), 14.0, false, t.ink, Align::Left);
                d.icon("\u{E76C}", power.1, 11.0, t.ink);
            });
        })?;
        // still on its way: the next turn of the loop has to carry on by itself
        self.dirty = moving;
        Ok(moving)
    }
    /// When the caret next needs drawing.
    pub fn blinked(&self) -> bool { self.open && self.blink.elapsed().as_millis() / 530 != self.half_drawn }
    pub fn next_blink(&self) -> u32 { 530 - (self.blink.elapsed().as_millis() % 530) as u32 }

    fn at(&self, x: f32, y: f32) -> Option<Spot> {
        let l = self.list();
        if rail::over(l, self.long, x, y) { return None }
        if l.has(x, y) { return self.rows.iter().position(|r| r.picks() && Rect::new(l.x + 6.0, l.y + r.y - self.scroll.pos, l.w - 12.0, r.h).has(x, y)).map(Spot::Row) }
        if self.toggle().has(x, y) { return Some(Spot::Toggle) }
        let (p, m) = self.power();
        if p.has(x, y) { return Some(Spot::Power) }
        if m.has(x, y) { return Some(Spot::More) }
        self.side().into_iter().find(|(i, r)| SIDE[*i].0 != "-" && r.has(x, y)).map(|x| Spot::Side(x.0))
    }

    pub fn event(&mut self, e: &Ev, st: &State) -> Option<Act> {
        let (x, y) = e.at(self.glass.scale);
        let lit = self.rail.lit();
        match self.rail.event(e, (x, y), self.list(), self.long, self.scroll.pos) {
            Pull::To(y, now) => { self.scroll_to(y, now); self.hover = None; self.dirty = true; return None }
            Pull::Kept => { self.hover = None; self.dirty = true; return None }
            Pull::No => if lit != self.rail.lit() { self.dirty = true },
        }
        match e.msg {
            WM_MOUSEMOVE => { let h = self.at(x, y); if h != self.hover { self.hover = h; self.dirty = true } None }
            WM_MOUSELEAVE => { self.hover = None; self.dirty = true; None }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => { self.held = self.at(x, y); if self.field().has(x, y) { self.edit.all = e.msg == WM_LBUTTONDBLCLK; self.dirty = true } None }
            WM_LBUTTONUP => { let h = self.at(x, y); if h.is_some() && self.held.take() == h { self.run(h?, How::Click, st) } else { None } }
            WM_RBUTTONUP => match self.at(x, y)? { Spot::Row(i) => match self.rows[i].kind { Kind::App(a) => Some(Act::AppMenu(st.apps.get(a)?.id.clone(), true)), _ => None }, _ => None },
            WM_MOUSEWHEEL => { let y = self.scroll.target - (e.w >> 16) as i16 as f32 / 120.0 * 96.0; self.scroll_to(y, false); self.hover = None; self.dirty = true; None }
            WM_CHAR => {
                // control characters arrive here too: backspace, copy and so on
                if e.w < 32 || e.w == 127 { return None }
                // emoji and rare characters come in two halves
                let c = e.w as u16;
                if (0xD800..0xDC00).contains(&c) { self.half = c; return None }
                let both = [std::mem::take(&mut self.half), c];
                self.type_text(&String::from_utf16_lossy(if both[0] != 0 { &both } else { &both[1..] }), st);
                None
            }
            WM_KEYDOWN => self.key(VIRTUAL_KEY(e.w as u16), st),
            _ => None,
        }
    }
    fn type_text(&mut self, s: &str, st: &State) { self.edit.insert(s); self.typed(st) }
    fn typed(&mut self, st: &State) { self.blink = Instant::now(); self.slide.1 = 0.0; self.fill(st); self.place_ime() }
    /// Puts the Chinese input window next to the search box.
    fn place_ime(&self) {
        let f = self.field();
        let k = self.glass.scale;
        unsafe {
            let i = ImmGetContext(self.glass.hwnd);
            if i.is_invalid() { return }
            let c = COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: POINT { x: ((f.x + 41.0) * k) as i32, y: ((f.y + 12.0) * k) as i32 }, ..Default::default() };
            let _ = ImmSetCompositionWindow(i, &c);
            let _ = ImmReleaseContext(self.glass.hwnd, i);
        }
    }

    fn key(&mut self, k: VIRTUAL_KEY, st: &State) -> Option<Act> {
        let down = |v: VIRTUAL_KEY| unsafe { GetKeyState(v.0 as i32) } < 0;
        let (ctrl, shift) = (down(VK_CONTROL), down(VK_SHIFT));
        self.dirty = true;
        self.blink = Instant::now();
        match k {
            VK_ESCAPE => {
                if !self.edit.is_empty() { self.edit.clear(); self.typed(st) } else if self.view == View::All { self.go(View::Home, st) } else { return Some(Act::CloseMenu) }
            }
            VK_RETURN => {
                let p = self.pick?;
                return self.run(p, if ctrl && shift { How::Admin } else { How::Click }, st);
            }
            VK_DOWN => self.step(1), VK_UP => self.step(-1),
            VK_NEXT => for _ in 0..10 { self.step(1) }, VK_PRIOR => for _ in 0..10 { self.step(-1) },
            VK_TAB => self.hop(!shift),
            VK_RIGHT | VK_LEFT if self.edit.is_empty() => {
                if let Some(Spot::Row(i)) = self.pick && let Some(Kind::Folder { open, .. }) = self.rows.get(i).map(|r| r.kind.clone()) { if open != (k == VK_RIGHT) { return self.run(Spot::Row(i), How::Click, st) } }
                else if matches!(self.pick, Some(Spot::Side(_) | Spot::Power | Spot::More)) || k == VK_RIGHT { self.hop(k == VK_RIGHT) }
            }
            VK_LEFT => self.edit.left(ctrl), VK_RIGHT => self.edit.right(ctrl),
            VK_HOME => self.edit.home(), VK_END => self.edit.end(),
            VK_BACK => { self.edit.back(ctrl); self.typed(st) }
            VK_DELETE => { self.edit.delete(); self.typed(st) }
            VK_A if ctrl => self.edit.all = true,
            VK_V if ctrl => if let Some(t) = clipboard() { self.type_text(t.lines().next().unwrap_or(""), st) },
            VK_APPS => if let Some(Spot::Row(i)) = self.pick && let Some(Kind::App(a)) = self.rows.get(i).map(|r| r.kind.clone()) { return Some(Act::AppMenu(st.apps.get(a)?.id.clone(), true)) },
            _ => {}
        }
        None
    }
    fn step(&mut self, by: isize) {
        let v: Vec<Spot> = match self.pick {
            Some(Spot::Side(_)) => self.side().into_iter().filter(|x| SIDE[x.0].0 != "-").map(|x| Spot::Side(x.0)).collect(),
            Some(Spot::Power | Spot::More) => vec![Spot::Power, Spot::More],
            _ => (0..self.rows.len()).filter(|i| self.rows[*i].picks()).map(Spot::Row).chain([Spot::Toggle]).collect(),
        };
        let at = self.pick.and_then(|p| v.iter().position(|x| *x == p));
        let n = match at { None if by > 0 => 0, None => v.len() - 1, Some(a) => (a as isize + by).rem_euclid(v.len() as isize) as usize };
        self.pick = Some(v[n]);
        if let Spot::Row(i) = v[n] {
            let (r, h, y) = (&self.rows[i], self.list().h, self.scroll.target);
            let to = if r.y - 6.0 < y { r.y - 6.0 } else if r.y + r.h + 6.0 > y + h { r.y + r.h + 6.0 - h } else { y };
            self.scroll_to(to, false);
        }
    }
    /// Tab: list, places, power, and round again.
    fn hop(&mut self, on: bool) {
        let first = self.rows.iter().position(Row::picks).map_or(Spot::Toggle, Spot::Row);
        let z = match self.pick { None | Some(Spot::Row(_)) => 0, Some(Spot::Toggle) => 1, Some(Spot::Side(_)) => 2, Some(Spot::Power) => 3, Some(Spot::More) => 4 };
        self.pick = Some([first, Spot::Toggle, Spot::Side(0), Spot::Power, Spot::More][(z + if on { 1 } else { 4 }) % 5]);
    }

    fn run(&mut self, s: Spot, how: How, st: &State) -> Option<Act> {
        match s {
            Spot::Toggle => { self.go(if self.view == View::Home { View::All } else { View::Home }, st); None }
            Spot::Power => Some(Act::Power(Power::ShutDown)),
            Spot::More => Some(Act::PowerMenu),
            Spot::Side(i) => Some(if SIDE[i].2 == "run" { Act::RunBox } else { Act::Open(SIDE[i].2.into()) }),
            Spot::Row(i) => match self.rows.get(i)?.kind.clone() {
                Kind::App(a) => { let id = st.apps.get(a)?.id.clone(); Some(if how == How::Admin { Act::OpenAdmin(id) } else { Act::Open(id) }) }
                Kind::Setting(i) if SETTINGS[i].1 == OWN => Some(Act::Custom),
                Kind::Setting(i) => Some(Act::Open(format!("ms-settings:{}", SETTINGS[i].1))),
                Kind::Files => Some(Act::FindFiles(self.edit.text().trim().into())),
                Kind::Folder { path, .. } => {
                    if !self.unfolded.remove(&path) { self.unfolded.insert(path); }
                    let y = self.scroll.target;
                    let keep = self.pick;
                    self.slide.1 = 0.0;
                    self.fill(st);
                    self.scroll_to(y, true);
                    self.pick = keep;
                    None
                }
                _ => None,
            },
        }
    }
}

/// The account name; one written all in capitals reads better as an ordinary name.
fn person() -> String {
    let n = std::env::var("USERNAME").unwrap_or_default();
    if n.chars().any(char::is_lowercase) { return n }
    let mut c = n.chars();
    c.next().map(|f| f.to_string() + &c.as_str().to_lowercase()).unwrap_or_default()
}

/// Reads the clipboard's text, waiting a moment at most: a program that has stopped responding can hold it up.
pub fn clipboard() -> Option<String> {
    let (tell, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || { let _ = tell.send(read_clipboard()); });
    heard.recv_timeout(std::time::Duration::from_millis(400)).ok().flatten()
}
fn read_clipboard() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let t = GetClipboardData(13).ok().and_then(|d| {
            let g = HGLOBAL(d.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() { return None }
            let max = GlobalSize(g) / 2;
            let s = std::slice::from_raw_parts(p, max.min(4096));
            let t = String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())]);
            let _ = GlobalUnlock(g);
            Some(t)
        });
        let _ = CloseClipboard();
        t
    }
}
