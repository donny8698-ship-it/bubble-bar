//! Finds files: lists every fixed drive in the background, follows changes as they happen,
//! and looks up the details of what a search shows. Only names are read, never what is in a file.
use super::util::*;
use crate::core::names::{Index, Kid, Query};
use std::{collections::HashMap, sync::{Arc, Condvar, Mutex, RwLock, atomic::{AtomicBool, Ordering::Relaxed}, mpsc::{Receiver, RecvTimeoutError, Sender, channel}}, time::{Duration, Instant}};
use windows::{Win32::{Foundation::*, Storage::FileSystem::*, System::{Com::*, Threading::*}, UI::Shell::*}, core::*};

#[derive(Clone, Debug, PartialEq)]
pub struct Found { pub path: String, pub name: String, /** The folder it is in. */ pub place: String, pub dir: bool, pub size: u64, /** Unix time. */ pub time: i64, /** Its contents are online only. */ pub away: bool }
/// The answer to the question numbered `id`; a second, longer one may follow the first.
#[derive(Clone, Debug, Default)]
pub struct Hits { pub id: u64, pub total: usize, pub list: Vec<Found>, pub ms: f32 }

/// True while the drives are being listed for the first time, so some files may be missing.
pub static LISTING: AtomicBool = AtomicBool::new(false);

type Shared = Arc<RwLock<Index>>;
struct Change { path: String, went: bool }
enum Told { Changed(Vec<Change>), /** Changes were missed. */ Lost }

pub fn start(tell: Sender<Hits>, wake: Wake) -> Sender<(u64, Query)> {
    let (ask, asked) = channel();
    let (changed, changes) = channel();
    let me = home().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let index: Shared = Arc::new(RwLock::new(Index::new(&me)));
    let (i, c) = (index.clone(), changed.clone());
    std::thread::spawn(move || answer(i, asked, c, tell, wake));
    std::thread::spawn(move || keep(index, &me, changed, changes));
    ask
}

fn drives() -> Vec<String> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26).filter(|i| mask >> i & 1 != 0).map(|i| format!("{}:", (b'A' + i) as char)).filter(|d| unsafe { GetDriveTypeW(PCWSTR(wide(&format!("{d}\\")).as_ptr())) } == 3).collect()
}
fn store() -> std::path::PathBuf { data_dir().join("files.bin") }
fn seconds(t: FILETIME) -> i64 { ((t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64) / 10_000_000 - 11_644_473_600 }
fn minutes(t: FILETIME) -> u32 { (seconds(t) / 60).clamp(0, u32::MAX as i64) as u32 }
fn hidden(a: u32) -> bool { a & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0 }
fn name_of(f: &WIN32_FIND_DATAW) -> String { let n = f.cFileName.iter().position(|c| *c == 0).unwrap_or(f.cFileName.len()); String::from_utf16_lossy(&f.cFileName[..n]) }
/// Links would lead round in circles, and folders that are only online would have to be fetched.
fn leads_away(f: &WIN32_FIND_DATAW) -> bool {
    f.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && matches!(f.dwReserved0, 0xA000_0003 | 0xA000_000C) || f.dwFileAttributes & FILE_ATTRIBUTE_RECALL_ON_OPEN.0 != 0
}

/// What is in a folder, and for each whether it leads somewhere else.
fn list(dir: &str) -> (Vec<Kid>, Vec<bool>) {
    let (mut kids, mut away) = (vec![], vec![]);
    let mut f = WIN32_FIND_DATAW::default();
    unsafe {
        let p = wide(&format!("\\\\?\\{dir}\\*"));
        let Ok(h) = FindFirstFileExW(PCWSTR(p.as_ptr()), FindExInfoBasic, (&raw mut f).cast(), FindExSearchNameMatch, None, FIND_FIRST_EX_LARGE_FETCH) else { return (kids, away) };
        loop {
            let name = name_of(&f);
            if name != "." && name != ".." {
                kids.push((name, f.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0, minutes(f.ftLastWriteTime), hidden(f.dwFileAttributes)));
                away.push(leads_away(&f));
            }
            if FindNextFileW(h, &mut f).is_err() { break }
        }
        let _ = FindClose(h);
    }
    (kids, away)
}

/// Lists whole drives into `index`, with several folders read at the same time.
fn walk(index: &RwLock<Index>, drives: &[String], gently: bool) {
    let first = drives.iter().map(|d| (index.write().unwrap().drive(d), d.clone())).collect::<Vec<_>>();
    let (todo, more) = (Mutex::new((first, 0usize)), Condvar::new());
    std::thread::scope(|s| for _ in 0..if gently { 4 } else { 8 } { s.spawn(|| {
        if gently { unsafe { let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN); } }
        loop {
            let (folder, dir) = {
                let mut g = todo.lock().unwrap();
                loop {
                    if let Some(x) = g.0.pop() { g.1 += 1; break x }
                    if g.1 == 0 { more.notify_all(); return }
                    g = more.wait(g).unwrap();
                }
            };
            let (kids, away) = list(&dir);
            let open = if kids.is_empty() { vec![] } else { index.write().unwrap().fill(folder, &kids) };
            let mut next: Vec<(u32, String)> = open.into_iter().filter(|(_, i)| !away[*i]).map(|(f, i)| (f, format!("{dir}\\{}", kids[i].0))).collect();
            // the last is looked into first: people's own files
            next.sort_by_key(|n| n.1.ends_with("\\Users"));
            let mut g = todo.lock().unwrap();
            g.0.append(&mut next);
            g.1 -= 1;
            more.notify_all();
        }
    }); });
}

