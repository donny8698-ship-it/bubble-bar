//! All Programs: apps and folders together, A to Z.
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq)]
pub enum Node { App { name: String, id: usize }, Folder { name: String, kids: Vec<Node> } }

impl Node {
    pub fn name(&self) -> &str { match self { Node::App { name, .. } | Node::Folder { name, .. } => name } }
}

/// `items` are `(name, folder path with \ between levels, id)`.
pub fn build(items: impl IntoIterator<Item = (String, String, usize)>) -> Vec<Node> {
    let mut root = vec![];
    for (name, path, id) in items {
        let mut at = &mut root;
        for part in path.split('\\').filter(|p| !p.is_empty()) {
            let i = at.iter().position(|n| matches!(n, Node::Folder { name, .. } if name.eq_ignore_ascii_case(part))).unwrap_or_else(|| {
                at.push(Node::Folder { name: part.into(), kids: vec![] });
                at.len() - 1
            });
            let Node::Folder { kids, .. } = &mut at[i] else { unreachable!() };
            at = kids;
        }
        at.push(Node::App { name, id });
    }
    sort(&mut root);
    root
}

fn sort(v: &mut [Node]) {
    v.sort_by(|a, b| natural(a.name(), b.name()));
    for n in v { if let Node::Folder { kids, .. } = n { sort(kids) } }
}

/// "App 9" before "App 10", ignoring case.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.as_str(), b.as_str());
    loop {
        let (Some(c), Some(d)) = (x.chars().next(), y.chars().next()) else { return x.len().cmp(&y.len()) };
        if c.is_ascii_digit() && d.is_ascii_digit() {
            let cut = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
            let ((p, x2), (q, y2)) = (x.split_at(cut(x)), y.split_at(cut(y)));
            let (p, q) = (p.trim_start_matches('0'), q.trim_start_matches('0'));
            let o = p.len().cmp(&q.len()).then_with(|| p.cmp(q));
            if o != Ordering::Equal { return o }
            (x, y) = (x2, y2);
        } else {
            if c != d { return c.cmp(&d) }
            (x, y) = (&x[c.len_utf8()..], &y[d.len_utf8()..]);
        }
    }
}

/// The letter shown beside the first row of each group.
pub fn letter(name: &str) -> char {
    match name.chars().next() { Some(c) if c.is_alphabetic() => c.to_uppercase().next().unwrap_or(c), _ => '#' }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_sit_among_apps() {
        let t = build([("Zed", "", 0), ("app 10", "", 1), ("App 9", "", 2), ("Tool", "Kit\\Sub", 3), ("Other", "kit", 4)].map(|(a, b, c)| (a.into(), b.into(), c)));
        assert_eq!(t.iter().map(Node::name).collect::<Vec<_>>(), ["App 9", "app 10", "Kit", "Zed"]);
        let Node::Folder { kids, .. } = &t[2] else { panic!() };
        assert_eq!(kids.iter().map(Node::name).collect::<Vec<_>>(), ["Other", "Sub"]);
    }
    #[test]
    fn ordering_is_consistent() {
        assert_eq!(natural("a", "a"), Ordering::Equal);
        assert_eq!(natural("7-Zip", "Zip"), Ordering::Less);
        assert_eq!(natural("v007", "v7"), Ordering::Equal);
        assert_eq!(natural("微信", "微信 2"), Ordering::Less);
    }
    #[test]
    fn letters() { assert_eq!([letter("excel"), letter("7-Zip"), letter(""), letter("微信")], ['E', '#', '#', '微']); }
}
