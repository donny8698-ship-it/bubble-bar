//! Search: apps, settings and every file on the PC, in a window with the rest of the screen dimmed.
use super::{menu::Item as Entry, start::{SETTINGS, clipboard}, rail::{self, Pull, Rail}, state::*, *};
use crate::{core::{anim::Spring, edit::Edit, names::{Only, Query, fold}, search}, win::{files::{self, Found, Hits}, glass::*, status::{self, Screen}, util::now}};
use std::{cell::RefCell, collections::HashMap, sync::{atomic::Ordering::Relaxed, mpsc::Sender}, time::Instant};
use windows::Win32::{Graphics::Direct2D::ID2D1Bitmap1, UI::Input::Ime::*};

#[derive(Clone, Debug, PartialEq)]
enum Item { App(usize), Setting(usize), File(Found) }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look { Everything, Apps, Documents, Pictures, Videos, Folders, Settings, Desktop, Downloads, Pc }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot { Row(usize), Look(Look), List, Icons, Open, Reveal, Close }

const LOOKS: [(Look, &str, &str); 10] = [
    (Look::Everything, "Everything", "\u{E8A9}"), (Look::Apps, "Apps", "\u{E71D}"), (Look::Documents, "Documents", "\u{E8A5}"), (Look::Pictures, "Pictures", "\u{E8B9}"), (Look::Videos, "Videos", "\u{E714}"), (Look::Folders, "Folders", "\u{E8B7}"), (Look::Settings, "Settings", "\u{E713}"),
    (Look::Desktop, "Desktop", "\u{E8FC}"), (Look::Downloads, "Downloads", "\u{E896}"), (Look::Pc, "This PC", "\u{E977}"),
];

/// Room for the shadow.
const M: f32 = 26.0;
const TOP: f32 = 62.0;
const FOOT: f32 = 34.0;
const SIDE: f32 = 178.0;
const PEEK: f32 = 232.0;
const HEAD: f32 = 34.0;
const ROW: f32 = 36.0;
const BLUE: Color = Color(23, 105, 184, 1.0);
/// Windows' own red for a close button.
const CLOSE: Color = Color(196, 43, 28, 1.0);

pub struct Find {
    pub glass: Glass,
    veil: Veil,
    /// What the backdrop was made for: dark, moving.
    made: (bool, bool),
    screen: Screen,
    pub open: bool,
    show: Spring,
    edit: Edit,
    half: u16,
    blink: Instant,
    /// Which half of its blinking the caret was last drawn in.
    half_drawn: u128,
    look: Look,
    icons: bool,
    ask: Sender<(u64, Query)>,
    asked: u64,
    /// The files in the list answer an older question.
    waiting: bool,
    /// Enter was pressed before the answer came: open the first when it does.
    then: Option<Spot>,
    rows: Vec<Item>,
    files: Vec<Found>,
    total: usize,
    sel: usize,
    scroll: Spring,
    rail: Rail,
    hover: Option<Spot>,
    /// The contents as a picture, while the window changes size.
    held: Option<ID2D1Bitmap1>,
    /// Names broken into lines, for the names on screen.
    /// Said at the foot until something else happens.
    said: &'static str,
    lines: RefCell<HashMap<(String, u32, bool), Vec<String>>>,
    pub dirty: bool,
}

impl Find {
    pub fn new(st: &State, screen: Screen, ask: Sender<(u64, Query)>) -> Result<Self> {
        let r = screen.all;
        let veil = Veil::new(&st.g, POP, (r.left, r.top), (r.right - r.left, r.bottom - r.top), st.theme.dark, st.look.motion)?;
        let (at, size) = Self::spot(&screen);
        let glass = Glass::new(&st.g, POP, w!("Search"), at, size, screen.scale, WINDOW_EX_STYLE(0))?;
        let f = Self { glass, veil, made: (st.theme.dark, st.look.motion), screen, open: false, show: Spring::new(0.0, 7.0, 0.95), edit: Edit::default(), half: 0, blink: Instant::now(), half_drawn: 0, look: Look::Everything, icons: false, ask, asked: 0, waiting: false, then: None, rows: vec![], files: vec![], total: 0, sel: 0, scroll: Spring::new(0.0, 3.4, 0.98), rail: Rail::default(), hover: None, held: None, said: "", lines: Default::default(), dirty: false };
        super::solid(f.glass.hwnd, f.glass.scale, Some(&[f.panel()]));
        Ok(f)
    }
    fn spot(s: &Screen) -> ((i32, i32), (f32, f32)) {
        let k = s.scale;
        let (sw, sh) = ((s.all.right - s.all.left) as f32 / k, (s.all.bottom - s.all.top) as f32 / k);
        let (w, h) = ((sw * 0.9).min(990.0).round(), (sh * 0.82).min(616.0).round());
        let (x, y) = ((sw - w) / 2.0 - M, (sh / 2.0 - 20.0 - h / 2.0).max(8.0) - M);
        ((s.all.left + (x * k).round() as i32, s.all.top + (y * k).round() as i32), (w + 2.0 * M, h + 2.0 * M))
    }
    /// Whether this one still suits the screen and colours.
    pub fn fits(&self, st: &State, s: Screen) -> bool { self.made == (st.theme.dark, st.look.motion) && self.screen == s }
    pub fn id(&self) -> isize { self.glass.hwnd.0 as isize }
    pub fn veil_id(&self) -> isize { self.veil.hwnd.0 as isize }
    pub fn screen(&self) -> Screen { self.screen }

