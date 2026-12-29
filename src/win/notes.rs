//! Notifications: what is waiting, what Windows is showing right now, and pressing its buttons.
//! Windows' own pop-up stays where it is, invisible; ours is drawn from what is written on it.
use super::{taskbar, util::*};
use std::sync::{atomic::{AtomicBool, AtomicI64, Ordering::Relaxed}, mpsc::{Receiver, RecvTimeoutError, Sender, channel}};
use std::time::{Duration, Instant};
use windows::{
    UI::Notifications::{KnownNotificationBindings, Management::*, NotificationKinds, UserNotification},
    Win32::{System::{Com::*, Ole::*}, UI::{Accessibility::*, WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow}}},
    core::*,
};

/// One that is waiting. `icon` is the app's id.
#[derive(Clone, Debug, PartialEq)]
pub struct Note { pub id: u32, pub app: String, pub icon: String, pub title: String, pub body: String, pub at: i64 }
/// One that Windows is showing now.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Card { pub key: Vec<i32>, pub app: String, pub icon: String, pub title: String, pub body: String, pub buttons: Vec<String>, pub typing: bool }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press { Open, Away, Button(usize) }

pub enum News { Allowed(bool), List(Vec<Note>), Cards(Vec<Card>) }
/// `Look` is sent when Windows' pop-up appears.
pub enum Ask { Look, List, Remove(u32), Clear, Press(Vec<i32>, Press) }

/// Windows' pop-up has something we could not read, so it must be seen.
pub static REVEAL: AtomicBool = AtomicBool::new(false);
/// When the reader last came round.
static BEAT: AtomicI64 = AtomicI64::new(0);
pub fn alive() -> bool { now() - BEAT.load(Relaxed) < 40 }

pub fn start(tell: Sender<News>, wake: Wake) -> Sender<Ask> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let _ = run(rx, tell, wake);
        // without a reader, Windows' own must be seen again
        BEAT.store(0, Relaxed);
    });
    tx
}

/// How long to try to read a pop-up before showing Windows' own.
const PATIENCE: Duration = Duration::from_millis(900);

