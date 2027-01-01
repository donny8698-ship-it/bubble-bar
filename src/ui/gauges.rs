//! The circles in the bar, the tide chart behind them, and rows of small blocks that light up.
use super::{bar::{level_color, provider_icon, rings}, bubble::Say, state::*, *};
use crate::{
    win::connect::{self, Ask, Link},
    core::{past::{Course, Pace, STEP, course}, prefs::Choice, tide::{pair, Limit, Provider, STALE_AFTER, Shown, shown, span}},
    win::{glass::*, status::{at, marks, when}, util::now},
};

const RED: [Color; 2] = [Color(255, 77, 77, 1.0), Color(217, 43, 43, 1.0)];
pub fn red(t: &Theme) -> Color { RED[!t.dark as usize] }

/// Small blocks in a row, lit from the left.
pub fn blocks(d: &Pen, t: &Theme, r: Rect, n: usize, gap: f32, v: Option<f32>, c: Color) {
    let step = (r.w + gap) / n as f32;
    for i in 0..n { d.fill(Rect::new(r.x + i as f32 * step, r.y, step - gap, r.h), 1.6, if v.is_some_and(|v| (i as f32) * 100.0 / (n as f32) < v) { c } else { t.line }) }
}

/// A limit as shown: the figure, and dimmer when the reading is old.
fn figure(l: Option<Limit>, read_at: i64) -> (Option<f32>, f32) {
    match shown(l, read_at, now()) { Shown::Fresh(v) => (Some(v), 1.0), Shown::Stale(v) => (Some(v), 0.5), Shown::Unknown => (None, 1.0) }
}
/// One of the two limits of the plan shown, with its figure and how strongly that is drawn.
pub struct Level { pub name: &'static str, limit: Option<Limit>, pub v: Option<f32>, pub fade: f32 }
pub fn limits(st: &State) -> [Level; 2] {
    let r = st.tide[st.provider() as usize];
    pair(r).map(|(name, limit)| { let (v, fade) = figure(limit, r.map_or(0, |r| r.read_at)); Level { name, limit, v, fade } })
}
pub fn percent(v: Option<f32>) -> String { v.map_or("–".into(), |v| format!("{v:.0}%")) }

/// Width of one circle in the bar's pill.
pub const CELL: f32 = 46.0;

/// Circles inside each other: distance from the middle, percent, colours, opacity.
fn circles(d: &Pen, t: &Theme, x: f32, y: f32, r: &[(f32, Option<f32>, [Color; 2], f32)]) {
    for (radius, v, c, a) in r {
        d.circle(x, y, *radius, 2.6, t.line);
        if let Some(v) = v { d.arc(x, y, *radius, 2.6, (v / 100.0).clamp(0.0, 1.0), level_color(*c, *v, t).fade(*a)) }
    }
}
/// The circles in the bar: processor, memory and drive in one, the limits round their app in the other.
pub fn small(d: &Pen, st: &State, r: Rect, pc: bool, tide: bool) {
    let t = &st.theme;
    let c = rings(st.prefs.choice(Choice::Rings));
    let y = r.mid().1;
    let mut x = r.x + CELL / 2.0;
    if pc {
        circles(d, t, x, y, &[(15.5, Some(st.load.cpu), c[0], 1.0), (11.6, Some(st.load.mem()), c[1], 1.0), (7.7, Some(st.load.disk()), c[2], 1.0)]);
        x += CELL;
    }
    if tide {
        let [a, b] = limits(st);
        circles(d, t, x, y, &[(15.8, a.v, c[3], a.fade), (12.2, b.v, c[4], b.fade)]);
        provider_icon(d, st, st.provider(), Rect::new(x - 8.0, y - 8.0, 16.0, 16.0));
    }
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

/// Which chart is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View { #[default] Short, Long, Pc }

pub const W: f32 = 640.0;
const SIDE: f32 = 22.0;
/// From the top: the tabs, what the chart says, the chart with its times, then the lower half.
const TELL: f32 = 62.0;
const CHART: f32 = 124.0;
const DEEP: f32 = 138.0;
const LOWER: f32 = CHART + DEEP + 36.0;
/// Rows in the lower half: a heading, up to four lines and a button.
const ROW: f32 = 24.0;
const LINES: usize = 4;
pub const H: f32 = LOWER + 11.0 + ROW * (1 + LINES) as f32 + 9.0 + 34.0 + 18.0;

struct Side { head: String, rows: Vec<(String, String)>, note: Option<String>, /** One or two buttons. */ acts: Vec<(String, Act)> }

/// What is particular to the open bubble.
pub struct Seen<'a> { /** How much of the lines is drawn yet, 0 to 1. */ pub drawn: f32, pub mouse: Option<(f32, f32)>, /** The program about to be closed, when it has several windows. */ pub sure: Option<&'a str> }

/// The limit to chart: the one asked for, or the only one the plan has.
fn charted(st: &State) -> (Level, bool) {
    let [a, b] = limits(st);
    let (short, long) = if a.name == "5-hour" { (a, b) } else { (b, a) };
    let want = st.view == View::Long;
    let other = if want { &short } else { &long };
    let asked = if want { &long } else { &short };
    if asked.limit.is_none() && other.limit.is_some() { if want { (short, false) } else { (long, true) } } else if want { (long, true) } else { (short, false) }
}
/// A tab of a row; the one chosen is lit.
fn tab(d: &Pen, t: &Theme, r: Rect, name: &str, on: bool, act: Act, hover: Option<&Act>, say: &mut Say) {
    if on { d.fill(r, 15.0, t.hover.fade(1.3)) } else if hover == Some(&act) { d.fill(r, 15.0, t.sheet) }
    d.text(name, r, 12.5, on, if on { t.ink } else { t.dim }, Align::Center);
    say.spot(r, name, act);
}

/// The tide chart: how a limit has risen and where it is heading, or how busy the PC was; below it, what uses
/// the most memory, and the company whose limit it is.
pub fn large(d: &Pen, st: &State, r: Rect, seen: Seen, hover: Option<&Act>, say: &mut Say) {
    let t = &st.theme;
    let c = rings(st.prefs.choice(Choice::Rings)).map(|c| c[!t.dark as usize]);
    let (p, time) = (st.provider(), now());
    let (level, long) = charted(st);
    let pc = st.view == View::Pc;

    let y = r.y + 18.0;
    d.fill(Rect::new(r.x + SIDE, y, 246.0, 30.0), 15.0, t.sheet);
    for (i, q) in Provider::ALL.into_iter().enumerate() { tab(d, t, Rect::new(r.x + SIDE + 82.0 * i as f32, y, 82.0, 30.0), q.name(), q == p && !pc, Act::Pick(q), hover, say) }
    let month = st.tide[p as usize].is_some_and(|r| r.month);
    d.fill(Rect::new(r.x + r.w - SIDE - 228.0, y, 228.0, 30.0), 15.0, t.sheet);
    for (i, (name, v, on)) in [("5-hour", View::Short, !pc && !long), (if month { "Month" } else { "Week" }, View::Long, !pc && long), ("This PC", View::Pc, pc)].into_iter().enumerate() { tab(d, t, Rect::new(r.x + r.w - SIDE - 228.0 + 76.0 * i as f32, y, 76.0, 30.0), name, on, Act::View(v), hover, say) }

    let big = Rect::new(r.x + SIDE, r.y + TELL, r.w - 2.0 * SIDE, 28.0);
    let small = Rect::new(big.x, big.y + 29.0, big.w, 20.0);
    let plot = Rect::new(r.x + SIDE + 34.0, r.y + CHART, r.w - 2.0 * SIDE - 40.0, DEEP);
    if pc { busy(d, st, (big, small, plot), (c[1], c[0]), seen.drawn, seen.mouse) } else { limit(d, st, (big, small, plot), &level, long, if long { c[4] } else { c[3] }, seen.drawn, seen.mouse) }

    let line = r.y + LOWER;
    d.fill(Rect::new(r.x + SIDE, line, r.w - 2.0 * SIDE, 1.0), 0.0, t.line);
    let w = (r.w - 3.0 * SIDE) / 2.0;
    let row = |x: f32, n: usize| Rect::new(x, line + 11.0 + n as f32 * ROW, w, ROW);
    heavy(d, st, |n| row(r.x + SIDE, n), seen.sure, hover, say);
    let task = vec![("Open Task Manager".into(), Act::Open(crate::win::apps::task_manager()))];
    let x = r.x + 2.0 * SIDE + w;
    let side = tide(st, p, time);
    d.text(&side.head, row(x, 0), 12.5, false, t.dim, Align::Left);
    for (n, (a, b)) in side.rows.iter().take(LINES).enumerate() {
        let bw = d.g.measure(b, 12.5, false).ceil() + 1.0;
        let q = row(x, n + 1);
        d.text(a, Rect::new(q.x, q.y, q.w - bw - 8.0, q.h), 12.5, false, t.dim, Align::Left);
        d.text(b, q, 12.5, false, t.ink, Align::Right);
    }
    if let Some(n) = &side.note { d.wrapped(n, Rect::new(x, row(x, 1).y + 2.0, w, ROW * LINES as f32), 12.5, t.dim) }
    for (x, acts) in [(r.x + SIDE, task), (x, side.acts)] {
        let n = acts.len() as f32;
        let bw = (w - 10.0 * (n - 1.0)) / n.max(1.0);
        for (i, (s, a)) in acts.into_iter().enumerate() {
            let b = Rect::new(x + i as f32 * (bw + 10.0), r.y + r.h - 18.0 - 34.0, bw, 34.0);
            if matches!(a, Act::Tide(Ask::Connect(_))) && st.links[p as usize] != Link::On { say.main_button(d, b, &s, a, hover) } else { say.button(d, t, b, &s, a, hover) }
        }
    }
}

/// What uses the most memory, with a way to close those that have windows.
fn heavy(d: &Pen, st: &State, row: impl Fn(usize) -> Rect, sure: Option<&str>, hover: Option<&Act>, say: &mut Say) {
    let t = &st.theme;
    d.text("Using the most memory", row(0), 12.5, false, t.dim, Align::Left);
    for (n, h) in st.top.iter().take(LINES).enumerate() {
        let q = row(n + 1);
        let wins = st.windows_of(&h.file).len();
        let act = Act::CloseHeavy(h.file.clone());
        if wins > 1 && sure == Some(h.file.as_str()) {
            d.text(&format!("Close all {wins} windows?"), Rect::new(q.x, q.y, q.w - 70.0, q.h), 12.5, false, t.ink, Align::Left);
            let b = Rect::new(q.x + q.w - 62.0, q.y + 1.0, 62.0, 22.0);
            d.fill(b, 11.0, red(t).fade(if hover == Some(&act) { 0.75 } else { 0.5 }));
            d.text("Close", b, 12.5, true, t.ink, Align::Center);
            say.spot(b, &format!("Close all windows of {}", h.name), act);
            continue;
        }
        let bytes = gb(h.bytes);
        let bw = d.g.measure(&bytes, 12.5, false).ceil() + 1.0;
        d.text(&h.name, Rect::new(q.x, q.y, q.w - bw - 38.0, q.h), 12.5, false, t.dim, Align::Left);
        d.text(&bytes, Rect::new(q.x, q.y, q.w - 30.0, q.h), 12.5, false, t.ink, Align::Right);
        if wins > 0 { say.round(d, t, Rect::new(q.x + q.w - 22.0, q.y + 1.0, 22.0, 22.0), "\u{E711}", 9.0, &format!("Close {}", h.name), act, hover) }
    }
}

/// Where things are in a chart.
struct Plot { r: Rect, from: i64, to: i64 }
impl Plot {
    fn x(&self, at: i64) -> f32 { self.r.x + self.r.w * ((at - self.from) as f32 / (self.to - self.from).max(1) as f32).clamp(0.0, 1.0) }
    fn y(&self, v: f32) -> f32 { self.r.y + self.r.h * (1.0 - (v / 100.0).clamp(0.0, 1.0)) }
    /// Lines at none, half and all, and the times below.
    fn frame(&self, d: &Pen, t: &Theme, step: i64) {
        for (v, s) in [(0.0, "0%"), (50.0, "50%"), (100.0, "100%")] {
            let y = self.y(v);
            d.fill(Rect::new(self.r.x, y - 0.5, self.r.w, 1.0), 0.0, t.line);
            d.text(s, Rect::new(self.r.x - 46.0, y - 8.0, 38.0, 16.0), 11.0, false, t.dim, Align::Right);
        }
        for (at, s) in marks(self.from, self.to, step) {
            let x = self.x(at);
            if x < self.r.x + 14.0 || x > self.r.x + self.r.w - 14.0 { continue }
            d.fill(Rect::new(x - 0.5, self.r.y + self.r.h, 1.0, 4.0), 0.0, t.dim.fade(0.6));
            d.text(&s, Rect::new(x - 35.0, self.r.y + self.r.h + 6.0, 70.0, 15.0), 11.0, false, t.dim, Align::Center);
        }
    }
    /// A filled line through figures, as much of it as is drawn yet.
    fn line(&self, d: &Pen, v: &[(i64, f32)], c: Color, deep: f32, drawn: f32) {
        let p: Vec<_> = v.iter().map(|(a, v)| (self.x(*a), self.y(*v))).collect();
        let (Some(a), Some(b)) = (p.first(), p.last()) else { return };
        let foot = self.r.y + self.r.h;
        d.clipped(Rect::new(self.r.x - 4.0, self.r.y - 4.0, (self.r.w + 8.0) * drawn, self.r.h + 8.0), || {
            if deep > 0.0 && p.len() > 1 { d.poly(&[&p[..], &[(b.0, foot), (a.0, foot)]].concat(), c.fade(deep)) }
            if p.len() > 1 { d.trace(&p, 2.4, c) } else { d.dot(a.0, a.1, 2.4, c) }
        });
    }
    /// The figures nearest to the pointer: a line, a dot on each, and the words in a pill.
    fn point(&self, d: &Pen, t: &Theme, mouse: Option<(f32, f32)>, lines: &[(&[(i64, f32)], Color)], words: impl Fn(usize) -> String) {
        let Some((x, _)) = mouse.filter(|m| self.r.grow(4.0).has(m.0, m.1)) else { return };
        let Some((i, at)) = lines[0].0.iter().map(|p| self.x(p.0)).enumerate().min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs())) else { return };
        if x - at > 24.0 { return }
        d.fill(Rect::new(at - 0.5, self.r.y, 1.0, self.r.h), 0.0, t.dim);
        for (v, c) in lines { if let Some(p) = v.get(i) { d.dot(at, self.y(p.1), 5.0, if t.dark { Color(24, 26, 30, 1.0) } else { Color(255, 255, 255, 1.0) }); d.dot(at, self.y(p.1), 3.6, *c) } }
        let s = words(i);
        let w = d.g.measure(&s, 12.0, true).ceil() + 20.0;
        let b = Rect::new((at - w / 2.0).clamp(self.r.x, self.r.x + self.r.w - w), self.r.y - 11.0, w, 22.0);
        d.fill(b, 11.0, if t.dark { Color(24, 26, 30, 0.94) } else { Color(255, 255, 255, 0.96) });
        d.text(&s, b, 12.0, true, t.ink, Align::Center);
    }
}