    fn panel(&self) -> Rect { Rect::new(M, M, self.glass.w - 2.0 * M, self.glass.h - 2.0 * M) }
    fn middle(&self) -> Rect { let p = self.panel(); Rect::new(p.x + SIDE, p.y + TOP, p.w - SIDE - PEEK, p.h - TOP - FOOT) }
    /// The scrolling part.
    fn list(&self) -> Rect { let m = self.middle(); if self.icons { m } else { Rect::new(m.x, m.y + HEAD, m.w, m.h - HEAD) } }
    fn field(&self) -> Rect { let p = self.panel(); Rect::new(p.x + 55.0, p.y, p.w - 55.0 - 146.0, TOP) }
    fn close(&self) -> Rect { let p = self.panel(); Rect::new(p.x + p.w - 16.0 - 30.0, p.y + (TOP - 30.0) / 2.0, 30.0, 30.0) }
    fn views(&self) -> [Rect; 2] { let p = self.panel(); [0.0, 32.0].map(|x| Rect::new(p.x + p.w - 62.0 - 66.0 + x, p.y + (TOP - 26.0) / 2.0, 32.0, 26.0)) }
    fn side(&self) -> Vec<(usize, Rect)> {
        let p = self.panel();
        let y = p.y + TOP + 10.0;
        (0..LOOKS.len()).map(|i| (i, Rect::new(p.x + 8.0, y + 26.0 + 30.0 * i as f32 + if i >= 7 { 32.0 } else { 0.0 }, SIDE - 16.0, 30.0))).collect()
    }
    fn peek(&self) -> Rect { let p = self.panel(); Rect::new(p.x + p.w - PEEK, p.y + TOP, PEEK, p.h - TOP - FOOT) }
    fn buttons(&self) -> [Rect; 2] {
        let p = self.peek();
        let two = matches!(self.rows.get(self.sel), Some(Item::File(_)));
        let y = p.y + p.h - 14.0 - 34.0;
        [Rect::new(p.x + 16.0, y - if two { 41.0 } else { 0.0 }, p.w - 32.0, 34.0), if two { Rect::new(p.x + 16.0, y, p.w - 32.0, 34.0) } else { Rect::default() }]
    }
    fn columns(&self) -> usize { if self.icons { ((self.list().w - 20.0) / 104.0).max(1.0) as usize } else { 1 } }
    /// Where a row is within the list, before scrolling.
    fn place(&self, i: usize) -> Rect {
        let l = self.list();
        if self.icons {
            let n = self.columns();
            let w = (l.w - 20.0) / n as f32;
            Rect::new(l.x + 10.0 + w * (i % n) as f32, l.y + 10.0 + 108.0 * (i / n) as f32, w, 106.0)
        } else { Rect::new(l.x + 8.0, l.y + 2.0 + ROW * i as f32, l.w - 16.0, ROW) }
    }
    fn long(&self) -> f32 { if self.rows.is_empty() { 0.0 } else { let r = self.place(self.rows.len() - 1); r.y + r.h + 8.0 - self.list().y } }

    pub fn show(&mut self, st: &State, text: &str) -> Result<()> {
        self.open = true;
        self.edit.clear();
        self.edit.insert(text);
        self.look = Look::Everything;
        (self.hover, self.then, self.sel, self.said) = (None, None, 0, "");
        self.scroll.snap(0.0);
        self.files.clear();
        self.total = 0;
        self.question(st);
        self.show.target = 1.0;
        self.show.pos = self.show.pos.max(0.4);
        if !st.look.motion { self.show.snap(1.0) }
        self.veil.show(true)?;
        self.draw(st, 0.0)?;
        self.glass.show(true);
        Ok(())
    }
    pub fn hide(&mut self) {
        if !self.open { return }
        self.open = false;
        self.then = None;
        self.rail.let_go();
        self.show.target = 0.0;
        self.held = None;
        self.dirty = true;
        let _ = self.veil.show(false);
    }

