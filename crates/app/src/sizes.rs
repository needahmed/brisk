//! How much folders hold. On a disk without an arm it is counted unasked while somebody looks at them, elsewhere on a click.
//! What was counted is kept for a while, and forgotten at once where we change something ourselves.
use crate::app::App;
use crate::jobs;
use brisk_core::{path, sort::By};
use brisk_platform::dir::Weight;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Known(Weight),
    /// It may not be looked into.
    Closed,
    /// It takes too long to be done unasked.
    Later,
}
pub struct Size {
    what: What,
    /// When the folder itself was changed last, as it stood when counting began.
    stamp: i64,
    at: Instant,
}
impl Size {
    /// A folder in which something happens all the time is not counted all the time.
    fn fresh(&self, stamp: i64) -> bool {
        let age = self.at.elapsed();
        age < Duration::from_secs(30) || (self.stamp == stamp && age < Duration::from_secs(600))
    }
}

/// Folders being counted. It ends when this is dropped.
pub struct Count {
    pub id: u64,
    stop: Arc<AtomicBool>,
    unasked: bool,
    /// In small letters, with their stamps.
    of: HashMap<String, i64>,
}
impl Drop for Count {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

/// What to show for a folder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shown {
    Known(Weight),
    Counting,
    /// Not known, but one may ask.
    Ask,
    Nothing,
}

/// How long to count unasked.
const LONGEST: Duration = Duration::from_secs(10);

impl App {
    /// Count what the folders in this tab hold, those that are not known yet, if that costs next to nothing.
    pub fn weigh(&mut self, n: usize) {
        let t = &self.tabs[n];
        if self.cfg.grid || !t.quick || t.search.is_some() || t.dir != t.path || t.counts.iter().any(|c| c.unasked) {
            return;
        }
        let new = |i: &u32| {
            let e = t.entry(*i);
            if !e.holds() {
                return None;
            }
            let p = t.path_of(*i);
            let known = self.sizes.get(&p.to_lowercase()).is_some_and(|s| s.fresh(e.modified));
            (!known).then_some((p, e.modified))
        };
        let of = t.shown().iter().filter_map(new).collect();
        self.count(n, of, true);
    }
    /// Somebody wants to know, however long it takes.
    pub fn weigh_these(&mut self, paths: &[String]) {
        let t = self.tab();
        let paths: HashSet<&String> = paths.iter().collect();
        let of = t.view.iter().map(|i| (t.path_of(*i), t.entry(*i))).filter(|(p, e)| e.holds() && paths.contains(p)).map(|(p, e)| (p, e.modified)).collect();
        self.count(self.on, of, false);
    }
    fn count(&mut self, n: usize, of: Vec<(String, i64)>, unasked: bool) {
        if of.is_empty() {
            return;
        }
        self.number += 1;
        let c = Count { id: self.number, stop: Default::default(), unasked, of: of.iter().map(|(p, stamp)| (p.to_lowercase(), *stamp)).collect() };
        let folders = of.into_iter().map(|f| f.0).collect();
        jobs::weigh(&self.link, self.tabs[n].id, c.id, folders, unasked.then_some(LONGEST), c.stop.clone());
        self.tabs[n].counts.push(c);
    }
    pub fn weighed(&mut self, tab: u64, id: u64, what: Vec<(String, What)>, done: bool) {
        let Some(n) = self.tabs.iter().position(|t| t.id == tab) else { return };
        let Some(k) = self.tabs[n].counts.iter().position(|c| c.id == id) else { return };
        if self.sizes.len() > 20_000 {
            self.sizes.clear();
        }
        for (p, what) in what {
            let p = p.to_lowercase();
            // Not there any more: something was changed in it meanwhile, so this is out of date.
            if let Some(stamp) = self.tabs[n].counts[k].of.remove(&p) {
                self.sizes.insert(p, Size { what, stamp, at: Instant::now() });
            }
        }
        if done {
            self.tabs[n].counts.remove(k);
        }
        for n in self.seen() {
            self.fill(n);
        }
        if done {
            if self.cfg.order.by == By::Size {
                self.sort_again();
            }
            if self.seen().contains(&n) {
                self.weigh(n);
            }
        }
    }
    /// Write what is known into the list, for sorting and adding up.
    pub fn fill(&mut self, n: usize) -> bool {
        let t = &mut self.tabs[n];
        let mut any = false;
        for i in 0..t.entries.len() {
            if t.entries[i].holds() {
                let p = t.path_of(i as u32).to_lowercase();
                let size = match self.sizes.get(&p).map(|s| s.what) {
                    Some(What::Known(w)) => w.bytes,
                    _ => 0,
                };
                any |= size != t.entries[i].size;
                t.entries[i].size = size;
            }
        }
        any
    }
    /// Something was changed in these places, so what was counted there and above is wrong now.
    pub fn forget<'a>(&mut self, paths: impl Iterator<Item = &'a String>) {
        for p in paths {
            for (_, p) in path::crumbs(&p.to_lowercase()) {
                self.sizes.remove(&p);
                self.tabs.iter_mut().flat_map(|t| &mut t.counts).for_each(|c| _ = c.of.remove(&p));
            }
        }
    }
    pub fn size_of(&self, i: u32) -> Shown {
        let t = self.tab();
        if !t.entry(i).holds() {
            return Shown::Nothing;
        }
        let p = t.path_of(i).to_lowercase();
        match self.sizes.get(&p).map(|s| s.what) {
            Some(What::Known(w)) => Shown::Known(w),
            _ if t.counts.iter().any(|c| c.of.contains_key(&p)) => Shown::Counting,
            Some(What::Closed) => Shown::Nothing,
            _ => Shown::Ask,
        }
    }
}
