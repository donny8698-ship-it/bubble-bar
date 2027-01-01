//! Past readings, kept on this PC only: how a limit has risen and where it is heading, and how busy the PC was.
use super::tide::{Limit, Provider, Reading, SHORT_LEN, STALE_AFTER, Shown, shown};
use serde_json::{Map, Value, json};

const DAY: i64 = 86400;
/// The PC's figures are averaged over this many seconds.
pub const STEP: i64 = 300;
/// Two sources can differ by this much about the same moment.
const SAME: i64 = 600;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Busy { pub at: i64, pub mem: f32, pub cpu: f32 }

#[derive(Clone, Debug, Default)]
pub struct Past { pub tide: [Vec<Reading>; 3], pub pc: Vec<Busy>, /** The step being filled: which, the sums, how many. */ now: (i64, f32, f32, u32) }

fn alike(a: Option<Limit>, b: Option<Limit>) -> bool {
    match (a, b) { (Some(a), Some(b)) => a.used == b.used && together(a.resets_at, b.resets_at), (None, None) => true, _ => false }
}
/// Whether two limits end at the same moment, so belong to the same period.
fn together(a: Option<i64>, b: Option<i64>) -> bool { match (a, b) { (Some(a), Some(b)) => (a - b).abs() <= SAME, (None, None) => true, _ => false } }

impl Past {
    /// Adds a reading if it is newer than the last.
    pub fn read(&mut self, p: Provider, r: Reading) {
        let v = &mut self.tide[p as usize];
        if v.last().is_some_and(|l| l.read_at >= r.read_at) { return }
        let same = |a: &Reading| alike(a.short, r.short) && alike(a.week, r.week);
        // of a level stretch only the two ends are kept
        if let [.., a, b] = v.as_slice() && same(a) && same(b) { v.pop(); }
        v.push(r);
        let keep = if r.month { 32 } else { 8 } * DAY;
        v.retain(|o| r.read_at - o.read_at <= keep);
    }
    /// Adds what the PC is doing now. True when a step is complete, which is when to save.
    pub fn busy(&mut self, at: i64, mem: f32, cpu: f32) -> bool {
        let step = at.div_euclid(STEP);
        let (was, m, c, n) = self.now;
        let full = n > 0 && was != step;
        if full {
            // a clock that was put back leaves times that have not come yet
            self.pc.retain(|b| b.at < was * STEP && was * STEP - b.at <= DAY);
            self.pc.push(Busy { at: was * STEP, mem: m / n as f32, cpu: c / n as f32 });
        }
        self.now = if full || n == 0 { (step, mem, cpu, 1) } else { (step, m + mem, c + cpu, n + 1) };
        full
    }

    pub fn save(&self) -> String {
        let one = |x: f32| json!((x as f64 * 10.0).round() / 10.0);
        let two = |l: Option<Limit>| [l.map_or(Value::Null, |l| one(l.used)), json!(l.and_then(|l| l.resets_at))];
        let mut m = Map::from_iter([("v".to_string(), json!(1))]);
        for p in Provider::ALL {
            m.insert(p.key().into(), self.tide[p as usize].iter().map(|r| { let ([a, b], [c, d]) = (two(r.short), two(r.week)); json!([r.read_at, a, b, c, d, r.month]) }).collect());
        }
        m.insert("pc".into(), self.pc.iter().map(|b| json!([b.at, one(b.mem), one(b.cpu)])).collect());
        Value::Object(m).to_string()
    }
    /// What can be understood of a saved file, without anything from later than `now`.
    pub fn load(v: &Value, now: i64) -> Self {
        let mut p = Self::default();
        if v.get("v").and_then(Value::as_i64) != Some(1) { return p }
        let list = |k: &str| v.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
        let share = |v: Option<&Value>| v.and_then(Value::as_f64).filter(|x| (0.0..=100.0).contains(x)).map(|x| x as f32);
        let time = |r: &Value| r.get(0).and_then(Value::as_i64).filter(|t| *t > 0 && *t <= now + 60);
        for q in Provider::ALL {
            for r in list(q.key()) {
                let Some(read_at) = time(&r) else { continue };
                let one = |i: usize| share(r.get(i)).map(|used| Limit { used, resets_at: r.get(i + 1).and_then(Value::as_i64) });
                let (short, week) = (one(1), one(3));
                if short.is_some() || week.is_some() { p.read(q, Reading { read_at, short, week, month: r.get(5).and_then(Value::as_bool) == Some(true) }) }
            }
        }
        for b in list("pc") { if let (Some(at), Some(mem), Some(cpu)) = (time(&b), share(b.get(1)), share(b.get(2))) && now - at <= DAY && p.pc.last().is_none_or(|l| l.at < at) { p.pc.push(Busy { at, mem, cpu }) } }
        p
    }
}

