//! Every file and folder name on the PC, packed so that all of them can be read through in a few milliseconds.
//!
//! Names are kept folded to small letters in one block, in the order they were added, each ending in a zero.
//! A folder's contents were added together, so finding a path means looking through one short run per step.
use std::{cmp::Reverse, collections::{BinaryHeap, HashMap}};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
#[repr(C)]
struct Entry { name: u32, /** The folder it is in. */ up: u32, /** Minutes since 1970; for a folder, its place in `folders`. */ time: u32, flags: u32 }
#[derive(Clone, Copy, Debug, PartialEq, Default)]
#[repr(C)]
struct Folder { entry: u32, first: u32, count: u32, zone: u32 }

const DIR: u32 = 1;
const HIDDEN: u32 = 2;
const GONE: u32 = 4;
const ZONE: u32 = 8; // from this bit up
const NONE: u32 = u32::MAX;

/// Where on the PC something is, which decides how likely it is to be what was meant.
pub mod zone {
    pub const OWN: u32 = 0;
    pub const OTHER: u32 = 1;
    pub const APP: u32 = 2;
    pub const WINDOWS: u32 = 3;
    /// Only passed through on the way to the others.
    pub const DRIVE: u32 = 4;
    pub const USERS: u32 = 5;
    pub const HOME: u32 = 6;
}
use zone::*;

/// Folders full of things made by tools, not by people.
const MADE: [&str; 11] = ["node_modules", "target", "build", "dist", "obj", "bin", "venv", "__pycache__", "vendor", "site-packages", "out"];

fn inside(zone: u32, name: &str, me: &str) -> u32 {
    let dot = name.starts_with('.') || name.starts_with('$');
    match zone {
        DRIVE => match name { "windows" => WINDOWS, "users" => USERS, "program files" | "program files (x86)" | "programdata" | "recovery" | "perflogs" => APP, _ if dot => APP, _ => OTHER },
        USERS => if name == me { HOME } else { OTHER },
        HOME | OWN => if dot || zone == HOME && name == "appdata" || MADE.contains(&name) { APP } else { OWN },
        OTHER => if dot || MADE.contains(&name) { APP } else { OTHER },
        z => z,
    }
}
/// Folders whose contents are left out: copies, caches and leftovers, by the million.
fn closed(zone: u32, up: &str, name: &str) -> bool {
    matches!(name, "node_modules" | ".git" | "$recycle.bin" | "system volume information" | "winsxs" | "servicing") || name == "temp" && matches!(up, "local" | "windows") || zone == APP && name.contains("cache")
}

