//! Tide: how much of each AI plan's limits is used, and when they reset.
//! These are the figures the companies' own programs hand over. Nothing here goes online or reads a sign-in.
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider { Claude, ChatGpt, Gemini }

impl Provider {
    pub const ALL: [Provider; 3] = [Provider::Claude, Provider::ChatGpt, Provider::Gemini];
    pub fn name(self) -> &'static str { ["Claude", "ChatGPT", "Gemini"][self as usize] }
    pub fn key(self) -> &'static str { ["claude", "chatgpt", "gemini"][self as usize] }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit { pub used: f32, pub resets_at: Option<i64> }

/// One reading. Times are Unix seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading { pub read_at: i64, pub short: Option<Limit>, pub week: Option<Limit>, /** The longer limit is for a month, as on some plans, not a week. */ pub month: bool }
impl Reading { pub fn long(self) -> &'static str { if self.month { "Monthly" } else { "Weekly" } } }
/// The two limits with their names, the one to show largest first.
pub fn pair(r: Option<Reading>) -> [(&'static str, Option<Limit>); 2] {
    match r {
        // a plan with nothing but a limit for the month
        Some(r) if r.month && r.short.is_none() => [(r.long(), r.week), ("5-hour", None)],
        Some(r) => [("5-hour", r.short), (r.long(), r.week)],
        None => [("5-hour", None), ("Weekly", None)],
    }
}

/// What may honestly be shown for a limit right now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shown { Fresh(f32), Stale(f32), Unknown }

pub const STALE_AFTER: i64 = 30 * 60;
pub const SHORT_LEN: i64 = 5 * 3600;

pub fn shown(limit: Option<Limit>, read_at: i64, now: i64) -> Shown {
    match limit {
        None => Shown::Unknown,
        // the limit has started again since this was read, so the old figure is wrong
        Some(l) if l.resets_at.is_some_and(|r| r <= now) => Shown::Unknown,
        // no reset time: trust it no longer than the shortest period
        Some(l) if l.resets_at.is_none() && now - read_at > SHORT_LEN => Shown::Unknown,
        Some(l) if now - read_at > STALE_AFTER => Shown::Stale(l.used),
        Some(l) => Shown::Fresh(l.used),
    }
}

fn percent(v: Option<&Value>) -> Option<f32> {
    let p = v?.as_f64()?;
    (p.is_finite() && p >= 0.0).then(|| p.min(100.0) as f32)
}
fn reading(read_at: i64, short: Option<Limit>, week: Option<Limit>) -> Option<Reading> {
    (short.is_some() || week.is_some()).then_some(Reading { read_at, short, week, month: false })
}

/// Claude Code's status line input (documented at code.claude.com/docs/en/statusline).
pub fn parse_claude(text: &str, now: i64) -> Option<Reading> {
    let v: Value = serde_json::from_str(text).ok()?;
    let one = |k: &str| {
        let w = v.get("rate_limits")?.get(k)?;
        Some(Limit { used: percent(w.get("used_percentage"))?, resets_at: w.get("resets_at").and_then(Value::as_i64) })
    };
    reading(now, one("five_hour"), one("seven_day"))
}

/// The report Claude Code gives for `/usage` (`usage_report`, documented at code.claude.com/docs/en/agent-sdk/typescript).
pub fn parse_claude_report(line: &str, now: i64) -> Option<Reading> {
    if !line.contains("\"usage_report\"") { return None }
    let v: Value = serde_json::from_str(line).ok()?;
    let all = v.pointer("/usage_report/rate_limits/limits")?.as_array()?;
    let one = |kind: &str| {
        // a limit for one model only is a kind of its own
        let l = all.iter().find(|l| l.get("kind").and_then(Value::as_str) == Some(kind))?;
        Some(Limit { used: percent(l.get("percent"))?, resets_at: l.get("resets_at").and_then(Value::as_str).and_then(unix) })
    };
    reading(now, one("session"), one("weekly_all"))
}

/// One line of a Codex session file. The two windows are told apart by their length.
pub fn parse_codex_line(line: &str) -> Option<Reading> {
    if !line.contains("\"rate_limits\"") { return None }
    let v: Value = serde_json::from_str(line).ok()?;
    let r = v.get("payload").and_then(|p| p.get("rate_limits")).or_else(|| v.get("rate_limits"))?;
    // other meters (single models, credits) share the format
    if r.get("limit_id").and_then(Value::as_str).is_some_and(|i| i != "codex") { return None }
    let at = unix(v.get("timestamp")?.as_str()?)?;
    windows(r, ["used_percent", "window_minutes", "resets_at"], at)
}
/// What `codex app-server` answers to `account/rateLimits/read` (documented at learn.chatgpt.com/docs/app-server).
pub fn parse_codex_limits(result: &Value, now: i64) -> Option<Reading> {
    let r = result.pointer("/rateLimitsByLimitId/codex").or_else(|| result.get("rateLimits"))?;
    windows(r, ["usedPercent", "windowDurationMins", "resetsAt"], now)
}
fn windows(r: &Value, names: [&str; 3], at: i64) -> Option<Reading> {
    let (mut short, mut week, mut month) = (None, None, None);
    for k in ["primary", "secondary"] {
        let Some(w) = r.get(k) else { continue };
        let Some(used) = percent(w.get(names[0])) else { continue };
        let l = Some(Limit { used, resets_at: w.get(names[2]).and_then(Value::as_i64) });
        match w.get(names[1]).and_then(Value::as_i64) { Some(300) => short = l, Some(10080) => week = l, Some(m) if (28 * 1440..=31 * 1440).contains(&m) => month = l, _ => {} }
    }
    // of two long limits the nearer one matters first
    let long = week.is_none() && month.is_some();
    reading(at, short, week.or(month)).map(|r| Reading { month: long, ..r })
}

/// Google Antigravity's status line input (documented at antigravity.google/docs/cli/statusline).
pub fn parse_antigravity(text: &str, now: i64) -> Option<Reading> {
    let v: Value = serde_json::from_str(text).ok()?;
    let (mut short, mut week) = (None, None);
    for (id, q) in v.get("quota")?.as_object()? {
        let id = id.to_lowercase();
        if !id.starts_with("gemini") { continue }
        let Some(left) = q.get("remaining_fraction").and_then(Value::as_f64).filter(|f| (0.0..=1.0).contains(f)) else { continue };
        let l = Limit { used: ((1.0 - left) * 100.0) as f32, resets_at: q.get("reset_time").and_then(Value::as_str).and_then(unix) };
        let slot = if id.contains("week") { &mut week } else if ["5h", "five", "hour"].iter().any(|k| id.contains(k)) { &mut short } else { continue };
        // several model groups: the fullest one is the one that will stop you
        if slot.is_none_or(|s: Limit| s.used < l.used) { *slot = Some(l) }
    }
    reading(now, short, week)
}

/// The small file `bubble-tide` leaves for the bar.
pub fn save(r: &Reading) -> String {
    let one = |l: Option<Limit>| l.map(|l| json!({"used": l.used, "resets_at": l.resets_at}));
    json!({"v": 1, "read_at": r.read_at, "short": one(r.short), "week": one(r.week), "month": r.month}).to_string()
}
/// How long, in seconds, a reading outweighs what a status line says.
const SETTLED: i64 = 600;
/// What Claude Code's status line adds to the reading there is; none when that is nothing. An open window goes on
/// repeating the figures of its last answer without saying how old they are, so beside a recent reading only what
/// has moved on counts: a higher figure in the same period, or a later period.
pub fn newer(old: Option<Reading>, new: Reading) -> Option<Reading> {
    let Some(old) = old.filter(|o| (0..=SETTLED).contains(&(new.read_at - o.read_at))) else { return Some(new) };
    let later = |old: Option<Limit>, n: Option<Limit>| {
        let Some(n) = n.filter(|n| n.resets_at.is_none_or(|r| r > new.read_at)) else { return old };
        let Some(o) = old else { return Some(n) };
        match (o.resets_at, n.resets_at) {
            // the two sources can differ by a few seconds about the same moment
            (Some(a), Some(b)) if (a - b).abs() > SETTLED => Some(if b > a { n } else { o }),
            _ => Some(Limit { used: o.used.max(n.used), resets_at: o.resets_at.or(n.resets_at) }),
        }
    };
    let r = Reading { short: later(old.short, new.short), week: later(old.week, new.week), ..new };
    ((r.short, r.week) != (old.short, old.week)).then_some(r)
}
pub fn load(text: &str) -> Option<Reading> {
    let v: Value = serde_json::from_str(text).ok()?;
    if v.get("v")?.as_i64()? != 1 { return None }
    let one = |k: &str| Some(Limit { used: percent(v.get(k)?.get("used"))?, resets_at: v.get(k)?.get("resets_at").and_then(Value::as_i64) });
    reading(v.get("read_at")?.as_i64()?, one("short"), one("week")).map(|r| Reading { month: v.get("month").and_then(Value::as_bool) == Some(true), ..r })
}

/// "2026-12-19T02:06:43.416Z" (or with an offset) to Unix seconds.
pub fn unix(s: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| s.get(r).filter(|x| x.bytes().all(|c| c.is_ascii_digit()))?.parse::<i64>().ok();
    let (y, m, d, h, mi, sec) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 { return None }
    let rest = s.get(19..)?;
    let zone = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let off = match zone.as_bytes() {
        b"" | b"Z" | b"z" => 0,
        [sg @ (b'+' | b'-'), t @ ..] if t.len() == 5 => {
            let t = std::str::from_utf8(t).ok()?;
            let v = t.get(0..2)?.parse::<i64>().ok()? * 3600 + t.get(3..5)?.parse::<i64>().ok()? * 60;
            if *sg == b'-' { -v } else { v }
        }
        _ => return None,
    };
    // days since 1970, Howard Hinnant's method
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    Some(days * 86400 + h * 3600 + mi * 60 + sec - off)
}

/// "2 h 41 min", "1 day 8 h", "under a minute"
pub fn span(secs: i64) -> String {
    let m = secs.max(0) / 60;
    let (d, h, m) = (m / 1440, m / 60 % 24, m % 60);
    let days = |d| if d == 1 { "1 day".to_string() } else { format!("{d} days") };
    match (d, h, m) {
        (0, 0, 0) => "under a minute".into(),
        (0, 0, m) => format!("{m} min"),
        (0, h, 0) => format!("{h} h"),
        (0, h, m) => format!("{h} h {m} min"),
        (d, 0, _) => days(d),
        (d, h, _) => format!("{} {h} h", days(d)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_idle_window_cannot_bring_old_figures_back() {
        const N: i64 = 1_790_000_000;
        let l = |used: f32, reset: i64| Some(Limit { used, resets_at: Some(N + reset) });
        let r = |at: i64, short, week| Reading { read_at: N + at, short, week, month: false };
        let now = r(0, l(60.0, 7200), l(20.0, 90000));
        assert_eq!(newer(Some(now), r(60, l(20.0, 7201), l(18.0, 90000))), None, "lower, in the same period");
        assert_eq!(newer(Some(now), r(60, l(60.0, 7200), l(20.0, 90000))), None, "the same again is not a new reading");
        assert_eq!(newer(Some(now), r(60, l(95.0, 30), l(95.0, -400000))), None, "periods that are over");
        assert_eq!(newer(Some(now), r(60, l(64.0, 7200), l(18.0, 90000))), Some(r(60, l(64.0, 7200), l(20.0, 90000))), "one has moved on");
        assert_eq!(newer(Some(now), r(60, l(2.0, 7200 + SHORT_LEN), None)), Some(r(60, l(2.0, 7200 + SHORT_LEN), l(20.0, 90000))), "a new period starts low");
        assert_eq!(newer(Some(r(0, Some(Limit { used: 0.0, resets_at: None }), None)), r(9, l(3.0, 7200), None)), Some(r(9, l(3.0, 7200), None)), "the first use of a period");
        // without a recent reading the status line is all there is
        for old in [None, Some(r(-SETTLED - 1, l(60.0, 7200), None)), Some(r(500, l(60.0, 7200), None))] { assert_eq!(newer(old, r(0, l(20.0, 7200), None)), Some(r(0, l(20.0, 7200), None))) }
    }
    const T: i64 = 1_797_600_000;
    #[test]
    fn claude_fields() {
        let r = parse_claude(r#"{"model":{},"rate_limits":{"five_hour":{"used_percentage":23.5,"resets_at":1797610000},"seven_day":{"used_percentage":41.2,"resets_at":1798000000}}}"#, T).unwrap();
        assert_eq!(r.short, Some(Limit { used: 23.5, resets_at: Some(1797610000) }));
        assert_eq!(r.week.unwrap().used, 41.2);
        let one = parse_claude(r#"{"rate_limits":{"seven_day":{"used_percentage":4}}}"#, T).unwrap();
        assert!(one.short.is_none() && one.week.unwrap().resets_at.is_none());
    }
    #[test]
    fn claude_report() {
        let l = r#"{"type":"assistant","usage_report":{"session":{"total_cost_usd":0},"rate_limits":{"limits":[{"kind":"weekly_scoped","percent":22,"resets_at":"2027-01-06T15:00:00+00:00","scope":{"model":{"display_name":"X"}}},{"kind":"session","percent":93,"resets_at":"2026-12-31T19:30:00+00:00","scope":null},{"kind":"weekly_all","percent":14,"resets_at":null}]}}}"#;
        let r = parse_claude_report(l, T).unwrap();
        assert_eq!((r.read_at, r.short), (T, Some(Limit { used: 93.0, resets_at: unix("2026-12-31T19:30:00Z") })));
        assert_eq!(r.week, Some(Limit { used: 14.0, resets_at: None }));
        for n in 0..l.len() { assert!(parse_claude_report(&l[..n], T).is_none()) }
        // signed out, or paying by use
        for bad in [r#"{"usage_report":{"rate_limits":null}}"#, r#"{"usage_report":{"rate_limits":{"limits":[]}}}"#, r#"{"text":"usage_report"}"#] { assert!(parse_claude_report(bad, T).is_none(), "{bad}") }
    }
    #[test]
    fn codex_line() {
        let l = r#"{"timestamp":"2026-12-19T02:06:43.416Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"used_percent":52.0,"window_minutes":300,"resets_at":1797659308},"secondary":{"used_percent":51.0,"window_minutes":10080,"resets_at":1797986901}}}}"#;
        let r = parse_codex_line(l).unwrap();
        assert_eq!((r.short.unwrap().used, r.week.unwrap().used), (52.0, 51.0));
        assert_eq!(r.read_at, 1797646003);
        // a plan with only a weekly limit sends it first
        let w = parse_codex_line(&l.replace("300", "10080").replace("\"secondary\"", "\"x\"")).unwrap();
        assert!(w.short.is_none() && w.week.unwrap().used == 52.0);
        assert!(parse_codex_line(&l.replace("\"codex\"", "\"codex_other\"")).is_none());
    }
    #[test]
    fn antigravity_turns_left_into_used() {
        let r = parse_antigravity(r#"{"quota":{"gemini-weekly":{"remaining_fraction":0.9378,"reset_time":"2026-07-06T07:50:32Z"},"gemini-5h":{"remaining_fraction":0.25},"claude-weekly":{"remaining_fraction":0.0}}}"#, T).unwrap();
        assert!((r.week.unwrap().used - 6.22).abs() < 0.01 && r.short.unwrap().used == 75.0);
        assert_eq!(r.week.unwrap().resets_at, unix("2026-07-06T07:50:32Z"));
    }
    #[test]
    fn broken_input_is_no_reading() {
        let good = r#"{"timestamp":"2026-12-19T02:06:43Z","rate_limits":{"five_hour":{"used_percentage":5},"primary":{"used_percent":5,"window_minutes":300}},"quota":{"gemini-5h":{"remaining_fraction":0.5}}}"#;
        assert!(parse_claude(good, T).is_some() && parse_codex_line(good).is_some() && parse_antigravity(good, T).is_some());
        for n in 0..good.len() {
            let s = &good[..n];
            assert!(parse_claude(s, T).is_none() && parse_codex_line(s).is_none() && parse_antigravity(s, T).is_none() && load(s).is_none());
        }
        for bad in ["{}", "null", "[]", r#"{"rate_limits":null}"#, r#"{"rate_limits":{"five_hour":{"used_percentage":"9"}}}"#, r#"{"rate_limits":{"five_hour":{"used_percentage":-4}}}"#] {
            assert!(parse_claude(bad, T).is_none(), "{bad}");
        }
        assert_eq!(parse_claude(r#"{"rate_limits":{"five_hour":{"used_percentage":140}}}"#, T).unwrap().short.unwrap().used, 100.0);
    }
    #[test]
    fn honest_about_age() {
        let l = Some(Limit { used: 40.0, resets_at: Some(T + 7200) });
        assert_eq!(shown(l, T, T + 60), Shown::Fresh(40.0));
        assert_eq!(shown(l, T, T + 1801), Shown::Stale(40.0));
        assert_eq!(shown(l, T, T + 7200), Shown::Unknown);
        assert_eq!(shown(None, T, T), Shown::Unknown);
        let no_reset = Some(Limit { used: 40.0, resets_at: None });
        assert_eq!(shown(no_reset, T, T + SHORT_LEN + 1), Shown::Unknown);
    }
    #[test]
    fn save_and_load_agree() {
        let r = Reading { read_at: T, short: Some(Limit { used: 3.0, resets_at: Some(T + 9) }), week: None, month: false };
        assert_eq!(load(&save(&r)), Some(r));
        let m = parse_codex_limits(&json!({"rateLimits": {"primary": {"usedPercent": 7, "windowDurationMins": 43200, "resetsAt": T + 9}, "secondary": null}}), T).unwrap();
        assert_eq!((m.short, m.week.unwrap().used, m.month, m.long()), (None, 7.0, true, "Monthly"));
        assert_eq!(pair(Some(m)), [("Monthly", m.week), ("5-hour", None)]);
        assert_eq!(pair(Some(r))[0], ("5-hour", r.short));
        assert_eq!(load(&save(&m)), Some(m));
        assert!(load(r#"{"v":2,"read_at":1,"week":{"used":1}}"#).is_none());
    }
    #[test]
    fn times() {
        assert_eq!(unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix("2024-02-29T12:00:00+08:00"), Some(1709179200));
        for bad in ["", "2026", "2026-13-01T00:00:00Z", "2026-12-19 02:06", "2026-12-19T02:06:43 GMT", "２026-12-19T02:06:43Z"] { assert_eq!(unix(bad), None, "{bad}") }
        assert_eq!([span(9660), span(115200), span(5), span(-5), span(86400), span(172800 + 3600)], ["2 h 41 min", "1 day 8 h", "under a minute", "under a minute", "1 day", "2 days 1 h"]);
    }
}
