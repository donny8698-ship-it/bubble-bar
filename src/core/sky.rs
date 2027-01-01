//! Where the sun and the moon are, closely enough for calendars: a few minutes at most. After Meeus, "Astronomical Algorithms".
//! Times are Unix seconds, angles are degrees.
use std::f64::consts::PI;

const DAY: f64 = 86400.0;
fn sin(d: f64) -> f64 { (d * PI / 180.0).sin() }
fn cos(d: f64) -> f64 { (d * PI / 180.0).cos() }
/// Centuries since 2000, in the even time of the planets, which is about 70 seconds ahead of clocks.
fn century(t: f64) -> f64 { (t + 70.0 - 946_728_000.0) / DAY / 36525.0 }

/// The sun against the seasons: 0 at the March equinox, 90 at the June solstice.
pub fn sun(t: f64) -> f64 {
    let c = century(t);
    let m = 357.5291 + 35999.0503 * c;
    let l = 280.46645 + 36000.76983 * c + 0.0003032 * c * c + (1.9146 - 0.004817 * c) * sin(m) + (0.019993 - 0.000101 * c) * sin(2.0 * m) + 0.00029 * sin(3.0 * m);
    // the pull of Venus, Jupiter and the moon
    let pull = 0.00134 * cos(153.23 + 22518.7541 * c) + 0.00154 * cos(216.57 + 45037.5082 * c) + 0.002 * cos(312.69 + 32964.3577 * c) + 0.00179 * sin(350.74 + 445267.1142 * c) + 0.00178 * sin(231.19 + 20.2 * c);
    (l + pull - 0.00569 - 0.00478 * sin(125.04 - 1934.136 * c)).rem_euclid(360.0)
}
/// The moon on the same circle.
pub fn moon(t: f64) -> f64 {
    let c = century(t);
    let (d, m, a, f) = (297.8501921 + 445267.1114034 * c, 357.5291092 + 35999.0502909 * c, 134.9633964 + 477198.8675055 * c, 93.272095 + 483202.0175233 * c);
    const T: [(f64, f64, f64, f64, f64); 27] = [
        (0., 0., 1., 0., 6.288774), (2., 0., -1., 0., 1.274027), (2., 0., 0., 0., 0.658314), (0., 0., 2., 0., 0.213618), (0., 1., 0., 0., -0.185116), (0., 0., 0., 2., -0.114332), (2., 0., -2., 0., 0.058793),
        (2., -1., -1., 0., 0.057066), (2., 0., 1., 0., 0.053322), (2., -1., 0., 0., 0.045758), (0., 1., -1., 0., -0.040923), (1., 0., 0., 0., -0.03472), (0., 1., 1., 0., -0.030383), (2., 0., 0., -2., 0.015327),
        (0., 0., 1., 2., -0.012528), (0., 0., 1., -2., 0.01098), (4., 0., -1., 0., 0.010675), (0., 0., 3., 0., 0.010034), (4., 0., -2., 0., 0.008548), (2., 1., -1., 0., -0.007888), (2., 1., 0., 0., -0.006766),
        (1., 0., -1., 0., -0.005163), (1., 1., 0., 0., 0.004987), (2., -1., 1., 0., 0.004036), (2., 0., 2., 0., 0.003994), (4., 0., 0., 0., 0.003861), (2., 0., -3., 0., 0.003665)];
    (218.3164477 + 481267.88123421 * c + T.iter().map(|x| x.4 * sin(x.0 * d + x.1 * m + x.2 * a + x.3 * f)).sum::<f64>() - 0.00478 * sin(125.04 - 1934.136 * c)).rem_euclid(360.0)
}
/// How far the moon is ahead of the sun: 0 new, 90 first quarter, 180 full, 270 last quarter.
pub fn phase(t: f64) -> f64 { (moon(t) - sun(t)).rem_euclid(360.0) }
/// The share of the moon that is lit.
pub fn lit(t: f64) -> f64 { (1.0 - cos(phase(t))) / 2.0 }

/// The first moment after `t` when an angle that always grows, by about `speed` a day, reaches `to`.
pub fn reaches(f: impl Fn(f64) -> f64, speed: f64, to: f64, t: f64) -> f64 {
    let mut x = t + (to - f(t)).rem_euclid(360.0) / speed * DAY;
    for _ in 0..12 { x += ((to - f(x) + 180.0).rem_euclid(360.0) - 180.0) / speed * DAY }
    // it can come out just before the start
    if x < t - 1.0 { return reaches(f, speed, to, t + DAY) }
    x
}
pub fn next_phase(to: f64, t: f64) -> f64 { reaches(phase, 12.190749, to, t) }
pub fn next_sun(to: f64, t: f64) -> f64 { reaches(sun, 0.985647, to, t) }