/// Small letters, but only where Windows would still take it for the same name.
pub fn fold(s: &str) -> String {
    if s.is_ascii() { return s.to_ascii_lowercase() }
    s.chars().map(|c| {
        let mut l = c.to_lowercase();
        match (l.next(), l.next()) { (Some(x), None) if { let mut u = x.to_uppercase(); u.next() == Some(c) && u.next().is_none() } => x, _ => c }
    }).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Only { #[default] Everything, Documents, Pictures, Videos, Folders }
fn ending(name: &[u8]) -> &str { name.iter().rposition(|c| *c == b'.').and_then(|i| std::str::from_utf8(&name[i + 1..]).ok()).unwrap_or("") }
const DOCS: [&str; 20] = ["pdf", "doc", "docx", "xls", "xlsx", "xlsm", "ppt", "pptx", "txt", "md", "rtf", "csv", "odt", "ods", "odp", "epub", "pages", "numbers", "key", "one"];
const PICTURES: [&str; 14] = ["jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "svg", "tif", "tiff", "psd", "avif", "raw", "dng"];
const VIDEOS: [&str; 8] = ["mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v", "mpg"];
/// Written by programs for themselves, all day long.
const OWN_USE: [&str; 18] = ["log", "db", "db-wal", "db-shm", "sqlite", "dat", "bin", "bak", "lock", "tmp", "ini", "lnk", "json", "jsonl", "pyc", "cache", "pid", "etl"];
impl Only {
    fn takes(self, name: &[u8], dir: bool) -> bool {
        let end = || ending(name);
        match self { Only::Everything => true, Only::Folders => dir, _ if dir => false, Only::Documents => DOCS.contains(&end()), Only::Pictures => PICTURES.contains(&end()), Only::Videos => VIDEOS.contains(&end()) }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query { pub text: String, pub only: Only, /** Only what is somewhere inside this folder. */ pub within: Option<String>, pub most: usize }

/// One thing found in a folder: name, whether it is a folder, minutes since 1970, hidden.
pub type Kid = (String, bool, u32, bool);

#[derive(Default)]
pub struct Index { names: Vec<u8>, entries: Vec<Entry>, folders: Vec<Folder>, late: HashMap<u32, Vec<u32>>, me: String }

impl Index {
    /// `me` is the name of the user's own folder in `Users`.
    pub fn new(me: &str) -> Self { Self { me: fold(me), ..Default::default() } }
    pub fn len(&self) -> usize { self.entries.len() }
    pub fn is_empty(&self) -> bool { self.entries.is_empty() }

    fn name(&self, e: u32) -> &[u8] {
        let from = self.entries[e as usize].name as usize;
        let to = self.entries.get(e as usize + 1).map_or(self.names.len(), |n| n.name as usize);
        &self.names[from..to - 1]
    }
    fn text(&self, e: u32) -> &str { std::str::from_utf8(self.name(e)).unwrap_or("") }

    fn push(&mut self, name: &str, up: u32, zone: u32, time: u32, flags: u32) -> u32 {
        let at = self.names.len() as u32;
        self.names.extend(name.bytes().filter(|b| *b != 0));
        self.names.push(0);
        self.entries.push(Entry { name: at, up, time, flags: flags | (zone * ZONE) });
        self.entries.len() as u32 - 1
    }
    /// Room for everything is counted in 32 bits; far more than any drive holds, but never go past it.
    fn full(&self) -> bool { self.names.len() > u32::MAX as usize - (1 << 20) || self.entries.len() > (1 << 30) }

    /// A drive such as `C:`. Returns its folder number.
    pub fn drive(&mut self, name: &str) -> u32 {
        let name = fold(name);
        if let Some(f) = self.entries.iter().find(|e| e.up == NONE && self.text(self.folders[e.time as usize].entry) == name) { return f.time }
        let f = self.folders.len() as u32;
        let e = self.push(&name, NONE, DRIVE, f, DIR);
        self.folders.push(Folder { entry: e, first: 0, count: 0, zone: DRIVE });
        f
    }
    /// Fills an empty folder. Returns the number of each folder in it that should be looked into, with its place in `kids`.
    pub fn fill(&mut self, folder: u32, kids: &[Kid]) -> Vec<(u32, usize)> {
        let mut open = vec![];
        if self.full() { return open }
        let first = self.entries.len() as u32;
        for (i, k) in kids.iter().enumerate() { if let Some(f) = self.add(folder, k) { open.push((f, i)) } }
        let f = &mut self.folders[folder as usize];
        (f.first, f.count) = (first, kids.len() as u32);
        open
    }
    /// The folder's number when it is one that should be looked into.
    fn add(&mut self, folder: u32, (name, dir, time, hidden): &Kid) -> Option<u32> {
        let up = self.folders[folder as usize];
        let name = fold(name);
        let mut flags = if *hidden { HIDDEN } else { 0 };
        if !dir {
            let z = match up.zone { DRIVE | USERS => OTHER, HOME => OWN, z => z };
            self.push(&name, folder, z, *time, flags);
            return None;
        }
        let shut = closed(up.zone, self.text(up.entry), &name);
        let z = inside(up.zone, &name, &self.me);
        flags |= DIR;
        let f = self.folders.len() as u32;
        let e = self.push(&name, folder, match z { HOME => OWN, USERS => OTHER, z => z }, f, flags);
        self.folders.push(Folder { entry: e, first: 0, count: 0, zone: z });
        (!shut).then_some(f)
    }

    fn kid(&self, folder: u32, name: &str) -> Option<u32> {
        let f = self.folders[folder as usize];
        let is = |e: &u32| self.entries[*e as usize].flags & GONE == 0 && self.entries[*e as usize].up == folder && self.name(*e) == name.as_bytes();
        (f.first..f.first + f.count).find(is).or_else(|| self.late.get(&folder)?.iter().copied().find(is))
    }
    /// The folder number for a path, or none when it is unknown, a file, or has been left out.
    fn folder(&self, path: &str) -> Option<u32> {
        let path = fold(path);
        let mut steps = path.split('\\').filter(|s| !s.is_empty());
        let drive = steps.next()?;
        let mut at = self.entries.iter().find(|e| e.up == NONE && self.text(self.folders[e.time as usize].entry) == drive)?.time;
        for s in steps {
            let e = self.entries[self.kid(at, s)? as usize];
            if e.flags & DIR == 0 { return None }
            at = e.time;
        }
        Some(at)
    }
    /// Something is at this path now. Returns true when it is a folder not known before, whose contents should follow.
    pub fn here(&mut self, path: &str, dir: bool, time: u32, hidden: bool) -> bool {
        let Some((up, name)) = path.trim_end_matches('\\').rsplit_once('\\') else { return false };
        if self.full() { return false }
        let Some(folder) = self.folder(up) else { return false };
        let f = self.folders[folder as usize];
        if closed(self.folders.get(f.entry_up(&self.entries)).map_or(DRIVE, |u| u.zone), self.up_name(folder), self.text(f.entry)) { return false }
        let low = fold(name);
        if let Some(i) = self.kid(folder, &low) {
            let e = &mut self.entries[i as usize];
            if (e.flags & DIR != 0) == dir { if !dir { e.time = time } return false }
            self.forget(folder, i);
        }
        let e = self.entries.len() as u32;
        let open = self.add(folder, &(name.into(), dir, time, hidden));
        self.late.entry(folder).or_default().push(e);
        open.is_some()
    }
    /// Fills a folder known only by its path, if it is still empty. Gives the places in `kids` of the folders to look into.
    pub fn fill_new(&mut self, path: &str, kids: &[Kid]) -> Vec<usize> {
        match self.folder(path) {
            Some(f) if self.folders[f as usize].count == 0 && !self.late.contains_key(&f) => self.fill(f, kids).into_iter().map(|x| x.1).collect(),
            Some(_) => kids.iter().enumerate().filter(|(_, k)| self.here(&format!("{path}\\{}", k.0), k.1, k.2, k.3)).map(|x| x.0).collect(),
            None => vec![],
        }
    }
    /// Gives back memory set aside for growing.
    pub fn trim(&mut self) { self.names.shrink_to_fit(); self.entries.shrink_to_fit(); self.folders.shrink_to_fit() }
    fn up_name(&self, folder: u32) -> &str {
        let up = self.entries[self.folders[folder as usize].entry as usize].up;
        if up == NONE { "" } else { self.text(self.folders[up as usize].entry) }
    }
    /// Nothing is at this path any more.
    pub fn gone(&mut self, path: &str) {
        let Some((up, name)) = path.trim_end_matches('\\').rsplit_once('\\') else { return };
        if let Some(f) = self.folder(up) && let Some(e) = self.kid(f, &fold(name)) {
            self.forget(f, e);
        }
    }
    /// Marks an entry as gone, and everything inside it, so that a search never offers what is no longer there.
    fn forget(&mut self, folder: u32, e: u32) {
        if let Some(l) = self.late.get_mut(&folder) { l.retain(|x| *x != e) }
        let mut left = vec![e];
        while let Some(e) = left.pop() {
            let x = &mut self.entries[e as usize];
            if x.flags & GONE != 0 { continue }
            x.flags |= GONE;
            if x.flags & DIR == 0 { continue }
            let f = x.time;
            let inside = self.folders[f as usize];
            left.extend(inside.first..inside.first + inside.count);
            left.extend(self.late.remove(&f).unwrap_or_default());
        }
    }

    /// The path in small letters, or none when a folder above it has gone.
    pub fn path(&self, e: u32) -> Option<String> {
        let (mut parts, mut at) = (vec![], e);
        loop {
            let x = self.entries[at as usize];
            if x.flags & GONE != 0 { return None }
            parts.push(self.text(at));
            if x.up == NONE { break }
            at = self.folders[x.up as usize].entry;
        }
        parts.reverse();
        Some(if parts.len() == 1 { format!("{}\\", parts[0]) } else { parts.join("\\") })
    }
    fn under(&self, e: &Entry, folder: u32) -> bool {
        let mut up = e.up;
        while up != NONE { if up == folder { return true } up = self.entries[self.folders[up as usize].entry as usize].up }
        false
    }

    /// How many match, and the best of them. With no words: the newest files that are the user's own.
    pub fn search(&self, q: &Query, now: u32) -> (usize, Vec<u32>) {
        let words: Vec<String> = fold(&q.text).split_whitespace().map(String::from).collect();
        let within = match &q.within { Some(p) => match self.folder(p) { Some(f) => Some(f), None => return (0, vec![]) }, None => None };
        let n = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 6);
        let step = self.entries.len() / n + 1;
        let whole = words.join(" ");
        let parts: Vec<(usize, BinaryHeap<(u32, u32)>)> = std::thread::scope(|s| {
            let jobs: Vec<_> = (0..n).map(|i| { let (a, b) = ((i * step).min(self.entries.len()), ((i + 1) * step).min(self.entries.len())); let (words, whole) = (&words, &whole); s.spawn(move || if words.is_empty() { self.newest(a, b, q, within) } else { self.matching(a, b, q, words, whole, within, now) }) }).collect();
            jobs.into_iter().map(|j| j.join().unwrap_or_default()).collect()
        });
        let total = parts.iter().map(|p| p.0).sum();
        let mut all: Vec<(u32, u32)> = parts.into_iter().flat_map(|p| p.1).collect();
        all.sort_unstable();
        all.truncate(q.most);
        (total, all.into_iter().map(|x| x.1).collect())
    }
    fn newest(&self, a: usize, b: usize, q: &Query, within: Option<u32>) -> (usize, BinaryHeap<(u32, u32)>) {
        let (mut heap, mut total) = (BinaryHeap::new(), 0);
        let folders = q.only == Only::Folders;
        for (i, e) in self.entries[a..b].iter().enumerate() {
            let i = (a + i) as u32;
            if e.flags & (GONE | HIDDEN) != 0 || within.is_none() && ((e.flags & DIR != 0) != folders || e.flags / ZONE != OWN) { continue }
            let name = self.name(i);
            if let Some(f) = within {
                if e.up == f && !name.ends_with(b".ini") && !name.starts_with(b"~$") && q.only.takes(name, e.flags & DIR != 0) { total += 1; keep(&mut heap, (if e.flags & DIR != 0 { 0 } else { u32::MAX - e.time }, i), q.most) }
                continue
            }
            if name.starts_with(b"~$") || name.starts_with(b".") || !folders && OWN_USE.contains(&ending(name)) || !q.only.takes(name, folders) { continue }
            total += 1;
            // folders have no time of their own here; later numbers were made or found later
            keep(&mut heap, (if folders { name.len() as u32 } else { u32::MAX - e.time }, i), q.most);
        }
        (total, heap)
    }
    #[allow(clippy::too_many_arguments)]
    fn matching(&self, a: usize, b: usize, q: &Query, words: &[String], whole: &str, within: Option<u32>, now: u32) -> (usize, BinaryHeap<(u32, u32)>) {
        let (mut heap, mut total) = (BinaryHeap::new(), 0);
        if a >= b { return (0, heap) }
        let (from, to) = (self.entries[a].name as usize, self.entries.get(b).map_or(self.names.len(), |e| e.name as usize));
        // the longest word is the rarest
        let rare = words.iter().max_by_key(|w| w.len()).unwrap();
        let find = memchr::memmem::Finder::new(rare.as_bytes());
        let (mut at, mut e) = (from, a);
        while let Some(hit) = find.find(&self.names[at..to]) {
            let hit = at + hit;
            // names are in order, so the entry is found by halving what is left
            e += self.entries[e..b].partition_point(|x| x.name as usize <= hit) - 1;
            at = self.entries.get(e + 1).map_or(to, |x| x.name as usize);
            let x = self.entries[e];
            let name = &self.names[x.name as usize..at - 1];
            e += 1;
            let ok = x.flags & GONE == 0 && x.up != NONE && q.only.takes(name, x.flags & DIR != 0);
            if ok && let Some(s) = score(name, words, whole) && within.is_none_or(|f| self.under(&x, f)) {
                total += 1;
                let z = match x.flags / ZONE { OWN => 0, OTHER => 1500, APP => 4000, _ => 8000 };
                let age = if x.flags & DIR != 0 { u32::MAX } else { now.saturating_sub(x.time) / 1440 };
                let new = if age <= 7 { 0 } else if age <= 60 { 150 } else { 300 };
                keep(&mut heap, (s + z + new + if x.flags & HIDDEN != 0 { 2000 } else { 0 }, e as u32 - 1), q.most);
            }
            if e >= b { break }
        }
        (total, heap)
    }

    /// Everything as bytes, to be kept on disk between runs.
    pub fn save(&self) -> Vec<u8> {
        let raw = |v: &[u32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        let mut late: Vec<u32> = vec![];
        for (f, v) in &self.late { late.extend([*f, v.len() as u32]); late.extend(v) }
        let mut o = Vec::with_capacity(self.names.len() + self.entries.len() * 16 + self.folders.len() * 16 + 64);
        o.extend(MAGIC);
        o.extend(raw(&[self.me.len() as u32, self.names.len() as u32, self.entries.len() as u32, self.folders.len() as u32, late.len() as u32]));
        o.extend(self.me.bytes());
        o.extend(&self.names);
        for e in &self.entries { for x in [e.name, e.up, e.time, e.flags] { o.extend(x.to_le_bytes()) } }
        for f in &self.folders { for x in [f.entry, f.first, f.count, f.zone] { o.extend(x.to_le_bytes()) } }
        o.extend(raw(&late));
        let sum = check(&o);
        o.extend(sum.to_le_bytes());
        o
    }
    /// None when the bytes are damaged, cut short, or from another version.
    pub fn load(b: &[u8]) -> Option<Self> {
        let (b, sum) = b.split_at_checked(b.len().checked_sub(8)?)?;
        if check(b) != u64::from_le_bytes(sum.try_into().ok()?) { return None }
        let mut b = b.strip_prefix(MAGIC)?;
        let mut take = |n: usize| -> Option<&[u8]> { let (a, c) = b.split_at_checked(n)?; b = c; Some(a) };
        let nums = |b: &[u8]| b.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect::<Vec<u32>>();
        let n = nums(take(20)?);
        let me = String::from_utf8(take(n[0] as usize)?.to_vec()).ok()?;
        let names = take(n[1] as usize)?.to_vec();
        let entries: Vec<Entry> = nums(take(n[2] as usize * 16)?).as_chunks::<4>().0.iter().map(|x| Entry { name: x[0], up: x[1], time: x[2], flags: x[3] }).collect();
        let folders: Vec<Folder> = nums(take(n[3] as usize * 16)?).as_chunks::<4>().0.iter().map(|x| Folder { entry: x[0], first: x[1], count: x[2], zone: x[3] }).collect();
        let l = nums(take(n[4] as usize * 4)?);
        let (mut late, mut i) = (HashMap::new(), 0);
        while i + 1 < l.len() { let k = l[i + 1] as usize; late.insert(l[i], l.get(i + 2..i + 2 + k)?.to_vec()); i += 2 + k }
        Some(Self { names, entries, folders, late, me })
    }
}
impl Folder { fn entry_up(&self, e: &[Entry]) -> usize { e[self.entry as usize].up as usize } }

const MAGIC: &[u8] = b"BubbleFiles1";
/// A quick sum over the bytes, to notice damage.
fn check(b: &[u8]) -> u64 {
    let (whole, rest) = b.as_chunks::<8>();
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for c in whole { h = (h ^ u64::from_le_bytes(*c)).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23) }
    for c in rest { h = (h ^ *c as u64).wrapping_mul(0x100_0000_01b3) }
    h ^ b.len() as u64
}

/// Keeps only the `most` lowest.
fn keep(h: &mut BinaryHeap<(u32, u32)>, x: (u32, u32), most: usize) {
    if h.len() < most { h.push(x) } else if h.peek().is_some_and(|w| x < *w) { h.pop(); h.push(x); }
}

/// Lower is better; none when a word is missing. One or two plain letters must start a word.
fn score(name: &[u8], words: &[String], whole: &str) -> Option<u32> {
    let stem = name.iter().rposition(|c| *c == b'.').filter(|i| *i > 0).map_or(name, |i| &name[..i]);
    let len = name.len().min(255) as u32;
    if name == whole.as_bytes() || stem == whole.as_bytes() { return Some(len) }
    let mut worst = 0;
    for (n, w) in words.iter().enumerate() {
        let w = w.as_bytes();
        let short = w.len() < 3 && w.is_ascii();
        let mut best: Option<u32> = None;
        for i in memchr::memmem::find_iter(name, w) {
            let k = if i == 0 && n == 0 { 1 } else if i == 0 || !name[i - 1].is_ascii_alphanumeric() { 2 } else if short { continue } else { 3 };
            best = Some(best.map_or(k, |b| b.min(k)));
            if k < 3 { break }
        }
        worst = worst.max(best?);
    }
    // the words together, in that order, are nearer to what was meant
    let apart = words.len() > 1 && memchr::memmem::find(name, whole.as_bytes()).is_none();
    Some(worst * 1000 + if apart { 500 } else { 0 } + len)
}

/// Keeps the newest first when merging lists.
pub fn newest_first<T>(v: &mut [T], time: impl Fn(&T) -> i64) { v.sort_by_key(|x| Reverse(time(x))) }

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: u32 = 30_000_000;
    fn f(n: &str) -> Kid { (n.into(), false, NOW - 100 * 1440, false) }
    fn d(n: &str) -> Kid { (n.into(), true, 0, false) }
    fn pc() -> Index {
        let mut x = Index::new("Mei");
        let c = x.drive("C:");
        let top = x.fill(c, &[d("Windows"), d("Users"), d("Program Files"), f("notes.txt"), d("$Recycle.Bin")]);
        assert_eq!(top.iter().map(|t| t.1).collect::<Vec<_>>(), [0, 1, 2], "the recycle bin stays shut");
        x.fill(top[0].0, &[f("notepad.exe"), d("WinSxS"), d("Temp"), f("invoice.dll")]);
        let users = x.fill(top[1].0, &[d("Mei"), d("Public")]);
        let home = x.fill(users[0].0, &[d("Documents"), d("Downloads"), d("AppData"), d(".cargo"), d("Проект")]);
        x.fill(home[0].0, &[f("Invoice March.pdf"), f("Old invoices.docx"), f("Résumé.docx"), f("三哥的发票.pdf"), f("e.txt"), f("ISTANBUL İ.txt"), f("~$Invoice March.pdf")]);
        x.fill(home[1].0, &[f("Invoice.pdf"), f("cat.jpg"), f("report 2026 final.xlsx"), f("final 2026 report.xlsx")]);
        x.fill(home[2].0, &[f("invoice cache.bin")]);
        x.fill(home[4].0, &[f("ПЛАН.txt")]);
        x
    }
    fn ask(x: &Index, t: &str) -> Vec<String> { x.search(&Query { text: t.into(), most: 50, ..Default::default() }, NOW).1.into_iter().map(|e| x.path(e).unwrap().rsplit('\\').next().unwrap().to_string()).collect() }

    #[test]
    fn best_first() {
        let x = pc();
        assert_eq!(ask(&x, "invoice")[..3], ["invoice.pdf", "invoice march.pdf", "old invoices.docx"]);
        assert_eq!(ask(&x, "INVOICE").last().unwrap(), "invoice.dll");
        assert_eq!(ask(&x, "report 2026"), ["report 2026 final.xlsx", "final 2026 report.xlsx"]);
        assert!(ask(&x, "zzz").is_empty() && ask(&x, "invoice zzz").is_empty());
    }
    #[test]
    fn short_words_only_match_starts() {
        assert_eq!(ask(&pc(), "ca"), ["cat.jpg", ".cargo", "invoice cache.bin"]);
        assert!(!ask(&pc(), "e").contains(&"notes.txt".to_string()));
    }
    #[test]
    fn other_alphabets() {
        let x = pc();
        assert_eq!(ask(&x, "发票"), ["三哥的发票.pdf"]);
        assert_eq!(ask(&x, "票"), ["三哥的发票.pdf"]);
        assert_eq!(ask(&x, "RÉSUMÉ"), ["résumé.docx"]);
        assert_eq!(ask(&x, "план"), ["план.txt"]);
        // this letter has no single small form that Windows would take for the same name
        assert_eq!(ask(&x, "istanbul"), ["istanbul İ.txt"]);
    }
    #[test]
    fn kinds_and_places() {
        let x = pc();
        let q = |only, within: Option<&str>, t: &str| x.search(&Query { text: t.into(), only, within: within.map(String::from), most: 50 }, NOW).0;
        assert_eq!((q(Only::Pictures, None, "cat"), q(Only::Videos, None, "cat"), q(Only::Folders, None, "doc")), (1, 0, 1));
        assert_eq!((q(Only::Everything, Some("C:\\Users\\Mei\\Downloads"), "invoice"), q(Only::Everything, Some("C:\\Nowhere"), "invoice")), (1, 0));
    }
    #[test]
    fn no_words_gives_the_newest_of_your_own() {
        let mut x = pc();
        x.here("C:\\Users\\Mei\\Documents\\e.txt", false, NOW - 5, false);
        x.here("C:\\Users\\Mei\\AppData\\log.txt", false, NOW, false);
        x.here("C:\\Users\\Mei\\Downloads\\new.pdf", false, NOW - 2, false);
        let v = ask(&x, " ");
        assert_eq!(v[..2], ["new.pdf", "e.txt"]);
        assert!(!v.iter().any(|n| n == "log.txt" || n.starts_with("~$")));
    }
    #[test]
    fn follows_changes() {
        let mut x = pc();
        x.gone("C:\\Users\\Mei\\Downloads\\Invoice.pdf");
        assert_eq!(ask(&x, "invoice")[0], "invoice march.pdf");
        // the same name again, then a rename seen as one going and one coming
        assert!(!x.here("C:\\Users\\Mei\\Downloads\\INVOICE.pdf", false, NOW, false));
        assert_eq!(ask(&x, "invoice")[0], "invoice.pdf");
        assert_eq!(ask(&x, "invoice").iter().filter(|n| *n == "invoice.pdf").count(), 1);
        x.here("C:\\Users\\Mei\\Downloads\\invoice.pdf", false, NOW, false);
        assert_eq!(ask(&x, "invoice").iter().filter(|n| *n == "invoice.pdf").count(), 1);
        // a folder going takes everything in it along, and nothing comes back with a new one of that name
        x.gone("C:\\Users\\Mei\\Documents");
        assert!(ask(&x, "old").is_empty());
        assert_eq!(x.search(&Query { text: "old".into(), most: 9, ..Default::default() }, NOW).0, 0, "nor counted");
        assert!(x.here("C:\\Users\\Mei\\Documents", true, 0, false), "its contents should be listed");
        assert!(ask(&x, "old").is_empty());
        assert!(!x.here("C:\\Users\\Mei\\Documents\\old plan.txt", false, NOW, false));
        assert_eq!(ask(&x, "old"), ["old plan.txt"]);
        // inside what is left out, in a folder nobody has heard of, and nonsense
        for p in ["C:\\$Recycle.Bin\\old.txt", "C:\\Windows\\WinSxS\\old.txt", "C:\\No\\Such\\old.txt", "D:\\old.txt", "old.txt", "", "\\"] { assert!(!x.here(p, false, 0, false)); x.gone(p) }
        assert_eq!(ask(&x, "old"), ["old plan.txt"]);
        // a file becomes a folder
        assert!(x.here("C:\\notes.txt", true, 0, false));
        assert_eq!(x.search(&Query { text: "notes".into(), only: Only::Folders, most: 9, ..Default::default() }, NOW).0, 1);
    }
    #[test]
    fn a_place_shows_what_is_directly_in_it() {
        let mut x = pc();
        assert!(x.here("C:\\Users\\Mei\\Downloads\\Trip", true, 0, false));
        assert_eq!(x.fill_new("C:\\Users\\Mei\\Downloads\\Trip", &[f("beach.jpg"), d("Day 2"), d(".git")]), [1]);
        assert_eq!(ask(&x, "beach"), ["beach.jpg"]);
        // told of the same things again
        assert!(x.fill_new("C:\\Users\\Mei\\Downloads\\Trip", &[f("beach.jpg"), d("Day 2")]).is_empty());
        assert_eq!(ask(&x, "beach"), ["beach.jpg"]);
        assert!(x.fill_new("C:\\Nowhere", &[f("beach.jpg")]).is_empty());
        let (n, v) = x.search(&Query { within: Some("c:\\users\\mei\\downloads".into()), most: 50, ..Default::default() }, NOW);
        let v: Vec<String> = v.into_iter().map(|e| x.path(e).unwrap()).collect();
        assert!(n == 5 && v[0].ends_with("\\trip") && !v.iter().any(|p| p.ends_with("beach.jpg")), "{v:?}");
    }
    #[test]
    fn kept_between_runs() {
        let mut x = pc();
        x.here("C:\\Users\\Mei\\Downloads\\late.pdf", false, NOW, false);
        let b = x.save();
        let y = Index::load(&b).unwrap();
        assert!((x.names.clone(), x.entries.clone(), x.folders.clone(), x.late.clone()) == (y.names.clone(), y.entries.clone(), y.folders.clone(), y.late.clone()));
        assert_eq!(ask(&y, "late"), ["late.pdf"]);
        for n in [0, 5, 20, b.len() / 2, b.len() - 1] { assert!(Index::load(&b[..n]).is_none()) }
        for i in (0..b.len()).step_by(7) { let mut c = b.clone(); c[i] ^= 0x41; assert!(Index::load(&c).is_none(), "byte {i}") }
    }
    #[test]
    fn agrees_with_the_simple_way() {
        // names made from few letters, so that everything overlaps
        let mut seed = 7u32;
        let mut next = move |n: u32| { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345); (seed >> 16) % n };
        let mut x = Index::new("Mei");
        let c = x.drive("C:");
        let kids: Vec<Kid> = (0..5000).map(|_| f(&(0..1 + next(9)).map(|_| ['a', 'b', '中', ' ', '.'][next(5) as usize]).collect::<String>())).collect();
        x.fill(c, &kids);
        for q in ["aaa", "ab", "a b", "中", "中a", "bab ba", "abab", "a"] {
            let w: Vec<String> = q.split_whitespace().map(String::from).collect();
            let n = kids.iter().filter(|k| score(k.0.as_bytes(), &w, &w.join(" ")).is_some()).count();
            assert_eq!(x.search(&Query { text: q.into(), most: 10, ..Default::default() }, NOW).0, n, "{q}");
        }
    }
}