#[allow(clippy::too_many_arguments)]
fn limit(d: &Pen, st: &State, (big, small, plot): (Rect, Rect, Rect), level: &Level, long: bool, c: Color, drawn: f32, mouse: Option<(f32, f32)>) {
    let t = &st.theme;
    let (p, time) = (st.provider(), now());
    let read = st.tide[p as usize];
    let course = read.and_then(|r| course(&st.past.tide[p as usize], r, long, time));
    let (head, note) = match (&course, read) {
        (Some(c), Some(r)) => (format!("{} used", percent(level.v)), foretell(c, r.read_at, time)),
        (None, None) => ("No reading yet".into(), if st.links[p as usize] == Link::On { "The chart starts with the first figures".into() } else { format!("Connect {} below to start its chart", p.name()) }),
        _ if level.limit.is_none() => (format!("No {} limit", level.name.to_lowercase()), format!("{} gives no figure for it", p.name())),
        _ => ("Started again".into(), "The limit has started again since the last reading".into()),
    };
    d.text(&head, big, 20.0, true, t.ink, Align::Left);
    d.text(&note, small, 13.0, false, t.dim, Align::Left);
    let len = if !long { crate::core::tide::SHORT_LEN } else { 7 * 86400 };
    let f = Plot { r: plot, from: course.as_ref().map_or(time - len, |c| c.from), to: course.as_ref().map_or(time, |c| c.to) };
    f.frame(d, t, if !long { 1 } else if f.to - f.from > 8 * 86400 { 120 } else { 24 });
    let Some(k) = course else { return };
    let c = c.fade(level.fade);
    let end = k.line[k.line.len() - 1];
    // from the start, where it was nothing, to the first reading: known only at its ends, so fainter
    if k.zero && k.line[0].0 > k.from { f.line(d, &[(k.from, 0.0), k.line[0]], c.fade(0.45), 0.14, drawn) }
    f.line(d, &k.line, c, 0.22, drawn);
    let (x, y) = (f.x(end.0), f.y(end.1));
    if drawn >= (x - plot.x) / plot.w {
        d.dot(x, y, 5.0, c);
        d.dot(x, y, 2.2, t.ink);
        let to = match k.pace { Pace::Out(at) => Some(((at, 100.0), red(t))), Pace::Lasts(v) => Some(((k.to, v), t.ink)), _ => None };
        if let Some(((at, v), dot)) = to {
            let (ex, ey) = (f.x(at), f.y(v));
            let long = (ex - x).hypot(ey - y).max(0.01);
            let mut s = 9.0;
            while s < long - 4.0 && x + (ex - x) * s / long <= plot.x + (plot.w + 8.0) * drawn {
                let at = |s: f32| (x + (ex - x) * s / long, y + (ey - y) * s / long);
                d.stroke(at(s), at((s + 4.0).min(long)), 1.8, t.dim);
                s += 9.0;
            }
            if drawn >= 1.0 { d.dot(ex, ey, 4.0, dot) }
        }
    }
    f.point(d, t, mouse.filter(|_| drawn >= 1.0), &[(&k.line, c)], |i| format!("{}  {:.0}%", when(k.line[i].0, time), k.line[i].1));
}
/// The pace in words.
fn foretell(c: &Course, read_at: i64, time: i64) -> String {
    let reset = at(c.to, time);
    match c.pace {
        _ if !c.zero => "When it starts again is not known".into(),
        Pace::Full => format!("It starts again {reset}"),
        Pace::Out(t) => format!("At this pace it runs out {}, {} before it starts again", at(t, time), span(c.to - t)),
        Pace::Lasts(v) if v - c.line[c.line.len() - 1].1 < 0.5 => format!("Hardly rising now. It starts again {reset}"),
        Pace::Lasts(v) => format!("At this pace it reaches {v:.0}% by the time it starts again, {reset}"),
        Pace::Unknown if time - read_at > STALE_AFTER => format!("Read {} ago. It starts again {reset}", span(time - read_at)),
        Pace::Unknown => format!("It starts again {reset}. The estimate needs a few more readings"),
    }
}

