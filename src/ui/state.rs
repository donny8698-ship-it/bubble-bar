//! Everything the windows show, kept in one place.
use crate::{
    win::connect::Link,
    core::{past::Past, prefs::{Choice, Level, Prefs, Switch}, search, tide::{self, Provider, Reading}, tree::{self, Node}},
    win::{apps::App, glass::*, icons::{self, Image}, local::{self, Local}, meters::{self, Heavy, Load}, notes::Note, recent, shell, status::*, tray, util::*, windows::Win},
};
use super::board;
use serde_json::{Value, json};
use std::{cell::RefCell, collections::HashMap, sync::mpsc::{Receiver, Sender, channel}};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

#[derive(Clone, Debug, PartialEq)]
pub struct Group { pub id: String, pub name: String, pub exe: String, pub wins: Vec<Win>, pub pinned: bool, pub flash: bool }

struct IconAsk { key: String, exe: String, hwnd: isize }
/// Icons, fetched in the background the first time each is drawn.
pub struct Images { have: RefCell<HashMap<String, Option<ID2D1Bitmap1>>>, ask: Sender<IconAsk>, got: Receiver<(String, Option<Image>)>, /** The one large picture in use, by its key. */ large: RefCell<(String, Option<ID2D1Bitmap1>)>, ask_large: Sender<(String, String, bool)> }
impl Images {
    fn new(wake: Wake) -> Self {
        let (ask, todo) = channel::<IconAsk>();
        let (send, got) = channel();
        let (ask_large, larges) = channel::<(String, String, bool)>();
        let tell = send.clone();
        // apart from the small ones: a picture of a long video can take a while
        std::thread::spawn(move || {
            unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED); }
            while let Ok(mut a) = larges.recv() {
                while let Ok(n) = larges.try_recv() { a = n }
                let i = a.2.then(|| icons::large(&a.1, 192)).flatten().or_else(|| icons::load(&a.1, 192));
                if tell.send((a.0, i)).is_err() { return }
                wake.now();
            }
        });
        std::thread::spawn(move || {
            unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED); }
            while let Ok(a) = todo.recv() {
                let i = a.key.strip_prefix("file:").map_or_else(|| if a.key.starts_with("ext:") { None } else { icons::load(&a.key, 56) }, |p| icons::load(p, 56))
                    .or_else(|| (a.hwnd != 0).then(|| icons::from_window(a.hwnd)).flatten())
                    .or_else(|| (!a.exe.is_empty()).then(|| icons::load(&a.exe, 56)).flatten());
                if send.send((a.key, i)).is_err() { return }
                wake.now();
            }
        });
        Self { have: Default::default(), ask, got, large: Default::default(), ask_large }
    }
    /// A large picture of an app or file; `inside` asks for what a picture or film shows.
    pub fn large(&self, target: &str, inside: bool) -> Option<ID2D1Bitmap1> {
        let mut l = self.large.borrow_mut();
        let key = format!("large:{target}");
        if l.0 != key { *l = (key.clone(), None); let _ = self.ask_large.send((key, target.into(), inside)); }
        l.1.clone()
    }
    /// Lets go of the pictures of single files, which the search window collects by the hundred.
    pub fn tidy(&self) { self.have.borrow_mut().retain(|k, _| !k.starts_with("file:")); *self.large.borrow_mut() = Default::default() }
    pub fn get(&self, key: &str, exe: &str, hwnd: isize) -> Option<ID2D1Bitmap1> {
        if let Some(i) = self.have.borrow().get(key) { return i.clone() }
        self.have.borrow_mut().insert(key.into(), None);
        let _ = self.ask.send(IconAsk { key: key.into(), exe: exe.into(), hwnd });
        None
    }
    /// None when nothing has arrived, else whether the bar can be showing any of it.
    fn collect(&self, g: &Gfx) -> Option<bool> {
        let mut any = None;
        while let Ok((k, i)) = self.got.try_recv() {
            *any.get_or_insert(false) |= !["large:", "file:", "ext:"].iter().any(|x| k.starts_with(x));
            let b = i.and_then(|i| g.bitmap(i.w, i.h, &i.px).ok());
            if k.starts_with("large:") { let mut l = self.large.borrow_mut(); if l.0 == k { l.1 = b } } else { self.have.borrow_mut().insert(k, b); }
        }
        any
    }
}

/// File Explorer's id. It has a button of its own beside Start.
pub const EXPLORER: &str = "Microsoft.Windows.Explorer";

pub struct TrayIcon { pub i: tray::Icon, pub image: Option<ID2D1Bitmap1>, pub shown: bool }

