//! Changing files. Windows does the work: it has the progress window, the questions about files that exist already,
//! the recycle bin and administrator rights. What it did is written down on the way, so that it can be undone.
use crate::transfer::{cut, files, items, path_of};
use crate::util::{long, shell_thread};
use brisk_core::path;
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::Path;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Copy {
        from: Vec<String>,
        to: String,
    },
    Move {
        from: Vec<String>,
        to: String,
    },
    /// What is on the clipboard.
    Paste {
        to: String,
    },
    Bin(Vec<String>),
    /// For good. Windows asks first.
    Erase(Vec<String>),
    Rename {
        path: String,
        name: String,
    },
    /// Full paths, as they are and as they are to be. All of them, or none.
    RenameAll(Vec<(String, String)>),
    Folder {
        dir: String,
        name: String,
    },
    File {
        dir: String,
        name: String,
    },
    Undo(Vec<Step>),
}

/// Something that was done and can be taken back.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Moved { from: String, to: String },
    Made(String),
    Binned { from: String, bin: String },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done {
    pub steps: Vec<Step>,
    /// Where the results are, to be selected.
    pub made: Vec<String>,
    pub error: Option<String>,
}

#[derive(Default)]
struct Notes {
    steps: Vec<Step>,
    /// What was in the way before. If it is a folder, two were merged; if a file, it was replaced.
    before: HashSet<String>,
}
impl Notes {
    fn note(&mut self, to: Ref<IShellItem>, hr: HRESULT, step: impl FnOnce(String) -> Step) {
        let Some(to) = to.as_ref().map(path_of).filter(|p| hr.is_ok() && !p.is_empty()) else { return };
        // Taking back a merged folder would take away what had been there all along.
        if !self.before.contains(&to.to_lowercase()) {
            self.steps.push(step(to));
        }
    }
    fn look(&mut self, item: Ref<IShellItem>, dir: Ref<IShellItem>, name: &PCWSTR) {
        let (Some(i), Some(d)) = (item.as_ref(), dir.as_ref()) else { return };
        let name = if name.is_null() { String::new() } else { unsafe { name.to_string() }.unwrap_or_default() };
        let name = if name.is_empty() { path::name(&path_of(i)).to_string() } else { name };
        let to = path::join(&path_of(d), &name);
        if std::fs::symlink_metadata(&to).is_ok() {
            self.before.insert(to.to_lowercase());
        }
    }
}

#[implement(IFileOperationProgressSink)]
struct Sink(Rc<RefCell<Notes>>);
#[rustfmt::skip]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn StartOperations(&self) -> Result<()> { Ok(()) }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> { Ok(()) }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostRenameItem(&self, _: u32, i: Ref<IShellItem>, _: &PCWSTR, hr: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        let from = i.as_ref().map(path_of).unwrap_or_default();
        self.0.borrow_mut().note(new, hr, |to| Step::Moved { from, to });
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, i: Ref<IShellItem>, d: Ref<IShellItem>, n: &PCWSTR) -> Result<()> { self.0.borrow_mut().look(i, d, n); Ok(()) }
    fn PostMoveItem(&self, _: u32, i: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, hr: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        let from = i.as_ref().map(path_of).unwrap_or_default();
        self.0.borrow_mut().note(new, hr, |to| Step::Moved { from, to });
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, i: Ref<IShellItem>, d: Ref<IShellItem>, n: &PCWSTR) -> Result<()> { self.0.borrow_mut().look(i, d, n); Ok(()) }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, hr: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.0.borrow_mut().note(new, hr, Step::Made);
        Ok(())
    }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PostDeleteItem(&self, _: u32, i: Ref<IShellItem>, hr: HRESULT, bin: Ref<IShellItem>) -> Result<()> {
        // No new place: it is gone for good.
        let from = i.as_ref().map(path_of).unwrap_or_default();
        self.0.borrow_mut().note(bin, hr, |bin| Step::Binned { from, bin });
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, hr: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.0.borrow_mut().note(new, hr, Step::Made);
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> { Ok(()) }
    fn ResetTimer(&self) -> Result<()> { Ok(()) }
    fn PauseTimer(&self) -> Result<()> { Ok(()) }
    fn ResumeTimer(&self) -> Result<()> { Ok(()) }
}

