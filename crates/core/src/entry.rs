//! One file or folder, as it stands in a list.

pub const HIDDEN: u32 = 0x2;
pub const SYSTEM: u32 = 0x4;
pub const DIRECTORY: u32 = 0x10;
pub const REPARSE: u32 = 0x400;
/// Kept in the cloud: reading it would download it.
pub const RECALL: u32 = 0x40_0000 | 0x4_0000;
pub const OFFLINE: u32 = 0x1000;
/// Not of Windows: this leads to another place (a junction or a symbolic link), so what is in it takes no room here.
pub const LINK: u32 = 0x8000_0000;
/// Of a folder: even its names would have to be fetched.
pub const FETCH: u32 = 0x4_0000;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: Box<str>,
    /// Where it is below the folder shown, for results of a search. `None`: right in it.
    pub rel: Option<Box<str>>,
    pub size: u64,
    /// 100 ns since 1601, UTC, as Windows counts.
    pub modified: i64,
    pub attrs: u32,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.attrs & DIRECTORY != 0
    }
    pub fn hidden(&self) -> bool {
        self.attrs & HIDDEN != 0
    }
    /// A folder whose content is kept right here and can be counted.
    pub fn holds(&self) -> bool {
        self.is_dir() && self.attrs & (LINK | FETCH) == 0
    }
    /// Not on this disk, so nothing may be read from it unasked.
    pub fn away(&self) -> bool {
        self.attrs & (RECALL | OFFLINE) != 0
    }
    /// Without the dot; empty for folders and names like `.gitignore`.
    pub fn ext(&self) -> &str {
        if self.is_dir() {
            return "";
        }
        ext(&self.name)
    }
    pub fn path(&self, dir: &str) -> String {
        match &self.rel {
            Some(r) => crate::path::join(&crate::path::join(dir, r), &self.name),
            None => crate::path::join(dir, &self.name),
        }
    }
}

pub fn ext(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[i + 1..],
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endings() {
        assert_eq!(ext("a.tar.gz"), "gz");
        assert_eq!(ext(".gitignore"), "");
        assert_eq!(ext("README"), "");
        assert_eq!(ext("x."), "");
        let d = Entry { name: "v1.2".into(), rel: None, size: 0, modified: 0, attrs: DIRECTORY };
        assert_eq!(d.ext(), "");
    }
    #[test]
    fn a_result_knows_its_place() {
        let mut e = Entry { name: "b.txt".into(), rel: None, size: 0, modified: 0, attrs: 0 };
        assert_eq!(e.path(r"C:\"), r"C:\b.txt");
        e.rel = Some(r"x\y".into());
        assert_eq!(e.path(r"C:\a"), r"C:\a\x\y\b.txt");
    }
}
