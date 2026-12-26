//! The window in the window where many files get new names.
use crate::app::{App, Field};
use brisk_core::batch::{names, New, Old};
use brisk_core::edit::TextBox;
use brisk_platform::ops::Job;
use std::collections::HashSet;

pub struct Batch {
    pub old: Vec<Old>,
    pub new: Vec<New>,
    pub find: TextBox,
    pub with: TextBox,
    /// The names in the folder that stay, in small letters.
    others: HashSet<String>,
    /// How far down the list is.
    pub top: f32,
}
impl Batch {
    pub fn work_out(&mut self) {
        // In a search the files come from many folders whose other files we do not know. Windows refuses then, and nothing happens.
        self.new = names(&self.old, &self.find.text(), &self.with.text(), |_, n| self.others.contains(n));
    }
    pub fn changed(&self) -> usize {
        self.old.iter().zip(&self.new).filter(|(o, n)| o.name != n.name).count()
    }
    pub fn wrong(&self) -> usize {
        self.new.iter().filter(|n| n.wrong.is_some()).count()
    }
    pub fn ready(&self) -> bool {
        self.changed() > 0 && self.wrong() == 0
    }
}

impl App {
    pub fn begin_batch(&mut self) {
        let t = self.tab();
        let on = t.sel.list(&t.view);
        let old: Vec<Old> = on
            .iter()
            .map(|i| {
                let (e, p) = (t.entry(*i), t.path_of(*i));
                Old { dir: brisk_core::path::parent(&p).unwrap_or_default(), name: e.name.to_string(), folder: e.is_dir() }
            })
            .collect();
        let others = if t.search.is_some() {
            HashSet::new()
        } else {
            (0..t.entries.len() as u32).filter(|i| !t.sel.has(*i)).map(|i| t.entry(i).name.to_lowercase()).collect()
        };
        let mut b = Batch { old, new: vec![], find: TextBox::default(), with: TextBox::default(), others, top: 0.0 };
        b.work_out();
        self.preview = None;
        self.batch = Some(b);
        self.typing = Some(Field::Find);
    }
    pub fn end_batch(&mut self, go: bool) {
        if go && !self.batch.as_ref().is_some_and(|b| b.ready()) {
            return;
        }
        self.typing = None;
        let Some(b) = self.batch.take().filter(|_| go) else { return };
        let change = |(o, n): (&Old, &New)| (o.name != n.name).then(|| (o.path(), Old { name: n.name.clone(), ..o.clone() }.path()));
        let v: Vec<_> = b.old.iter().zip(&b.new).filter_map(change).collect();
        let l = format!("{} renamed", crate::app::some(v.len(), "item"));
        self.job(Job::RenameAll(v), l, false);
    }
}
