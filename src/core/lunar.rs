//! The Chinese calendar, worked out from the sun and the moon, and what hangs on it: the sixty-day round, the twelve day types, lucky hours and the Japanese six-day week.
use super::{month::{civil, number}, sky::*};

const DAY: f64 = 86400.0;
/// The moment a day starts, `zone` hours ahead of world time.
fn start(day: i64, zone: f64) -> f64 { day as f64 * DAY - zone * 3600.0 }
fn day_of(t: f64, zone: f64) -> i64 { ((t + zone * 3600.0) / DAY).floor() as i64 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lunar { pub year: i32, pub month: u32, pub day: u32, /** The second month with this number in a year of thirteen. */ pub leap: bool }

/// The first day of the month that `day` is in.
fn begins(day: i64, zone: f64) -> i64 {
    let end = start(day + 1, zone);
    let mut x = next_phase(0.0, end - 32.0 * DAY);
    loop { let n = next_phase(0.0, x + 20.0 * DAY); if n >= end { return day_of(x, zone) } x = n }
}
fn after(first: i64, zone: f64) -> i64 { begins(first + 31, zone) }
/// The start of the month with the winter solstice in it, which is always the eleventh.
fn eleventh(year: i32, zone: f64) -> i64 { begins(day_of(next_sun(270.0, start(number(year, 12, 10), zone)), zone), zone) }

pub fn lunar(day: i64, zone: f64) -> Lunar {
    let first = begins(day, zone);
    let y = civil(first).0;
    let y = if first >= eleventh(y, zone) { y } else { y - 1 };
    let (a, b) = (eleventh(y, zone), eleventh(y + 1, zone));
    let months = |from: i64, to: i64| ((to - from) as f64 / 29.530588).round() as u32;
    let at = months(a, first);
    let mut leap = 99;
    if months(a, b) == 13 {
        // the first month in which the sun does not pass a multiple of thirty
        let mut s = a;
        for i in 0..13 {
            let n = after(s, zone);
            if i > 0 && (sun(start(s, zone)) / 30.0).floor() == (sun(start(n, zone)) / 30.0).floor() { leap = i; break }
            s = n;
        }
    }
    let n = at - (at >= leap) as u32;
    Lunar { year: y + (n >= 2) as i32, month: (n + 10) % 12 + 1, day: (day - first + 1) as u32, leap: at == leap }
}

/// Where a day is in the round of sixty. The remainder by ten is its stem, by twelve its animal.
pub fn round_day(day: i64) -> usize { (day - 10957 + 54).rem_euclid(60) as usize }
/// The month between two solar terms: its place in the round of sixty.
pub fn round_month(day: i64) -> usize {
    let m = ((sun(start(day + 1, 8.0)) - 315.0).rem_euclid(360.0) / 30.0).floor() as i64;
    ((solar_year(day) as i64 - 4) * 12 + 2 + m).rem_euclid(60) as usize
}
/// The year that starts in early February.
fn solar_year(day: i64) -> i32 { let (y, m, _) = civil(day); if m < 3 && (200.0..315.0).contains(&sun(start(day + 1, 8.0))) { y - 1 } else { y } }
pub fn round_year(lunar: i32) -> usize { (lunar - 4).rem_euclid(60) as usize }

pub const STEMS: [(&str, &str); 10] = [("甲", "Wood"), ("乙", "Wood"), ("丙", "Fire"), ("丁", "Fire"), ("戊", "Earth"), ("己", "Earth"), ("庚", "Metal"), ("辛", "Metal"), ("壬", "Water"), ("癸", "Water")];
pub const ANIMALS: [(&str, &str); 12] = [("子", "Rat"), ("丑", "Ox"), ("寅", "Tiger"), ("卯", "Rabbit"), ("辰", "Dragon"), ("巳", "Snake"), ("午", "Horse"), ("未", "Goat"), ("申", "Monkey"), ("酉", "Rooster"), ("戌", "Dog"), ("亥", "Pig")];
/// "庚辰" and "Metal Dragon".
pub fn named(i: usize) -> (String, String) { let (s, a) = (STEMS[i % 10], ANIMALS[i % 12]); (format!("{}{}", s.0, a.0), format!("{} {}", s.1, a.1)) }

/// One of twelve kinds of day that follow each other.
pub fn kind(day: i64) -> (&'static str, &'static str) {
    const K: [(&str, &str); 12] = [("建", "Establish"), ("除", "Remove"), ("满", "Full"), ("平", "Balance"), ("定", "Settle"), ("执", "Hold"), ("破", "Break"), ("危", "Danger"), ("成", "Success"), ("收", "Receive"), ("开", "Open"), ("闭", "Close")];
    K[(round_day(day) % 12 + 12 - round_month(day) % 12) % 12]
}
/// The animal that a day clashes with.
pub fn clash(day: i64) -> &'static str { ANIMALS[(round_day(day) + 6) % 12].1 }
/// The lucky hours as `(from, to)`; 23 to 1 comes last.
pub fn hours(day: i64) -> Vec<(u32, u32)> {
    let from = [8, 10, 0, 2, 4, 6][round_day(day) % 6];
    let good = |h: usize| [0, 1, 4, 5, 7, 10].contains(&((h + 12 - from) % 12));
    let mut v: Vec<(u32, u32)> = vec![];
    for h in (1..12).filter(|h| good(*h)) {
        let (a, b) = (h as u32 * 2 - 1, h as u32 * 2 + 1);
        match v.last_mut() { Some(l) if l.1 == a => l.1 = b, _ => v.push((a, b)) }
    }
    if good(0) { match v.last_mut() { Some(l) if l.1 == 23 => l.1 = 1, _ => v.push((23, 1)) } }
    v
}

pub const TERMS: [(&str, &str); 24] = [("春分", "Spring Equinox"), ("清明", "Clear and Bright"), ("谷雨", "Grain Rain"), ("立夏", "Start of Summer"), ("小满", "Small Grain"), ("芒种", "Grain in Ear"), ("夏至", "Summer Solstice"), ("小暑", "Minor Heat"), ("大暑", "Major Heat"), ("立秋", "Start of Autumn"), ("处暑", "End of Heat"), ("白露", "White Dew"), ("秋分", "Autumn Equinox"), ("寒露", "Cold Dew"), ("霜降", "Frost Descent"), ("立冬", "Start of Winter"), ("小雪", "Minor Snow"), ("大雪", "Major Snow"), ("冬至", "Winter Solstice"), ("小寒", "Minor Cold"), ("大寒", "Major Cold"), ("立春", "Start of Spring"), ("雨水", "Rain Water"), ("惊蛰", "Insects Awaken")];
/// The next of the twenty-four marks of the year on or after a day, and its day.
pub fn term(day: i64, zone: f64) -> (usize, i64) {
    let t = start(day, zone);
    let i = (sun(t) / 15.0).floor() as usize + 1;
    (i % 24, day_of(next_sun(i as f64 * 15.0 % 360.0, t), zone))
}
/// "廿四".
pub fn day_name(d: u32) -> String {
    const N: [&str; 11] = ["", "一", "二", "三", "四", "五", "六", "七", "八", "九", "十"];
    match d { 0..=10 => format!("初{}", N[d as usize]), 20 => "二十".into(), 30 => "三十".into(), _ => format!("{}{}", if d < 20 { "十" } else { "廿" }, N[(d % 10) as usize]) }
}
pub fn month_name(l: &Lunar) -> String { format!("{}{}月", if l.leap { "闰" } else { "" }, ["正", "二", "三", "四", "五", "六", "七", "八", "九", "十", "十一", "十二"][l.month as usize - 1]) }
/// The day in the Japanese round of six: 0 Taian, then Shakko, Sensho, Tomobiki, Senbu, Butsumetsu.
pub fn six(l: &Lunar) -> usize { ((l.month + l.day) % 6) as usize }

#[cfg(test)]
mod tests {
    use super::*;
    fn on(y: i32, m: u32, d: u32) -> Lunar { lunar(number(y, m, d), 8.0) }
    #[test]
    fn known_days() {
        for ((y, m, d), (ly, lm, ld)) in [((2027, 1, 1), (2026, 11, 24)), ((2027, 1, 8), (2026, 12, 1)), ((2027, 2, 5), (2026, 12, 29)), ((2027, 2, 6), (2027, 1, 1)), ((2026, 6, 19), (2026, 5, 5)), ((2026, 9, 25), (2026, 8, 15)), ((2024, 2, 10), (2024, 1, 1)), ((2000, 2, 5), (2000, 1, 1))] {
            assert_eq!(on(y, m, d), Lunar { year: ly, month: lm, day: ld, leap: false }, "{y}-{m}-{d}");
        }
    }
    #[test]
    fn leap_months() {
        // published: 2020 fourth, 2023 second, 2025 sixth, 2028 fifth, 2031 third, 2033 eleventh
        for (y, want) in [(2020, 4), (2023, 2), (2025, 6), (2028, 5), (2031, 3), (2033, 11)] {
            let leaps: Vec<u32> = (number(y, 2, 25)..number(y + 1, 2, 1)).map(|d| lunar(d, 8.0)).filter(|l| l.leap && l.day == 1).map(|l| l.month).collect();
            assert_eq!(leaps, [want], "{y}");
        }
    }
    #[test]
    fn the_round_of_sixty() {
        let d = number(2027, 1, 1);
        assert_eq!((named(round_day(d)).0, named(round_month(d)).0, kind(d).0, clash(d)), ("庚辰".into(), "庚子".into(), "定", "Dog"));
        assert_eq!((named(round_day(d + 1)).0, kind(d + 1).0, clash(d + 1)), ("辛巳".into(), "执", "Pig"));
        assert_eq!(hours(d), [(3, 5), (7, 11), (15, 19), (21, 23)]);
        assert_eq!(hours(d + 1), [(1, 3), (7, 9), (11, 15), (19, 23)]);
        assert_eq!(named(round_year(2026)), ("丙午".into(), "Fire Horse".into()));
        // the day after the Start of Spring is in a new solar year
        assert_eq!([named(round_month(number(2027, 2, 3))).0, named(round_month(number(2027, 2, 4))).0], ["辛丑", "壬寅"]);
    }
    #[test]
    fn terms_and_six_day_week() {
        assert_eq!(term(number(2027, 1, 1), 8.0), (19, number(2027, 1, 5)));
        assert_eq!(term(number(2026, 12, 22), 8.0), (18, number(2026, 12, 22)));
        assert_eq!(TERMS[term(number(2027, 3, 15), 8.0).0].1, "Spring Equinox");
        assert_eq!([six(&lunar(number(2027, 1, 1), 9.0)), six(&lunar(number(2027, 1, 2), 9.0))], [5, 0]);
        assert_eq!([day_name(1), day_name(10), day_name(15), day_name(20), day_name(24), day_name(30)], ["初一", "初十", "十五", "二十", "廿四", "三十"]);
    }
}
