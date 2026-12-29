//! The instruments: rev counters with a red zone, and rows of small blocks that light up.
use super::{bar::{level_color, provider_icon, rings}, bubble::Say, state::*, *};
use crate::{
    core::{prefs::Choice, tide::{Limit, Provider, Shown, shown, span}},
    win::{glass::*, status::when, util::now},
};

/// Where a dial begins and how far round it goes, in degrees.
const FROM: f32 = 135.0;
const ROUND: f32 = 270.0;
const RED: [Color; 2] = [Color(255, 77, 77, 1.0), Color(217, 43, 43, 1.0)];
pub fn red(t: &Theme) -> Color { RED[!t.dark as usize] }

fn mix(a: Color, b: Color, k: f32) -> Color { let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k) as u8; Color(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2), a.3 + (b.3 - a.3) * k) }
/// A point on a dial, `k` from 0 to 1 of the way round.
fn on(x: f32, y: f32, r: f32, k: f32) -> (f32, f32) { let (s, c) = (FROM + ROUND * k).to_radians().sin_cos(); (x + r * c, y + r * s) }

/// Strokes round a dial, lit up to `v` percent; the last tenth is the red zone.
#[allow(clippy::too_many_arguments)]
fn ticks(d: &Pen, t: &Theme, x: f32, y: f32, r: (f32, f32), n: usize, width: f32, v: Option<f32>, c: (Color, Color), fade: f32) {
    for i in 0..n {
        let k = i as f32 / (n - 1) as f32;
        let (lit, hot) = (v.is_some_and(|v| k * 100.0 <= v + 0.01), k >= 0.9 - 0.001);
        let c = match (lit, hot) { (true, true) => red(t), (true, false) => mix(c.0, c.1, k).fade(fade), (false, true) => red(t).fade(0.38), _ => t.line };
        d.stroke(on(x, y, r.0, k), on(x, y, r.1, k), width, c);
    }
}
/// Small blocks in a row, lit from the left.
pub fn blocks(d: &Pen, t: &Theme, r: Rect, n: usize, gap: f32, v: Option<f32>, c: Color) {
    let step = (r.w + gap) / n as f32;
    for i in 0..n { d.fill(Rect::new(r.x + i as f32 * step, r.y, step - gap, r.h), 1.6, if v.is_some_and(|v| (i as f32) * 100.0 / (n as f32) < v) { c } else { t.line }) }
}

/// A limit as shown: the figure, and dimmer when the reading is old.
pub fn figure(l: Option<Limit>, read_at: i64) -> (Option<f32>, f32) {
    match shown(l, read_at, now()) { Shown::Fresh(v) => (Some(v), 1.0), Shown::Stale(v) => (Some(v), 0.5), Shown::Unknown => (None, 1.0) }
}
pub fn percent(v: Option<f32>) -> String { v.map_or("–".into(), |v| format!("{v:.0}%")) }

/// Width of one small dial, and of the bars between the two, in the bar's pill.
pub const CELL: f32 = 46.0;
pub const BARS: f32 = 72.0;

/// The small instruments in the bar.
pub fn small(d: &Pen, st: &State, r: Rect, pc: bool, tide: bool, bars: bool) {
    let t = &st.theme;
    let c = rings(st.prefs.choice(Choice::Rings)).map(|c| c[!t.dark as usize]);
    let two = rings(st.prefs.choice(Choice::Rings));
    let y = r.y + 20.6;
    let mut x = r.x;
    if pc {
        let v = st.load.cpu;
        ticks(d, t, x + 23.0, y, (12.8, 16.8), 21, 1.7, Some(v), (c[0], c[5]), 1.0);
        d.text(&format!("{v:.0}"), Rect::new(x + 3.0, y - 10.0, 40.0, 20.0), if v >= 99.5 { 10.0 } else { 12.0 }, true, t.ink, Align::Center);
        x += CELL;
        if bars {
            for (name, dy, v, c) in [("RAM", 12.6, st.load.mem(), two[1]), ("C:", 27.4, st.load.disk(), two[2])] {
                d.text(name, Rect::new(x - 0.5, r.y + dy - 9.0, 27.0, 18.0), 10.5, true, t.dim, Align::Left);
                blocks(d, t, Rect::new(x + 29.5, r.y + dy - 2.5, 41.0, 5.0), 9, 1.4, Some(v), level_color(c, v, t));
            }
            x += BARS;
        }
    }
    if tide {
        let p = st.provider();
        let read = st.tide[p as usize];
        let at = read.map_or(0, |r| r.read_at);
        let (a, b) = (figure(read.and_then(|r| r.short), at), figure(read.and_then(|r| r.week), at));
        ticks(d, t, x + 23.0, y, (12.8, 16.8), 21, 1.7, a.0, (c[3], c[6]), a.1);
        d.sweep(x + 23.0, y, 9.6, 1.5, FROM, ROUND, t.line);
        if let Some(v) = b.0 { d.sweep(x + 23.0, y, 9.6, 1.5, FROM, ROUND * (v / 100.0).min(1.0), level_color(two[4], v, t).fade(b.1)) }
        provider_icon(d, st, p, Rect::new(x + 17.2, y - 5.8, 11.6, 11.6));
    }
}