    /// Asks for what the box and the side list say.
    fn question(&mut self, st: &State) {
        let text = self.edit.text().trim().to_string();
        let mut q = Query { text: text.clone(), ..Default::default() };
        match self.look {
            Look::Apps | Look::Settings => { self.waiting = false; self.files.clear(); self.asked += 1; self.fill(st); return }
            Look::Documents => q.only = Only::Documents,
            Look::Pictures => q.only = Only::Pictures,
            Look::Videos => q.only = Only::Videos,
            Look::Folders => q.only = Only::Folders,
            Look::Desktop => q.within = files::desktop(),
            Look::Downloads => q.within = files::downloads(),
            Look::Pc if text.is_empty() => { self.waiting = false; self.asked += 1; self.files = files::roots(); self.total = self.files.len(); self.fill(st); return }
            Look::Everything | Look::Pc => {}
        }
        self.asked += 1;
        self.waiting = self.ask.send((self.asked, q)).is_ok();
        // apps are known at once; the files come a moment later, and until then the old ones stay
        if self.rows.is_empty() { self.fill(st) }
    }
    /// Files have been found. Returns something to do when Enter was waiting for them.
    pub fn hits(&mut self, h: Hits, st: &State) -> Option<Act> {
        if h.id != self.asked { return None }
        let more = !self.waiting;
        self.waiting = false;
        (self.files, self.total) = (h.list, h.total);
        let (sel, y) = (self.sel, self.scroll.target);
        self.fill(st);
        // the longer answer to the same question leaves the selection where it was
        if more { self.sel = sel.min(self.rows.len().saturating_sub(1)); self.scroll_to(y, true) }
        self.then.take().and_then(|s| self.run(s, st))
    }
    fn fill(&mut self, st: &State) {
        let q = self.edit.text();
        let q = q.trim();
        let mut v = vec![];
        let apps = |n: usize| if q.is_empty() { let mut a: Vec<usize> = (0..st.apps.len()).collect(); a.sort_by_cached_key(|i| st.apps[*i].name.to_lowercase()); a } else { st.search(q, n) };
        let sets = |n: usize| if q.is_empty() { (0..SETTINGS.len()).collect() } else { search::find(&SETTINGS, |s| s.0, q, n) };
        match self.look {
            Look::Apps => v.extend(apps(200).into_iter().map(Item::App)),
            Look::Settings => v.extend(sets(SETTINGS.len()).into_iter().map(Item::Setting)),
            Look::Everything if !q.is_empty() => { v.extend(apps(5).into_iter().map(Item::App)); v.extend(sets(2).into_iter().map(Item::Setting)) }
            _ => {}
        }
        v.extend(self.files.iter().cloned().map(Item::File));
        self.rows = v;
        self.sel = 0;
        self.scroll.snap(0.0);
        self.lines.borrow_mut().clear();
        self.touch();
    }
    pub fn touch(&mut self) { if self.open { self.held = None; self.dirty = true } }
    fn scroll_to(&mut self, y: f32, now: bool) { let y = y.clamp(0.0, (self.long() - self.list().h).max(0.0)); if now { self.scroll.snap(y) } else { self.scroll.target = y } }
    fn go(&mut self, l: Look, st: &State) { if l != self.look { self.look = l; self.rows.clear(); self.files.clear(); self.total = 0; self.question(st) } }

    fn picture(&self, i: &Item, st: &State) -> Option<ID2D1Bitmap1> {
        match i {
            Item::App(a) => { let a = st.apps.get(*a)?; st.images.get(&a.id, &a.path, 0) }
            Item::Setting(_) => st.images.get(&st.app_named(&["Settings"])?.id, "", 0),
            Item::File(f) => { let (key, path) = icon_of(f); st.images.get(&key, &path, 0) }
        }
    }
    fn wrap(&self, g: &Gfx, s: &str, size: f32, bold: bool, w: f32, most: usize) -> Vec<String> {
        let key = (s.to_string(), (w * 8.0) as u32 * 100 + size as u32, bold);
        if let Some(v) = self.lines.borrow().get(&key) { return v.clone() }
        let v = break_up(s, w, most, |s| g.measure(s, size, bold));
        self.lines.borrow_mut().insert(key, v.clone());
        v
    }

    pub fn draw(&mut self, st: &State, dt: f32) -> Result<bool> {
        self.half_drawn = self.blink.elapsed().as_millis() / 530;
        if !st.look.motion { let x = self.show.target; self.show.snap(x); let y = self.scroll.target; self.scroll.snap(y) }
        let moving = self.show.step(dt) | self.scroll.step(dt);
        let k = self.show.pos.clamp(0.0, 1.0);
        if !self.open && (k < 0.01 || !moving) {
            self.glass.show(false);
            self.veil.gone();
            self.held = None;
            (self.rows, self.files) = (vec![], vec![]);
            st.images.tidy();
            self.dirty = false;
            return Ok(false);
        }
        let size = if st.look.motion { 0.965 + 0.035 * k } else { 1.0 };
        let p = self.panel();
        let (mx, my) = p.mid();
        let pane = Shape::new(Rect::new(mx - p.w / 2.0 * size, my - p.h / 2.0 * size, p.w * size, p.h * size), 20.0, k);
        self.glass.panes(&st.g, &[pane])?;
        let sizing = k < 0.999;
        if sizing { if self.held.is_none() { self.held = Some(self.glass.hold(&st.g, |d| self.contents(d, st))?) } } else { self.held = None }
        let t = &st.theme;
        self.glass.draw(&st.g, |d| {
            d.shadow(pane, 22.0, 0.17);
            d.skin(pane, t);
            match &self.held { Some(b) => d.held(b, (self.glass.w, self.glass.h), (mx, my), (size, size), (0.0, 0.0), k), None => self.contents(d, st) }
        })?;
        self.dirty = moving;
        Ok(moving)
    }

