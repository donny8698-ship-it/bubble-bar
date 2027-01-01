//! What is in the notification bubble and the widgets bubble.
use super::{almanac::{self, Seen}, bar::{level_color, rings}, bubble::Say, gauges::{self, fuel}, state::*, *};
use crate::{core::{tradition::Tradition, month, prefs::Choice}, win::{glass::*, notes::Note, status::{month_name, today, week_days, when}, util::now}};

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
    calendar(d, st, cal, 18.0, by, None, hover, say);
}

/// A month. With a day to show, every day can be picked, and has its date in the chosen calendar under it.
#[allow(clippy::too_many_arguments)]
fn calendar(d: &Pen, st: &State, r: Rect, round: f32, by: i32, seen: Option<Seen>, hover: Option<&Act>, say: &mut Say) {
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
    let tall = if seen.is_some() { 32.0 } else { 26.0 };
    let cell = |i: usize, row: f32| Rect::new(r.x + 12.0 + (i % 7) as f32 * step, r.y + 38.0 + if row > 0.0 { 26.0 + (row - 1.0) * tall } else { 0.0 }, step, if row > 0.0 { tall } else { 26.0 });
    let which = st.local.choice.tab();
    // the Christian calendar has no days of its own to put under the numbers
    let marks = which.is_some_and(|t| t != Tradition::Christian);
    let feasts = which.map_or(&[][..], |t| st.local.feasts(t));
    for (i, n) in names.iter().enumerate() { d.text(n, cell(i, 0.0), 11.5, false, t.dim, Align::Center) }
    for (i, (n, own)) in month::grid(y, m, *first).into_iter().enumerate() {
        let c = cell(i, 1.0 + (i / 7) as f32);
        let now = own && by == 0 && n == day;
        let (cx, cy) = c.mid();
        let on = if t.dark { Color(4, 18, 31, 1.0) } else { Color(255, 255, 255, 1.0) };
        let Some(seen) = seen.filter(|_| own) else {
            if now { d.dot(cx, cy, 12.5, t.accent) }
            d.text(&n.to_string(), c, 12.5, now, if now { on } else if own { t.ink } else { t.dim.fade(0.55) }, Align::Center);
            continue
        };
        let k = month::number(y, m, n);
        let feast = feasts.iter().chain(&st.local.country).any(|e| e.from <= k && k < e.to);
        let act = Act::Day(k);
        let b = Rect::new(cx - 17.0, c.y + 0.5, 34.0, tall - 1.0);
        if now { d.fill(b, 11.0, t.accent) } else if hover == Some(&act) { d.fill(b, 11.0, t.hover) }
        if seen.day() == k { d.edge(b.grow(0.5), 11.5, 1.5, if now { t.ink } else { t.accent }) }
        d.text(&n.to_string(), if marks { Rect::new(c.x, c.y + 2.0, c.w, 16.0) } else { c }, 12.5, now || feast, if now { on } else if feast { almanac::gold(t) } else { t.ink }, Align::Center);
        if let Some(w) = which { d.text(&st.local.mark(w, k), Rect::new(c.x - 4.0, c.y + 16.5, c.w + 8.0, 13.0), 9.5, false, if now { on } else { t.dim }, Align::Center) }
        say.spot(b, &k.to_string(), act);
    }
}
/// Names of the days in the user's language, and the day the week starts on.
pub type Week = (u32, [String; 7]);
pub fn week() -> Week { week_days() }

const TOP: f32 = 140.0;
/// How high the two rows of tiles are; more with something chosen for the local calendars.
fn rows(st: &State) -> (f32, f32) { if st.local.choice.empty() { (TOP, CAL + 10.0) } else { (TOP + 10.0 + 208.0, 264.0) } }
/// The same for the widgets, which scroll as a whole, in the margin at their right.
pub fn widgets_rail(r: Rect, full: f32) -> (Rect, f32) { let h = r.h - 2.0 * PAD; (Rect::new(r.x, r.y + PAD, r.w, h), h + (full - r.h).max(0.0)) }
pub fn widgets_height(st: &State) -> f32 { let (a, b) = rows(st); PAD + a + 10.0 + b + PAD }

#[allow(clippy::too_many_arguments)]
pub fn widgets(d: &Pen, st: &State, r: Rect, by: i32, seen: Seen, hover: Option<&Act>, say: &mut Say) {
    let (top, low) = rows(st);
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
    // the chosen place and traditions
    let q = tile(2, 4, PAD, top);
    match st.local.choice.tab() { Some(t) => almanac::day(d, st, q, t, seen, hover, say), None => almanac::invite(d, st, q, hover, say) }
    let chosen = !st.local.choice.empty();
    if chosen { almanac::place(d, st, tile(0, 2, PAD + TOP + 10.0, top - TOP - 10.0), seen, hover, say) }
    // the month, and everything the bar measures
    let y = PAD + top + 10.0;
    calendar(d, st, Rect::new(r.x + PAD, r.y + y, 3.0 * col + 20.0, low), 20.0, by, chosen.then_some(seen), hover, say);
    let q = tile(3, 3, y, low);
    let two = rings(st.prefs.choice(Choice::Rings));
    let p = st.provider();
    let [a, b] = gauges::limits(st);
    let l = &st.load;
    for (i, (name, v, k)) in [("Processor".to_string(), (Some(l.cpu), 1.0), 0), ("Memory".into(), (Some(l.mem()), 1.0), 1), ("Drive C:".into(), (Some(l.disk()), 1.0), 2), (format!("{} {}", p.name(), a.name.to_lowercase()), (a.v, a.fade), 3), (format!("{} {}", p.name(), b.name.to_lowercase()), (b.v, b.fade), 3)].into_iter().enumerate() {
        fuel(d, t, Rect::new(q.x + 16.0, q.y + 17.0 + i as f32 * (low - 24.0) / 5.0, q.w - 32.0, 30.0), &name, v.0, level_color(two[k], v.0.unwrap_or(0.0), t).fade(v.1), "");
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
