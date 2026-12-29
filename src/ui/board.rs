//! What is in the notification bubble and the widgets bubble.
use super::{bar::{level_color, rings}, bubble::Say, gauges::{self, fuel}, state::*, *};
use crate::{core::{month, prefs::Choice}, win::{glass::*, media::Do, notes::Note, status::{month_name, today, week_days, when}, util::now}};

pub const NOTES_W: f32 = 388.0;
pub const WIDGETS_W: f32 = 612.0;
const PAD: f32 = 16.0;
const HEAD: f32 = 40.0;
const CAL: f32 = 224.0;

/// Height of one notification's text part, and of its whole card.
pub fn note_height(g: &Gfx, title: &str, body: &str, w: f32) -> f32 {
    let b = if body.is_empty() { 0.0 } else { g.tall(body, 13.0, w - 46.0).min(54.0) + 2.0 };
    20.0 + if title.is_empty() { 0.0 } else { 20.0 } + b
}
/// Picture, app and time, title and text.
#[allow(clippy::too_many_arguments)]
pub fn note(d: &Pen, st: &State, r: Rect, app: &str, icon: &str, time: &str, title: &str, body: &str) {
    let t = &st.theme;
    match (!icon.is_empty()).then(|| st.images.get(icon, "", 0)).flatten() { Some(b) => d.image(&b, Rect::new(r.x, r.y + 3.0, 32.0, 32.0), 1.0), None => d.icon("\u{EA8F}", Rect::new(r.x, r.y + 3.0, 32.0, 32.0), 20.0, t.dim) }
    let (x, w) = (r.x + 46.0, r.w - 46.0);
    let n = d.g.measure(app, 12.0, false).ceil().min(w - 110.0) + 1.0;
    d.text(app, Rect::new(x, r.y, n, 18.0), 12.0, false, t.dim, Align::Left);
    d.text(time, Rect::new(x + n + 9.0, r.y, w - n - 36.0, 18.0), 12.0, false, t.dim.fade(0.85), Align::Left);
    let mut y = r.y + 19.0;
    if !title.is_empty() { d.text(title, Rect::new(x, y, w, 20.0), 14.0, true, t.ink, Align::Left); y += 20.0 }
    if !body.is_empty() { d.wrapped(body, Rect::new(x, y, w, 54.0), 13.0, t.ink.fade(0.92)) }
}
pub fn time_of(unix: i64) -> String { if unix == 0 || now() - unix < 60 { "now".into() } else { when(unix, now()) } }

const GAP: f32 = 8.0;
fn card(st: &State, n: &Note) -> f32 { note_height(&st.g, &n.title, &n.body, NOTES_W - 2.0 * PAD - 26.0) + 22.0 }
/// How many notifications the list goes back.
const MOST: usize = 40;
pub fn notes_height(st: &State) -> f32 {
    let list: f32 = st.notes.iter().take(MOST).map(|n| card(st, n) + GAP).sum();
    PAD + HEAD + if st.notes.is_empty() { 64.0 } else { list } + CAL + PAD
}

/// The part of the notifications bubble that scrolls. The calendar below it stays in view.
fn shelf(r: Rect) -> Rect { Rect::new(r.x + PAD, r.y + PAD + HEAD, r.w - 2.0 * PAD, r.h - 2.0 * PAD - HEAD - CAL - GAP + 4.0) }
/// Where the line for scrolling is, in the margin beside the cards, and how long the list is.
/// `full` is the height the bubble would need to show everything.
pub fn rail(r: Rect, full: f32) -> (Rect, f32) { let l = shelf(r); (Rect { w: l.w + 13.0, ..l }, l.h + (full - r.h).max(0.0)) }

