//! Our own menu: there at once, because nobody is asked what to put in it.
use crate::app::Act;
use brisk_draw::{rect, Rect};

pub struct Item {
    pub glyph: char,
    pub text: &'static str,
    pub keys: &'static str,
    pub act: Act,
    /// This is how it is now.
    pub lit: bool,
}
impl Item {
    pub fn new(glyph: char, text: &'static str, keys: &'static str, act: Act) -> Item {
        Item { glyph, text, keys, act, lit: false }
    }
    pub fn lit(self, lit: bool) -> Item {
        Item { lit, ..self }
    }
    pub fn line() -> Item {
        Item { glyph: ' ', text: "", keys: "", act: Act::Nothing, lit: false }
    }
    pub fn is_line(&self) -> bool {
        self.act == Act::Nothing
    }
    pub fn height(&self) -> f32 {
        if self.is_line() {
            9.0
        } else {
            32.0
        }
    }
}

pub struct Menu {
    pub items: Vec<Item>,
    at: (f32, f32),
    /// The one the keyboard is on.
    pub on: Option<usize>,
}

pub const PAD: f32 = 5.0;
/// Left and right of an entry, for its picture, and for the tick.
pub const INSET: f32 = 10.0;
pub const GLYPH: f32 = 28.0;
pub const TICK: f32 = 20.0;
/// The size of the text, and of the keys beside it.
pub const TEXT: f32 = 13.0;
pub const KEYS: f32 = 11.0;

impl Menu {
    pub fn new(items: Vec<Item>, x: f32, y: f32) -> Menu {
        Menu { items, at: (x, y), on: None }
    }
    pub fn step(&mut self, by: isize) {
        let n = self.items.len() as isize;
        let mut i = self.on.map_or(if by > 0 { -1 } else { n }, |i| i as isize);
        for _ in 0..n {
            i = (i + by).rem_euclid(n);
            if !self.items[i as usize].is_line() {
                self.on = Some(i as usize);
                return;
            }
        }
    }
    /// In a low window everything moves closer together, so that the last entry can still be reached.
    pub fn squeeze(&self, room: Rect) -> f32 {
        ((room.h - 12.0 - 2.0 * PAD) / self.items.iter().map(Item::height).sum::<f32>()).min(1.0)
    }
    /// Whether one of them has a tick. Then all leave room for it.
    pub fn ticks(&self) -> bool {
        self.items.iter().any(|i| i.lit)
    }
    /// As wide as its longest entry needs. `long` tells how long a text of some size is.
    pub fn width(&self, long: impl Fn(&str, f32) -> f32) -> f32 {
        let keys = |i: &Item| if i.keys.is_empty() { 0.0 } else { 18.0 + long(i.keys, KEYS) };
        let widest = self.items.iter().map(|i| long(i.text, TEXT) + keys(i)).fold(0.0, f32::max);
        (2.0 * (PAD + INSET) + GLYPH + if self.ticks() { TICK } else { 0.0 } + widest + 2.0).ceil().max(256.0)
    }
    /// Beside the pointer, but inside the window.
    pub fn place(&self, w: f32, room: Rect) -> Rect {
        let h = self.items.iter().map(Item::height).sum::<f32>() * self.squeeze(room) + 2.0 * PAD;
        let x = if self.at.0 + w > room.right() - 6.0 { self.at.0 - w } else { self.at.0 };
        rect(x.min(room.right() - w - 6.0).max(6.0), self.at.1.min(room.bottom() - h - 6.0).max(6.0), w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_pass_over_lines() {
        let mut m = Menu::new(vec![Item::new(' ', "a", "", Act::Open), Item::line(), Item::new(' ', "b", "", Act::Cut)], 390.0, 290.0);
        m.step(1);
        m.step(1);
        assert_eq!(m.on, Some(2));
        m.step(1);
        assert_eq!(m.on, Some(0));
        m.step(-1);
        assert_eq!(m.on, Some(2));
        let r = m.place(200.0, rect(0.0, 0.0, 400.0, 300.0));
        assert!(r.x >= 0.0 && r.right() <= 400.0 && r.bottom() <= 300.0);
        // Room for the longest text with its keys, and for ticks as soon as there is one.
        let long = |s: &str, size: f32| s.len() as f32 * size;
        assert_eq!(m.width(long), 256.0);
        m.items.push(Item::new(' ', "a text of 23 characters", "Ctrl", Act::Cut));
        let w = m.width(long);
        assert!(w >= 23.0 * TEXT + 4.0 * KEYS + GLYPH + 2.0 * (PAD + INSET));
        m.items[0].lit = true;
        assert_eq!(m.width(long), w + TICK);
        let low = rect(0.0, 0.0, 400.0, 60.0);
        assert!(m.squeeze(low) < 1.0 && m.place(200.0, low).bottom() <= 60.0);
    }
}
