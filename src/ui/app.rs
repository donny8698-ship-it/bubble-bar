//! Runs everything: collects news from the background threads, handles events one at a time,
//! and draws only what has changed.
use super::{bar::{Bar, Hit}, bubble::{Bubble, Kind}, cards::Cards, custom::Custom, find::Find, gauges::View, menu::*, preview::*, start::Start, state::*, *};
use crate::{core::{prefs::Switch, tide::{Provider, Reading}}, win::{apps::{self, App as Program}, connect, files, keys, local, meters::{self, Heavy, Meter}, notes::{self, Press}, shell, status::{self, Screen}, taskbar, tidefiles, tray, util::*, watch, windows as wins}};
use std::{sync::atomic::Ordering::Relaxed, sync::mpsc::{Receiver, Sender, channel}, time::{Duration, Instant}};
use windows::Win32::{Graphics::DirectComposition::DCompositionWaitForCompositorClock, System::{Com::*, Threading::*}};

#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Leaves the Windows taskbar alone and sits above it.
    pub beside: bool,
    /// Power choices are only written to the log, for testing.
    pub dry: bool,
    /// Stops after this many seconds, for testing.
    pub seconds: Option<u64>,
}

/// Milliseconds the pointer rests on a button before its preview or name shows.
const REST: u32 = 200;

enum News { Apps(Vec<Program>), Top(Vec<Heavy>), Tide([Option<Reading>; 3]), Net(status::Net) }

struct App {
    opt: Options,
    st: State,
    bars: Vec<Bar>,
    start: Start,
    bubble: Option<Bubble>,
    cards: Cards,
    /// What Windows' pop-up shows now, those just pressed, and whether the list was open when the cards were last set.
    live: Vec<notes::Card>,
    pressed: Vec<Vec<i32>>,
    listing: bool,
    custom: Option<Custom>,
    find: Option<Find>,
    files: (Sender<(u64, crate::core::names::Query)>, Receiver<files::Hits>),
    links: (std::sync::mpsc::Sender<connect::Ask>, std::sync::mpsc::Receiver<[connect::Link; 3]>),
    menu: Option<Menu>,
    preview: Option<Preview>,
    tip: Option<Tip>,
    meter: Meter,
    volume: status::Volume,
    rested: Option<(isize, Hit, Instant)>,
    left: Option<Instant>,
    /// When the hidden icons were last closed by a click elsewhere, which can be on their own button.
    menu_closed: Option<Instant>,
    windows: Receiver<watch::Seen>,
    tray: Receiver<Vec<tray::Icon>>,
    shell: Receiver<shell::Read>,
    ask: Sender<shell::Ask>,
    /// The notification reader, while notifications are ours to show.
    notes: Option<(Sender<notes::Ask>, Receiver<notes::News>)>,
    /// When the list was last looked at.
    looked: i64,
    unseen: bool,
    local: (Sender<local::Ask>, Receiver<local::News>),
    /// When what is loaded for the local calendars was last looked at.
    local_read: Instant,
    keys: Receiver<keys::Key>,
    news: Receiver<News>,
    tell: Sender<News>,
    wake: Wake,
    second: Instant,
    apps_due: Option<Instant>,
    apps_read: Instant,
    top_due: Option<Instant>,
    /// A pop-up that should have the keyboard: tried so far, next check.
    wants: Option<(isize, u8, Instant)>,
    rebuild: bool,
    quit: bool,
    frames: u32,
    slow: Vec<f32>,
    /// Milliseconds from one frame to the next while something moves.
    gaps: Vec<f32>,
    turns: u32,
    /// Tray icons set to always show, and when that was read.
    shown: (Option<Instant>, Vec<String>),
    spent: [Duration; 3],
    /// What the last frame spent its time on, for timed test runs.
    parts: String,
    places: String,
}

pub fn run(opt: Options) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?; }
    super::register()?;
    let wake = Wake(unsafe { GetCurrentThreadId() });
    let mut st = State::new(wake)?;
    let lift = if opt.beside { FOOT } else { 0.0 };
    let (tell, news) = channel();
    let (tw, windows) = channel();
    let (tt, tray_rx) = channel();
    let (ts, shell_rx) = channel();
    let (tk, keys_rx) = channel();
    // the first reading of the real taskbar must come before it is hidden from view
    let ask = shell::start(ts, wake);
    watch::start(tw, wake);
    slow_news(tell.clone(), wake);
    find_apps(tell.clone(), wake);
    let mut meter = Meter::default();
    st.load = meter.read();
    let mut screens = screens(&opt);
    for _ in 0..60 { if !screens.is_empty() { break } std::thread::sleep(Duration::from_millis(500)); screens = self::screens(&opt) }
    if screens.is_empty() { return Err(Error::new(E_FAIL, "no screen was found")) }
    let bars = screens.iter().map(|s| Bar::new(&st, *s, lift)).collect::<Result<Vec<_>>>()?;
    let start = Start::new(&st, screens[0], lift)?;
    let cards = Cards::new(&st, screens[0], lift)?;
    let (tm, local_rx) = channel();
    let (tf, files_rx) = channel();
    let (tl, links_rx) = channel();
    if !opt.beside {
        tray::start(tt, wake);
        keys::start(tk, wake);
    }
    let mut a = App {
        opt, st, bars, start, bubble: None, cards, live: vec![], pressed: vec![], listing: false, custom: None, find: None, files: (files::start(tf, wake), files_rx), links: (connect::start(tl, wake), links_rx), menu: None, preview: None, tip: None, meter, volume: Default::default(), rested: None, left: None, menu_closed: None,
        windows, tray: tray_rx, shell: shell_rx, ask, notes: None, looked: now(), unseen: false, local: (local::start(tm, wake), local_rx), local_read: Instant::now(), keys: keys_rx, news, tell, wake, second: Instant::now(), apps_due: None, apps_read: Instant::now(), top_due: None, wants: None, rebuild: false, quit: false, frames: 0, slow: vec![], gaps: vec![], turns: 0, shown: (None, vec![]), spent: [Duration::ZERO; 3], parts: String::new(), places: String::new(),
    };
    keys::MENU.store(a.st.prefs.on(Switch::Keys), Relaxed);
    a.set_notes();
    if !a.st.local.choice.empty() { a.read_local() }
    a.tick();
    a.draw(0.0)?;
    if !a.opt.beside { taskbar::hide(); }
    for b in &a.bars { b.glass.show(!b.away) }
    let r = a.live();
    if !a.opt.beside { taskbar::restore(); }
    if let Some(t) = a.st.save_past() { let _ = t.join(); }
    r
}

/// The screens that get a bar: those where Windows shows a taskbar, since only there is room kept free.
fn screens(opt: &Options) -> Vec<Screen> {
    let mut v = status::screens();
    let real: Vec<RECT> = if opt.beside { vec![] } else { taskbar::bars().iter().filter_map(|h| { let mut r = RECT::default(); unsafe { GetWindowRect(*h, &mut r) }.ok().map(|_| r) }).collect() };
    if !real.is_empty() { v.retain(|s| s.main || real.iter().any(|r| r.left < s.all.right && r.right > s.all.left && r.top < s.all.bottom && r.bottom > s.all.top)) }
    v
}

