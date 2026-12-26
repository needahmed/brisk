//! The program without a window: it does what a script says and paints pictures of it. For tests, and to look at a change.
use crate::app::{Act, App, Button};
use crate::view;
use brisk_core::config::Config;
use brisk_core::select::Mods;
use brisk_draw::Gfx;
use brisk_platform::util;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub struct Stage {
    pub app: App,
    pub w: f32,
    pub h: f32,
    pixels: Vec<u8>,
}
impl Stage {
    pub fn new(start: &str, dark: bool, scale: f32, w: f32, h: f32) -> Stage {
        let look = util::Look { dark, transparency: false, animations: false, accent: Some(0x7c6cf0) };
        let app = App::new(Gfx::new(true).expect("a device"), Config::default(), look, scale);
        let mut s = Stage { app, w, h, pixels: vec![] };
        s.app.open_tab(start);
        s.settle();
        s
    }
    pub fn paint(&mut self) {
        let scale = self.app.scale;
        let a = &mut self.app;
        let gfx = a.gfx.clone();
        self.pixels = gfx.offscreen((self.w * scale) as u32, (self.h * scale) as u32, scale, |p| view::paint(a, p)).expect("a picture");
    }
    /// Until nothing new comes any more.
    pub fn settle(&mut self) {
        let (mut quiet, end) = (Instant::now(), Instant::now() + Duration::from_secs(20));
        self.app.dirty = true;
        while Instant::now() < end {
            // Asked before the messages are read: what is finished by then has been sent.
            let idle = self.app.shelf.idle();
            self.app.pump();
            if std::mem::take(&mut self.app.dirty) {
                self.paint();
                quiet = Instant::now();
            } else if idle
                && quiet.elapsed() > Duration::from_millis(60)
                && self.app.seen().iter().all(|n| self.app.tabs[*n].since.is_none() && self.app.tabs[*n].counts.is_empty())
                && !self.app.tree.waiting()
                && self.app.preview.as_ref().is_none_or(|p| p.shown.is_some())
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }
    /// Wait for what a job brings about.
    #[cfg(test)]
    pub fn until(&mut self, what: impl Fn(&App) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            self.app.pump();
            if what(&self.app) {
                self.settle();
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }
    pub fn key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) {
        self.app.key(k, Mods { ctrl, shift }, false);
        self.settle();
    }
    pub fn type_in(&mut self, s: &str) {
        for c in s.chars() {
            if c == ' ' && self.app.key(VK_SPACE, Mods::default(), false) {
                continue;
            }
            self.app.char(c);
        }
        self.settle();
    }
    /// The middle of an entry, as it was painted.
    pub fn find(&self, name: &str) -> Option<(f32, f32)> {
        let t = self.app.tab();
        let k = t.view.iter().position(|i| &*t.entry(*i).name == name)?;
        let r = self.app.lay.grid.cell(k).offset(self.app.lay.list.x, self.app.lay.list.y - t.scroll.target());
        Some((r.x + 60.0, r.cy()))
    }
    pub fn click(&mut self, x: f32, y: f32, b: Button, twice: bool) {
        self.app.down(x, y, b, Mods::default(), twice);
        self.app.up(x, y);
        self.settle();
    }
    pub fn save(&self, file: &str) {
        let (w, h) = ((self.w * self.app.scale) as usize, (self.h * self.app.scale) as usize);
        std::fs::write(file, png(w, h, &self.pixels)).expect("written");
    }
}

/// `--shot <folder> <file.png> [light] [scale=1.5] [size=1180x760] [step…]`, where a step is `type:text`, `key:down`, `ctrl:a`, `click:name`,
/// `double:name`, `right:name`, `go:folder`, `pin:folder`, `fold:root>folder`, `point:x,y`, `tiles`, `split`, `options` or `all`.
pub fn run(args: &[String]) {
    let [dir, out, rest @ ..] = args else { return eprintln!("--shot <folder> <file.png> [light] [scale=…] [size=…] [step…]") };
    let opt = |k: &str| rest.iter().find_map(|r| r.strip_prefix(k));
    let (w, h) = opt("size=").and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).unwrap_or((1180.0, 760.0));
    let mut s = Stage::new(dir, !rest.iter().any(|r| r == "light"), opt("scale=").and_then(|s| s.parse().ok()).unwrap_or(1.0), w, h);
    for step in rest {
        let (what, with) = step.split_once(':').unwrap_or((step, ""));
        let key = match with {
            "down" => VK_DOWN,
            "up" => VK_UP,
            "enter" => VK_RETURN,
            "space" => VK_SPACE,
            "escape" => VK_ESCAPE,
            "f2" => VK_F2,
            "tab" => VK_TAB,
            k => VIRTUAL_KEY(k.bytes().next().unwrap_or(0).to_ascii_uppercase() as u16),
        };
        match what {
            "tiles" => s.app.act(Act::Tiles(true)),
            "tab" => s.app.open_tab(with),
            "go" => s.app.go(with),
            "pin" => s.app.act(Act::Pin(with.into())),
            "fold" => with.split_once('>').into_iter().for_each(|(root, p)| s.app.fold(root, p)),
            "split" => s.app.act(Act::Split),
            "options" => s.app.act(Act::Options),
            "all" => s.app.act(Act::SelectAll),
            "point" => with.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))).into_iter().for_each(|(x, y)| {
                s.app.moved(x, y, Mods::default());
                s.app.dirty = true;
            }),
            "type" => s.type_in(with),
            "key" => s.key(key, false, false),
            "shift" => s.key(key, false, true),
            "ctrl" => s.key(key, true, false),
            "click" | "double" | "right" => match s.find(with) {
                Some((x, y)) => s.click(x, y, if what == "right" { Button::Right } else { Button::Left }, what == "double"),
                None => eprintln!("no {with} in sight"),
            },
            _ => {}
        }
        s.settle();
    }
    s.save(out);
}

fn png(w: usize, h: usize, bgra: &[u8]) -> Vec<u8> {
    let table: Vec<u32> = (0..256u32).map(|n| (0..8).fold(n, |c, _| if c & 1 == 1 { 0xedb88320 ^ (c >> 1) } else { c >> 1 })).collect();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let crc = kind.iter().chain(data).fold(!0u32, |c, b| table[((c ^ *b as u32) & 255) as usize] ^ (c >> 8));
        out.extend(kind.iter().chain(data));
        out.extend((!crc).to_be_bytes());
    };
    let mut head = vec![];
    head.extend((w as u32).to_be_bytes());
    head.extend((h as u32).to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    chunk(b"IHDR", &head);
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for row in bgra.chunks(w * 4) {
        raw.push(0);
        for p in row.chunks(4) {
            let a = p[3].max(1) as u32;
            raw.extend([2, 1, 0].map(|c| (p[c] as u32 * 255 / a).min(255) as u8));
            raw.push(p[3]);
        }
    }
    // Not compressed: nobody keeps these.
    let mut z = vec![0x78, 1];
    let n = raw.chunks(65535).count();
    for (i, c) in raw.chunks(65535).enumerate() {
        z.push((i + 1 == n) as u8);
        z.extend((c.len() as u16).to_le_bytes());
        z.extend((!(c.len() as u16)).to_le_bytes());
        z.extend(c);
    }
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), x| {
        let a = (a + *x as u32) % 65521;
        (a, (b + a) % 65521)
    });
    z.extend((b << 16 | a).to_be_bytes());
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}