    fn contents(&self, d: &Pen, st: &State) {
        let t = &st.theme;
        let p = self.panel();
        let q = self.edit.text();
        let words = fold(q.trim());
        let line = |r: Rect| d.fill(r, 0.0, t.line);
        // the box
        d.icon("\u{E721}", Rect::new(p.x + 20.0, p.y, 21.0, TOP), 21.0, t.dim);
        let f = self.field();
        let cx = d.g.measure(&self.edit.before(), 22.0, false);
        let push = (cx - f.w + 4.0).max(0.0);
        d.clipped(f, || {
            if q.is_empty() { d.text("Search this PC", f, 22.0, false, t.dim, Align::Left) }
            if self.edit.all && !q.is_empty() { d.fill(Rect::new(f.x - push, f.y + 15.0, d.g.measure(&q, 22.0, false), 32.0), 4.0, t.accent.fade(0.45)) }
            d.text(&q, Rect::new(f.x - push, f.y, 8000.0, f.h), 22.0, false, t.ink, Align::Left);
            if self.open && self.blink.elapsed().as_millis() % 1060 < 530 { d.fill(Rect::new(f.x + cx - push, f.y + 18.0, 2.0, 26.0), 1.0, t.accent) }
        });
        let v = self.views();
        d.fill(Rect::new(v[0].x, v[0].y, 64.0, 26.0).grow(2.0), 8.0, t.sheet);
        for (r, glyph, on, s) in [(v[0], "\u{E8FD}", !self.icons, Spot::List), (v[1], "\u{F0E2}", self.icons, Spot::Icons)] {
            if on || self.hover == Some(s) { d.fill(r, 6.0, t.hover.fade(if on { 1.0 } else { 0.5 })) }
            d.icon(glyph, r, 14.0, t.ink);
        }
        let c = self.close();
        if self.hover == Some(Spot::Close) { d.fill(c, 9.0, CLOSE) }
        d.icon("\u{E8BB}", c, 12.0, if self.hover == Some(Spot::Close) { Color(255, 255, 255, 1.0) } else { t.ink });
        line(Rect::new(p.x, p.y + TOP - 1.0, p.w, 1.0));
        // where to look
        let (y, h) = (p.y + TOP, p.h - TOP - FOOT);
        d.fill(Rect::new(p.x + 1.0, y, SIDE - 1.0, h), 0.0, t.sheet);
        line(Rect::new(p.x + SIDE - 1.0, y, 1.0, h));
        let side = self.side();
        for (s, i) in [("Look in", 0), ("Places", 7)] { d.text(s, Rect::new(side[i].1.x + 10.0, side[i].1.y - 26.0, 120.0, 24.0), 11.5, true, t.dim, Align::Left) }
        for (i, r) in &side {
            if r.y + r.h > y + h { continue }
            let (l, name, glyph) = LOOKS[*i];
            let on = l == self.look;
            if on { d.fill(*r, 7.0, t.hover) } else if self.hover == Some(Spot::Look(l)) { d.fill(*r, 7.0, t.sheet) }
            d.icon(glyph, Rect::new(r.x + 10.0, r.y, 16.0, r.h), 15.0, t.accent);
            d.text(name, Rect::new(r.x + 36.0, r.y, r.w - 40.0, r.h), 13.0, on, t.ink, Align::Left);
        }
        // the list
        let m = self.middle();
        let l = self.list();
        let scroll = self.scroll.pos.round();
        if !self.icons {
            let r = Rect::new(m.x + 8.0, m.y, m.w - 16.0, 30.0);
            let (name, place, day) = cells(r);
            d.text("Name", Rect { x: r.x + 10.0, w: name.x + name.w - r.x - 10.0, ..name }, 12.0, false, t.dim, Align::Left);
            d.text("Where", place, 12.0, false, t.dim, Align::Left);
            d.text("Changed", day, 12.0, false, t.dim, Align::Right);
            line(Rect::new(r.x, r.y + r.h, r.w, 1.0));
        }
        let today = now();
        d.clipped(l, || {
            for (i, x) in self.rows.iter().enumerate() {
                let r = self.place(i);
                let r = Rect { y: r.y - scroll, ..r };
                if r.y > l.y + l.h || r.y + r.h < l.y { continue }
                let on = i == self.sel;
                let ink = if on { Color(255, 255, 255, 1.0) } else { t.ink };
                if on { d.fill(r, 7.0, if t.dark { BLUE } else { t.accent }) }
                else if self.hover == Some(Spot::Row(i)) { d.fill(r, 7.0, t.sheet.fade(1.3)) }
                else if i % 2 == 1 && !self.icons { d.fill(r, 7.0, t.sheet.fade(0.5)) }
                let (name, place, time) = words_of(x, st);
                let pic = |r: Rect| match self.picture(x, st) { Some(b) => d.image(&b, r, 1.0), None => d.fill(r.grow(-r.w * 0.12), 4.0, t.line) };
                if self.icons {
                    pic(Rect::new(r.x + (r.w - 46.0) / 2.0, r.y + 10.0, 46.0, 46.0));
                    for (n, s) in self.wrap(d.g, &name, 12.0, false, r.w - 12.0, 2).iter().enumerate() { d.text(s, Rect::new(r.x + 4.0, r.y + 62.0 + 16.0 * n as f32, r.w - 8.0, 18.0), 12.0, false, ink, Align::Center) }
                } else {
                    let (n, w, c) = cells(r);
                    pic(Rect::new(r.x + 10.0, r.y + (r.h - 22.0) / 2.0, 22.0, 22.0));
                    marked(d, &name, &words, n, ink);
                    let dim = if on { ink } else { t.dim };
                    d.text(&place, w, 12.0, false, dim, Align::Left);
                    d.text(&status::day(time, today), c, 12.0, false, dim, Align::Right);
                }
            }
        });
        if self.rows.is_empty() && !self.waiting {
            let s = if files::LISTING.load(Relaxed) { "Nothing yet. Your files are still being listed." } else if q.trim().is_empty() { "Nothing here." } else if self.look == Look::Everything { "Nothing matches. Check the spelling." } else { "Nothing matches. Check the spelling, or choose Everything." };
            d.text(s, Rect::new(l.x + 12.0, l.y + 14.0, l.w - 24.0, 40.0), 13.0, false, t.dim, Align::Center);
        }
        self.rail.draw(d, t, l, self.long(), scroll);
        self.about(d, st);
        // the foot
        line(Rect::new(p.x, p.y + p.h - FOOT, p.w, 1.0));
        let r = Rect::new(p.x + 18.0, p.y + p.h - FOOT, p.w - 36.0, FOOT);
        let n = self.total + self.rows.len() - self.files.len().min(self.rows.len());
        let mut s = if !q.trim().is_empty() { format!("{} found", thousands(n)) } else if self.look == Look::Everything { "Recent files".into() } else { format!("{} item{}", thousands(n), if n == 1 { "" } else { "s" }) };
        if files::LISTING.load(Relaxed) { s.push_str(". Still listing your files, which happens once") }
        if !self.said.is_empty() { s = self.said.into() }
        d.text(&s, r, 12.0, false, t.dim, Align::Left);
        d.text("Enter opens, Ctrl+Enter shows in folder, Esc closes", r, 12.0, false, t.dim, Align::Right);
    }

