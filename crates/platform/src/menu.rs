//! The menu Windows itself has for files, with everything other programs have added to it.
use crate::transfer::items;
use std::cell::RefCell;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

thread_local! {
    /// The menu that is open: it draws some of its entries itself and needs the messages for that.
    static OPEN: RefCell<Option<IContextMenu3>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    Nothing,
    Done,
    /// That is done in the list, not by Windows.
    Rename,
}

const FIRST: u32 = 1;

/// The menu of `paths`, or of the folder `dir` itself if there are none. Stays until something is chosen.
pub fn show(window: isize, dir: &str, paths: &[String], x: i32, y: i32) -> Result<Chosen> {
    unsafe {
        let h = HWND(window as _);
        let m = of(h, dir, paths)?;
        let menu = CreatePopupMenu()?;
        let r = (|| {
            m.QueryContextMenu(menu, 0, FIRST, 0x7fff, CMF_NORMAL | CMF_EXPLORE | CMF_CANRENAME).ok()?;
            OPEN.set(m.cast().ok());
            let _ = SetForegroundWindow(h);
            let id = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, h, None).0 as u32;
            OPEN.set(None);
            if id < FIRST {
                return Ok(Chosen::Nothing);
            }
            let id = (id - FIRST) as usize;
            let mut b = [0u16; 64];
            if m.GetCommandString(id, GCS_VERBW, None, PSTR(b.as_mut_ptr() as _), b.len() as u32).is_ok() && crate::util::text(&b) == "rename" {
                return Ok(Chosen::Rename);
            }
            invoke(&m, h, PCSTR(id as _), PCWSTR(id as _), dir)?;
            Ok(Chosen::Done)
        })();
        let _ = DestroyMenu(menu);
        r
    }
}
unsafe fn of(h: HWND, dir: &str, paths: &[String]) -> Result<IContextMenu> {
    if !paths.is_empty() {
        return items(paths)?.BindToHandler(None, &BHID_SFUIObject);
    }
    let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(dir), None)?;
    let f: IShellFolder = i.BindToHandler(None, &BHID_SFObject)?;
    f.CreateViewObject(h)
}
/// Do one thing from that menu without showing it, such as `properties`.
pub fn verb(window: isize, dir: &str, paths: &[String], verb: &str) -> Result<()> {
    unsafe {
        let one = [dir.to_string()];
        let m: IContextMenu = items(if paths.is_empty() { &one } else { paths })?.BindToHandler(None, &BHID_SFUIObject)?;
        let menu = CreatePopupMenu()?;
        let r = m.QueryContextMenu(menu, 0, FIRST, 0x7fff, CMF_NORMAL).ok().and_then(|_| {
            let (a, w) = (format!("{verb}\0"), HSTRING::from(verb));
            invoke(&m, HWND(window as _), PCSTR(a.as_ptr()), PCWSTR(w.as_ptr()), dir)
        });
        let _ = DestroyMenu(menu);
        r
    }
}
unsafe fn invoke(m: &IContextMenu, h: HWND, verb: PCSTR, wide: PCWSTR, dir: &str) -> Result<()> {
    let dir = HSTRING::from(dir);
    let i = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: SEE_MASK_UNICODE,
        hwnd: h,
        lpVerb: verb,
        lpVerbW: wide,
        lpDirectoryW: PCWSTR(dir.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    m.InvokeCommand(&i as *const _ as *const CMINVOKECOMMANDINFO)
}
/// For the window procedure: messages an open menu wants to have.
pub fn message(msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if !matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        return None;
    }
    let m = OPEN.with_borrow(|m| m.clone())?;
    let mut r = LRESULT(0);
    unsafe { m.HandleMenuMsg2(msg, w, l, Some(&mut r)).ok()? };
    Some(if msg == WM_MENUCHAR { r } else { LRESULT(0) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::tests::Sandbox;
    /// Built, but not shown.
    #[test]
    fn windows_has_a_menu_for_files_and_folders() {
        std::thread::spawn(|| unsafe {
            windows::Win32::System::Ole::OleInitialize(None).unwrap();
            let s = Sandbox::new("menu");
            s.put("a.txt", "1");
            for paths in [vec![s.at("a.txt")], vec![]] {
                let m = of(GetDesktopWindow(), &s.path, &paths).unwrap();
                let menu = CreatePopupMenu().unwrap();
                m.QueryContextMenu(menu, 0, FIRST, 0x7fff, CMF_NORMAL | CMF_CANRENAME).ok().unwrap();
                let n = GetMenuItemCount(Some(menu));
                let verbs: Vec<String> = (0..n)
                    .filter_map(|i| {
                        let id = GetMenuItemID(menu, i);
                        let mut b = [0u16; 64];
                        let known =
                            (FIRST..0x7fff).contains(&id) && m.GetCommandString((id - FIRST) as usize, GCS_VERBW, None, PSTR(b.as_mut_ptr() as _), 64).is_ok();
                        known.then(|| crate::util::text(&b))
                    })
                    .collect();
                assert!(n > 4 && verbs.iter().any(|v| v == "properties"), "{n} {verbs:?}");
                let _ = DestroyMenu(menu);
            }
        })
        .join()
        .unwrap();
    }
}
