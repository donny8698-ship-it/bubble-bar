//! The Islamic calendar. Months begin when the new crescent can be seen, so the real day is announced; this is the day it is expected.
use super::{month::number, sky::*};

/// Whose way of expecting the crescent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule { /** Saudi Arabia: the moon sets after the sun in Mecca. */ Mecca, /** Malaysia, Indonesia, Brunei and Singapore: 3° high and 6.4° from the sun. */ East }
impl Rule { pub fn of(code: &str) -> Self { if ["MY", "ID", "BN", "SG"].contains(&code) { Self::East } else { Self::Mecca } } }

pub const MONTHS: [(&str, &str); 12] = [("Muharram", "محرم"), ("Safar", "صفر"), ("Rabi al-Awwal", "ربيع الأول"), ("Rabi al-Thani", "ربيع الآخر"), ("Jumada al-Ula", "جمادى الأولى"), ("Jumada al-Akhirah", "جمادى الآخرة"), ("Rajab", "رجب"), ("Shaban", "شعبان"), ("Ramadan", "رمضان"), ("Shawwal", "شوال"), ("Dhu al-Qadah", "ذو القعدة"), ("Dhu al-Hijjah", "ذو الحجة")];

/// The first day of the month that follows a new moon.
fn first(new: f64, rule: Rule) -> i64 {
    let (lat, lon, zone) = if rule == Rule::Mecca { (21.42, 39.83, 3.0) } else { (6.0, 99.8, 8.0) };
    let day = ((new + zone * 3600.0) / 86400.0).floor();
    let seen = daylight(day * 86400.0 - zone * 3600.0, lat, lon).is_some_and(|(_, set)| {
        let (high, far) = moon_at(set, lat, lon);
        new < set && if rule == Rule::Mecca { high > -0.9 } else { high >= 3.0 && far >= 6.4 }
    });
    day as i64 + if seen { 1 } else { 2 }
}
/// Year, month and day.
pub fn hijri(day: i64, rule: Rule) -> (i32, u32, u32) {
    let mut x = next_phase(0.0, (day - 34) as f64 * 86400.0);
    loop { let n = next_phase(0.0, x + 20.0 * 86400.0); if first(n, rule) > day { break } x = n }
    // counted from the month that began 1448, on 17 June 2026
    let n = 1448 * 12 + ((x - (number(2026, 6, 15) * 86400) as f64) / 86400.0 / 29.530588).round() as i64;
    (n.div_euclid(12) as i32, n.rem_euclid(12) as u32 + 1, (day - first(x, rule) + 1) as u32)
}
/// The next day, from `day` on, that is this day of this month.
pub fn next(day: i64, rule: Rule, month: u32, d: u32) -> i64 {
    let (_, m, now) = hijri(day, rule);
    let mut n = day + ((month + 12 - m) % 12) as i64 * 29 - now as i64 + d as i64;
    if n < day { n += 350 }
    while { let h = hijri(n, rule); (h.1, h.2) != (month, d) } { n += 1 }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_announced_in_malaysia() {
        for (y, m, d, h) in [(2022, 7, 30, (1444, 1, 1)), (2023, 3, 23, (1444, 9, 1)), (2023, 4, 22, (1444, 10, 1)), (2023, 7, 19, (1445, 1, 1)), (2024, 3, 12, (1445, 9, 1)), (2024, 4, 10, (1445, 10, 1)), (2024, 6, 17, (1445, 12, 10)), (2024, 7, 7, (1446, 1, 1)), (2025, 3, 2, (1446, 9, 1)), (2025, 3, 31, (1446, 10, 1)), (2025, 6, 7, (1446, 12, 10)), (2025, 6, 27, (1447, 1, 1)), (2026, 2, 19, (1447, 9, 1)), (2026, 3, 21, (1447, 10, 1)), (2026, 5, 27, (1447, 12, 10)), (2026, 6, 17, (1448, 1, 1))] {
            assert_eq!(hijri(number(y, m, d), Rule::East), h, "{y}-{m}-{d}");
        }
    }
    #[test]
    fn days_follow_each_other() {
        for rule in [Rule::East, Rule::Mecca] {
            let mut was = hijri(number(2024, 1, 1), rule);
            for n in number(2024, 1, 2)..number(2032, 1, 1) {
                let h = hijri(n, rule);
                assert!(h == (was.0, was.1, was.2 + 1) && h.2 <= 30 || h.2 == 1 && was.2 >= 29 && (h.0 * 12 + h.1 as i32) == was.0 * 12 + was.1 as i32 + 1, "{was:?} then {h:?}");
                was = h;
            }
        }
        let d = number(2027, 1, 1);
        assert_eq!(next(d, Rule::Mecca, 9, 1), number(2027, 2, 8));
        assert_eq!(next(d, Rule::East, 10, 1), number(2027, 3, 10));
        assert_eq!(next(number(2027, 2, 8), Rule::Mecca, 9, 1), number(2027, 2, 8));
    }
}
