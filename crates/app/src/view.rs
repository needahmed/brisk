//! What it looks like. One pass paints everything and writes down on the way what can be clicked, so the two
//! can never disagree.
use crate::app::{Act, App, Field, Layout, Shown, Spot, ICON, PATIENCE, THUMB};
use crate::batch::Batch;
use crate::grid::Grid;
use crate::jobs::{Want, MOST};
use crate::menu;
use crate::sizes;
use brisk_core::edit::TextBox;
use brisk_core::sort::By;
use brisk_core::{fmt, path};
use brisk_draw::{rect, Align, Bitmap, Color, Painter, Palette, Rect, TextStyle};
use brisk_platform::dir::Fault;
use brisk_platform::util;
use std::rc::Rc;
use std::time::Instant;

pub mod g {
    //! Glyphs of Segoe Fluent Icons.
    use brisk_platform::drives::Kind;
    pub const BACK: char = '\u{E72B}';
    pub const FORWARD: char = '\u{E72A}';
    pub const UP: char = '\u{E74A}';
    pub const REFRESH: char = '\u{E72C}';
    pub const SEARCH: char = '\u{E721}';
    pub const ADD: char = '\u{E710}';
    pub const CLOSE: char = '\u{E711}';
    pub const RIGHT: char = '\u{E76C}';
    pub const CHEVRON_UP: char = '\u{E70E}';
    pub const CHEVRON_DOWN: char = '\u{E70D}';
    pub const ROWS: char = '\u{EA37}';
    pub const TILES: char = '\u{F0E2}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const FOLDER_NEW: char = '\u{E8F4}';
    pub const FILE: char = '\u{E8A5}';
    pub const PASTE: char = '\u{E77F}';
    pub const UNDO: char = '\u{E7A7}';
    pub const CHECK: char = '\u{E8B3}';
    pub const DONE: char = '\u{E73E}';
    pub const HIDE: char = '\u{ED1A}';
    pub const SEE: char = '\u{E7B3}';
    pub const EYE: char = '\u{E890}';
    pub const OPEN: char = '\u{E8E5}';
    pub const OPEN_WITH: char = '\u{E7AC}';
    pub const TAB: char = '\u{E8A7}';
    pub const PIN: char = '\u{E718}';
    pub const UNPIN: char = '\u{E77A}';
    pub const CUT: char = '\u{E8C6}';
    pub const COPY: char = '\u{E8C8}';
    pub const LINK: char = '\u{E71B}';
    pub const RENAME: char = '\u{E8AC}';
    pub const DELETE: char = '\u{E74D}';
    pub const TERMINAL: char = '\u{E756}';
    pub const INFO: char = '\u{E946}';
    pub const MORE: char = '\u{E712}';
    pub const WARNING: char = '\u{E7BA}';
    /// Two halves of a window.
    pub const HALVES: char = '\u{E89A}';
    pub const ACROSS: char = '\u{E8AB}';
    pub const SIZE: char = '\u{E9D9}';
    pub const ARROW: char = '\u{E72A}';
    pub const DRIVE: char = '\u{EDA2}';
    pub const USB: char = '\u{E88E}';
    pub const NETWORK: char = '\u{E968}';
    pub const DISC: char = '\u{E958}';
    pub const CLOUD: char = '\u{E753}';
    pub const MINIMIZE: char = '\u{E921}';
    pub const MAXIMIZE: char = '\u{E922}';
    pub const RESTORE: char = '\u{E923}';
    pub const SHUT: char = '\u{E8BB}';
    pub fn place(name: &str) -> char {
        match name {
            "Home" => '\u{E80F}',
            "Desktop" => '\u{E7F4}',
            "Downloads" => '\u{E896}',
            "Documents" => FILE,
            "Pictures" => '\u{E8B9}',
            "Music" => '\u{E8D6}',
            "Videos" => '\u{E714}',
            _ => FOLDER,
        }
    }
    pub fn drive(kind: Kind) -> char {
        match kind {
            Kind::Fixed => DRIVE,
            Kind::Removable => USB,
            Kind::Network => NETWORK,
            Kind::Disc => DISC,
            Kind::Cloud => CLOUD,
        }
    }
}
/// What stands for a folder: if it is in the side bar the same as there.
fn mark(a: &App, p: &str) -> char {
    let place = a.places.iter().find(|x| x.path == p).map(|x| g::place(x.name));
    let drive = a.drives.iter().find(|d| d.path == p).map(|d| g::drive(d.kind));
    // A whole server, or a folder it shares, is what a network drive is without a letter.
    let shared = path::remote(p) && path::disk(p) == p;
    place.or(drive).unwrap_or(if shared { g::NETWORK } else { g::FOLDER })
}

/// The size of names, and of what is typed.
pub const TEXT: f32 = 13.0;
pub const TABS: f32 = 42.0;
const TOOLS: f32 = 46.0;
const SIDE: f32 = 212.0;
/// Neither half of the window gets narrower than this. Below, only the one in use is shown.
const HALF: f32 = 230.0;
const HEAD: f32 = 30.0;
const STATUS: f32 = 28.0;
pub const CAPTION: f32 = 46.0;

struct Ui<'a, 'p> {
    p: &'a mut Painter<'p>,
    c: Palette,
    spots: Vec<Spot>,
    fields: Vec<(Field, Rect, f32)>,
}

