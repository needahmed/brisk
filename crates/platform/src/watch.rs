//! Hearing about changes in a folder, without asking.
use crate::dir::{folder, Handle};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;

/// As long as this is kept, `changed` is called after changes in the folder.
pub struct Watch(Arc<Handle>);
unsafe impl Sync for Handle {}

const CALM: u32 = 60;
const PATIENCE: Duration = Duration::from_millis(400);

impl Watch {
    pub fn new(path: &str, changed: impl Fn() + Send + 'static) -> Option<Watch> {
        unsafe {
            let dir = folder(path, FILE_FLAG_OVERLAPPED).ok()?;
            let stop = Arc::new(Handle(CreateEventW(None, true, false, None).ok()?));
            let ours = stop.clone();
            let ready = Handle(CreateEventW(None, true, false, None).ok()?);
            std::thread::Builder::new()
                .name("watch".into())
                .spawn(move || {
                    // Whole structures, so that they stay where they are while Windows writes into them.
                    let (dir, ready) = (dir, ready);
                    let mut buf = vec![0u32; 4096];
                    let what = FILE_NOTIFY_CHANGE_FILE_NAME
                        | FILE_NOTIFY_CHANGE_DIR_NAME
                        | FILE_NOTIFY_CHANGE_ATTRIBUTES
                        | FILE_NOTIFY_CHANGE_SIZE
                        | FILE_NOTIFY_CHANGE_LAST_WRITE;
                    let mut since: Option<Instant> = None;
                    loop {
                        let mut o = OVERLAPPED { hEvent: ready.0, ..Default::default() };
                        let _ = ResetEvent(ready.0);
                        if ReadDirectoryChangesW(dir.0, buf.as_mut_ptr() as _, buf.len() as u32 * 4, false, what, None, Some(&mut o), None).is_err() {
                            // The folder itself is gone.
                            changed();
                            return;
                        }
                        // Many changes come together. They are told once: when it is calm again, or when it takes too long.
                        loop {
                            let wait = if since.is_some() { CALM } else { INFINITE };
                            match WaitForMultipleObjects(&[ours.0, ready.0], false, wait) {
                                WAIT_TIMEOUT => {
                                    since = None;
                                    changed();
                                }
                                WAIT_OBJECT_0 => {
                                    let _ = CancelIoEx(dir.0, Some(&o));
                                    let mut n = 0;
                                    let _ = GetOverlappedResult(dir.0, &o, &mut n, true);
                                    return;
                                }
                                _ => break,
                            }
                        }
                        let mut n = 0;
                        if GetOverlappedResult(dir.0, &o, &mut n, true).is_err() {
                            changed();
                            return;
                        }
                        let first = *since.get_or_insert_with(Instant::now);
                        if first.elapsed() > PATIENCE {
                            since = None;
                            changed();
                        }
                    }
                })
                .ok()?;
            Some(Watch(stop))
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.0 .0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::tests::Sandbox;
    use std::sync::mpsc::channel;
    #[test]
    fn many_changes_are_told_a_few_times() {
        let s = Sandbox::new("watch");
        let (tx, rx) = channel();
        let w = Watch::new(&s.path, move || _ = tx.send(())).unwrap();
        for i in 0..200 {
            std::fs::write(s.at(&format!("{i}")), b"x").unwrap();
        }
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(rx.try_iter().count() < 10);
        drop(w);
        // The thread ends, and with it the sender.
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_err());
        std::fs::write(s.at("later"), b"x").unwrap();
    }
}