/// Each job has a thread, so a large copy keeps nobody waiting. `window` is the one that dialogs belong to.
pub fn start(window: isize, job: Job, done: impl FnOnce(Done) + Send + 'static) {
    shell_thread("files", move || done(perform(window, &job, false)));
}

fn item(p: &str) -> Result<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(p), None) }
}
fn quiet_end(e: &Error) -> bool {
    // Cancelled, one way or the other: whoever did that knows.
    [0x800704C7u32, 0x80270000, 0x80004004].contains(&(e.code().0 as u32))
}

fn perform(window: isize, job: &Job, silent: bool) -> Done {
    let names = match job {
        Job::RenameAll(n) => Some(n.clone()),
        Job::Undo(s) => back(s),
        _ => None,
    };
    if let Some(n) = names {
        return match rename_all(&n) {
            Ok(()) => {
                Done { made: n.iter().map(|n| n.1.clone()).collect(), steps: n.into_iter().map(|(from, to)| Step::Moved { from, to }).collect(), error: None }
            }
            Err(e) => Done { error: Some(e), ..Default::default() },
        };
    }
    let notes = Rc::new(RefCell::new(Notes::default()));
    let r = go(window, job, silent, &notes);
    let mut steps = std::mem::take(&mut notes.borrow_mut().steps);
    top_only(&mut steps);
    let made = steps
        .iter()
        .filter_map(|s| match s {
            Step::Moved { to, .. } | Step::Made(to) => Some(to.clone()),
            Step::Binned { .. } => None,
        })
        .collect();
    Done { steps, made, error: r.err().filter(|e| !quiet_end(e)).map(|e| e.message()) }
}

/// The names many files had, if all that was done to them was to rename them. What is gone since is left out.
fn back(steps: &[Step]) -> Option<Vec<(String, String)>> {
    let mut names = vec![];
    for s in steps {
        match s {
            Step::Moved { from, to } if path::parent(from) == path::parent(to) => names.push((to.clone(), from.clone())),
            _ => return None,
        }
    }
    names.retain(|n| std::fs::symlink_metadata(&*long(&n.0).to_os_string()).is_ok());
    Some(names).filter(|n| n.len() > 1)
}

/// Windows renames one after the other and stops in the middle if something is wrong. Here everybody gets the new name, or
/// everybody keeps the old one. Files may take over names from each other, even in a circle.
fn rename_all(names: &[(String, String)]) -> std::result::Result<(), String> {
    // Never over another file: Windows refuses that unless told otherwise.
    let mv = |from: &str, to: &str| unsafe { MoveFileExW(&long(from), &long(to), MOVE_FILE_FLAGS(0)) };
    let wanted: HashSet<String> = names.iter().map(|n| n.1.to_lowercase()).collect();
    let mut log: Vec<(String, String)> = vec![];
    let mut all = || {
        let mut now = vec![];
        for (n, (from, to)) in names.iter().enumerate() {
            let mut at = from.clone();
            if !from.eq_ignore_ascii_case(to) && wanted.contains(&from.to_lowercase()) {
                // Somebody else is to have this name, so step aside for a moment.
                at = path::join(&path::parent(from).unwrap_or_default(), &format!("~brisk-{}-{n}.tmp", std::process::id()));
                mv(from, &at).map_err(|e| (from, e))?;
                log.push((from.clone(), at.clone()));
            }
            now.push(at);
        }
        for (at, (from, to)) in now.iter().zip(names) {
            mv(at, to).map_err(|e| (from, e))?;
            log.push((at.clone(), to.clone()));
        }
        Ok(())
    };
    let Err((which, e)): std::result::Result<(), (&String, Error)> = all() else { return Ok(()) };
    let lost = log.iter().rev().filter(|(from, to)| mv(to, from).is_err()).count();
    let said = if lost == 0 { "Nothing was renamed".into() } else { format!("{lost} could not get their old name back") };
    Err(format!("{said}. {}: {}", path::name(which), e.message().trim()))
}