    /// The selected thing, larger, on the right.
    fn about(&self, d: &Pen, st: &State) {
        let t = &st.theme;
        let p = self.peek();
        d.fill(Rect::new(p.x, p.y, 1.0, p.h), 0.0, t.line);
        let Some(x) = self.rows.get(self.sel) else { return };
        let r = Rect::new(p.x + (p.w - 88.0) / 2.0, p.y + 28.0, 88.0, 88.0);
        let large = match x {
            Item::App(a) => st.apps.get(*a).and_then(|a| st.images.large(&a.id, false)),
            Item::Setting(_) => st.app_named(&["Settings"]).and_then(|a| st.images.large(&a.id, false)),
            // a program's own icon may be a small one, a picture never comes in a frame
            Item::File(f) => st.images.large(&f.path, !f.dir && !f.away && !f.name.to_lowercase().ends_with(".exe")),
        };
        if let Some(b) = large.or_else(|| self.picture(x, st)) {
            // photos keep their shape
            let s = unsafe { b.GetSize() };
            let k = (r.w / s.width.max(1.0)).min(r.h / s.height.max(1.0));
            let (w, h) = (s.width * k, s.height * k);
            d.picture(&b, Rect::new(r.x + (r.w - w) / 2.0, r.y + (r.h - h) / 2.0, w, h), if (w - h).abs() > 1.0 { 5.0 } else { 0.0 });
        }
        let (name, _, _) = words_of(x, st);
        let mut y = r.y + r.h + 14.0;
        for s in self.wrap(d.g, &name, 14.0, true, p.w - 34.0, 4) { d.text(&s, Rect::new(p.x + 14.0, y, p.w - 28.0, 20.0), 14.0, true, t.ink, Align::Center); y += 19.0 }
        let kind = match x { Item::App(_) => "App", Item::Setting(_) => "Windows setting", Item::File(f) if f.time == 0 && f.path.len() == 3 => "Drive", Item::File(f) if f.dir => "Folder", _ => "File" };
        d.text(if matches!(x, Item::Setting(0)) { "Bubble Bar setting" } else { kind }, Rect::new(p.x + 14.0, y + 2.0, p.w - 28.0, 18.0), 12.0, false, t.dim, Align::Center);
        y += 34.0;
        let bottom = self.buttons()[0].y - 8.0;
        if let Item::File(f) = x {
            let mut v = vec![("Where", f.place.clone())];
            if !f.dir { v.push(("Size", bytes(f.size))) }
            if f.time > 0 { v.push(("Changed", status::when(f.time, now()))) }
            for (a, b) in v {
                if y + 18.0 > bottom { break }
                d.text(a, Rect::new(p.x + 16.0, y, 60.0, 18.0), 12.0, false, t.dim, Align::Left);
                d.text(&b, Rect::new(p.x + 78.0, y, p.w - 94.0, 18.0), 12.0, false, t.ink, Align::Right);
                y += 21.0;
            }
        }
        let b = self.buttons();
        for (r, s, spot) in [(b[0], "Open", Spot::Open), (b[1], "Show in folder", Spot::Reveal)] {
            if r.w == 0.0 { continue }
            let lit = self.hover == Some(spot);
            let first = spot == Spot::Open;
            d.fill(r, 17.0, if first { BLUE } else { t.hover });
            if lit { d.fill(r, 17.0, Color(255, 255, 255, 0.10)) }
            d.text(s, r, 13.0, false, if first { Color(255, 255, 255, 1.0) } else { t.ink }, Align::Center);
        }
    }

    pub fn blinked(&self) -> bool { self.open && self.blink.elapsed().as_millis() / 530 != self.half_drawn }
    pub fn next_blink(&self) -> u32 { 530 - (self.blink.elapsed().as_millis() % 530) as u32 }

    fn at(&self, x: f32, y: f32) -> Option<Spot> {
        if self.close().has(x, y) { return Some(Spot::Close) }
        let v = self.views();
        if v[0].has(x, y) { return Some(Spot::List) }
        if v[1].has(x, y) { return Some(Spot::Icons) }
        let b = self.buttons();
        if !self.rows.is_empty() { if b[0].has(x, y) { return Some(Spot::Open) }
            if b[1].has(x, y) { return Some(Spot::Reveal) } }
        if rail::over(self.list(), self.long(), x, y) { return None }
        if self.list().has(x, y) { return (0..self.rows.len()).find(|i| self.place(*i).has(x, y + self.scroll.pos)).map(Spot::Row) }
        let m = self.middle();
        self.side().into_iter().find(|(_, r)| r.has(x, y) && r.y + r.h <= m.y + m.h).map(|(i, _)| Spot::Look(LOOKS[i].0))
    }

