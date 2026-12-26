//! Pictures of files. All of this can take long and belongs on threads of its own.
use crate::util::text;
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::UI::Controls::IImageList;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Premultiplied BGRA.
#[derive(Clone, PartialEq)]
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

/// What Windows shows for a file: the number of its icon, and what its kind is called.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub icon: i32,
    pub kind: String,
}
/// With `real` the file itself is asked, else only its name counts and the disk is left alone.
pub fn face(path: &str, attrs: u32, real: bool) -> Option<Face> {
    // Asked by several threads at once, Windows sometimes just fails. Files themselves can take long, on a drive far
    // away for instance, so those do not wait for each other but try again.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = (!real).then(|| ONE.lock().unwrap_or_else(|e| e.into_inner()));
    let path = HSTRING::from(path);
    let how = SHGFI_SYSICONINDEX | SHGFI_TYPENAME | if real { SHGFI_FLAGS(0) } else { SHGFI_USEFILEATTRIBUTES };
    (0..5).find_map(|n| unsafe {
        if n > 0 {
            std::thread::sleep(Duration::from_millis(2 << n));
        }
        let mut i = SHFILEINFOW::default();
        let r = SHGetFileInfoW(&path, FILE_FLAGS_AND_ATTRIBUTES(attrs), Some(&mut i), size_of::<SHFILEINFOW>() as u32, how);
        (r != 0).then(|| Face { icon: i.iIcon, kind: text(&i.szTypeName) })
    })
}
/// The icon with that number, at least `px` wide if there is one.
pub fn icon(index: i32, px: u32) -> Option<Pixels> {
    unsafe {
        let list: IImageList = SHGetImageList(if px <= 32 { SHIL_LARGE } else { SHIL_EXTRALARGE } as i32).ok()?;
        let h = list.GetIcon(index, 1).ok()?;
        let p = from_icon(h);
        let _ = DestroyIcon(h);
        p
    }
}
/// A small picture of what is in the file, or its icon.
pub fn thumb(path: &str, px: u32, icon_only: bool) -> Option<Pixels> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let flags = SIIGBF_RESIZETOFIT | if icon_only { SIIGBF_ICONONLY } else { SIIGBF_RESIZETOFIT };
        let b = f.GetImage(SIZE { cx: px as i32, cy: px as i32 }, flags).ok()?;
        let p = bits(b, true);
        let _ = DeleteObject(b.into());
        p
    }
}

fn from_icon(h: HICON) -> Option<Pixels> {
    unsafe {
        let mut i = ICONINFO::default();
        GetIconInfo(h, &mut i).ok()?;
        let p = bits(i.hbmColor, false).map(|mut p| {
            if p.bgra.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
                // An old icon: a second picture says where it can be seen through.
                let mask = bits(i.hbmMask, false);
                for (k, x) in p.bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let through = mask.as_ref().is_some_and(|m| m.bgra.get(k * 4).is_some_and(|v| *v > 127));
                    *x = if through { [0; 4] } else { [x[0], x[1], x[2], 255] };
                }
            }
            p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|x| (0..3).for_each(|c| x[c] = (x[c] as u32 * x[3] as u32 / 255) as u8));
            p
        });
        let _ = DeleteObject(i.hbmColor.into());
        let _ = DeleteObject(i.hbmMask.into());
        p
    }
}
fn bits(b: HBITMAP, solid: bool) -> Option<Pixels> {
    unsafe {
        let mut m = BITMAP::default();
        if GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as *mut c_void)) == 0 || m.bmWidth <= 0 || m.bmHeight == 0 {
            return None;
        }
        let (w, h) = (m.bmWidth, m.bmHeight.abs());
        let mut out = vec![0u8; (w * h * 4) as usize];
        let head =
            BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut info = BITMAPINFO { bmiHeader: head, ..Default::default() };
        let dc = GetDC(None);
        let n = GetDIBits(dc, b, 0, h as u32, Some(out.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if n == 0 {
            return None;
        }
        // Photographs come without any word about transparency.
        if solid && out.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
            out.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
        }
        Some(Pixels { w: w as u32, h: h as u32, bgra: out })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Asked by many at once, as it happens when a folder is opened.
    #[test]
    fn every_kind_has_a_face() {
        let (tx, rx) = std::sync::mpsc::channel();
        for t in 0..6 {
            let tx = tx.clone();
            crate::util::shell_thread("t", move || {
                for n in 0..40 {
                    let _ = tx.send(face(&format!("x.kind{t}{n}"), 0x80, false).is_some());
                    if n % 8 == 0 {
                        let _ = tx.send(face(r"C:\Windows\explorer.exe", 0x80, true).is_some());
                    }
                }
            });
        }
        drop(tx);
        let all: Vec<bool> = rx.iter().collect();
        assert_eq!((all.len(), all.iter().filter(|x| !**x).count()), (270, 0));
    }
    #[test]
    fn a_text_file_has_a_face() {
        let (tx, rx) = std::sync::mpsc::channel();
        crate::util::shell_thread("t", move || {
            let f = face("nothing.txt", 0x80, false).unwrap();
            let d = face("folder", 0x10, false).unwrap();
            let _ = tx.send((icon(f.icon, 20).unwrap(), icon(d.icon, 40).unwrap(), f, d));
        });
        let (a, b, f, d) = rx.recv().unwrap();
        assert!(a.w == 32 && b.w == 48 && f.icon != d.icon && !f.kind.is_empty());
        for p in [&a, &b] {
            assert!(p.bgra.chunks(4).any(|x| x[3] == 255) && p.bgra.chunks(4).all(|x| x[..3].iter().all(|c| *c <= x[3])));
        }
    }
}