impl Ui<'_, '_> {
    fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, TextStyle { size, weight, align: Align::Left, color, wrap: false, mono: false });
    }
    fn aligned(&self, s: &str, r: Rect, size: f32, color: Color, align: Align) {
        self.p.text(s, r, TextStyle { size, weight: 400, align, color, wrap: false, mono: false });
    }
    fn spot(&mut self, r: Rect, act: Act) {
        self.spots.push(Spot { r, act });
    }
    /// The light under the pointer.
    fn glow(&self, a: &App, r: Rect, q: f32, act: &Act) {
        if a.presses(act) {
            self.p.fill(r, q, self.c.press);
        } else if a.hovers(r) && !a.covered() {
            self.p.fill(r, q, self.c.glow);
        }
    }
    fn button(&mut self, a: &App, r: Rect, glyph: char, size: f32, act: Act, can: bool) {
        if can {
            self.glow(a, r, 6.0, &act);
            self.spot(r, act);
        }
        self.p.icon(glyph, r, size, if can { self.c.dim } else { self.c.faint.alpha(self.c.faint.a * 0.5) });
    }
    /// A line of text being typed. Where the caret leaves the field, the text moves.
    fn field(&mut self, f: Field, t: &TextBox, r: Rect, on: bool) {
        let text = t.text();
        let caret = self.p.measure(&t.before(t.caret()), TEXT, 400);
        let shift = if on { (caret - r.w + 2.0).max(0.0) } else { 0.0 };
        let x = r.x - shift;
        self.p.clip(r.inset(-1.0, 0.0));
        let line = rect(r.x, r.cy() - 9.0, r.w, 18.0);
        let (from, to) = t.range();
        if on && from != to {
            let (x0, x1) = (self.p.measure(&t.before(from), TEXT, 400), self.p.measure(&t.before(to), TEXT, 400));
            self.p.fill(rect(x + x0, line.y, x1 - x0, line.h), 3.0, self.c.accent.alpha(0.4));
        }
        self.text(&text, rect(x, r.y, shift + r.w + 2000.0, r.h), TEXT, 400, self.c.text);
        if on {
            self.p.fill(rect(x + caret, line.y, 1.5, line.h), 0.0, self.c.accent);
        }
        self.p.unclip();
        self.fields.push((f, r.inset(-6.0, 0.0), x));
    }
}
/// On a dark ground a shadow has to be deeper to be seen at all.
fn shade(c: &Palette) -> f32 {
    if c.dark {
        1.6
    } else {
        0.6
    }
}

pub fn paint(a: &mut App, p: &mut Painter) {
    let mut u = Ui { p, c: a.pal, spots: vec![], fields: vec![] };
    let all = u.p.area();
    if !a.look.transparency {
        u.p.fill(all, 0.0, a.pal.solid);
    }
    let mut room = all;
    let strip = room.cut_top(TABS);
    tabs(&mut u, a, strip);
    let bar = room.cut_top(TOOLS);
    a.frame.width = all.w;
    tools(&mut u, a, bar);
    if room.w > 640.0 {
        let r = room.cut_left(a.cfg.side.map_or(SIDE, |s| s as f32).min(all.w * 0.45));
        side(&mut u, a, r);
    } else {
        (a.frame.side, a.frame.edge) = Default::default();
        room.cut_left(8.0);
    }
    room.cut_right(8.0);
    room.cut_bottom(8.0);
    let mut want = vec![];
    if a.other().is_some() && room.w >= 2.0 * HALF + 8.0 {
        let halves = room.columns(2, 8.0);
        let (mine, far) = if a.right { (halves[1], halves[0]) } else { (halves[0], halves[1]) };
        a.aside(|a| sheet(&mut u, a, far, &mut want, true));
        sheet(&mut u, a, mine, &mut want, true);
    } else {
        a.far = Layout::default();
        sheet(&mut u, a, room, &mut want, false);
    }
    if let Some(t) = &a.toast {
        toast(&mut u, a, t, room);
    }
    if a.preview.is_some() {
        preview(&mut u, a, all);
    }
    if let Some(mut b) = a.batch.take() {
        batch(&mut u, a, &mut b, all);
        a.batch = Some(b);
    }
    if let Some(m) = &a.menu {
        menu(&mut u, a, m, all);
    }
    (a.spots, a.fields) = (u.spots, u.fields);
    a.shelf.want(want);
}

