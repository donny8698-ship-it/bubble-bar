//! Which clicks an icon's program is told about, in a pop-up that stays open between them.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap { Once, Twice }

/// Windows sends press, release, double press, release. The first release is a click;
/// the last one belongs to the double click and must not count as another.
/// Icons can move between the two clicks, so a double click goes to the one it began on.
#[derive(Default)]
pub struct Clicks<K> {
    first: Option<K>,
    /// What the double press was on, and what it was meant for.
    second: Option<(K, K)>,
}
impl<K: Copy + PartialEq> Clicks<K> {
    pub fn double_press(&mut self, on: Option<K>) { self.second = on.map(|k| (k, self.first.unwrap_or(k))) }
    pub fn release(&mut self, on: Option<K>) -> Option<(K, Tap)> {
        // forgotten either way, so a release elsewhere cannot leave one waiting
        let second = self.second.take().filter(|s| Some(s.0) == on);
        self.first = if second.is_some() { None } else { on };
        Some(match second { Some((_, meant)) => (meant, Tap::Twice), None => (on?, Tap::Once) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_double_click_is_one_click_then_one_double() {
        let mut c = Clicks::default();
        assert_eq!(c.release(Some(1)), Some((1, Tap::Once)));
        c.double_press(Some(1));
        assert_eq!(c.release(Some(1)), Some((1, Tap::Twice)));
        assert_eq!(c.release(Some(1)), Some((1, Tap::Once)));
    }
    #[test]
    fn a_double_click_stays_with_the_icon_it_began_on() {
        let mut c = Clicks::default();
        assert_eq!(c.release(Some(1)), Some((1, Tap::Once)));
        // its program has started, and a new icon has pushed another one under the pointer
        c.double_press(Some(2));
        assert_eq!(c.release(Some(2)), Some((1, Tap::Twice)));
        // which is over with that
        c.double_press(Some(2));
        assert_eq!(c.release(Some(2)), Some((2, Tap::Twice)));
    }
    #[test]
    fn a_double_press_let_go_elsewhere_is_forgotten() {
        let mut c = Clicks::default();
        c.double_press(Some(1));
        assert_eq!(c.release(None), None);
        assert_eq!(c.release(Some(1)), Some((1, Tap::Once)));
        c.double_press(Some(1));
        assert_eq!(c.release(Some(2)), Some((2, Tap::Once)));
        assert_eq!(c.release(Some(1)), Some((1, Tap::Once)));
    }
}
