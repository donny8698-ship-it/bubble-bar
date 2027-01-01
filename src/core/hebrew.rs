//! The Hebrew calendar, which is pure arithmetic.

pub const MONTHS: [(&str, &str); 14] = [("Tishrei", "תשרי"), ("Cheshvan", "חשוון"), ("Kislev", "כסלו"), ("Tevet", "טבת"), ("Shevat", "שבט"), ("Adar I", "אדר א׳"), ("Adar II", "אדר ב׳"), ("Nisan", "ניסן"), ("Iyar", "אייר"), ("Sivan", "סיוון"), ("Tammuz", "תמוז"), ("Av", "אב"), ("Elul", "אלול"), ("Adar", "אדר")];

fn elapsed(y: i64) -> i64 {
    let m = (235 * y - 234).div_euclid(19);
    let d = 29 * m + (12084 + 13753 * m).div_euclid(25920);
    d + ((3 * (d + 1)).rem_euclid(7) < 3) as i64
}
/// The day of Rosh Hashanah.
pub fn new_year(y: i64) -> i64 {
    let (a, b, c) = (elapsed(y - 1), elapsed(y), elapsed(y + 1));
    -1373427 - 719163 + b + if c - b == 356 { 2 } else if b - a == 382 { 1 } else { 0 }
}
pub fn leap(y: i64) -> bool { (7 * y + 1).rem_euclid(19) < 7 }

/// Year, which of `MONTHS`, and day.
pub fn hebrew(day: i64) -> (i64, usize, u32) {
    let mut y = (day + 1373427 + 719163) * 98496 / 35975351 + 2;
    while new_year(y) > day { y -= 1 }
    let (start, long) = (new_year(y), new_year(y + 1) - new_year(y));
    let mut d = day - start;
    let months: &[usize] = if leap(y) { &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12] } else { &[0, 1, 2, 3, 4, 13, 7, 8, 9, 10, 11, 12] };
    for &m in months {
        let n = match m { 1 if long % 10 == 5 => 30, 2 if long % 10 == 3 => 29, 0 | 2 | 4 | 5 | 7 | 9 | 11 => 30, _ => 29 };
        if d < n { return (y, m, d as u32 + 1) }
        d -= n;
    }
    unreachable!("a year has as many days as its months")
}
/// A number in Hebrew letters, without the thousands: 22 is "כ״ב".
pub fn letters(n: u32) -> String {
    let (mut n, mut v) = (n % 1000, vec![]);
    for (k, c) in [(400, 'ת'), (300, 'ש'), (200, 'ר'), (100, 'ק'), (90, 'צ'), (80, 'פ'), (70, 'ע'), (60, 'ס'), (50, 'נ'), (40, 'מ'), (30, 'ל'), (20, 'כ'), (10, 'י'), (9, 'ט'), (8, 'ח'), (7, 'ז'), (6, 'ו'), (5, 'ה'), (4, 'ד'), (3, 'ג'), (2, 'ב'), (1, 'א')] {
        // 15 and 16 would spell a name of God, so they are 9 and 6, 9 and 7
        if n == 15 || n == 16 { v.extend(['ט', if n == 15 { 'ו' } else { 'ז' }]); break }
        while n >= k { v.push(c); n -= k }
    }
    if v.len() == 1 { v.push('׳') } else { let i = v.len() - 1; v.insert(i, '״') }
    v.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::month::number;
    #[test]
    fn known_days() {
        for (y, m, d, h) in [(2027, 1, 1, (5787, 3, 22)), (2026, 9, 12, (5787, 0, 1)), (2027, 1, 23, (5787, 4, 15)), (2027, 3, 23, (5787, 6, 14)), (2027, 4, 22, (5787, 7, 15)), (2024, 10, 3, (5785, 0, 1)), (2025, 3, 14, (5785, 13, 14)), (2023, 9, 16, (5784, 0, 1))] {
            assert_eq!(hebrew(number(y, m, d)), h, "{y}-{m}-{d}");
        }
        assert!(leap(5787) && !leap(5786) && leap(5784));
    }
    #[test]
    fn days_follow_each_other() {
        let mut was = hebrew(-40000);
        for n in -39999..60000 { let h = hebrew(n); assert!(h == (was.0, was.1, was.2 + 1) && h.2 <= 30 || h.2 == 1 && was.2 >= 29, "{was:?} then {h:?}"); was = h }
    }
    #[test]
    fn numbers_as_letters() { assert_eq!([letters(22), letters(15), letters(16), letters(5), letters(5787), letters(30)], ["כ״ב", "ט״ו", "ט״ז", "ה׳", "תשפ״ז", "ל׳"]) }
}