/// Windows reports the content of a folder too. The folder is enough.
fn top_only(steps: &mut Vec<Step>) {
    fn key(s: &Step) -> &str {
        match s {
            Step::Moved { from: p, .. } | Step::Made(p) | Step::Binned { from: p, .. } => p,
        }
    }
    let all: HashSet<String> = steps.iter().map(|s| key(s).to_lowercase()).collect();
    steps.retain(|s| {
        let mut at = key(s).to_lowercase();
        while let Some(up) = path::parent(&at) {
            if all.contains(&up) {
                return false;
            }
            at = up;
        }
        true
    });
}

fn go(window: isize, job: &Job, silent: bool, notes: &Rc<RefCell<Notes>>) -> Result<()> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        let base = FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR | FOFX_ADDUNDORECORD | FOFX_SHOWELEVATIONPROMPT;
        let base = if silent { base | FOF_NO_UI } else { base };
        op.SetOperationFlags(base)?;
        if window != 0 {
            op.SetOwnerWindow(HWND(window as _))?;
        }
        let sink: IFileOperationProgressSink = Sink(notes.clone()).into();
        op.Advise(&sink)?;
        let into_itself = |from: &[String], to: &str| {
            from.iter().all(|f| path::parent(f).is_some_and(|p| p.eq_ignore_ascii_case(to.trim_end_matches('\\')) || p.eq_ignore_ascii_case(to)))
        };
        match job {
            Job::Copy { from, to } => {
                if into_itself(from, to) {
                    op.SetOperationFlags(base | FOF_RENAMEONCOLLISION)?;
                }
                op.CopyItems(&items(from)?, &item(to)?)?;
            }
            Job::Move { from, to } => {
                if into_itself(from, to) {
                    return Ok(());
                }
                op.MoveItems(&items(from)?, &item(to)?)?;
            }
            Job::Paste { to } => {
                let d = OleGetClipboard()?;
                let from = files(&d);
                if from.is_empty() {
                    // From a mail or an archive: there are no files yet, but Windows can make them.
                    op.CopyItems(&d, &item(to)?)?;
                } else if cut(&d) {
                    go(window, &Job::Move { from, to: to.clone() }, silent, notes)?;
                    // They are no longer where the clipboard says.
                    return OleSetClipboard(None);
                } else {
                    return go(window, &Job::Copy { from, to: to.clone() }, silent, notes);
                }
            }
            Job::Bin(p) => {
                op.SetOperationFlags(base | FOFX_RECYCLEONDELETE | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING)?;
                op.DeleteItems(&items(p)?)?;
            }
            Job::Erase(p) => {
                op.SetOperationFlags(FOFX_SHOWELEVATIONPROMPT | if silent { FOF_NO_UI } else { FOF_WANTNUKEWARNING })?;
                op.DeleteItems(&items(p)?)?;
            }
            Job::Rename { path, name } => op.RenameItem(&item(path)?, &HSTRING::from(name.as_str()), None)?,
            Job::Folder { dir, name } => op.NewItem(&item(dir)?, FILE_ATTRIBUTE_DIRECTORY.0, &HSTRING::from(name.as_str()), None, None)?,
            Job::File { dir, name } => op.NewItem(&item(dir)?, FILE_ATTRIBUTE_NORMAL.0, &HSTRING::from(name.as_str()), None, None)?,
            Job::RenameAll(_) => return Ok(()),
            Job::Undo(steps) => return undo(&op, base, steps),
        }
        op.PerformOperations()?;
        if op.GetAnyOperationsAborted()?.as_bool() {
            return Err(HRESULT(0x800704C7u32 as i32).into());
        }
        Ok(())
    }
}

/// Next to `$R…` in the recycle bin lies `$I…`, which remembers where it came from.
fn twin(bin: &str) -> Option<String> {
    let dir = path::parent(bin)?;
    Some(path::join(&dir, &format!("$I{}", path::name(bin).strip_prefix("$R")?)))
}

