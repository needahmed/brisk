//! What the program knows, and what happens when somebody does something. Nothing here touches the window: what only the
//! window can do is left in `asks`, and it is done when nobody holds the program any more.
use crate::batch::Batch;
use crate::grid::Grid;
use crate::jobs::{self, Content, Link, Msg, Shelf};
use crate::menu::{Item, Menu};
use crate::sizes::{self, Size};
use crate::tab::{Show, Tab, Then};
use crate::tree::Tree;
use brisk_core::config::Config;
use brisk_core::edit::{Go, TextBox};
use brisk_core::select::Mods;
use brisk_core::sort::By;
use brisk_core::{fmt, path};
use brisk_draw::motion::{Animated, Spring};
use brisk_draw::{color, rect, Bitmap, Gfx, Palette, Rect};
use brisk_platform::dir::Fault;
use brisk_platform::drives::Drive;
use brisk_platform::icons::{Face, Pixels};
use brisk_platform::ops::{self, Job, Step};
use brisk_platform::transfer::{self, Held, Way};
use brisk_platform::usual;
use brisk_platform::util::{self, Look, Place};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Everything that can be asked for, with a click, a key or a menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Takes the click and does nothing.
    Nothing,
    Tab(usize),
    CloseTab(usize),
    NewTab,
    NewWindow,
    Back,
    Forward,
    Up,
    Refresh,
    Go(String),
    GoNew(String),
    Address,
    Filter,
    ClearFilter,
    /// Look for what was typed in all folders below.
    Deep,
    Tiles(bool),
    /// Two folders side by side, or one again.
    Split,
    /// To the other half.
    Cross,
    /// Copy or move there what is selected.
    Across {
        cut: bool,
    },
    /// Count what these folders hold.
    Weigh(Vec<String>),
    /// Unfold a folder in the side bar, or fold it: the place it hangs from, and the folder.
    Fold(String, String),
    /// Tell the server who one is.
    SignIn,
    /// How the program is set.
    Options,
    /// Be the program that opens folders.
    Usual(bool),
    /// Give the many new names, or leave it.
    Batch(bool),
    Sort(By),
    Hidden,
    Open,
    OpenNew,
    OpenWith,
    Cut,
    Copy,
    Paste,
    CopyPath,
    Rename,
    Bin,
    Erase,
    NewFolder,
    NewFile,
    Terminal,
    Properties,
    /// The menu Windows has for this.
    More,
    Pin(String),
    Unpin(String),
    SelectAll,
    Invert,
    Undo,
    Preview,
    CloseMenu,
    ClosePreview,
    CloseToast,
    Minimize,
    Maximize,
    Close,
}

/// What only the window can do.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Minimize,
    Maximize,
    Close,
    Drag(Vec<String>),
    /// The menu of Windows, at this point of the window in units.
    Menu {
        dir: String,
        paths: Vec<String>,
        x: f32,
        y: f32,
    },
    Verb {
        dir: String,
        paths: Vec<String>,
        verb: &'static str,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Filter,
    Address,
    Rename,
    /// Of many files at once.
    Find,
    With,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

pub struct Spot {
    pub r: Rect,
    pub act: Act,
}

/// The button is down, and this is what it went down on.
#[derive(Clone, Debug, PartialEq)]
enum Press {
    Spot(Act),
    /// A file. If it was selected already, letting go without moving selects it alone.
    Item {
        i: u32,
        again: bool,
    },
    Band {
        from: (f32, f32),
        kept: Vec<u32>,
    },
    /// The scroll bar: where on its handle.
    Thumb(f32),
    Text(Field),
    /// The edge of the side bar.
    Edge,
}

pub struct Preview {
    pub path: String,
    pub name: String,
    pub about: String,
    pub shown: Option<Shown>,
}
pub enum Shown {
    Picture(Rc<Bitmap>),
    Text(Vec<String>),
    /// It would have to be fetched first.
    Away,
    Nothing,
}
pub struct Toast {
    pub text: String,
    pub bad: bool,
    pub undo: bool,
    pub until: Instant,
}

/// Where files held over the window would go.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub path: String,
    /// The entry it is, if it is one, and in which tab.
    pub item: Option<(u64, u32)>,
}
/// Where the parts of a half of the window are, as they were painted last.
#[derive(Clone, Copy, Default)]
pub struct Layout {
    pub pane: Rect,
    pub list: Rect,
    pub grid: Grid,
    /// The handle of the scroll bar and the space it moves in.
    pub bar: Option<(Rect, Rect)>,
}
/// What is there only once.
#[derive(Clone, Copy, Default)]
pub struct Frame {
    pub maximize: Rect,
    pub options: Rect,
    pub side: Rect,
    /// Where the side bar can be made wider.
    pub edge: Rect,
    pub width: f32,
}

pub struct App {
    pub gfx: Rc<Gfx>,
    pub link: Link,
    rx: Receiver<Msg>,
    pub cfg: Config,
    pub look: Look,
    pub pal: Palette,
    pub tabs: Vec<Tab>,
    pub on: usize,
    /// The tab in the other half of the window, and whether the one in use is the right half.
    pub beside: Option<u64>,
    pub right: bool,
    /// Just now it is the other half that is dealt with.
    pub asleep: bool,
    pub number: u64,
    pub scale: f32,
    pub maximized: bool,
    pub lay: Layout,
    pub far: Layout,
    pub frame: Frame,
    pub spots: Vec<Spot>,
    /// Text fields: where their text starts.
    pub fields: Vec<(Field, Rect, f32)>,
    pub mouse: Option<(f32, f32)>,
    press: Option<(Press, (f32, f32))>,
    pub band: Option<Rect>,
    pub typing: Option<Field>,
    pub address: TextBox,
    pub rename: Option<(u32, TextBox)>,
    pub menu: Option<Menu>,
    pub preview: Option<Preview>,
    pub batch: Option<Batch>,
    pub toast: Option<Toast>,
    pub places: Vec<Place>,
    pub drives: Vec<Drive>,
    pub tree: Tree,
    pub side_scroll: Animated,
    /// How far the side bar can go.
    pub side_reach: f32,
    /// What folders hold, by their paths in small letters.
    pub sizes: HashMap<String, Size>,
    pub faces: HashMap<String, Option<Face>>,
    pub icons: HashMap<i32, Option<Rc<Bitmap>>>,
    pub thumbs: HashMap<String, Option<Rc<Bitmap>>>,
    pub shelf: Shelf,
    icon_px: Arc<AtomicIsize>,
    thumb_px: Arc<AtomicIsize>,
    /// Files that were cut, in small letters.
    pub cut: HashSet<String>,
    cut_stamp: u32,
    pub undo: Vec<Vec<Step>>,
    pub target: Option<Target>,
    pub asks: VecDeque<Ask>,
    pub dirty: bool,
    /// How many jobs are at work with files, and whether they are all we are still here for.
    running: usize,
    leaving: bool,
    /// The letter that comes with a key that has done its work.
    swallow: bool,
}

pub const ICON: f32 = 20.0;
pub const THUMB: f32 = 76.0;
/// The side bar.
const NARROWEST: f32 = 150.0;
const SCROLL: Spring = Spring::new(30.0, 1.0);
/// A folder that is there within this time needs no word about waiting.
pub const PATIENCE: Duration = Duration::from_millis(150);

fn bitmap(p: Option<Pixels>) -> Option<Rc<Bitmap>> {
    p.map(|p| Bitmap::new(p.w, p.h, p.bgra))
}
pub fn some(n: usize, what: &str) -> String {
    format!("{} {what}{}", fmt::count(n), if n == 1 { "" } else { "s" })
}

