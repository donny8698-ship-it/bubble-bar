//! The chosen place and traditions, and what is loaded for them from the internet. Nothing is loaded before something has been chosen.
//! A copy of it stays in the data folder, so it also works without a connection.
use super::{net::{escape, get}, status::{clock_at, zone}, util::*};
use crate::core::{almanac::{Almanac, extract}, ical::{self, Event}, sea::{Turn, apart, turns}, tradition::{self, Ctx, Day, Tradition}};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::{HashMap, HashSet}, path::PathBuf, rc::Rc, sync::{Arc, mpsc::{Receiver, Sender, channel}}, time::{Duration, Instant}};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place { pub name: String, pub region: String, pub country: String, /** The country's two letters. */ pub code: String, pub lat: f64, pub lon: f64, /** Its time zone, such as "Asia/Tokyo". */ pub zone: String, /** False for a whole country, which has no sunset or tide of its own. */ pub town: bool }
impl Place {
    /// "Brighton, England, United Kingdom".
    pub fn full(&self) -> String { let mut v = vec![&self.name]; for s in [&self.region, &self.country] { if !s.is_empty() && !v.contains(&s) { v.push(s) } } v.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ") }
    fn load(v: &Value) -> Option<Self> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").chars().filter(|c| !c.is_control()).take(80).collect::<String>();
        let n = |k: &str, most: f64| v.get(k).and_then(Value::as_f64).filter(|n| n.abs() <= most);
        let p = Self { name: s("name"), region: s("region"), country: s("country"), code: s("code"), lat: n("lat", 90.0)?, lon: n("lon", 180.0)?, zone: s("zone"), town: v.get("town").and_then(Value::as_bool)? };
        (!p.name.is_empty() && p.code.len() == 2 && p.code.bytes().all(|b| b.is_ascii_uppercase())).then_some(p)
    }
    fn save(&self) -> Value { json!({"name": self.name, "region": self.region, "country": self.country, "code": self.code, "lat": self.lat, "lon": self.lon, "zone": self.zone, "town": self.town}) }
}

