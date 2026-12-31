//! Finds the newest usage reading for each AI app among files already on this PC.
use super::util::*;
use crate::core::tide::{self, Provider, Reading};
use std::{fs::File, io::{Read, Seek, SeekFrom}, path::{Path, PathBuf}, time::SystemTime};

pub fn saved(p: Provider) -> PathBuf { data_dir().join("tide").join(format!("{}.json", p.key())) }

pub fn write(p: Provider, r: &Reading) -> std::io::Result<()> {
    let f = saved(p);
    if let Some(d) = f.parent() { std::fs::create_dir_all(d)?; }
    write_whole(&f, &tide::save(r))
}
pub fn read(p: Provider) -> Option<Reading> {
    let own = std::fs::read_to_string(saved(p)).ok().and_then(|t| tide::load(&t));
    if p != Provider::ChatGpt { return own }
    let root = std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".codex")).join("sessions");
    codex(&root).into_iter().chain(own).max_by_key(|r| r.read_at)
}

/// The last reading in the most recently used session files.
pub fn codex(root: &Path) -> Option<Reading> {
    let mut files: Vec<(SystemTime, PathBuf)> = vec![];
    let mut todo = vec![(root.to_path_buf(), 0)];
    while let Some((d, depth)) = todo.pop() {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let Ok(t) = f.file_type() else { continue };
            if t.is_dir() { if depth < 4 { todo.push((f.path(), depth + 1)) } }
            else if f.file_name().to_string_lossy().ends_with(".jsonl") && let Ok(m) = f.metadata().and_then(|m| m.modified()) { files.push((m, f.path())) }
        }
    }
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.iter().take(6).filter_map(|f| last_line(&f.1)).max_by_key(|r| r.read_at)
}

/// Session files can be huge, so read backwards from the end.
fn last_line(p: &Path) -> Option<Reading> {
    const STEP: u64 = 256 * 1024;
    let mut f = File::open(p).ok()?;
    let len = f.metadata().ok()?.len();
    for tail in [STEP, STEP * 8, STEP * 32] {
        let from = len.saturating_sub(tail);
        f.seek(SeekFrom::Start(from)).ok()?;
        let mut b = vec![];
        (&mut f).take(tail).read_to_end(&mut b).ok()?;
        if let Some(r) = String::from_utf8_lossy(&b).lines().rev().find_map(tide::parse_codex_line) { return Some(r) }
        if from == 0 { break }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn newest_reading_wins_and_junk_is_skipped() {
        let d = std::env::temp_dir().join(format!("bubble-bar-tide-test-{}", std::process::id()));
        let deep = d.join("2026/12/19");
        std::fs::create_dir_all(&deep).unwrap();
        let line = |t: &str, u: u32| format!(r#"{{"timestamp":"{t}","payload":{{"rate_limits":{{"primary":{{"used_percent":{u},"window_minutes":300,"resets_at":1}}}}}}}}"#);
        std::fs::write(deep.join("a.jsonl"), format!("{}\n{}\n{{\"rate_limits\" broken", line("2026-12-19T01:00:00Z", 10), line("2026-12-19T02:00:00Z", 20))).unwrap();
        std::fs::write(deep.join("b.jsonl"), format!("{}\n{}", line("2026-12-19T03:00:00Z", 30), "x".repeat(700_000))).unwrap();
        std::fs::write(deep.join("c.txt"), line("2026-12-20T03:00:00Z", 99)).unwrap();
        assert_eq!(codex(&d).unwrap().short.unwrap().used, 30.0);
        assert!(codex(&d.join("missing")).is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
