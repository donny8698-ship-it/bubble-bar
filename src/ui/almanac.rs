//! The part of the widgets bubble about the chosen place and traditions: what a day brings, the tide, and the festivals to come.
use super::{bubble::Say, state::*, *};
use crate::{core::{ical::Event, month::{number, weekday}, tradition::{Tone, Tradition, coming, date, short}}, win::{glass::*, status::today}};

/// Festival days, in the month and the lists.
pub fn gold(t: &Theme) -> Color { if t.dark { Color(255, 203, 92, 1.0) } else { Color(150, 92, 0, 1.0) } }
fn good(t: &Theme) -> Color { if t.dark { Color(96, 214, 150, 1.0) } else { Color(14, 124, 66, 1.0) } }
fn bad(t: &Theme) -> Color { if t.dark { Color(255, 138, 122, 1.0) } else { Color(186, 48, 32, 1.0) } }

/// Which day is shown, and the long list shown in full, if any.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Seen { pub day: Option<i64>, pub full: Option<Tone> }
pub fn now_day() -> i64 { let (y, m, d) = today(); number(y, m, d) }
impl Seen { pub fn day(&self) -> i64 { self.day.unwrap_or_else(now_day) } }

const WEEK: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
fn named(day: i64) -> String { let (y, m, d) = crate::core::month::civil(day); format!("{}, {}", WEEK[weekday(y, m, d) as usize], date(day)) }
fn head(d: &Pen, t: &Theme, q: Rect, y: f32, s: &str) { d.text(s, Rect::new(q.x + 16.0, q.y + y, q.w - 32.0, 18.0), 12.5, true, t.dim, Align::Left) }

/// Places names side by side as switches, with the chosen one lit.
fn switch(d: &Pen, t: &Theme, r: Rect, names: &[(&str, bool, Act)], hover: Option<&Act>, say: &mut Say) {
    d.fill(r, r.h / 2.0, t.sheet);
    let w = r.w / names.len() as f32;
    for (i, (n, on, a)) in names.iter().enumerate() {
        let b = Rect::new(r.x + i as f32 * w, r.y, w, r.h);
        if *on { d.fill(b, r.h / 2.0, t.hover.fade(1.4)) }
        d.text(n, b, 12.5, *on, if *on || hover == Some(a) { t.ink } else { t.dim }, Align::Center);
        say.spot(b, n, a.clone());
    }
}
/// A festival and its day, which is in gold.
fn feast(d: &Pen, t: &Theme, r: Rect, e: &Event, from: i64, moon: bool) {
    let when = if e.from <= from { if e.to - e.from > 1 { format!("Until {}", short(e.to - 1)) } else if from == now_day() { "Today".into() } else { "This day".into() } } else if e.from == now_day() + 1 { "Tomorrow".into() } else { format!("{}{}", if e.open || moon { "About " } else { "" }, short(e.from)) };
    let w = d.g.measure(&when, 12.5, false).ceil() + 2.0;
    d.text(&e.name, Rect { w: r.w - w - 10.0, ..r }, 12.5, false, t.ink, Align::Left);
    d.text(&when, Rect::new(r.x + r.w - w, r.y, w, r.h), 12.5, false, gold(t), Align::Right);
}

/// As much of a long list as fits, and how many were left out.
fn fits(d: &Pen, s: &str, room: f32) -> (String, usize) {
    let all: Vec<&str> = s.split(", ").collect();
    let (mut w, mut n) = (0.0, 0);
    for i in &all { w += d.g.measure(i, 12.5, false) + 7.0; if w > room { break } n += 1 }
    if n >= all.len() { (s.into(), 0) } else { (all[..n.max(1)].join(", "), all.len() - n.max(1)) }
}

