//! Reading folders. Windows hands over names, sizes, dates and attributes in large blocks, so a folder is a handful of
//! calls however many files it has, and nothing has to be asked about a single one.
use crate::util::long;
use brisk_core::entry::{DIRECTORY, FETCH, HIDDEN, LINK, REPARSE};
use brisk_core::Entry;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Condvar, Mutex};
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};

#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    Missing,
    Denied,
    NotAFolder,
    /// Somebody else is wanted by now.
    Stopped,
    Other(String),
}
impl Fault {
    pub(crate) fn of(e: Error) -> Fault {
        match WIN32_ERROR::from_error(&e) {
            Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_INVALID_NAME | ERROR_BAD_NETPATH | ERROR_BAD_NET_NAME) => Fault::Missing,
            Some(ERROR_NO_NET_OR_BAD_PATH | ERROR_NO_NETWORK | ERROR_NETWORK_UNREACHABLE | ERROR_HOST_UNREACHABLE) => Fault::Missing,
            Some(ERROR_ACCESS_DENIED | ERROR_LOGON_FAILURE | ERROR_INVALID_PASSWORD | ERROR_ACCOUNT_RESTRICTION | ERROR_NO_SUCH_LOGON_SESSION) => Fault::Denied,
            Some(ERROR_DIRECTORY | ERROR_INVALID_PARAMETER) => Fault::NotAFolder,
            _ => Fault::Other(e.message()),
        }
    }
}

pub(crate) struct Handle(pub HANDLE);
// A handle is a number that any thread may use.
unsafe impl Send for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub(crate) fn folder(path: &str, flags: FILE_FLAGS_AND_ATTRIBUTES) -> Result<Handle> {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    unsafe { CreateFileW(&long(path), FILE_LIST_DIRECTORY.0, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | flags, None).map(Handle) }
}

/// Room for the answers, kept at the alignment they need.
type Block = Vec<u64>;
fn block() -> Block {
    vec![0; 32 * 1024]
}

/// What Windows says about one entry. Links are marked as such among the attributes.
struct Raw<'a> {
    name: &'a [u16],
    size: u64,
    modified: i64,
    attrs: u32,
}
impl Raw<'_> {
    fn name(&self) -> String {
        String::from_utf16_lossy(self.name)
    }
}
/// `each` says whether to go on.
fn scan(path: &str, buf: &mut Block, mut each: impl FnMut(Raw) -> bool) -> std::result::Result<(), Fault> {
    if let Some(server) = brisk_core::path::server(path) {
        for name in crate::net::shares(server)? {
            // Whoever shares a folder under such a name does not want it to be seen.
            let attrs = DIRECTORY | if name.ends_with('$') { HIDDEN } else { 0 };
            if !each(Raw { name: &name.encode_utf16().collect::<Vec<_>>(), size: 0, modified: 0, attrs }) {
                return Err(Fault::Stopped);
            }
        }
        return Ok(());
    }
    let h = folder(path, Default::default()).map_err(Fault::of)?;
    let bytes = buf.len() * 8;
    let mut first = true;
    loop {
        let r = unsafe { GetFileInformationByHandleEx(h.0, FileFullDirectoryInfo, buf.as_mut_ptr() as _, bytes as u32) };
        if let Err(e) = r {
            return match WIN32_ERROR::from_error(&e) {
                Some(ERROR_NO_MORE_FILES) => Ok(()),
                // An empty root says it this way.
                Some(ERROR_FILE_NOT_FOUND) if first => Ok(()),
                _ => Err(Fault::of(e)),
            };
        }
        first = false;
        let mut at = 0usize;
        loop {
            // Windows says where each entry starts, always within what it has just written.
            let (e, next) = unsafe {
                let p = (buf.as_ptr() as *const u8).add(at) as *const FILE_FULL_DIR_INFO;
                let i = &*p;
                let name = std::slice::from_raw_parts(&raw const (*p).FileName as *const u16, i.FileNameLength as usize / 2);
                let e = match name {
                    [0x2e] | [0x2e, 0x2e] => None,
                    name => {
                        let size = if i.FileAttributes & DIRECTORY != 0 { 0 } else { i.EndOfFile as u64 };
                        // For these the place of a size holds what kind of link it is.
                        let link = if i.FileAttributes & REPARSE != 0 && LINKS.contains(&i.EaSize) { LINK } else { 0 };
                        Some(Raw { name, size, modified: i.LastWriteTime, attrs: i.FileAttributes | link })
                    }
                };
                (e, i.NextEntryOffset as usize)
            };
            if e.is_some_and(|e| !each(e)) {
                return Err(Fault::Stopped);
            }
            if next == 0 {
                break;
            }
            at += next;
        }
    }
}