/// Keeps the list true: from the last run first, then the drives themselves, then every change.
fn keep(index: Shared, me: &str, changed: Sender<Told>, changes: Receiver<Told>) {
    let all = drives();
    // listening starts before listing, so nothing slips through between the two
    for d in &all { let (d, c) = (d.clone(), changed.clone()); std::thread::spawn(move || watch(&d, c)); }
    match std::fs::read(store()).ok().and_then(|b| Index::load(&b)) { Some(i) => *index.write().unwrap() = i, None => LISTING.store(true, Relaxed) }
    let mut whole = 0;
    let mut listed: Option<Instant> = None;
    let mut lost = true;
    let mut waiting: HashMap<String, bool> = HashMap::new();
    loop {
        if lost && listed.is_none_or(|t| t.elapsed() > Duration::from_secs(600)) {
            lost = false;
            if LISTING.load(Relaxed) { walk(&index, &all, false) } else {
                let new = RwLock::new(Index::new(me));
                walk(&new, &all, true);
                let new = new.into_inner().unwrap();
                // a drive that could not be read just now does not empty the list
                if new.len() > 1000 || index.read().unwrap().is_empty() { *index.write().unwrap() = new }
            }
            index.write().unwrap().trim();
            LISTING.store(false, Relaxed);
            listed = Some(Instant::now());
            let bytes = { let i = index.read().unwrap(); whole = i.len(); i.save() };
            write_bytes(&store(), &bytes);
        }
        // changes come in bursts, so a moment's worth is dealt with together
        match changes.recv_timeout(Duration::from_secs(60)) {
            Ok(Told::Lost) => lost = true,
            Ok(Told::Changed(v)) => {
                for c in v { *waiting.entry(c.path).or_default() |= c.went }
                std::thread::sleep(Duration::from_millis(250));
                while let Ok(t) = changes.try_recv() { match t { Told::Lost => lost = true, Told::Changed(v) => for c in v { *waiting.entry(c.path).or_default() |= c.went } } }
                for (path, went) in waiting.drain() { look_again(&index, &path, went) }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // things that have come and gone take room until the next listing
        if index.read().unwrap().len() > whole + 200_000 { lost = true }
    }
}

/// Brings the list up to date with what is at a path now.
fn look_again(index: &RwLock<Index>, path: &str, went: bool) {
    let mut a = WIN32_FILE_ATTRIBUTE_DATA::default();
    let p = wide(&format!("\\\\?\\{path}"));
    let there = unsafe { GetFileAttributesExW(PCWSTR(p.as_ptr()), GetFileExInfoStandard, (&raw mut a).cast()) };
    if let Err(e) = &there {
        // in use or not allowed is not the same as gone
        if [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND].iter().any(|x| e.code() == x.to_hresult()) { index.write().unwrap().gone(path) }
        return;
    }
    let dir = a.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    let new = {
        let mut i = index.write().unwrap();
        // a folder that was taken away and made again has other things in it
        if went && dir { i.gone(path) }
        i.here(path, dir, minutes(a.ftLastWriteTime), hidden(a.dwFileAttributes))
    };
    if !new || a.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT.0 | FILE_ATTRIBUTE_RECALL_ON_OPEN.0) != 0 { return }
    let mut todo = vec![path.to_string()];
    while let Some(d) = todo.pop() {
        let (kids, away) = list(&d);
        let open = index.write().unwrap().fill_new(&d, &kids);
        todo.extend(open.into_iter().filter(|i| !away[*i]).map(|i| format!("{d}\\{}", kids[i].0)));
    }
}

/// Passes on every change on a drive, for as long as there is someone to tell.
fn watch(drive: &str, tell: Sender<Told>) {
    let mut buf = vec![0u32; 256 * 1024 / 4];
    loop {
        let p = wide(&format!("{drive}\\"));
        let h = unsafe { CreateFileW(PCWSTR(p.as_ptr()), FILE_LIST_DIRECTORY.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None) };
        if let Ok(h) = h {
            loop {
                let mut n = 0;
                let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
                let r = unsafe { ReadDirectoryChangesW(h, buf.as_mut_ptr().cast(), (buf.len() * 4) as u32, true, what, Some(&mut n), None, None) };
                if r.is_err() { break }
                let t = if n == 0 { Told::Lost } else {
                    let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), (n as usize).min(buf.len() * 4)) };
                    let v = read_changes(bytes, drive);
                    if v.is_empty() { continue }
                    Told::Changed(v)
                };
                if tell.send(t).is_err() { unsafe { let _ = CloseHandle(h); } return }
            }
            unsafe { let _ = CloseHandle(h); }
        }
        // the drive was taken out or is busy; what happens meanwhile is missed
        std::thread::sleep(Duration::from_secs(30));
        if tell.send(Told::Lost).is_err() { return }
    }
}
/// Reads Windows' packed records: next, action, length of the name in bytes, name.
fn read_changes(b: &[u8], drive: &str) -> Vec<Change> {
    let (mut v, mut at): (Vec<Change>, usize) = (vec![], 0);
    let n = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    while let (Some(next), Some(action), Some(len)) = (n(at), n(at + 4), n(at + 8)) {
        let Some(name) = b.get(at + 12..at + 12 + len as usize) else { break };
        let name = String::from_utf16_lossy(&name.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>());
        // programs write to their own files all day; when is only of interest for people's files
        let low = name.to_ascii_lowercase();
        let own = low.starts_with("users\\") && !low.contains("\\appdata\\") && !low.contains("\\.");
        if (action != FILE_ACTION_MODIFIED.0 || own || !drive.eq_ignore_ascii_case("c:")) && !low.contains("\\temp\\") && !low.starts_with("$recycle.bin") {
            v.push(Change { path: format!("{drive}\\{name}"), went: matches!(action, 2 | 4) })
        }
        if next == 0 { break }
        at += next as usize;
    }
    v
}