/// What the day is in one calendar, and its next festivals.
pub fn day(d: &Pen, st: &State, q: Rect, which: Tradition, seen: Seen, hover: Option<&Act>, say: &mut Say) {
    let (t, l) = (&st.theme, &st.local);
    let (x, w) = (q.x + 14.0, q.w - 28.0);
    if l.choice.traditions.len() > 1 {
        let names: Vec<_> = l.choice.traditions.iter().map(|k| (k.name(), *k == which, Act::Tradition(*k))).collect();
        switch(d, t, Rect::new(x, q.y + 12.0, w, 30.0), &names, hover, say);
    } else { d.text(&format!("{} calendar", which.name()), Rect::new(x + 2.0, q.y + 12.0, w, 30.0), 13.5, true, t.ink, Align::Left) }
    let (now, n) = (now_day(), seen.day());
    d.text(&named(n), Rect::new(x + 2.0, q.y + 52.0, 190.0, 26.0), 12.5, false, t.dim, Align::Left);
    switch(d, t, Rect::new(x + w - 152.0, q.y + 52.0, 152.0, 26.0), &[("Today", n == now, Act::Day(now)), ("Tomorrow", n == now + 1, Act::Day(now + 1))], hover, say);
    let day = l.day(which, n);
    let own = d.g.measure(&day.own, 15.0, false).ceil() + 2.0;
    d.text(&day.title, Rect::new(x + 2.0, q.y + 84.0, w - own - 10.0, 24.0), 17.0, true, t.ink, Align::Left);
    d.text(&day.own, Rect::new(x + w - own, q.y + 84.0, own, 24.0), 15.0, false, t.ink, Align::Right);
    d.text(&day.under, Rect::new(x + 2.0, q.y + 108.0, w, 18.0), 11.5, false, t.dim, Align::Left);

    let feasts = l.feasts(which);
    let list = coming(feasts, n, 3);
    let foot = q.y + q.h - 10.0 - if seen.full.is_some() { 0.0 } else { list.len().max(1) as f32 * 20.0 };
    let (tx, tw) = (x + 92.0, w - 92.0);
    let mut y = q.y + 134.0;
    for (tone, label, text) in &day.rows {
        let long = matches!(tone, Tone::Good | Tone::Bad) && text.matches(", ").count() > 5;
        if seen.full.is_some_and(|f| f != *tone) { continue }
        let (text, left) = if long && seen.full.is_none() { fits(d, text, 2.0 * tw - 96.0) } else { (text.clone(), 0) };
        let h = d.g.tall(&text, 12.5, tw).max(17.0);
        if y + h > foot - 4.0 { break }
        match tone { Tone::Good => d.dot(x + 5.0, y + 9.0, 3.5, good(t)), Tone::Bad => d.dot(x + 5.0, y + 9.0, 3.5, bad(t)), Tone::Plain => {} }
        d.text(label, Rect::new(x + if *tone == Tone::Plain { 2.0 } else { 14.0 }, y, 88.0, 17.0), 12.5, false, t.dim, Align::Left);
        d.wrapped(&text, Rect::new(tx, y, tw, h), 12.5, t.ink);
        if left > 0 || seen.full.is_some() {
            let (whole, act) = (seen.full.is_some(), Act::More(*tone));
            let name = if whole { "Show less".to_string() } else { format!("{left} more") };
            let b = Rect::new(x + w - 64.0, y + h - 17.0, 64.0, 18.0);
            let b = if whole { Rect::new(x - 2.0, y + 18.0, 74.0, 20.0) } else { b };
            d.text(&name, b, 12.0, hover == Some(&act), t.accent, if whole { Align::Center } else { Align::Right });
            say.spot(b, &name, act);
        }
        y += h + 5.0;
    }
    if seen.full.is_some() { return }
    d.fill(Rect::new(x, foot - 5.0, w, 1.0), 0.0, t.line);
    if list.is_empty() { d.text(if l.data.busy { "Loading the festivals" } else if l.data.ready { "No festivals in the list" } else { "The festivals could not be loaded; trying again later" }, Rect::new(x + 2.0, foot, w, 20.0), 12.5, false, t.dim, Align::Left) }
    for (i, e) in list.iter().enumerate() { feast(d, t, Rect::new(x + 2.0, foot + i as f32 * 20.0, w - 2.0, 20.0), e, n, which == Tradition::Islamic) }
}