/// What was chosen in the settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice { pub place: Option<Place>, pub traditions: Vec<Tradition>, /** The one shown last. */ pub shown: Option<Tradition> }
impl Choice {
    pub fn load(v: Option<&Value>) -> Self {
        let Some(v) = v else { return Self::default() };
        let t = |v: &Value| v.as_str().and_then(Tradition::from);
        let chosen: Vec<_> = v.get("traditions").and_then(Value::as_array).map_or(vec![], |a| a.iter().filter_map(t).collect());
        Self { place: v.get("place").and_then(Place::load), traditions: Tradition::ALL.into_iter().filter(|t| chosen.contains(t)).take(Tradition::MOST).collect(), shown: v.get("shown").and_then(t) }
    }
    pub fn save(&self) -> Value { json!({"place": self.place.as_ref().map(Place::save), "traditions": self.traditions.iter().map(|t| t.name()).collect::<Vec<_>>(), "shown": self.shown.map(|t| t.name())}) }
    pub fn empty(&self) -> bool { self.place.is_none() && self.traditions.is_empty() }
    pub fn tab(&self) -> Option<Tradition> { self.shown.filter(|t| self.traditions.contains(t)).or_else(|| self.traditions.first().copied()) }
    /// Adds or removes one, in their fixed order.
    pub fn flip(mut self, t: Tradition) -> Self {
        if self.traditions.contains(&t) { self.traditions.retain(|x| *x != t) } else if self.traditions.len() < Tradition::MOST { self.traditions.push(t); self.traditions.sort_by_key(|t| *t as usize) }
        self
    }
    /// The holiday lists all of it needs: the address' part, and whether it is the country's.
    fn lists(&self) -> Vec<(String, bool)> {
        let mut v: Vec<(String, bool)> = vec![];
        if let Some(p) = &self.place { v.push((list_of(&p.code), true)) }
        for l in self.traditions.iter().flat_map(|t| t.lists()) { if !v.iter().any(|x| x.0 == *l) { v.push((l.to_string(), false)) } }
        v
    }
    fn town(&self) -> Option<&Place> { self.place.as_ref().filter(|p| p.town) }
}
/// Google's name for a country's holidays: for some a word, for the others the country's two letters.
fn list_of(code: &str) -> String {
    const WORDS: [(&str, &str); 42] = [("MY", "malaysia"), ("JP", "japanese"), ("CN", "china"), ("HK", "hong_kong"), ("TW", "taiwan"), ("SG", "singapore"), ("ID", "indonesian"), ("VN", "vietnamese"), ("GB", "uk"), ("US", "usa"), ("AU", "australian"), ("IN", "indian"), ("SA", "saudiarabian"), ("ZA", "sa"), ("PH", "philippines"), ("KR", "south_korea"), ("DE", "german"), ("FR", "french"), ("CA", "canadian"), ("NZ", "new_zealand"), ("AT", "austrian"), ("BR", "brazilian"), ("IE", "irish"), ("IT", "italian"), ("NL", "dutch"), ("MX", "mexican"), ("ES", "spain"), ("PT", "portuguese"), ("DK", "danish"), ("FI", "finnish"), ("GR", "greek"), ("NO", "norwegian"), ("PL", "polish"), ("RU", "russian"), ("SE", "swedish"), ("TR", "turkish"), ("CZ", "czech"), ("HU", "hungarian"), ("RO", "romanian"), ("UA", "ukrainian"), ("BG", "bulgarian"), ("IL", "jewish")];
    const MORE: [(&str, &str); 5] = [("HR", "croatian"), ("SK", "slovak"), ("SI", "slovenian"), ("LV", "latvian"), ("LT", "lithuanian")];
    WORDS.iter().chain(&MORE).find(|w| w.0 == code).map_or(format!("en.{}", code.to_lowercase()), |w| format!("en.{}", w.1))
}
/// A country's two letters can be another country's list; its title tells.
fn right(title: &str, country: &str) -> bool { let f = |s: &str| s.chars().filter(|c| c.is_alphabetic()).take(4).collect::<String>().to_lowercase(); title.strip_prefix("Holidays in ").is_some_and(|t| f(t) == f(country)) }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tides { pub turns: Vec<Turn>, /** Kilometres from the town to the sea they are for. */ pub far: f64 }
/// What has been loaded for a choice.
#[derive(Clone, Default)]
pub struct Data { lists: HashMap<String, Arc<Vec<Event>>>, tides: Option<Tides>, almanac: Option<Arc<Almanac>>, /** Nothing that was asked for is missing. */ pub ready: bool, /** Still at work. */ pub busy: bool }

pub enum Ask { Load(Choice), /** A town or country, as typed. */ Find(String) }
pub enum News { Data(Box<(Choice, Data)>), /** What was asked, and what there is; none when nothing could be asked. */ Found(String, Option<Vec<Place>>) }

fn folder() -> PathBuf { data_dir().join("local") }
fn age(p: &std::path::Path) -> Option<Duration> { std::fs::metadata(p).ok()?.modified().ok()?.elapsed().ok().or(Some(Duration::ZERO)) }
/// Every list changes now and then, as new moons are announced. The tide is a forecast.
const LISTS_KEEP: Duration = Duration::from_secs(5 * 86400);
const TIDES_KEEP: Duration = Duration::from_secs(12 * 3600);

pub fn start(tell: Sender<News>, wake: Wake) -> Sender<Ask> {
    let (tx, rx) = channel();
    std::thread::spawn(move || run(rx, tell, wake));
    tx
}
fn run(rx: Receiver<Ask>, tell: Sender<News>, wake: Wake) {
    // when something was last asked for without success, so that no address is asked again and again
    let mut tried: HashMap<String, Instant> = HashMap::new();
    while let Ok(first) = rx.recv() {
        let mut next = None;
        for a in std::iter::once(first).chain(rx.try_iter()) {
            match a {
                Ask::Load(c) => next = Some(c),
                Ask::Find(s) => { let tell = tell.clone(); std::thread::spawn(move || { let f = find(&s); let _ = tell.send(News::Found(s, f)); wake.now() }); }
            }
        }
        let Some(c) = next else { continue };
        let say = |d: Data| { let _ = tell.send(News::Data(Box::new((c.clone(), d)))); wake.now() };
        clean(&c);
        if c.empty() { say(Data::default()); continue }
        let (mut d, due) = kept(&c);
        d.busy = !due.is_empty();
        say(d.clone());
        if due.is_empty() { continue }
        for item in due {
            if tried.get(&item).is_some_and(|t| t.elapsed() < Duration::from_secs(45)) { continue }
            if fetch(&item, &c) { tried.remove(&item); } else { tried.insert(item, Instant::now()); }
        }
        say(kept(&c).0);
    }
}

