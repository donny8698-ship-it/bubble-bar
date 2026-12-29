//! A one-line text box: typing, caret and select-all.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit { text: Vec<char>, pub caret: usize, pub all: bool }

impl Edit {
    pub fn text(&self) -> String { self.text.iter().collect() }
    pub fn before(&self) -> String { self.text[..self.caret].iter().collect() }
    pub fn is_empty(&self) -> bool { self.text.is_empty() }
    pub fn clear(&mut self) { *self = Self::default() }
    fn wipe(&mut self) -> bool { let a = self.all && !self.text.is_empty(); if a { self.clear() } self.all = false; a }
    pub fn insert(&mut self, s: &str) {
        self.wipe();
        for c in s.chars().filter(|c| !c.is_control()) {
            if self.text.len() >= 200 { break }
            self.text.insert(self.caret, c);
            self.caret += 1;
        }
    }
    pub fn back(&mut self, word: bool) {
        if self.wipe() { return }
        let from = if word { self.word_left() } else { self.caret.saturating_sub(1) };
        self.text.drain(from..self.caret);
        self.caret = from;
    }
    pub fn delete(&mut self) { if !self.wipe() && self.caret < self.text.len() { self.text.remove(self.caret); } }
    pub fn left(&mut self, word: bool) { self.caret = if self.all { 0 } else if word { self.word_left() } else { self.caret.saturating_sub(1) }; self.all = false }
    pub fn right(&mut self, word: bool) {
        if self.all || word { self.end() } else { self.caret = (self.caret + 1).min(self.text.len()) }
        self.all = false;
    }
    pub fn home(&mut self) { self.caret = 0; self.all = false }
    pub fn end(&mut self) { self.caret = self.text.len(); self.all = false }
    fn word_left(&self) -> usize {
        let mut i = self.caret;
        while i > 0 && self.text[i - 1].is_whitespace() { i -= 1 }
        while i > 0 && !self.text[i - 1].is_whitespace() { i -= 1 }
        i
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing_and_removing() {
        let mut e = Edit::default();
        e.back(false); e.delete(); e.left(true);
        e.insert("hello wörld 中\n");
        assert_eq!((e.text().as_str(), e.caret), ("hello wörld 中", 13));
        e.back(true);
        assert_eq!(e.text(), "hello wörld ");
        e.left(false); e.left(false); e.back(false); e.delete();
        // the caret sat between "l" and "d", so one goes each way
        assert_eq!((e.text().as_str(), e.caret), ("hello wör ", 9));
        e.all = true; e.insert("x");
        assert_eq!(e.text(), "x");
        e.all = true; e.back(false);
        assert!(e.is_empty() && e.caret == 0);
        e.insert(&"y".repeat(500));
        assert_eq!(e.text().len(), 200);
    }
}
