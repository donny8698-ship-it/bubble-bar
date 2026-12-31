//! Connects the usage figures to each AI company's own program on this PC, which is where people sign in.
//! Bubble Bar never sees a password or a sign-in: it asks Codex and Claude Code for the limits, and lets
//! Claude Code and Antigravity hand theirs to `bubble-tide` as a status line, the way each of them documents.
use super::{tidefiles, util::*};
use crate::core::tide::{self, Provider, Reading};
use serde_json::{Value, json};
use std::{io::{BufRead, BufReader, Write}, os::windows::process::CommandExt, path::{Path, PathBuf}, process::{Child, ChildStdout, Command, Stdio}, sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel}, time::{Duration, Instant}};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Link {
    /// The company's program is not on this PC.
    Missing,
    #[default]
    Off,
    /// Signing in, in the browser.
    Busy,
    On,
    /// It has a status line from somewhere else, which is left alone.
    Taken,
    Failed(&'static str),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask { Connect(Provider), Disconnect(Provider), /** The figures are being looked at. */ Look }

const NO_WINDOW: u32 = 0x0800_0000;
const NEW_CONSOLE: u32 = 0x10;
/// Behind everything else the PC is doing.
const QUIET: u32 = 0x4000;
/// How often figures are asked for, and how old they may be when someone looks.
const EVERY: Duration = Duration::from_secs(300);
const RECENT: Duration = Duration::from_secs(60);

/// Where people get the program.
pub fn page(p: Provider) -> &'static str { ["https://code.claude.com/docs/en/setup", "https://chatgpt.com/codex", "https://antigravity.google/docs/install/"][p as usize] }
/// What the program is called.
pub fn program(p: Provider) -> &'static str { ["Claude Code", "Codex", "Antigravity"][p as usize] }

fn find(p: Provider) -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
    let (name, usual) = match p {
        Provider::Claude => ("claude", home().join(".local\\bin\\claude.exe")),
        Provider::ChatGpt => ("codex", local.join("Programs\\OpenAI\\Codex\\bin\\codex.exe")),
        Provider::Gemini => ("agy", local.join("agy\\bin\\agy.exe")),
    };
    if usual.is_file() { return Some(usual) }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).filter(|d| d.is_absolute()).flat_map(|d| [d.join(format!("{name}.exe")), d.join(format!("{name}.cmd"))]).find(|f| f.is_file())
}

/// The settings of the two programs that have a status line.
fn settings(p: Provider) -> PathBuf { home().join(if p == Provider::Claude { ".claude\\settings.json" } else { ".gemini\\antigravity-cli\\settings.json" }) }
fn marker() -> PathBuf { data_dir().join("tide").join("chatgpt.on") }

fn here() -> PathBuf { std::env::current_exe().unwrap_or_default().parent().map(PathBuf::from).unwrap_or_default() }
/// `dir` is where Bubble Bar's programs are.
fn status_line(p: Provider, dir: &Path) -> Value {
    let path = plain_path(&dir.join("bubble-tide.exe").to_string_lossy());
    let quoted = |p: String| if p.contains(' ') { format!("\"{p}\"") } else { p };
    // Claude Code hands the command to a Unix-like shell, Antigravity to Windows' own
    if p == Provider::Claude { json!({"type": "command", "command": quoted(path.replace('\\', "/"))}) } else { json!({"type": "command", "command": quoted(path), "stack_with_default": true}) }
}
/// Without spaces, so that no shell needs quotes round it.
fn plain_path(p: &str) -> String {
    if !p.contains(' ') { return p.into() }
    let (w, mut b) = (wide(p), [0u16; 1024]);
    let n = unsafe { windows::Win32::Storage::FileSystem::GetShortPathNameW(windows::core::PCWSTR(w.as_ptr()), Some(&mut b)) } as usize;
    if n == 0 || n >= b.len() { p.into() } else { String::from_utf16_lossy(&b[..n]) }
}
fn command_of(v: &Value) -> Option<&str> { v.get("command").and_then(Value::as_str) }