fn slow_news(tell: Sender<News>, wake: Wake) {
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let (mut old, mut net) = (None, None);
        for n in 0u32.. {
            if n % 3 == 0 {
                let t = Provider::ALL.map(tidefiles::read);
                if old != Some(t) { old = Some(t); if tell.send(News::Tide(t)).is_err() { return } wake.now() }
            }
            let c = status::network();
            if net != Some(c) { net = Some(c); if tell.send(News::Net(c)).is_err() { return } wake.now() }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}
fn find_apps(tell: Sender<News>, wake: Wake) {
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        let _ = tell.send(News::Apps(apps::list()));
        wake.now();
    });
}

impl App {
    fn ours_in_front(&self) -> bool { unsafe { pid_of(GetForegroundWindow()) == std::process::id() } }
    fn lift(&self) -> f32 { if self.opt.beside { FOOT } else { 0.0 } }

    fn live(&mut self) -> Result<()> {
        let began = Instant::now();
        let mut last = Instant::now();
        let mut shown = None;
        let mut m = MSG::default();
        while !self.quit {
            unsafe {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT { return Ok(()) }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            let t0 = Instant::now();
            self.collect();
            while let Some(e) = next_event() { self.event(e); }
            let t1 = Instant::now();
            if self.second.elapsed() >= Duration::from_millis(1000) { self.tick() }
            let t2 = Instant::now();
            self.waits();
            self.check_keys();
            if self.rebuild { self.rebuild = false; self.make_again()? }
            let dt = last.elapsed().as_secs_f32().min(0.05);
            last = Instant::now();
            let moving = !self.rebuild && match self.draw(dt) {
                Ok(m) => m,
                // the graphics card was reset or its driver updated
                Err(_) if !self.st.g.alive() => { self.st.renew()?; self.make_again()?; !self.rebuild }
                Err(e) => return Err(e),
            };
            for (s, t) in self.spent.iter_mut().zip([t1 - t0, t2 - t1, t2.elapsed()]) { *s += t }
            self.turns += 1;
            if self.opt.seconds.is_some_and(|s| began.elapsed().as_secs() >= s) { break }
            if moving {
                self.frames += 1;
                let ms = last.elapsed().as_secs_f32() * 1000.0;
                next_frame();
                let since = shown.replace(Instant::now());
                // kept only for a timed run, which ends
                if self.opt.seconds.is_some() {
                    if ms > 12.0 { println!("slow frame {ms:.1} ms at {:.1} s: {}", began.elapsed().as_secs_f32(), self.parts) }
                    self.slow.push(ms);
                    if let Some(t) = since { self.gaps.push(t.elapsed().as_secs_f32() * 1000.0) }
                }
            } else {
                shown = None;
                last = Instant::now();
                unsafe { MsgWaitForMultipleObjectsEx(None, self.next(), QS_ALLINPUT, MWMO_INPUTAVAILABLE); }
                last = last.max(Instant::now() - Duration::from_millis(8));
            }
        }
        if self.opt.seconds.is_some() && !self.slow.is_empty() {
            self.slow.sort_by(f32::total_cmp);
            let at = |p: f32| self.slow[((self.slow.len() - 1) as f32 * p) as usize];
            println!("frames {} drawing ms: middle {:.2} 95% {:.2} worst {:.2}", self.frames, at(0.5), at(0.95), at(1.0));
            if !self.gaps.is_empty() {
                self.gaps.sort_by(f32::total_cmp);
                let usual = self.gaps[self.gaps.len() / 2];
                println!("in motion: a frame every {usual:.2} ms, {} of {} came late, longest wait {:.1} ms", self.gaps.iter().filter(|g| **g > usual * 1.5).count(), self.gaps.len(), self.gaps[self.gaps.len() - 1]);
            }
            println!("turns {} spent: events {:?} each-second {:?} drawing {:?}", self.turns, self.spent[0], self.spent[1], self.spent[2]);
        }
        Ok(())
    }

    /// Milliseconds until something is due.
    fn next(&self) -> u32 {
        let mut ms = 1000u32.saturating_sub(self.second.elapsed().as_millis() as u32).max(1);
        if self.start.open { ms = ms.min(self.start.next_blink()) }
        if let Some(f) = self.find.as_ref().filter(|f| f.open) { ms = ms.min(f.next_blink()) }
        if let Some(c) = self.custom.as_ref().filter(|c| c.typing()) { ms = ms.min(c.next_blink()) }
        for (t, wait) in [(self.rested.as_ref().map(|r| r.2), REST), (self.left, 260)] { if let Some(t) = t { ms = ms.min((wait + 5).saturating_sub(t.elapsed().as_millis() as u32).max(1)) } }
        if let Some((_, _, t)) = self.wants { ms = ms.min(t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1) }
        ms
    }

    fn give_keys(&mut self, h: HWND) { super::focus(h); self.wants = Some((h.0 as isize, 0, Instant::now() + Duration::from_millis(80))) }
    /// Windows sometimes refuses the first request, so check shortly after and ask again.
    fn check_keys(&mut self) {
        let Some((h, n, t)) = self.wants else { return };
        if t > Instant::now() { return }
        let alive = self.start.open && self.start.id() == h || self.bubble.as_ref().is_some_and(|b| b.id() == h && !b.ending()) || self.menu.as_ref().is_some_and(|m| m.id() == h) || self.custom.as_ref().is_some_and(|c| c.id() == h) || self.find.as_ref().is_some_and(|f| f.open && f.id() == h);
        if !alive || n >= 4 || super::is_front(h) { self.wants = None; return }
        super::focus(hwnd(h));
        self.wants = Some((h, n + 1, Instant::now() + Duration::from_millis(80)));
    }

    /// Reads the saved copies for the local calendars, and loads what is old or missing.
    fn read_local(&mut self) { self.local_read = Instant::now(); let _ = self.local.0.send(local::Ask::Load(self.st.local.choice.clone())); }
    fn redraw(&mut self) { for b in &mut self.bars { b.dirty = true } if let Some(b) = &mut self.bubble { b.touch() } }

    /// Starts or stops showing notifications ourselves, as the settings page says.
    fn set_notes(&mut self) {
        let on = self.st.prefs.on(Switch::Notes);
        if on == self.notes.is_some() { return }
        self.notes = on.then(|| { let (t, r) = channel(); (notes::start(t, self.wake), r) });
        if !on { (self.st.notes_ok, self.st.unread) = (None, 0); self.st.notes.clear(); self.live.clear(); self.cards.clear() }
        self.unseen_popup();
    }
    /// Windows' own pop-up is out of sight only while ours is known to work.
    fn unseen_popup(&mut self) {
        let hide = !self.opt.beside && self.st.notes_ok == Some(true) && self.notes.is_some() && notes::alive() && !notes::REVEAL.load(Relaxed);
        if hide { taskbar::hide_popup() } else if self.unseen { taskbar::show_popup() }
        self.unseen = hide;
    }
    fn list_open(&self) -> bool { self.bubble.as_ref().is_some_and(|b| b.kind == Kind::Notes && !b.ending()) }
    /// Cards for what Windows shows now, except those the open list has already, and those just dealt with.
    fn set_cards(&mut self) {
        self.listing = self.list_open();
        let (listing, live) = (self.listing, &self.live);
        self.pressed.retain(|k| live.iter().any(|c| c.key == *k));
        let v = live.iter().filter(|c| !self.pressed.contains(&c.key) && !(listing && self.st.notes.iter().any(|n| n.app == c.app && n.title == c.title))).cloned().collect();
        let _ = self.cards.set(&self.st, v);
    }
    fn tell_notes(&self, a: notes::Ask) { if let Some((n, _)) = &self.notes { let _ = n.send(a); } }
    fn count_unread(&mut self) {
        if self.list_open() { self.looked = now() }
        let n = self.st.notes.iter().filter(|n| n.at > self.looked).count();
        if n != self.st.unread { self.st.unread = n; self.redraw() }
    }

    fn collect(&mut self) {
        let mut bars = false;
        while let Ok(s) = self.windows.try_recv() {
            match s {
                watch::Seen::Windows(w) => bars |= self.st.set_windows(w),
                watch::Seen::Front(h) => {
                    // another program came forward without our pop-up ever getting the keyboard
                    if self.wants.is_none() && !self.ours_in_front() { self.close() }
                    self.st.set_front(h); self.language(); bars = true }
                watch::Seen::Flash(h) => bars |= self.st.flash(h),
                watch::Seen::Toast => self.tell_notes(notes::Ask::Look),
            }
            if self.preview.as_ref().is_some_and(|p| !p.current(&self.st)) { self.preview = None }
        }
        let mut newest = None;
        while let Ok(t) = self.tray.try_recv() { newest = Some(t) }
        if let Some(t) = newest {
            if self.shown.0.is_none_or(|t| t.elapsed().as_secs() >= 5) { self.shown = (Some(Instant::now()), promoted()) }
            let on = &self.shown.1;
            let hidden = |s: &State| s.tray.iter().filter(|i| !i.shown).map(|i| i.i.key).collect::<Vec<_>>();
            let was = hidden(&self.st);
            bars |= self.st.set_tray(t, |i| on.iter().any(|p| !i.exe.is_empty() && *p == i.exe.to_lowercase()));
            if let Some(m) = &mut self.menu { m.dirty = true }
            // others may be in the pop-up now, and another one under the pointer
            if was != hidden(&self.st) && let Some(m) = self.menu.as_mut().filter(|m| matches!(m.body, Body::Icons)) {
                if !m.refit(&self.st) { self.menu = None }
                if self.tip.is_some() { self.menu_tip() }
            }
        }
        while let Ok(r) = self.shell.try_recv() { self.st.set_pins(&r.pins); self.st.shell = r; bars = true }
        while let Some(Ok(n)) = self.notes.as_ref().map(|n| n.1.try_recv()) {
            match n {
                notes::News::Allowed(a) => { self.st.notes_ok = Some(a); self.unseen_popup(); self.fit_bubble() }
                notes::News::List(v) => { self.st.notes = v; self.count_unread(); self.fit_bubble(); self.set_cards() }
                notes::News::Cards(v) => { self.live = v; self.set_cards() }
            }
        }
        if self.unseen == notes::REVEAL.load(Relaxed) && self.notes.is_some() && self.st.notes_ok == Some(true) { self.unseen_popup() }
        while let Ok(n) = self.local.1.try_recv() {
            match n {
                // another choice may have been made since
                local::News::Data(n) => { let (c, d) = *n; let own = &self.st.local.choice; if (&c.place, &c.traditions) == (&own.place, &own.traditions) { let own = own.clone(); self.st.local.set(own, d); self.fit_bubble() } }
                local::News::Found(s, v) => self.st.local.found = Some((s, v)),
            }
            if let Some(c) = &mut self.custom { c.dirty = true }
        }
        while let Ok(h) = self.files.1.try_recv() {
            if self.opt.seconds.is_some() { println!("files: {} found, {} shown, {:.1} ms", h.total, h.list.len(), h.ms) }
            if let Some(a) = self.find.as_mut().and_then(|f| f.hits(h, &self.st)) { self.act(a, None) }
        }
        while let Ok(l) = self.links.1.try_recv() {
            self.st.links = l;
            self.fit_bubble();
            // what was just read, without waiting for the next look at the files
            let (t, w) = (self.tell.clone(), self.wake);
            std::thread::spawn(move || { let _ = t.send(News::Tide(Provider::ALL.map(tidefiles::read))); w.now() });
        }
        while let Ok(n) = self.news.try_recv() {
            bars = true;
            match n {
                News::Apps(a) => {
                    let ids = |s: &State| s.apps.iter().map(|a| a.id.clone()).collect::<Vec<_>>();
                    let was = ids(&self.st);
                    self.st.set_apps(a);
                    self.start.refresh(&self.st, was != ids(&self.st));
                    self.start.warm(&self.st);
                    if let Some(f) = &mut self.find { f.refresh(&self.st) }
                }
                // the rows keep still under a pointer that is about to close one of them
                News::Top(t) => if !self.bubble.as_ref().is_some_and(|b| b.closing()) { self.st.top = t; self.fit_bubble() }
                News::Tide(t) => { self.st.set_tide(t); self.fit_bubble() }
                News::Net(n) => self.st.net = n,
            }
        }
        if let Some(apps) = self.st.new_icons() {
            bars |= apps;
            self.cards.touch();
            if let Some(f) = &mut self.find { f.touch() }
            self.start.dirty = true;
            if let Some(m) = &mut self.menu { m.dirty = true }
            if let Some(p) = &mut self.preview { p.dirty = true }
        }
        while let Ok(k) = self.keys.try_recv() { self.shortcut(k) }
        if bars { self.redraw() }
    }
    fn fit_bubble(&mut self) { let l = self.lift(); if let Some(b) = &mut self.bubble && !b.ending() { let _ = b.fit(&self.st, l); b.settle() } }
    fn language(&mut self) { let l = status::language(); if l != self.st.language { self.st.language = l; self.redraw() } }

    /// Once a second: clock, meters, and a check that everything is still in place.
    fn tick(&mut self) {
        self.second = Instant::now();
        let c = status::clock();
        if c != self.st.clock { self.st.clock = c; self.redraw() }
        self.language();
        let v = self.volume.get();
        if v != self.st.volume { self.st.volume = v; self.redraw() }
        let b = status::battery();
        if b != self.st.battery { self.st.battery = b; self.redraw() }
        if now() % 2 == 0 {
            let l = self.meter.read();
            // redraw only for a change that can be seen
            let see = |l: &meters::Load| (l.cpu.round() as i32, l.mem().round() as i32, l.disk().round() as i32);
            // the gauges are on the main screen only
            let new = see(&l) != see(&self.st.load);
            self.st.load = l;
            if self.st.past.busy(now(), l.mem(), l.cpu) { self.st.save_past(); }
            if new {
                if self.st.prefs.on(Switch::Pc) { for b in self.bars.iter_mut().filter(|b| b.screen.main) { b.dirty = true } }
                if let Some(b) = self.bubble.as_mut().filter(|b| b.kind != Kind::Notes) { b.touch() }
            }
        }
        if self.bubble.as_ref().is_some_and(|b| b.kind == Kind::Gauges && !b.ending()) && self.top_due.is_none_or(|t| t.elapsed().as_secs() >= 4) { self.find_top() }
        if self.apps_due.is_some_and(|t| t <= Instant::now()) { self.apps_due = None; find_apps(self.tell.clone(), self.wake) }
        let l = status::look();
        if self.st.set_look(l) { self.redraw(); self.start.dirty = true; if let Some(c) = &mut self.custom { c.dirty = true } }
        if !self.opt.beside && !taskbar::all_hidden() { taskbar::hide(); }
        if !self.st.local.choice.empty() && self.local_read.elapsed() >= local::AGAIN { self.read_local() }
        if self.opt.seconds.is_some() { self.say_places() }
        self.unseen_popup();
        self.make_room();
    }
    /// Where the main bar's buttons are on the screen, for the test script to click.
    fn say_places(&mut self) {
        let Some(b) = self.bars.first() else { return };
        let s = b.spots().iter().map(|(r, h)| format!("{}={}", format!("{h:?}").split('(').next().unwrap_or(""), b.screen.all.left + (r.mid().0 * b.screen.scale) as i32)).collect::<Vec<_>>().join(" ");
        if s != self.places { println!("places {s}"); self.places = s }
    }
    /// Steps out of the way of full-screen games and videos, on their screen only.
    fn make_room(&mut self) {
        for b in &mut self.bars {
            let away = wins::full_screen(&b.screen.all);
            if away != b.away { b.away = away; b.glass.show(!away); b.dirty = true }
        }
    }
    fn find_top(&mut self) {
        self.top_due = Some(Instant::now());
        let (t, w) = (self.tell.clone(), self.wake);
        std::thread::spawn(move || { let _ = t.send(News::Top(meters::top_apps(4))); w.now() });
    }

    /// Previews and name labels, after the pointer has rested on something.
    fn waits(&mut self) {
        if let Some((bar, hit, t)) = self.rested.clone() && t.elapsed().as_millis() as u32 >= REST {
            self.rested = None;
            if self.menu.is_some() || self.start.open || self.bubble.as_ref().is_some_and(|b| !b.ending()) || self.find.as_ref().is_some_and(|f| f.open) { return }
            let lift = self.lift();
            let Some(b) = self.bars.iter().find(|b| b.id() == bar && b.hover.as_ref() == Some(&hit) && !b.dragging()) else { return };
            let (screen, x) = (b.screen, b.anchor(&hit));
            if let Hit::App(id) = &hit && self.st.group(id).is_some_and(|g| !g.wins.is_empty()) { let id = id.clone(); self.open_preview(screen, &id, x); return }
            let words = b.words(&hit, &self.st);
            if words.is_empty() { return }
            let bottom = screen.size().1 - FOOT - lift - 4.0 - Bar::rise(&self.st, &hit);
            self.name(screen, &words, x, bottom)
        }
        if self.left.is_some_and(|t| t.elapsed().as_millis() >= 260) { self.left = None; self.preview = None }
    }
    fn open_preview(&mut self, screen: Screen, id: &str, x: f32) {
        self.tip = None;
        if self.preview.as_ref().is_some_and(|p| p.app == id) { return }
        let lift = self.lift();
        if let Ok(Some(mut p)) = Preview::new(&self.st, screen, id, x, lift + Bar::rise(&self.st, &Hit::App(id.into()))) { let _ = p.draw(&self.st); p.glass.show(true); self.preview = Some(p) }
    }

    fn make_again(&mut self) -> Result<()> {
        (self.bubble, self.menu, self.preview, self.tip, self.custom, self.find) = (None, None, None, None, None, None);
        let lift = self.lift();
        let screens = screens(&self.opt);
        // the windows there are may belong to graphics that are gone: nothing is drawn until there is a screen for new ones
        if screens.is_empty() { self.start.hide(); self.rebuild = true; return Ok(()) }
        // one that has made room goes on doing so: a game changing the resolution may not cover the screen again yet
        let away: Vec<_> = self.bars.iter().filter(|b| b.away).map(|b| (b.screen.all.left, b.screen.all.top)).collect();
        self.bars = screens.iter().map(|s| Bar::new(&self.st, *s, lift)).collect::<Result<_>>()?;
        self.start = Start::new(&self.st, screens[0], lift)?;
        self.cards = Cards::new(&self.st, screens[0], lift)?;
        self.set_cards();
        for b in &mut self.bars {
            b.away = away.contains(&(b.screen.all.left, b.screen.all.top)) || wins::full_screen(&b.screen.all);
            b.draw(&self.st, 0.0)?;
            b.glass.show(!b.away)
        }
        if !self.opt.beside { taskbar::hide(); }
        Ok(())
    }

    fn draw(&mut self, dt: f32) -> Result<bool> {
        let mut moving = false;
        let calm = !self.st.look.motion;
        let bubble = self.bubble.as_ref().filter(|b| !b.ending()).map(|b| (b.from.clone(), b.screen()));
        let start = self.start.open;
        let hidden = self.menu.as_ref().is_some_and(|m| matches!(m.body, Body::Icons));
        let find = self.find.as_ref().filter(|f| f.open).map(|f| f.screen());
        let (timed, t0) = (self.opt.seconds.is_some(), Instant::now());
        let mut parts = String::new();
        let mut lap = |n: &str| if timed { parts.push_str(&format!("{n} until {:.1}  ", t0.elapsed().as_secs_f32() * 1000.0)) };
        for b in &mut self.bars {
            let open = if start && b.screen == self.start.screen() { Some(Hit::Start) } else if find == Some(b.screen) { Some(Hit::Search) } else if let Some(x) = bubble.as_ref().filter(|x| x.1 == b.screen) { Some(x.0.clone()) } else { (hidden && b.screen.main).then_some(Hit::Hidden) };
            if open != b.open { b.open = open; b.dirty = true }
            if b.dirty && !b.away { let m = b.draw(&self.st, dt)?; b.dirty = m; moving |= m }
        }
        lap("bars");
        if self.start.dirty || self.start.blinked() { let m = self.start.draw(&self.st, dt)?; self.start.dirty = m; moving |= m }
        if let Some(f) = &mut self.find && (f.dirty || f.blinked()) { moving |= f.draw(&self.st, dt)? }
        if self.listing != self.list_open() { self.set_cards() }
        lap("start");
        if self.bubble.as_ref().is_some_and(|b| b.over(calm)) { self.bubble = None }
        if let Some(b) = &mut self.bubble && b.dirty { moving |= b.draw(&self.st, dt)?; }
        lap("bubble");
        if self.cards.dirty { moving |= self.cards.draw(&self.st)? }
        lap("cards");
        if let Some(c) = &mut self.custom && (c.dirty || c.blinked()) { moving |= c.draw(&self.st, dt)? }
        if let Some(b) = &mut self.menu && b.dirty { let m = b.draw(&self.st)?; b.dirty = m; moving |= m }
        if let Some(b) = &mut self.preview && b.dirty { let m = b.draw(&self.st)?; b.dirty = m; moving |= m }
        lap("the rest");
        self.parts = parts;
        Ok(moving)
    }

    fn event(&mut self, e: Ev) {
        match e.msg {
            m if is_taskbar_created(m) => { if !self.opt.beside && !taskbar::all_hidden() { taskbar::hide(); } return }
            // a pop-up moving to a screen with another scale gets this too, and must stay open
            WM_DPICHANGED if !self.bars.iter().any(|b| b.id() == e.hwnd) => return,
            WM_DISPLAYCHANGE | WM_DPICHANGED => { self.rebuild = true; return }
            WM_SETTINGCHANGE | WM_THEMECHANGED => { let l = status::look(); if self.st.set_look(l) { self.redraw(); self.start.dirty = true } return }
            WM_CLOSE if e.w == QUIT => { self.quit = true; return }
            WM_CLOSE if e.w == SHOW => { self.act(Act::Custom, None); return }
            WM_ENDSESSION => { if e.w != 0 { self.quit = true } return }
            _ => {}
        }
        if let Some(i) = self.bars.iter().position(|b| b.id() == e.hwnd) {
            if e.msg == WM_ACTIVATE { if e.w & 0xffff == 0 { self.bars[i].focus = None; self.bars[i].dirty = true } return }
            let before = self.bars[i].hover.clone();
            let act = self.bars[i].event(&e, &self.st);
            let hover = self.bars[i].hover.clone();
            if hover != before { self.pointed(i, hover) }
            if matches!(e.msg, WM_LBUTTONDOWN | WM_RBUTTONUP) { self.rested = None; self.tip = None }
            if let Some(a) = act { self.act(a, Some(i)) }
            return;
        }
        if e.hwnd == self.start.id() {
            if e.msg == WM_ACTIVATE { if e.w & 0xffff == 0 && self.menu.as_ref().is_none_or(|m| m.id() != e.l) { self.start.hide() } return }
            if e.msg == WM_CLOSE { self.start.hide(); return }
            if let Some(a) = self.start.event(&e, &self.st) { self.act(a, None) }
            return;
        }
        if self.bubble.as_ref().is_some_and(|b| b.id() == e.hwnd) {
            let gone = e.msg == WM_CLOSE || e.msg == WM_ACTIVATE && e.w & 0xffff == 0;
            let b = self.bubble.as_mut().unwrap();
            if gone { b.finish(); return }
            if let Some(a) = b.event(&e, &self.st) { self.act(a, None) }
            return;
        }
        if let Some(f) = self.find.as_mut().filter(|f| f.id() == e.hwnd || f.veil_id() == e.hwnd) {
            // a click beside it, or on another window, ends the search
            let gone = e.msg == WM_CLOSE || f.id() == e.hwnd && e.msg == WM_ACTIVATE && e.w & 0xffff == 0 || f.veil_id() == e.hwnd && matches!(e.msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN);
            if gone { if self.menu.as_ref().is_none_or(|m| e.msg != WM_ACTIVATE || m.id() != e.l) { f.hide() } return }
            if f.id() == e.hwnd && let Some(a) = f.event(&e, &self.st) { self.act(a, None) }
            return;
        }
        if e.hwnd == self.cards.id() { if let Some(a) = self.cards.event(&e) { self.act(a, None) } return }
        if self.menu.as_ref().is_some_and(|m| m.id() == e.hwnd) {
            if e.msg == WM_CLOSE || e.msg == WM_ACTIVATE && e.w & 0xffff == 0 {
                let child = self.menu.take().is_some_and(|m| m.child);
                // a menu over a panel hands the keyboard back, unless something else took it
                if child && e.l != self.parent().0.0 as isize { self.start.hide(); if let Some(f) = &mut self.find { f.hide() } }
                self.menu_closed = Some(Instant::now());
                return;
            }
            let act = self.menu.as_mut().unwrap().event(&e, &self.st);
            if e.msg == WM_MOUSEMOVE || e.msg == WM_MOUSELEAVE { self.menu_tip() }
            if let Some(a) = act { self.act(a, None) }
            return;
        }
        if let Some(c) = self.custom.as_mut().filter(|c| c.id() == e.hwnd) {
            if e.msg == WM_CLOSE { self.custom = None; return }
            if let Some(a) = c.event(&e, &self.st) { self.act(a, None) }
            return;
        }
        if self.preview.as_ref().is_some_and(|p| p.id() == e.hwnd) {
            match e.msg { WM_MOUSEMOVE => self.left = None, WM_MOUSELEAVE => self.left = Some(Instant::now()), _ => {} }
            if let Some(a) = self.preview.as_mut().unwrap().event(&e) { self.act(a, None) }
        }
    }
    fn menu_tip(&mut self) {
        self.tip = None;
        let Some(m) = &self.menu else { return };
        let Some((x, y, t)) = m.tip(&self.st) else { return };
        let mut r = RECT::default();
        unsafe { let _ = GetWindowRect(m.glass.hwnd, &mut r); }
        let k = m.screen.scale;
        let (x, y) = ((r.left - m.screen.all.left) as f32 / k + x, (r.top - m.screen.all.top) as f32 / k + y);
        self.name(m.screen, &t, x, y - 2.0)
    }
    fn name(&mut self, s: Screen, text: &str, x: f32, bottom: f32) {
        if let Ok(mut t) = Tip::new(&self.st, s, text, x, bottom) { let _ = t.draw(&self.st); t.glass.show(true); self.tip = Some(t) }
    }

    fn pointed(&mut self, bar: usize, h: Option<Hit>) {
        self.tip = None;
        let b = &self.bars[bar];
        match h {
            Some(h) => {
                let other = matches!(&h, Hit::App(id) if self.st.group(id).is_some_and(|g| !g.wins.is_empty()));
                // moving along the row swaps the preview straight away
                if other && self.preview.is_some() { let (s, x) = (b.screen, b.anchor(&h)); if let Hit::App(id) = &h { let id = id.clone(); self.left = None; self.open_preview(s, &id, x) } return }
                if self.preview.is_some() { self.left = Some(Instant::now()) }
                self.rested = Some((b.id(), h, Instant::now()));
            }
            None => { self.rested = None; if self.preview.is_some() { self.left = Some(Instant::now()) } }
        }
    }

    fn shortcut(&mut self, k: keys::Key) {
        match k {
            keys::Key::Start => self.act(Act::Start, None),
            keys::Key::Search => self.act(Act::Search, None),
            keys::Key::App(n) => if let Some(g) = self.st.groups.get(n) { let id = g.id.clone(); self.act(Act::App(id, How::Click), Some(0)) },
            keys::Key::Apps | keys::Key::Tray => {
                self.close();
                let Some(b) = self.bars.first_mut() else { return };
                b.focus = b.spots().iter().position(|s| if k == keys::Key::Apps { matches!(s.1, Hit::App(_)) } else { matches!(s.1, Hit::Hidden | Hit::Language) });
                b.dirty = true;
                super::focus(b.glass.hwnd);
            }
        }
    }

    fn close(&mut self) {
        self.start.hide();
        if let Some(f) = &mut self.find { f.hide() }
        if let Some(b) = &mut self.bubble { b.finish() }
        (self.menu, self.preview, self.tip, self.rested) = (None, None, None, None);
    }

    /// The bar on the screen the pointer is on.
    fn here(&self) -> usize {
        let mut p = POINT::default();
        unsafe { let _ = GetCursorPos(&mut p); }
        self.bars.iter().position(|b| { let r = b.screen.all; p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom }).unwrap_or(0)
    }
    fn open_menu(&mut self, body: Body, screen: Screen, p: Place, child: bool) {
        self.tip = None;
        self.preview = None;
        if !child { self.start.hide(); if let Some(b) = &mut self.bubble { b.finish() } }
        if let Ok(mut m) = Menu::new(&self.st, screen, body, p, child) {
            let _ = m.draw(&self.st);
            m.glass.show(true);
            let h = m.glass.hwnd;
            self.menu = Some(m);
            self.give_keys(h);
        }
    }
    fn above_bar(&self, b: usize, x: f32) -> (Screen, Place) {
        let s = self.bars[b].screen;
        (s, Place { x, bottom: s.size().1 - FOOT - self.lift() - 6.0 })
    }
    /// Above a button, and clear of its icon when that has grown.
    fn above(&self, b: usize, h: &Hit) -> (Screen, Place) {
        let (s, p) = self.above_bar(b, self.bars[b].anchor(h));
        (s, Place { bottom: p.bottom - Bar::rise(&self.st, h), ..p })
    }

    fn act(&mut self, a: Act, bar: Option<usize>) {
        if self.bars.is_empty() { return }
        let here = bar.unwrap_or_else(|| self.here());
        match a {
            Act::Search => {
                let was = self.find.as_ref().is_some_and(|f| f.open);
                self.close();
                if !was { self.open_find("") }
            }
            Act::Start => {
                let same = self.start.screen() == self.bars[here].screen;
                if self.start.open && same { self.close(); return }
                self.close();
                let (s, x) = (self.bars[here].screen, self.bars[here].spots().iter().find(|s| s.1 == Hit::Start).map_or(12.0, |s| s.0.x));
                // apps may have been installed or removed since
                if self.apps_read.elapsed().as_secs() >= 60 { self.apps_read = Instant::now(); self.apps_due = Some(Instant::now()) }
                let began = Instant::now();
                let _ = self.start.show(&self.st, s, x);
                self.clocked("start", began);
                self.give_keys(self.start.glass.hwnd);
                self.clocked("start, with keyboard", began);
            }
            // Windows' own list, when notifications are left to it
            Act::Bubble(Kind::Notes, _) if self.notes.is_none() => self.act(Act::Panel(shell::Panel::Calendar), Some(here)),
            Act::Bubble(k, from) => {
                let was = self.bubble.as_ref().is_some_and(|b| b.kind == k && !b.ending());
                self.close();
                if was { return }
                match k {
                    Kind::Gauges => { self.find_top(); let _ = self.links.0.send(connect::Ask::Look); }
                    Kind::Notes => { self.tell_notes(notes::Ask::List); self.looked = now(); self.st.unread = 0; self.redraw() }
                    Kind::Widgets => { let l = &self.st.local; if !l.choice.empty() && !l.data.ready && !l.data.busy { self.read_local() } }
                }
                let (s, x) = (self.bars[here].screen, self.bars[here].anchor(&from));
                let lift = self.lift();
                let began = Instant::now();
                if let Ok(mut b) = Bubble::new(&self.st, s, k, from, x, lift) {
                    let _ = b.draw(&self.st, 0.0);
                    b.glass.show(true);
                    self.clocked("bubble", began);
                    let h = b.glass.hwnd;
                    self.bubble = Some(b);
                    self.give_keys(h);
                    self.clocked("bubble, with keyboard", began);
                }
            }
            Act::Month(n) => if let Some(b) = &mut self.bubble { b.month = if n == 0 { 0 } else { (b.month + n).clamp(-1200, 1200) }; b.touch() },
            Act::Day(n) => if let Some(b) = &mut self.bubble {
                let ((y, m, _), (ty, tm, _)) = (crate::core::month::civil(n), status::today());
                b.month = (y - ty) * 12 + m as i32 - tm as i32;
                b.seen = super::almanac::Seen { day: (n != super::almanac::now_day()).then_some(n), ..b.seen };
                b.touch()
            },
            Act::More(t) => if let Some(b) = &mut self.bubble { b.seen.full = b.seen.full.is_none().then_some(t); b.touch() },
            Act::Tradition(t) => { self.st.local.choice.shown = Some(t); self.st.save(); if let Some(b) = &mut self.bubble { b.seen.full = None; b.touch() } }
            Act::Local(c) => {
                self.st.local.choose(*c);
                self.st.save();
                self.read_local();
                self.fit_bubble();
                if let Some(c) = &mut self.custom { c.dirty = true }
            }
            Act::FindPlace(s) => { self.st.local.found = None; let _ = self.local.0.send(local::Ask::Find(s)); }
            Act::CustomLocal => { self.act(Act::Custom, Some(here)); if let Some(c) = &mut self.custom { c.local() } }
            Act::Dismiss(id) => { self.st.notes.retain(|n| n.id != id); self.fit_bubble(); self.tell_notes(notes::Ask::Remove(id)) }
            Act::ClearNotes => { self.st.notes.clear(); self.fit_bubble(); self.tell_notes(notes::Ask::Clear) }
            Act::OpenNote(id) => {
                let Some(n) = self.st.notes.iter().find(|n| n.id == id).cloned() else { return };
                self.close();
                if !n.icon.is_empty() { apps::open(&n.icon, apps::How::Normal) }
                self.tell_notes(notes::Ask::Remove(id));
            }
            Act::Card(key, p) => {
                let Some((c, over)) = self.cards.app_of(&key).map(|(c, o)| (c.clone(), o)) else { return };
                if !over { self.tell_notes(notes::Ask::Press(key.clone(), p)) }
                else if p == Press::Open && !c.icon.is_empty() { apps::open(&c.icon, apps::How::Normal) }
                self.cards.drop(&key);
                self.pressed.push(key);
            }
            Act::Pick(p) => { if self.st.view == View::Pc { self.st.view = View::Short } self.st.choose(Some(p)); self.fit_bubble(); self.redraw() }
            Act::View(v) => { self.st.view = v; self.fit_bubble() }
            Act::Panel(p) => { self.close(); let s = self.bars[here].screen; let _ = self.ask.send(shell::Ask::Open(p, s.all.left + 4, s.main)); }
            Act::App(id, how) => self.press_app(&id, how, here),
            Act::Tray(k, c) => {
                let mut p = POINT::default();
                unsafe { let _ = GetCursorPos(&mut p); }
                if let Some(i) = self.st.tray.iter().find(|i| i.i.key == k) { tray::click(&i.i, c, p.x, p.y) }
                // many programs open on a double click only, so the hidden icons wait for a second one;
                // a program that comes forward on the first takes the keyboard, and that closes them
                if c != tray::Click::Left || bar.is_some() { self.menu = None }
                self.tip = None;
            }
            Act::HiddenIcons => {
                if self.menu.take().is_some() || self.menu_closed.is_some_and(|t| t.elapsed().as_millis() < 250) { return }
                let (s, p) = self.above(here, &Hit::Hidden);
                self.open_menu(Body::Icons, s, p, false);
            }
            Act::MoreApps => {
                let seen = self.bars[here].spots().iter().filter(|s| matches!(&s.1, Hit::App(a) if self.st.groups.iter().any(|g| g.id == *a))).count();
                let v = self.st.groups.iter().skip(seen).map(|g| Item::Do { text: g.name.clone(), pic: Pic::App(g.id.clone(), g.exe.clone(), g.wins.first().map_or(0, |w| w.hwnd)), act: Act::App(g.id.clone(), How::Click) }).collect();
                let (s, p) = self.above(here, &Hit::More);
                self.open_menu(Body::List(v), s, p, false);
            }
            Act::AppMenu(id, from_start) => {
                let v = self.app_menu(&id, from_start);
                if from_start {
                    let mut c = POINT::default();
                    unsafe { let _ = GetCursorPos(&mut c); }
                    let s = self.parent().1;
                    self.act(Act::MenuAt(v, ((c.x - s.all.left) as f32 / s.scale, (c.y - s.all.top) as f32 / s.scale)), bar)
                } else {
                    let (s, p) = self.above(here, &Hit::App(id));
                    self.open_menu(Body::List(v), s, p, false);
                }
            }
            Act::MenuAt(v, (x, y)) => {
                let s = self.parent().1;
                let h = v.iter().map(Item::h).sum::<f32>() + 12.0;
                // upwards when there is no room below
                let room = s.size().1 - FOOT;
                self.open_menu(Body::List(v), s, Place { x: x + 90.0, bottom: if y + h > room { y } else { y + h } }, true);
            }
            Act::File(FileDo::Copy, f) => { self.menu = None; files::copy_file(&f); if let Some(x) = &mut self.find { x.say("Copied. Paste it where you want it.") } self.back() }
            Act::File(FileDo::CopyPath, f) => { self.menu = None; files::copy_text(&f); if let Some(x) = &mut self.find { x.say("Path copied") } self.back() }
            Act::File(w, f) => { self.close(); match w { FileDo::With => files::open_with(&f), FileDo::Bin => files::bin(&f), _ => files::properties(&f) } }
            Act::Field(w) => { self.menu = None; if let Some(f) = &mut self.find { f.edit(w, &self.st) } self.back() }
            Act::BarMenu => {
                let mut c = POINT::default();
                unsafe { let _ = GetCursorPos(&mut c); }
                let r = self.bars[here].screen;
                let (s, p) = self.above_bar(here, (c.x - r.all.left) as f32 / r.scale);
                let v = vec![Item::new("Task Manager", "\u{E9D9}", Act::Open(apps::task_manager())), Item::new("Bubble Bar settings", "\u{E713}", Act::Custom), Item::Line, Item::new("Close Bubble Bar", "\u{E711}", Act::Quit)];
                self.open_menu(Body::List(v), s, p, false);
            }
            Act::PowerMenu => {
                let (x, y) = self.start.power_place();
                let s = self.start.screen();
                let v = [("Lock", "\u{E72E}", Power::Lock), ("Sleep", "\u{E708}", Power::Sleep), ("Restart", "\u{E777}", Power::Restart), ("Sign out", "\u{F3B1}", Power::SignOut), ("Switch user", "\u{E748}", Power::SwitchUser)].map(|(t, g, p)| Item::new(t, g, Act::Power(p))).to_vec();
                self.open_menu(Body::List(v), s, Place { x, bottom: y }, true);
            }
            Act::Open(t) => { self.close(); apps::open(&t, apps::How::Normal) }
            Act::OpenAdmin(t) => { self.close(); apps::open(&t, apps::How::Admin) }
            Act::RunBox => { self.close(); shell::win_plus(VK_R) }
            Act::FindFiles(q) => { self.close(); self.open_find(&q) }
            Act::Reveal(f) => { self.close(); files::reveal(&f) }
            Act::Pin(id) => { self.menu = None; self.st.pin(&id, true); self.redraw(); self.back() }
            Act::Unpin(id) => { self.menu = None; self.st.pin(&id, false); self.redraw(); self.back() }
            Act::StartPin(id) => { self.menu = None; self.st.start_pin(&id, true); self.back() }
            Act::StartUnpin(id) => { self.menu = None; self.st.start_pin(&id, false); self.back() }
            Act::Move(id, to) => { self.st.move_app(&id, to); self.redraw() }
            Act::Window(h) => { self.close(); wins::show(h) }
            Act::CloseWindow(h) => wins::close(h),
            Act::CloseApp(id) => { self.close(); if let Some(g) = self.st.group(&id) { for w in &g.wins { wins::close(w.hwnd) } } }
            Act::CloseHeavy(f) => {
                for h in self.st.windows_of(&f) { wins::close(h) }
                // look again once it has had time to end
                self.top_due = Instant::now().checked_sub(Duration::from_millis(2500));
            }
            Act::Volume(v) => { self.volume.nudge(v); self.st.volume = self.volume.get(); self.redraw() }
            Act::Mute => { self.volume.mute(); self.st.volume = self.volume.get(); self.redraw() }
            Act::Power(p) => { self.close(); power(p, self.opt.dry) }
            Act::CloseMenu => { if self.menu.as_ref().is_some_and(|m| m.child) { self.menu = None; let h = self.parent().0; self.give_keys(h) } else { self.close() } }
            Act::Quit => self.quit = true,
            Act::Custom => {
                self.close();
                if self.custom.is_none() {
                    let lift = self.lift();
                    let Ok(mut c) = Custom::new(&self.st, self.bars[here].screen, lift) else { return };
                    let _ = c.draw(&self.st, 0.0);
                    c.glass.show(true);
                    self.custom = Some(c);
                }
                if let Some(h) = self.custom.as_ref().map(|c| c.glass.hwnd) { self.give_keys(h) }
            }
            Act::CloseCustom => self.custom = None,
            Act::Prefs(p, keep) => {
                self.st.set_prefs(p);
                self.set_notes();
                keys::MENU.store(p.on(Switch::Keys), Relaxed);
                if keep { self.st.save() }
                self.redraw();
                self.start.dirty = true;
                if let Some(c) = &mut self.custom { c.dirty = true }
            }
            Act::Tide(a) => { let _ = self.links.0.send(a); }
            Act::Source(p) => { self.st.choose(p); self.redraw(); if let Some(c) = &mut self.custom { c.dirty = true } }
        }
    }
    fn open_find(&mut self, text: &str) {
        let s = self.bars[self.here()].screen;
        let began = Instant::now();
        if self.find.as_ref().is_none_or(|f| !f.fits(&self.st, s)) { self.find = Find::new(&self.st, s, self.files.0.clone()).ok() }
        let Some(f) = &mut self.find else { return };
        let _ = f.show(&self.st, text);
        let h = f.glass.hwnd;
        self.clocked("search", began);
        self.give_keys(h);
        self.clocked("search, with keyboard", began);
    }
    /// How long something took to appear, printed in timed test runs.
    fn clocked(&self, what: &str, since: Instant) { if self.opt.seconds.is_some() { println!("{what}: {:.1} ms", since.elapsed().as_secs_f32() * 1000.0) } }
    /// The panel a menu was opened over, and its screen.
    fn parent(&self) -> (HWND, Screen) { match self.find.as_ref().filter(|f| f.open) { Some(f) => (f.glass.hwnd, f.screen()), None => (self.start.glass.hwnd, self.start.screen()) } }
    fn back(&mut self) {
        if self.start.open { self.start.refresh(&self.st, false) } else if self.find.as_ref().is_none_or(|f| !f.open) { return }
        let h = self.parent().0;
        self.give_keys(h);
    }

    fn press_app(&mut self, id: &str, how: How, bar: usize) {
        let Some(g) = self.st.group(id).cloned() else { return };
        self.close();
        let new = how != How::Click || g.wins.is_empty();
        if new {
            let target = if self.st.app(id).is_some() || g.exe.is_empty() { g.id.clone() } else { g.exe.clone() };
            apps::open(&target, if how == How::Admin { apps::How::Admin } else { apps::How::Normal });
            if let Some(b) = self.bars.get_mut(bar) { b.hop(id) }
            return;
        }
        if let [w] = g.wins.as_slice() {
            if w.hwnd == self.st.front && !w.min { wins::minimise(w.hwnd) } else { wins::show(w.hwnd); if let Some(b) = self.bars.get_mut(bar) { b.hop(id) } }
            return;
        }
        let (s, x) = (self.bars[bar].screen, self.bars[bar].anchor(&Hit::App(id.into())));
        self.open_preview(s, id, x);
    }

    fn app_menu(&self, id: &str, from_start: bool) -> Vec<Item> {
        let g = self.st.group(id);
        let mut v = vec![];
        if !from_start && let Some(g) = g && g.wins.len() > 1 {
            for w in g.wins.iter().take(12) { v.push(Item::Do { text: w.title.clone(), pic: Pic::App(g.id.clone(), g.exe.clone(), w.hwnd), act: Act::Window(w.hwnd) }) }
            v.push(Item::Line);
        }
        let name = g.map(|g| g.name.clone()).or_else(|| self.st.app(id).map(|a| a.name.clone())).unwrap_or_default();
        v.push(Item::Do { text: if from_start { "Open".into() } else { name }, pic: Pic::App(id.into(), g.map(|g| g.exe.clone()).unwrap_or_default(), 0), act: if from_start { Act::Open(id.into()) } else { Act::App(id.into(), How::New) } });
        v.push(Item::new("Run as administrator", "\u{E7EF}", if from_start { Act::OpenAdmin(id.into()) } else { Act::App(id.into(), How::Admin) }));
        v.push(Item::Line);
        if from_start { v.push(if self.st.start_pins.iter().any(|p| p == id) { Item::new("Unpin from Start", "\u{E77A}", Act::StartUnpin(id.into())) } else { Item::new("Pin to Start", "\u{E718}", Act::StartPin(id.into())) }) }
        if !(id == EXPLORER && self.st.files_apart()) { v.push(if self.st.pins.iter().any(|p| p == id) { Item::new("Unpin from bar", "\u{E77A}", Act::Unpin(id.into())) } else { Item::new("Pin to bar", "\u{E718}", Act::Pin(id.into())) }) }
        if !from_start && let Some(g) = g && !g.wins.is_empty() { v.push(Item::new(if g.wins.len() == 1 { "Close window" } else { "Close all windows" }, "\u{E8BB}", Act::CloseApp(id.into()))) }
        v
    }
}

/// Waits for the screen's next frame, so motion is exactly as smooth as the screen allows.
fn next_frame() {
    let t = Instant::now();
    unsafe { DCompositionWaitForCompositorClock(None, 50); }
    // returns at once when the screen is off or the call fails
    if t.elapsed() < Duration::from_micros(300) { std::thread::sleep(Duration::from_millis(4)) }
}

/// Icons the user has set to always show, by program path in lower case.
fn promoted() -> Vec<String> { meters::promoted_icons().into_iter().filter_map(|p| apps::expand(&p)).collect() }

/// The command for each power choice, or None when Windows has a call for it.
fn power_command(p: Power) -> Option<&'static [&'static str]> {
    match p { Power::ShutDown => Some(&["/s", "/hybrid", "/t", "0"]), Power::Restart => Some(&["/r", "/t", "0"]), Power::SignOut => Some(&["/l"]), _ => None }
}
fn power(p: Power, dry: bool) {
    if dry { println!("power: {p:?}"); return }
    unsafe {
        match power_command(p) {
            Some(a) => { let _ = std::process::Command::new("shutdown.exe").args(a).spawn(); }
            None => match p {
                Power::Lock => { let _ = windows::Win32::System::Shutdown::LockWorkStation(); }
                Power::Sleep => { std::thread::spawn(|| windows::Win32::System::Power::SetSuspendState(0, 0, 0)); }
                _ => { let _ = windows::Win32::System::RemoteDesktop::WTSDisconnectSession(None, u32::MAX, false); }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn power_choices_never_force_programs_to_close() {
        for p in [Power::ShutDown, Power::Restart, Power::SignOut, Power::Lock, Power::Sleep, Power::SwitchUser] { assert!(power_command(p).is_none_or(|a| !a.contains(&"/f"))) }
        assert_eq!(power_command(Power::Restart).unwrap()[0], "/r");
        assert_eq!(power_command(Power::ShutDown).unwrap()[0], "/s");
    }
}