/// The last thing first. Nothing is ever deleted for good: what was made goes to the recycle bin.
fn undo(op: &IFileOperation, base: FILEOPERATION_FLAGS, steps: &[Step]) -> Result<()> {
    unsafe {
        op.SetOperationFlags(base | FOFX_RECYCLEONDELETE | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING)?;
        let mut twins = vec![];
        let mut any = false;
        for s in steps.iter().rev() {
            let (now, then) = match s {
                Step::Made(p) => {
                    if let Ok(i) = item(p) {
                        op.DeleteItem(&i, None)?;
                        any = true;
                    }
                    continue;
                }
                Step::Moved { from, to } => (to, from),
                Step::Binned { from, bin } => {
                    twins.push((bin.clone(), twin(bin)));
                    (bin, from)
                }
            };
            let (Ok(i), Some(dir)) = (item(now), path::parent(then)) else { continue };
            if !Path::new(&dir).is_dir() {
                let _ = std::fs::create_dir_all(&dir);
            }
            op.MoveItem(&i, &item(&dir)?, &HSTRING::from(path::name(then)), None)?;
            any = true;
        }
        if !any {
            return Err(Error::new(E_FAIL, "It is no longer there"));
        }
        op.PerformOperations()?;
        for (file, twin) in twins {
            if let Some(twin) = twin.filter(|_| !Path::new(&file).exists()) {
                let _ = std::fs::remove_file(twin);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    /// A folder that is gone after the test.
    pub struct Sandbox {
        pub path: String,
    }
    impl Sandbox {
        pub fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("brisk-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            // Without short names like `ADMINI~1`, which the shell would write out.
            let p = std::fs::canonicalize(&p).unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string();
            Sandbox { path: p }
        }
        pub fn at(&self, name: &str) -> String {
            format!("{}\\{name}", self.path)
        }
        fn has(&self, name: &str) -> bool {
            Path::new(&self.at(name)).exists()
        }
        pub fn put(&self, name: &str, what: &str) {
            let p = self.at(name);
            std::fs::create_dir_all(Path::new(&p).parent().unwrap()).unwrap();
            std::fs::write(p, what).unwrap();
        }
        fn text(&self, name: &str) -> String {
            std::fs::read_to_string(self.at(name)).unwrap_or_default()
        }
    }
    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(format!(r"\\?\{}", self.path));
        }
    }
    fn act(job: Job) -> Done {
        let (tx, rx) = std::sync::mpsc::channel();
        shell_thread("t", move || drop(tx.send(perform(0, &job, true))));
        rx.recv_timeout(std::time::Duration::from_secs(30)).unwrap()
    }
    /// Take back, and leave nothing of ours in the recycle bin of whoever runs the tests.
    fn take_back(steps: Vec<Step>) -> Done {
        let d = act(Job::Undo(steps));
        for s in &d.steps {
            let Step::Binned { from, bin } = s else { continue };
            assert!(from.contains("brisk-test-") && bin.contains(r"\$Recycle.Bin\"), "{s:?}");
            std::fs::remove_file(bin).unwrap();
            std::fs::remove_file(twin(bin).unwrap()).unwrap();
        }
        d
    }

    #[test]
    fn new_and_renamed_and_back() {
        let s = Sandbox::new("new");
        let d = act(Job::Folder { dir: s.path.clone(), name: "Żółty".into() });
        assert_eq!((d.error, d.made), (None, vec![s.at("Żółty")]));
        act(Job::File { dir: s.path.clone(), name: "a.txt".into() });
        assert!(s.has("a.txt"));
        let d = act(Job::Rename { path: s.at("a.txt"), name: "b.md".into() });
        assert!(s.has("b.md") && !s.has("a.txt"));
        assert_eq!(d.steps, [Step::Moved { from: s.at("a.txt"), to: s.at("b.md") }]);
        assert_eq!(take_back(d.steps).error, None);
        assert!(s.has("a.txt") && !s.has("b.md"));
    }
    #[test]
    fn moved_and_back() {
        let s = Sandbox::new("move");
        s.put(r"from\x\deep.txt", "1");
        s.put(r"from\y.txt", "2");
        std::fs::create_dir(s.at("to")).unwrap();
        let d = act(Job::Move { from: vec![s.at(r"from\x"), s.at(r"from\y.txt")], to: s.at("to") });
        assert!(s.has(r"to\x\deep.txt") && s.has(r"to\y.txt") && !s.has(r"from\x"));
        assert_eq!(d.steps.len(), 2, "{:?}", d.steps);
        take_back(d.steps);
        assert!(s.has(r"from\x\deep.txt") && s.has(r"from\y.txt") && !s.has(r"to\x") && !s.has(r"to\y.txt"));
    }
    #[test]
    fn copied_next_to_itself() {
        let s = Sandbox::new("copy");
        s.put("a.txt", "1");
        let d = act(Job::Copy { from: vec![s.at("a.txt")], to: s.path.clone() });
        assert_eq!(d.made.len(), 1);
        assert!(d.made[0] != s.at("a.txt") && Path::new(&d.made[0]).exists());
        take_back(d.steps);
        assert!(!Path::new(&d.made[0]).exists() && s.text("a.txt") == "1");
    }
    #[test]
    fn taking_back_a_merge_leaves_what_was_there() {
        let s = Sandbox::new("merge");
        s.put(r"from\both\new.txt", "new");
        s.put(r"to\both\old.txt", "old");
        let d = act(Job::Copy { from: vec![s.at(r"from\both")], to: s.at("to") });
        assert!(s.has(r"to\both\new.txt"), "{d:?}");
        take_back(d.steps);
        assert!(!s.has(r"to\both\new.txt"));
        assert_eq!(s.text(r"to\both\old.txt"), "old");
    }
    #[test]
    fn from_the_bin_and_back() {
        let s = Sandbox::new("bin");
        s.put("a.txt", "precious");
        s.put(r"dir\b.txt", "too");
        let d = act(Job::Bin(vec![s.at("a.txt"), s.at("dir")]));
        assert!(!s.has("a.txt") && !s.has("dir"));
        assert_eq!(d.steps.len(), 2, "{:?}", d.steps);
        assert_eq!(twin(r"C:\$Recycle.Bin\S-1\$RAB.txt").as_deref(), Some(r"C:\$Recycle.Bin\S-1\$IAB.txt"));
        let bins: Vec<_> = d.steps.iter().filter_map(|s| if let Step::Binned { bin, .. } = s { Some(bin.clone()) } else { None }).collect();
        assert!(bins.iter().all(|b| Path::new(&twin(b).unwrap()).exists()));
        take_back(d.steps);
        assert_eq!((s.text("a.txt").as_str(), s.text(r"dir\b.txt").as_str()), ("precious", "too"));
        for b in bins {
            assert!(!Path::new(&b).exists() && !Path::new(&twin(&b).unwrap()).exists(), "{b}");
        }
    }
    #[test]
    fn many_names_at_once() {
        let s = Sandbox::new("names");
        for n in ["1", "2", "3", "x"] {
            s.put(&format!("{n}.txt"), n);
        }
        let to = |v: &[(&str, &str)]| Job::RenameAll(v.iter().map(|(a, b)| (s.at(&format!("{a}.txt")), s.at(&format!("{b}.txt")))).collect());
        let all = || ["1", "2", "3", "x"].map(|n| s.text(&format!("{n}.txt")));
        // In a circle, and a letter that only becomes larger.
        let d = act(to(&[("1", "2"), ("2", "3"), ("3", "1"), ("x", "X")]));
        assert_eq!((d.error, d.steps.len(), d.made.len()), (None, 4, 4));
        assert_eq!(all(), ["3", "1", "2", "x"]);
        assert!(std::fs::read_dir(&s.path).unwrap().any(|e| e.unwrap().file_name() == "X.txt"));
        assert_eq!(act(Job::Undo(d.steps)).error, None);
        assert_eq!(all(), ["1", "2", "3", "x"]);
        // One is in the way: nobody is renamed, and nothing is lost or left behind.
        let e = act(to(&[("1", "2"), ("2", "new"), ("3", "x")])).error.unwrap();
        assert!(e.starts_with("Nothing was renamed. 3.txt"), "{e}");
        assert_eq!(all(), ["1", "2", "3", "x"]);
        assert_eq!(std::fs::read_dir(&s.path).unwrap().count(), 4);
        // Taking back after one has gone: the others still can.
        let d = act(to(&[("1", "a"), ("2", "b"), ("3", "c")]));
        std::fs::remove_file(s.at("b.txt")).unwrap();
        assert_eq!(act(Job::Undo(d.steps)).error, None);
        assert_eq!(all(), ["1", "", "3", "x"]);
    }
    #[test]
    fn what_is_gone_is_said() {
        let s = Sandbox::new("gone");
        assert!(act(Job::Rename { path: s.at("no"), name: "x".into() }).error.is_some());
        assert!(act(Job::Undo(vec![Step::Made(s.at("no"))])).error.is_some());
    }
}