/// The status line in a program's settings.
fn current(p: Provider) -> Option<Value> {
    let v: Value = serde_json::from_str(std::fs::read_to_string(settings(p)).ok()?.trim_start_matches('\u{feff}')).ok()?;
    v.get("statusLine").filter(|l| !l.is_null()).cloned()
}
pub fn state(p: Provider) -> Link {
    if find(p).is_none() { return Link::Missing }
    if p == Provider::ChatGpt { return if marker().exists() { Link::On } else { Link::Off } }
    match current(p) {
        None => Link::Off,
        Some(l) if command_of(&l) == command_of(&status_line(p, &here())) => Link::On,
        // ours, from a folder Bubble Bar has since left
        Some(l) if command_of(&l).is_some_and(|c| c.contains("bubble-tide")) => Link::Off,
        Some(_) => Link::Taken,
    }
}

/// Sets or removes the status line in a settings file, and nothing else: every other character stays as it is.
fn edit(text: &str, line: Option<&Value>) -> Option<String> {
    let body = text.trim_start_matches('\u{feff}');
    let body = if body.trim().is_empty() { "{}" } else { body };
    let mut want: Value = serde_json::from_str(body).ok()?;
    let had = want.as_object_mut()?.remove("statusLine").is_some();
    let mut out = body.to_string();
    if had { out = body.match_indices("\"statusLine\"").filter_map(|(i, k)| cut(body, i, k.len())).find(|s| serde_json::from_str::<Value>(s).is_ok_and(|v| v == want))? }
    if let Some(l) = line {
        let at = out.find('{')? + 1;
        let empty = want.as_object()?.is_empty();
        out.insert_str(at, &format!("\n  \"statusLine\": {l}{}", if empty { "\n" } else { "," }));
        want.as_object_mut()?.insert("statusLine".into(), l.clone());
    }
    // never write anything that does not say exactly what was meant
    (serde_json::from_str::<Value>(&out).ok()? == want).then_some(out)
}
/// The text without the key at `i`, its value and one comma.
fn cut(s: &str, i: usize, key: usize) -> Option<String> {
    let colon = i + key + s[i + key..].find(':')? + 1;
    let mut values = serde_json::Deserializer::from_str(&s[colon..]).into_iter::<Value>();
    values.next()?.ok()?;
    let end = colon + values.byte_offset();
    let (before, after) = (s[..i].trim_end(), &s[end..]);
    Some(match after.trim_start().strip_prefix(',') { Some(rest) => format!("{before}{rest}"), None => format!("{}{after}", before.strip_suffix(',').unwrap_or(before)) })
}
/// The line in a program's settings, when it is Bubble Bar's.
fn ours(p: Provider) -> bool { current(p).as_ref().and_then(command_of).is_some_and(|c| c.contains("bubble-tide")) }
/// After installing: status lines that were already ours point to the new folder.
pub fn follow(dir: &Path) { for p in [Provider::Claude, Provider::Gemini] { if ours(p) { let _ = put_line(p, Some(&status_line(p, dir))); } } }
/// Before removing: takes them out again.
pub fn leave() { for p in [Provider::Claude, Provider::Gemini] { if ours(p) { let _ = put_line(p, None); } } }
fn set_line(p: Provider, on: bool) -> Result<(), &'static str> { put_line(p, on.then(|| status_line(p, &here())).as_ref()) }
fn put_line(p: Provider, line: Option<&Value>) -> Result<(), &'static str> {
    const NO: &str = "Its settings file could not be changed, so it was left as it was.";
    let f = settings(p);
    let old = match std::fs::read_to_string(&f) { Ok(t) => t, Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(), Err(_) => return Err(NO) };
    let new = edit(&old, line).ok_or(NO)?;
    if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
    write_whole(&std::fs::canonicalize(&f).unwrap_or(f), &new).map_err(|_| NO)
}

