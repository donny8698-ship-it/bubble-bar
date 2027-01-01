//! Reads the days and names out of a calendar file.
use super::month::number;

#[derive(Clone, Debug, PartialEq)]
pub struct Event { /** First day, and the day after the last. */ pub from: i64, pub to: i64, pub name: String, /** It may still move by a day, mostly because it waits for the moon to be seen. */ pub open: bool, /** Only in some parts of the country. */ pub part: bool, /** A day off, not only a day to remember. */ pub public: bool }

fn day(s: &str) -> Option<i64> {
    let s = s.get(..8)?;
    if !s.bytes().all(|b| b.is_ascii_digit()) { return None }
    let (y, m, d) = (s[..4].parse().ok()?, s[4..6].parse().ok()?, s[6..8].parse().ok()?);
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| number(y, m, d))
}
/// The calendar's own name and its events, earliest first. None when it is not a calendar.
pub fn read(s: &str) -> Option<(String, Vec<Event>)> {
    if !s.trim_start_matches('\u{feff}').starts_with("BEGIN:VCALENDAR") { return None }
    // long lines go on after a space
    let s = s.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    let (mut title, mut v, mut now) = (String::new(), vec![], None::<(Option<i64>, Option<i64>, String, bool)>);
    for l in s.lines() {
        let Some((k, x)) = l.split_once(':') else { continue };
        match (k.split(';').next().unwrap_or(""), &mut now) {
            ("X-WR-CALNAME", None) => title = plain(x),
            ("BEGIN", _) if x == "VEVENT" => now = Some(Default::default()),
            ("DTSTART", Some(e)) => e.0 = day(x),
            ("DTEND", Some(e)) => e.1 = day(x),
            ("SUMMARY", Some(e)) => e.2 = plain(x),
            ("DESCRIPTION", Some(e)) => e.3 = x.starts_with("Public holiday"),
            ("END", Some((from, to, name, public))) if x == "VEVENT" => {
                if let Some(from) = *from && !name.is_empty() {
                    let (open, part) = (name.contains("(tentative)"), name.contains("(regional holiday)"));
                    let name = name.replace("(tentative)", "").replace("(regional holiday)", "").trim().to_string();
                    v.push(Event { from, to: to.unwrap_or(from + 1).clamp(from + 1, from + 60), name, open, part, public: *public });
                }
                now = None;
            }
            _ => {}
        }
    }
    v.sort_by(|a, b| (a.from, &a.name).cmp(&(b.from, &b.name)));
    v.dedup_by(|a, b| a.from == b.from && a.name == b.name);
    Some((title, v))
}
fn plain(s: &str) -> String {
    let s = s.replace("\\n", " ").replace("\\N", " ").replace("\\,", ",").replace("\\;", ";").replace("\\\\", "\\");
    s.chars().filter(|c| !c.is_control()).take(90).collect::<String>().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_calendar() {
        let t = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Holidays in Malaysia\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20270310\r\nDTEND;VALUE=DATE:20270312\r\nSUMMARY:Hari Raya\\, a long\r\n  name (tentative)\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20270122\r\nSUMMARY:Thaipusam (regional holiday)\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:2027\r\nSUMMARY:Broken\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let (title, v) = read(t).unwrap();
        assert_eq!((title.as_str(), v.len()), ("Holidays in Malaysia", 2));
        assert_eq!((v[0].name.as_str(), v[0].part, v[0].open, v[0].to - v[0].from), ("Thaipusam", true, false, 1));
        assert_eq!((v[1].name.as_str(), v[1].open, v[1].to - v[1].from), ("Hari Raya, a long name", true, 2));
        for t in ["", "<html>Sorry</html>", "BEGIN", "BEGIN:VEVENT\nEND:VEVENT"] { assert_eq!(read(t), None) }
    }
}