impl App {
    pub fn new(gfx: Rc<Gfx>, cfg: Config, look: Look, scale: f32) -> App {
        let (link, rx) = Link::new();
        let (icon_px, thumb_px): (Arc<AtomicIsize>, Arc<AtomicIsize>) = Default::default();
        jobs::look_for_drives(&link);
        let mut a = App {
            shelf: Shelf::new(&link, icon_px.clone(), thumb_px.clone()),
            pal: palette(&look),
            gfx,
            link,
            rx,
            cfg,
            look,
            tabs: vec![],
            on: 0,
            beside: None,
            right: false,
            asleep: false,
            number: 0,
            scale,
            maximized: false,
            lay: Layout::default(),
            far: Layout::default(),
            frame: Frame::default(),
            spots: vec![],
            fields: vec![],
            mouse: None,
            press: None,
            band: None,
            typing: None,
            address: TextBox::default(),
            rename: None,
            menu: None,
            preview: None,
            batch: None,
            toast: None,
            places: util::places(),
            drives: vec![],
            tree: Tree::default(),
            side_scroll: Animated::new(0.0),
            side_reach: 0.0,
            sizes: HashMap::new(),
            faces: HashMap::new(),
            icons: HashMap::new(),
            thumbs: HashMap::new(),
            icon_px,
            thumb_px,
            cut: HashSet::new(),
            cut_stamp: 0,
            undo: vec![],
            target: None,
            asks: VecDeque::new(),
            dirty: true,
            running: 0,
            leaving: false,
            swallow: false,
        };
        a.rescale(scale);
        a
    }
    pub fn rescale(&mut self, scale: f32) {
        self.scale = scale;
        self.icon_px.store((ICON * scale).ceil() as isize, Relaxed);
        self.thumb_px.store((THUMB * scale).ceil() as isize, Relaxed);
        self.icons.clear();
        self.thumbs.clear();
        self.dirty = true;
    }
    pub fn relook(&mut self, look: Look) {
        self.look = look;
        self.pal = palette(&look);
        self.dirty = true;
    }
    pub fn tab(&self) -> &Tab {
        &self.tabs[self.on]
    }
    pub fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.on]
    }
    fn show(&self) -> Show {
        Show { order: self.cfg.order, hidden: self.cfg.hidden }
    }
    pub fn open_tab(&mut self, to: &str) {
        self.number += 1;
        let mut t = Tab::new(self.number);
        t.go(&self.link, self.show(), to);
        let at = if self.tabs.is_empty() { 0 } else { self.on + 1 };
        self.tabs.insert(at, t);
        self.turn_to(at);
    }
    pub fn turn_to(&mut self, i: usize) {
        let i = i.min(self.tabs.len() - 1);
        if self.other() == Some(i) {
            return self.cross();
        }
        self.leave_fields();
        self.on = i;
        if std::mem::take(&mut self.tab_mut().stale) {
            self.refresh();
        } else {
            self.weigh(i);
        }
    }
    fn close_tab(&mut self, i: usize) {
        if self.tabs.len() == 1 {
            return self.asks.push_back(Ask::Close);
        }
        // Closing one half gives the other the whole window.
        let stays = match self.other() {
            Some(o) if i == self.on => o,
            Some(o) if i == o => self.on,
            _ => {
                self.tabs.remove(i);
                self.on -= (i < self.on || self.on == self.tabs.len()) as usize;
                return self.turn_to(self.on);
            }
        };
        self.tabs[stays].guest = false;
        (self.beside, self.right, self.far, self.cfg.split) = (None, false, Layout::default(), false);
        self.tabs.remove(i);
        self.turn_to(stays - (i < stays) as usize);
    }
    pub fn home(&self) -> String {
        self.places.first().map_or(r"C:\".into(), |p| p.path.clone())
    }
    pub fn go(&mut self, to: &str) {
        self.leave_fields();
        let (link, show) = (self.link.clone(), self.show());
        self.tab_mut().go(&link, show, to);
    }
    fn refresh(&mut self) {
        let (link, show) = (self.link.clone(), self.show());
        self.tab_mut().refresh(&link, show);
    }
    pub fn leave_fields(&mut self) {
        self.typing = None;
        self.rename = None;
        self.batch = None;
        self.menu = None;
        self.preview = None;
    }
    pub fn say(&mut self, text: String, bad: bool, undo: bool) {
        self.toast = Some(Toast { text, bad, undo, until: Instant::now() + Duration::from_secs(if bad { 8 } else { 5 }) });
        self.dirty = true;
    }

    // ── What comes from other threads ──

    pub fn pump(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            self.hear(m);
            self.dirty = true;
        }
    }
    fn hear(&mut self, m: Msg) {
        let show = self.show();
        let at = |tabs: &[Tab], tab: u64, run: u64| tabs.iter().position(|t| t.id == tab && t.run == run);
        match m {
            Msg::Listed { tab, run, what, order, took, watch, quick } => {
                let Some(n) = at(&self.tabs, tab, run) else { return };
                if what == Err(Fault::NotAFolder) {
                    let p = self.tabs[n].path.clone();
                    if let Some(up) = path::parent(&p) {
                        let link = self.link.clone();
                        self.tabs[n].go(&link, show, &up);
                        self.tabs[n].then.select = vec![path::name(&p).into()];
                        return;
                    }
                }
                // Places in the list change, names do not.
                let renamed = self.rename.take().filter(|_| n == self.on).map(|(i, t)| (self.tabs[n].entry(i).name.clone(), t));
                let whole = what.is_ok();
                let (look, begin) = self.tabs[n].listed(what, order, took, watch);
                let t = &mut self.tabs[n];
                t.quick = quick;
                if whole {
                    self.tree.learn(&t.dir, &t.entries);
                }
                if self.fill(n) && show.order.by == By::Size {
                    self.tabs[n].arrange(show);
                }
                if n != self.on {
                    if self.other() == Some(n) {
                        self.weigh(n);
                        self.aside(|a| {
                            if look {
                                a.follow()
                            }
                        });
                    }
                    return;
                }
                self.weigh(n);
                if let Some((name, text)) = renamed {
                    self.rename = self.tabs[n].entries.iter().position(|e| e.name == name).map(|i| (i as u32, text));
                    if self.rename.is_none() && self.typing == Some(Field::Rename) {
                        self.typing = None;
                    }
                }
                if begin {
                    self.act(Act::Rename);
                } else if look {
                    self.follow();
                }
            }
            Msg::Found { tab, run, what, done, took } => {
                let Some(n) = at(&self.tabs, tab, run) else { return };
                self.tabs[n].found(what, done, took, show);
            }
            Msg::Changed { tab, run } => {
                let Some(n) = at(&self.tabs, tab, run) else { return };
                if self.seen().contains(&n) {
                    let link = self.link.clone();
                    self.tabs[n].refresh(&link, show);
                } else {
                    self.tabs[n].stale = true;
                }
            }
            Msg::Weighed { tab, id, what, done } => self.weighed(tab, id, what, done),
            Msg::Kids(p, k) => self.tree.heard(&p, k),
            Msg::Usual(on, r) => match r {
                Ok(()) if on => self.say("Folders and Windows+E open in Brisk now".into(), false, false),
                Ok(()) => self.say("Folders and Windows+E open in File Explorer again".into(), false, false),
                Err(e) => self.say(e, true, false),
            },
            Msg::Drives(d) => self.drives = d,
            Msg::Signed(Ok(true)) => {
                let (link, locked) = (self.link.clone(), |t: &Tab| t.fault == Some(Fault::Denied) && path::remote(&t.path));
                self.tabs.iter_mut().filter(|t| locked(t)).for_each(|t| t.refresh(&link, show));
            }
            Msg::Signed(Ok(false)) => {}
            Msg::Signed(Err(e)) => self.say(e, true, false),
            Msg::Face(k, f) => drop(self.faces.insert(k, f)),
            Msg::Icon(i, p) => drop(self.icons.insert(i, bitmap(p))),
            Msg::Thumb(k, p) => {
                // Small pictures of some folders are enough; the rest comes back in a moment if wanted.
                if self.thumbs.len() > 800 {
                    self.thumbs.clear();
                }
                self.thumbs.insert(k, bitmap(p));
            }
            Msg::Preview(p, c) => {
                if let Some(v) = self.preview.as_mut().filter(|v| v.path == p) {
                    v.shown = Some(match c {
                        Content::Picture(p) => Shown::Picture(Bitmap::new(p.w, p.h, p.bgra)),
                        Content::Text(t) => Shown::Text(t.lines().take(200).map(|l| l.chars().take(400).collect::<String>().replace('\t', "    ")).collect()),
                        Content::Nothing => Shown::Nothing,
                    });
                }
            }
            Msg::Done { done, label, rename, undo, mut touched } => {
                self.running -= 1;
                if self.leaving && self.running == 0 {
                    self.asks.push_back(Ask::Close);
                }
                if let Some(e) = done.error {
                    self.say(e.trim().trim_end_matches('.').to_string(), true, false);
                } else if !done.steps.is_empty() {
                    if !rename {
                        self.say(label, false, !undo);
                    } else {
                        self.dirty = true;
                    }
                }
                touched.extend(places(&done.steps));
                self.forget(touched.iter());
                self.regrow(Some(&touched));
                if !undo && !done.steps.is_empty() {
                    self.undo.push(done.steps);
                }
                let link = self.link.clone();
                for n in self.seen() {
                    let t = &mut self.tabs[n];
                    let here = |p: &&String| path::parent(p).is_some_and(|d| d.eq_ignore_ascii_case(&t.path));
                    let select = done.made.iter().filter(here).map(|p| path::name(p).to_string()).collect();
                    t.then = Then { scroll: None, select, rename: rename && n == self.on };
                    t.refresh(&link, show);
                }
                jobs::look_for_drives(&self.link);
            }
        }
    }
    /// Something else was copied somewhere: what was cut here is no longer.
    pub fn clipboard(&mut self) {
        if !self.cut.is_empty() && transfer::stamp() != self.cut_stamp {
            self.cut.clear();
            self.dirty = true;
        }
    }
    /// When to be woken even if nothing happens.
    pub fn wake(&self) -> Option<Instant> {
        let now = Instant::now();
        let wait = self.seen().into_iter().filter_map(|n| self.tabs[n].since).map(|s| s + PATIENCE).filter(|t| *t > now);
        self.toast.as_ref().map(|t| t.until).into_iter().chain(wait).min()
    }
    pub fn tick(&mut self) {
        if self.toast.as_ref().is_some_and(|t| t.until <= Instant::now()) {
            self.toast = None;
        }
        self.dirty = true;
    }
    pub fn moving(&self) -> bool {
        let now = Instant::now();
        !self.side_scroll.settled(now) || self.seen().into_iter().any(|n| !self.tabs[n].scroll.settled(now))
    }

    /// Whether there is still work to finish before the program may end.
    pub fn leave_when_done(&mut self) -> bool {
        self.leaving = self.running > 0;
        self.leaving
    }

    // ── What is asked for ──

    pub fn job(&mut self, job: Job, label: String, rename: bool) {
        let undo = matches!(job, Job::Undo(_));
        let touched = concerned(&job);
        self.running += 1;
        let link = self.link.clone();
        ops::start(link.window.load(Relaxed), job, move |done| link.send(Msg::Done { done, label, rename, undo, touched }));
    }
    /// The folder new things go to.
    pub fn folder(&self) -> String {
        self.tab().path.clone()
    }
    /// A server is a list of what it shares. Nothing can be made, moved or renamed there, only in the folders below.
    fn listed_only(&self, act: &Act) -> bool {
        let t = self.tab();
        path::server(&t.path).is_some()
            && match act {
                Act::NewFolder | Act::NewFile | Act::Paste | Act::Terminal => true,
                Act::Cut | Act::Rename | Act::Bin | Act::Erase | Act::Across { cut: true } => t.search.is_none(),
                _ => false,
            }
    }
    pub fn act(&mut self, act: Act) {
        self.dirty = true;
        if !matches!(act, Act::Nothing) {
            self.menu = None;
        }
        if self.listed_only(&act) {
            return self.say("This is only the list of what the server shares".into(), true, false);
        }
        match act {
            Act::Nothing | Act::CloseMenu => {}
            Act::Tab(i) => self.turn_to(i),
            Act::CloseTab(i) => self.close_tab(i),
            Act::Split => self.split(),
            Act::Cross => self.cross(),
            Act::Across { cut } => self.send_across(cut),
            Act::Weigh(p) => self.weigh_these(&p),
            Act::Fold(root, p) => self.fold(&root, &p),
            Act::Options => self.menu = Some(self.menu_of_options()),
            Act::SignIn => jobs::sign_in(&self.link, self.folder()),
            Act::Usual(on) => jobs::usual(&self.link, on),
            Act::Batch(go) => self.end_batch(go),
            Act::NewTab => {
                let h = self.home();
                self.open_tab(&h)
            }
            Act::NewWindow => {
                if let Err(e) = std::env::current_exe().and_then(|me| std::process::Command::new(me).arg(self.folder()).spawn()) {
                    self.say(e.to_string(), true, false);
                }
            }
            Act::Back | Act::Forward => {
                self.leave_fields();
                let (link, show) = (self.link.clone(), self.show());
                self.tab_mut().back(&link, show, act == Act::Forward);
            }
            Act::Up => {
                if let Some(up) = path::parent(&self.tab().path) {
                    self.go(&up);
                }
            }
            Act::Refresh => {
                self.faces.clear();
                self.icons.clear();
                self.thumbs.clear();
                self.sizes.clear();
                self.refresh();
                if let Some(o) = self.other() {
                    let (link, show) = (self.link.clone(), self.show());
                    self.tabs[o].refresh(&link, show);
                }
                self.regrow(None);
                jobs::look_for_drives(&self.link);
            }
            Act::Go(p) => self.go(&p),
            Act::GoNew(p) => self.open_tab(&p),
            Act::Address => {
                self.leave_fields();
                self.address = TextBox::new(&self.tab().path);
                self.address.select_all();
                self.typing = Some(Field::Address);
            }
            Act::Filter => {
                self.rename = None;
                self.typing = Some(Field::Filter);
                self.tab_mut().filter.select_all();
            }
            Act::ClearFilter => {
                self.typing = None;
                self.tab_mut().filter = TextBox::default();
                if self.tab().search.is_some() {
                    let (link, show) = (self.link.clone(), self.show());
                    let t = self.tab_mut();
                    t.search = None;
                    // Another folder than the results, though it has the same path.
                    t.dir.clear();
                    t.refresh(&link, show);
                } else {
                    self.sifted();
                }
            }
            Act::Deep => {
                let q = self.tab().filter.text();
                if !q.trim().is_empty() {
                    self.typing = None;
                    let (link, show) = (self.link.clone(), self.show());
                    self.tab_mut().look(&link, show, q.trim());
                }
            }
            Act::Tiles(on) => {
                self.cfg.grid = on;
                for n in self.seen() {
                    self.tabs[n].scroll.set(0.0);
                    self.weigh(n);
                }
            }
            Act::Sort(by) => {
                let o = &mut self.cfg.order;
                o.desc = if o.by == by { !o.desc } else { matches!(by, By::Modified | By::Size) };
                o.by = by;
                self.rearrange();
            }
            Act::Hidden => {
                self.cfg.hidden ^= true;
                self.rearrange();
            }
            Act::Open => {
                let t = self.tab();
                let all = t.sel.list(&t.view);
                match all[..] {
                    [i] if t.entry(i).is_dir() => {
                        let p = t.path_of(i);
                        self.go(&p)
                    }
                    // Opening a hundred programs is hardly ever what was meant.
                    _ if all.len() > 15 => self.say(format!("{} are too many to open at once", some(all.len(), "file")), true, false),
                    _ => {
                        let files: Vec<_> = all.iter().filter(|i| !t.entry(**i).is_dir()).map(|i| t.path_of(*i)).collect();
                        files.into_iter().for_each(|p| util::open(p.clone(), path::parent(&p).unwrap_or_default()));
                    }
                }
            }
            Act::OpenNew => {
                let t = self.tab();
                let dirs: Vec<_> = t.sel.list(&t.view).into_iter().filter(|i| t.entry(*i).is_dir()).map(|i| t.path_of(i)).take(15).collect();
                dirs.iter().for_each(|d| self.open_tab(d));
            }
            Act::OpenWith => {
                if let [p] = &self.tab().chosen()[..] {
                    util::open_with(p.clone())
                }
            }
            Act::Cut | Act::Copy => {
                let p = self.tab().chosen();
                if p.is_empty() {
                    return;
                }
                let cut = act == Act::Cut;
                match transfer::copy(&p, cut) {
                    Ok(()) => {
                        self.cut_stamp = transfer::stamp();
                        self.cut = if cut { p.iter().map(|p| p.to_lowercase()).collect() } else { HashSet::new() };
                        self.say(format!("{} {}", some(p.len(), "item"), if cut { "cut" } else { "copied" }), false, false);
                    }
                    Err(e) => self.say(e.message(), true, false),
                }
            }
            Act::Paste => {
                if transfer::ready() {
                    let to = self.folder();
                    self.job(Job::Paste { to }, "Pasted".into(), false);
                }
            }
            Act::CopyPath => {
                let mut p = self.tab().chosen();
                if p.is_empty() {
                    p.push(self.folder());
                }
                if transfer::copy_text(&p.join("\r\n")).is_ok() {
                    self.say(if p.len() == 1 { "Path copied".into() } else { format!("{} copied", some(p.len(), "path")) }, false, false);
                }
            }
            Act::Rename if self.tab().sel.list(&self.tab().view).len() > 1 => self.begin_batch(),
            Act::Rename => {
                let t = self.tab();
                let i = t.sel.focus.filter(|i| t.sel.has(*i)).or_else(|| t.sel.list(&t.view).first().copied());
                if let Some(i) = i {
                    self.preview = None;
                    let e = self.tab().entry(i);
                    self.rename = Some((i, TextBox::rename(&e.name, e.is_dir())));
                    self.typing = Some(Field::Rename);
                    self.follow();
                }
            }
            Act::Bin => {
                let p = self.tab().chosen();
                if !p.is_empty() {
                    self.preview = None;
                    let l = format!("{} moved to the recycle bin", some(p.len(), "item"));
                    self.job(Job::Bin(p), l, false);
                }
            }
            Act::Erase => {
                let p = self.tab().chosen();
                if !p.is_empty() {
                    self.preview = None;
                    self.job(Job::Erase(p), String::new(), false);
                }
            }
            Act::NewFolder | Act::NewFile => {
                let file = act == Act::NewFile;
                let has: HashSet<String> = self.tab().entries.iter().map(|e| e.name.to_lowercase()).collect();
                let taken = |n: &str| has.contains(&n.to_lowercase());
                let dir = self.folder();
                let job = if file {
                    let name = (1..).map(|n| if n == 1 { "New file.txt".into() } else { format!("New file ({n}).txt") }).find(|n: &String| !taken(n)).unwrap();
                    Job::File { dir, name }
                } else {
                    Job::Folder { dir, name: path::free("New folder", taken) }
                };
                self.job(job, String::new(), true);
            }
            Act::Terminal => util::terminal(self.one_folder()),
            Act::Properties => {
                let (dir, paths) = (self.folder(), self.tab().chosen());
                self.asks.push_back(Ask::Verb { dir, paths, verb: "properties" });
            }
            Act::More => {
                let (dir, paths) = (self.folder(), self.tab().chosen());
                let (x, y) = self.mouse.unwrap_or(self.lay.list.center_point());
                self.asks.push_back(Ask::Menu { dir, paths, x, y });
            }
            Act::Pin(p) => {
                if !self.cfg.pins.contains(&p) {
                    self.cfg.pins.push(p);
                }
            }
            Act::Unpin(p) => self.cfg.pins.retain(|x| *x != p),
            Act::SelectAll => {
                let t = self.tab_mut();
                let v = std::mem::take(&mut t.view);
                t.sel.all(&v);
                t.view = v;
            }
            Act::Invert => {
                let t = self.tab_mut();
                let v = std::mem::take(&mut t.view);
                t.sel.invert(&v);
                t.view = v;
            }
            Act::Undo => {
                self.toast = None;
                match self.undo.pop() {
                    Some(s) => {
                        let l = format!("{} taken back", some(s.len(), "change"));
                        self.job(Job::Undo(s), l, false)
                    }
                    None => self.say("Nothing to undo".into(), false, false),
                }
            }
            Act::Preview => {
                self.preview = if self.preview.is_some() { None } else { self.look_into() };
            }
            Act::ClosePreview => self.preview = None,
            Act::CloseToast => self.toast = None,
            Act::Minimize => self.asks.push_back(Ask::Minimize),
            Act::Maximize => self.asks.push_back(Ask::Maximize),
            Act::Close => self.asks.push_back(Ask::Close),
        }
    }
    /// The selected folder if there is one, else the one that is open.
    fn one_folder(&self) -> String {
        let t = self.tab();
        match t.sel.list(&t.view)[..] {
            [i] if t.entry(i).is_dir() => t.path_of(i),
            _ => self.folder(),
        }
    }
    fn rearrange(&mut self) {
        self.sort_again();
        self.follow();
        // Others may be shown now.
        self.seen().into_iter().for_each(|n| self.weigh(n));
    }
    pub fn sort_again(&mut self) {
        let show = self.show();
        self.tabs.iter_mut().for_each(|t| t.arrange(show));
    }
    /// The filter was changed: the first that is left has the keyboard.
    fn sifted(&mut self) {
        let t = self.tab_mut();
        t.sift();
        t.scroll.set(0.0);
        match t.view.first() {
            Some(i) if !t.filter.is_empty() => t.sel.only(*i),
            _ => t.sel.clear(),
        }
    }
    fn look_into(&mut self) -> Option<Preview> {
        let t = self.tab();
        let i = t.sel.focus.filter(|i| t.sel.has(*i))?;
        let (e, path) = (t.entry(i), t.path_of(i));
        let about = if e.is_dir() { "Folder".into() } else { format!("{} · {}", fmt::size(e.size), fmt::date(&util::local(e.modified), &util::now())) };
        let shown = if e.is_dir() {
            Some(Shown::Nothing)
        } else if e.away() {
            Some(Shown::Away)
        } else {
            jobs::preview(&self.link, path.clone(), e.ext(), (900.0 * self.scale) as u32);
            None
        };
        Some(Preview { path, name: e.name.to_string(), about, shown })
    }

    // ── Keys ──

    pub fn text(&mut self) -> Option<&mut TextBox> {
        match self.typing? {
            Field::Filter => Some(&mut self.tabs[self.on].filter),
            Field::Address => Some(&mut self.address),
            Field::Rename => self.rename.as_mut().map(|r| &mut r.1),
            Field::Find => self.batch.as_mut().map(|b| &mut b.find),
            Field::With => self.batch.as_mut().map(|b| &mut b.with),
        }
    }
    pub fn char(&mut self, c: char) {
        if std::mem::take(&mut self.swallow) || c.is_control() || self.menu.is_some() || self.preview.is_some() {
            return;
        }
        self.dirty = true;
        if self.typing.is_none() {
            if self.batch.is_some() {
                return;
            }
            // Just typing is enough to find something.
            if self.tab().search.is_some() {
                return;
            }
            self.typing = Some(Field::Filter);
            self.tab_mut().filter.go(Go::End, false);
        }
        self.text().unwrap().put(c.encode_utf8(&mut [0; 4]));
        self.typed();
    }
    fn typed(&mut self) {
        if self.typing == Some(Field::Filter) && self.tab().search.is_none() {
            self.sifted();
        }
        if let (Some(Field::Find | Field::With), Some(b)) = (self.typing, &mut self.batch) {
            b.work_out();
        }
    }
    /// Says whether the key meant something.
    pub fn key(&mut self, k: VIRTUAL_KEY, m: Mods, alt: bool) -> bool {
        self.swallow = false;
        let used = self.pressed(k, m, alt);
        self.dirty |= used;
        // Of all shortcuts only this one is also a letter that could be typed.
        self.swallow = used && k == VK_SPACE;
        used
    }
    fn pressed(&mut self, k: VIRTUAL_KEY, m: Mods, alt: bool) -> bool {
        if let Some(menu) = &mut self.menu {
            match k {
                VK_ESCAPE => self.menu = None,
                VK_DOWN => menu.step(1),
                VK_UP => menu.step(-1),
                VK_RETURN => {
                    let act = menu.on.and_then(|i| menu.items.get(i)).map(|i| i.act.clone());
                    act.into_iter().for_each(|a| self.act(a));
                }
                _ => return false,
            }
            return true;
        }
        if self.batch.is_some() && !alt {
            return self.batch_key(k, m);
        }
        if alt {
            match k {
                _ if self.batch.is_some() => return false,
                VK_LEFT => self.act(Act::Back),
                VK_RIGHT => self.act(Act::Forward),
                VK_UP => self.act(Act::Up),
                VK_RETURN => self.act(Act::Properties),
                VK_D => self.act(Act::Address),
                _ => return false,
            }
            return true;
        }
        // Inside a text a space is a letter like any other.
        if k == VK_SPACE && self.typing.is_some_and(|f| f != Field::Filter || !self.tab().filter.is_empty()) {
            return false;
        }
        if self.typing.is_some() && self.edited(k, m) {
            return true;
        }
        let act = match (k, m.ctrl, m.shift) {
            (VK_T, true, false) => Act::NewTab,
            (VK_N, true, false) => Act::NewWindow,
            (VK_W, true, false) => Act::CloseTab(self.on),
            (VK_TAB, true, back) => {
                let n = self.tabs.len();
                Act::Tab((self.on + if back { n - 1 } else { 1 }) % n)
            }
            (VK_L, true, false) | (VK_F4, false, false) => Act::Address,
            (VK_F, true, false) | (VK_F3, false, false) => Act::Filter,
            (VK_F, true, true) | (VK_RETURN, true, false) => Act::Deep,
            (VK_F5, false, false) | (VK_R, true, false) => Act::Refresh,
            (VK_A, true, false) => Act::SelectAll,
            (VK_A, true, true) => Act::Invert,
            (VK_C, true, false) => Act::Copy,
            (VK_C, true, true) => Act::CopyPath,
            (VK_X, true, false) => Act::Cut,
            (VK_V, true, false) => Act::Paste,
            (VK_Z, true, false) => Act::Undo,
            (VK_N, true, true) => Act::NewFolder,
            (VK_H, true, false) => Act::Hidden,
            (VK_1, true, false) => Act::Tiles(false),
            (VK_2, true, false) => Act::Tiles(true),
            (VK_3, true, false) => Act::Split,
            (VK_TAB | VK_F6, false, _) if self.beside.is_some() => Act::Cross,
            (VK_F5, true, false) if self.beside.is_some() => Act::Across { cut: false },
            (VK_F6, true, false) if self.beside.is_some() => Act::Across { cut: true },
            (VK_DELETE, false, false) => Act::Bin,
            (VK_DELETE, false, true) => Act::Erase,
            (VK_F2, false, false) => Act::Rename,
            (VK_APPS, false, _) | (VK_F10, false, true) => {
                let t = self.tab();
                let k = t.sel.focus.filter(|i| t.sel.has(*i)).and_then(|f| t.view.iter().position(|i| *i == f));
                let l = self.lay.list;
                let c = k.map_or(rect(0.0, 0.0, 0.0, 0.0), |k| self.lay.grid.cell(k).offset(0.0, -t.scroll.target()));
                self.typing = None;
                self.menu = Some(self.menu_of_list(l.x + c.x + 40.0, (l.y + c.bottom()).clamp(l.y, l.bottom())));
                return true;
            }
            (VK_SPACE, false, false) => Act::Preview,
            (VK_RETURN, false, _) if self.tab().view.is_empty() && !self.tab().filter.is_empty() && self.tab().search.is_none() => Act::Deep,
            (VK_RETURN, false, _) => Act::Open,
            (VK_BACK, false, _) if !self.tab().filter.is_empty() && self.tab().search.is_none() => {
                self.typing = Some(Field::Filter);
                self.tab_mut().filter.go(Go::End, false);
                return self.edited(k, m);
            }
            (VK_BACK, false, _) => Act::Back,
            (VK_ESCAPE, ..) => return self.escape(),
            _ => return self.walk(k, m),
        };
        self.act(act);
        true
    }
    /// Keys while many files get new names. Nothing gets through to the files behind.
    fn batch_key(&mut self, k: VIRTUAL_KEY, m: Mods) -> bool {
        match k {
            VK_ESCAPE => self.end_batch(false),
            VK_RETURN => self.end_batch(true),
            VK_TAB | VK_UP | VK_DOWN => {
                self.typing = Some(if self.typing == Some(Field::Find) { Field::With } else { Field::Find });
                self.text().into_iter().for_each(|t| t.select_all());
            }
            VK_PRIOR => self.wheel(3.0),
            VK_NEXT => self.wheel(-3.0),
            _ => return self.typing.is_some() && self.edited(k, m),
        }
        true
    }
    /// One thing less, the topmost first.
    fn escape(&mut self) -> bool {
        if self.preview.take().is_some() || self.rename.take().is_some() || self.typing == Some(Field::Address) {
            self.typing = None;
        } else if !self.tab().filter.is_empty() || self.tab().search.is_some() {
            self.act(Act::ClearFilter);
        } else {
            self.typing = None;
            self.tab_mut().sel.clear();
            self.toast = None;
        }
        true
    }
    /// Keys that go through the list.
    fn walk(&mut self, k: VIRTUAL_KEY, m: Mods) -> bool {
        let g = self.lay.grid;
        let page = g.page(self.lay.list.h) as isize;
        let by = match k {
            VK_UP => -(g.cols as isize),
            VK_DOWN => g.cols as isize,
            VK_LEFT if g.cols > 1 => -1,
            VK_RIGHT if g.cols > 1 => 1,
            VK_PRIOR => -page,
            VK_NEXT => page,
            VK_HOME => isize::MIN / 2,
            VK_END => isize::MAX / 2,
            _ => return false,
        };
        let t = self.tab_mut();
        let v = std::mem::take(&mut t.view);
        t.sel.step(&v, by, m);
        t.view = v;
        if self.typing == Some(Field::Filter) {
            self.typing = None;
        }
        self.follow();
        if self.preview.is_some() {
            self.preview = self.look_into();
        }
        true
    }
    /// Keys that change text.
    fn edited(&mut self, k: VIRTUAL_KEY, m: Mods) -> bool {
        let field = self.typing;
        let Some(t) = self.text() else { return false };
        let word = |a, b| if m.ctrl { a } else { b };
        let mut changed = false;
        match k {
            VK_LEFT => t.go(word(Go::WordLeft, Go::Left), m.shift),
            VK_RIGHT => t.go(word(Go::WordRight, Go::Right), m.shift),
            VK_HOME => t.go(Go::Home, m.shift),
            VK_END => t.go(Go::End, m.shift),
            VK_BACK => {
                t.erase(word(Go::WordLeft, Go::Left));
                changed = true;
            }
            VK_DELETE if !m.shift => {
                t.erase(word(Go::WordRight, Go::Right));
                changed = true;
            }
            VK_A if m.ctrl => t.select_all(),
            VK_C | VK_X if m.ctrl && !m.shift => {
                let s = t.selected();
                if s.is_empty() {
                    // Nothing of the text is meant, so perhaps the files are.
                    return field != Some(Field::Filter);
                }
                let _ = transfer::copy_text(&s);
                if k == VK_X {
                    self.text().unwrap().put("");
                    changed = true;
                }
            }
            VK_V if m.ctrl => match transfer::paste_text() {
                Some(s) => {
                    t.put(s.lines().next().unwrap_or(""));
                    changed = true;
                }
                None => return field != Some(Field::Filter),
            },
            VK_RETURN if field == Some(Field::Address) => {
                let s = self.address.text();
                self.typing = None;
                if !s.trim().is_empty() {
                    let to = path::typed(&s, &self.tab().path, |v| std::env::var(v).ok());
                    self.go(&to);
                }
            }
            VK_RETURN | VK_TAB if field == Some(Field::Rename) => self.renamed(),
            // These would do something to the files behind the field.
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_F2 if field != Some(Field::Filter) => {}
            _ => return false,
        }
        if changed {
            self.typed();
        }
        true
    }
    fn renamed(&mut self) {
        let Some((i, t)) = self.rename.take() else { return };
        self.typing = None;
        let (new, old, p) = (t.text(), self.tab().entry(i).name.to_string(), self.tab().path_of(i));
        let new = new.trim().to_string();
        if new == old || new.is_empty() {
            return;
        }
        if let Some(why) = path::refused(&new) {
            return self.say(why.into(), true, false);
        }
        self.job(Job::Rename { path: p, name: new.clone() }, format!("Renamed to {new}"), false);
    }

    // ── The pointer ──

    fn spot(&self, x: f32, y: f32) -> Option<&Act> {
        self.spots.iter().rev().find(|s| s.r.contains(x, y)).map(|s| &s.act)
    }
    /// The point in the list, whose top may be far above the window.
    fn inside(&self, x: f32, y: f32) -> (f32, f32) {
        inside(&self.lay, self.tab(), x, y)
    }
    fn item_at(&self, x: f32, y: f32) -> Option<u32> {
        if self.spot(x, y).is_some() {
            return None;
        }
        item(&self.lay, self.tab(), x, y)
    }
    /// The same in the other half.
    fn far_item(&self, x: f32, y: f32) -> Option<u32> {
        item(&self.far, &self.tabs[self.other()?], x, y)
    }
    /// Something lies over the window, so nothing below it can be used.
    pub fn covered(&self) -> bool {
        self.menu.is_some() || self.preview.is_some() || self.batch.is_some()
    }
    pub fn down(&mut self, x: f32, y: f32, b: Button, m: Mods, twice: bool) {
        self.mouse = Some((x, y));
        self.dirty = true;
        if let Some((f, r, x0)) = self.fields.iter().find(|f| f.1.contains(x, y)).copied() {
            if b == Button::Left {
                if self.typing != Some(f) {
                    self.typing = Some(f);
                }
                let text = self.text().map(|t| t.text()).unwrap_or_default();
                let at = self.gfx.shared.char_at(&text, crate::view::TEXT, 400, x - x0);
                if let Some(t) = self.text() {
                    if twice {
                        t.select_all()
                    } else {
                        t.point(at, m.shift)
                    }
                }
                self.press = Some((Press::Text(f), (r.x, r.y)));
            }
            return;
        }
        if self.rename.is_some() {
            self.renamed();
        }
        if self.menu.is_none() && self.batch.is_none() {
            self.typing = None;
        }
        if !self.covered() {
            self.enter(x, y);
            if b == Button::Left && self.frame.edge.contains(x, y) {
                self.press = Some((Press::Edge, (x, y)));
                return;
            }
        }
        if let Some((thumb, _)) = self.lay.bar.filter(|b| b.1.contains(x, y) && self.spot(x, y).is_none()) {
            let hold = if thumb.contains(x, y) { y - thumb.y } else { thumb.h / 2.0 };
            self.press = Some((Press::Thumb(hold), (x, y)));
            return self.moved(x, y, m);
        }
        if let Some(act) = self.spot(x, y).cloned() {
            match (b, act) {
                (Button::Left, Act::Tab(i)) => self.act(Act::Tab(i)),
                (Button::Left, act) => self.press = Some((Press::Spot(act), (x, y))),
                (Button::Middle, Act::Tab(i)) => self.act(Act::CloseTab(i)),
                (Button::Middle, Act::Go(p)) => self.open_tab(&p),
                (Button::Right, Act::Go(p) | Act::Fold(_, p)) => self.menu = Some(self.menu_of_place(p, x, y)),
                (Button::Right, Act::CloseMenu) => {
                    self.menu = None;
                    self.spots.clear();
                    self.down(x, y, b, m, false);
                }
                _ => {}
            }
            return;
        }
        if !self.lay.list.contains(x, y) {
            return;
        }
        let hit = self.item_at(x, y);
        match (b, hit) {
            (Button::Left, Some(i)) if twice => {
                self.tab_mut().sel.only(i);
                self.act(Act::Open);
            }
            (Button::Left, Some(i)) => {
                let on = self.tab().sel.has(i);
                if !on && !m.ctrl && !m.shift && !self.on_name(i, x) {
                    // Beside the name begins a frame, and a click alone still selects.
                    self.click(i, m);
                    let from = self.inside(x, y);
                    self.press = Some((Press::Band { from, kept: vec![] }, (x, y)));
                    return;
                }
                let again = on && !m.ctrl && !m.shift;
                if !again {
                    self.click(i, m);
                }
                self.press = Some((Press::Item { i, again }, (x, y)));
            }
            (Button::Left, None) => {
                let t = self.tab_mut();
                let kept = if m.ctrl { t.sel.list(&t.view) } else { vec![] };
                if !m.ctrl {
                    t.sel.clear();
                }
                let from = self.inside(x, y);
                self.press = Some((Press::Band { from, kept }, (x, y)));
            }
            (Button::Right, hit) => {
                match hit {
                    Some(i) if !self.tab().sel.has(i) => self.tab_mut().sel.only(i),
                    None => self.tab_mut().sel.clear(),
                    _ => {}
                }
                if m.shift {
                    self.act(Act::More);
                } else {
                    self.menu = Some(self.menu_of_list(x, y));
                }
            }
            (Button::Middle, Some(i)) if self.tab().entry(i).is_dir() => {
                let p = self.tab().path_of(i);
                self.open_tab(&p);
            }
            _ => {}
        }
    }
    fn click(&mut self, i: u32, m: Mods) {
        let t = self.tab_mut();
        let v = std::mem::take(&mut t.view);
        t.sel.click(&v, i, m);
        t.view = v;
        if self.preview.is_some() {
            self.preview = self.look_into();
        }
    }
    /// Whether the pointer is on the name or icon, where files are taken hold of.
    fn on_name(&self, i: u32, x: f32) -> bool {
        self.cfg.grid || x - self.lay.list.x < 44.0 + self.gfx.shared.measure(&self.tab().entry(i).name, crate::view::TEXT, 400, None).0
    }
    pub fn moved(&mut self, x: f32, y: f32, _: Mods) {
        let was = self.under();
        self.mouse = Some((x, y));
        self.dirty |= was != self.under();
        let Some((press, (px, py))) = self.press.clone() else { return };
        let far = (x - px).abs().max((y - py).abs()) > 5.0;
        match press {
            Press::Item { .. } if far => {
                self.press = None;
                let p = self.tab().chosen();
                self.asks.push_back(Ask::Drag(p));
            }
            Press::Band { from, kept } if far || self.band.is_some() => {
                let to = self.inside(x, y);
                let r = rect(from.0.min(to.0), from.1.min(to.1), (from.0 - to.0).abs(), (from.1 - to.1).abs());
                self.band = Some(r);
                let g = self.lay.grid;
                let t = self.tab_mut();
                t.sel.clear();
                kept.iter().for_each(|i| t.sel.set(*i, true));
                for k in g.touched(r) {
                    if let Some(i) = t.view.get(k) {
                        t.sel.set(*i, true);
                        t.sel.focus = Some(*i);
                    }
                }
                self.dirty = true;
            }
            Press::Thumb(hold) => {
                if let Some((thumb, way)) = self.lay.bar {
                    let k = ((y - hold - way.y) / (way.h - thumb.h).max(1.0)).clamp(0.0, 1.0);
                    let to = k * self.reach();
                    self.tab_mut().scroll.set(to);
                    self.dirty = true;
                }
            }
            Press::Edge => {
                let most = (self.frame.width * 0.45).max(NARROWEST);
                self.cfg.side = Some(x.clamp(NARROWEST, most) as u16);
                self.dirty = true;
            }
            Press::Text(f) => {
                if let Some((_, _, x0)) = self.fields.iter().find(|q| q.0 == f).copied() {
                    let text = self.text().map(|t| t.text()).unwrap_or_default();
                    let at = self.gfx.shared.char_at(&text, crate::view::TEXT, 400, x - x0);
                    self.text().into_iter().for_each(|t| t.point(at, true));
                    self.dirty = true;
                }
            }
            _ => {}
        }
    }
    pub fn up(&mut self, x: f32, y: f32) {
        self.dirty = true;
        self.band = None;
        match self.press.take() {
            Some((Press::Spot(act), _)) if self.spot(x, y) == Some(&act) => self.act(act),
            Some((Press::Item { i, again: true }, _)) => self.tab_mut().sel.only(i),
            _ => {}
        }
    }
    /// The button was let go somewhere we do not hear of.
    pub fn release(&mut self) {
        self.press = None;
        self.band = None;
        self.dirty = true;
    }
    pub fn leave(&mut self) {
        self.dirty |= self.mouse.take().is_some();
    }
    /// What the pointer is on, to paint only when that changes.
    fn under(&self) -> (Option<Act>, [Option<u32>; 2], [bool; 3]) {
        let Some((x, y)) = self.mouse else { return Default::default() };
        let bar = |l: &Layout| l.bar.is_some_and(|b| b.1.contains(x, y));
        (self.spot(x, y).cloned(), [item(&self.lay, self.tab(), x, y), self.far_item(x, y)], [bar(&self.lay), bar(&self.far), self.frame.side.contains(x, y)])
    }
    pub fn hovers(&self, r: Rect) -> bool {
        self.mouse.is_some_and(|(x, y)| r.contains(x, y))
    }
    pub fn presses(&self, act: &Act) -> bool {
        matches!(&self.press, Some((Press::Spot(a), _)) if a == act)
    }
    pub fn scrolling(&self) -> bool {
        !self.asleep && matches!(self.press, Some((Press::Thumb(_), _)))
    }
    /// The pointer pulls at the edge of the side bar, or could.
    pub fn on_edge(&self) -> bool {
        matches!(self.press, Some((Press::Edge, _))) || (self.press.is_none() && !self.covered() && self.hovers(self.frame.edge))
    }
    /// How far the list can go.
    pub fn reach(&self) -> f32 {
        (self.lay.grid.height() + 8.0 - self.lay.list.h).max(0.0)
    }
    fn scroll_to(&mut self, y: f32, softly: bool) {
        let y = y.clamp(0.0, self.reach());
        let spring = (softly && self.look.animations).then_some(SCROLL);
        self.tab_mut().scroll.go(Instant::now(), y, spring);
        self.dirty = true;
    }
    pub fn wheel(&mut self, notches: f32) {
        let far = notches * 90.0;
        if let Some(b) = &mut self.batch {
            // How far it can go is known where it is painted.
            b.top = (b.top - far).max(0.0);
            self.dirty = true;
        } else if self.covered() {
        } else if self.hovers(self.frame.side) {
            let spring = self.look.animations.then_some(SCROLL);
            self.side_scroll.go(Instant::now(), (self.side_scroll.target() - far).clamp(0.0, self.side_reach), spring);
            self.dirty = true;
        } else if self.hovers(self.far.pane) {
            self.aside(|a| a.scroll_to(a.tab().scroll.target() - far, true));
        } else {
            self.scroll_to(self.tab().scroll.target() - far, true);
        }
    }
    /// Bring what has the keyboard into sight.
    pub fn follow(&mut self) {
        let t = self.tab();
        let Some(k) = t.sel.focus.and_then(|f| t.view.iter().position(|i| *i == f)) else { return };
        let g = Grid::new(self.cfg.grid, self.lay.list.w, t.view.len());
        let (c, at, h) = (g.cell(k), t.scroll.target(), self.lay.list.h);
        self.lay.grid = g;
        if c.y < at {
            self.scroll_to(c.y, true);
        } else if c.bottom() > at + h {
            self.scroll_to(c.bottom() - h + 4.0, true);
        }
    }

    // ── Files held over the window ──

    pub fn held(&mut self, what: Held, files: &[String]) -> Way {
        let (x, y, ctrl, shift, dropped) = match what {
            Held::Gone => {
                self.dirty |= self.target.take().is_some();
                return Way::No;
            }
            Held::Over { x, y, ctrl, shift } => (x, y, ctrl, shift, false),
            Held::Dropped { x, y, ctrl, shift } => (x, y, ctrl, shift, true),
        };
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        let was = self.target.take();
        let into = |p: &str| path::server(p).is_none().then(|| Target { path: p.into(), item: None });
        // A row under the pointer may have a button that is of no use now.
        self.target = match self.spot(x, y).filter(|a| !matches!(a, Act::Weigh(_))) {
            Some(Act::Go(p) | Act::Fold(_, p)) => into(p),
            Some(Act::Tab(i)) => self.tabs.get(*i).and_then(|t| into(&t.path)),
            Some(_) => None,
            None => {
                let near = |l: &Layout, t: &Tab| {
                    if !l.list.contains(x, y) {
                        return None;
                    }
                    match item(l, t, x, y).filter(|i| t.entry(*i).is_dir()) {
                        Some(i) => Some(Target { path: t.path_of(i), item: Some((t.id, i)) }),
                        None if t.search.is_none() => into(&t.path),
                        None => None,
                    }
                };
                near(&self.lay, self.tab()).or_else(|| near(&self.far, &self.tabs[self.other()?]))
            }
        };
        let way = self.target.as_ref().map_or(Way::No, |t| way(files, &t.path, ctrl, shift));
        if way == Way::No {
            self.target = None;
        }
        self.dirty |= was != self.target;
        if let Some(to) = self.target.clone().filter(|_| dropped).map(|t| t.path) {
            let (n, from) = (some(files.len(), "item"), files.to_vec());
            let to_name = path::name(&to).to_string();
            if way == Way::Copy {
                self.job(Job::Copy { from, to }, format!("{n} copied to {to_name}"), false);
            } else {
                self.job(Job::Move { from, to }, format!("{n} moved to {to_name}"), false);
            }
        }
        way
    }

    // ── Menus ──

    fn menu_of_list(&self, x: f32, y: f32) -> Menu {
        use crate::view::g;
        let t = self.tab();
        let on = t.sel.list(&t.view);
        let mut v: Vec<Item> = vec![];
        if on.is_empty() {
            v.push(Item::new(g::FOLDER_NEW, "New folder", "Ctrl+Shift+N", Act::NewFolder));
            v.push(Item::new(g::FILE, "New text file", "", Act::NewFile));
            v.push(Item::line());
            if transfer::ready() {
                v.push(Item::new(g::PASTE, "Paste", "Ctrl+V", Act::Paste));
            }
            if !self.undo.is_empty() {
                v.push(Item::new(g::UNDO, "Undo", "Ctrl+Z", Act::Undo));
            }
            v.push(Item::new(g::CHECK, "Select all", "Ctrl+A", Act::SelectAll));
            v.push(Item::new(g::REFRESH, "Refresh", "F5", Act::Refresh));
            let dirs: Vec<_> = t.view.iter().filter(|i| self.size_of(**i) == sizes::Shown::Ask).map(|i| t.path_of(*i)).collect();
            if !dirs.is_empty() && !self.cfg.grid {
                v.push(Item::new(g::SIZE, "Count folder sizes", "", Act::Weigh(dirs)));
            }
            v.push(Item::new(
                if self.cfg.hidden { g::HIDE } else { g::SEE },
                if self.cfg.hidden { "Hide hidden files" } else { "Show hidden files" },
                "Ctrl+H",
                Act::Hidden,
            ));
        } else {
            let dir = on.len() == 1 && t.entry(on[0]).is_dir();
            v.push(Item::new(if dir { g::FOLDER } else { g::OPEN }, "Open", "Enter", Act::Open));
            if dir {
                v.push(Item::new(g::TAB, "Open in new tab", "", Act::OpenNew));
                let p = t.path_of(on[0]);
                v.push(if self.cfg.pins.contains(&p) {
                    Item::new(g::UNPIN, "Unpin", "", Act::Unpin(p))
                } else {
                    Item::new(g::PIN, "Pin to the side", "", Act::Pin(p))
                });
            } else if on.len() == 1 {
                v.push(Item::new(g::OPEN_WITH, "Open with…", "", Act::OpenWith));
                v.push(Item::new(g::EYE, "Preview", "Space", Act::Preview));
            }
            v.push(Item::line());
            v.push(Item::new(g::CUT, "Cut", "Ctrl+X", Act::Cut));
            v.push(Item::new(g::COPY, "Copy", "Ctrl+C", Act::Copy));
            v.push(Item::new(g::LINK, "Copy path", "Ctrl+Shift+C", Act::CopyPath));
            if self.beside.is_some() {
                v.push(Item::new(g::ACROSS, "Copy to other side", "Ctrl+F5", Act::Across { cut: false }));
                v.push(Item::new(g::ACROSS, "Move to other side", "Ctrl+F6", Act::Across { cut: true }));
            }
            v.push(Item::line());
            v.push(Item::new(g::RENAME, if on.len() > 1 { "Rename all…" } else { "Rename" }, "F2", Act::Rename));
            v.push(Item::new(g::DELETE, "Delete", "Del", Act::Bin));
        }
        v.push(Item::line());
        v.push(Item::new(g::TERMINAL, "Open terminal here", "", Act::Terminal));
        v.push(Item::new(g::INFO, "Properties", "Alt+Enter", Act::Properties));
        v.push(Item::new(g::MORE, "More from Windows", "", Act::More));
        // What cannot be done here is not offered, nor the lines around it.
        v.retain(|i| !self.listed_only(&i.act));
        v.dedup_by(|a, b| a.is_line() && b.is_line());
        if v.first().is_some_and(Item::is_line) {
            v.remove(0);
        }
        Menu::new(v, x, y)
    }
    fn menu_of_options(&self) -> Menu {
        use crate::view::g;
        let (tiles, two, r) = (self.cfg.grid, self.beside.is_some(), self.frame.options);
        let usual = usual::on();
        let v = vec![
            Item::new(g::ROWS, "Details", "Ctrl+1", Act::Tiles(false)).lit(!tiles),
            Item::new(g::TILES, "Pictures", "Ctrl+2", Act::Tiles(true)).lit(tiles),
            Item::new(g::HALVES, "Two folders side by side", "Ctrl+3", Act::Split).lit(two),
            Item::new(g::SEE, "Hidden files", "Ctrl+H", Act::Hidden).lit(self.cfg.hidden),
            Item::line(),
            Item::new(g::FOLDER, if usual { "Brisk is the default explorer" } else { "Make Brisk the default explorer" }, "", Act::Usual(!usual)).lit(usual),
        ];
        Menu::new(v, r.right(), r.bottom() + 4.0)
    }
    fn menu_of_place(&self, p: String, x: f32, y: f32) -> Menu {
        use crate::view::g;
        let mut v = vec![Item::new(g::FOLDER, "Open", "", Act::Go(p.clone())), Item::new(g::TAB, "Open in new tab", "Middle click", Act::GoNew(p.clone()))];
        if self.cfg.pins.contains(&p) {
            v.push(Item::new(g::UNPIN, "Unpin", "", Act::Unpin(p)));
        }
        Menu::new(v, x, y)
    }
}

