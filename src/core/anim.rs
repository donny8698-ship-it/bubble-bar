//! Motion: a damped spring, solved exactly so any frame time is safe.

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub pos: f32,
    pub vel: f32,
    pub target: f32,
    /// Oscillations a second and how quickly they die away (1 = no overshoot).
    freq: f32,
    damping: f32,
}

impl Spring {
    pub const fn new(pos: f32, freq: f32, damping: f32) -> Self {
        Self { pos, vel: 0.0, target: pos, freq, damping }
    }
    pub fn settled(&self) -> bool {
        (self.pos - self.target).abs() < 0.001 && self.vel.abs() < 0.01
    }
    pub fn snap(&mut self, v: f32) {
        (self.pos, self.vel, self.target) = (v, 0.0, v);
    }
    /// For positions in pixels: ends the motion once the rest of it is too small to see.
    pub fn land(&mut self) -> bool {
        let there = (self.pos - self.target).abs() < 0.04 && self.vel.abs() < 1.5;
        if there { self.snap(self.target) }
        there
    }
    pub fn still(&self) -> bool { self.vel == 0.0 }
    /// Moves on by `dt` seconds. Returns true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.settled() || !dt.is_finite() || dt <= 0.0 {
            if self.settled() {
                self.snap(self.target);
            }
            return !self.settled();
        }
        let w = self.freq * std::f32::consts::TAU;
        let z = self.damping.clamp(0.05, 0.999);
        let wd = w * (1.0 - z * z).sqrt();
        let x = self.pos - self.target;
        let c = (self.vel + z * w * x) / wd;
        let e = (-z * w * dt).exp();
        let (s, k) = (wd * dt).sin_cos();
        self.pos = self.target + e * (x * k + c * s);
        self.vel = e * (self.vel * k - (w * z * self.vel + w * w * x) / wd * s);
        if self.settled() {
            self.snap(self.target);
            return false;
        }
        true
    }
}

/// Reads a keyframe track: `(time 0..1, value)` pairs in order, eased between.
pub fn track(keys: &[(f32, f32)], t: f32) -> f32 {
    let Some(first) = keys.first() else { return 0.0 };
    if t <= first.0 {
        return first.1;
    }
    for w in keys.windows(2) {
        let ((a, x), (b, y)) = (w[0], w[1]);
        if t <= b {
            let k = ((t - a) / (b - a).max(1e-6)).clamp(0.0, 1.0);
            return x + (y - x) * (k * k * (3.0 - 2.0 * k));
        }
    }
    keys[keys.len() - 1].1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lands_without_a_long_tail() {
        let run = |land: bool| { let mut s = Spring::new(0.0, 2.6, 0.86); s.target = 300.0; (1..2000).find(|_| !s.step(1.0 / 120.0) || land && s.land()).unwrap() };
        assert!(run(true) < run(false), "{} {}", run(true), run(false));
        let mut s = Spring::new(0.0, 2.6, 0.86);
        s.target = 300.0;
        assert!(!s.land() && s.still());
    }

    #[test]
    fn spring_settles_on_target() {
        let mut s = Spring::new(0.0, 3.0, 0.6);
        s.target = 1.0;
        let mut over: f32 = 0.0;
        for _ in 0..600 {
            s.step(1.0 / 120.0);
            over = over.max(s.pos);
        }
        assert!(s.settled() && s.pos == 1.0);
        assert!(over > 1.0 && over < 1.3, "one small overshoot, got {over}");
    }
    #[test]
    fn huge_or_bad_steps_are_safe() {
        for dt in [0.0, -1.0, 5.0, 1e9, f32::NAN, f32::INFINITY] {
            let mut s = Spring::new(0.0, 4.0, 0.5);
            s.target = 1.0;
            s.step(dt);
            assert!(s.pos.is_finite() && s.vel.is_finite(), "{dt}");
            assert!((-0.6..=1.7).contains(&s.pos));
        }
    }
    #[test]
    fn same_path_at_60_and_120_hz() {
        let (mut a, mut b) = (Spring::new(0.0, 3.0, 0.6), Spring::new(0.0, 3.0, 0.6));
        (a.target, b.target) = (1.0, 1.0);
        for _ in 0..12 {
            a.step(1.0 / 60.0);
            b.step(1.0 / 120.0);
            b.step(1.0 / 120.0);
        }
        assert!((a.pos - b.pos).abs() < 1e-3);
    }
    #[test]
    fn track_hits_its_keys() {
        let k = [(0.0, 0.1), (0.5, 1.1), (1.0, 1.0)];
        assert_eq!(track(&k, -1.0), 0.1);
        assert!((track(&k, 0.5) - 1.1).abs() < 1e-6);
        assert_eq!(track(&k, 9.0), 1.0);
        assert_eq!(track(&[], 0.3), 0.0);
    }
}