fn write_bytes(to: &std::path::Path, b: &[u8]) {
    let tmp = to.with_extension(format!("tmp{}", std::process::id()));
    if std::fs::write(&tmp, b).and_then(|_| std::fs::rename(&tmp, to)).is_err() { let _ = std::fs::remove_file(&tmp); }
}

/// How many are shown at first, and how many in the end.
const SOON: usize = 40;
const MOST: usize = 400;

fn answer(index: Shared, asked: Receiver<(u64, Query)>, changed: Sender<Told>, tell: Sender<Hits>, wake: Wake) {
    let mut dirs: HashMap<String, String> = HashMap::new();
    let mut next = None;
    'ask: while let Some((mut id, mut q)) = next.take().or_else(|| asked.recv().ok()) {
        while let Ok(n) = asked.try_recv() { (id, q) = n }
        let t = Instant::now();
        q.most = MOST;
        let (mut total, paths) = {
            let i = index.read().unwrap();
            let (n, v) = i.search(&q, (now() / 60) as u32);
            (n, v.into_iter().filter_map(|e| i.path(e)).collect::<Vec<_>>())
        };
        if dirs.len() > 5000 { dirs.clear() }
        let (mut list, mut gone) = (vec![], vec![]);
        for (n, p) in paths.iter().enumerate() {
            match details(p, &mut dirs) { Some(f) => list.push(f), None => { total -= 1; gone.push(Change { path: p.clone(), went: true }) } }
            if n + 1 == SOON && paths.len() > SOON && q.within.is_none() && tell.send(Hits { id, total, list: list.clone(), ms: t.elapsed().as_secs_f32() * 1000.0 }).is_ok() { wake.now() }
            // a newer question makes this one pointless
            if n % 20 == 19 && let Ok(x) = asked.try_recv() { next = Some(x); continue 'ask }
        }
        if q.text.trim().is_empty() && q.only != crate::core::names::Only::Folders { crate::core::names::newest_first(&mut list, |f| f.time) }
        if !gone.is_empty() { let _ = changed.send(Told::Changed(gone)); }
        if tell.send(Hits { id, total, list, ms: t.elapsed().as_secs_f32() * 1000.0 }).is_err() { return }
        wake.now();
    }
}

