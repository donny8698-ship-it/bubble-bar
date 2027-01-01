//! Seven calendars, and what each has to say about a day.
use super::{almanac::Almanac, church, hebrew, hijri, ical::Event, indian, lunar, month::{civil, number}, sky};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tradition { Chinese, Islamic, Hebrew, Japanese, Hindu, Buddhist, Christian }
use Tradition::*;
impl Tradition {
    pub const ALL: [Self; 7] = [Chinese, Islamic, Hebrew, Japanese, Hindu, Buddhist, Christian];
    /// As many as there is room for in the panel.
    pub const MOST: usize = 4;
    pub fn name(self) -> &'static str { ["Chinese", "Islamic", "Hebrew", "Japanese", "Hindu", "Buddhist", "Christian"][self as usize] }
    pub fn from(name: &str) -> Option<Self> { Self::ALL.into_iter().find(|t| t.name() == name) }
    /// The holiday lists it needs from the internet.
    pub fn lists(self) -> &'static [&'static str] {
        match self { Chinese => &["en.china"], Islamic => &["en.islamic"], Hebrew => &["en.judaism"], Japanese => &["en.japanese"], Hindu => &["en.hinduism"], Buddhist => &["en.th"], Christian => &["en.christian", "en.orthodox_christianity"] }
    }
    /// Whether an entry of those lists belongs to it; some of them are a whole country's.
    pub fn owns(self, e: &Event) -> bool {
        let n = e.name.to_lowercase();
        let has = |w: &[&str]| w.iter().any(|w| n.contains(w));
        match self {
            Chinese => has(&["chinese new year", "lunar new year", "spring festival eve", "lantern", "qing ming", "dragon boat", "chinese valentine", "spirit festival", "mid-autumn festival", "double ninth"]) && !has(&["day of", "day after", "holiday"]),
            Buddhist => has(&["bucha", "wesak", "vesak", "buddha", "poya", "bodhi"]) && !has(&["day off", "observed"]),
            Christian => !has(&["substitute"]),
            _ => true,
        }
    }
}