pub struct State {
    pub g: Gfx,
    pub theme: Theme,
    pub look: Look,
    pub prefs: Prefs,
    pub images: Images,
    pub groups: Vec<Group>,
    /// File Explorer and its windows, when it is not among the apps.
    pub files: Group,
    pub notes: Vec<Note>,
    /// Whether Windows lets us read notifications; none until it has answered.
    pub notes_ok: Option<bool>,
    /// Notifications that came since the list was last opened.
    pub unread: usize,
    /// The chosen place and traditions, and what was loaded for them.
    pub local: Local,
    pub week: board::Week,
    order: Vec<String>,
    pub pins: Vec<String>,
    pub start_pins: Vec<String>,
    wins: Vec<Win>,
    flashing: Vec<isize>,
    pub front: isize,
    pub load: Load,
    pub cpu: (String, u32),
    pub top: Vec<Heavy>,
    pub past: Past,
    /// Which chart is open.
    pub view: super::gauges::View,
    /// False when the past readings could not be opened, so they must not be replaced.
    keep_past: bool,
    pub tide: [Option<Reading>; 3],
    pub links: [Link; 3],
    pick: Option<Provider>,
    pub tray: Vec<TrayIcon>,
    pub shell: shell::Read,
    pub clock: (String, String, String),
    pub language: String,
    pub volume: Option<(f32, bool)>,
    pub net: Net,
    pub battery: Option<(u8, bool)>,
    pub apps: Vec<App>,
    by_id: HashMap<String, usize>,
    by_path: HashMap<String, usize>,
    pub tree: Vec<Node>,
    pub used: Vec<usize>,
    fresh: bool,
    /// False when the settings file could not be opened, so it must not be replaced.
    keep: bool,
    /// Programs behind pins that Windows' app list does not know.
    pin_files: HashMap<String, String>,
}

/// What is in the settings file, and whether it may be written again. One that cannot be understood
/// is set aside as `settings.json.bad`; one that cannot be opened is left alone.
fn load(f: &std::path::Path) -> (Value, bool) {
    let bad = f.with_extension("json.bad");
    for _ in 0..10 {
        let damaged = match std::fs::read_to_string(f) {
            Ok(t) => match serde_json::from_str(t.trim_start_matches('\u{feff}')) { Ok(v) => return (v, true), Err(_) => true },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Value::Null, true),
            Err(e) => e.kind() == std::io::ErrorKind::InvalidData,
        };
        if damaged && std::fs::copy(f, &bad).is_ok() { return (Value::Null, true) }
        // held by another program, such as a backup or virus scanner
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    (Value::Null, false)
}

fn past_file() -> std::path::PathBuf { data_dir().join("past.json") }
pub fn settings_file() -> std::path::PathBuf { data_dir().join("settings.json") }

