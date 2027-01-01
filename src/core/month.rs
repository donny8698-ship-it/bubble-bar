//! Calendar sums, without the system: which days to show for a month.

pub fn days_in(y: i32, m: u32) -> u32 { match m { 4 | 6 | 9 | 11 => 30, 2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29, 2 => 28, _ => 31 } }
/// Days since 1 January 1970, and back.
pub fn number(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - (m <= 2) as i64;
    let (e, m) = (y.div_euclid(400), m as i64);
    let of = y.rem_euclid(400);
    let day = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    e * 146097 + of * 365 + of / 4 - of / 100 + day - 719468
}
pub fn civil(n: i64) -> (i32, u32, u32) {
    let z = n + 719468;
    let (e, d) = (z.div_euclid(146097), z.rem_euclid(146097));
    let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
    let r = d - (365 * y + y / 4 - y / 100);
    let p = (5 * r + 2) / 153;
    let m = if p < 10 { p + 3 } else { p - 9 };
    ((y + e * 400 + (m <= 2) as i64) as i32, m as u32, (r - (153 * p + 2) / 5 + 1) as u32)
}
/// Monday is 0.
pub fn weekday(y: i32, m: u32, d: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    ((y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + T[m as usize - 1] + d as i32).rem_euclid(7) as u32 + 6) % 7
}
/// The month `by` months away.
pub fn moved(y: i32, m: u32, by: i32) -> (i32, u32) { let n = y * 12 + m as i32 - 1 + by; (n.div_euclid(12), n.rem_euclid(12) as u32 + 1) }
/// Six weeks as `(day, in this month)`, starting on weekday `first` (Monday 0).
pub fn grid(y: i32, m: u32, first: u32) -> [(u32, bool); 42] {
    let lead = (weekday(y, m, 1) + 7 - first % 7) % 7;
    let (py, pm) = moved(y, m, -1);
    let (len, before) = (days_in(y, m), days_in(py, pm));
    std::array::from_fn(|i| { let i = i as u32; if i < lead { (before - lead + 1 + i, false) } else if i - lead < len { (i - lead + 1, true) } else { (i - lead - len + 1, false) } })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_days() {
        for (y, m, d, w) in [(2026, 12, 29, 1), (2000, 1, 1, 5), (2024, 2, 29, 3), (1900, 1, 1, 0), (2100, 3, 1, 0)] { assert_eq!(weekday(y, m, d), w, "{y}-{m}-{d}") }
        assert_eq!([days_in(2024, 2), days_in(2100, 2), days_in(2000, 2), days_in(2026, 12)], [29, 28, 29, 31]);
        assert_eq!([moved(2026, 12, 1), moved(2026, 1, -1), moved(2026, 6, -30)], [(2027, 1), (2025, 12), (2023, 12)]);
    }
    #[test]
    fn days_in_a_row() {
        assert_eq!([number(1970, 1, 1), number(2000, 3, 1), number(2027, 1, 1)], [0, 11017, 20819]);
        for n in (-200_000..200_000).step_by(37) { let (y, m, d) = civil(n); assert_eq!(number(y, m, d), n); assert_eq!((n + 3).rem_euclid(7) as u32, weekday(y, m, d)) }
    }
    #[test]
    fn every_month_is_whole_and_in_order() {
        for n in 0..1200 {
            let (y, m) = moved(1990, 1, n);
            for first in 0..7 {
                let g = grid(y, m, first);
                let own: Vec<u32> = g.iter().filter(|d| d.1).map(|d| d.0).collect();
                assert_eq!(own, (1..=days_in(y, m)).collect::<Vec<_>>());
                let at = g.iter().position(|d| d.1).unwrap() as u32;
                assert!(at < 7 && (first + at) % 7 == weekday(y, m, 1), "{y}-{m} from {first}");
            }
        }
    }
}