/// Removes what is no longer asked for.
fn clean(c: &Choice) {
    let keep: HashSet<String> = c.lists().into_iter().map(|l| l.0 + ".ics").chain(c.town().map(|_| "tide.json".into())).chain(c.traditions.contains(&Tradition::Chinese).then(|| "almanac.txt".into())).collect();
    for f in std::fs::read_dir(folder()).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().into_owned();
        if (n.ends_with(".ics") || n == "tide.json" || n == "almanac.txt") && !keep.contains(&n) { let _ = std::fs::remove_file(f.path()); }
    }
}
/// What is in the folder, and the names of what is missing or old.
fn kept(c: &Choice) -> (Data, Vec<String>) {
    let (mut d, mut due, mut missing) = (Data::default(), vec![], false);
    let text = |n: &str| std::fs::read_to_string(folder().join(n)).ok();
    for (l, own) in c.lists() {
        let n = format!("{l}.ics");
        // a country without a list of its own has an empty file
        match text(&n).and_then(|t| if own && t.is_empty() { Some(vec![]) } else { ical::read(&t).map(|x| x.1) }) { Some(v) => { d.lists.insert(l.clone(), Arc::new(v)); } None => missing = true }
        if !d.lists.contains_key(&l) || age(&folder().join(&n)).is_none_or(|a| a > LISTS_KEEP) { due.push(l) }
    }
    if let Some(p) = c.town() {
        d.tides = text("tide.json").and_then(|t| tides(&t, p));
        missing |= d.tides.is_none();
        if d.tides.is_none() || age(&folder().join("tide.json")).is_none_or(|a| a > TIDES_KEEP) { due.push("tide".into()) }
    }
    if c.traditions.contains(&Tradition::Chinese) {
        d.almanac = text("almanac.txt").and_then(|t| Almanac::load(&t)).map(Arc::new);
        if d.almanac.is_none() { missing = true; due.push("almanac".into()) }
    }
    d.ready = !missing;
    (d, due)
}
fn save(name: &str, text: &str) -> bool { let _ = std::fs::create_dir_all(folder()); write_whole(&folder().join(name), text).is_ok() }
/// Loads one thing, looks whether it is what it should be, and keeps it.
fn fetch(item: &str, c: &Choice) -> bool {
    match item {
        "tide" => {
            let Some(p) = c.town() else { return false };
            // to about a kilometre: the forecast is no finer, and nobody needs to know more
            let path = format!("/v1/marine?latitude={:.2}&longitude={:.2}&hourly=sea_level_height_msl&past_days=1&forecast_days=8&timeformat=unixtime&cell_selection=sea", p.lat, p.lon);
            let Some((code, t)) = get("marine-api.open-meteo.com", &path) else { return false };
            let Ok(v) = serde_json::from_str::<Value>(&t) else { return false };
            // a place without any sea is told so
            if code != 200 && v.get("error").is_none() { return false }
            let t = json!({"lat": p.lat, "lon": p.lon, "sea": if code == 200 { v } else { Value::Null } }).to_string();
            tides(&t, p).is_some() && save("tide.json", &t)
        }
        "almanac" => get("cdn.jsdelivr.net", "/npm/lunar-javascript@1.8.3/lunar.js").filter(|a| a.0 == 200).and_then(|a| extract(&a.1)).is_some_and(|t| save("almanac.txt", &t)),
        list => {
            let Some((code, t)) = get("calendar.google.com", &format!("/calendar/ical/{list}%23holiday%40group.v.calendar.google.com/public/basic.ics")) else { return false };
            let name = format!("{list}.ics");
            let own = c.place.as_ref().filter(|p| list_of(&p.code) == list && list == format!("en.{}", p.code.to_lowercase()));
            match (code, ical::read(&t), own) {
                (200, Some((title, _)), Some(p)) if !right(&title, &p.country) => save(&name, ""),
                (200, Some((_, v)), _) if !v.is_empty() => save(&name, &t),
                // not a failure that passes: there is no such list
                (400..=599, _, Some(_)) if !folder().join(&name).exists() => save(&name, ""),
                _ => false,
            }
        }
    }
}
fn tides(t: &str, p: &Place) -> Option<Tides> {
    let v: Value = serde_json::from_str(t).ok()?;
    let n = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64);
    if (n(&v, "lat")?, n(&v, "lon")?) != (p.lat, p.lon) { return None }
    let s = v.get("sea")?;
    if s.is_null() { return Some(Tides::default()) }
    let far = apart((p.lat, p.lon), (n(s, "latitude")?, n(s, "longitude")?));
    let h = s.get("hourly")?;
    let (a, b) = (h.get("time")?.as_array()?, h.get("sea_level_height_msl")?.as_array()?);
    let v: Vec<(i64, f32)> = a.iter().zip(b).filter_map(|(t, h)| Some((t.as_i64()?, h.as_f64()? as f32))).collect();
    // the tide of a distant coast says nothing about a town inland
    Some(Tides { turns: if far <= 60.0 { turns(&v) } else { vec![] }, far })
}
fn find(s: &str) -> Option<Vec<Place>> {
    let (code, t) = get("geocoding-api.open-meteo.com", &format!("/v1/search?name={}&count=5&language=en&format=json", escape(s)))?;
    if code != 200 { return None }
    Some(places(&t))
}
fn places(t: &str) -> Vec<Place> {
    let Ok(v) = serde_json::from_str::<Value>(t) else { return vec![] };
    let mut out: Vec<Place> = vec![];
    for r in v.get("results").and_then(Value::as_array).into_iter().flatten() {
        let s = |k: &str| r.get(k).cloned().unwrap_or("".into());
        let town = !r.get("feature_code").and_then(Value::as_str).is_some_and(|f| f.starts_with("PCL"));
        let region = if town { s("admin1") } else { "".into() };
        let p = Place::load(&json!({"name": s("name"), "region": region, "country": s("country"), "code": s("country_code"), "lat": r.get("latitude"), "lon": r.get("longitude"), "zone": s("timezone"), "town": town}));
        if let Some(p) = p && !out.iter().any(|x| x.full() == p.full()) { out.push(p) }
    }
    out.truncate(4);
    out
}