fn tabs(u: &mut Ui, a: &mut App, mut r: Rect) {
    let c = u.c;
    for (glyph, act) in [(g::SHUT, Act::Close), (if a.maximized { g::RESTORE } else { g::MAXIMIZE }, Act::Maximize), (g::MINIMIZE, Act::Minimize)] {
        let mut b = r.cut_right(CAPTION);
        b.h = 32.0;
        if act == Act::Maximize {
            a.frame.maximize = b;
        }
        let close = act == Act::Close;
        let over = a.hovers(b) && !a.covered();
        if over {
            u.p.fill(b, 0.0, if close { brisk_draw::color::rgb(0xc42b1c) } else { c.glow });
        }
        u.p.icon(glyph, b, 10.0, if close && over { Color::WHITE } else { c.text });
        u.spot(b, act);
    }
    r.cut_left(8.0);
    r.cut_right(60.0);
    let n = a.tabs.len() as f32;
    let w = ((r.w - 36.0) / n).clamp(48.0, 220.0);
    for (i, t) in a.tabs.iter().enumerate() {
        let b = rect(r.x + i as f32 * w, 7.0, w - 4.0, TABS - 10.0);
        if b.right() > r.right() {
            break;
        }
        let on = i == a.on;
        if on {
            u.p.fill(b, 8.0, c.press);
        } else {
            // The other half of the window is as good as open, too.
            if Some(t.id) == a.beside {
                u.p.fill(b, 8.0, c.well);
            }
            u.glow(a, b, 8.0, &Act::Tab(i));
        }
        u.spot(b, Act::Tab(i));
        let mut s = b.inset(10.0, 0.0);
        let x = s.cut_right(18.0);
        if a.target.as_ref().is_some_and(|d| d.item.is_none() && d.path == t.path) && a.hovers(b) {
            u.p.stroke(b, 8.0, 1.5, c.accent);
        }
        let glyph = if t.search.is_some() { g::SEARCH } else { mark(a, &t.path) };
        u.p.icon(glyph, s.cut_left(16.0), 13.0, if on { c.accent } else { c.dim });
        s.cut_left(7.0);
        u.text(&t.title(), s, 12.5, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
        if on || a.hovers(b) {
            let x = x.center(20.0, 20.0);
            u.button(a, x, g::CLOSE, 9.0, Act::CloseTab(i), true);
        }
    }
    let plus = rect(r.x + (n * w).min(r.w - 32.0), 9.0, 28.0, 28.0);
    u.button(a, plus, g::ADD, 11.0, Act::NewTab, true);
}

fn tools(u: &mut Ui, a: &mut App, r: Rect) {
    let c = u.c;
    let mut r = r.inset(10.0, 5.0);
    let more = r.cut_right(36.0).center(32.0, 32.0);
    a.frame.options = more;
    let a = &*a;
    let t = a.tab();
    u.button(a, more, g::MORE, 14.0, Act::Options, true);
    let (back, ahead) = t.history.can();
    for (glyph, act, can) in
        [(g::BACK, Act::Back, back), (g::FORWARD, Act::Forward, ahead), (g::UP, Act::Up, path::parent(&t.path).is_some()), (g::REFRESH, Act::Refresh, true)]
    {
        let b = r.cut_left(36.0);
        u.button(a, b.center(32.0, 32.0), glyph, 14.0, act, can);
    }
    r.cut_left(6.0);
    // In a narrow window the menu has to do.
    let mut views = r.cut_right(if r.w > 560.0 { 108.0 } else { 0.0 });
    for (glyph, act, on) in [(g::ROWS, Act::Tiles(false), !a.cfg.grid), (g::TILES, Act::Tiles(true), a.cfg.grid), (g::HALVES, Act::Split, a.beside.is_some())] {
        if views.w <= 0.0 {
            break;
        }
        let b = views.cut_left(36.0).center(32.0, 32.0);
        if on {
            u.p.fill(b, 6.0, c.well);
        }
        u.button(a, b, glyph, 14.0, act, true);
    }
    r.cut_right(8.0);
    // The filter
    let mut f = r.cut_right((r.w * 0.32).clamp(120.0, 260.0));
    r.cut_right(8.0);
    let on = a.typing == Some(Field::Filter);
    u.p.fill(f, 8.0, c.well);
    if on {
        u.p.stroke(f, 8.0, 1.5, c.accent);
    } else {
        u.glow(a, f, 8.0, &Act::Filter);
    }
    u.spot(f, Act::Filter);
    f.cut_left(10.0);
    u.p.icon(g::SEARCH, f.cut_left(16.0), 13.0, c.dim);
    f.cut_left(8.0);
    let busy = !t.filter.is_empty() || t.search.is_some();
    let x = f.cut_right(30.0);
    if busy {
        u.button(a, x.center(22.0, 22.0), g::CLOSE, 9.0, Act::ClearFilter, true);
    }
    match &t.search {
        Some((q, _)) => u.text(q, f, TEXT, 400, c.text),
        None => {
            if t.filter.is_empty() {
                u.text("Type to filter", f, TEXT, 400, c.faint);
            }
            u.field(Field::Filter, &t.filter, f, on);
        }
    }
    // The address
    u.p.fill(r, 8.0, c.well);
    if a.typing == Some(Field::Address) {
        u.p.stroke(r, 8.0, 1.5, c.accent);
        u.field(Field::Address, &a.address, r.inset(12.0, 0.0), true);
        return;
    }
    u.spot(r, Act::Address);
    let steps = path::crumbs(&t.path);
    let label = |i: usize| -> String {
        let (name, p) = &steps[i];
        match a.drives.iter().find(|d| i == 0 && d.path == *p) {
            Some(d) if steps.len() == 1 => d.name(),
            _ => name.clone(),
        }
    };
    let widths: Vec<f32> = (0..steps.len()).map(|i| u.p.measure(&label(i), TEXT, if i + 1 == steps.len() { 600 } else { 400 }) + 18.0).collect();
    let mut from = 0;
    while from + 1 < steps.len() && widths[from..].iter().map(|w| w + 14.0).sum::<f32>() > r.w - 40.0 {
        from += 1;
    }
    let mut x = r.x + 5.0;
    if from > 0 {
        let b = rect(x, r.y + 4.0, 24.0, r.h - 8.0);
        let act = Act::Go(steps[from - 1].1.clone());
        u.glow(a, b, 6.0, &act);
        u.aligned("…", b, TEXT, c.dim, Align::Center);
        u.spot(b, act);
        x += 26.0;
    }
    for i in from..steps.len() {
        let last = i + 1 == steps.len();
        let b = rect(x, r.y + 4.0, widths[i].min(r.right() - x - 5.0), r.h - 8.0);
        let act = Act::Go(steps[i].1.clone());
        let held = a.target.as_ref().is_some_and(|t| t.item.is_none() && t.path == steps[i].1) && !last;
        if held {
            u.p.fill(b, 6.0, c.chosen);
        } else {
            u.glow(a, b, 6.0, &act);
        }
        u.text(&label(i), b.inset(8.0, 0.0), TEXT, if last { 600 } else { 400 }, if last { c.text } else { c.dim });
        u.spot(b, act);
        x = b.right();
        if !last {
            u.p.icon(g::RIGHT, rect(x, r.y, 14.0, r.h), 8.0, c.faint);
            x += 14.0;
        }
    }
}

/// A line of the side bar: a place, or a folder unfolded below one.
struct Line<'a> {
    glyph: char,
    name: &'a str,
    path: &'a str,
    /// The place it hangs from.
    root: &'a str,
    depth: usize,
    h: f32,
    open: bool,
    leaf: bool,
}