    pub fn event(&mut self, e: &Ev, st: &State) -> Option<Act> {
        if !self.open { return None }
        let (x, y) = e.at(self.glass.scale);
        let lit = self.rail.lit();
        match self.rail.event(e, (x, y), self.list(), self.long(), self.scroll.pos) {
            Pull::To(y, now) => { self.scroll_to(y, now); self.hover = None; self.touch(); return None }
            Pull::Kept => { self.hover = None; self.touch(); return None }
            Pull::No => if lit != self.rail.lit() { self.touch() },
        }
        match e.msg {
            WM_MOUSEMOVE => { let h = self.at(x, y); if h != self.hover { self.hover = h; self.touch() } None }
            WM_MOUSELEAVE => { self.hover = None; self.touch(); None }
            WM_LBUTTONDOWN => {
                match self.at(x, y) {
                    Some(Spot::Row(i)) => (self.sel, self.said) = (i, ""),
                    Some(Spot::List) => self.view(false),
                    Some(Spot::Icons) => self.view(true),
                    Some(Spot::Look(l)) => self.go(l, st),
                    _ => if self.field().has(x, y) { self.edit.all = false }
                }
                self.touch();
                None
            }
            WM_LBUTTONDBLCLK => match self.at(x, y) { Some(Spot::Row(_)) => self.run(Spot::Open, st), None if self.field().has(x, y) => { self.edit.all = true; self.touch(); None } _ => None },
            WM_LBUTTONUP => match self.at(x, y) { Some(s @ (Spot::Open | Spot::Reveal)) => self.run(s, st), Some(Spot::Close) => Some(Act::CloseMenu), _ => None },
            WM_RBUTTONUP => match self.at(x, y) {
                Some(Spot::Row(i)) => { self.sel = i; self.touch(); self.options((x, y), st) }
                None if self.field().has(x, y) => {
                    let mut v = vec![Entry::new("Paste", "\u{E77F}", Act::Field(Field::Paste))];
                    if !self.edit.is_empty() { v.extend([Entry::new("Copy", "\u{E8C8}", Act::Field(Field::Copy)), Entry::new("Select all", "\u{E8B3}", Act::Field(Field::All)), Entry::new("Clear", "\u{E894}", Act::Field(Field::Clear))]) }
                    Some(Act::MenuAt(v, self.on_screen((x, y))))
                }
                _ => None,
            },
            WM_MOUSEWHEEL => { let y = self.scroll.target - (e.w >> 16) as i16 as f32 / 120.0 * 108.0; self.scroll_to(y, false); self.hover = None; self.touch(); None }
            WM_CHAR => {
                if e.w < 32 || e.w == 127 { return None }
                let c = e.w as u16;
                if (0xD800..0xDC00).contains(&c) { self.half = c; return None }
                let both = [std::mem::take(&mut self.half), c];
                self.edit.insert(&String::from_utf16_lossy(if both[0] != 0 { &both } else { &both[1..] }));
                self.typed(st);
                None
            }
            WM_KEYDOWN => self.key(VIRTUAL_KEY(e.w as u16), st),
            _ => None,
        }
    }
    fn view(&mut self, icons: bool) { self.icons = icons; self.scroll.snap(0.0); self.keep_in_view(true) }
    /// From our own place in the window to units from the screen's top left.
    fn on_screen(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let (mut r, k, s) = (RECT::default(), self.glass.scale, self.screen.all);
        unsafe { let _ = GetWindowRect(self.glass.hwnd, &mut r); }
        ((r.left - s.left) as f32 / k + x, (r.top - s.top) as f32 / k + y)
    }
    /// What can be done with the selected thing.
    fn options(&self, at: (f32, f32), st: &State) -> Option<Act> {
        let v = match self.rows.get(self.sel)? {
            Item::App(a) => return Some(Act::AppMenu(st.apps.get(*a)?.id.clone(), true)),
            Item::Setting(_) => vec![Entry::new("Open", "\u{E8A7}", self.run(Spot::Open, st)?)],
            Item::File(f) => {
                let to = |w: FileDo| Act::File(w, f.path.clone());
                let drive = f.path.len() <= 3;
                let mut v = vec![Entry::new("Open", "\u{E8A7}", Act::Open(f.path.clone()))];
                if !f.dir { v.push(Entry::new("Open with…", "\u{E7AC}", to(FileDo::With))) }
                if !drive { v.push(Entry::new("Show in folder", "\u{E838}", Act::Reveal(f.path.clone()))) }
                v.push(Entry::Line);
                if !drive { v.push(Entry::new("Copy", "\u{E8C8}", to(FileDo::Copy))) }
                v.push(Entry::new("Copy path", "\u{E71B}", to(FileDo::CopyPath)));
                v.push(Entry::Line);
                if !drive { v.push(Entry::new("Move to Recycle Bin", "\u{E74D}", to(FileDo::Bin))) }
                v.push(Entry::new("Properties", "\u{E946}", to(FileDo::Properties)));
                v
            }
        };
        Some(Act::MenuAt(v, self.on_screen(at)))
    }
    pub fn say(&mut self, s: &'static str) { self.said = s; self.touch() }
    /// The search box's own menu.
    pub fn edit(&mut self, f: Field, st: &State) {
        match f {
            Field::Paste => if let Some(t) = clipboard() { self.edit.insert(t.lines().next().unwrap_or("")); self.typed(st) },
            Field::Copy => if !self.edit.is_empty() { files::copy_text(&self.edit.text()); self.say("Copied") },
            Field::All => { self.edit.all = true; self.touch() }
            Field::Clear => { self.edit.clear(); self.typed(st) }
        }
    }
    fn typed(&mut self, st: &State) { self.said = ""; self.blink = Instant::now(); self.then = None; self.question(st); self.touch(); self.place_ime() }
    /// Puts the Chinese input window next to the caret.
    fn place_ime(&self) {
        let (f, k) = (self.field(), self.glass.scale);
        unsafe {
            let i = ImmGetContext(self.glass.hwnd);
            if i.is_invalid() { return }
            let c = COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: POINT { x: (f.x * k) as i32, y: ((f.y + 16.0) * k) as i32 }, ..Default::default() };
            let _ = ImmSetCompositionWindow(i, &c);
            let _ = ImmReleaseContext(self.glass.hwnd, i);
        }
    }