/// Memory and processor over the last day.
fn busy(d: &Pen, st: &State, (big, small, plot): (Rect, Rect, Rect), c: (Color, Color), drawn: f32, mouse: Option<(f32, f32)>) {
    let t = &st.theme;
    let time = now();
    let l = &st.load;
    let mut x = big.x;
    for (s, c) in [(format!("Memory {:.0}%", l.mem()), c.0), (format!("Processor {:.0}%", l.cpu), c.1)] {
        d.dot(x + 5.0, big.y + 15.0, 5.0, c);
        let w = d.g.measure(&s, 20.0, true).ceil() + 2.0;
        d.text(&s, Rect::new(x + 18.0, big.y, w, big.h), 20.0, true, t.ink, Align::Left);
        x += w + 42.0;
    }
    let v: Vec<_> = st.past.pc.iter().filter(|b| time - b.at < 86400).copied().collect();
    let most = v.iter().copied().max_by(|a, b| a.mem.total_cmp(&b.mem));
    d.text(&most.filter(|_| v.len() > 2).map_or("The chart fills in while Bubble Bar is running".into(), |m| format!("Memory was highest {}: {:.0}%", at(m.at, time), m.mem)), small, 13.0, false, t.dim, Align::Left);
    // as long as there is something to show, from one hour to a day
    let long = v.first().map_or(3600, |b| (time - b.at).clamp(3600, 86400));
    let f = Plot { r: plot, from: time - long, to: time };
    f.frame(d, t, match long / 3600 { 0..=6 => 1, 7..=12 => 2, _ => 4 });
    // while the PC was off there is a gap, not a line
    for v in v.chunk_by(|a, b| b.at - a.at <= 3 * STEP) {
        f.line(d, &v.iter().map(|b| (b.at, b.cpu)).collect::<Vec<_>>(), c.1, 0.0, drawn);
        f.line(d, &v.iter().map(|b| (b.at, b.mem)).collect::<Vec<_>>(), c.0, 0.16, drawn);
    }
    let (mem, cpu): (Vec<_>, Vec<_>) = v.iter().map(|b| ((b.at, b.mem), (b.at, b.cpu))).unzip();
    f.point(d, t, mouse.filter(|_| drawn >= 1.0), &[(&mem, c.0), (&cpu, c.1)], |i| format!("{}  memory {:.0}%, processor {:.0}%", when(v[i].at, time), v[i].mem, v[i].cpu));
}

