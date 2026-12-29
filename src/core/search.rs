//! Which results come first. Lower is better; `None` is no match.

/// Chinese, Japanese and Korean, where words are not set apart by spaces.
fn no_spaces(c: char) -> bool { matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF) }

pub fn rank(name: &str, query: &str) -> Option<u32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() { return None }
    let n = name.to_lowercase();
    let mut best: Option<u32> = None;
    for (i, _) in n.match_indices(&q) {
        let start = i == 0;
        let word = start || n[..i].chars().next_back().is_some_and(|c| !c.is_alphanumeric());
        // one or two letters only match the start of a word
        if !word && q.chars().count() < 3 && !q.chars().any(no_spaces) { continue }
        let s = if start && n.len() == q.len() { 0 } else if start { 1 } else if word { 2 } else { 3 };
        best = Some(best.map_or(s, |b| b.min(s)));
    }
    if best.is_none() && q.chars().count() >= 2 && !q.contains(' ') {
        // initials: "vsc" finds Visual Studio Code
        let ini: String = n.split(|c: char| !c.is_alphanumeric()).filter_map(|w| w.chars().next()).collect();
        if ini.starts_with(&q) { best = Some(3) }
    }
    const SIDE: [&str; 9] = ["uninstall", "help", "readme", "read me", "website", "manual", "documentation", "release notes", "faq"];
    best.map(|b| b * 1000 + if SIDE.iter().any(|w| n.contains(w) && !q.contains(w)) { 10_000 } else { 0 } + n.chars().count().min(999) as u32)
}

/// Best `max` matches, best first.
pub fn find<T>(items: &[T], name: impl Fn(&T) -> &str, query: &str, max: usize) -> Vec<usize> {
    let mut v: Vec<(u32, usize)> = items.iter().enumerate().filter_map(|(i, x)| rank(name(x), query).map(|r| (r, i))).collect();
    v.sort();
    v.truncate(max);
    v.into_iter().map(|x| x.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chinese_words_are_found_inside_a_name() {
        assert!(rank("QQ音乐", "音乐").is_some() && rank("QQ音乐", "乐").is_some() && rank("QQ音乐", "天").is_none());
        assert!(rank("Notepad", "ep").is_none());
    }
    fn top(q: &str) -> Vec<&'static str> {
        const A: [&str; 9] = ["Notepad", "OneNote", "Notepad++", "Uninstall Notes", "Excel", "Paint", "File Explorer", "Visual Studio Code", "Ünï Tool"];
        find(&A, |x| x, q, 9).into_iter().map(|i| A[i]).collect()
    }
    #[test]
    fn start_of_name_first_uninstallers_last() {
        assert_eq!(top("note"), ["Notepad", "Notepad++", "OneNote", "Uninstall Notes"]);
        assert_eq!(top("notepad")[0], "Notepad");
    }
    #[test]
    fn short_queries_need_a_word_start() {
        assert_eq!(top("ex"), ["Excel", "File Explorer"]);
        assert!(top("ai").is_empty());
    }
    #[test]
    fn initials_case_accents_and_blanks() {
        assert_eq!(top("vsc"), ["Visual Studio Code"]);
        assert_eq!(top("ünï"), ["Ünï Tool"]);
        assert!(top("  ").is_empty() && top("zzz").is_empty());
    }
}