fn side(u: &mut Ui, a: &mut App, r: Rect) {
    let c = u.c;
    a.frame.side = r;
    a.frame.edge = rect(r.right() - 5.0, r.y, 8.0, r.h);
    if a.on_edge() {
        u.p.fill(rect(r.right() - 2.0, r.y + 6.0, 2.0, r.h - 20.0), 1.0, c.faint);
    }
    let room = r.inset(8.0, 4.0);
    let top = a.side_scroll.value(Instant::now()).clamp(0.0, a.side_reach);
    u.p.clip(room);
    let mut s = rect(room.x, room.y - top, room.w, f32::MAX);
    for p in &a.places {
        limb(u, a, room, &mut s, g::place(p.name), p.name, &p.path, 30.0);
    }
    if !a.cfg.pins.is_empty() {
        s.y += 8.0;
        u.text("Pinned", line(&mut s, 24.0).inset(12.0, 0.0), 11.5, 600, c.faint);
        for p in &a.cfg.pins {
            limb(u, a, room, &mut s, mark(a, p), path::name(p), p, 30.0);
        }
    }
    s.y += 8.0;
    u.text("Drives", line(&mut s, 24.0).inset(12.0, 0.0), 11.5, 600, c.faint);
    for d in &a.drives {
        let b = limb(u, a, room, &mut s, g::drive(d.kind), &d.name(), &d.path, if d.total > 0 { 56.0 } else { 30.0 });
        if d.total > 0 {
            let used = 1.0 - d.free as f32 / d.total as f32;
            let track = rect(b.x + 46.0, b.y + 30.0, b.w - 58.0, 4.0);
            u.p.fill(track, 2.0, c.well);
            u.p.fill(rect(track.x, track.y, track.w * used, 4.0), 2.0, if used > 0.9 { c.bad } else { c.accent });
            u.text(&format!("{} free of {}", fmt::size(d.free), fmt::size(d.total)), rect(track.x, track.bottom() + 2.0, track.w, 16.0), 11.0, 400, c.faint);
        }
    }
    u.p.unclip();
    let all = s.y + top - room.y;
    let reach = (all - room.h).max(0.0);
    if a.side_scroll.target() > reach {
        a.side_scroll.set(reach);
        a.dirty = true;
    }
    a.side_reach = reach;
    if reach > 0.0 && a.hovers(r) && !a.covered() {
        let h = (room.h * room.h / all).max(28.0);
        u.p.fill(rect(r.right() - 7.0, room.y + (room.h - h) * top / reach, 3.0, h), 1.5, c.faint);
    }
}
fn line(s: &mut Rect, h: f32) -> Rect {
    s.y += h;
    rect(s.x, s.y - h, s.w, h)
}
/// A place, and all that is unfolded below it.
#[allow(clippy::too_many_arguments)]
fn limb(u: &mut Ui, a: &App, room: Rect, s: &mut Rect, glyph: char, name: &str, p: &str, h: f32) -> Rect {
    let (hidden, open) = (a.cfg.hidden, a.tree.is_open(p, p));
    let b = twig(u, a, room, s, Line { glyph, name, path: p, root: p, depth: 0, h, open, leaf: a.tree.leaf(p, hidden) });
    let mut below = vec![];
    a.tree.below(p, p, hidden, 1, &mut below);
    for k in &below {
        twig(u, a, room, s, Line { glyph: g::FOLDER, name: &k.name, path: &k.path, root: p, depth: k.depth, h: 28.0, open: k.open, leaf: k.leaf });
    }
    b
}
fn twig(u: &mut Ui, a: &App, room: Rect, s: &mut Rect, l: Line) -> Rect {
    let c = u.c;
    let b = line(s, l.h);
    // Only what can be seen can be clicked.
    let y = b.y.max(room.y);
    let seen = rect(b.x, y, b.w, b.bottom().min(room.bottom()) - y);
    if seen.h <= 0.0 {
        return b;
    }
    let act = Act::Go(l.path.into());
    let held = a.target.as_ref().is_some_and(|t| t.item.is_none() && t.path == l.path);
    let on = l.path == a.tab().path;
    if on || held {
        u.p.fill(b, 6.0, if held { c.chosen } else { c.well });
    } else if a.hovers(seen) || a.presses(&act) {
        u.glow(a, b, 6.0, &act);
    }
    if on {
        u.p.fill(rect(b.x, b.cy() - 8.0, 3.0, 16.0), 1.5, c.accent);
    }
    u.spot(seen, act);
    let first = l.h.min(30.0);
    let mut t = rect(b.x + 4.0 + l.depth as f32 * 14.0, b.y, 0.0, first);
    t.w = b.right() - 8.0 - t.x;
    let turn = t.cut_left(16.0);
    if !l.leaf && turn.y >= room.y - first && (l.open || a.hovers(room) && !a.covered()) {
        u.p.icon(if l.open { g::CHEVRON_DOWN } else { g::RIGHT }, turn, 8.0, if a.hovers(turn) && a.hovers(seen) { c.text } else { c.faint });
        u.spot(rect(turn.x - 2.0, seen.y, 18.0, seen.h.min(first)), Act::Fold(l.root.into(), l.path.into()));
    }
    u.p.icon(l.glyph, t.cut_left(16.0), if l.depth > 0 { 12.5 } else { 14.0 }, if on { c.accent } else { c.dim });
    t.cut_left(8.0);
    u.text(l.name, t, TEXT, if on { 600 } else { 400 }, c.text);
    b
}

/// How wide the columns after the name are; 0 where there is no room.
fn columns(w: f32) -> [f32; 3] {
    [if w > 380.0 { 142.0 } else { 0.0 }, if w > 600.0 { 158.0 } else { 0.0 }, if w > 280.0 { 84.0 } else { 0.0 }]
}

/// One folder. If there are two, each says what it is, and the one in use has a rim.
fn sheet(u: &mut Ui, a: &mut App, r: Rect, want: &mut Vec<Want>, two: bool) {
    let c = u.c;
    u.p.fill(r, 10.0, c.sheet);
    u.p.stroke(r, 10.0, 1.0, if two && !a.asleep { c.accent.alpha(0.55) } else { c.line });
    let mut s = r;
    if two {
        let mut h = s.cut_top(HEAD).inset(14.0, 0.0);
        u.p.icon(mark(a, &a.tab().path), h.cut_left(16.0), 12.5, if a.asleep { c.dim } else { c.accent });
        h.cut_left(8.0);
        let (name, up) = (a.tab().title(), path::parent(&a.tab().path).unwrap_or_default());
        let w = u.p.measure(&name, 12.5, 600) + 10.0;
        u.text(&name, h.cut_left(w), 12.5, 600, if a.asleep { c.dim } else { c.text });
        u.text(&up, h, 11.5, 400, c.faint);
        u.p.fill(rect(r.x + 1.0, s.y - 1.0, r.w - 2.0, 1.0), 0.0, c.line);
    }
    let mut foot = s.cut_bottom(STATUS);
    u.p.fill(rect(foot.x + 1.0, foot.y, foot.w - 2.0, 1.0), 0.0, c.line);
    foot = foot.inset(14.0, 0.0);
    status(u, a, foot);
    let deep = a.tab().search.is_some();
    if !a.cfg.grid {
        let mut h = s.cut_top(HEAD).inset(10.0, 0.0);
        let cols = columns(h.w);
        let size = h.cut_right(cols[2]);
        let kind = h.cut_right(cols[1]);
        let when = h.cut_right(cols[0]);
        h.cut_left(34.0);
        for (b, by, name) in
            [(h, By::Name, "Name"), (when, By::Modified, "Modified"), (kind, By::Kind, if deep { "Folder" } else { "Type" }), (size, By::Size, "Size")]
        {
            if b.w <= 0.0 {
                continue;
            }
            let act = Act::Sort(by);
            u.glow(a, rect(b.x - 6.0, b.y + 3.0, b.w - 2.0, b.h - 6.0), 5.0, &act);
            let on = a.cfg.order.by == by;
            let w = u.p.measure(name, 12.0, 400);
            let right = by == By::Size;
            let label = if right { rect(b.x, b.y, b.w - 10.0, b.h) } else { b };
            u.aligned(name, label, 12.0, if on { c.text } else { c.dim }, if right { Align::Right } else { Align::Left });
            if on {
                let x = if right { label.right() - w - 16.0 } else { b.x + w + 4.0 };
                u.p.icon(if a.cfg.order.desc { g::CHEVRON_DOWN } else { g::CHEVRON_UP }, rect(x, b.y, 12.0, b.h), 8.0, c.dim);
            }
            u.spot(b, act);
        }
        u.p.fill(rect(r.x + 1.0, s.y - 1.0, r.w - 2.0, 1.0), 0.0, c.line);
    }
    let list = rect(s.x + 5.0, s.y + 1.0, s.w - 10.0, s.h - 1.0);
    let inner = rect(list.x, list.y, list.w - 8.0, list.h);
    let grid = Grid::new(a.cfg.grid, inner.w, a.tab().view.len());
    a.lay = Layout { pane: r, list: inner, grid, bar: None };
    // The list may have become shorter since.
    let reach = a.reach();
    if a.tab().scroll.target() > reach {
        a.tab_mut().scroll.set(reach);
    }
    let top = a.tab().scroll.value(Instant::now()).clamp(0.0, reach);
    let late = a.tab().since.is_some_and(|s| s.elapsed() >= PATIENCE) && a.tab().search.is_none() && a.tab().dir != a.tab().path;
    if late || a.tab().view.is_empty() {
        empty(u, a, list, late);
        return;
    }
    u.p.clip(list);
    let now = util::now();
    let cells: Vec<usize> = grid.seen(top, top + inner.h).collect();
    for k in cells {
        let i = a.tab().view[k];
        let r = grid.cell(k).offset(inner.x, inner.y - top + 3.0);
        if a.cfg.grid {
            tile(u, a, i, r, want);
        } else {
            row(u, a, i, r, deep, &now, want);
        }
    }
    if let Some(b) = a.band {
        let b = b.offset(inner.x, inner.y - top);
        u.p.fill(b, 3.0, c.accent.alpha(0.14));
        u.p.stroke(b, 3.0, 1.0, c.accent.alpha(0.7));
    }
    u.p.unclip();
    if a.target.as_ref().is_some_and(|t| t.item.is_none() && t.path == a.tab().path) {
        u.p.stroke(r, 10.0, 1.5, c.accent);
    }
    if reach > 0.0 {
        let way = rect(list.right() - 9.0, list.y + 4.0, 10.0, list.h - 8.0);
        let h = (way.h * inner.h / (grid.height() + 8.0)).max(28.0);
        let thumb = rect(way.x, way.y + (way.h - h) * top / reach, way.w, h);
        let near = a.scrolling() || a.hovers(way) && !a.covered();
        let w = if near { 6.0 } else { 3.0 };
        u.p.fill(rect(thumb.right() - w - 1.0, thumb.y, w, thumb.h), w / 2.0, if near { c.dim } else { c.faint });
        a.lay.bar = Some((thumb, way));
    }
}

