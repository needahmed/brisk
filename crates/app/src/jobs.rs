//! Slow work, on threads of its own. Every answer is a message, and the window sleeps until one comes.
use crate::sizes::What;
use brisk_core::filter::Filter;
use brisk_core::path;
use brisk_core::sort::{sorted, Order};
use brisk_core::Entry;
use brisk_platform::dir::{self, Fault};
use brisk_platform::drives::{self, Drive};
use brisk_platform::icons::{self, Face, Pixels};
use brisk_platform::ops::Done;
use brisk_platform::util::shell_thread;
use brisk_platform::watch::Watch;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub enum Msg {
    Listed {
        tab: u64,
        run: u64,
        what: Result<Vec<Entry>, Fault>,
        order: Vec<u32>,
        took: Duration,
        watch: Option<Watch>,
        /// Whether looking into all its folders would cost little.
        quick: bool,
    },
    /// Results of a search. More may follow until `done`.
    Found {
        tab: u64,
        run: u64,
        what: Vec<Entry>,
        done: bool,
        took: Duration,
    },
    Changed {
        tab: u64,
        run: u64,
    },
    /// How much folders hold. More follow until `done`.
    Weighed {
        tab: u64,
        id: u64,
        what: Vec<(String, What)>,
        done: bool,
    },
    /// The folders in a folder, and whether they are hidden.
    Kids(String, Vec<(String, bool)>),
    /// Brisk opens folders from now on, or no longer.
    Usual(bool, Result<(), String>),
    Drives(Vec<Drive>),
    /// Somebody has told a server who they are, or left it at `Ok(false)`.
    Signed(Result<bool, String>),
    Face(String, Option<Face>),
    Icon(i32, Option<Pixels>),
    Thumb(String, Option<Pixels>),
    Preview(String, Content),
    /// `rename`: the name of what was made is to be chosen now. `undo`: this took something back. `touched`: where
    /// something was to be done, whether it was or not.
    Done {
        done: Done,
        label: String,
        rename: bool,
        undo: bool,
        touched: Vec<String>,
    },
}
pub enum Content {
    Picture(Pixels),
    Text(String),
    Nothing,
}

/// The way back to the window. Without one (in tests), messages just wait to be read.
#[derive(Clone)]
pub struct Link {
    tx: Sender<Msg>,
    pub window: Arc<AtomicIsize>,
}
impl Link {
    pub fn new() -> (Link, Receiver<Msg>) {
        let (tx, rx) = channel();
        (Link { tx, window: Default::default() }, rx)
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        crate::win::wake(self.window.load(Relaxed));
    }
}

fn thread(name: &str, f: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(f) {
        eprintln!("cannot start a thread: {e}");
    }
}

/// What is shown at all, in order.
pub fn arrange(e: &[Entry], order: Order, hidden: bool) -> Vec<u32> {
    sorted(e, (0..e.len() as u32).filter(|i| hidden || !e[*i as usize].hidden()), order)
}

pub fn list(link: &Link, tab: u64, run: u64, path: String, order: Order, hidden: bool, stop: Arc<AtomicBool>) {
    let link = link.clone();
    thread("list", move || {
        let t = Instant::now();
        let l = link.clone();
        // Listening starts before reading, or a change in between would be missed.
        // To listen is to keep the folder open, and a stick with something open cannot be taken out safely.
        // What a server shares cannot be listened to.
        let watch = if drives::loose(&path) || path::server(&path).is_some() { None } else { Watch::new(&path, move || l.send(Msg::Changed { tab, run })) };
        let what = dir::read(&path, &stop);
        let order = what.as_ref().map(|e| arrange(e, order, hidden)).unwrap_or_default();
        if !stop.load(Relaxed) {
            let took = t.elapsed();
            link.send(Msg::Listed { tab, run, what, order, took, watch, quick: drives::quick(&path) });
        }
    });
}

/// More than anybody will look through.
pub const MOST: usize = 20_000;

pub fn search(link: &Link, tab: u64, run: u64, root: String, query: &str, hidden: bool, stop: Arc<AtomicBool>) {
    let (link, filter) = (link.clone(), Filter::new(query));
    thread("search", move || {
        let t = Instant::now();
        let got = Mutex::new((Vec::new(), 0usize, Instant::now()));
        let full = AtomicBool::new(false);
        let wanted = |e: &Entry, b: &mut String| (hidden || !e.hidden()) && filter.matches(&e.name, b);
        dir::walk(&root, &stop, wanted, |mut hits| {
            let mut g = got.lock().unwrap();
            hits.truncate(MOST - g.1);
            g.1 += hits.len();
            g.0.append(&mut hits);
            if g.1 >= MOST {
                full.store(true, Relaxed);
                stop.store(true, Relaxed);
            }
            if g.2.elapsed() > Duration::from_millis(60) && !g.0.is_empty() {
                g.2 = Instant::now();
                link.send(Msg::Found { tab, run, what: std::mem::take(&mut g.0), done: false, took: t.elapsed() });
            }
        });
        if !stop.load(Relaxed) || full.load(Relaxed) {
            link.send(Msg::Found { tab, run, what: got.into_inner().unwrap().0, done: true, took: t.elapsed() });
        }
    });
}