/// What the panel reads from: the choice, what there is for it, and words already worked out.
#[derive(Default)]
pub struct Local { pub choice: Choice, pub data: Data, feasts: HashMap<Tradition, Vec<Event>>, /** The country's days off. */ pub country: Vec<Event>, zones: RefCell<HashMap<i64, i64>>, days: RefCell<HashMap<(Tradition, i64), Rc<Day>>>, marks: RefCell<HashMap<(Tradition, i64), Rc<str>>>, /** The last search for a place. */ pub found: Option<(String, Option<Vec<Place>>)> }
impl Local {
    pub fn new(choice: Choice) -> Self { Self { choice, ..Default::default() } }
    /// Another choice. What is there already goes on being shown while the rest is loaded.
    pub fn choose(&mut self, c: Choice) { let mut d = std::mem::take(&mut self.data); d.busy = !c.empty(); self.set(c, d) }
    pub fn set(&mut self, c: Choice, d: Data) {
        self.country = c.place.as_ref().and_then(|p| d.lists.get(&list_of(&p.code))).map_or(vec![], |v| { let off = v.iter().any(|e| e.public); v.iter().filter(|e| e.public || !off).cloned().collect() });
        self.feasts = c.traditions.iter().map(|t| {
            let mut v: Vec<Event> = t.lists().iter().filter_map(|l| d.lists.get(*l)).flat_map(|v| v.iter()).filter(|e| t.owns(e)).cloned().collect();
            if *t == Tradition::Buddhist {
                // the country's own day for it comes before Thailand's
                let own: Vec<Event> = self.country.iter().filter(|e| t.owns(e) && !v.contains(e)).cloned().collect();
                v.retain(|e| !(e.name.contains("Visakha") && own.iter().any(|o| (o.from - e.from).abs() < 32 && !o.name.contains("Makha"))));
                v.extend(own);
            }
            v.sort_by_key(|e| e.from);
            (*t, v)
        }).collect();
        if c.place != self.choice.place { self.zones.borrow_mut().clear() }
        (self.choice, self.data) = (c, d);
        self.days.borrow_mut().clear();
        self.marks.borrow_mut().clear();
    }
    pub fn feasts(&self, t: Tradition) -> &[Event] { self.feasts.get(&t).map_or(&[], |v| v) }
    /// The high and low tides of a day, there, and how far away that sea is.
    pub fn tides(&self, day: i64) -> Option<(Vec<Turn>, f64)> {
        let t = self.data.tides.as_ref()?;
        Some((t.turns.iter().filter(|t| (t.at + self.zone(t.at.div_euclid(86400))).div_euclid(86400) == day).copied().collect(), t.far))
    }
    /// A moment as the clocks there show it.
    pub fn time(&self, unix: i64) -> String { clock_at(((unix + self.zone(unix.div_euclid(86400))).rem_euclid(86400) / 60) as u32) }
    fn zone(&self, day: i64) -> i64 { *self.zones.borrow_mut().entry(day).or_insert_with(|| zone(self.choice.place.as_ref().map_or("", |p| &p.zone), day * 86400 + 43200)) }
    fn ctx<R>(&self, t: Tradition, f: impl FnOnce(&Ctx) -> R) -> R {
        let p = self.choice.place.as_ref();
        f(&Ctx { at: self.choice.town().map(|p| (p.lat, p.lon)), country: p.map_or("", |p| &p.code), zone: &|d| self.zone(d), clock: &clock_at, almanac: self.data.almanac.as_deref(), feasts: self.feasts(t), ready: self.data.ready })
    }
    pub fn day(&self, t: Tradition, day: i64) -> Rc<Day> {
        if let Some(d) = self.days.borrow().get(&(t, day)) { return d.clone() }
        let d = Rc::new(self.ctx(t, |c| tradition::about(t, day, c)));
        self.days.borrow_mut().insert((t, day), d.clone());
        d
    }
    pub fn mark(&self, t: Tradition, day: i64) -> Rc<str> {
        if let Some(m) = self.marks.borrow().get(&(t, day)) { return m.clone() }
        let m: Rc<str> = self.ctx(t, |c| tradition::mark(t, day, c)).into();
        self.marks.borrow_mut().insert((t, day), m.clone());
        m
    }
}
/// How often to look whether something kept has become old.
pub const AGAIN: Duration = Duration::from_secs(3600);