/// Whether to ask the file itself for its icon. Only few kinds have one of their own.
fn own_icon(ext: &str) -> bool {
    ["exe", "lnk", "ico", "url", "msi", "appref-ms", "cur", "scr"].iter().any(|e| ext.eq_ignore_ascii_case(e))
}
/// The icon and the kind of an entry, or a wish for them.
fn face(a: &App, i: u32, want: &mut Vec<Want>) -> (Option<Rc<Bitmap>>, String) {
    let t = a.tab();
    let e = t.entry(i);
    // Folders with a picture of their own are marked as read-only or system.
    let real = !e.away() && if e.is_dir() { e.attrs & 0x5 != 0 } else { own_icon(e.ext()) };
    let key = if real {
        t.path_of(i)
    } else if e.is_dir() {
        "folder".into()
    } else {
        format!("x.{}", e.ext().to_lowercase())
    };
    match a.faces.get(&key) {
        Some(Some(f)) => match a.icons.get(&f.icon) {
            Some(b) => (b.clone(), f.kind.clone()),
            None => {
                let w = Want::Icon(f.icon);
                if !want.contains(&w) {
                    want.push(w);
                }
                (None, f.kind.clone())
            }
        },
        Some(None) => (None, String::new()),
        None => {
            let w = Want::Face(key, if e.is_dir() { 0x10 } else { 0x80 }, real);
            if !want.contains(&w) {
                want.push(w);
            }
            (None, String::new())
        }
    }
}
fn ground(u: &Ui, a: &App, i: u32, r: Rect, q: f32) {
    let t = a.tab();
    if t.sel.has(i) || a.target.as_ref().is_some_and(|d| d.item == Some((t.id, i))) {
        u.p.fill(r, q, if a.asleep && t.sel.has(i) { u.c.well } else { u.c.chosen });
    } else if a.band.is_none() && !a.covered() && a.mouse.is_some_and(|(x, y)| r.contains(x, y) && a.lay.list.contains(x, y)) {
        u.p.fill(r, q, u.c.glow);
    }
    if t.sel.focus == Some(i) && !t.sel.has(i) && !a.asleep {
        u.p.stroke(r, q, 1.0, u.c.faint);
    }
}
/// Cut or hidden files are pale.
fn strength(a: &App, i: u32) -> f32 {
    let e = a.tab().entry(i);
    if e.hidden() || !a.cut.is_empty() && a.cut.contains(&a.tab().path_of(i).to_lowercase()) {
        0.5
    } else {
        1.0
    }
}