/// Add up what these folders hold. With a limit nobody has asked for it: then it waits for a moment, in case somebody is
/// only passing through, and gives up on what takes longer.
pub fn weigh(link: &Link, tab: u64, id: u64, folders: Vec<String>, limit: Option<Duration>, stop: Arc<AtomicBool>) {
    let link = link.clone();
    thread("weigh", move || {
        if limit.is_some() {
            std::thread::sleep(Duration::from_millis(60));
        }
        let got = Mutex::new((Vec::new(), Instant::now()));
        let left = Mutex::new(vec![true; folders.len()]);
        dir::weigh(&folders, &stop, limit.map(|l| Instant::now() + l), |n, w| {
            left.lock().unwrap()[n] = false;
            let mut g = got.lock().unwrap();
            g.0.push((folders[n].clone(), w.map_or(What::Closed, What::Known)));
            if g.1.elapsed() > Duration::from_millis(80) {
                g.1 = Instant::now();
                link.send(Msg::Weighed { tab, id, what: std::mem::take(&mut g.0), done: false });
            }
        });
        let mut what = got.into_inner().unwrap().0;
        what.extend(folders.iter().zip(left.into_inner().unwrap()).filter(|f| f.1).map(|f| (f.0.clone(), What::Later)));
        link.send(Msg::Weighed { tab, id, what, done: true });
    });
}

pub fn kids(link: &Link, path: String) {
    let link = link.clone();
    thread("kids", move || {
        let e = dir::read(&path, &AtomicBool::new(false)).unwrap_or_default();
        link.send(Msg::Kids(path, crate::tree::folders(&e)));
    });
}

pub fn usual(link: &Link, on: bool) {
    let link = link.clone();
    shell_thread("usual", move || link.send(Msg::Usual(on, brisk_platform::usual::set(on))));
}

pub fn look_for_drives(link: &Link) {
    let link = link.clone();
    thread("drives", move || link.send(Msg::Drives(brisk_platform::drives::list())));
}

pub fn sign_in(link: &Link, path: String) {
    let link = link.clone();
    shell_thread("sign in", move || link.send(Msg::Signed(brisk_platform::net::sign_in(link.window.load(Relaxed), &path))));
}

const READ: usize = 64 * 1024;

pub fn preview(link: &Link, path: String, ext: &str, px: u32) {
    let (link, ext) = (link.clone(), ext.to_lowercase());
    shell_thread("preview", move || {
        let text = || {
            use std::io::Read;
            let mut b = vec![];
            std::fs::File::open(&path).ok()?.take(READ as u64).read_to_end(&mut b).ok()?;
            brisk_core::text::decode(&b)
        };
        let c = match icons::thumb(&path, px, false) {
            Some(p) if PICTURES.contains(&ext.as_str()) => Content::Picture(p),
            other => match (text(), other) {
                (Some(t), _) => Content::Text(t),
                (None, Some(p)) => Content::Picture(p),
                _ => Content::Nothing,
            },
        };
        link.send(Msg::Preview(path, c));
    });
}
/// Files whose picture is what they are about. Of others, the text says more.
const PICTURES: [&str; 28] = [
    "png", "jpg", "jpeg", "jfif", "gif", "bmp", "webp", "heic", "avif", "tif", "tiff", "ico", "svg", "raw", "dng", "cr2", "nef", "arw", "psd", "mp4", "mov",
    "mkv", "avi", "webm", "wmv", "m4v", "pdf", "jxl",
];

/// Something the list wants a picture of.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Want {
    /// A path or a mere name, its attributes, and whether to ask the file itself.
    Face(String, u32, bool),
    Icon(i32),
    /// A key that changes with the file, the path, and whether only the icon will do.
    Thumb(String, String, bool),
}
#[derive(Default)]
struct Desk {
    want: Vec<Want>,
    busy: HashSet<Want>,
}
/// Threads that fetch pictures. They always work on what is on the screen now: the list of wishes is replaced as a
/// whole with every painting, so what was scrolled past is forgotten.
pub struct Shelf(Arc<(Mutex<Desk>, Condvar)>);

impl Shelf {
    pub fn new(link: &Link, icon_px: Arc<AtomicIsize>, thumb_px: Arc<AtomicIsize>) -> Shelf {
        let desk: Arc<(Mutex<Desk>, Condvar)> = Default::default();
        for _ in 0..4 {
            let (link, desk, icon_px, thumb_px) = (link.clone(), desk.clone(), icon_px.clone(), thumb_px.clone());
            shell_thread("pictures", move || loop {
                let w = {
                    let mut d = desk.0.lock().unwrap();
                    while d.want.is_empty() {
                        d = desk.1.wait(d).unwrap();
                    }
                    let w = d.want.remove(0);
                    d.busy.insert(w.clone());
                    w
                };
                link.send(match &w {
                    Want::Face(k, attrs, real) => Msg::Face(k.clone(), icons::face(k, *attrs, *real)),
                    Want::Icon(i) => Msg::Icon(*i, icons::icon(*i, icon_px.load(Relaxed) as u32)),
                    Want::Thumb(k, path, only) => Msg::Thumb(k.clone(), icons::thumb(path, thumb_px.load(Relaxed) as u32, *only)),
                });
                desk.0.lock().unwrap().busy.remove(&w);
            });
        }
        Shelf(desk)
    }
    pub fn idle(&self) -> bool {
        let d = self.0 .0.lock().unwrap();
        d.want.is_empty() && d.busy.is_empty()
    }
    pub fn want(&self, mut w: Vec<Want>) {
        let mut d = self.0 .0.lock().unwrap();
        w.retain(|w| !d.busy.contains(w));
        let any = !w.is_empty();
        d.want = w;
        drop(d);
        if any {
            self.0 .1.notify_all();
        }
    }
}
