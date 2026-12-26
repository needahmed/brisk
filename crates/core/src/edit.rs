//! One line of text being typed.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextBox {
    text: Vec<char>,
    caret: usize,
    anchor: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Left,
    Right,
    WordLeft,
    WordRight,
    Home,
    End,
}

impl TextBox {
    pub fn new(s: &str) -> Self {
        let text: Vec<char> = s.chars().collect();
        Self { caret: text.len(), anchor: text.len(), text }
    }
    /// A name to change: everything but the ending is selected, as that is what changes.
    pub fn rename(name: &str, dir: bool) -> Self {
        let mut t = Self::new(name);
        t.anchor = 0;
        let ext = if dir { "" } else { crate::entry::ext(name) };
        t.caret = t.text.len() - if ext.is_empty() { 0 } else { ext.chars().count() + 1 };
        t
    }
    pub fn text(&self) -> String {
        self.text.iter().collect()
    }
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
    pub fn caret(&self) -> usize {
        self.caret
    }
    pub fn range(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }
    pub fn before(&self, n: usize) -> String {
        self.text[..n.min(self.text.len())].iter().collect()
    }
    pub fn selected(&self) -> String {
        let (a, b) = self.range();
        self.text[a..b].iter().collect()
    }
    pub fn select_all(&mut self) {
        (self.anchor, self.caret) = (0, self.text.len());
    }
    pub fn put(&mut self, s: &str) {
        let (a, b) = self.range();
        let new: Vec<char> = s.chars().filter(|c| !c.is_control()).collect();
        self.caret = a + new.len();
        self.anchor = self.caret;
        self.text.splice(a..b, new);
    }
    fn target(&self, g: Go) -> usize {
        let kind = |i: usize| self.text[i].is_alphanumeric();
        let mut i = self.caret;
        match g {
            Go::Left => i.saturating_sub(1),
            Go::Right => (i + 1).min(self.text.len()),
            Go::Home => 0,
            Go::End => self.text.len(),
            Go::WordLeft => {
                while i > 0 && !kind(i - 1) {
                    i -= 1;
                }
                while i > 0 && kind(i - 1) {
                    i -= 1;
                }
                i
            }
            Go::WordRight => {
                while i < self.text.len() && kind(i) {
                    i += 1;
                }
                while i < self.text.len() && !kind(i) {
                    i += 1;
                }
                i
            }
        }
    }
    pub fn go(&mut self, g: Go, keep: bool) {
        let (a, b) = self.range();
        self.caret = match g {
            // Leaving a selection goes to its end, not one further.
            Go::Left if !keep && a != b => a,
            Go::Right if !keep && a != b => b,
            g => self.target(g),
        };
        if !keep {
            self.anchor = self.caret;
        }
    }
    pub fn point(&mut self, at: usize, keep: bool) {
        self.caret = at.min(self.text.len());
        if !keep {
            self.anchor = self.caret;
        }
    }
    /// Backspace is `Left`, Delete is `Right`, with Ctrl a whole word.
    pub fn erase(&mut self, g: Go) {
        if self.caret == self.anchor {
            self.anchor = self.target(g);
        }
        self.put("");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing_and_erasing() {
        let mut t = TextBox::new("hello world");
        t.erase(Go::WordLeft);
        assert_eq!(t.text(), "hello ");
        t.put("żółw\n!");
        assert_eq!(t.text(), "hello żółw!");
        t.go(Go::Home, false);
        t.go(Go::WordRight, true);
        assert_eq!(t.selected(), "hello ");
        t.erase(Go::Right);
        assert_eq!((t.text().as_str(), t.caret()), ("żółw!", 0));
        t.erase(Go::Left);
        assert_eq!(t.text(), "żółw!");
        t.select_all();
        t.go(Go::Right, false);
        assert_eq!((t.caret(), t.selected().as_str()), (5, ""));
    }
    #[test]
    fn renaming_spares_the_ending() {
        assert_eq!(TextBox::rename("photo.tar.gz", false).selected(), "photo.tar");
        assert_eq!(TextBox::rename("v1.2", true).selected(), "v1.2");
        assert_eq!(TextBox::rename(".gitignore", false).selected(), ".gitignore");
    }
}
