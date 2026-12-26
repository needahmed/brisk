//! Where things are in the list. Rows are a grid with one column.
use brisk_draw::{rect, Rect};
use std::ops::Range;

pub const ROW: f32 = 30.0;
const TILE: (f32, f32) = (116.0, 128.0);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grid {
    pub cols: usize,
    w: f32,
    h: f32,
    pub n: usize,
}

impl Grid {
    pub fn new(tiles: bool, width: f32, n: usize) -> Grid {
        if tiles {
            let cols = ((width / TILE.0) as usize).max(1);
            Grid { cols, w: width / cols as f32, h: TILE.1, n }
        } else {
            Grid { cols: 1, w: width, h: ROW, n }
        }
    }
    pub fn height(&self) -> f32 {
        self.n.div_ceil(self.cols.max(1)) as f32 * self.h
    }
    /// The place of the `k`th, from the top of the list.
    pub fn cell(&self, k: usize) -> Rect {
        rect((k % self.cols) as f32 * self.w, (k / self.cols) as f32 * self.h, self.w, self.h)
    }
    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        if x < 0.0 || y < 0.0 || self.n == 0 || x >= self.w * self.cols as f32 {
            return None;
        }
        let k = (y / self.h) as usize * self.cols + (x / self.w) as usize;
        (k < self.n).then_some(k)
    }
    /// What can be seen between two heights.
    pub fn seen(&self, y0: f32, y1: f32) -> Range<usize> {
        if self.n == 0 {
            return 0..0;
        }
        let first = (y0.max(0.0) / self.h) as usize * self.cols;
        let last = ((y1.max(0.0) / self.h) as usize + 1) * self.cols;
        first.min(self.n)..last.min(self.n)
    }
    /// What a rectangle drawn with the pointer touches.
    pub fn touched(&self, r: Rect) -> impl Iterator<Item = usize> + '_ {
        self.seen(r.y, r.bottom()).filter(move |k| {
            let c = self.cell(*k);
            c.x < r.right() && c.right() > r.x && c.y < r.bottom() && c.bottom() > r.y
        })
    }
    /// Rows that fit in a height.
    pub fn page(&self, h: f32) -> usize {
        ((h / self.h) as usize).max(1) * self.cols
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rows() {
        let g = Grid::new(false, 500.0, 100);
        assert_eq!((g.height(), g.at(10.0, 65.0), g.at(10.0, 3000.0), g.at(-1.0, 5.0)), (3000.0, Some(2), None, None));
        assert_eq!(g.seen(45.0, 100.0), 1..4);
        assert_eq!(g.touched(rect(0.0, 31.0, 5.0, 30.0)).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(Grid::new(false, 500.0, 0).seen(0.0, 500.0), 0..0);
    }
    #[test]
    fn tiles() {
        let g = Grid::new(true, 500.0, 10);
        assert_eq!((g.cols, g.height()), (4, 384.0));
        assert_eq!(g.at(499.0, 5.0), Some(3));
        assert_eq!(g.at(499.0, 300.0), None);
        for k in 0..10 {
            let c = g.cell(k);
            assert_eq!(g.at(c.cx(), c.cy()), Some(k));
        }
        assert_eq!(Grid::new(true, 20.0, 3).cols, 1);
    }
}
