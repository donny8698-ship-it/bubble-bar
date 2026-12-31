//! Which clicks an icon's program is told about, in a pop-up that stays open between them.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap { Once, Twice }

/// Windows sends press, release, double press, release. The first release is a click;
/// the last one belongs to the double click and must not count as another.
#[derive(Default)]
pub struct Clicks<K> { second: Option<K> }
impl<K: PartialEq> Clicks<K> {
    pub fn double_press(&mut self, on: Option<K>) { self.second = on }
    pub fn release(&mut self, on: Option<K>) -> Option<(K, Tap)> {
        // forgotten either way, so a release elsewhere cannot leave one waiting
        let second = self.second.take();
        let on = on?;
        let twice = second.is_some_and(|k| k == on);
        Some((on, if twice { Tap::Twice } else { Tap::Once }))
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
