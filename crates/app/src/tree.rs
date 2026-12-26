//! Folders in folders, below the places in the side bar.
use crate::app::App;
use crate::jobs;
use brisk_core::sort::{sorted, Order};
use brisk_core::{path, Entry};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct Tree {
    /// What is unfolded: where in the side bar it hangs, and the folder. Both in small letters.
    open: HashSet<(String, String)>,
    /// The folders in a folder, and whether they are hidden. `None`: on their way.
    kids: HashMap<String, Option<Vec<(String, bool)>>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub open: bool,
    /// It is known to have no folders in it.
    pub leaf: bool,
}

pub fn folders(e: &[Entry]) -> Vec<(String, bool)> {
    let dirs = (0..e.len() as u32).filter(|i| e[*i as usize].is_dir());
    sorted(e, dirs, Order::default()).into_iter().map(|i| &e[i as usize]).map(|e| (e.name.to_string(), e.hidden())).collect()
}

impl Tree {
    pub fn is_open(&self, root: &str, p: &str) -> bool {
        self.open.contains(&(root.to_lowercase(), p.to_lowercase()))
    }
    pub fn leaf(&self, p: &str, hidden: bool) -> bool {
        matches!(self.kids.get(&p.to_lowercase()), Some(Some(k)) if k.iter().all(|k| k.1 && !hidden))
    }
    /// All that is unfolded below this one, from top to bottom.
    pub fn below(&self, root: &str, p: &str, hidden: bool, depth: usize, out: &mut Vec<Branch>) {
        if !self.is_open(root, p) {
            return;
        }
        for (name, h) in self.kids.get(&p.to_lowercase()).iter().flat_map(|k| k.iter()).flatten() {
            if *h && !hidden {
                continue;
            }
            let path = path::join(p, name);
            let (open, leaf) = (self.is_open(root, &path), self.leaf(&path, hidden));
            out.push(Branch { path: path.clone(), name: name.clone(), depth, open, leaf });
            self.below(root, &path, hidden, depth + 1, out);
        }
    }
    /// Somebody has read this folder. If it is one of ours, that saves us reading it.
    pub fn learn(&mut self, p: &str, e: &[Entry]) {
        if let Some(k) = self.kids.get_mut(&p.to_lowercase()) {
            *k = Some(folders(e));
        }
    }
    pub fn heard(&mut self, p: &str, kids: Vec<(String, bool)>) {
        self.kids.insert(p.to_lowercase(), Some(kids));
    }
    pub fn waiting(&self) -> bool {
        self.kids.values().any(|k| k.is_none())
    }
}

impl App {
    pub fn fold(&mut self, root: &str, p: &str) {
        let key = (root.to_lowercase(), p.to_lowercase());
        if !self.tree.open.remove(&key) {
            // Shown at once as it was, if it was open before, and right in a moment.
            self.tree.kids.entry(key.1.clone()).or_default();
            self.tree.open.insert(key);
            jobs::kids(&self.link, p.into());
        }
    }
    /// Read again what is unfolded: all of it, or only what these changes have to do with.
    pub fn regrow(&mut self, touched: Option<&[String]>) {
        let near: Option<HashSet<String>> =
            touched.map(|t| t.iter().flat_map(|p| [Some(p.to_lowercase()), path::parent(&p.to_lowercase())]).flatten().collect());
        let open: HashSet<&String> = self.tree.open.iter().map(|o| &o.1).filter(|p| near.as_ref().is_none_or(|n| n.contains(*p))).collect();
        open.into_iter().for_each(|p| jobs::kids(&self.link, p.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unfolding() {
        let k = |v: &[(&str, bool)]| v.iter().map(|(n, h)| (n.to_string(), *h)).collect::<Vec<_>>();
        let mut t = Tree::default();
        t.heard(r"C:\", k(&[("Users", false), ("Secret", true)]));
        t.heard(r"c:\users", k(&[("Ada", false)]));
        t.heard(r"C:\Users\Ada", k(&[(".cache", true)]));
        for p in [r"c:\", r"c:\users"] {
            t.open.insert((r"c:\".into(), p.into()));
        }
        let see = |root: &str, p: &str, hidden: bool| {
            let mut v = vec![];
            t.below(root, p, hidden, 1, &mut v);
            v.into_iter().map(|b| format!("{}{}{}", " ".repeat(b.depth), b.path, if b.leaf { "." } else { "" })).collect::<Vec<_>>()
        };
        assert_eq!(see(r"C:\", r"C:\", false), [r" C:\Users", r"  C:\Users\Ada."]);
        assert_eq!(see(r"C:\", r"C:\", true), [r" C:\Users", r"  C:\Users\Ada", r" C:\Secret"]);
        // The same folder, pinned: it is folded there.
        assert!(see(r"C:\Users", r"C:\Users", false).is_empty());
    }
}
