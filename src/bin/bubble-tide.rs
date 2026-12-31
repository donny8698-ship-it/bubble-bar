//! A status line command for Claude Code and Google Antigravity. It keeps the usage figures
//! those programs hand it in a small file for the bar, and prints them.
use bubble_bar::{core::tide::{self, Provider}, win::{tidefiles, util::*}};
use std::io::Read;

fn main() {
    let mut b = vec![];
    // a megabyte is far more than either program sends
    let _ = std::io::stdin().take(1 << 20).read_to_end(&mut b);
    let t = String::from_utf8_lossy(&b);
    let t = t.trim_start_matches('\u{feff}');
    let got = tide::parse_antigravity(t, now()).map(|r| (Provider::Gemini, r)).or_else(|| tide::parse_claude(t, now()).map(|r| (Provider::Claude, r)));
    let Some((p, r)) = got else { println!("Usage not available yet"); return };
    // Bubble Bar asks Claude Code as well; Antigravity's status line is the only source of its figures
    let news = if p == Provider::Claude { tide::newer(tidefiles::read(p), r) } else { Some(r) };
    if let Some(n) = news && let Err(e) = tidefiles::write(p, &n) { eprintln!("bubble-tide: {e}") }
    let part = |n: &str, l: Option<tide::Limit>| l.map(|l| format!("{n} {:.0}%", l.used));
    println!("{}", [part("5-hour", r.short), part("Weekly", r.week)].into_iter().flatten().collect::<Vec<_>>().join("  "));
}