fn tide(st: &State, p: Provider, t: i64) -> Side {
    let (link, read) = (&st.links[p as usize], st.tide[p as usize]);
    let who = connect::program(p);
    let ask = |s: &str, a: Ask| (s.to_string(), Act::Tide(a));
    let mut acts = match link {
        Link::Off if p == Provider::ChatGpt => vec![ask("Sign in to ChatGPT", Ask::Connect(p))],
        Link::Off => vec![ask(&format!("Set up {}", p.name()), Ask::Connect(p))],
        Link::Busy => vec![ask("Cancel", Ask::Disconnect(p))],
        Link::Failed(_) => vec![ask("Try again", Ask::Connect(p))],
        Link::Missing => vec![(format!("Get {who}"), Act::Open(connect::page(p).into()))],
        // these two are signed in to in a terminal
        Link::On if p != Provider::ChatGpt => vec![ask(&format!("Open {who}"), Ask::Connect(p)), ask("Disconnect", Ask::Disconnect(p))],
        Link::On => vec![ask("Disconnect", Ask::Disconnect(p))],
        Link::Taken => vec![],
    };
    if (p == Provider::ChatGpt || acts.is_empty()) && !matches!(link, Link::Busy | Link::Missing) && let Some(a) = st.provider_app(p) { acts.insert(0, (format!("Open {}", a.name), Act::Open(a.id.clone()))) }
    let head = format!("Tide: {}", p.name());
    let say = |s: String, acts| Side { head: format!("Tide: {}", p.name()), rows: vec![], note: Some(s), acts };
    match link {
        Link::Busy => return say("Connecting. If you are not signed in yet, your browser opens so you can. The figures appear here after that.".into(), acts),
        Link::Failed(s) => return say((*s).into(), acts),
        _ => {}
    }
    let Some(r) = read else {
        return say(match link {
            Link::Missing => format!("The figures come from {who}, a program from {}. It is not on this PC yet.", ["Anthropic", "OpenAI", "Google"][p as usize]),
            Link::Taken => format!("{who} already has a status line from something else, so it was left alone. To see its limits here, remove that one first."),
            Link::On if p == Provider::ChatGpt => "Connected. Waiting for the first figures.".into(),
            Link::On if p == Provider::Claude => format!("Connected. The figures appear here within a minute or two, once you are signed in to {who} in its own window."),
            Link::On => format!("Connected. Sign in to {who} in its own window and send it a message. The figures appear here then."),
            _ if p == Provider::ChatGpt => "You sign in on OpenAI's own page in your browser. Bubble Bar never sees your password, and asks only for your limits.".into(),
            _ => format!("This adds one line to {who}'s settings and opens it, so you can sign in there. Bubble Bar never sees your password."),
        }, acts)
    };
    let mut rows = vec![];
    for (n, l) in pair(read) {
        if shown(l, r.read_at, t) != Shown::Unknown && let Some(a) = l.and_then(|l| l.resets_at) { rows.push(if n == "5-hour" { ("5-hour limit resets in".to_string(), span(a - t)) } else { (format!("{n} limit resets"), when(a, t)) }) }
    }
    if rows.is_empty() { return say("The limits have started again since the last reading, so it no longer applies.".into(), acts) }
    rows.push(("Last read".into(), if t - r.read_at < 60 { "just now".into() } else if t - r.read_at < 86400 { format!("{} ago", span(t - r.read_at)) } else { when(r.read_at, t) }));
    Side { head, rows, note: None, acts }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_estimate_is_called_one() {
        let now = 1_798_800_000;
        let say = |pace, zero, read| foretell(&Course { from: now - 7200, to: now + 10800, line: vec![(now - 7000, 10.0), (now, 40.0)], zero, pace }, now - read, now);
        assert!(say(Pace::Out(now + 7200), true, 0).starts_with("At this pace it runs out") && say(Pace::Out(now + 7200), true, 0).contains("1 h before"));
        assert!(say(Pace::Lasts(85.4), true, 0).starts_with("At this pace it reaches 85%"));
        assert!(say(Pace::Lasts(40.2), true, 0).starts_with("Hardly rising"));
        assert!(say(Pace::Unknown, true, 3600).starts_with("Read 1 h ago"));
        assert!(say(Pace::Unknown, true, 10).contains("needs a few more readings"));
        assert!(say(Pace::Unknown, false, 10).contains("not known"));
    }
    #[test]
    fn times_along_the_chart() {
        let t = 1_798_800_000;
        for (len, step, n) in [(5 * 3600, 1, 4..=6), (86400, 4, 5..=7), (7 * 86400, 24, 6..=8), (30 * 86400, 120, 5..=7), (600, 1, 0..=1)] {
            let m = marks(t + 77, t + 77 + len, step);
            assert!(n.contains(&m.len()), "{step}: {m:?}");
            assert!(m.iter().all(|(a, s)| *a > t && *a <= t + 77 + len && !s.is_empty()) && m.windows(2).all(|w| w[1].0 - w[0].0 == step * 3600 && w[0].1 != w[1].1), "{m:?}");
        }
        println!("{:?}", marks(t, t + 5 * 3600, 1));
    }
}