fn row(u: &mut Ui, a: &App, i: u32, r: Rect, deep: bool, now: &fmt::When, want: &mut Vec<Want>) {
    let c = u.c;
    ground(u, a, i, rect(r.x, r.y + 0.5, r.w, r.h - 1.0), 6.0);
    let (icon, kind) = face(a, i, want);
    let e = a.tab().entry(i);
    let k = strength(a, i);
    let mut s = rect(r.x + 5.0, r.y, r.w - 2.0, r.h);
    let cols = columns(s.w - 8.0);
    let size = s.cut_right(cols[2]);
    let kinds = s.cut_right(cols[1]);
    let when = s.cut_right(cols[0]);
    let pic = s.cut_left(34.0);
    let pic = rect(pic.x + 5.0, pic.cy() - ICON / 2.0, ICON, ICON);
    match icon {
        Some(b) => u.p.image_fit(&b, pic, k),
        None => u.p.icon(if e.is_dir() { g::FOLDER } else { g::FILE }, pic, 15.0, c.faint),
    }
    match &a.rename {
        Some((at, t)) if *at == i => rename(u, t, rect(s.x - 6.0, r.y + 2.0, s.w, r.h - 4.0)),
        _ => u.text(&e.name, rect(s.x, s.y, s.w - 12.0, s.h), TEXT, 400, c.text.alpha(k)),
    }
    let dim = c.dim.alpha(c.dim.a * k);
    if when.w > 0.0 {
        u.text(&fmt::date(&util::local(e.modified), now), rect(when.x, when.y, when.w - 10.0, when.h), 12.0, 400, dim);
    }
    if kinds.w > 0.0 {
        let what = if deep { e.rel.as_deref().unwrap_or("").to_string() } else { kind };
        u.text(&what, rect(kinds.x, kinds.y, kinds.w - 10.0, kinds.h), 12.0, 400, dim);
    }
    if size.w > 0.0 {
        let cell = rect(size.x, size.y, size.w - 8.0, size.h);
        // So much is not here yet, but in the cloud.
        if e.away() {
            u.p.icon(g::CLOUD, rect(cell.x + 2.0, cell.y, 14.0, cell.h), 12.0, c.faint.alpha(c.faint.a * k));
        }
        let say = |s: &str, col: Color| u.aligned(s, cell, 12.0, col, Align::Right);
        match a.size_of(i) {
            _ if !e.is_dir() => say(&fmt::size(e.size), dim),
            sizes::Shown::Known(w) => say(&heavy(w.bytes, w.part), dim),
            sizes::Shown::Counting => say("…", c.faint),
            sizes::Shown::Ask if a.hovers(r) && a.hovers(a.lay.list) && !a.covered() => {
                let b = rect(cell.right() - 48.0, cell.y + 4.0, 54.0, cell.h - 8.0);
                let act = Act::Weigh(vec![a.tab().path_of(i)]);
                u.p.fill(b, 6.0, c.well);
                u.glow(a, b, 6.0, &act);
                u.aligned("Count", b, 12.0, c.accent, Align::Center);
                u.spot(b, act);
            }
            _ => {}
        }
    }
}
/// If something could not be looked into, it is this much at least.
fn heavy(bytes: u64, part: bool) -> String {
    format!("{}{}", if part { "≥ " } else { "" }, fmt::size(bytes))
}
fn rename(u: &mut Ui, t: &TextBox, r: Rect) {
    u.p.fill(r, 5.0, u.c.pop);
    u.p.stroke(r, 5.0, 1.5, u.c.accent);
    u.field(Field::Rename, t, r.inset(6.0, 0.0), true);
}

fn tile(u: &mut Ui, a: &App, i: u32, r: Rect, want: &mut Vec<Want>) {
    let c = u.c;
    let r = r.inset(3.0, 3.0);
    ground(u, a, i, r, 8.0);
    let e = a.tab().entry(i);
    let k = strength(a, i);
    let pic = rect(r.cx() - THUMB / 2.0, r.y + 6.0, THUMB, THUMB);
    let path = a.tab().path_of(i);
    // The time is part of the key, so a changed file has a new picture.
    let key = if e.is_dir() && e.attrs & 0x5 == 0 { "folder".to_string() } else { format!("{path}|{}", e.modified) };
    match a.thumbs.get(&key) {
        Some(Some(b)) => u.p.image_fit(b, pic, k),
        Some(None) => u.p.icon(if e.is_dir() { g::FOLDER } else { g::FILE }, pic, 40.0, c.faint),
        None => {
            u.p.icon(if e.is_dir() { g::FOLDER } else { g::FILE }, pic, 40.0, c.faint);
            let w = Want::Thumb(key, path, e.away());
            if !want.contains(&w) {
                want.push(w);
            }
        }
    }
    if e.away() {
        let b = rect(pic.right() - 18.0, pic.bottom() - 18.0, 20.0, 20.0);
        u.p.fill(b, 10.0, c.pop);
        u.p.icon(g::CLOUD, b, 11.0, c.dim.alpha(c.dim.a * k));
    }
    let name = rect(r.x + 4.0, pic.bottom() + 5.0, r.w - 8.0, r.bottom() - pic.bottom() - 6.0);
    match &a.rename {
        Some((at, t)) if *at == i => rename(u, t, rect(name.x - 4.0, name.y, name.w + 8.0, 24.0)),
        _ => {
            u.p.clip(name);
            u.p.text(&e.name, name, TextStyle { size: 12.0, weight: 400, align: Align::Center, color: c.text.alpha(k), wrap: true, mono: false });
            u.p.unclip();
        }
    }
}

fn empty(u: &mut Ui, a: &App, r: Rect, late: bool) {
    let c = u.c;
    let t = a.tab();
    let (far, whole) = (path::remote(&t.path), path::server(&t.path));
    let locked = far && t.fault == Some(Fault::Denied);
    let (glyph, head, more) = match (&t.fault, &t.search) {
        _ if late => (g::REFRESH, "Reading…".to_string(), String::new()),
        (Some(Fault::Missing), _) if whole.is_some() => (g::NETWORK, "Nobody answers by that name".into(), t.path.clone()),
        (Some(Fault::Denied), _) if far => (g::NETWORK, "The server does not let you look in here".into(), t.path.clone()),
        (Some(Fault::Missing), _) => (g::WARNING, "This folder is not there".into(), t.path.clone()),
        (Some(Fault::Denied), _) => (g::WARNING, "Windows does not let you look in here".into(), t.path.clone()),
        (Some(Fault::Other(e)), _) => (g::WARNING, "This folder cannot be read".into(), e.trim().into()),
        (Some(Fault::NotAFolder | Fault::Stopped), _) => return,
        (None, Some((_, false))) => (g::SEARCH, "Searching…".into(), String::new()),
        (None, Some((q, true))) => (g::SEARCH, "Nothing found".into(), format!("No name below this folder has “{q}” in it")),
        (None, None) if !t.filter.is_empty() => (g::SEARCH, "Nothing here by that name".into(), "Press Enter to search the folders below".into()),
        (None, None) if t.since.is_some() => return,
        (None, None) if whole.is_some() => (g::NETWORK, "Nothing is shared here".into(), t.path.clone()),
        (None, None) => (g::FOLDER, "This folder is empty".into(), String::new()),
    };
    let m = r.center(r.w - 40.0, 110.0);
    u.p.icon(glyph, rect(m.x, m.y, m.w, 44.0), 32.0, c.faint);
    let center = |s: &str, y: f32, size: f32, weight: u16, col: Color| {
        u.p.text(s, rect(m.x, m.y + y, m.w, 24.0), TextStyle { size, weight, align: Align::Center, color: col, wrap: false, mono: false })
    };
    center(&head, 54.0, 15.0, 600, c.dim);
    center(&more, 78.0, 12.5, 400, c.faint);
    if locked && !late {
        let b = rect(m.cx() - 42.0, m.y + 114.0, 84.0, 30.0);
        u.p.fill(b, 8.0, c.well);
        u.glow(a, b, 8.0, &Act::SignIn);
        u.p.text("Sign in", b, TextStyle { size: 12.5, weight: 600, align: Align::Center, color: c.accent, wrap: false, mono: false });
        u.spot(b, Act::SignIn);
    }
}