fn inside(l: &Layout, t: &Tab, x: f32, y: f32) -> (f32, f32) {
    (x - l.list.x, y - l.list.y + t.scroll.value(Instant::now()))
}
fn item(l: &Layout, t: &Tab, x: f32, y: f32) -> Option<u32> {
    if !l.list.contains(x, y) {
        return None;
    }
    let (x, y) = inside(l, t, x, y);
    l.grid.at(x, y).and_then(|k| t.view.get(k).copied())
}
/// Where these steps have changed something.
fn places(steps: &[Step]) -> Vec<String> {
    let of = |s: &Step| match s {
        Step::Moved { from, to } => vec![from.clone(), to.clone()],
        Step::Made(p) | Step::Binned { from: p, .. } => vec![p.clone()],
    };
    steps.iter().flat_map(of).collect()
}
/// Where this is going to change something, as far as one can tell beforehand.
fn concerned(job: &Job) -> Vec<String> {
    match job {
        Job::Copy { to, .. } | Job::Paste { to } => vec![to.clone()],
        Job::Move { from, to } => from.iter().chain([to]).cloned().collect(),
        Job::Bin(p) | Job::Erase(p) => p.clone(),
        Job::Rename { path, .. } => vec![path.clone()],
        Job::RenameAll(n) => n.iter().flat_map(|n| [n.0.clone(), n.1.clone()]).collect(),
        Job::Folder { dir, .. } | Job::File { dir, .. } => vec![dir.clone()],
        Job::Undo(steps) => places(steps),
    }
}