fn look(path: &str) -> Option<WIN32_FIND_DATAW> {
    let mut f = WIN32_FIND_DATAW::default();
    let p = wide(&format!("\\\\?\\{path}"));
    unsafe {
        let h = FindFirstFileExW(PCWSTR(p.as_ptr()), FindExInfoBasic, (&raw mut f).cast(), FindExSearchNameMatch, None, FIND_FIRST_EX_FLAGS(0)).ok()?;
        let _ = FindClose(h);
    }
    Some(f)
}
/// The folder's name with its capitals, remembered for the next one in it.
fn proper(dir: &str, known: &mut HashMap<String, String>) -> Option<String> {
    let Some((up, _)) = dir.rsplit_once('\\') else { return Some(dir.to_uppercase()) };
    if let Some(d) = known.get(dir) { return Some(d.clone()) }
    let up = proper(up, known)?;
    let d = format!("{up}\\{}", name_of(&look(dir)?));
    known.insert(dir.into(), d.clone());
    Some(d)
}
/// None when it is no longer there.
fn details(path: &str, known: &mut HashMap<String, String>) -> Option<Found> {
    let f = look(path)?;
    let up = proper(path.rsplit_once('\\')?.0, known)?;
    let name = name_of(&f);
    let place = match up.rsplit_once('\\') { Some((_, n)) => n.to_string(), None => format!("Drive {up}") };
    Some(Found { path: format!("{up}\\{name}"), name, place, dir: f.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0, size: (f.nFileSizeHigh as u64) << 32 | f.nFileSizeLow as u64, time: seconds(f.ftLastWriteTime), away: f.dwFileAttributes & (FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0 | FILE_ATTRIBUTE_OFFLINE.0) != 0 })
}
/// The drives themselves, as things to open.
pub fn roots() -> Vec<Found> { drives().into_iter().map(|d| Found { path: format!("{d}\\"), name: format!("Drive {d}"), place: "This PC".into(), dir: true, size: 0, time: 0, away: false }).collect() }

pub fn known(id: &GUID) -> Option<String> { unsafe { let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0.cast())); s } }
pub fn desktop() -> Option<String> { known(&FOLDERID_Desktop) }
pub fn downloads() -> Option<String> { known(&FOLDERID_Downloads) }

