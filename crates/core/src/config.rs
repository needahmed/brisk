//! What is remembered from one start to the next: plain lines of `key = value`, to be edited by hand if need be.
use crate::sort::{By, Order};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    /// Left, top, width and height in pixels.
    pub window: Option<[i32; 4]>,
    pub maximized: bool,
    pub grid: bool,
    pub hidden: bool,
    pub order: Order,
    /// Two folders side by side.
    pub split: bool,
    /// How wide the side bar is, if somebody has pulled at it.
    pub side: Option<u16>,
    pub pins: Vec<String>,
}

const BY: [(&str, By); 4] = [("name", By::Name), ("modified", By::Modified), ("type", By::Kind), ("size", By::Size)];

impl Config {
    /// A line that makes no sense is passed over; the others still count.
    pub fn read(s: &str) -> Config {
        let mut c = Config::default();
        for (k, v) in s.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim(), v.trim())) {
            match k {
                "window" => {
                    let n: Vec<i32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    c.window = n.try_into().ok().filter(|w: &[i32; 4]| w[2] >= 200 && w[3] >= 200);
                }
                "maximized" => c.maximized = v == "true",
                "grid" => c.grid = v == "true",
                "hidden" => c.hidden = v == "true",
                "sort" => c.order.by = BY.iter().find(|b| b.0 == v).map_or(By::Name, |b| b.1),
                "split" => c.split = v == "true",
                "side" => c.side = v.parse().ok(),
                "descending" => c.order.desc = v == "true",
                "pin" if !v.is_empty() => c.pins.push(v.into()),
                _ => {}
            }
        }
        c
    }
    pub fn write(&self) -> String {
        let mut s = String::new();
        if let Some([x, y, w, h]) = self.window {
            s += &format!("window = {x}, {y}, {w}, {h}\n");
        }
        let by = BY.iter().find(|b| b.1 == self.order.by).unwrap().0;
        s += &format!("maximized = {}\ngrid = {}\nhidden = {}\nsort = {by}\ndescending = {}\n", self.maximized, self.grid, self.hidden, self.order.desc);
        s += &format!("split = {}\n", self.split);
        if let Some(w) = self.side {
            s += &format!("side = {w}\n");
        }
        self.pins.iter().for_each(|p| s += &format!("pin = {p}\n"));
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_written_can_be_read() {
        let c = Config {
            window: Some([-1200, 40, 1100, 700]),
            maximized: true,
            grid: true,
            hidden: true,
            order: Order { by: By::Size, desc: true },
            split: true,
            side: Some(300),
            pins: vec![r"C:\a = b".into(), r"D:\x".into()],
        };
        assert_eq!(Config::read(&c.write()), c);
        assert_eq!(Config::read(&Config::default().write()), Config::default());
    }
    #[test]
    fn nonsense_is_passed_over() {
        let c = Config::read("window = 1, 2\nsort = colour\n===\nhidden = true\nwindow = 0,0,5,5\n");
        assert_eq!(c, Config { hidden: true, ..Default::default() });
    }
}