#[derive(Debug, PartialEq)]
enum Trouble { SignedOut, NoLimits, Failed }
/// What a program says, line by line as it comes.
fn lines(from: ChildStdout) -> Receiver<String> {
    let (tell, heard) = channel();
    std::thread::spawn(move || for l in BufReader::new(from).lines().map_while(Result::ok) { if tell.send(l).is_err() { break } });
    heard
}
/// Asks Codex for the limits, as its own documentation describes (`codex app-server`).
fn limits(codex: &Path) -> Result<Reading, Trouble> {
    let mut c = Command::new(codex).arg("app-server").current_dir(data_dir()).creation_flags(NO_WINDOW).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| Trouble::Failed)?;
    let r = talk(&mut c);
    // it ends by itself once nobody is talking to it; this makes sure
    end_all(&mut c);
    r
}
/// Ends what we started, with what that started in turn: one installed through npm is a script that runs another program.
fn end_all(c: &mut Child) {
    if matches!(c.try_wait(), Ok(None)) { let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &c.id().to_string()]).creation_flags(NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status(); }
    let _ = c.kill();
    let _ = c.wait();
}
fn talk(c: &mut Child) -> Result<Reading, Trouble> {
    let (mut to, from) = c.stdin.take().zip(c.stdout.take()).ok_or(Trouble::Failed)?;
    for m in [
        json!({"method": "initialize", "id": 0, "params": {"clientInfo": {"name": "bubble_bar", "title": "Bubble Bar", "version": env!("CARGO_PKG_VERSION")}}}),
        json!({"method": "initialized", "params": {}}),
        json!({"method": "account/read", "id": 1, "params": {"refreshToken": false}}),
        json!({"method": "account/rateLimits/read", "id": 2}),
    ] { writeln!(to, "{m}").map_err(|_| Trouble::Failed)? }
    let heard = lines(from);
    let end = Instant::now() + Duration::from_secs(25);
    let (mut who, mut got) = (None, None);
    while who.is_none() || got.is_none() {
        let Ok(l) = heard.recv_timeout(end.saturating_duration_since(Instant::now())) else { return Err(Trouble::Failed) };
        let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
        match v.get("id").and_then(Value::as_i64) {
            Some(1) => {
                let kind = v.pointer("/result/account/type").and_then(Value::as_str).unwrap_or("").to_string();
                if kind.is_empty() { return Err(if v.get("result").is_some() { Trouble::SignedOut } else { Trouble::Failed }) }
                who = Some(kind);
            }
            Some(2) => got = Some(v),
            _ => {}
        }
    }
    // a key for programmers has no plan and so no limits
    if who.as_deref() != Some("chatgpt") { return Err(Trouble::NoLimits) }
    let v = got.unwrap_or_default();
    match v.get("result") { Some(r) => tide::parse_codex_limits(r, now()).ok_or(Trouble::NoLimits), None => Err(Trouble::Failed) }
}

