//! What is selected, and how clicks and keys change it. It remembers entries, not rows, so sorting and
//! filtering leave a selection alone.

#[derive(Clone, Debug, Default)]
pub struct Selection {
    on: Vec<bool>,
    count: usize,
    /// Where the keyboard is.
    pub focus: Option<u32>,
    /// Where a range began.
    anchor: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
}

impl Selection {
    pub fn new(entries: usize) -> Self {
        Self { on: vec![false; entries], ..Default::default() }
    }
    pub fn has(&self, i: u32) -> bool {
        self.on.get(i as usize).copied().unwrap_or(false)
    }
    pub fn count(&self) -> usize {
        self.count
    }
    pub fn set(&mut self, i: u32, on: bool) {
        if let Some(x) = self.on.get_mut(i as usize) {
            if *x != on {
                *x = on;
                self.count = if on { self.count + 1 } else { self.count - 1 };
            }
        }
    }
    pub fn clear(&mut self) {
        self.on.fill(false);
        self.count = 0;
    }
    pub fn only(&mut self, i: u32) {
        self.clear();
        self.set(i, true);
        (self.focus, self.anchor) = (Some(i), Some(i));
    }
    pub fn all(&mut self, view: &[u32]) {
        view.iter().for_each(|i| self.set(*i, true));
    }
    pub fn invert(&mut self, view: &[u32]) {
        view.iter().for_each(|i| self.set(*i, !self.has(*i)));
    }
    /// The selected ones, in the order they are shown.
    pub fn list(&self, view: &[u32]) -> Vec<u32> {
        view.iter().copied().filter(|i| self.has(*i)).collect()
    }
    fn range(&mut self, view: &[u32], to: u32) {
        let at = |x: u32| view.iter().position(|v| *v == x);
        let to = at(to);
        let from = self.anchor.and_then(at).or(to);
        if let (Some(a), Some(b)) = (from, to) {
            view[a.min(b)..=a.max(b)].iter().for_each(|i| self.set(*i, true));
        }
    }
    pub fn click(&mut self, view: &[u32], i: u32, m: Mods) {
        match (m.ctrl, m.shift) {
            (false, false) => self.only(i),
            (true, false) => {
                self.set(i, !self.has(i));
                (self.focus, self.anchor) = (Some(i), Some(i));
            }
            (ctrl, true) => {
                if !ctrl {
                    self.clear();
                }
                self.anchor = self.anchor.or(self.focus).or(Some(i));
                self.range(view, i);
                self.focus = Some(i);
            }
        }
    }
    /// The keyboard goes `by` places along the list, but not over its ends.
    pub fn step(&mut self, view: &[u32], by: isize, m: Mods) {
        if view.is_empty() {
            return;
        }
        let last = view.len() - 1;
        let to = match self.focus.and_then(|f| view.iter().position(|v| *v == f)) {
            Some(at) => at.saturating_add_signed(by).min(last),
            None if by < 0 => last,
            None => 0,
        };
        if m.ctrl && !m.shift {
            self.focus = Some(view[to]);
        } else {
            self.click(view, view[to], Mods { ctrl: false, ..m });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CTRL: Mods = Mods { ctrl: true, shift: false };
    const SHIFT: Mods = Mods { ctrl: false, shift: true };
    const NONE: Mods = Mods { ctrl: false, shift: false };
    #[test]
    fn clicking() {
        // Shown in another order than they are kept.
        let v = [3, 1, 4, 0, 2];
        let mut s = Selection::new(5);
        s.click(&v, 1, NONE);
        s.click(&v, 0, SHIFT);
        assert_eq!(s.list(&v), [1, 4, 0]);
        // The other way from the same beginning.
        s.click(&v, 3, SHIFT);
        assert_eq!(s.list(&v), [3, 1]);
        s.click(&v, 2, CTRL);
        assert_eq!((s.list(&v), s.count()), (vec![3, 1, 2], 3));
        s.click(&v, 2, CTRL);
        assert_eq!(s.count(), 2);
        s.invert(&v);
        assert_eq!(s.list(&v), [4, 0, 2]);
    }
    #[test]
    fn keys() {
        let v = [0, 1, 2, 3];
        let mut s = Selection::new(4);
        s.step(&v, 1, NONE);
        assert_eq!(s.list(&v), [0]);
        s.step(&v, 2, SHIFT);
        assert_eq!(s.list(&v), [0, 1, 2]);
        s.step(&v, -1, SHIFT);
        assert_eq!(s.list(&v), [0, 1]);
        s.step(&v, 100, NONE);
        assert_eq!(s.list(&v), [3]);
        s.step(&v, -1, CTRL);
        assert_eq!((s.list(&v), s.focus), (vec![3], Some(2)));
        s.step(&[], 1, NONE);
    }
}
