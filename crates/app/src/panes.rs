//! Two folders side by side. Both are tabs like all others; one is in use, and the other is looked at now and then `aside`.
use crate::app::{App, Layout};
use brisk_core::path;
use brisk_platform::ops::Job;
use std::mem::swap;

impl App {
    /// The tab in the other half.
    pub fn other(&self) -> Option<usize> {
        let id = self.beside?;
        self.tabs.iter().position(|t| t.id == id)
    }
    /// All tabs that are on the screen.
    pub fn seen(&self) -> Vec<usize> {
        [Some(self.on), self.other()].into_iter().flatten().collect()
    }
    /// Go over to the other half.
    pub fn cross(&mut self) {
        if let Some(o) = self.other() {
            self.leave_fields();
            self.swap_sides(o);
            self.dirty = true;
        }
    }
    fn swap_sides(&mut self, o: usize) {
        self.beside = Some(self.tabs[self.on].id);
        self.on = o;
        self.right ^= true;
        swap(&mut self.lay, &mut self.far);
    }
    /// Do something as if the other half were the one in use. No tab may come or go meanwhile.
    pub fn aside<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> Option<R> {
        let (me, o) = (self.on, self.other()?);
        // These belong to the list in use.
        let (rename, band) = (self.rename.take(), self.band.take());
        self.swap_sides(o);
        self.asleep = true;
        let r = f(self);
        self.asleep = false;
        self.swap_sides(me);
        (self.rename, self.band) = (rename, band);
        Some(r)
    }
    pub fn split(&mut self) {
        match self.other() {
            Some(o) => {
                self.leave_fields();
                (self.beside, self.right, self.far) = (None, false, Layout::default());
                if self.tabs[o].guest {
                    self.tabs.remove(o);
                    self.on -= (o < self.on) as usize;
                }
                self.tab_mut().guest = false;
            }
            None => {
                let (me, here) = (self.on, self.folder());
                self.open_tab(&here);
                self.tab_mut().guest = true;
                (self.beside, self.right) = (Some(self.tab().id), false);
                self.turn_to(me);
            }
        }
        self.cfg.split = self.beside.is_some();
        self.dirty = true;
    }
    /// Copy or move what is selected to the folder in the other half.
    pub fn send_across(&mut self, cut: bool) {
        let (Some(o), from) = (self.other(), self.tab().chosen()) else { return };
        let (to, n) = (self.tabs[o].path.clone(), from.len());
        if from.is_empty() {
            return;
        }
        if from.iter().all(|f| path::parent(f).is_some_and(|p| p.eq_ignore_ascii_case(&to))) {
            return self.say("Both sides show the same folder".into(), true, false);
        }
        if path::server(&to).is_some() {
            return self.say("Open a folder on the other side first".into(), true, false);
        }
        let label = format!("{} {} to {}", crate::app::some(n, "item"), if cut { "moved" } else { "copied" }, path::name(&to));
        self.job(if cut { Job::Move { from, to } } else { Job::Copy { from, to } }, label, false);
    }
    /// The half that is not in use was clicked: it is now.
    pub fn enter(&mut self, x: f32, y: f32) {
        if self.far.pane.contains(x, y) {
            self.cross();
        }
    }
}