impl State {
    pub fn new(wake: Wake) -> windows::core::Result<Self> {
        let (s, keep) = load(&settings_file());
        let pin_files = s.get("pin_files").and_then(Value::as_object).map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()).unwrap_or_default();
        let list = |k: &str| -> Option<Vec<String>> { Some(s.get(k)?.as_array()?.iter().filter_map(|v| v.as_str().map(String::from)).collect()) };
        let pins = list("pins");
        let look = look();
        let prefs = Prefs::load(s.get("look"));
        let local = Local::new(local::Choice::load(s.get("local")));
        let (past, keep_past) = load(&past_file());
        Ok(Self {
            g: Gfx::new()?, theme: theme(look, &prefs), look, prefs, images: Images::new(wake), groups: vec![], files: explorer("File Explorer"), notes: vec![], notes_ok: None, unread: 0, local, week: board::week(), order: pins.clone().unwrap_or_default(), fresh: pins.is_none(),
            start_pins: list("start_pins").unwrap_or_default(), pins: pins.unwrap_or_default(), wins: vec![], flashing: vec![], front: 0,
            load: Load::default(), cpu: meters::processor(), top: vec![], past: Past::load(&past, now()), view: Default::default(), keep_past, tide: [None; 3], links: Default::default(),
            pick: s.get("tide").and_then(Value::as_str).and_then(|k| Provider::ALL.into_iter().find(|p| p.key() == k)),
            tray: vec![], shell: Default::default(), clock: clock(), language: language(), volume: None, net: Net::Unknown, battery: battery(),
            apps: vec![], by_id: HashMap::new(), by_path: HashMap::new(), tree: vec![], used: vec![], keep, pin_files,
        })
    }
    pub fn save(&self) {
        if !self.keep { return }
        let t = json!({"pins": self.pins, "start_pins": self.start_pins, "tide": self.pick.map(|p| p.key()), "look": self.prefs.save(), "local": self.local.choice.save(), "pin_files": self.pin_files});
        let _ = write_whole(&settings_file(), &serde_json::to_string_pretty(&t).unwrap_or_default());
    }
    /// Writes the past readings to the disk, which can take a moment.
    pub fn save_past(&self) -> Option<std::thread::JoinHandle<()>> {
        let t = self.keep_past.then(|| self.past.save())?;
        // one at a time: both would write the same new file
        static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        Some(std::thread::spawn(move || { let _turn = TURN.lock(); let _ = write_whole(&past_file(), &t); }))
    }
    pub fn set_tide(&mut self, t: [Option<Reading>; 3]) {
        for (p, r) in Provider::ALL.into_iter().zip(t) { if let Some(r) = r { self.past.read(p, r) } }
        self.tide = t;
    }
    /// The open windows of a program, by its file name. File Explorer is not among them: it is Windows' own desktop.
    pub fn windows_of(&self, file: &str) -> Vec<isize> {
        if file == "explorer.exe" { return vec![] }
        self.wins.iter().filter(|w| w.exe.rsplit('\\').next().is_some_and(|f| f.eq_ignore_ascii_case(file))).map(|w| w.hwnd).collect()
    }
    /// After the graphics card was reset: every picture has to be made again.
    pub fn renew(&mut self) -> windows::core::Result<()> {
        self.g = Gfx::new()?;
        self.images.have.borrow_mut().clear();
        for t in &mut self.tray { t.image = t.i.image.as_ref().and_then(|i| self.g.bitmap(i.w, i.h, &i.px).ok()) }
        Ok(())
    }
    pub fn new_icons(&self) -> Option<bool> { self.images.collect(&self.g) }
    pub fn set_look(&mut self, l: Look) -> bool { if l == self.look { return false } self.look = l; self.theme = theme(l, &self.prefs); true }
    pub fn set_prefs(&mut self, p: Prefs) { self.prefs = p; self.theme = theme(self.look, &p); self.regroup(); }
    pub fn files_apart(&self) -> bool { self.prefs.on(Switch::Files) }
    /// Whose usage was asked for; none means whichever was used last.
    pub fn picked(&self) -> Option<Provider> { self.pick }

    pub fn set_apps(&mut self, apps: Vec<App>) {
        self.by_id = apps.iter().enumerate().map(|(i, a)| (a.id.to_lowercase(), i)).collect();
        self.by_path = apps.iter().enumerate().rev().filter(|(_, a)| !a.path.is_empty()).map(|(i, a)| (a.path.clone(), i)).collect();
        self.tree = tree::build(apps.iter().enumerate().map(|(i, a)| (a.name.clone(), a.folder.clone(), i)));
        self.apps = apps;
        let now = (now() + 11_644_473_600) as f64;
        let mut score: HashMap<usize, f64> = HashMap::new();
        for (id, n, last) in recent::used() {
            if n == 0 || last == 0 { continue }
            let Some(i) = self.find(&id, &crate::win::apps::expand(&id).unwrap_or_default()) else { continue };
            let weeks = ((now - last as f64 / 1e7) / 604_800.0).max(0.0);
            *score.entry(i).or_default() += n as f64 / (1.0 + weeks);
        }
        let mut v: Vec<_> = score.into_iter().collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        self.used = v.into_iter().map(|x| x.0).filter(|i| !self.apps[*i].name.to_lowercase().contains("uninstall")).collect();
        self.regroup();
    }
    pub fn find(&self, id: &str, exe: &str) -> Option<usize> { self.by_id.get(&id.to_lowercase()).or_else(|| self.by_path.get(&exe.to_lowercase())).copied() }
    pub fn app(&self, id: &str) -> Option<&App> { self.find(id, "").map(|i| &self.apps[i]) }
    pub fn app_named(&self, names: &[&str]) -> Option<&App> { names.iter().find_map(|n| self.apps.iter().find(|a| a.name.eq_ignore_ascii_case(n))) }

    fn id_of(&self, w: &Win) -> String {
        if w.exe.to_lowercase().ends_with("\\windows\\explorer.exe") && !self.by_id.contains_key(&w.app.to_lowercase()) { return EXPLORER.into() }
        self.find(&w.app, &w.exe).map(|i| self.apps[i].id.clone()).unwrap_or_else(|| w.app.clone())
    }
    pub fn set_windows(&mut self, w: Vec<Win>) -> bool { self.wins = w; self.regroup() }
    pub fn set_pins(&mut self, p: &[String]) {
        if !self.fresh || p.is_empty() { return }
        // first run: start with what is pinned to the Windows taskbar
        self.fresh = false;
        self.pins = p.to_vec();
        self.start_pins = p.to_vec();
        self.order.retain(|o| !self.pins.contains(o));
        self.order.splice(0..0, p.iter().cloned());
        self.save();
        self.regroup();
    }
    /// True when the bar would look different.
    fn regroup(&mut self) -> bool {
        let ids: Vec<String> = self.wins.iter().map(|w| self.id_of(w)).collect();
        for i in self.pins.iter().chain(ids.iter().rev()) { if !self.order.contains(i) { self.order.push(i.clone()) } }
        self.order.retain(|o| self.pins.contains(o) || ids.contains(o));
        self.flashing.retain(|h| self.wins.iter().any(|w| w.hwnd == *h));
        let mut new: Vec<Group> = self.order.iter().map(|id| {
            let wins: Vec<Win> = self.wins.iter().zip(&ids).filter(|(_, i)| *i == id).map(|(w, _)| w.clone()).collect();
            let exe = wins.first().map(|w| w.exe.clone()).or_else(|| self.pin_files.get(id).cloned()).unwrap_or_default();
            let name = self.app(id).map(|a| a.name.clone()).or_else(|| self.groups.iter().chain([&self.files]).find(|g| g.id == *id && !g.name.is_empty()).map(|g| g.name.clone()))
                .unwrap_or_else(|| if exe.is_empty() { id.clone() } else { meters::nice_name(&exe) });
            let mut wins = wins;
            // keep the order windows were opened in, whichever is in front now
            wins.sort_by_key(|w| w.hwnd);
            Group { id: id.clone(), name, exe, pinned: self.pins.contains(id), flash: wins.iter().any(|w| self.flashing.contains(&w.hwnd)), wins }
        }).collect();
        self.pin_files = new.iter().filter(|g| g.pinned && !g.exe.is_empty() && self.app(&g.id).is_none()).map(|g| (g.id.clone(), g.exe.clone())).collect();
        let mut files = None;
        if self.files_apart() && let Some(i) = new.iter().position(|g| g.id == EXPLORER) { files = Some(new.remove(i)) }
        let files = files.unwrap_or_else(|| explorer(self.app(EXPLORER).map_or("File Explorer", |a| &a.name)));
        let shape = |g: &[Group], f: &Group| g.iter().chain([f]).map(|g| (g.id.clone(), g.wins.len(), g.pinned, g.flash)).collect::<Vec<_>>();
        let changed = shape(&new, &files) != shape(&self.groups, &self.files);
        self.groups = new;
        self.files = files;
        changed
    }
    pub fn set_front(&mut self, h: isize) { self.front = h; self.flashing.retain(|x| *x != h); self.regroup(); }
    pub fn flash(&mut self, h: isize) -> bool { if h == self.front || self.flashing.contains(&h) { return false } self.flashing.push(h); self.regroup() }
    pub fn group(&self, id: &str) -> Option<&Group> { self.groups.iter().find(|g| g.id == id).or_else(|| (id == EXPLORER && self.files_apart()).then_some(&self.files)) }
    pub fn is_front(&self, g: &Group) -> bool { g.wins.iter().any(|w| w.hwnd == self.front) }
    pub fn group_icon(&self, g: &Group) -> Option<ID2D1Bitmap1> { self.images.get(&g.id, &g.exe, g.wins.first().map_or(0, |w| w.hwnd)) }

    pub fn pin(&mut self, id: &str, on: bool) {
        self.pins.retain(|p| p != id);
        if on { self.pins.push(id.into()) }
        self.keep_pin_order();
        self.regroup();
        self.save();
    }
    pub fn start_pin(&mut self, id: &str, on: bool) { self.start_pins.retain(|p| p != id); if on { self.start_pins.push(id.into()) } self.save() }
    pub fn move_app(&mut self, id: &str, to: usize) {
        // places are counted among the apps shown, which can be fewer than those kept in order
        let (Some(from), Some(over)) = (self.groups.iter().position(|g| g.id == id), self.groups.get(to).map(|g| g.id.clone())) else { return };
        if over == id { return }
        self.order.retain(|o| o != id);
        let at = self.order.iter().position(|o| *o == over).unwrap_or(self.order.len());
        self.order.insert((at + (from < to) as usize).min(self.order.len()), id.into());
        self.keep_pin_order();
        self.regroup();
        self.save();
    }
    fn keep_pin_order(&mut self) { self.pins.sort_by_key(|p| self.order.iter().position(|o| o == p).unwrap_or(usize::MAX)) }

    /// True when the bar itself would look different, not just the hidden icons.
    pub fn set_tray(&mut self, v: Vec<tray::Icon>, shown: impl Fn(&tray::Icon) -> bool) -> bool {
        let seen = |t: &[TrayIcon]| (t.iter().any(|i| !i.shown), t.iter().filter(|i| i.shown).map(|i| (i.i.key, i.i.image_no)).collect::<Vec<_>>());
        let before = seen(&self.tray);
        let mut old = std::mem::take(&mut self.tray);
        self.tray = v.into_iter().map(|i| {
            let same = old.iter().position(|o| o.i.key == i.key && o.i.image_no == i.image_no).map(|p| old.swap_remove(p));
            let image = same.and_then(|o| o.image).or_else(|| i.image.as_ref().and_then(|m| self.g.bitmap(m.w, m.h, &m.px).ok()));
            TrayIcon { shown: shown(&i), i, image }
        }).collect();
        before != seen(&self.tray)
    }

    /// The app the Tide button shows: the one chosen, or else the newest reading that still applies.
    pub fn provider(&self) -> Provider {
        let live = |r: &Reading| [r.short, r.week].into_iter().any(|l| tide::shown(l, r.read_at, now()) != tide::Shown::Unknown);
        self.pick.unwrap_or_else(|| Provider::ALL.into_iter().filter_map(|p| self.tide[p as usize].filter(live).map(|r| (r.read_at, p))).max_by_key(|x| x.0).map_or(Provider::Claude, |x| x.1))
    }
    pub fn choose(&mut self, p: Option<Provider>) { self.pick = p; self.save() }
    pub fn provider_app(&self, p: Provider) -> Option<&App> {
        self.app_named(match p { Provider::Claude => &["Claude"], Provider::ChatGpt => &["ChatGPT", "Codex"], Provider::Gemini => &["Gemini", "Antigravity", "Google Antigravity"] })
    }
    pub fn search(&self, q: &str, max: usize) -> Vec<usize> { search::find(&self.apps, |a| &a.name, q, max) }
}