/// One of the two large dials, `at` being where its needle is now.
#[allow(clippy::too_many_arguments)]
fn dial(d: &Pen, t: &Theme, x: f32, y: f32, v: Option<f32>, at: f32, c: (Color, Color), fade: f32, name: &str, sub: &str) {
    ticks(d, t, x, y, (84.0, 98.0), 55, 2.6, Some(at).filter(|a| *a > 0.4 || v.is_some()), c, fade);
    for i in 0..=10 {
        let (a, b) = on(x, y, 68.0, i as f32 / 10.0);
        d.text(&(i * 10).to_string(), Rect::new(a - 16.0, b - 9.0, 32.0, 18.0), 11.5, false, if i >= 9 { red(t) } else { t.dim }, Align::Center);
    }
    let k = (at / 100.0).clamp(-0.02, 1.02);
    let (s, co) = (FROM + ROUND * k).to_radians().sin_cos();
    let p = |r: f32, side: f32| (x + r * co - side * s, y + r * s + side * co);
    d.poly(&[p(34.0, -2.4), p(82.0, -0.7), p(82.0, 0.7), p(34.0, 2.4)], red(t));
    d.dot(x, y, 38.0, if t.dark { Color(255, 255, 255, 0.07) } else { Color(255, 255, 255, 0.6) });
    d.circle(x, y, 38.0, 1.0, t.line);
    match v {
        Some(v) => {
            let n = format!("{v:.0}");
            let (a, b) = (d.g.measure(&n, 27.0, true), d.g.measure("%", 14.0, true));
            let left = x - (a + b + 1.0) / 2.0;
            d.text(&n, Rect::new(left, y - 19.0, a + 4.0, 38.0), 27.0, true, t.ink, Align::Left);
            d.text("%", Rect::new(left + a + 1.0, y - 12.0, b + 4.0, 34.0), 14.0, true, t.ink, Align::Left);
        }
        None => d.text("–", Rect::new(x - 38.0, y - 19.0, 76.0, 38.0), 27.0, true, t.dim, Align::Center),
    }
    d.text(name, Rect::new(x - 70.0, y + 58.0, 140.0, 20.0), 13.5, true, t.ink, Align::Center);
    d.text(sub, Rect::new(x - 90.0, y + 76.0, 180.0, 18.0), 12.0, false, t.dim, Align::Center);
}

/// A named row of blocks with its figure on the right.
#[allow(clippy::too_many_arguments)]
pub fn fuel(d: &Pen, t: &Theme, r: Rect, name: &str, v: Option<f32>, c: Color, note: &str) {
    let p = percent(v);
    let w = d.g.measure(&p, 12.5, true).ceil() + 1.0;
    d.text(name, Rect::new(r.x, r.y, r.w * 0.5, 17.0), 12.5, true, t.ink, Align::Left);
    d.text(&p, Rect::new(r.x + r.w - w, r.y, w, 17.0), 12.5, true, t.ink, Align::Right);
    if !note.is_empty() { d.text(note, Rect::new(r.x + r.w * 0.36, r.y, r.w * 0.64 - w - 8.0, 17.0), 12.5, false, t.dim, Align::Right) }
    blocks(d, t, Rect::new(r.x, r.y + 22.0, r.w, 7.0), 22, 2.0, v, c);
}

pub const W: f32 = 704.0;
/// Rows in the lower half: a heading, up to four lines and a button.
const ROW: f32 = 22.0;
const FACE: f32 = 206.0;
const LINES: usize = 4;
pub const H: f32 = 18.0 + FACE + 12.0 + 11.0 + ROW * (1 + LINES) as f32 + 9.0 + 34.0 + 18.0;

struct Side { head: String, rows: Vec<(String, String)>, note: Option<String>, act: Option<(String, Act)> }

