//! Where each pill sits. One group, in the centre unless moved; it shortens itself before anything overlaps.

pub const PILL: f32 = 40.0;
pub const GAP: f32 = 10.0;
pub const PITCH: f32 = 42.0;
pub const EDGE: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part { Launch, Apps, Dash, Weather, Tray, Bell }

/// Widths measured by the caller; zero leaves a part out.
#[derive(Clone, Copy, Debug)]
pub struct Widths {
    /// The pill with Start in it, always there.
    pub launch: f32,
    /// The gauges, and the part of that which can go when there is little room.
    pub dash: f32,
    pub bars: f32,
    pub weather: f32,
    /// Everything in the tray pill apart from the date.
    pub tray: f32,
    pub date: f32,
    pub bell: bool,
    /// Between pills, and from one app icon to the next.
    pub gap: f32,
    pub pitch: f32,
    /// 0 left, 1 centre, 2 right.
    pub place: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub pills: Vec<(Part, f32, f32)>,
    pub bars: bool,
    pub date: bool,
    /// Apps drawn; the rest are behind a "more" button in the last place.
    pub apps: usize,
    pub more: bool,
}

impl Layout {
    pub fn get(&self, p: Part) -> Option<(f32, f32)> {
        self.pills.iter().find(|x| x.0 == p).map(|x| (x.1, x.2))
    }
}

pub fn layout(screen: f32, apps: usize, w: Widths) -> Layout {
    let room = (screen - 2.0 * EDGE).max(0.0);
    let mut l = Layout { pills: vec![], bars: w.bars > 0.0, date: w.date > 0.0, apps, more: false };
    let mut weather = w.weather > 0.0;
    loop {
        let widths = widths(&l, weather, &w);
        let total = widths.iter().map(|x| x.1).sum::<f32>() + w.gap * (widths.len().saturating_sub(1)) as f32;
        let over = total - room;
        if over > 0.0 {
            if l.bars { l.bars = false; continue }
            if l.date { l.date = false; continue }
            if weather { weather = false; continue }
            if l.apps > 0 {
                // the "more" button takes one place
                let slots = l.apps + l.more as usize;
                let fit = slots.saturating_sub((over / w.pitch).ceil() as usize).max(1);
                let (n, more) = (fit - 1, true);
                if n < l.apps || !l.more { (l.apps, l.more) = (n, more); continue }
            }
        }
        let mut x = match w.place { 0 => EDGE, 2 => screen - EDGE - total, _ => (screen - total) / 2.0 }.max(EDGE).round();
        for (p, pw) in widths {
            l.pills.push((p, x, pw));
            x += pw + w.gap;
        }
        return l;
    }
}

fn widths(l: &Layout, weather: bool, w: &Widths) -> Vec<(Part, f32)> {
    let slots = l.apps + l.more as usize;
    let mut v = vec![(Part::Launch, w.launch)];
    if slots > 0 { v.push((Part::Apps, slots as f32 * w.pitch + 14.0)) }
    if w.dash > 0.0 { v.push((Part::Dash, w.dash - if l.bars { 0.0 } else { w.bars })) }
    if weather { v.push((Part::Weather, w.weather)) }
    if w.tray > 0.0 { v.push((Part::Tray, w.tray + if l.date { w.date } else { 0.0 })) }
    if w.bell { v.push((Part::Bell, PILL)) }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    const W: Widths = Widths { launch: 186.0, dash: 164.0, bars: 72.0, weather: 79.0, tray: 210.0, date: 75.0, bell: true, gap: GAP, pitch: PITCH, place: 1 };
    fn check(screen: f32, apps: usize) -> Layout {
        let l = layout(screen, apps, W);
        for p in l.pills.windows(2) {
            assert!((p[1].1 - (p[0].1 + p[0].2) - GAP).abs() < 0.01, "gap at {screen}/{apps}: {p:?}");
        }
        let (a, b) = (l.pills[0].1, { let z = l.pills.last().unwrap(); z.1 + z.2 });
        assert!(a >= EDGE - 0.5 && b <= screen - EDGE + 1.0, "off screen at {screen}/{apps}: {a}..{b}");
        assert!(((a + b) / 2.0 - screen / 2.0).abs() <= 1.0, "not centred at {screen}/{apps}");
        assert!(l.more == (l.apps < apps), "{screen}/{apps}: {l:?}");
        l
    }
    #[test]
    fn centred_and_never_overlapping() {
        for s in [1280.0, 1366.0, 1920.0, 2560.0, 3840.0] {
            for n in 0..=60 { check(s, n); }
        }
    }
    #[test]
    fn normal_desktop_shows_everything() {
        let l = check(1920.0, 4);
        assert!(l.bars && l.date && l.get(Part::Weather).is_some() && l.apps == 4);
    }
    #[test]
    fn shortens_in_the_agreed_order() {
        let mut stage = 0;
        for n in 4..60 {
            let l = check(1920.0, n);
            let s = match (!l.bars, l.date, l.get(Part::Weather).is_some(), l.more) {
                (false, true, true, false) => 0,
                (true, true, true, false) => 1,
                (true, false, true, false) => 2,
                (true, false, false, false) => 3,
                (true, false, false, true) => 4,
                x => panic!("wrong order: {x:?} with {n} apps"),
            };
            assert!(s >= stage);
            stage = s;
        }
        assert_eq!(stage, 4);
    }
    #[test]
    fn follows_the_settings_page() {
        for (gap, pitch, apps) in [(2.0, 34.0, 3), (24.0, 46.0, 3), (24.0, 46.0, 50), (2.0, 34.0, 50)] {
            for place in 0..3 {
                let l = layout(1920.0, apps, Widths { gap, pitch, place, bell: false, dash: 0.0, bars: 0.0, ..W });
                assert!(l.get(Part::Bell).is_none() && l.get(Part::Dash).is_none() && !l.bars);
                for p in l.pills.windows(2) { assert!((p[1].1 - p[0].1 - p[0].2 - gap).abs() < 0.01) }
                let (a, b) = (l.pills[0].1, l.pills.last().map(|z| z.1 + z.2).unwrap());
                assert!(a >= EDGE - 0.5 && b <= 1920.0 - EDGE + 1.0, "{a}..{b}");
                match place { 0 => assert_eq!(a, EDGE), 2 => assert!((b - 1920.0 + EDGE).abs() <= 1.0), _ => assert!(((a + b) / 2.0 - 960.0).abs() <= 1.0) }
            }
        }
    }
    #[test]
    fn tiny_screen_does_not_hang() {
        for s in [0.0, 100.0, 400.0, 640.0] { layout(s, 30, W); }
    }
}