fn run(rx: Receiver<Ask>, tell: Sender<News>, wake: Wake) -> Result<()> {
    let l = UserNotificationListener::Current()?;
    let mut ok = l.GetAccessStatus()?;
    if ok == UserNotificationListenerAccessStatus::Unspecified { ok = l.RequestAccessAsync()?.join()? }
    let ok = ok == UserNotificationListenerAccessStatus::Allowed;
    let say = |n: News| { let r = tell.send(n).is_ok(); wake.now(); r };
    if !say(News::Allowed(ok)) || !ok { return Ok(()) }
    let ui: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
    let (mut list, mut cards): (Vec<Note>, Vec<Card>) = (vec![], vec![]);
    let mut listed: Option<Instant> = None;
    let mut up: Option<Instant> = None;
    loop {
        BEAT.store(now(), Relaxed);
        if listed.is_none_or(|t| t.elapsed() >= Duration::from_secs(20)) {
            listed = Some(Instant::now());
            if let Ok(v) = waiting(&l) && v != list { list = v; if !say(News::List(list.clone())) { return Ok(()) } }
        }
        let showing = taskbar::popup_up();
        let mut next = Duration::from_secs(20);
        if showing {
            let since = *up.get_or_insert_with(Instant::now);
            let mut v = read(&ui).unwrap_or_default();
            for c in &mut v { c.icon = list.iter().find(|n| n.app == c.app).map(|n| n.icon.clone()).unwrap_or_default() }
            if v.is_empty() && cards.is_empty() {
                next = Duration::from_millis(30);
                if since.elapsed() >= PATIENCE && !REVEAL.swap(true, Relaxed) { taskbar::show_popup() }
            } else {
                next = Duration::from_millis(200);
                if v != cards {
                    // a new one is in the list as well by now
                    if v.iter().any(|c| !cards.iter().any(|o| o.key == c.key)) { listed = None; next = Duration::from_millis(30) }
                    cards = v;
                    if !say(News::Cards(cards.clone())) { return Ok(()) }
                }
            }
        } else {
            up = None;
            if REVEAL.swap(false, Relaxed) { wake.now() }
            if !cards.is_empty() { cards.clear(); if !say(News::Cards(vec![])) { return Ok(()) } }
        }
        match rx.recv_timeout(next) {
            Ok(Ask::Look) => { up.get_or_insert_with(Instant::now); }
            Ok(Ask::List) => listed = None,
            Ok(Ask::Remove(id)) => { let _ = l.RemoveNotification(id); listed = None }
            Ok(Ask::Clear) => { let _ = l.ClearNotifications(); listed = None }
            Ok(Ask::Press(key, p)) => { press(&ui, &key, p); }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

/// Everything in Windows' notification centre, newest first.
fn waiting(l: &UserNotificationListener) -> Result<Vec<Note>> {
    let kind = KnownNotificationBindings::ToastGeneric()?;
    let one = |n: &UserNotification| -> Result<Note> {
        let info = n.AppInfo().ok();
        let app = info.as_ref().and_then(|a| a.DisplayInfo().and_then(|d| d.DisplayName()).ok()).map(|s| s.to_string_lossy()).unwrap_or_default();
        let icon = info.and_then(|a| a.AppUserModelId().ok()).map(|s| s.to_string_lossy()).unwrap_or_default();
        let mut words: Vec<String> = vec![];
        if let Ok(v) = n.Notification().and_then(|n| n.Visual()).and_then(|v| v.GetBinding(&kind)).and_then(|b| b.GetTextElements()) { for t in v { if let Ok(s) = t.Text() { let s = s.to_string_lossy(); if !s.trim().is_empty() { words.push(s.trim().to_string()) } } } }
        let title = if words.is_empty() { String::new() } else { words.remove(0) };
        Ok(Note { id: n.Id()?, app, icon, title, body: words.join("\n"), at: n.CreationTime().map_or(0, |t| t.unix_secs()) })
    };
    let mut v: Vec<Note> = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?.into_iter().filter_map(|n| one(&n).ok()).collect();
    v.sort_by_key(|n| std::cmp::Reverse((n.at, n.id)));
    Ok(v)
}

/// The notifications on Windows' pop-up, top to bottom, each with the element it was read from.
fn find(ui: &IUIAutomation) -> Result<Vec<(Card, IUIAutomationElement, Vec<IUIAutomationElement>, Option<IUIAutomationElement>)>> {
    let Some(h) = taskbar::popup() else { return Ok(vec![]) };
    unsafe {
        let want = ui.CreateCacheRequest()?;
        for p in [UIA_AutomationIdPropertyId, UIA_NamePropertyId, UIA_ClassNamePropertyId, UIA_ControlTypePropertyId, UIA_RuntimeIdPropertyId] { want.AddProperty(p)? }
        let any = ui.CreateTrueCondition()?;
        let text = |b: Result<BSTR>| b.map(|b| String::from_utf16_lossy(&b)).unwrap_or_default();
        let root = ui.ElementFromHandle(h)?;
        let tops = root.FindAllBuildCache(TreeScope_Descendants, &ui.CreatePropertyCondition(UIA_ClassNamePropertyId, &windows::Win32::System::Variant::VARIANT::from("FlexibleToastView"))?, &want)?;
        let mut v = vec![];
        for i in 0..tops.Length()? {
            let e = tops.GetElement(i)?;
            let key = ids(&e);
            let mut c = Card { key, ..Default::default() };
            let (mut words, mut verbs, mut away) = (vec![], vec![], None);
            let all = e.FindAllBuildCache(TreeScope_Descendants, &any, &want)?;
            for j in 0..all.Length()? {
                let x = all.GetElement(j)?;
                let (id, name, kind) = (text(x.CachedAutomationId()), text(x.CachedName()), x.CachedControlType()?);
                match id.as_str() {
                    "SenderName" => c.app = name,
                    "Title" => c.title = name,
                    "VerbButton" => { c.buttons.push(name); verbs.push(x) }
                    "DismissButton" => away = Some(x),
                    "VerbText" | "SettingsButton" => {}
                    _ if kind == UIA_EditControlTypeId => c.typing = true,
                    _ if kind == UIA_TextControlTypeId && !name.trim().is_empty() => words.push(name.trim().to_string()),
                    _ => {}
                }
            }
            c.body = words.join("\n");
            // a reply needs a place to type; that is in the app itself
            if c.typing { c.buttons.clear(); verbs.clear() }
            if !(c.title.is_empty() && c.body.is_empty()) { v.push((c, e, verbs, away)) }
        }
        Ok(v)
    }
}
fn read(ui: &IUIAutomation) -> Result<Vec<Card>> { Ok(find(ui)?.into_iter().map(|x| x.0).collect()) }

/// A number list that stays the same for as long as the element exists.
unsafe fn ids(e: &IUIAutomationElement) -> Vec<i32> {
    unsafe {
        let Ok(a) = e.GetRuntimeId() else { return vec![] };
        let n = SafeArrayGetUBound(a, 1).unwrap_or(-1);
        let v = (0..=n).map(|i| { let mut x = 0i32; let _ = SafeArrayGetElement(a, &i, (&raw mut x).cast()); x }).collect();
        let _ = SafeArrayDestroy(a);
        v
    }
}

fn press(ui: &IUIAutomation, key: &[i32], p: Press) -> bool {
    let Ok(v) = find(ui) else { return false };
    let Some((_, e, verbs, away)) = v.into_iter().find(|c| c.0.key == key) else { return false };
    let Some(e) = (match p { Press::Open => Some(e), Press::Away => away, Press::Button(n) => verbs.into_iter().nth(n) }) else { return false };
    unsafe {
        // the click was on us, so we may pass on the right to come to the front
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).and_then(|i| i.Invoke()).is_ok()
    }
}
