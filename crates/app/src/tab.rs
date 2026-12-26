//! One tab: a folder or a search, what of it is shown, and where one was before.
use crate::jobs::{self, Link};
use crate::sizes::Count;
use brisk_core::edit::TextBox;
use brisk_core::filter::Filter;
use brisk_core::history::{History, Place};
use brisk_core::path;
use brisk_core::select::Selection;
use brisk_core::sort::Order;
use brisk_core::Entry;
use brisk_draw::motion::Animated;
use brisk_platform::dir::Fault;
use brisk_platform::watch::Watch;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What to do once the folder is there.
#[derive(Clone, Debug, Default)]
pub struct Then {
    pub scroll: Option<f32>,
    pub select: Vec<String>,
    /// Begin to change the name of the one selected.
    pub rename: bool,
}

pub struct Tab {
    pub id: u64,
    /// Where it is, or on its way to.
    pub path: String,
    /// The folder that `entries` are in: for a moment still the one before.
    pub dir: String,
    pub entries: Vec<Entry>,
    /// All that may be shown, in order; `view` is what the filter leaves of it.
    order: Vec<u32>,
    pub view: Vec<u32>,
    pub sel: Selection,
    pub scroll: Animated,
    pub history: History,
    pub fault: Option<Fault>,
    pub since: Option<Instant>,
    pub took: Duration,
    pub filter: TextBox,
    /// What is looked for below this folder, and whether that is over.
    pub search: Option<(String, bool)>,
    pub then: Then,
    /// Something changed while another tab was in front.
    pub stale: bool,
    pub run: u64,
    stop: Arc<AtomicBool>,
    pub watch: Option<Watch>,
    /// The disk is one on which looking into many folders costs little.
    pub quick: bool,
    /// Folders whose content is being added up.
    pub counts: Vec<Count>,
    /// It was opened only to have something in the other half of the window.
    pub guest: bool,
}

/// How things are to be shown, the same for all tabs.
#[derive(Clone, Copy)]
pub struct Show {
    pub order: Order,
    pub hidden: bool,
}