/// The invitation, until a tradition has been chosen.
pub fn invite(d: &Pen, st: &State, q: Rect, hover: Option<&Act>, say: &mut Say) {
    let t = &st.theme;
    head(d, t, q, 12.0, "Local calendars");
    let low = st.local.choice.place.is_none();
    d.wrapped("Chinese, Islamic, Hebrew, Japanese, Hindu, Buddhist and Christian dates, good and bad days, festivals, holidays and the tide.", Rect::new(q.x + 16.0, q.y + 36.0, q.w - 32.0, 54.0), 13.0, t.ink);
    say.button(d, t, Rect::new(q.x + 16.0, q.y + if low { 96.0 } else { 104.0 }, 124.0, 30.0), "Choose yours", Act::CustomLocal, hover);
}

/// High and low water of the day, and the country's next days off.
pub fn place(d: &Pen, st: &State, q: Rect, seen: Seen, hover: Option<&Act>, say: &mut Say) {
    let (t, l) = (&st.theme, &st.local);
    let Some(p) = &l.choice.place else {
        head(d, t, q, 12.0, "Your place");
        d.wrapped("Choose a town for the tide, sunset and public holidays.", Rect::new(q.x + 16.0, q.y + 36.0, q.w - 32.0, 52.0), 12.5, t.ink);
        say.button(d, t, Rect::new(q.x + 16.0, q.y + 98.0, 104.0, 28.0), "Choose", Act::CustomLocal, hover);
        return
    };
    let n = seen.day();
    let mut y = 12.0;
    let line = |y: f32| Rect::new(q.x + 16.0, q.y + y, q.w - 32.0, 18.0);
    if let Some((v, _)) = l.tides(n) && !v.is_empty() {
        head(d, t, q, y, &format!("Tide, {}", p.name));
        y += 22.0;
        for i in v.iter().take(4) {
            d.text(if i.high { "High" } else { "Low" }, line(y), 12.5, i.high, if i.high { t.ink } else { t.dim }, Align::Left);
            d.text(&l.time(i.at), Rect::new(q.x + 54.0, q.y + y, 64.0, 18.0), 12.5, i.high, t.ink, Align::Left);
            d.text(&format!("{:+.1} m", i.height).replace('-', "\u{2212}"), line(y), 12.5, false, t.dim, Align::Right);
            y += 19.0;
        }
        let credit = Act::Open("https://open-meteo.com/".into());
        d.text("Estimate by Open-Meteo.", line(y + 1.0), 11.0, false, if hover == Some(&credit) { t.accent } else { t.dim }, Align::Left);
        d.text("Not for boating or safety.", line(y + 15.0), 11.0, false, t.dim, Align::Left);
        say.spot(Rect { h: 16.0, ..line(y + 1.0) }, "Open-Meteo", credit);
        y += 42.0;
    }
    let room = ((q.h - y - 26.0) / 36.0) as usize;
    let list = coming(&l.country, n, room.clamp(1, 7));
    head(d, t, q, y, if y > 20.0 { "Next holiday" } else { "Holidays" });
    y += 20.0;
    if list.is_empty() { d.wrapped(if l.data.busy { "Loading" } else if l.data.ready { "No holiday list for this country" } else { "Not loaded; trying again later" }, Rect { h: 36.0, ..line(y) }, 12.5, t.dim); return }
    for e in list {
        d.text(&e.name, line(y), 12.5, false, t.ink, Align::Left);
        d.text(&format!("{}{}{}", if e.open { "About " } else { "" }, if e.from <= n { "Today".into() } else { short(e.from) }, if e.part { ", some states" } else { "" }), Rect { y: q.y + y + 16.0, ..line(y) }, 12.0, false, gold(t), Align::Left);
        y += 36.0;
    }
}