    fn key(&mut self, k: VIRTUAL_KEY, st: &State) -> Option<Act> {
        let down = |v: VIRTUAL_KEY| unsafe { GetKeyState(v.0 as i32) } < 0;
        let (ctrl, shift) = (down(VK_CONTROL), down(VK_SHIFT));
        self.touch();
        self.blink = Instant::now();
        let page = ((self.list().h / if self.icons { 108.0 } else { ROW }) as isize - 1).max(1);
        let n = self.columns() as isize;
        match k {
            VK_ESCAPE => return Some(Act::CloseMenu),
            VK_RETURN => {
                let s = if ctrl { Spot::Reveal } else { Spot::Open };
                if self.waiting { self.then = Some(s); return None }
                if shift && ctrl && let Some(Item::App(a)) = self.rows.get(self.sel) { return Some(Act::OpenAdmin(st.apps.get(*a)?.id.clone())) }
                return self.run(s, st);
            }
            VK_DOWN => self.step(n), VK_UP => self.step(-n),
            VK_NEXT => self.step(n * page), VK_PRIOR => self.step(-n * page),
            VK_RIGHT if self.icons => self.step(1), VK_LEFT if self.icons => self.step(-1),
            VK_TAB => {
                let i = LOOKS.iter().position(|l| l.0 == self.look).unwrap_or(0) + if shift { LOOKS.len() - 1 } else { 1 };
                self.go(LOOKS[i % LOOKS.len()].0, st);
            }
            VK_LEFT => self.edit.left(ctrl), VK_RIGHT => self.edit.right(ctrl),
            VK_HOME => self.edit.home(), VK_END => self.edit.end(),
            VK_BACK => if !self.edit.is_empty() { self.edit.back(ctrl); self.typed(st) },
            VK_DELETE => if !self.edit.is_empty() { self.edit.delete(); self.typed(st) },
            VK_A if ctrl => self.edit.all = true,
            VK_V if ctrl => self.edit(Field::Paste, st),
            VK_C if ctrl && self.edit.all => self.edit(Field::Copy, st),
            VK_C if ctrl => if let Some(Item::File(f)) = self.rows.get(self.sel) { return Some(Act::File(FileDo::Copy, f.path.clone())) },
            // the menu key, or its shortcut
            VK_APPS => return self.beside(st),
            VK_F10 if shift => return self.beside(st),
            _ => {}
        }
        None
    }
    fn beside(&self, st: &State) -> Option<Act> { let r = self.place(self.sel); self.options((r.x + 40.0, r.y + r.h - self.scroll.pos), st) }
    fn step(&mut self, by: isize) {
        self.said = "";
        let n = self.rows.len() as isize;
        if n == 0 { return }
        let to = self.sel as isize + by;
        // whole rows stay in their column at either end
        if by.abs() > 1 && self.icons && !(0..n).contains(&to) { return }
        self.sel = to.clamp(0, n - 1) as usize;
        self.keep_in_view(false);
    }
    fn keep_in_view(&mut self, now: bool) {
        if self.rows.is_empty() { return }
        let (r, l, y) = (self.place(self.sel), self.list(), self.scroll.target);
        let top = r.y - l.y;
        self.scroll_to(if top - 6.0 < y { top - 6.0 } else if top + r.h + 6.0 > y + l.h { top + r.h + 6.0 - l.h } else { y }, now);
    }

    fn run(&self, s: Spot, st: &State) -> Option<Act> {
        Some(match (self.rows.get(self.sel)?, s) {
            (Item::App(a), _) => Act::Open(st.apps.get(*a)?.id.clone()),
            (Item::Setting(0), _) => Act::Custom,
            (Item::Setting(i), _) => Act::Open(format!("ms-settings:{}", SETTINGS[*i].1)),
            (Item::File(f), Spot::Reveal) => Act::Reveal(f.path.clone()),
            (Item::File(f), _) => Act::Open(f.path.clone()),
        })
    }
}