impl Tab {
    pub fn new(id: u64) -> Tab {
        Tab {
            id,
            path: String::new(),
            dir: String::new(),
            entries: vec![],
            order: vec![],
            view: vec![],
            sel: Selection::default(),
            scroll: Animated::new(0.0),
            history: History::default(),
            fault: None,
            since: None,
            took: Duration::ZERO,
            filter: TextBox::default(),
            search: None,
            then: Then::default(),
            stale: false,
            run: 0,
            stop: Default::default(),
            watch: None,
            quick: false,
            counts: vec![],
            guest: false,
        }
    }
    fn begin(&mut self) -> (u64, Arc<AtomicBool>) {
        self.stop.store(true, Relaxed);
        self.stop = Default::default();
        self.run += 1;
        self.stale = false;
        self.since = Some(Instant::now());
        (self.run, self.stop.clone())
    }
    fn here(&self) -> Place {
        let focus = self.sel.focus.and_then(|i| self.entries.get(i as usize)).map(|e| e.name.to_string());
        Place { path: self.path.clone(), scroll: self.scroll.target(), focus }
    }
    pub fn go(&mut self, link: &Link, show: Show, to: &str) {
        if to == self.path && self.search.is_none() && self.fault.is_none() {
            return self.refresh(link, show);
        }
        // Going up selects the folder one comes from.
        let from = path::within(&self.path, to).then(|| path::crumbs(&self.path).into_iter().find(|c| path::parent(&c.1).as_deref() == Some(to))).flatten();
        if !self.path.is_empty() && self.path != to {
            let here = self.here();
            self.history.leave(here);
        }
        self.then = Then { select: from.map(|c| c.0).into_iter().collect(), ..Default::default() };
        self.read(link, show, to.into());
    }
    pub fn back(&mut self, link: &Link, show: Show, ahead: bool) {
        let here = self.here();
        let p = if ahead { self.history.forward(here) } else { self.history.back(here) };
        if let Some(p) = p {
            self.then = Then { scroll: Some(p.scroll), select: p.focus.into_iter().collect(), rename: false };
            self.read(link, show, p.path);
        }
    }
    fn read(&mut self, link: &Link, show: Show, to: String) {
        self.path = to;
        self.filter = TextBox::default();
        self.search = None;
        self.counts.clear();
        let (run, stop) = self.begin();
        jobs::list(link, self.id, run, self.path.clone(), show.order, show.hidden, stop);
    }
    pub fn refresh(&mut self, link: &Link, show: Show) {
        if let Some((q, _)) = self.search.clone() {
            return self.look(link, show, &q);
        }
        let (run, stop) = self.begin();
        jobs::list(link, self.id, run, self.path.clone(), show.order, show.hidden, stop);
    }
    /// Search everything below.
    pub fn look(&mut self, link: &Link, show: Show, query: &str) {
        let (run, stop) = self.begin();
        self.counts.clear();
        self.watch = None;
        self.dir = self.path.clone();
        self.search = Some((query.into(), false));
        self.put(vec![], vec![]);
        jobs::search(link, self.id, run, self.path.clone(), query, show.hidden, stop);
    }
    fn put(&mut self, entries: Vec<Entry>, order: Vec<u32>) {
        self.sel = Selection::new(entries.len());
        (self.entries, self.order) = (entries, order);
        self.scroll.set(0.0);
        self.sift();
    }
    /// The answer. Says whether something new was selected that ought to be seen, and whether its name is to be changed now.
    pub fn listed(&mut self, what: Result<Vec<Entry>, Fault>, order: Vec<u32>, took: Duration, watch: Option<Watch>) -> (bool, bool) {
        let same = self.dir == self.path && self.search.is_none();
        let mut then = std::mem::take(&mut self.then);
        (self.since, self.took, self.watch, self.search) = (None, took, watch, None);
        self.fault = what.as_ref().err().cloned();
        let entries = what.unwrap_or_default();
        if same {
            // The same folder, a little later: nothing may jump.
            let kept: Vec<u32> = self.sel.list(&self.order);
            let kept: HashSet<&str> = kept.iter().map(|i| &*self.entries[*i as usize].name).collect();
            let focus = self.sel.focus.map(|i| self.entries[i as usize].name.clone());
            let mut sel = Selection::new(entries.len());
            for (i, e) in entries.iter().enumerate() {
                if kept.contains(&*e.name) {
                    sel.set(i as u32, true);
                }
                if focus.as_ref() == Some(&e.name) {
                    sel.focus = Some(i as u32);
                }
            }
            self.sel = sel;
            (self.entries, self.order) = (entries, order);
            self.sift();
        } else {
            self.dir = self.path.clone();
            self.put(entries, order);
        }
        if let Some(s) = then.scroll {
            self.scroll.set(s);
        }
        if then.select.is_empty() {
            return (false, false);
        }
        let names: HashSet<String> = then.select.drain(..).map(|n| n.to_lowercase()).collect();
        let hits: Vec<u32> = self.view.iter().copied().filter(|i| names.contains(&self.entries[*i as usize].name.to_lowercase())).collect();
        let Some(first) = hits.first() else {
            return (false, false);
        };
        self.sel.only(*first);
        hits.iter().for_each(|i| self.sel.set(*i, true));
        (then.scroll.is_none(), then.rename)
    }
    pub fn found(&mut self, mut more: Vec<Entry>, done: bool, took: Duration, show: Show) {
        let on = self.sel.list(&self.order);
        let focus = self.sel.focus;
        self.entries.append(&mut more);
        self.sel = Selection::new(self.entries.len());
        on.into_iter().for_each(|i| self.sel.set(i, true));
        self.sel.focus = focus;
        self.took = took;
        if done {
            self.since = None;
        }
        if let Some(s) = &mut self.search {
            s.1 = done;
        }
        self.arrange(show);
    }
    pub fn arrange(&mut self, show: Show) {
        self.order = jobs::arrange(&self.entries, show.order, show.hidden);
        self.sift();
    }
    /// Leave what was typed for. In a search, the names have been sifted already.
    pub fn sift(&mut self) {
        let f = if self.search.is_some() { Filter::All } else { Filter::new(&self.filter.text()) };
        self.view.clear();
        if f == Filter::All {
            self.view.extend_from_slice(&self.order);
        } else {
            let mut b = String::new();
            self.view.extend(self.order.iter().copied().filter(|i| f.matches(&self.entries[*i as usize].name, &mut b)));
        }
    }
    /// Everything that may be shown, whatever the filter says.
    pub fn shown(&self) -> &[u32] {
        &self.order
    }
    pub fn title(&self) -> String {
        match &self.search {
            Some((q, _)) => format!("“{q}” in {}", path::name(&self.path)),
            None => path::name(&self.path).to_string(),
        }
    }
    pub fn entry(&self, i: u32) -> &Entry {
        &self.entries[i as usize]
    }
    pub fn path_of(&self, i: u32) -> String {
        self.entry(i).path(&self.dir)
    }
    pub fn chosen(&self) -> Vec<String> {
        self.sel.list(&self.view).into_iter().map(|i| self.path_of(i)).collect()
    }
}
impl Drop for Tab {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}