/// Sunrise and sunset on a day that starts at `midnight` by local clocks; none where the sun does not rise or set.
pub fn daylight(midnight: f64, lat: f64, lon: f64) -> Option<(f64, f64)> {
    let side = |rise: bool| -> Option<f64> {
        let mut t = midnight + if rise { 0.25 } else { 0.75 } * DAY;
        for _ in 0..4 {
            let l = sun(t);
            let down = (sin(23.437) * sin(l)).asin() * 180.0 / PI;
            let right = (cos(23.437) * sin(l)).atan2(cos(l)) * 180.0 / PI;
            // how far the earth has turned, for this place
            let here = (280.46061837 + 360.98564736629 * (t - 946_728_000.0) / DAY + lon).rem_euclid(360.0);
            let h = (sin(-0.8333) - sin(lat) * sin(down)) / (cos(lat) * cos(down));
            if !(-1.0..=1.0).contains(&h) { return None }
            let h = h.acos() * 180.0 / PI;
            let off = (right + if rise { -h } else { h } - here + 180.0).rem_euclid(360.0) - 180.0;
            t += off / 360.98564736629 * DAY;
        }
        Some(t)
    };
    Some((side(true)?, side(false)?))
}
/// How high the middle of the moon stands, and how far it is from the sun, as seen from a place at sunset.
pub fn moon_at(t: f64, lat: f64, lon: f64) -> (f64, f64) {
    let c = century(t);
    let (d, m, a, f) = (297.8501921 + 445267.1114034 * c, 357.5291092 + 35999.0502909 * c, 134.9633964 + 477198.8675055 * c, 93.272095 + 483202.0175233 * c);
    let b = 5.128122 * sin(f) + 0.280602 * sin(a + f) + 0.277693 * sin(a - f) + 0.173237 * sin(2.0 * d - f) + 0.055413 * sin(2.0 * d - a + f) + 0.046271 * sin(2.0 * d - a - f) + 0.032573 * sin(2.0 * d + f) + 0.017198 * sin(2.0 * a + f) + 0.0042 * sin(2.0 * d - m - f);
    let l = moon(t);
    let down = (sin(b) * cos(23.437) + cos(b) * sin(23.437) * sin(l)).asin() * 180.0 / PI;
    let right = (sin(l) * cos(23.437) - sin(b) / cos(b) * sin(23.437)).atan2(cos(l)) * 180.0 / PI;
    let h = 280.46061837 + 360.98564736629 * (t - 946_728_000.0) / DAY + lon - right;
    let high = (sin(lat) * sin(down) + cos(lat) * cos(down) * cos(h)).asin() * 180.0 / PI;
    // it is near enough that standing on the surface, not in the middle of the earth, makes a difference
    let seen = high - 0.95 * cos(high);
    let far = cos(b) * cos(l - sun(t));
    // the sun is setting, so it is just under the horizon; the moon keeps its direction and comes down a little
    let low = -0.833;
    let side = (far - sin(high) * sin(low)) / (cos(high) * cos(low));
    (seen, (sin(seen) * sin(low) + cos(seen) * cos(low) * side).clamp(-1.0, 1.0).acos() * 180.0 / PI)
}
/// The sun or moon against the stars, as Indian calendars count (Lahiri).
pub fn fixed(angle: f64, t: f64) -> f64 { (angle - 23.853 - century(t) * 1.39689).rem_euclid(360.0) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::month::number;
    fn at(y: i32, m: u32, d: u32, h: f64) -> f64 { (number(y, m, d) * 86400) as f64 + h * 3600.0 }
    fn close(a: f64, b: f64, minutes: f64) { assert!((a - b).abs() < minutes * 60.0, "{} minutes off", (a - b) / 60.0) }
    #[test]
    fn seasons() {
        // published: equinoxes and solstices, in world time
        close(next_sun(0.0, at(2024, 3, 1, 0.0)), at(2024, 3, 20, 3.1), 8.0);
        close(next_sun(90.0, at(2024, 6, 1, 0.0)), at(2024, 6, 20, 20.85), 8.0);
        close(next_sun(180.0, at(2025, 9, 1, 0.0)), at(2025, 9, 22, 18.32), 8.0);
        close(next_sun(270.0, at(2025, 12, 1, 0.0)), at(2025, 12, 21, 15.05), 8.0);
    }
    #[test]
    fn moons() {
        // published: total eclipses fall on the full or new moon
        close(next_phase(180.0, at(2025, 3, 1, 0.0)), at(2025, 3, 14, 6.917), 6.0);
        close(next_phase(0.0, at(2024, 4, 1, 0.0)), at(2024, 4, 8, 18.35), 6.0);
        close(next_phase(0.0, at(2026, 8, 1, 0.0)), at(2026, 8, 12, 17.617), 6.0);
        assert!(lit(at(2026, 8, 12, 17.6)) < 0.001 && lit(at(2025, 3, 14, 6.9)) > 0.999);
    }
    #[test]
    fn days_begin_and_end() {
        // London on the longest day: 4:43 and 21:21 by summer time
        let (a, b) = daylight(at(2024, 6, 20, -1.0), 51.5074, -0.1278).unwrap();
        close(a, at(2024, 6, 20, 3.717), 4.0);
        close(b, at(2024, 6, 20, 20.35), 4.0);
        // on the equator a day lasts about twelve hours, all year
        for n in 0..365 { let (a, b) = daylight(at(2027, 1, 1, -8.0) + n as f64 * 86400.0, 0.0, 110.0).unwrap(); assert!((b - a - 43600.0).abs() < 200.0 && b > a) }
        assert_eq!(daylight(at(2024, 6, 20, 0.0), 75.0, 20.0), None);
    }
}
