//! High and low tide, out of the height of the sea hour by hour.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn { pub at: i64, pub height: f32, pub high: bool }

/// The turning points of a row of `(time, metres)`. The moment between two readings comes from the curve through three.
pub fn turns(v: &[(i64, f32)]) -> Vec<Turn> {
    let mut out: Vec<Turn> = vec![];
    for w in v.windows(3) {
        let [(t0, a), (t, b), (t1, c)] = [w[0], w[1], w[2]];
        let high = b > a && b >= c;
        if !high && !(b < a && b <= c) || t - t0 != t1 - t { continue }
        let bend = a - 2.0 * b + c;
        let k = if bend == 0.0 { 0.0 } else { ((a - c) / (2.0 * bend)).clamp(-0.5, 0.5) };
        let n = Turn { at: t + (k * (t - t0) as f32) as i64, height: b - (a - c) * k / 4.0, high };
        // a ripple on a slack tide is no tide
        if let Some(l) = out.last() && (l.high == high || (l.height - n.height).abs() < 0.03) { continue }
        out.push(n);
    }
    out
}
/// Kilometres between two places.
pub fn apart(a: (f64, f64), b: (f64, f64)) -> f64 {
    let r = |d: f64| d.to_radians();
    let h = (r(b.0 - a.0) / 2.0).sin().powi(2) + r(a.0).cos() * r(b.0).cos() * (r(b.1 - a.1) / 2.0).sin().powi(2);
    2.0 * 6371.0 * h.sqrt().min(1.0).asin()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_the_tides_of_a_wave() {
        // one tide every 12 hours 25 minutes, highest at 2:10
        let wave = |t: f64| (1.6 * ((t / 3600.0 - 2.1667) / 12.42 * std::f64::consts::TAU).cos()) as f32;
        let v: Vec<(i64, f32)> = (0..72).map(|h| (h * 3600, wave(h as f64 * 3600.0))).collect();
        let t = turns(&v);
        assert_eq!(t.len(), 12);
        for (i, t) in t.iter().enumerate() {
            let want = (2.1667 + i as f64 * 6.21) * 3600.0;
            assert!((t.at as f64 - want).abs() < 240.0 && t.high == (i % 2 == 0) && (t.height.abs() - 1.6).abs() < 0.02, "{i}: {t:?}");
        }
        assert!(turns(&v[..2]).is_empty() && turns(&[(0, 1.0), (3600, 1.0), (7200, 1.0)]).is_empty());
    }
    #[test]
    fn distances() { assert!((apart((51.5, -0.13), (48.86, 2.35)) - 343.0).abs() < 5.0 && apart((3.0, 101.0), (3.0, 101.0)) == 0.0) }
}