/// Where a limit is heading, if it goes on as it has lately.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace { /** Too little to go by, or too old. */ Unknown, /** All used already. */ Full, /** All used at this time, before it starts again. */ Out(i64), /** This much used when it starts again. */ Lasts(f32) }

/// One limit's current period: when it began and ends, the figures read in it, and its pace.
#[derive(Clone, Debug, PartialEq)]
pub struct Course { pub from: i64, pub to: i64, pub line: Vec<(i64, f32)>, /** It began at nothing at `from`; not so when no end is known. */ pub zero: bool, pub pace: Pace }

/// `long` for the week or month, else the five hours. None when `last` no longer says anything about now.
pub fn course(past: &[Reading], last: Reading, long: bool, now: i64) -> Option<Course> {
    let pick = |r: &Reading| if long { r.week } else { r.short };
    let limit = pick(&last)?;
    if shown(Some(limit), last.read_at, now) == Shown::Unknown { return None }
    let len = if !long { SHORT_LEN } else if last.month { 30 * DAY } else { 7 * DAY };
    let (from, to) = limit.resets_at.map_or((now - len, now), |r| (r - len, r));
    let mut line: Vec<(i64, f32)> = past.iter().filter(|r| r.read_at >= from && r.read_at < last.read_at && r.month == last.month).filter_map(|r| pick(r).filter(|l| together(l.resets_at, limit.resets_at)).map(|l| (r.read_at, l.used))).collect();
    line.push((last.read_at.max(from), limit.used));
    let pace = if limit.resets_at.is_none() { Pace::Unknown } else { pace(from, to, &line, long, now) };
    Some(Course { from, to, line, zero: limit.resets_at.is_some(), pace })
}
fn pace(from: i64, to: i64, line: &[(i64, f32)], long: bool, now: i64) -> Pace {
    let (first, (at, used)) = (line[0].0, line[line.len() - 1]);
    if used >= 99.5 { return Pace::Full }
    // a few readings, over long enough to mean something
    if now - at > STALE_AFTER || at - first < if long { 3 * 3600 } else { 600 } { return Pace::Unknown }
    // the last hour of five; of a week all of it, since nights and days off belong to its pace
    let back = if long { from } else { from.max(at - 3600) };
    let rate = (used - level(from, line, back)) / (at - back).max(1) as f32;
    if rate <= 0.0 { return Pace::Lasts(used) }
    let end = used + rate * (to - at) as f32;
    if end < 100.0 { Pace::Lasts(end) } else { Pace::Out(at + ((100.0 - used) / rate) as i64) }
}
/// The figure at a moment: read off the straight line between the readings on either side.
fn level(from: i64, line: &[(i64, f32)], at: i64) -> f32 {
    let mut a = (from, 0.0);
    for b in line {
        if b.0 >= at { return if b.0 == a.0 { b.1 } else { a.1 + (b.1 - a.1) * (at - a.0) as f32 / (b.0 - a.0) as f32 } }
        a = *b;
    }
    a.1
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: i64 = 1_798_800_000;
    const END: i64 = T + SHORT_LEN;
    fn r(at: i64, used: f32) -> Reading { Reading { read_at: T + at, short: Some(Limit { used, resets_at: Some(END) }), week: Some(Limit { used: used / 5.0, resets_at: Some(T + 4 * DAY) }), month: false } }
    fn five(v: &[Reading], now: i64) -> Option<Course> { course(v, *v.last()?, false, T + now) }

    #[test]
    fn level_stretches_keep_only_their_ends() {
        let mut p = Past::default();
        for i in 0..50 { p.read(Provider::Claude, r(i * 300, 10.0)) }
        p.read(Provider::Claude, r(49 * 300, 90.0));
        p.read(Provider::Claude, r(20, 90.0));
        p.read(Provider::Claude, r(50 * 300, 12.0));
        assert_eq!(p.tide[0].iter().map(|r| r.read_at - T).collect::<Vec<_>>(), [0, 49 * 300, 50 * 300]);
        p.read(Provider::Claude, r(9 * DAY, 1.0));
        assert_eq!(p.tide[0].len(), 1);
    }
    #[test]
    fn saved_and_read_back() {
        let mut p = Past::default();
        for i in 0..40 { p.read(Provider::ChatGpt, r(i * 300, i as f32 * 1.5)); }
        p.read(Provider::Gemini, Reading { read_at: T, short: None, week: Some(Limit { used: 3.0, resets_at: None }), month: true });
        for i in 0..400 { p.busy(T + i * 100, 50.0 + (i % 7) as f32, 10.0); }
        let q = Past::load(&serde_json::from_str(&p.save()).unwrap(), T + 40_000);
        assert_eq!(q.tide, p.tide);
        assert_eq!(q.pc.len(), p.pc.len());
        assert!(q.pc.len() > 100 && q.pc.iter().zip(&p.pc).all(|(a, b)| a.at == b.at && (a.mem - b.mem).abs() < 0.06));
        for t in ["null", "{}", r#"{"v":2,"pc":[[1,2,3]]}"#, r#"{"v":1,"claude":[7,[],[1],["x",1,2,3,4],[5,900,1,null,1]],"pc":[[1,"a",3],3,[1,500,3]]}"#] {
            let q = Past::load(&serde_json::from_str(t).unwrap(), T);
            assert!(q.pc.is_empty() && q.tide.iter().all(Vec::is_empty), "{t}");
        }
        // nothing from a time that has not come yet
        assert!(Past::load(&serde_json::from_str(&p.save()).unwrap(), T - 999).pc.is_empty());
    }
    #[test]
    fn the_pc_is_averaged_and_kept_for_a_day() {
        let mut p = Past::default();
        let t = T - T % STEP;
        assert!(!p.busy(t, 40.0, 0.0) && !p.busy(t + 100, 60.0, 10.0));
        assert!(p.busy(t + STEP, 1.0, 1.0));
        assert_eq!(p.pc, [Busy { at: t, mem: 50.0, cpu: 5.0 }]);
        for i in 2..700 { p.busy(t + i * STEP, 1.0, 1.0); }
        assert_eq!(p.pc.len() as i64, DAY / STEP + 1);
        // the clock was put back an hour
        p.busy(t + 699 * STEP - 3600, 1.0, 1.0);
        p.busy(t + 700 * STEP - 3600, 1.0, 1.0);
        assert!(p.pc.windows(2).all(|w| w[0].at < w[1].at));
    }
    #[test]
    fn runs_out_before_the_reset_or_lasts() {
        // 30% an hour for the last hour
        let v = [r(3600, 10.0), r(7200, 40.0)];
        let c = five(&v, 7260).unwrap();
        assert_eq!((c.from, c.to, c.zero), (T, END, true));
        let Pace::Out(t) = c.pace else { panic!("{c:?}") };
        assert!((t - (T + 14400)).abs() < 5, "{}", t - T);
        // 5% an hour: three hours to go
        let Pace::Lasts(e) = five(&[r(3600, 10.0), r(7200, 15.0)], 7260).unwrap().pace else { panic!() };
        assert!((e - 30.0).abs() < 0.01);
        // idle for the last hour, whatever came before
        assert_eq!(five(&[r(600, 50.0), r(3600, 50.0), r(7300, 50.0)], 7300).unwrap().pace, Pace::Lasts(50.0));
        assert_eq!(five(&[r(600, 50.0), r(7200, 100.0)], 7300).unwrap().pace, Pace::Full);
    }
    #[test]
    fn says_nothing_without_enough_to_go_by() {
        assert_eq!(five(&[r(7200, 40.0)], 7260).unwrap().pace, Pace::Unknown);
        assert_eq!(five(&[r(7000, 39.0), r(7200, 40.0)], 7260).unwrap().pace, Pace::Unknown);
        // read too long ago
        assert_eq!(five(&[r(3600, 10.0), r(7200, 40.0)], 7200 + STALE_AFTER + 1).unwrap().pace, Pace::Unknown);
        // the limit has started again since
        assert!(five(&[r(3600, 10.0)], SHORT_LEN + 1).is_none());
        let none = Reading { short: Some(Limit { used: 5.0, resets_at: None }), ..r(0, 0.0) };
        let c = five(&[none], 60).unwrap();
        assert_eq!((c.pace, c.zero), (Pace::Unknown, false));
        assert!(course(&[], Reading { short: None, ..none }, false, T).is_none());
    }
    #[test]
    fn readings_from_the_period_before_are_left_out() {
        let old = Reading { short: Some(Limit { used: 95.0, resets_at: Some(T + 60) }), ..r(30, 0.0) };
        assert_eq!(five(&[old, r(60, 2.0), r(900, 9.0)], 900).unwrap().line, [(T + 60, 2.0), (T + 900, 9.0)]);
        // a week's pace counts from its start: 4 days to go, 3 gone
        let v = [r(0, 10.0), r(4 * 3600, 30.0)];
        let Pace::Lasts(e) = course(&v, v[1], true, T + 4 * 3600).unwrap().pace else { panic!() };
        assert!((e - 6.0 * 168.0 / 76.0).abs() < 0.01, "{e}");
    }
}