pub fn read(path: &str, stop: &AtomicBool) -> std::result::Result<Vec<Entry>, Fault> {
    let mut out = vec![];
    scan(path, &mut block(), |e| {
        out.push(Entry { name: e.name().into(), rel: None, size: e.size, modified: e.modified, attrs: e.attrs });
        out.len() % 1024 != 0 || !stop.load(Relaxed)
    })?;
    Ok(out)
}

const LINKS: [u32; 2] = [0xA000_0003, 0xA000_000C];

struct Work<T> {
    todo: Vec<T>,
    busy: usize,
}

/// Work that finds more work of the same kind, on several threads at once, until none is left or somebody says stop.
/// The last found is done first.
fn spread<T: Send>(first: Vec<T>, stop: &AtomicBool, gently: bool, each: impl Fn(T, &mut Block) -> Vec<T> + Sync) {
    let work = Mutex::new(Work { todo: first, busy: 0 });
    let more = Condvar::new();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                if gently {
                    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
                }
                let mut buf = block();
                loop {
                    let t = {
                        let mut w = work.lock().unwrap();
                        loop {
                            if stop.load(Relaxed) {
                                more.notify_all();
                                return;
                            }
                            if let Some(t) = w.todo.pop() {
                                w.busy += 1;
                                break t;
                            }
                            if w.busy == 0 {
                                more.notify_all();
                                return;
                            }
                            w = more.wait(w).unwrap();
                        }
                    };
                    let mut new = each(t, &mut buf);
                    let mut w = work.lock().unwrap();
                    w.busy -= 1;
                    w.todo.append(&mut new);
                    drop(w);
                    more.notify_all();
                }
            });
        }
    });
}

/// Everything below `root` that `wanted` takes. Links are found but not followed, so nothing is seen twice and there
/// are no circles. Folders that may not be read are passed over.
pub fn walk(root: &str, stop: &AtomicBool, wanted: impl Fn(&Entry, &mut String) -> bool + Sync, found: impl Fn(Vec<Entry>) + Sync) {
    // Folders to look at, below the root.
    spread(vec![String::new()], stop, false, |rel, buf| {
        let path = if rel.is_empty() { root.to_string() } else { brisk_core::path::join(root, &rel) };
        let (mut dirs, mut hits, mut text) = (vec![], vec![], String::new());
        let place: Option<Box<str>> = (!rel.is_empty()).then(|| rel.as_str().into());
        let _ = scan(&path, buf, |e| {
            let mut e = Entry { name: e.name().into(), rel: None, size: e.size, modified: e.modified, attrs: e.attrs };
            if e.is_dir() && e.attrs & LINK == 0 {
                dirs.push(if rel.is_empty() { e.name.to_string() } else { format!("{rel}\\{}", e.name) });
            }
            if wanted(&e, &mut text) {
                e.rel = place.clone();
                hits.push(e);
            }
            !stop.load(Relaxed)
        });
        if !hits.is_empty() {
            found(hits);
        }
        dirs
    });
}

/// What a folder holds, with everything below it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weight {
    pub bytes: u64,
    /// Something in it could not be read, so it is this much at least.
    pub part: bool,
}