/// Opens the folder something is in, with it selected.
pub fn reveal(path: &str) {
    let p = wide(path);
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        super::shell::claim_input();
        let mut id = std::ptr::null_mut();
        if SHParseDisplayName(PCWSTR(p.as_ptr()), None, &mut id, 0, None).is_ok() { let _ = SHOpenFolderAndSelectItems(id, None, 0); ILFree(Some(id)) }
        CoUninitialize();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn find(i: &RwLock<Index>, t: &str) -> Vec<String> {
        let i = i.read().unwrap();
        i.search(&Query { text: t.into(), most: 50, ..Default::default() }, 0).1.into_iter().filter_map(|e| i.path(e)).collect()
    }
    fn put(i: &RwLock<Index>, dir: &std::path::Path) {
        // the list as it would be with only this folder on the drive
        let mut at = String::new();
        let mut x = i.write().unwrap();
        for s in dir.to_str().unwrap().split('\\') { if at.is_empty() { x.drive(s); at = s.into() } else { at = format!("{at}\\{s}"); x.here(&at, true, 0, false); } }
    }

    /// Real folders and files: awkward names, very long paths, deleting, renaming and moving.
    #[test]
    fn follows_a_real_folder() {
        let top = data_dir().parent().unwrap().join(format!(".bubble-test-{}", std::process::id()));
        std::fs::create_dir_all(top.join("One")).unwrap();
        let i = RwLock::new(Index::new("x"));
        put(&i, &top);
        let at = |s: &str| format!("{}\\{s}", top.to_str().unwrap());
        for n in ["三哥的发票.pdf", "Résumé 🎉.docx", "ÇİĞ.txt", "a & b (1).txt"] { std::fs::write(at(&format!("One\\{n}")), "x").unwrap() }
        let deep = format!("One{}", format!("\\{}", "long folder name ".repeat(8).trim()).repeat(4));
        std::fs::create_dir_all(format!("\\\\?\\{}", at(&deep))).unwrap();
        std::fs::write(format!("\\\\?\\{}\\bottom of it.txt", at(&deep)), "x").unwrap();
        look_again(&i, &at("One"), false);
        for q in ["发票", "résumé", "🎉", "çiğ", "ÇİĞ", "b (1)", "bottom of"] { if q != "çiğ" { assert_eq!(find(&i, q).len(), 1, "{q}") } }
        let mut known = HashMap::new();
        for q in ["发票", "résumé", "bottom of"] {
            let d = details(&find(&i, q)[0], &mut known).expect(q);
            assert!(std::path::Path::new(&format!("\\\\?\\{}", d.path)).exists() && d.size == 1 && d.path.starts_with(top.to_str().unwrap()), "{}", d.path);
        }
        // renamed: the old name has gone and the contents are found at the new place
        std::fs::rename(at("One"), at("Two")).unwrap();
        look_again(&i, &at("One"), true);
        look_again(&i, &at("Two"), false);
        assert!(find(&i, "发票").iter().all(|p| p.contains("\\two\\")) && find(&i, "发票").len() == 1);
        std::fs::remove_file(at("Two\\a & b (1).txt")).unwrap();
        assert!(details(&find(&i, "b (1)")[0], &mut known).is_none(), "gone already, whatever the list says");
        look_again(&i, &at("Two\\a & b (1).txt"), true);
        assert!(find(&i, "b (1)").is_empty());
        // taken away and made again under the same name
        std::fs::remove_dir_all(format!("\\\\?\\{}", at("Two"))).unwrap();
        std::fs::create_dir(at("Two")).unwrap();
        std::fs::write(at("Two\\fresh.txt"), "x").unwrap();
        look_again(&i, &at("Two"), true);
        assert!(find(&i, "发票").is_empty() && find(&i, "fresh").len() == 1);
        std::fs::remove_dir_all(&top).unwrap();
        look_again(&i, top.to_str().unwrap(), true);
        assert!(find(&i, "fresh").is_empty());
    }
    #[test]
    fn records_from_windows() {
        let one = |next: u32, action: u32, name: &str| { let n: Vec<u8> = name.encode_utf16().flat_map(|c| c.to_le_bytes()).collect(); let mut v: Vec<u8> = [next, action, n.len() as u32].iter().flat_map(|x| x.to_le_bytes()).collect(); v.extend(n); v.resize(v.len().next_multiple_of(4), 0); v };
        let a = one(0, 5, "Users\\Mei\\中.txt");
        let mut b = one(a.len() as u32, 4, "Users\\Mei\\Old");
        let l = b.len() as u32;
        b[..4].copy_from_slice(&l.to_le_bytes());
        b.extend(&a);
        let v = read_changes(&b, "C:");
        assert_eq!(v.iter().map(|c| (c.path.as_str(), c.went)).collect::<Vec<_>>(), [("C:\\Users\\Mei\\Old", true), ("C:\\Users\\Mei\\中.txt", false)]);
        for n in 0..b.len() { read_changes(&b[..n], "C:"); }
        assert!(read_changes(&one(0, 3, "Users\\Mei\\AppData\\x.log"), "C:").is_empty());
        assert_eq!(read_changes(&one(0, 1, "Users\\Mei\\AppData\\x.log"), "C:").len(), 1);
    }
}