/// What a day's words are worked out from.
pub struct Ctx<'a> {
    /// Where, for sunrise and sunset, and the country's two letters.
    pub at: Option<(f64, f64)>,
    pub country: &'a str,
    /// Seconds ahead of world time on a day.
    pub zone: &'a dyn Fn(i64) -> i64,
    /// Minutes after midnight, as the user's clock writes them.
    pub clock: &'a dyn Fn(u32) -> String,
    pub almanac: Option<&'a Almanac>,
    /// The chosen calendar's festivals, earliest first.
    pub feasts: &'a [Event],
    /// Whether everything that was asked for has been loaded.
    pub ready: bool,
}
impl Ctx<'_> {
    fn light(&self, day: i64) -> Option<(f64, f64)> { let (a, b) = self.at?; sky::daylight((day * 86400 - (self.zone)(day)) as f64, a, b) }
    /// Six to six where no town is known.
    fn about(&self, day: i64) -> (f64, f64) { self.light(day).unwrap_or_else(|| { let m = (day * 86400 - (self.zone)(day)) as f64; (m + 21600.0, m + 64800.0) }) }
    fn time(&self, day: i64, t: f64) -> String { (self.clock)((((t / 60.0).round() as i64 * 60 + (self.zone)(day)).rem_euclid(86400) / 60) as u32) }
    fn span(&self, day: i64, (a, b): (f64, f64)) -> String { join(&self.time(day, a), &self.time(day, b)) }
    /// The day, here, of a moment.
    fn day_of(&self, t: f64) -> i64 { let d = (t / 86400.0).floor() as i64; ((t as i64) + (self.zone)(d)).div_euclid(86400) }
    /// A moment after the start of a day: the time, with the date when it is on another.
    fn until(&self, day: i64, t: f64) -> String { let d = self.day_of(t); if d == day { self.time(d, t) } else { format!("{} {}", self.time(d, t), if d == day + 1 { "tomorrow".into() } else { date(d) }) } }
    /// The sun's own zone in hours, for calendars kept by one country.
    fn hours(&self, day: i64) -> f64 { (self.zone)(day) as f64 / 3600.0 }
}
/// "3 PM" and "5 PM" as "3–5 PM".
fn join(a: &str, b: &str) -> String {
    match (a.rsplit_once([' ', '\u{202f}', '\u{a0}']), b.rsplit_once([' ', '\u{202f}', '\u{a0}'])) { (Some((x, p)), Some((_, q))) if p == q => format!("{x}–{b}"), _ => format!("{a}–{b}") }
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
/// "22 January".
pub fn date(day: i64) -> String { let (_, m, d) = civil(day); format!("{d} {}", MONTHS[m as usize - 1]) }
/// "22 Jan".
pub fn short(day: i64) -> String { let (_, m, d) = civil(day); format!("{d} {}", &MONTHS[m as usize - 1][..3]) }
fn away(n: i64) -> String { match n { 0 => "today".into(), 1 => "the day after".into(), _ => format!("{n} days later") } }
fn th(n: u32) -> String { format!("{n}{}", match (n % 10, n % 100) { (_, 11..=13) => "th", (1, _) => "st", (2, _) => "nd", (3, _) => "rd", _ => "th" }) }
fn digits(n: u32, zero: char) -> String { n.to_string().bytes().filter_map(|b| char::from_u32(zero as u32 + (b - b'0') as u32)).collect() }

/// What to do with a row: a good thing, one to avoid, or something to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone { Good, Bad, Plain }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Day { /** The date, in our letters and in its own. */ pub title: String, pub own: String, pub under: String, pub rows: Vec<(Tone, &'static str, String)> }

/// The small line under a day in the month.
pub fn mark(t: Tradition, day: i64, c: &Ctx) -> String {
    match t {
        Chinese => {
            let (i, d) = lunar::term(day, 8.0);
            if d == day { return lunar::TERMS[i].0.into() }
            let l = lunar::lunar(day, 8.0);
            if l.day == 1 { lunar::month_name(&l) } else { lunar::day_name(l.day) }
        }
        Islamic => { let (_, m, d) = hijri::hijri(day, hijri::Rule::of(c.country)); if d == 1 { ["Muh", "Saf", "Rab I", "Rab II", "Jum I", "Jum II", "Rajab", "Shab", "Ram", "Shaw", "Dhu Q", "Dhu H"][m as usize - 1].into() } else { d.to_string() } }
        Hebrew => { let (_, m, d) = hebrew::hebrew(day); if d == 1 { ["Tish", "Ches", "Kis", "Tev", "Shev", "Adar I", "Adar II", "Nis", "Iyar", "Siv", "Tam", "Av", "Elul", "Adar"][m].into() } else { d.to_string() } }
        Japanese => SIX[lunar::six(&lunar::lunar(day, 9.0))].0.into(),
        Hindu => { let (m, d) = indian::tamil(day); if d == 1 { ["Chi", "Vai", "Aani", "Aadi", "Aav", "Pur", "Aip", "Kar", "Mar", "Thai", "Maa", "Pan"][m].into() } else { d.to_string() } }
        Buddhist => quarter(day, c).map_or(String::new(), |q| ["●", "◐", "○", "◑"][q].into()),
        Christian => String::new(),
    }
}
fn weekday_of(day: i64) -> u32 { (day + 3).rem_euclid(7) as u32 }
/// Name, in our letters, good for, to avoid.
const SIX: [(&str, &str, &str, &str); 6] = [
    ("大安", "Taian", "Everything, all day; the favourite for weddings", ""), ("赤口", "Shakko", "Only around noon, 11 AM to 1 PM", "Celebrations; take care with fire and blades"), ("先勝", "Sensho", "The morning; getting things done early", "The afternoon"),
    ("友引", "Tomobiki", "Celebrations, morning and evening", "Funerals; around noon"), ("先負", "Senbu", "The afternoon; staying calm", "The morning; rushing and business deals"), ("仏滅", "Butsumetsu", "Memorials; letting go of old things", "Weddings, openings and other celebrations")];
/// Which quarter of the moon falls on a day, here: 0 new, 1 first, 2 full, 3 last.
fn quarter(day: i64, c: &Ctx) -> Option<usize> {
    let at = |d: i64| (sky::phase((d * 86400 - (c.zone)(d)) as f64) / 90.0).floor() as i64;
    let (a, b) = (at(day), at(day + 1));
    (a != b).then_some(b as usize % 4)
}
const QUARTERS: [&str; 4] = ["New moon", "First quarter", "Full moon", "Last quarter"];

pub fn about(t: Tradition, day: i64, c: &Ctx) -> Day {
    use Tone::*;
    let wd = weekday_of(day);
    let (y, m, d) = civil(day);
    let mut r: Vec<(Tone, &'static str, String)> = vec![];
    let feasts = |word: &str| c.feasts.iter().find(|e| e.to > day && e.name.to_lowercase().contains(word));
    let (title, own, under) = match t {
        Chinese => {
            let l = lunar::lunar(day, 8.0);
            let (dn, den) = lunar::named(lunar::round_day(day));
            let (yn, yen) = lunar::named(lunar::round_year(l.year));
            match c.almanac.and_then(|a| a.day(lunar::round_month(day), lunar::round_day(day))) {
                Some((g, b)) => { let list = |v: Vec<&str>| if v.is_empty() { "Nothing in particular".into() } else { lower(&v) }; r.push((Good, "Good for", list(g))); r.push((Bad, "Avoid", list(b))) }
                None => r.push((Plain, "Almanac", if c.ready { "No list for this day".into() } else { "Not loaded yet".to_string() })),
            }
            let on = |h: u32| (c.clock)(h * 60);
            r.push((Plain, "Lucky hours", lunar::hours(day).iter().map(|h| join(&on(h.0), &on(h.1))).collect::<Vec<_>>().join(", ")));
            let (kn, ken) = lunar::kind(day);
            r.push((Plain, "Clashes with", format!("People born in a {} year", lunar::clash(day))));
            let (i, td) = lunar::term(day, 8.0);
            let (tn, ten) = lunar::TERMS[i];
            r.push((Plain, "Season", if td == day { format!("{ten} {tn} begins today") } else { format!("{ten} {tn} on {}", date(td)) }));
            (format!("{} of the {}{} month", th(l.day), if l.leap { "leap " } else { "" }, th(l.month)), format!("{}{}", lunar::month_name(&l), lunar::day_name(l.day)), format!("Year of the {yen} {yn}, {den} {dn}, {ken} day {kn}"))
        }
        Islamic => {
            let rule = hijri::Rule::of(c.country);
            let (hy, hm, hd) = hijri::hijri(day, rule);
            let eid = (hm, hd) == (10, 1) || hm == 12 && (10..=13).contains(&hd);
            if wd == 4 { r.push((Good, "Today", "Friday: the congregational prayer is at midday".into())) }
            if (hm, hd) == (10, 1) { r.push((Good, "Today", "Eid al-Fitr".into())) } else if (hm, hd) == (12, 10) { r.push((Good, "Today", "Eid al-Adha".into())) } else if (hm, hd) == (12, 9) { r.push((Good, "Today", "The Day of Arafah".into())) }
            r.push(if eid { (Bad, "Fasting", "Not on this day".into()) }
                else if hm == 9 { (Good, "Fasting", format!("Ramadan, day {hd}{}", c.light(day).map_or(String::new(), |l| format!("; until sunset at {}", c.time(day, l.1))))) }
                else if hm == 12 && hd == 9 { (Good, "Fasting", "Recommended for those who are not on the Hajj".into()) }
                else if (13..=15).contains(&hd) { (Good, "Fasting", "One of the three white days, a usual voluntary fast".into()) }
                else if wd == 0 || wd == 3 { (Good, "Fasting", format!("{}, a usual day for a voluntary fast", if wd == 0 { "Monday" } else { "Thursday" })) }
                else { let n = (1..7).find(|n| (day + n + 3).rem_euclid(7) == 0 || (day + n + 3).rem_euclid(7) == 3).unwrap_or(1); let w = day - hd as i64 + 13 + if hd > 15 { 29 } else { 0 }; let w = if hijri::hijri(w, rule).2 == 13 { w } else { w + 1 }; (Plain, "Fasting", format!("Usual days next: {}; white days {}", ["Monday", "", "", "Thursday"][((day + n + 3).rem_euclid(7)) as usize], range(w, w + 2))) });
            if [1, 7, 11, 12].contains(&hm) { r.push((Plain, "Month", format!("{} is one of the four sacred months", hijri::MONTHS[hm as usize - 1].0))) }
            let (next, name) = if hm == 9 { (hijri::next(day, rule, 10, 1), "Eid al-Fitr") } else { (hijri::next(day, rule, 9, 1), "Ramadan") };
            r.push((Plain, name, format!("Expected about {}, {}", date(next), away(next - day))));
            if let Some(l) = c.light(day) { r.push((Plain, "Sunset", format!("{}, when the next Islamic day begins", c.time(day, l.1)))) }
            (format!("{hd} {} {hy}", hijri::MONTHS[hm as usize - 1].0), format!("{} {} {}", digits(hd, '٠'), hijri::MONTHS[hm as usize - 1].1, digits(hy as u32, '٠')), "The date can differ by a day, as the new moon has to be seen".into())
        }
        Hebrew => {
            let (hy, hm, hd) = hebrew::hebrew(day);
            let fri = day + (4 - wd as i64).rem_euclid(7);
            let fri = if wd == 5 { day - 1 } else { fri };
            r.push((if wd == 4 || wd == 5 { Good } else { Plain }, "Shabbat", match (c.light(fri), c.light(fri + 1)) {
                (Some(a), Some(b)) => format!("{}, sunset {}, to {} about {}", date(fri), c.time(fri, a.1), if wd == 5 { "tonight".into() } else { date(fri + 1) }, c.time(fri + 1, b.1 + 2700.0)),
                _ => format!("From sunset on {} to nightfall on {}", date(fri), date(fri + 1)),
            }));
            if let Some(l) = c.light(day) { r.push((Plain, "Sunset", format!("{}, when the next Hebrew day begins", c.time(day, l.1)))) }
            let first = (0..31).map(|n| day + n).find(|n| hebrew::hebrew(*n).2 == 1);
            if let Some(f) = first { let m = hebrew::hebrew(f); r.push((if f == day { Good } else { Plain }, "New month", format!("{} begins {}", hebrew::MONTHS[m.1].0, if f == day { "today (Rosh Chodesh)".into() } else { format!("on {}", date(f)) }))) }
            r.push((Plain, "Year", format!("{hy} has {} months{}; {} starts on {}", if hebrew::leap(hy) { 13 } else { 12 }, if hebrew::leap(hy) { ", a leap year" } else { "" }, hy + 1, date(hebrew::new_year(hy + 1)))));
            (format!("{hd} {} {hy}", hebrew::MONTHS[hm].0), format!("{} {} {}", hebrew::letters(hd), hebrew::MONTHS[hm].1, hebrew::letters(hy as u32)), "From sunset the evening before".into())
        }
        Japanese => {
            let l = lunar::lunar(day, 9.0);
            let (k, name, good, bad) = SIX[lunar::six(&l)];
            r.push((Good, "Good for", good.into()));
            if !bad.is_empty() { r.push((Bad, "Avoid", bad.into())) }
            r.push((Plain, "Old calendar", format!("{} of the {} month ({}月{}日)", th(l.day), th(l.month), l.month, l.day)));
            let (i, td) = lunar::term(day, 9.0);
            let tn = match i { 2 => "穀雨", 4 => "小満", 5 => "芒種", 10 => "処暑", 23 => "啓蟄", _ => lunar::TERMS[i].0 };
            r.push((Plain, "Season", if td == day { format!("{} {tn} begins today", lunar::TERMS[i].1) } else { format!("{} {tn} on {}", lunar::TERMS[i].1, date(td)) }));
            let era = [(number(2019, 5, 1), "Reiwa", "令和", 2018), (number(1989, 1, 8), "Heisei", "平成", 1988), (number(1926, 12, 25), "Showa", "昭和", 1925), (number(1912, 7, 30), "Taisho", "大正", 1911), (number(1873, 1, 1), "Meiji", "明治", 1867)].into_iter().find(|e| day >= e.0);
            let w = ["月", "火", "水", "木", "金", "土", "日"][wd as usize];
            (era.map_or(y.to_string(), |e| format!("{} {}", e.1, y - e.3)) + &format!(", {name}"), era.map_or(String::new(), |e| format!("{}{}年", e.2, if y - e.3 == 1 { "元".into() } else { (y - e.3).to_string() })) + &format!("{m}月{d}日（{w}） {k}"), format!("{name} is one of the six kinds of day, a custom many still check"))
        }
        Hindu => {
            let light = c.about(day);
            let (k, end) = indian::tithi(light.0);
            let (s, out) = indian::star(light.0);
            let dusk = indian::tithi(light.1).0;
            let (tm, td) = indian::tamil(day);
            let name = if k == 29 { "Amavasya" } else { indian::TITHIS[k % 15] };
            let seen = if k % 15 == 10 { Some("Ekadashi: many fast and pray to Vishnu") } else if k == 14 { Some("Full moon (Purnima), a day for prayers") } else if k == 29 { Some("New moon (Amavasya), for honouring ancestors") } else if dusk % 15 == 12 { Some("Pradosham: evening prayers to Shiva") } else if k == 18 { Some("Sankashti Chaturthi: prayers to Ganesha") } else if k == 5 { Some("Shashthi: many fast for Murugan") } else { None };
            if let Some(s) = seen { r.push((Good, "Today", s.into())) }
            if c.light(day).is_some() {
                let [rahu, yama, _] = indian::kalams(day, light);
                if let Some(a) = indian::abhijit(day, light) { r.push((Good, "Good hour", format!("{} (Abhijit)", c.span(day, a)))) }
                r.push((Bad, "Avoid", format!("Rahu Kalam {}, Yamagandam {}", c.span(day, rahu), c.span(day, yama))));
            } else { r.push((Plain, "Hours", "Choose a town in Settings for Rahu Kalam".into())) }
            if [7, 8].contains(&(k % 15)) { r.push((Bad, "New starts", "Many put them off on the 8th and 9th moon day".into())) }
            r.push((Plain, "Moon day", format!("{name}, {} day of the {} moon, until {}", th(k as u32 % 15 + 1), if k < 15 { "waxing" } else { "waning" }, c.until(day, end))));
            r.push((Plain, "Star", format!("{}, until {}", indian::STARS[s], c.until(day, out))));
            (format!("{td} {}", indian::TAMIL[tm].0), format!("{} {td}", indian::TAMIL[tm].1), "Tamil solar month; moon day and star as at sunrise".into())
        }
        Buddhist => {
            let now = quarter(day, c);
            r.push(match now { Some(q) => (Good, "Today", format!("{}, a holy day: many visit a temple and keep the eight precepts", QUARTERS[q])), None => {
                let n = (1..10).find_map(|n| quarter(day + n, c).map(|q| (day + n, q)));
                (Plain, "Holy day", n.map_or(String::new(), |(n, q)| format!("{} about {}, {}", QUARTERS[q], date(n), away(n - day))))
            } });
            let noon = (day * 86400 - (c.zone)(day)) as f64 + 43200.0;
            r.push((Plain, "Moon", format!("{}, {:.0}% lit", if now.is_some() { QUARTERS[now.unwrap_or(0)] } else if sky::phase(noon) < 180.0 { "Waxing" } else { "Waning" }, sky::lit(noon) * 100.0)));
            let l = lunar::lunar(day, c.hours(day).clamp(7.0, 9.0));
            let (v, n) = if l.day == 1 || l.day == 15 { (Good, "Today: the 1st and 15th of the Chinese month".to_string()) } else { let n = (1..31).map(|n| day + n).find(|n| [1, 15].contains(&lunar::lunar(*n, 8.0).day)).unwrap_or(day); (Plain, format!("Next on {}, by the Chinese month", date(n))) };
            r.push((v, "Vegetarian", n));
            if let Some(w) = feasts("wesak").or_else(|| feasts("vesak")).or_else(|| feasts("visakha")).or_else(|| feasts("buddha's birthday")) { r.push((if w.from <= day { Good } else { Plain }, "Wesak", if w.from <= day { "Today: the birth, awakening and passing of the Buddha".into() } else { format!("{}, {}", date(w.from), away(w.from - day)) })) }
            (format!("Buddhist year {}", y + 543), format!("พ.ศ. {}", digits((y + 543) as u32, '๐')), "Moon days are worked out here; a temple may differ by a day".into())
        }
        Christian => {
            let (name, color, until) = church::season(day);
            let e = church::easter(y);
            let a = church::advent(y);
            let today = if day == e - 46 { Some((Bad, "Ash Wednesday: a day of fasting; Lent begins")) } else if day == e - 2 { Some((Bad, "Good Friday: a day of fasting")) } else if name == "Lent" && wd == 4 { Some((Bad, "Friday in Lent: many eat no meat")) } else { None };
            if let Some((t, s)) = today { r.push((t, "Today", s.into())) } else if wd == 6 {
                let n = match name { "Lent" => Some(format!("{} Sunday of Lent", th(((day - e + 46) / 7 + 1) as u32))), "Easter" if day > e => Some(format!("{} Sunday of Easter", th(((day - e) / 7 + 1) as u32))), "Advent" => Some(format!("{} Sunday of Advent", th(((day - a) / 7 + 1) as u32))), _ => None };
                r.push((Good, "Today", n.unwrap_or_else(|| "Sunday".into())));
            }
            r.push((Plain, "Season", format!("{name} until {}; its colour is {color}", date(until - 1))));
            let coming = |f: fn(i32) -> i64| { let n = f(y); if n >= day { n } else { f(y + 1) } };
            let (ash, es, pa, ad) = (coming(|y| church::easter(y) - 46), coming(church::easter), coming(church::pascha), coming(church::advent));
            let say = |n: i64| if n == day { "Today".to_string() } else { format!("{}, {}", date(n), away(n - day)) };
            if ash < es { r.push((Plain, "Lent", say(ash))) } else if ad < es { r.push((Plain, "Advent", say(ad))) }
            r.push((Plain, "Easter", if es == pa { format!("{}, in every church", say(es)) } else { say(es) }));
            if es != pa { r.push((Plain, "Orthodox", format!("Easter {}", if pa == day { "today".into() } else { date(pa) }))) }
            (name.to_string(), String::new(), "The church year of the Western churches, with Orthodox dates".into())
        }
    };
    Day { title, own, under, rows: r }
}
fn range(a: i64, b: i64) -> String { if civil(a).1 == civil(b).1 { format!("{}–{}", civil(a).2, date(b)) } else { format!("{} to {}", date(a), date(b)) } }
/// "Weddings", "Travel" as "Weddings, travel".
fn lower(v: &[&str]) -> String { v.iter().enumerate().map(|(i, s)| if i == 0 { s.to_string() } else { s[..1].to_lowercase() + &s[1..] }).collect::<Vec<_>>().join(", ") }

/// The festivals that end after `day`, without those that say the same about one day.
pub fn coming(all: &[Event], day: i64, most: usize) -> Vec<&Event> {
    let mut v: Vec<&Event> = vec![];
    for e in all.iter().filter(|e| e.to > day) {
        // "Passover (Day 2)" follows from the first
        if v.iter().any(|x| x.from == e.from && same(&x.name, &e.name)) || e.name.contains("(Day ") && !e.name.contains("(Day 1)") && e.from > day { continue }
        v.push(e);
        if v.len() == most { break }
    }
    v
}
fn same(a: &str, b: &str) -> bool { let f = |s: &str| s.to_lowercase().replace("lunar", "chinese").split_whitespace().take(3).collect::<Vec<_>>().join(" ").replace("'s", ""); f(a) == f(b) }

#[cfg(test)]
mod tests {
    use super::*;
    fn clock(m: u32) -> String { let h = m / 60; format!("{}{} {}", (h + 11) % 12 + 1, if m % 60 == 0 { String::new() } else { format!(":{:02}", m % 60) }, if h < 12 { "AM" } else { "PM" }) }
    fn ctx(at: Option<(f64, f64)>) -> Ctx<'static> { Ctx { at, country: "MY", zone: &|_| 28800, clock: &clock, almanac: None, feasts: &[], ready: true } }
    fn has(d: &Day, label: &str, part: &str) { let r = d.rows.iter().find(|r| r.1 == label).unwrap_or_else(|| panic!("no {label} in {d:?}")); assert!(r.2.contains(part), "{} does not have {part}", r.2) }
    #[test]
    fn first_of_january_2027() {
        let (n, c) = (number(2027, 1, 1), ctx(Some((3.04, 101.45))));
        let t = |t| about(t, n, &c);
        let d = t(Chinese);
        assert_eq!((d.title.as_str(), d.own.as_str()), ("24th of the 11th month", "十一月廿四"));
        has(&d, "Lucky hours", "3–5 AM, 7–11 AM, 3–7 PM, 9–11 PM"); has(&d, "Clashes with", "Dog"); has(&d, "Season", "Minor Cold 小寒 on 5 January");
        let d = t(Islamic);
        assert!(d.title.contains("Rajab 1448"), "{}", d.title);
        has(&d, "Today", "Friday"); has(&d, "Month", "sacred"); has(&d, "Ramadan", "8 February"); has(&d, "Sunset", "7:1");
        let d = t(Hebrew);
        assert_eq!((d.title.as_str(), d.own.as_str()), ("22 Tevet 5787", "כ״ב טבת תשפ״ז"));
        has(&d, "Shabbat", "1 January, sunset 7:1"); has(&d, "New month", "Shevat begins on 9 January"); has(&d, "Year", "13 months");
        let d = t(Japanese);
        assert_eq!((d.title.as_str(), d.own.as_str()), ("Reiwa 9, Butsumetsu", "令和9年1月1日（金） 仏滅"));
        has(&d, "Avoid", "Weddings"); has(&d, "Season", "Minor Cold");
        let d = t(Hindu);
        assert_eq!((d.title.as_str(), d.own.as_str()), ("17 Margazhi", "மார்கழி 17"));
        has(&d, "Avoid", "Rahu Kalam 11:4"); has(&d, "Good hour", "Abhijit");
        let d = t(Buddhist);
        assert_eq!(d.title, "Buddhist year 2570");
        has(&d, "Holy day", "New moon about 8 January"); has(&d, "Vegetarian", "8 January");
        let d = t(Christian);
        assert_eq!(d.title, "Christmas");
        has(&d, "Easter", "28 March, 86 days later"); has(&d, "Orthodox", "2 May"); has(&d, "Lent", "10 February");
    }
    #[test]
    fn special_days() {
        let c = ctx(Some((3.04, 101.45)));
        has(&about(Islamic, number(2027, 3, 10), &c), "Fasting", "Not on this day");
        has(&about(Islamic, number(2027, 5, 17), &c), "Today", "Eid al-Adha");
        has(&about(Islamic, number(2027, 2, 10), &c), "Fasting", "Ramadan, day 3");
        has(&about(Christian, number(2027, 2, 12), &c), "Today", "no meat");
        has(&about(Christian, number(2027, 2, 14), &c), "Today", "1st Sunday of Lent");
        has(&about(Buddhist, number(2027, 1, 22), &c), "Today", "Full moon");
        assert_eq!([mark(Chinese, number(2027, 1, 5), &c), mark(Chinese, number(2027, 1, 8), &c), mark(Chinese, number(2027, 1, 9), &c), mark(Japanese, number(2027, 1, 2), &c), mark(Buddhist, number(2027, 1, 22), &c), mark(Hindu, number(2027, 1, 15), &c)], ["小寒", "十二月", "初二", "大安", "○", "Thai"]);
    }
    #[test]
    fn any_day_has_words() {
        for at in [None, Some((3.04, 101.45)), Some((69.6, 18.9))] { let c = ctx(at); for t in Tradition::ALL { for n in (number(1950, 1, 1)..number(2100, 1, 1)).step_by(367) { let d = about(t, n, &c); assert!(!d.title.is_empty() && d.rows.len() >= 2, "{t:?} {n}"); mark(t, n, &c); } } }
    }
    #[test]
    fn what_comes_next() {
        let e = |d: i64, n: &str| Event { from: d, to: d + 1, name: n.into(), open: false, part: false, public: true };
        let all = [e(1, "Old"), e(5, "Chinese New Year"), e(5, "Lunar New Year's Day"), e(6, "Passover (Day 1)"), e(7, "Passover (Day 2)"), e(9, "Later")];
        assert_eq!(coming(&all, 3, 3).iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Chinese New Year", "Passover (Day 1)", "Later"]);
        assert!(Chinese.owns(&e(1, "Mid-Autumn Festival")) && !Chinese.owns(&e(1, "National Day")) && !Chinese.owns(&e(1, "Day after Mid-Autumn Festival")) && Buddhist.owns(&e(1, "Visakha Bucha")) && !Buddhist.owns(&e(1, "Songkran")));
    }
}