#[allow(clippy::too_many_arguments)]
pub fn notes(d: &Pen, st: &State, r: Rect, scroll: f32, by: i32, hover: Option<&Act>, say: &mut Say) {
    let t = &st.theme;
    let w = r.w - 2.0 * PAD;
    d.text("Notifications", Rect::new(r.x + PAD + 6.0, r.y + PAD, 200.0, 28.0), 15.0, true, t.ink, Align::Left);
    if !st.notes.is_empty() { say.button(d, t, Rect::new(r.x + r.w - PAD - 86.0, r.y + PAD, 86.0, 28.0), "Clear all", Act::ClearNotes, hover) }
    let cal = Rect::new(r.x + PAD, r.y + r.h - PAD - CAL, w, CAL);
    let list = shelf(r);
    if st.notes.is_empty() {
        if st.notes_ok == Some(false) {
            d.wrapped("Windows has not allowed Bubble Bar to show notifications.", Rect::new(list.x + 6.0, list.y, w - 126.0, 40.0), 13.0, t.dim);
            say.button(d, t, Rect::new(list.x + w - 108.0, list.y + 4.0, 108.0, 30.0), "Open settings", Act::Open("ms-settings:privacy-notifications".into()), hover);
        } else { d.text("Nothing new", Rect::new(list.x, list.y, w, 48.0), 13.0, false, t.dim, Align::Center) }
    }
    say.clip = Some(list);
    d.clipped(list, || {
        let mut y = list.y - scroll;
        for n in st.notes.iter().take(MOST) {
            let c = Rect::new(list.x, y, w, card(st, n));
            y += c.h + GAP;
            if c.y > list.y + list.h || c.y + c.h < list.y { continue }
            let act = Act::OpenNote(n.id);
            let out = Act::Dismiss(n.id);
            d.fill(c, 18.0, if hover == Some(&act) || hover == Some(&out) { t.hover } else { t.sheet });
            say.spot(c, &format!("{}, {}", n.app, n.title), act);
            note(d, st, Rect::new(c.x + 13.0, c.y + 11.0, c.w - 26.0, c.h), &n.app, &n.icon, &time_of(n.at), &n.title, &n.body);
            say.round(d, t, Rect::new(c.x + c.w - 32.0, c.y + 8.0, 22.0, 22.0), "\u{E711}", 9.0, "Remove", out, hover);
        }
    });
    say.clip = None;
    calendar(d, st, cal, 18.0, by, hover, say);
}

fn calendar(d: &Pen, st: &State, r: Rect, round: f32, by: i32, hover: Option<&Act>, say: &mut Say) {
    let t = &st.theme;
    let (y, m, day) = today();
    let (y, m) = month::moved(y, m, by);
    d.fill(r, round, t.sheet);
    let title = Rect::new(r.x + 16.0, r.y + 9.0, r.w - 100.0, 26.0);
    d.text(&month_name(y, m), title, 13.5, true, t.ink, Align::Left);
    if by != 0 { say.spot(title, "Back to this month", Act::Month(0)) }
    say.round(d, t, Rect::new(r.x + r.w - 72.0, r.y + 9.0, 28.0, 26.0), "\u{E76B}", 10.0, "Month before", Act::Month(-1), hover);
    say.round(d, t, Rect::new(r.x + r.w - 42.0, r.y + 9.0, 28.0, 26.0), "\u{E76C}", 10.0, "Month after", Act::Month(1), hover);
    let (first, names) = &st.week;
    let step = (r.w - 24.0) / 7.0;
    let cell = |i: usize, row: f32| Rect::new(r.x + 12.0 + (i % 7) as f32 * step, r.y + 38.0 + row * 26.0, step, 26.0);
    for (i, n) in names.iter().enumerate() { d.text(n, cell(i, 0.0), 11.5, false, t.dim, Align::Center) }
    for (i, (n, own)) in month::grid(y, m, *first).into_iter().enumerate() {
        let c = cell(i, 1.0 + (i / 7) as f32);
        let now = own && by == 0 && n == day;
        let (cx, cy) = c.mid();
        if now { d.dot(cx, cy, 12.5, t.accent) }
        d.text(&n.to_string(), c, 12.5, now, if now { if t.dark { Color(4, 18, 31, 1.0) } else { Color(255, 255, 255, 1.0) } } else if own { t.ink } else { t.dim.fade(0.55) }, Align::Center);
    }
}
/// Names of the days in the user's language, and the day the week starts on.
pub type Week = (u32, [String; 7]);
pub fn week() -> Week { week_days() }

const TOP: f32 = 140.0;
const LOW: f32 = CAL + 10.0;
pub const WIDGETS_H: f32 = PAD + TOP + 10.0 + LOW + PAD;

