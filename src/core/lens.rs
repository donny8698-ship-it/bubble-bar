//! Icons that grow under the pointer, the ones beside them less, like a magnifying glass moving along the row.

/// An icon at rest: the middle of its place, how wide that place is, and the size of the picture in it.
#[derive(Clone, Copy, Debug)]
pub struct Spot { pub mid: f32, pub cell: f32, pub size: f32 }
/// How far the glass reaches to each side.
const REACH: f32 = 112.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Swell { /** Each icon's size, 1 at rest. */ pub size: Vec<f32>, /** How far the row's left end has moved left. */ pub left: f32, /** How far what is to the right of it has to move. */ pub right: f32 }

/// The row with the glass over `u`, a place in the row at rest. It opens to both sides of that place, so what is
/// pointed at stays where it is, and whatever is beyond an end of the row is back in its place as the pointer gets there.
fn over(row: &[Spot], u: f32, by: f32, room: (f32, f32)) -> Swell {
    let near = |s: &Spot| { let d = (u - s.mid).abs() / REACH; if d < 1.0 { (d * std::f32::consts::FRAC_PI_2).cos().powi(2) } else { 0.0 } };
    let want: f32 = row.iter().map(|s| s.size * by * near(s)).sum();
    let all = (room.0 + room.1).max(0.0);
    let (by, want) = if want > all { (by * all / want, all) } else { (by, want) };
    let size: Vec<f32> = row.iter().map(|s| 1.0 + by * near(s)).collect();
    let left = before(row, &size, u).max(want - room.1.max(0.0)).min(room.0.max(0.0));
    Swell { size, left, right: (want - left).max(0.0) }
}
/// How much wider the row is before a place in it than at rest.
fn before(row: &[Spot], size: &[f32], u: f32) -> f32 { row.iter().zip(size).map(|(r, k)| r.size * (k - 1.0) * ((u - r.mid) / r.cell + 0.5).clamp(0.0, 1.0)).sum() }
/// Where a place in the row at rest is now.
fn place(row: &[Spot], s: &Swell, u: f32) -> f32 {
    u - s.left + before(row, &s.size, u)
}
/// The row with the pointer at `x` on the screen, `by` being how much the nearest icon grows.
pub fn swell(row: &[Spot], x: f32, by: f32, room: (f32, f32)) -> Swell {
    let (Some(a), Some(b)) = (row.first(), row.last()) else { return Swell::default() };
    // the glass belongs over the place that ends up under the pointer
    let (mut lo, mut hi) = (a.mid - a.cell / 2.0, b.mid + b.cell / 2.0);
    for _ in 0..18 {
        let u = (lo + hi) / 2.0;
        if place(row, &over(row, u, by, room), u) < x { lo = u } else { hi = u }
    }
    over(row, (lo + hi) / 2.0, by, room)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(n: usize) -> Vec<Spot> { (0..4 + n).map(|i| if i < 4 { Spot { mid: 400.0 + i as f32 * 44.0, cell: 44.0, size: 24.0 } } else { Spot { mid: 404.0 + 176.0 + (i - 4) as f32 * 42.0 + 15.0, cell: 42.0, size: 28.0 } }).collect() }
    const FREE: (f32, f32) = (300.0, 300.0);
    fn at(r: &[Spot], s: &Swell, i: usize) -> f32 { place(r, s, r[i].mid) }

    #[test]
    fn the_icon_pointed_at_is_the_largest_and_under_the_pointer() {
        let r = row(6);
        for room in [FREE, (0.0, 300.0), (20.0, 300.0)] {
            for i in 1..r.len() - 1 {
                // wherever icon i ends up when it is the largest, pointing there makes it so
                let s = over(&r, r[i].mid, 0.7, room);
                let t = swell(&r, at(&r, &s, i), 0.7, room);
                assert!((t.size[i] - 1.7).abs() < 0.01, "{room:?} {i} {:?}", t.size);
                assert!(t.size[i - 1] < 1.69 && t.size[i - 1] > 1.2 && t.size[i + 1] > 1.2);
            }
        }
    }
    #[test]
    fn what_is_pointed_at_stays_put() {
        let r = row(6);
        for i in 0..r.len() {
            let s = swell(&r, r[i].mid, 0.7, FREE);
            assert!((at(&r, &s, i) - r[i].mid).abs() < 0.1 && s.size.iter().all(|k| *k <= s.size[i]), "{i} {s:?}");
        }
        // at the ends of the row what is beyond them is back in its place
        assert!(swell(&r, r[9].mid + 21.0, 0.7, FREE).right < 0.1 && swell(&r, r[0].mid - 22.0, 0.7, FREE).left < 0.1);
    }
    #[test]
    fn nothing_jumps_as_the_pointer_moves() {
        for room in [FREE, (0.0, 300.0), (15.0, 300.0), (15.0, 9.0), (0.0, 0.0)] {
            let r = row(8);
            let mut was: Option<Swell> = None;
            for x in 0..2200 {
                let s = swell(&r, 300.0 + x as f32 * 0.25, 1.2, room);
                if let Some(w) = was { for i in 0..r.len() { assert!((at(&r, &w, i) - at(&r, &s, i)).abs() < 1.5, "{room:?} {x} {i}") } }
                // icons never overlap, and never take more than there is
                assert!((1..r.len()).all(|i| at(&r, &s, i) - at(&r, &s, i - 1) >= (r[i].size * s.size[i] + r[i - 1].size * s.size[i - 1]) / 2.0));
                assert!(s.left <= room.0 + 0.01 && s.right <= room.1 + 0.01);
                was = Some(s);
            }
        }
    }
    #[test]
    fn at_rest_or_empty_nothing_changes() {
        let r = row(3);
        let s = swell(&r, 500.0, 0.0, FREE);
        assert!(s.size.iter().all(|k| *k == 1.0) && s.left == 0.0 && s.right == 0.0);
        assert_eq!(swell(&[], 5.0, 1.0, FREE), Swell::default());
    }
}