fn palette(l: &Look) -> Palette {
    Palette::new(l.dark, color::rgb(l.accent.unwrap_or(0x4c8dff)))
}

/// Between disks files are copied, on the same one they are moved, unless a key says otherwise. Never into themselves.
fn way(files: &[String], to: &str, ctrl: bool, shift: bool) -> Way {
    let there = files.iter().all(|f| path::parent(f).is_some_and(|p| p.trim_end_matches('\\').eq_ignore_ascii_case(to.trim_end_matches('\\'))));
    let disk = |p: &str| path::disk(p).to_lowercase();
    if files.iter().any(|f| path::within(to, f)) || (there && !ctrl) {
        Way::No
    } else if ctrl || (!shift && files.iter().any(|f| disk(f) != disk(to))) {
        Way::Copy
    } else {
        Way::Move
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn where_files_may_go() {
        let f = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(way(&f(&[r"C:\a\x"]), r"C:\b", false, false), Way::Move);
        assert_eq!(way(&f(&[r"C:\a\x"]), r"c:\b", true, false), Way::Copy);
        assert_eq!(way(&f(&[r"C:\a\x"]), r"D:\", false, false), Way::Copy);
        assert_eq!(way(&f(&[r"C:\a\x"]), r"D:\", false, true), Way::Move);
        // What one server shares can be on several disks.
        assert_eq!(way(&f(&[r"\\srv\one\x"]), r"\\srv\two", false, false), Way::Copy);
        assert_eq!(way(&f(&[r"\\srv\one\x"]), r"\\srv\One\b", false, false), Way::Move);
        // Where they are already, only a copy makes sense.
        assert_eq!(way(&f(&[r"C:\a\x"]), r"C:\a", false, false), Way::No);
        assert_eq!(way(&f(&[r"C:\a\x"]), r"C:\a\", true, false), Way::Copy);
        assert_eq!(way(&f(&[r"C:\x"]), r"C:\", false, false), Way::No);
        for ctrl in [true, false] {
            assert_eq!(way(&f(&[r"C:\a"]), r"C:\a\b", ctrl, false), Way::No);
            assert_eq!(way(&f(&[r"C:\a"]), r"C:\a", ctrl, false), Way::No);
        }
    }
}