fn status(u: &mut Ui, a: &App, r: Rect) {
    let c = u.c;
    let t = a.tab();
    let n = t.view.len();
    let mut s = format!("{} item{}", fmt::count(n), if n == 1 { "" } else { "s" });
    if t.search.is_some() && t.entries.len() >= MOST {
        s = format!("The first {} results", fmt::count(MOST));
    }
    if t.sel.count() > 0 {
        let on = t.sel.list(&t.view);
        let bytes: u64 = on.iter().map(|i| t.entry(*i).size).sum();
        s += &format!("   ·   {} selected", fmt::count(on.len()));
        if bytes > 0 {
            // Folders nobody has counted may be among them.
            let part = on.iter().any(|i| t.entry(*i).is_dir() && !matches!(a.size_of(*i), sizes::Shown::Known(w) if !w.part));
            s += &format!(", {}", heavy(bytes, part));
        }
        match on.iter().filter(|i| t.entry(**i).away()).count() {
            0 => {}
            n if n == on.len() => s += ", only in the cloud",
            n => s += &format!(", {} only in the cloud", fmt::count(n)),
        }
    }
    u.text(&s, r, 12.0, 400, c.dim);
    let ms = t.took.as_secs_f32() * 1000.0;
    let time = if ms < 100.0 { format!("{ms:.1} ms") } else { format!("{ms:.0} ms") };
    let s = match &t.search {
        Some((_, false)) => "Searching…".into(),
        Some((_, true)) => format!("Searched in {time}"),
        None if t.since.is_none() && t.fault.is_none() => format!("Read in {time}"),
        None => String::new(),
    };
    if r.w > 420.0 {
        u.aligned(&s, r, 12.0, c.faint, Align::Right);
    }
}

fn toast(u: &mut Ui, a: &App, t: &crate::app::Toast, room: Rect) {
    let c = u.c;
    let w = u.p.measure(&t.text, TEXT, 400);
    let undo = if t.undo { 66.0 } else { 0.0 };
    let w = (w + 66.0 + undo).min(room.w - 20.0);
    let r = rect(room.cx() - w / 2.0, room.bottom() - STATUS - 52.0, w, 40.0);
    u.p.shadow(r, 12.0, 16.0, shade(&c));
    u.p.fill(r, 12.0, c.pop);
    u.p.stroke(r, 12.0, 1.0, c.rim);
    u.spot(r, Act::CloseToast);
    let mut s = r.inset(14.0, 0.0);
    u.p.icon(if t.bad { g::WARNING } else { g::DONE }, s.cut_left(16.0), 14.0, if t.bad { c.bad } else { c.accent });
    s.cut_left(10.0);
    if t.undo {
        let b = s.cut_right(60.0).center(60.0, 28.0).offset(6.0, 0.0);
        u.p.fill(b, 7.0, c.well);
        u.glow(a, b, 7.0, &Act::Undo);
        u.p.text("Undo", b, TextStyle { size: 12.5, weight: 600, align: Align::Center, color: c.accent, wrap: false, mono: false });
        u.spot(b, Act::Undo);
    }
    u.text(&t.text, s, TEXT, 400, c.text);
}

fn preview(u: &mut Ui, a: &App, all: Rect) {
    let c = u.c;
    let Some(v) = &a.preview else { return };
    u.p.fill(all, 0.0, Color::BLACK.alpha(if c.dark { 0.45 } else { 0.25 }));
    u.spot(all, Act::ClosePreview);
    let most = (all.w * 0.86, all.h * 0.84);
    let (w, h) = match &v.shown {
        Some(Shown::Picture(b)) => {
            let (bw, bh) = (b.w as f32 / a.scale, b.h as f32 / a.scale);
            let k = (most.0 / bw).min((most.1 - 60.0) / bh).min(1.0);
            ((bw * k).max(320.0) + 24.0, bh * k + 68.0)
        }
        Some(Shown::Text(t)) => (most.0.min(820.0), (t.len() as f32 * 18.0 + 78.0).max(170.0)),
        _ => (380.0, 170.0),
    };
    let r = all.center(w.min(most.0), h.min(most.1));
    u.p.shadow(r, 14.0, 34.0, shade(&c) * 1.3);
    u.p.fill(r, 14.0, c.pop);
    u.p.stroke(r, 14.0, 1.0, c.rim);
    u.spot(r, Act::Nothing);
    let mut s = r.inset(12.0, 0.0);
    let mut head = s.cut_top(48.0);
    let x = head.cut_right(30.0).center(26.0, 26.0);
    u.button(a, x, g::CLOSE, 10.0, Act::ClosePreview, true);
    head.cut_left(6.0);
    let about = u.p.measure(&v.about, 12.0, 400) + 12.0;
    if head.w > about + 100.0 {
        u.aligned(&v.about, head.cut_right(about), 12.0, c.dim, Align::Right);
    }
    u.text(&v.name, head, 14.0, 600, c.text);
    s.cut_bottom(12.0);
    match &v.shown {
        Some(Shown::Picture(b)) => u.p.image_fit(b, s, 1.0),
        Some(Shown::Text(lines)) => {
            u.p.fill(s, 8.0, c.well);
            let s = s.inset(12.0, 8.0);
            u.p.clip(s);
            for (i, l) in lines.iter().enumerate().take((s.h / 18.0) as usize + 1) {
                let r = rect(s.x, s.y + i as f32 * 18.0, s.w, 18.0);
                u.p.text(l, r, TextStyle { size: 12.0, weight: 400, align: Align::Left, color: c.text, wrap: false, mono: true });
            }
            u.p.unclip();
        }
        Some(Shown::Nothing) => u.aligned("No preview for this", s, TEXT, c.dim, Align::Center),
        Some(Shown::Away) => {
            let m = s.center(s.w, 88.0);
            u.p.icon(g::CLOUD, rect(m.x, m.y, m.w, 36.0), 28.0, c.faint);
            u.aligned("This is only in the cloud", rect(m.x, m.y + 42.0, m.w, 20.0), TEXT, c.dim, Align::Center);
            u.aligned("Press Enter to open it and bring it here", rect(m.x, m.y + 64.0, m.w, 20.0), 12.0, c.faint, Align::Center);
        }
        None => u.aligned("Loading…", s, TEXT, c.faint, Align::Center),
    }
}