fn explorer(name: &str) -> Group {
    let exe = format!("{}\\explorer.exe", std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()));
    Group { id: EXPLORER.into(), name: name.into(), exe, wins: vec![], pinned: false, flash: false }
}

/// Windows' own accent colour.
pub fn accent() -> (u8, u8, u8) {
    let c = meters::reg_num("Software\\Microsoft\\Windows\\DWM", "AccentColor").unwrap_or(0xFFD4_7800);
    (c as u8, (c >> 8) as u8, (c >> 16) as u8)
}

pub fn theme(l: Look, p: &Prefs) -> Theme {
    let mut t = if match p.choice(Choice::Theme) { 1 => false, 2 => true, _ => l.light } { Theme::light() } else { Theme::dark() };
    let n = p.choice(Choice::Tint);
    if n > 0 {
        let c = super::custom::TINTS.get(n).copied().unwrap_or_else(accent);
        // enough to see the colour, little enough that the text stays easy to read
        let k = if t.dark { 0.42 } else { 0.30 };
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k) as u8;
        t.tint = Color(mix(t.tint.0, c.0), mix(t.tint.1, c.1), mix(t.tint.2, c.2), t.tint.3);
    }
    let s = p.level(Level::Strength);
    t.tint.3 = (t.tint.3 * if s < 0.5 { 0.6 + 0.8 * s } else { 0.5 + s }).min(0.97);
    if l.clear { t } else { t.solid() }
}