/// Everything in the gauge bubble. `needles` are where the two needles are now.
pub fn large(d: &Pen, st: &State, r: Rect, needles: (f32, f32), hover: Option<&Act>, say: &mut Say) {
    let t = &st.theme;
    let two = rings(st.prefs.choice(Choice::Rings));
    let c = two.map(|c| c[!t.dark as usize]);
    let p = st.provider();
    let read = st.tide[p as usize];
    let at = read.map_or(0, |r| r.read_at);
    let (short, week) = (read.and_then(|r| r.short), read.and_then(|r| r.week));
    let ((s, sf), (w, wf)) = (figure(short, at), figure(week, at));
    let time = now();
    let resets = |l: Option<Limit>, v: Option<f32>| l.and_then(|l| l.resets_at).filter(|_| v.is_some());
    let y = r.y + 18.0 + 108.0;
    let sub = if st.cpu.1 > 0 { format!("{}, {} cores", st.cpu.0, st.cpu.1) } else { st.cpu.0.clone() };
    dial(d, t, r.x + 20.0 + 114.0, y, Some(st.load.cpu), needles.0, (c[0], c[5]), 1.0, "Processor", &sub);
    dial(d, t, r.x + r.w - 20.0 - 114.0, y, s, needles.1, (c[3], c[6]), sf, "5-hour limit", &resets(short, s).map_or(if read.is_some() { "no current reading" } else { "no reading yet" }.into(), |a| format!("resets {}", when(a, time))));

    // between the dials: whose limits, then the levels
    let mid = Rect::new(r.x + 252.0, r.y + 27.0, r.w - 504.0, 190.0);
    let tab = mid.w / 3.0;
    d.fill(Rect::new(mid.x, mid.y, mid.w, 30.0), 15.0, t.sheet);
    for (i, q) in Provider::ALL.into_iter().enumerate() {
        let b = Rect::new(mid.x + tab * i as f32, mid.y, tab, 30.0);
        let act = Act::Pick(q);
        if q == p { d.fill(b, 15.0, t.hover) } else if hover == Some(&act) { d.fill(b, 15.0, t.sheet) }
        d.text(q.name(), b, 12.0, q == p, if q == p { t.ink } else { t.dim }, Align::Center);
        say.spot(b, q.name(), act);
    }
    let l = &st.load;
    let short_when = |a: i64| if a - time < 86400 { when(a, time) } else { when(a, time).split(' ').next().unwrap_or("").to_string() };
    for (i, (name, v, k, f, note)) in [
        ("Memory", Some(l.mem()), 1, 1.0, format!("{} used", gb(l.mem_used))),
        ("Drive C:", Some(l.disk()), 2, 1.0, format!("{} free", gb(l.disk_free))),
        ("Weekly limit", w, 3, wf, resets(week, w).map_or(String::new(), short_when)),
    ].into_iter().enumerate() {
        fuel(d, t, Rect::new(mid.x + 2.0, mid.y + 45.0 + i as f32 * 48.0, mid.w - 4.0, 30.0), name, v, level_color(two[k], v.unwrap_or(0.0), t).fade(f), &note);
    }

    let line = r.y + 18.0 + FACE + 12.0;
    d.fill(Rect::new(r.x + 22.0, line, r.w - 44.0, 1.0), 0.0, t.line);
    let w = (r.w - 44.0 - 22.0) / 2.0;
    for (i, side) in [memory(st), tide(st, p, time)].into_iter().enumerate() {
        let x = r.x + 22.0 + i as f32 * (w + 22.0);
        let row = |n: usize| Rect::new(x, line + 11.0 + n as f32 * ROW, w, ROW);
        d.text(&side.head, row(0), 12.5, false, t.dim, Align::Left);
        for (n, (a, b)) in side.rows.iter().take(LINES).enumerate() {
            let bw = d.g.measure(b, 12.5, false).ceil() + 1.0;
            let q = row(n + 1);
            d.text(a, Rect::new(q.x, q.y, q.w - bw - 8.0, q.h), 12.5, false, t.dim, Align::Left);
            d.text(b, q, 12.5, false, t.ink, Align::Right);
        }
        if let Some(n) = &side.note { d.wrapped(n, Rect::new(x, line + 11.0 + ROW + 2.0, w, ROW * LINES as f32), 12.5, t.dim) }
        if let Some((s, a)) = side.act { say.button(d, t, Rect::new(x, r.y + r.h - 18.0 - 34.0, w, 34.0), &s, a, hover) }
    }
}

fn memory(st: &State) -> Side {
    let rows = st.top.iter().map(|(n, b)| (n.clone(), gb(*b))).collect();
    Side { head: "Using the most memory".into(), rows, note: None, act: Some(("Open Task Manager".into(), Act::Open(crate::win::apps::task_manager()))) }
}
fn tide(st: &State, p: Provider, t: i64) -> Side {
    let act = st.provider_app(p).map(|a| (format!("Open {}", a.name), Act::Open(a.id.clone())));
    let head = "Tide".to_string();
    let Some(r) = st.tide[p as usize] else {
        let note = match p {
            Provider::Claude => "No figures yet. They appear here after Claude Code runs in a terminal with bubble-tide as its status line.",
            Provider::ChatGpt => "No figures yet. They appear here after you use Codex on this PC.",
            Provider::Gemini => "No figures yet. They appear here after Google's Antigravity runs in a terminal with bubble-tide as its status line.",
        };
        return Side { head, rows: vec![], note: Some(note.into()), act };
    };
    let mut rows = vec![];
    for (n, l) in [("5-hour limit resets in", r.short), ("Weekly limit resets", r.week)] {
        if shown(l, r.read_at, t) != Shown::Unknown && let Some(a) = l.and_then(|l| l.resets_at) { rows.push((n.to_string(), if n.ends_with("in") { span(a - t) } else { when(a, t) })) }
    }
    if rows.is_empty() { return Side { head, rows, note: Some("The limits have started again since the last reading, so it no longer applies.".into()), act } }
    rows.push(("Last read".into(), if t - r.read_at < 60 { "just now".into() } else if t - r.read_at < 86400 { format!("{} ago", span(t - r.read_at)) } else { when(r.read_at, t) }));
    Side { head, rows, note: None, act }
}
