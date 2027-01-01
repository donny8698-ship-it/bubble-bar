//! The church year, counted from Easter and Christmas.
use super::month::{civil, number, weekday};

/// Easter as the Western churches keep it.
pub fn easter(y: i32) -> i64 {
    let (a, b, c) = (y % 19, y / 100, y % 100);
    let h = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
    let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let n = h + l - 7 * m + 114;
    number(y, (n / 31) as u32, (n % 31 + 1) as u32)
}
/// Easter as the Orthodox churches keep it.
pub fn pascha(y: i32) -> i64 {
    let d = (19 * (y % 19) + 15) % 30;
    let n = d + (2 * (y % 4) + 4 * (y % 7) - d + 34) % 7 + 114;
    number(y, (n / 31) as u32, (n % 31 + 1) as u32) + (y / 100 - y / 400 - 2) as i64
}
/// The first Sunday of Advent.
pub fn advent(y: i32) -> i64 { let c = number(y, 12, 25); c - 21 - (weekday(y, 12, 25) as i64 + 1).rem_euclid(7) - if weekday(y, 12, 25) == 6 { 7 } else { 0 } }

/// The season a day is in, its colour, and the day the next one starts.
pub fn season(day: i64) -> (&'static str, &'static str, i64) {
    let y = civil(day).0;
    let e = easter(y);
    for (until, name, color) in [
        (number(y, 1, 6), "Christmas", "white"), (e - 46, "Ordinary Time", "green"), (e - 7, "Lent", "purple"), (e - 3, "Holy Week", "red"), (e, "The three days before Easter", "white"), (e + 49, "Easter", "white"),
        (e + 50, "Pentecost", "red"), (advent(y), "Ordinary Time", "green"), (number(y, 12, 25), "Advent", "purple"), (number(y + 1, 1, 6), "Christmas", "white")] {
        if day < until { return (name, color, until) }
    }
    unreachable!("the last season ends next year")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_years() {
        for (y, e, p, a) in [(2024, (3, 31), (5, 5), (12, 1)), (2025, (4, 20), (4, 20), (11, 30)), (2026, (4, 5), (4, 12), (11, 29)), (2027, (3, 28), (5, 2), (11, 28)), (2022, (4, 17), (4, 24), (11, 27)), (2023, (4, 9), (4, 16), (12, 3))] {
            assert_eq!([easter(y), pascha(y), advent(y)], [number(y, e.0, e.1), number(y, p.0, p.1), number(y, a.0, a.1)], "{y}");
        }
    }
    #[test]
    fn seasons() {
        let s = |y, m, d| season(number(y, m, d)).0;
        assert_eq!([s(2027, 1, 1), s(2027, 1, 20), s(2027, 2, 10), s(2027, 3, 21), s(2027, 3, 26), s(2027, 3, 28), s(2027, 5, 16), s(2027, 7, 1), s(2027, 11, 28), s(2027, 12, 25)],
            ["Christmas", "Ordinary Time", "Lent", "Holy Week", "The three days before Easter", "Easter", "Pentecost", "Ordinary Time", "Advent", "Christmas"]);
        assert_eq!(season(number(2027, 2, 9)).2, number(2027, 2, 10));
    }
}
