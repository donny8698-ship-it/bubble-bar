//! What a Hindu almanac gives for a day: the moon day, the moon's star, the Tamil month, and hours to keep clear of.
use super::{month::{civil, weekday}, sky::*};

pub const TITHIS: [&str; 15] = ["Prathama", "Dwitiya", "Tritiya", "Chaturthi", "Panchami", "Shashthi", "Saptami", "Ashtami", "Navami", "Dashami", "Ekadashi", "Dwadashi", "Trayodashi", "Chaturdashi", "Purnima"];
pub const STARS: [&str; 27] = ["Ashwini", "Bharani", "Krittika", "Rohini", "Mrigashira", "Ardra", "Punarvasu", "Pushya", "Ashlesha", "Magha", "Purva Phalguni", "Uttara Phalguni", "Hasta", "Chitra", "Swati", "Vishakha", "Anuradha", "Jyeshtha", "Mula", "Purva Ashadha", "Uttara Ashadha", "Shravana", "Dhanishta", "Shatabhisha", "Purva Bhadrapada", "Uttara Bhadrapada", "Revati"];
pub const TAMIL: [(&str, &str); 12] = [("Chithirai", "சித்திரை"), ("Vaikasi", "வைகாசி"), ("Aani", "ஆனி"), ("Aadi", "ஆடி"), ("Aavani", "ஆவணி"), ("Purattasi", "புரட்டாசி"), ("Aippasi", "ஐப்பசி"), ("Karthigai", "கார்த்திகை"), ("Margazhi", "மார்கழி"), ("Thai", "தை"), ("Maasi", "மாசி"), ("Panguni", "பங்குனி")];

/// The moon day at a moment, 0 to 29, and when it ends. 0 to 14 is the waxing half, 14 full moon, 29 new moon.
pub fn tithi(t: f64) -> (usize, f64) { let k = (phase(t) / 12.0).floor(); (k as usize % 30, next_phase((k + 1.0) * 12.0 % 360.0, t)) }
/// The star the moon stands in, and until when.
pub fn star(t: f64) -> (usize, f64) {
    let f = |t: f64| fixed(moon(t), t);
    let k = (f(t) * 27.0 / 360.0).floor();
    (k as usize % 27, reaches(f, 13.176358, (k + 1.0) * 360.0 / 27.0 % 360.0, t))
}
/// Which of the Tamil months, and the day in it. A month starts on the day whose sunset finds the sun in a new sign, in Chennai, as printed calendars have it.
pub fn tamil(day: i64) -> (usize, u32) {
    let sign = |d: i64| daylight(d as f64 * 86400.0 - 19800.0, 13.08, 80.27).map_or(0, |(_, t)| (fixed(sun(t), t) / 30.0).floor() as usize % 12);
    let m = sign(day);
    (m, (1..40).find(|d| sign(day - *d as i64) != m).unwrap_or(1))
}
/// Rahu Kalam, Yamagandam and Gulikai: each an eighth of the daylight, which one depending on the weekday.
pub fn kalams(day: i64, (rise, set): (f64, f64)) -> [(f64, f64); 3] {
    let (y, m, d) = civil(day);
    let w = weekday(y, m, d) as usize;
    let part = (set - rise) / 8.0;
    [[2, 7, 5, 6, 4, 3, 8][w], [4, 3, 2, 1, 7, 6, 5][w], [6, 5, 4, 3, 2, 1, 7][w]].map(|n: i32| (rise + (n - 1) as f64 * part, rise + n as f64 * part))
}
/// The good hour around noon. Wednesdays have none.
pub fn abhijit(day: i64, (rise, set): (f64, f64)) -> Option<(f64, f64)> {
    let (y, m, d) = civil(day);
    (weekday(y, m, d) != 2).then(|| { let part = (set - rise) / 15.0; (rise + 7.0 * part, rise + 8.0 * part) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::month::number;
    const KL: (f64, f64) = (3.139, 101.69);
    fn light(y: i32, m: u32, d: u32) -> (f64, f64) { daylight((number(y, m, d) * 86400 - 8 * 3600) as f64, KL.0, KL.1).unwrap() }
    #[test]
    fn tamil_days() {
        // published: Pongal and the new year, and the months of 2026 as printed for Chennai
        for (y, m, d, want) in [(2027, 1, 1, (8, 17)), (2027, 1, 15, (9, 1)), (2026, 1, 14, (9, 1)), (2025, 1, 14, (9, 1)), (2024, 1, 15, (9, 1)), (2023, 1, 15, (9, 1)), (2022, 1, 14, (9, 1)), (2025, 4, 14, (0, 1)), (2026, 4, 14, (0, 1)), (2024, 4, 14, (0, 1)), (2026, 6, 15, (2, 1)), (2026, 7, 17, (3, 1)), (2026, 8, 17, (4, 1)), (2026, 9, 17, (5, 1))] { assert_eq!(tamil(number(y, m, d)), want, "{y}-{m}-{d}") }
    }
    #[test]
    fn moon_days_of_festivals() {
        // published for Ganesh Chaturthi 2027: from 2:18 PM on 3 September to 12:25 PM on 4 September, in India
        let t = (number(2027, 9, 1) * 86400) as f64;
        for (to, h) in [(36.0, 62.3), (48.0, 84.417)] { assert!((next_phase(to, t) + 19800.0 - t - h * 3600.0).abs() < 180.0) }
        // Ganesh Chaturthi has the 4th waxing day towards noon, Rama Navami the 9th, Diwali the new moon after sunset
        let light = |y, m, d| daylight((number(y, m, d) * 86400 - 19800) as f64, 23.18, 75.78).unwrap();
        let noon = |y, m, d| { let (a, b) = light(y, m, d); tithi((a + b) / 2.0 - 1200.0).0 };
        assert_eq!([noon(2025, 8, 27), noon(2026, 9, 14), noon(2027, 9, 4)], [3, 3, 3]);
        assert_eq!([noon(2025, 4, 6), noon(2026, 3, 26), noon(2027, 4, 15)], [8, 8, 8]);
        for (y, m, d) in [(2024, 10, 31), (2025, 10, 20), (2026, 11, 8), (2027, 10, 29)] { assert_eq!(tithi(light(y, m, d).1 + 3600.0).0, 29, "{y}") }
    }
    #[test]
    fn thaipusam_has_the_star_pushya() {
        for (y, m, d) in [(2027, 1, 22), (2026, 2, 1), (2025, 2, 11), (2024, 1, 25)] { let (a, b) = light(y, m, d); assert!([star(a).0, star((a + b) / 2.0).0, star(b).0].contains(&7), "{y}") }
    }
    #[test]
    fn hours_to_keep_clear_of() {
        let d = number(2027, 1, 1);
        let s = (d as f64 * 86400.0 + 6.0 * 3600.0, d as f64 * 86400.0 + 18.0 * 3600.0);
        let h = |t: f64| (t / 3600.0).rem_euclid(24.0);
        // the usual table for a day from six to six: Friday 10:30, 3:00 and 7:30
        assert_eq!(kalams(d, s).map(|k| h(k.0)), [10.5, 15.0, 7.5]);
        assert_eq!(kalams(d + 2, s).map(|k| h(k.0)), [16.5, 12.0, 15.0]);
        assert_eq!(kalams(d + 3, s).map(|k| h(k.0)), [7.5, 10.5, 13.5]);
        assert!(abhijit(d + 5, s).is_none() && (h(abhijit(d, s).unwrap().0) - 11.6).abs() < 0.01);
    }
}
