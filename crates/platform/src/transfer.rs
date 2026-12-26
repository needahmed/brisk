//! Files on the clipboard and under the pointer. Both use the objects Explorer itself uses, so every other
//! program understands them.
use crate::util::owned;
use std::mem::ManuallyDrop;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;

struct Id(*mut ITEMIDLIST);
impl Drop for Id {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0 as _)) }
    }
}

/// These files, from whichever folders, as the shell knows them. Fails if one is gone.
pub fn items(paths: &[String]) -> Result<IShellItemArray> {
    unsafe {
        let ids = paths
            .iter()
            .map(|p| {
                let mut id = std::ptr::null_mut();
                SHParseDisplayName(&HSTRING::from(p.as_str()), None, &mut id, 0, None).map(|_| Id(id))
            })
            .collect::<Result<Vec<_>>>()?;
        SHCreateShellItemArrayFromIDLists(&ids.iter().map(|i| i.0 as *const _).collect::<Vec<_>>())
    }
}
fn data(paths: &[String]) -> Result<IDataObject> {
    unsafe { items(paths)?.BindToHandler(None, &BHID_DataObject) }
}

fn format(id: u16) -> FORMATETC {
    FORMATETC { cfFormat: id, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}
fn effect_format() -> FORMATETC {
    format(unsafe { RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) } as u16)
}

pub fn copy(paths: &[String], cut: bool) -> Result<()> {
    unsafe { OleSetClipboard(&object(paths, cut)?) }
}
fn object(paths: &[String], cut: bool) -> Result<IDataObject> {
    unsafe {
        let d = data(paths)?;
        let m = GlobalAlloc(GMEM_MOVEABLE, 4)?;
        let p = GlobalLock(m) as *mut u32;
        if !p.is_null() {
            *p = if cut { DROPEFFECT_MOVE.0 } else { DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0 };
            let _ = GlobalUnlock(m);
        }
        let s = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: m }, pUnkForRelease: ManuallyDrop::new(None) };
        d.SetData(&effect_format(), &s, true)?;
        Ok(d)
    }
}
pub fn copy_text(s: &str) -> Result<()> {
    unsafe {
        let w: Vec<u16> = s.encode_utf16().chain([0]).collect();
        let m = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2)?;
        let p = GlobalLock(m) as *mut u16;
        if p.is_null() {
            return Err(Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
        let _ = GlobalUnlock(m);
        OpenClipboard(None)?;
        let r = EmptyClipboard().and_then(|_| SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(m.0))).map(|_| ()));
        let _ = CloseClipboard();
        r
    }
}
pub fn paste_text() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let s = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|h| {
            let p = GlobalLock(HGLOBAL(h.0)) as *const u16;
            let s = (!p.is_null()).then(|| PCWSTR(p).to_string().unwrap_or_default());
            let _ = GlobalUnlock(HGLOBAL(h.0));
            s
        });
        let _ = CloseClipboard();
        s
    }
}
/// Changes whenever something else is copied, anywhere.
pub fn stamp() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}
/// Whether there are files to paste.
pub fn ready() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() || IsClipboardFormatAvailable(RegisterClipboardFormatW(CFSTR_FILEDESCRIPTORW)).is_ok() }
}
/// So that what was copied outlives this program.
pub fn keep() {
    unsafe {
        let _ = OleFlushClipboard();
    }
}

/// The files in a data object. Empty if it holds none, or only some that are not on any disk yet.
pub fn files(d: &IDataObject) -> Vec<String> {
    unsafe {
        let Ok(mut m) = d.GetData(&format(CF_HDROP.0)) else { return vec![] };
        let h = HDROP(m.u.hGlobal.0);
        let n = DragQueryFileW(h, u32::MAX, None);
        let out = (0..n)
            .map(|i| {
                let mut b = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
                let n = DragQueryFileW(h, i, Some(&mut b)) as usize;
                String::from_utf16_lossy(&b[..n])
            })
            .collect();
        ReleaseStgMedium(&mut m);
        out
    }
}
/// Whether they were cut, not copied.
pub fn cut(d: &IDataObject) -> bool {
    unsafe {
        let Ok(mut m) = d.GetData(&effect_format()) else { return false };
        let p = GlobalLock(m.u.hGlobal) as *const u32;
        let e = if p.is_null() { 0 } else { *p };
        let _ = GlobalUnlock(m.u.hGlobal);
        ReleaseStgMedium(&mut m);
        e & DROPEFFECT_MOVE.0 != 0 && e & DROPEFFECT_COPY.0 == 0
    }
}
pub fn path_of(i: &IShellItem) -> String {
    unsafe { i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).map(owned).unwrap_or_default() }
}

