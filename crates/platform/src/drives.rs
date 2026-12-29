use crate::dir::Handle;
use crate::util::{dword, owned, setting, text};
use brisk_core::path;
use windows::core::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DEFAULT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Fixed,
    Removable,
    Network,
    Disc,
    /// A folder that OneDrive or a program like it keeps the same here and with them.
    Cloud,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub path: String,
    pub label: String,
    pub kind: Kind,
    pub free: u64,
    pub total: u64,
}
impl Drive {
    pub fn name(&self) -> String {
        let label = match self.kind {
            _ if !self.label.is_empty() => &self.label,
            Kind::Fixed => "Local Disk",
            Kind::Removable => "USB Drive",
            Kind::Network => "Network Drive",
            Kind::Disc => "Disc",
            Kind::Cloud => path::name(&self.path),
        };
        match self.kind {
            Kind::Cloud => label.into(),
            _ => format!("{label} ({})", path::name(&self.path)),
        }
    }
}

/// Whether this is on something that can be pulled out, such as a stick or a card.
pub fn loose(path: &str) -> bool {
    path.get(..2).is_some_and(|d| d.ends_with(':') && unsafe { GetDriveTypeW(&HSTRING::from(format!("{d}\\"))) } == 2)
}

/// Whether looking at thousands of folders costs little here: a disk in this computer without an arm that has to move.
pub fn quick(path: &str) -> bool {
    let Some(d) = path.get(..2).filter(|d| d.ends_with(':')) else { return false };
    unsafe {
        if GetDriveTypeW(&HSTRING::from(format!("{d}\\"))) != 3 {
            return false;
        }
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        let Ok(h) = CreateFileW(&HSTRING::from(format!(r"\\.\{d}")), 0, share, None, OPEN_EXISTING, Default::default(), None).map(Handle) else {
            return false;
        };
        let ask = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceSeekPenaltyProperty, QueryType: PropertyStandardQuery, ..Default::default() };
        let mut says = DEVICE_SEEK_PENALTY_DESCRIPTOR { IncursSeekPenalty: true, ..Default::default() };
        let (n, m) = (size_of_val(&ask) as u32, size_of_val(&says) as u32);
        let r = DeviceIoControl(h.0, IOCTL_STORAGE_QUERY_PROPERTY, Some(&ask as *const _ as _), n, Some(&mut says as *mut _ as _), m, None, None);
        r.is_ok() && !says.IncursSeekPenalty
    }
}

/// May take long if a network drive is out of reach, so not for the thread of the window.
pub fn list() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let mut all: Vec<Drive> = (0..26u8).filter(|i| mask >> i & 1 == 1).filter_map(|i| one((b'A' + i) as char)).collect();
    // Some have a letter of their own, and are there already.
    all.extend(clouds().into_iter().filter(|c| !all.iter().any(|d| path::within(&c.path, &d.path) && path::within(&d.path, &c.path))).collect::<Vec<_>>());
    all
}
/// Programs that keep files in the cloud tell Windows where in the side bar they want to be. That is asked here, so each of
/// them is found, by its own name, and none that somebody has hidden there.
fn clouds() -> Vec<Drive> {
    let of = |id: String| {
        let class = format!(r"Software\Classes\CLSID\{id}");
        let bag = format!(r"{class}\Instance\InitPropertyBag");
        if dword(&HSTRING::from(&class), w!("System.IsPinnedToNameSpaceTree")) == Some(0) {
            return None;
        }
        let known = || {
            let id = GUID::try_from(setting(&bag, "TargetKnownFolder")?.trim_matches(['{', '}'])).ok()?;
            unsafe { SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None) }.ok().map(owned)
        };
        let path = setting(&bag, "TargetFolderPath").or_else(known)?;
        let path = if path.len() > 3 { path.trim_end_matches('\\').to_string() } else { path };
        let there = std::path::Path::new(&path).is_dir();
        there.then(|| Drive { label: setting(&class, "").unwrap_or_default(), path, kind: Kind::Cloud, free: 0, total: 0 })
    };
    let mut all: Vec<Drive> = keys(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Desktop\NameSpace").into_iter().filter_map(of).collect();
    all.sort_by_key(|d| d.name().to_lowercase());
    all
}
/// The names of the keys below one of the user's.
fn keys(key: &str) -> Vec<String> {
    unsafe {
        let mut h = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, KEY_READ, &mut h).is_err() {
            return vec![];
        }
        let name = |i| {
            let (mut b, mut n) = ([0u16; 256], 256);
            RegEnumKeyExW(h, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_ok().then(|| text(&b))
        };
        let all = (0..).map_while(name).collect();
        let _ = RegCloseKey(h);
        all
    }
}
fn one(letter: char) -> Option<Drive> {
    unsafe {
        let root = HSTRING::from(format!("{letter}:\\"));
        let kind = match GetDriveTypeW(&root) {
            2 => Kind::Removable,
            3 | 6 => Kind::Fixed,
            4 => Kind::Network,
            5 => Kind::Disc,
            _ => return None,
        };
        let (mut free, mut total, mut label) = (0, 0, [0u16; 64]);
        let there = GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None).is_ok();
        // An empty card reader or disc drive is nothing to go to.
        if !there && matches!(kind, Kind::Removable | Kind::Disc) {
            return None;
        }
        if there {
            let _ = GetVolumeInformationW(&root, Some(&mut label), None, None, None, None);
        }
        Some(Drive { path: format!("{letter}:\\"), label: text(&label), kind, free, total })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_they_are_called() {
        let d = |path: &str, label: &str, kind| Drive { path: path.into(), label: label.into(), kind, free: 0, total: 0 }.name();
        assert_eq!(d(r"C:\", "", Kind::Fixed), "Local Disk (C:)");
        assert_eq!(d(r"Z:\", "Films", Kind::Network), "Films (Z:)");
        assert_eq!(d(r"C:\Users\Ada\OneDrive", "OneDrive - Personal", Kind::Cloud), "OneDrive - Personal");
        assert_eq!(d(r"C:\Users\Ada\Dropbox", "", Kind::Cloud), "Dropbox");
    }
    #[test]
    fn everything_listed_is_there_and_there_once() {
        let all = list();
        for d in &all {
            assert!(d.kind == Kind::Network || std::path::Path::new(&d.path).is_dir(), "{d:?}");
            assert_eq!(all.iter().filter(|o| o.path.eq_ignore_ascii_case(&d.path)).count(), 1);
        }
    }
    #[test]
    fn what_is_no_disk_is_not_quick() {
        assert!(!quick(r"\\server\share\x") && !quick("") && !quick("é") && !quick(r"1:\"));
        // Whatever this computer has: an answer, and the same one twice.
        assert_eq!(quick(r"C:\Windows"), quick(r"c:\"));
    }
}