pub fn widgets(d: &Pen, st: &State, r: Rect, by: i32, hover: Option<&Act>, say: &mut Say) {
    let t = &st.theme;
    let col = (r.w - 2.0 * PAD - 50.0) / 6.0;
    let tile = |c: usize, n: usize, y: f32, h: f32| { let q = Rect::new(r.x + PAD + c as f32 * (col + 10.0), r.y + y, n as f32 * col + (n - 1) as f32 * 10.0, h); d.fill(q, 20.0, t.sheet); q };
    // weather, as Windows gives it
    let q = tile(0, 2, PAD, TOP);
    let head = |q: Rect, s: &str| d.text(s, Rect::new(q.x + 16.0, q.y + 12.0, q.w - 32.0, 18.0), 12.5, true, t.dim, Align::Left);
    head(q, "Weather");
    let (temp, words) = split_weather(st.shell.weather.as_deref().unwrap_or(""));
    if temp.is_empty() { d.wrapped("Nothing from Windows yet. It shows here while Widgets is on in Taskbar settings.", Rect::new(q.x + 16.0, q.y + 38.0, q.w - 32.0, 80.0), 12.5, t.dim) }
    else {
        d.text(&temp, Rect::new(q.x + 15.0, q.y + 36.0, q.w - 24.0, 56.0), 42.0, false, t.ink, Align::Left);
        d.text(&words, Rect::new(q.x + 16.0, q.y + 98.0, q.w - 32.0, 20.0), 13.0, false, t.ink, Align::Left);
    }
    // what is playing
    let q = tile(2, 4, PAD, TOP);
    let art = Rect::new(q.x + 16.0, q.y + 18.0, TOP - 36.0, TOP - 36.0);
    let x = art.x + art.w + 16.0;
    let w = q.x + q.w - x - 14.0;
    match &st.media {
        Some(m) => {
            match &st.art { Some(b) => d.picture(b, art, 14.0), None => { d.fill(art, 14.0, t.hover); d.icon("\u{E8D6}", art, 34.0, t.dim) } }
            d.text("Now playing", Rect::new(x, q.y + 14.0, w, 18.0), 12.5, true, t.dim, Align::Left);
            d.text(&m.title, Rect::new(x, q.y + 35.0, w, 22.0), 15.0, true, t.ink, Align::Left);
            d.text(&m.artist, Rect::new(x, q.y + 56.0, w, 18.0), 12.5, false, t.dim, Align::Left);
            for (i, (g, name, a, can)) in [("\u{E892}", "Previous", Do::Previous, m.previous), (if m.playing { "\u{E769}" } else { "\u{E768}" }, if m.playing { "Pause" } else { "Play" }, Do::Toggle, true), ("\u{E893}", "Next", Do::Next, m.next)].into_iter().enumerate() {
                let b = Rect::new(x - 8.0 + i as f32 * 44.0, q.y + 86.0, 36.0, 36.0);
                if can { say.round(d, t, b, g, 16.0, name, Act::Media(a), hover) } else { d.icon(g, b, 16.0, t.dim.fade(0.4)) }
            }
        }
        None => { d.fill(art, 14.0, t.hover.fade(0.6)); d.icon("\u{E8D6}", art, 34.0, t.dim.fade(0.6)); d.text("Now playing", Rect::new(x, q.y + 14.0, w, 18.0), 12.5, true, t.dim, Align::Left); d.text("Nothing is playing", Rect::new(x, q.y + 38.0, w, 20.0), 14.0, false, t.ink, Align::Left) }
    }
    // the month, and everything the bar measures
    let y = PAD + TOP + 10.0;
    calendar(d, st, Rect::new(r.x + PAD, r.y + y, 3.0 * col + 20.0, LOW), 20.0, by, hover, say);
    let q = tile(3, 3, y, LOW);
    let two = rings(st.prefs.choice(Choice::Rings));
    let p = st.provider();
    let read = st.tide[p as usize];
    let at = read.map_or(0, |r| r.read_at);
    let [a, b] = crate::core::tide::pair(read);
    let (s, w) = (gauges::figure(a.1, at), gauges::figure(b.1, at));
    let l = &st.load;
    for (i, (name, v, k)) in [("Processor".to_string(), (Some(l.cpu), 1.0), 0), ("Memory".into(), (Some(l.mem()), 1.0), 1), ("Drive C:".into(), (Some(l.disk()), 1.0), 2), (format!("{} {}", p.name(), a.0.to_lowercase()), s, 3), (format!("{} {}", p.name(), b.0.to_lowercase()), w, 3)].into_iter().enumerate() {
        fuel(d, t, Rect::new(q.x + 16.0, q.y + 17.0 + i as f32 * 42.0, q.w - 32.0, 30.0), &name, v.0, level_color(two[k], v.0.unwrap_or(0.0), t).fade(v.1), "");
    }
}

/// "32°C Mostly cloudy" as "32°" and "Mostly cloudy".
fn split_weather(s: &str) -> (String, String) {
    let Some(i) = s.find('°') else { return (String::new(), String::new()) };
    let words = s[i + '°'.len_utf8()..].trim_start_matches(|c: char| c.is_alphabetic());
    (s[..i].trim().to_string() + "°", words.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weather_in_two_parts() {
        let two = |s| { let (a, b) = split_weather(s); format!("{a}|{b}") };
        assert_eq!([two("32°C Mostly cloudy"), two("-4 °F Snow"), two("30° Sunny"), two(""), two("Sunny")], ["32°|Mostly cloudy", "-4°|Snow", "30°|Sunny", "|", "|"]);
    }
}