/// Drag files out of the window. Comes back when the button is let go.
pub fn drag(window: isize, paths: &[String]) -> Result<()> {
    unsafe { SHDoDragDrop(Some(HWND(window as _)), &data(paths)?, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK).map(|_| ()) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    No,
    Copy,
    Move,
}
/// Files held over the window by somebody.
pub enum Held {
    /// Over this point of the screen, with Ctrl and Shift.
    Over {
        x: i32,
        y: i32,
        ctrl: bool,
        shift: bool,
    },
    Dropped {
        x: i32,
        y: i32,
        ctrl: bool,
        shift: bool,
    },
    Gone,
}
type Answer = Box<dyn Fn(Held, &[String]) -> Way>;

#[implement(IDropTarget)]
struct Target {
    answer: Answer,
    files: std::cell::RefCell<Vec<String>>,
}
impl Target {
    fn ask(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, dropped: bool, out: *mut DROPEFFECT) {
        let (x, y, ctrl, shift) = (pt.x, pt.y, keys.contains(MK_CONTROL), keys.contains(MK_SHIFT));
        let files = self.files.borrow();
        let way = if files.is_empty() {
            Way::No
        } else {
            (self.answer)(if dropped { Held::Dropped { x, y, ctrl, shift } } else { Held::Over { x, y, ctrl, shift } }, &files)
        };
        unsafe {
            *out = match way {
                Way::No => DROPEFFECT_NONE,
                Way::Copy => DROPEFFECT_COPY,
                // We move them ourselves. If told, the source would delete them as well.
                Way::Move if dropped => DROPEFFECT_NONE,
                Way::Move => DROPEFFECT_MOVE,
            }
        }
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        *self.files.borrow_mut() = d.as_ref().map(files).unwrap_or_default();
        self.ask(keys, pt, false, out);
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        self.ask(keys, pt, false, out);
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        (self.answer)(Held::Gone, &[]);
        Ok(())
    }
    fn Drop(&self, _: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        self.ask(keys, pt, true, out);
        (self.answer)(Held::Gone, &[]);
        Ok(())
    }
}
pub fn accept(window: isize, answer: Answer) -> Result<()> {
    let t: IDropTarget = Target { answer, files: Default::default() }.into();
    unsafe { RegisterDragDrop(HWND(window as _), &t) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::tests::Sandbox;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn ole(f: impl FnOnce() + Send + 'static) {
        std::thread::spawn(move || unsafe {
            OleInitialize(None).unwrap();
            f();
            OleUninitialize();
        })
        .join()
        .unwrap();
    }
    /// All but the clipboard itself, which belongs to the person at the computer.
    #[test]
    fn what_is_copied_can_be_read_again() {
        ole(|| {
            let s = Sandbox::new("object");
            s.put("zażółć 🎈.txt", "1");
            s.put(r"deep\b.txt", "2");
            let p = [s.at("zażółć 🎈.txt"), s.at(r"deep\b.txt")];
            for is_cut in [true, false] {
                let d = object(&p, is_cut).unwrap();
                assert_eq!((files(&d), cut(&d)), (p.to_vec(), is_cut));
            }
            assert!(object(&[s.at("nothing")], false).is_err());
        });
    }
    #[test]
    fn files_over_the_window() {
        ole(|| {
            let s = Sandbox::new("over");
            s.put("a.txt", "1");
            let heard: Rc<RefCell<Vec<String>>> = Default::default();
            let h = heard.clone();
            let answer = move |what: Held, f: &[String]| {
                let (w, way) = match what {
                    Held::Over { x, ctrl, .. } => (format!("over {x} {}", f.len()), if ctrl { Way::Copy } else { Way::Move }),
                    Held::Dropped { x, .. } => (format!("dropped {x} {}", f.len()), Way::Move),
                    Held::Gone => ("gone".into(), Way::No),
                };
                h.borrow_mut().push(w);
                way
            };
            let t: IDropTarget = Target { answer: Box::new(answer), files: Default::default() }.into();
            let d = data(&[s.at("a.txt")]).unwrap();
            let mut e = DROPEFFECT_COPY;
            unsafe {
                t.DragEnter(&d, MK_LBUTTON, POINTL { x: 5, y: 5 }, &mut e).unwrap();
                assert_eq!(e, DROPEFFECT_MOVE);
                t.DragOver(MK_LBUTTON | MK_CONTROL, POINTL { x: 6, y: 5 }, &mut e).unwrap();
                assert_eq!(e, DROPEFFECT_COPY);
                // We move the files ourselves, so whoever they come from must not delete them.
                t.Drop(&d, MK_LBUTTON, POINTL { x: 7, y: 5 }, &mut e).unwrap();
                assert_eq!(e, DROPEFFECT_NONE);
            }
            assert_eq!(*heard.borrow(), ["over 5 1", "over 6 1", "dropped 7 1", "gone"]);
        });
    }
}