/// Name, where and when, of a 36 px row.
fn cells(r: Rect) -> (Rect, Rect, Rect) {
    let day = Rect::new(r.x + r.w - 10.0 - 64.0, r.y, 64.0, r.h);
    let place = Rect::new(day.x - 12.0 - 92.0, r.y, 92.0, r.h);
    let x = r.x + 10.0 + 22.0 + 11.0;
    (Rect::new(x, r.y, place.x - 12.0 - x, r.h), place, day)
}
fn words_of(x: &Item, st: &State) -> (String, String, i64) {
    match x {
        Item::App(a) => (st.apps.get(*a).map(|a| a.name.clone()).unwrap_or_default(), "App".into(), 0),
        Item::Setting(i) => (SETTINGS[*i].0.into(), "Settings".into(), 0),
        Item::File(f) => (f.name.clone(), f.place.clone(), f.time),
    }
}
/// Which picture to ask for, and a file to take it from. Files of one kind share theirs.
fn icon_of(f: &Found) -> (String, String) {
    if f.path.len() == 3 { return (f.path.clone(), String::new()) }
    if f.dir { return ("::{folder}".into(), std::env::var("PUBLIC").unwrap_or("C:\\".into())) }
    let end = f.name.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default();
    if matches!(end.as_str(), "exe" | "lnk" | "ico" | "url" | "scr" | "cpl" | "appref-ms") { (format!("file:{}", f.path), String::new()) } else { (format!("ext:{end}"), f.path.clone()) }
}
/// A name with the part that was typed in bold.
fn marked(d: &Pen, name: &str, words: &str, r: Rect, c: Color) {
    let plain = || d.text(name, r, 13.0, false, c, Align::Left);
    if words.is_empty() { return plain() }
    let Some((a, b)) = matched(name, words) else { return plain() };
    let (one, two, three) = (&name[..a], &name[a..b], &name[b..]);
    let (w1, w2) = (d.g.measure(one, 13.0, false), d.g.measure(two, 13.0, true));
    // when the bold part would be cut off, plain text with dots says more
    if w1 + w2 > r.w { return plain() }
    d.text(one, Rect::new(r.x, r.y, w1 + 2.0, r.h), 13.0, false, c, Align::Left);
    d.text(two, Rect::new(r.x + w1, r.y, w2 + 2.0, r.h), 13.0, true, c, Align::Left);
    d.text(three, Rect::new(r.x + w1 + w2, r.y, r.w - w1 - w2, r.h), 13.0, false, c, Align::Left);
}
/// Where the words, or else the first of them, are in a name, in bytes.
fn matched(name: &str, words: &str) -> Option<(usize, usize)> {
    let low = fold(name);
    let find = |w: &str| low.find(w).map(|i| (low[..i].chars().count(), w.chars().count()));
    let (from, n) = find(words).or_else(|| words.split_whitespace().next().and_then(find))?;
    // folding keeps the number of characters but not of bytes
    let byte = |c: usize| name.char_indices().nth(c).map_or(name.len(), |x| x.0);
    Some((byte(from), byte(from + n)))
}
/// Breaks a name into lines, after a space or dash when there is one near the end. The last line takes the rest.
fn break_up(s: &str, w: f32, most: usize, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut c: Vec<char> = s.chars().collect();
    let mut v = vec![];
    while !c.is_empty() {
        let all: String = c.iter().collect();
        let wide = measure(&all);
        if v.len() + 1 >= most || wide <= w { v.push(all); break }
        let mut n = ((w / wide * c.len() as f32) as usize).clamp(1, c.len());
        while n > 1 && measure(&c[..n].iter().collect::<String>()) > w { n -= 1 }
        while n < c.len() && measure(&c[..n + 1].iter().collect::<String>()) <= w { n += 1 }
        if let Some(i) = c[..n].iter().rposition(|x| matches!(x, ' ' | '-' | '_')) && i * 2 > n { n = i + 1 }
        v.push(c.drain(..n).collect::<String>().trim().to_string());
    }
    v
}
fn thousands(n: usize) -> String {
    let s = n.to_string();
    s.char_indices().fold(String::new(), |mut o, (i, c)| { if i > 0 && (s.len() - i).is_multiple_of(3) { o.push(',') } o.push(c); o })
}
fn bytes(n: u64) -> String {
    let k = n as f64 / 1024.0;
    if n < 1024 { format!("{n} bytes") } else if k < 1000.0 { format!("{k:.0} KB") } else if k < 1000.0 * 1024.0 { format!("{:.1} MB", k / 1024.0) } else { format!("{:.1} GB", k / 1024.0 / 1024.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bold_parts() {
        let m = |n: &str, w: &str| matched(n, w).map(|(a, b)| n[a..b].to_string());
        assert_eq!(m("Old Invoices.docx", "invoice").as_deref(), Some("Invoice"));
        assert_eq!(m("İnvoice March.pdf", "march").as_deref(), Some("March"));
        assert_eq!(m("三哥的发票.pdf", "发票").as_deref(), Some("发票"));
        assert_eq!(m("Report final 2026.pdf", "2026 report").as_deref(), Some("2026"));
        assert_eq!(m("Notes.txt", "zzz"), None);
    }
    #[test]
    fn long_names_break() {
        let b = |s: &str, w: f32, n: usize| break_up(s, w, n, |s| s.chars().count() as f32);
        assert_eq!(b("short.txt", 14.0, 2), ["short.txt"]);
        assert_eq!(b("Invoice for March 2026.pdf", 14.0, 2), ["Invoice for", "March 2026.pdf"]);
        assert_eq!(b("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 14.0, 2), ["aaaaaaaaaaaaaa", "aaaaaaaaaaaaaaaaaa"]);
        assert_eq!(b("中文字中文字", 0.5, 3).len(), 3);
        assert!(b("", 14.0, 2).is_empty());
    }
    #[test]
    fn figures() {
        assert_eq!((thousands(7).as_str(), thousands(1234).as_str(), thousands(1234567).as_str()), ("7", "1,234", "1,234,567"));
        assert_eq!((bytes(12).as_str(), bytes(145_000).as_str(), bytes(4_400_000).as_str(), bytes(5_000_000_000).as_str()), ("12 bytes", "142 KB", "4.2 MB", "4.7 GB"));
    }
}
