//! Back and forward.

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub path: String,
    pub scroll: f32,
    /// The name that had the keyboard.
    pub focus: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct History {
    back: Vec<Place>,
    ahead: Vec<Place>,
}

const LONGEST: usize = 200;

impl History {
    /// Going somewhere new, from `here`.
    pub fn leave(&mut self, here: Place) {
        self.ahead.clear();
        self.back.push(here);
        if self.back.len() > LONGEST {
            self.back.remove(0);
        }
    }
    pub fn back(&mut self, here: Place) -> Option<Place> {
        let p = self.back.pop()?;
        self.ahead.push(here);
        Some(p)
    }
    pub fn forward(&mut self, here: Place) -> Option<Place> {
        let p = self.ahead.pop()?;
        self.back.push(here);
        Some(p)
    }
    pub fn can(&self) -> (bool, bool) {
        (!self.back.is_empty(), !self.ahead.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(s: &str) -> Place {
        Place { path: s.into(), scroll: 0.0, focus: None }
    }
    #[test]
    fn there_and_back() {
        let mut h = History::default();
        assert_eq!(h.back(p("a")), None);
        h.leave(p("a"));
        h.leave(p("b"));
        assert_eq!(h.back(p("c")), Some(p("b")));
        assert_eq!(h.back(p("b")), Some(p("a")));
        assert_eq!(h.can(), (false, true));
        assert_eq!(h.forward(p("a")), Some(p("b")));
        h.leave(p("b"));
        assert_eq!(h.can(), (true, false));
    }
}