/// Add up what is in each of these folders, the first ones first. `done` hears of each, by its number, as soon as it is
/// known; `None` if it could not be looked into at all. After `end` the rest is left alone.
pub fn weigh(folders: &[String], stop: &AtomicBool, end: Option<Instant>, done: impl Fn(usize, Option<Weight>) + Sync) {
    #[derive(Default)]
    struct Sum {
        bytes: AtomicU64,
        part: AtomicBool,
        /// Folders of it that are still to be read.
        left: AtomicUsize,
    }
    let sums: Vec<Sum> = folders.iter().map(|_| Sum { left: 1.into(), ..Default::default() }).collect();
    let first = folders.iter().enumerate().rev().map(|(n, f)| (n, f.clone())).collect();
    spread(first, stop, true, |(n, path): (usize, String), buf| {
        if end.is_some_and(|e| Instant::now() > e) {
            stop.store(true, Relaxed);
        }
        let (mut dirs, mut bytes, sum) = (vec![], 0, &sums[n]);
        let r = scan(&path, buf, |e| {
            bytes += e.size;
            if e.attrs & (DIRECTORY | LINK) == DIRECTORY {
                if e.attrs & FETCH == 0 {
                    dirs.push((n, brisk_core::path::join(&path, &e.name())));
                } else {
                    sum.part.store(true, Relaxed);
                }
            }
            !stop.load(Relaxed)
        });
        if r.is_err() {
            if path == folders[n] {
                if !stop.load(Relaxed) {
                    done(n, None);
                }
                return vec![];
            }
            sum.part.store(true, Relaxed);
        }
        sum.bytes.fetch_add(bytes, Relaxed);
        sum.left.fetch_add(dirs.len(), AcqRel);
        if sum.left.fetch_sub(1, AcqRel) == 1 && !stop.load(Relaxed) {
            done(n, Some(Weight { bytes: sum.bytes.load(Relaxed), part: sum.part.load(Relaxed) }));
        }
        dirs
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::tests::Sandbox;
    use brisk_core::filter::Filter;
    #[test]
    fn a_folder_as_it_is() {
        let s = Sandbox::new("read");
        std::fs::write(s.at("zażółć 🎈.txt"), b"hello").unwrap();
        std::fs::create_dir(s.at("sub")).unwrap();
        let mut e = read(&s.path, &AtomicBool::new(false)).unwrap();
        e.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(e.iter().map(|e| (&*e.name, e.size, e.is_dir())).collect::<Vec<_>>(), [("sub", 0, true), ("zażółć 🎈.txt", 5, false)]);
        assert!(crate::util::local(e[1].modified).year >= 2024);
        assert!(read(&s.at("sub"), &AtomicBool::new(false)).unwrap().is_empty());
    }
    #[test]
    fn many_files_come_in_several_blocks() {
        let s = Sandbox::new("many");
        for i in 0..5000 {
            std::fs::File::create(s.at(&format!("a file with quite a long name, number {i}.txt"))).unwrap();
        }
        let e = read(&s.path, &AtomicBool::new(false)).unwrap();
        assert_eq!(e.len(), 5000);
        assert_eq!(e.iter().map(|e| &e.name).collect::<std::collections::HashSet<_>>().len(), 5000);
        assert_eq!(read(&s.path, &AtomicBool::new(true)), Err(Fault::Stopped));
    }
    #[test]
    fn what_goes_wrong_has_a_name() {
        let s = Sandbox::new("wrong");
        std::fs::write(s.at("file"), b"").unwrap();
        let no = AtomicBool::new(false);
        assert_eq!(read(&s.at("nothing"), &no), Err(Fault::Missing));
        assert_eq!(read(&s.at("file"), &no), Err(Fault::NotAFolder));
    }
    #[test]
    fn a_server_is_a_folder_of_what_it_shares() {
        let no = AtomicBool::new(false);
        // Not every computer shares its disks, but where it does, they lead to the same files.
        let Ok(e) = read(r"\\localhost", &no) else { return };
        assert!(e.iter().all(|e| e.is_dir() && e.hidden() == e.name.ends_with('$')));
        if let Some(c) = e.iter().find(|e| &*e.name == "C$") {
            let far = c.path(r"\\localhost");
            assert_eq!(far, r"\\localhost\C$");
            if let Ok(far) = read(&far, &no) {
                assert!(far.iter().any(|e| e.name.eq_ignore_ascii_case("windows")));
            }
        }
    }
    #[test]
    fn deeper_than_260_characters() {
        let s = Sandbox::new("deep");
        let deep = (0..12).fold(s.path.clone(), |p, _| format!("{p}\\{}", "d".repeat(40)));
        std::fs::create_dir_all(format!(r"\\?\{deep}")).unwrap();
        std::fs::write(format!(r"\\?\{deep}\needle.txt"), b"x").unwrap();
        assert_eq!(read(&deep, &AtomicBool::new(false)).unwrap().len(), 1);
        let hits = Mutex::new(vec![]);
        let f = Filter::new("needle");
        walk(&s.path, &AtomicBool::new(false), |e, b| f.matches(&e.name, b), |mut h| hits.lock().unwrap().append(&mut h));
        let hits = hits.into_inner().unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path(&s.path), format!("{deep}\\needle.txt"));
    }
    fn weights(folders: &[String]) -> Vec<Option<Weight>> {
        let out = Mutex::new(vec![None; folders.len()]);
        weigh(folders, &AtomicBool::new(false), None, |n, w| {
            // Each is told once.
            assert!(out.lock().unwrap()[n].replace(w).is_none());
        });
        out.into_inner().unwrap().into_iter().map(|w| w.expect("an answer for each")).collect()
    }
    #[test]
    fn what_folders_hold() {
        let s = Sandbox::new("weigh");
        s.put(r"a\1.txt", "12345");
        s.put(r"a\deep\er\2.txt", "123");
        s.put(r"b\3.txt", "1234567");
        std::fs::create_dir(s.at("empty")).unwrap();
        std::fs::create_dir(s.at("linked")).unwrap();
        // A way from `linked` to `a`, which must not be counted twice, and back up, which would never end.
        for (link, to) in [(r"linked\a", "a"), (r"linked\up", "")] {
            let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &s.at(link), &s.at(to)]).output().unwrap().status.success();
            assert!(ok);
        }
        let of = |bytes| Some(Weight { bytes, part: false });
        assert_eq!(weights(&["a", "b", "empty", "linked", "missing"].map(|n| s.at(n))), [of(8), of(7), of(0), of(0), None]);
        assert_eq!(weights(std::slice::from_ref(&s.path)), [of(15)]);
        let e = read(&s.at("linked"), &AtomicBool::new(false)).unwrap();
        assert!(e.iter().all(|e| e.is_dir() && !e.holds()));
        // Too late, or no longer wanted: nothing is said that is not known.
        for (stop, end) in [(true, None), (false, Some(Instant::now() - std::time::Duration::from_millis(5)))] {
            weigh(std::slice::from_ref(&s.path), &AtomicBool::new(stop), end, |_, _| panic!("said too much"));
        }
        // The links have to go first, or cleaning up would follow them.
        for l in ["a", "up"] {
            std::fs::remove_dir(s.at(&format!(r"linked\{l}"))).unwrap();
        }
    }
    #[test]
    fn a_walk_sees_everything_once() {
        let s = Sandbox::new("walk");
        for a in 0..20 {
            for b in 0..5 {
                std::fs::create_dir_all(s.at(&format!("{a}\\{b}"))).unwrap();
                std::fs::write(s.at(&format!("{a}\\{b}\\hit.txt")), b"").unwrap();
                std::fs::write(s.at(&format!("{a}\\{b}\\miss.txt")), b"").unwrap();
            }
        }
        let hits = Mutex::new(vec![]);
        let f = Filter::new("*hit*");
        walk(&s.path, &AtomicBool::new(false), |e, b| f.matches(&e.name, b), |mut h| hits.lock().unwrap().append(&mut h));
        let paths: std::collections::HashSet<_> = hits.into_inner().unwrap().iter().map(|e| e.path(&s.path)).collect();
        assert_eq!(paths.len(), 100);
        assert!(paths.iter().all(|p| std::path::Path::new(p).is_file()));
    }
}