/// Runs Claude Code on the side for the first line `read` can use, and ends it when it takes too long.
fn ask_claude<T>(exe: &Path, args: &[&str], within: Duration, read: impl Fn(&str) -> Option<T>) -> Option<T> {
    let mut c = Command::new(exe).args(args).env("DISABLE_AUTOUPDATER", "1").current_dir(data_dir()).creation_flags(NO_WINDOW | QUIET).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let heard = lines(c.stdout.take()?);
    let end = Instant::now() + within;
    let mut got = None;
    // until it has finished by itself
    while let Ok(l) = heard.recv_timeout(end.saturating_duration_since(Instant::now())) { got = got.or_else(|| read(&l)) }
    end_all(&mut c);
    got
}
/// Claude Code's status line stays silent in the desktop app, so once connected its `/usage` is asked for as well.
/// Claude Code answers that itself: no model is used and nothing is counted.
fn claude_limits(exe: &Path) -> Option<Reading> {
    ask_claude(exe, &["-p", "/usage", "--output-format", "stream-json", "--verbose", "--no-session-persistence", "--setting-sources", "", "--strict-mcp-config", "--tools", ""], Duration::from_secs(45), |l| tide::parse_claude_report(l, now()))
}
/// Older versions have no such report, and might take the word for a question to Claude.
fn reports(version: &str) -> bool {
    let mut n = version.split(|c: char| !c.is_ascii_digit()).map_while(|x| x.parse::<u32>().ok());
    (n.next(), n.next(), n.next()) >= (Some(2), Some(1), Some(273))
}
/// None when it does not say which version it is.
fn can_report(exe: &Path, within: Duration) -> Option<bool> { ask_claude(exe, &["--version"], within, |l| (!l.trim().is_empty()).then(|| reports(l))) }
/// Keeps Claude's figures recent for as long as it is connected. `look` hears when someone looks at them.
fn watch_claude(look: Receiver<()>) {
    let mut tried: Option<Instant> = None;
    let mut able: Option<(Option<std::time::SystemTime>, bool)> = None;
    let mut most = EVERY;
    loop {
        // whatever the status line says meanwhile: it can be repeating old figures
        if state(Provider::Claude) == Link::On && tried.is_none_or(|t| t.elapsed() >= most) && let Some(exe) = find(Provider::Claude) {
            tried = Some(Instant::now());
            // asked again only when the program has been updated
            let made = exe.metadata().and_then(|m| m.modified()).ok();
            if able.is_none_or(|a| a.0 != made) { able = can_report(&exe, Duration::from_secs(20)).map(|b| (made, b)) }
            // someone may have disconnected meanwhile
            if able.is_some_and(|a| a.1) && let Some(r) = claude_limits(&exe) && state(Provider::Claude) == Link::On { let _ = tidefiles::write(Provider::Claude, &r); }
        }
        most = match look.recv_timeout(Duration::from_secs(60)) { Ok(()) => RECENT, Err(RecvTimeoutError::Timeout) => EVERY, Err(_) => return };
    }
}

pub fn start(tell: Sender<[Link; 3]>, wake: Wake) -> Sender<Ask> {
    let (ask, asked) = channel();
    let (poke, look) = channel();
    std::thread::spawn(move || watch_claude(look));
    std::thread::spawn(move || run(asked, poke, |l| { let ok = tell.send(l).is_ok(); wake.now(); ok }));
    ask
}
fn run(asked: Receiver<Ask>, poke: Sender<()>, say: impl Fn([Link; 3]) -> bool) {
    let mut links = Provider::ALL.map(state);
    let mut read: Option<Instant> = None;
    loop {
        if links[1] == Link::On && read.is_none_or(|t| t.elapsed() >= EVERY) { read = Some(Instant::now()); links[1] = fresh() }
        if !say(links.clone()) { return }
        let ask = match asked.recv_timeout(if links[1] == Link::On { EVERY } else { Duration::from_secs(3600) }) { Ok(a) => a, Err(RecvTimeoutError::Timeout) => continue, Err(_) => return };
        if matches!(ask, Ask::Look | Ask::Connect(Provider::Claude)) { let _ = poke.send(()); }
        match ask {
            Ask::Look => {
                for p in [Provider::Claude, Provider::Gemini] { let s = state(p); if s != Link::Off || !matches!(links[p as usize], Link::Failed(_)) { links[p as usize] = s } }
                if matches!(links[1], Link::Off | Link::Missing) { links[1] = state(Provider::ChatGpt) }
                if links[1] == Link::On && read.is_none_or(|t| t.elapsed() >= RECENT) { read = None }
            }
            Ask::Disconnect(Provider::ChatGpt) => {
                for f in [marker(), tidefiles::saved(Provider::ChatGpt)] { let _ = std::fs::remove_file(f); }
                links[1] = state(Provider::ChatGpt);
            }
            Ask::Connect(Provider::ChatGpt) => {
                let Some(exe) = find(Provider::ChatGpt) else { links[1] = Link::Missing; continue };
                links[1] = Link::Busy;
                if !say(links.clone()) { return }
                links[1] = match limits(&exe) {
                    Err(Trouble::SignedOut) => match sign_in(&exe, &asked, |a| { line(a, &mut links); say(links.clone()); }) { Some(true) => keep(limits(&exe)), Some(false) => Link::Failed("Signing in did not finish. You can try again."), None => Link::Off },
                    r => keep(r),
                };
                read = Some(Instant::now());
            }
            a => line(a, &mut links),
        }
    }
}
/// The two with a status line.
fn line(a: Ask, links: &mut [Link; 3]) {
    match a {
        Ask::Connect(p) => links[p as usize] = match find(p) {
            None => Link::Missing,
            Some(_) if state(p) == Link::Taken => Link::Taken,
            Some(exe) => match if state(p) == Link::On { Ok(()) } else { set_line(p, true) } { Ok(()) => { open(&exe); Link::On } Err(e) => Link::Failed(e) },
        },
        Ask::Disconnect(p) => {
            links[p as usize] = match set_line(p, false) { Ok(()) => state(p), Err(e) => Link::Failed(e) };
            if links[p as usize] == Link::Off { let _ = std::fs::remove_file(tidefiles::saved(p)); }
        }
        Ask::Look => {}
    }
}
/// The program itself in a terminal of its own; it asks people to sign in when they have not.
fn open(exe: &Path) { let _ = Command::new(exe).current_dir(home()).creation_flags(NEW_CONSOLE).spawn(); }