/// Many files get new names: the rule above, and what comes of it below.
fn batch(u: &mut Ui, a: &App, b: &mut Batch, all: Rect) {
    const LINE: f32 = 26.0;
    let c = u.c;
    u.p.fill(all, 0.0, Color::BLACK.alpha(if c.dark { 0.45 } else { 0.25 }));
    u.spot(all, Act::Nothing);
    let r = all.center((all.w - 40.0).min(680.0), (all.h - 40.0).min(224.0 + b.old.len() as f32 * LINE));
    u.p.shadow(r, 14.0, 34.0, shade(&c) * 1.3);
    u.p.fill(r, 14.0, c.pop);
    u.p.stroke(r, 14.0, 1.0, c.rim);
    let mut s = r.inset(18.0, 0.0);
    let mut head = s.cut_top(48.0);
    u.button(a, head.cut_right(26.0).center(26.0, 26.0), g::CLOSE, 10.0, Act::Batch(false), true);
    u.text(&format!("Rename {} items", fmt::count(b.old.len())), head, 14.0, 600, c.text);
    let whole = b.find.is_empty();
    let hint = if whole { "New name:  # counts up,  * is the old name" } else { "Replace with (nothing takes it away)" };
    for (f, t, glyph, hint) in [(Field::Find, &b.find, g::SEARCH, "Find in the names (empty for whole new names)"), (Field::With, &b.with, g::RENAME, hint)] {
        let mut w = s.cut_top(36.0);
        s.cut_top(8.0);
        let on = a.typing == Some(f);
        u.p.fill(w, 8.0, c.well);
        if on {
            u.p.stroke(w, 8.0, 1.5, c.accent);
        }
        w.cut_left(12.0);
        u.p.icon(glyph, w.cut_left(16.0), 13.0, c.dim);
        w.cut_left(10.0);
        w.cut_right(10.0);
        if t.is_empty() {
            u.text(hint, w, TEXT, 400, c.faint);
        }
        u.field(f, t, w, on);
    }
    let foot = s.cut_bottom(56.0);
    s.cut_top(4.0);
    u.p.fill(rect(r.x + 1.0, s.y - 1.0, r.w - 2.0, 1.0), 0.0, c.line);
    u.p.fill(rect(r.x + 1.0, s.bottom(), r.w - 2.0, 1.0), 0.0, c.line);
    let reach = (b.old.len() as f32 * LINE + 12.0 - s.h).max(0.0);
    b.top = b.top.min(reach);
    u.p.clip(s);
    let half = (s.w - 28.0) / 2.0;
    let first = (b.top / LINE) as usize;
    for (n, (old, new)) in b.old.iter().zip(&b.new).enumerate().skip(first.saturating_sub(1)).take((s.h / LINE) as usize + 3) {
        let y = s.y + 6.0 + n as f32 * LINE - b.top;
        let col = if new.wrong.is_some() {
            c.bad
        } else if new.name != old.name {
            c.text
        } else {
            c.faint
        };
        u.text(&old.name, rect(s.x, y, half, LINE), 12.5, 400, c.dim);
        u.p.icon(g::ARROW, rect(s.x + half, y, 28.0, LINE), 9.0, c.faint);
        u.text(if new.name.is_empty() { "(nothing)" } else { &new.name }, rect(s.x + half + 28.0, y, half, LINE), 12.5, 400, col);
    }
    u.p.unclip();
    if reach > 0.0 {
        let h = (s.h * s.h / (s.h + reach)).max(24.0);
        u.p.fill(rect(r.right() - 8.0, s.y + (s.h - h) * b.top / reach, 3.0, h), 1.5, c.faint);
    }
    let mut foot = foot.inset(0.0, 11.0);
    for (what, act, can) in [("Rename", Act::Batch(true), b.ready()), ("Cancel", Act::Batch(false), true)] {
        let r = foot.cut_right(92.0);
        foot.cut_right(8.0);
        let strong = what == "Rename";
        u.p.fill(r, 8.0, if strong && can { c.accent } else { c.well });
        if can {
            u.glow(a, r, 8.0, &act);
            u.spot(r, act);
        }
        let color = match (strong, can) {
            (true, true) => c.on_accent,
            (true, false) => c.faint,
            _ => c.text,
        };
        u.p.text(what, r, TextStyle { size: TEXT, weight: 600, align: Align::Center, color, wrap: false, mono: false });
    }
    match b.new.iter().find(|n| n.wrong.is_some()) {
        Some(n) => u.text(&format!("{}: “{}”", n.wrong.unwrap(), n.name), foot, 12.5, 400, c.bad),
        None => u.text(&format!("{} of {} change", fmt::count(b.changed()), fmt::count(b.old.len())), foot, 12.5, 400, c.dim),
    }
}

fn menu(u: &mut Ui, a: &App, m: &menu::Menu, all: Rect) {
    let c = u.c;
    u.spot(all, Act::CloseMenu);
    let r = m.place(m.width(|s, size| u.p.measure(s, size, 400)), all);
    u.p.shadow(r, 10.0, 18.0, shade(&c));
    u.p.fill(r, 10.0, c.pop);
    u.p.stroke(r, 10.0, 1.0, c.rim);
    u.spot(r, Act::Nothing);
    let mut s = r.inset(menu::PAD, menu::PAD);
    let (k, ticks) = (m.squeeze(all), m.ticks());
    for (n, i) in m.items.iter().enumerate() {
        let b = s.cut_top(i.height() * k);
        if i.is_line() {
            u.p.fill(rect(b.x + 8.0, b.cy(), b.w - 16.0, 1.0), 0.0, c.line);
            continue;
        }
        if a.hovers(b) || m.on == Some(n) {
            u.p.fill(b, 6.0, c.press);
        }
        let mut t = b.inset(menu::INSET, 0.0);
        let bad = i.act == Act::Bin;
        u.p.icon(
            i.glyph,
            t.cut_left(16.0),
            14.0,
            if bad {
                c.bad
            } else if i.lit {
                c.accent
            } else {
                c.dim
            },
        );
        t.cut_left(12.0);
        if ticks {
            let tick = t.cut_right(14.0);
            t.cut_right(6.0);
            if i.lit {
                u.p.icon(g::DONE, tick, 11.0, c.accent);
            }
        }
        u.aligned(i.keys, t, menu::KEYS, c.faint, Align::Right);
        u.text(i.text, t, menu::TEXT, 400, if bad { c.bad } else { c.text });
        u.spot(b, i.act.clone());
    }
}