#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::month::number;
    #[test]
    fn choices_survive_a_round_trip() {
        let p = Place { name: "Exampletown".into(), region: "North".into(), country: "Examplia".into(), code: "EX".into(), lat: 1.5, lon: -2.25, zone: "Europe/London".into(), town: true };
        let c = Choice { place: Some(p.clone()), shown: Some(Tradition::Hebrew), ..Default::default() }.flip(Tradition::Hebrew).flip(Tradition::Chinese);
        assert_eq!(Choice::load(Some(&serde_json::from_str(&c.save().to_string()).unwrap())), c);
        assert_eq!((c.traditions.clone(), c.tab(), p.full().as_str()), (vec![Tradition::Chinese, Tradition::Hebrew], Some(Tradition::Hebrew), "Exampletown, North, Examplia"));
        for s in ["null", "3", "{}", r#"{"place":{"name":"x","code":"../..","lat":1,"lon":1,"town":true}}"#, r#"{"place":{"name":"x","code":"MY","lat":1e9,"lon":1,"town":true},"traditions":["Nonsense"]}"#] { assert!(Choice::load(Some(&serde_json::from_str(s).unwrap())).empty(), "{s}") }
        let all = Tradition::ALL.into_iter().fold(Choice::default(), |c, t| c.flip(t));
        assert_eq!(all.traditions.len(), Tradition::MOST);
    }
    #[test]
    fn answers_about_places() {
        let v = places(r#"{"results":[{"name":"Brighton","latitude":50.83,"longitude":-0.14,"feature_code":"PPLA","country_code":"GB","timezone":"Europe/London","country":"United Kingdom","admin1":"England"},{"name":"United Kingdom","latitude":54.76,"longitude":-2.7,"feature_code":"PCLI","country_code":"GB","timezone":"Europe/London","country":"United Kingdom"},{"name":"Nowhere"}]}"#);
        assert_eq!(v.iter().map(Place::full).collect::<Vec<_>>(), ["Brighton, England, United Kingdom", "United Kingdom"]);
        assert!(v[0].town && !v[1].town && places("no").is_empty() && places("{}").is_empty());
    }
    #[test]
    fn lists_of_countries() {
        assert_eq!([list_of("MY"), list_of("SA"), list_of("ZA"), list_of("LK"), list_of("LT")], ["en.malaysia", "en.saudiarabian", "en.sa", "en.lk", "en.lithuanian"]);
        assert!(right("Holidays in Myanmar (Burma)", "Myanmar") && !right("Holidays in South Africa", "Saudi Arabia") && !right("x", "x"));
    }
    #[test]
    fn a_tide_forecast() {
        let p = Place { lat: 50.8, lon: -0.1, ..Default::default() };
        let t = |lat: f64| json!({"lat": 50.8, "lon": -0.1, "sea": {"latitude": lat, "longitude": -0.2, "hourly": {"time": (0..48).map(|h| h * 3600).collect::<Vec<i64>>(), "sea_level_height_msl": (0..48).map(|h| (h as f64 / 2.0).sin()).collect::<Vec<_>>()}}}).to_string();
        assert!(tides(&t(50.85), &p).unwrap().turns.len() >= 6 && tides(&t(57.0), &p).unwrap().turns.is_empty());
        assert!(tides(&t(50.85), &Place { lat: 52.0, ..p.clone() }).is_none() && tides("{}", &p).is_none());
        assert_eq!(tides(r#"{"lat":50.8,"lon":-0.1,"sea":null}"#, &p), Some(Tides::default()));
    }
    /// Our own sums against the calendars Windows has.
    #[test]
    fn agrees_with_windows() {
        use crate::core::{hebrew::hebrew, hijri::{Rule, hijri}, lunar::lunar};
        use windows::{Foundation::DateTime, Globalization::Calendar, core::HSTRING};
        let make = |n: &str| { let c = Calendar::new().unwrap(); c.ChangeCalendarSystem(&HSTRING::from(n)).unwrap(); c.ChangeTimeZone(&HSTRING::from("UTC")).unwrap(); c };
        let (cn, uq, he) = (make("ChineseLunarCalendar"), make("UmAlQuraCalendar"), make("HebrewCalendar"));
        let (mut off, mut off_uq) = (vec![], 0);
        for n in number(1990, 1, 1)..number(2050, 1, 1) {
            let t = DateTime { universal_time: (n * 86400 + 43200 + 11_644_473_600) * 10_000_000 };
            let l = lunar(n, 8.0);
            cn.SetDateTime(t).unwrap();
            // Windows numbers the months of a long year straight through
            let (m, d) = (cn.Month().unwrap(), cn.Day().unwrap() as u32);
            if d != l.day || !(m == l.month as i32 || m == l.month as i32 + 1) { off.push((crate::core::month::civil(n), m, d, l)) }
            he.SetDateTime(t).unwrap();
            let h = hebrew(n);
            assert_eq!((he.Year().unwrap() as i64, he.Day().unwrap() as u32), (h.0, h.2));
            if (number(2016, 1, 1)..number(2040, 1, 1)).contains(&n) { uq.SetDateTime(t).unwrap(); let h = hijri(n, Rule::Mecca); off_uq += ((uq.Year().unwrap(), uq.Month().unwrap() as u32, uq.Day().unwrap() as u32) != h) as i32 }
        }
        println!("Chinese days that differ: {} {:?}; Umm al-Qura days that differ: {off_uq} of 8766", off.len(), off.iter().take(4).collect::<Vec<_>>());
        assert!(off.len() < 40 && off_uq < 200);
    }
}