/// Codex's own sign-in: it opens the browser and waits there. None when given up on here. The others can be set up meanwhile.
fn sign_in(codex: &Path, asked: &Receiver<Ask>, mut other: impl FnMut(Ask)) -> Option<bool> {
    let Ok(mut c) = Command::new(codex).arg("login").current_dir(data_dir()).creation_flags(NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return Some(false) };
    let end = Instant::now() + Duration::from_secs(600);
    let r = loop {
        if let Ok(Some(s)) = c.try_wait() { return Some(s.success()) }
        if Instant::now() > end { break Some(false) }
        match asked.recv_timeout(Duration::from_millis(400)) { Ok(Ask::Disconnect(Provider::ChatGpt)) | Err(RecvTimeoutError::Disconnected) => break None, Ok(Ask::Connect(Provider::ChatGpt)) | Err(_) => {} Ok(a) => other(a) }
    };
    end_all(&mut c);
    r
}
fn keep(r: Result<Reading, Trouble>) -> Link {
    match r {
        Ok(r) => {
            let f = tidefiles::saved(Provider::ChatGpt);
            if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
            if write_whole(&f, &tide::save(&r)).is_ok() && write_whole(&marker(), "").is_ok() { Link::On } else { Link::Failed("The figures could not be saved.") }
        }
        Err(Trouble::SignedOut) => Link::Failed("You are not signed in to ChatGPT."),
        Err(Trouble::NoLimits) => Link::Failed("ChatGPT gave no limits for this account."),
        Err(Trouble::Failed) => Link::Failed("Codex did not answer. You can try again."),
    }
}
/// The figures again, for someone who has connected. Being offline for a while is not worth a word: the old ones dim by themselves.
fn fresh() -> Link {
    let Some(exe) = find(Provider::ChatGpt) else { return Link::Missing };
    match limits(&exe) { Err(Trouble::Failed) => Link::On, r => keep(r) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_status_line_changes() {
        let line = json!({"type": "command", "command": "C:/x/bubble-tide.exe"});
        for old in ["", "{}", "{ }", "\u{feff}{\"a\":1}", "{\r\n  \"zeta\": [1, 2],\r\n  \"env\": {\"statusLine\": \"no\"},\r\n  \"alpha\": \"三哥 \\\"statusLine\\\"\"\r\n}\r\n"] {
            let on = edit(old, Some(&line)).unwrap();
            let v: Value = serde_json::from_str(&on).unwrap();
            assert_eq!(v["statusLine"], line);
            let off = edit(&on, None).unwrap();
            let was: Value = serde_json::from_str(old.trim_start_matches('\u{feff}')).unwrap_or(json!({}));
            assert_eq!(serde_json::from_str::<Value>(&off).unwrap(), was, "{old}");
            // twice is the same as once
            assert_eq!(edit(&on, Some(&line)).unwrap().matches("bubble-tide").count(), 1);
        }
        let text = "{\n  \"b\": 1,\n  \"statusLine\": {\"command\": \"x\"},\n  \"a\": 2\n}\n";
        assert_eq!(edit(text, None).unwrap(), "{\n  \"b\": 1,\n  \"a\": 2\n}\n");
        assert_eq!(edit("{\"a\": 1, \"statusLine\": null}", None).unwrap(), "{\"a\": 1}");
        // order and spacing of the rest survive
        assert!(edit("{\"b\":1,  \"a\":2}", Some(&line)).unwrap().ends_with("\"b\":1,  \"a\":2}"));
        for bad in ["[]", "{", "{\"a\": 1,}", "// words\n{}"] { assert!(edit(bad, Some(&line)).is_none(), "{bad}") }
    }
    #[test]
    fn claude_is_asked_only_when_it_can_answer() {
        for ok in ["2.1.273 (Claude Code)", "2.1.358 (Claude Code)", "2.2.0", "3.0.1"] { assert!(reports(ok), "{ok}") }
        for no in ["2.1.272 (Claude Code)", "2.0.999", "1.9.900", "", "what?", "2.1"] { assert!(!reports(no), "{no}") }
        let report = r#"{"type":"assistant","usage_report":{"rate_limits":{"limits":[{"kind":"session","percent":93,"resets_at":null}]}}}"#;
        for (n, lines, want) in [("claude-ok", vec!["{\"type\":\"system\"}", "not json", report, "{\"type\":\"result\"}"], Some(93.0)), ("claude-out", vec!["{\"type\":\"result\"}"], None)] {
            let f = pretend(n, &lines);
            assert_eq!(claude_limits(&f).and_then(|r| r.short).map(|l| l.used), want, "{n}");
            assert_eq!(can_report(&f, Duration::from_secs(20)), Some(false));
            std::fs::remove_dir_all(f.parent().unwrap()).unwrap();
        }
        assert!(claude_limits(Path::new("C:\\none\\claude.exe")).is_none());
        // one that never answers is given up on
        let f = pretend("claude-stuck", &[]);
        std::fs::write(&f, "@ping -n 30 127.0.0.1 >nul\r\n").unwrap();
        let began = Instant::now();
        assert_eq!(can_report(&f, Duration::from_millis(500)), None);
        assert!(began.elapsed() < Duration::from_secs(15), "{:?}", began.elapsed());
        std::fs::remove_dir_all(f.parent().unwrap()).unwrap();
    }
    /// A stand-in for Codex, saying what it is given.
    fn pretend(name: &str, lines: &[&str]) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bubble-bar-codex-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("say.txt"), lines.join("\n") + "\n").unwrap();
        std::fs::write(d.join("codex.cmd"), "@type \"%~dp0say.txt\"\r\n").unwrap();
        d.join("codex.cmd")
    }
    #[test]
    fn what_codex_can_say() {
        let me = r#"{"id":1,"result":{"account":{"type":"chatgpt","email":null}}}"#;
        let full = r#"{"id":2,"result":{"rateLimits":{"limitId":"codex","primary":{"usedPercent":25,"windowDurationMins":300,"resetsAt":9},"secondary":{"usedPercent":4,"windowDurationMins":10080}}}}"#;
        for (n, lines, want) in [
            ("ok", vec!["{\"id\":0,\"result\":{}}", "not json", full, me], Ok((Some(25.0), Some(4.0)))),
            ("out", vec![r#"{"id":1,"result":{"account":null}}"#, r#"{"id":2,"error":{"code":1}}"#], Err(Trouble::SignedOut)),
            ("key", vec![r#"{"id":1,"result":{"account":{"type":"apiKey"}}}"#, r#"{"id":2,"error":{"code":1}}"#], Err(Trouble::NoLimits)),
            ("error", vec![me, r#"{"id":2,"error":{"code":1}}"#], Err(Trouble::Failed)),
            ("silent", vec![], Err(Trouble::Failed)),
        ] {
            let f = pretend(n, &lines);
            assert_eq!(limits(&f).map(|r| (r.short.map(|l| l.used), r.week.map(|l| l.used))), want, "{n}");
            std::fs::remove_dir_all(f.parent().unwrap()).unwrap();
        }
        assert_eq!(limits(Path::new("C:\\none\\codex.exe")), Err(Trouble::Failed));
    }
}