pub fn gb(b: u64) -> String {
    let g = b as f64 / (1u64 << 30) as f64;
    if g >= 100.0 { format!("{g:.0} GB") } else if g >= 1.0 { format!("{g:.1} GB") } else { format!("{:.0} MB", b as f64 / 1_048_576.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_damaged_settings_file_is_never_lost() {
        let d = std::env::temp_dir().join(format!("bubble-bar-state-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (f, bad) = (d.join("settings.json"), d.join("settings.json.bad"));
        assert_eq!(load(&f), (Value::Null, true));
        std::fs::write(&f, "\u{feff}{\"pins\":[\"A\"]}").unwrap();
        assert_eq!(load(&f), (json!({"pins": ["A"]}), true));
        assert!(!bad.exists());
        for text in [&b"{\"pins\":[\"A\"],}"[..], &b"\xff\xfe{\x00}"[..], b""] {
            std::fs::write(&f, text).unwrap();
            assert_eq!(load(&f), (Value::Null, true));
            assert_eq!(std::fs::read(&bad).unwrap(), text);
        }
        // a folder in its place stands in for a file that cannot be opened
        std::fs::remove_file(&f).unwrap();
        std::fs::create_dir(&f).unwrap();
        assert_eq!(load(&f), (Value::Null, false));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
