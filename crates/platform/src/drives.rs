use crate::dir::Handle;
use crate::util::text;
use windows::core::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::IO::DeviceIoControl;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Fixed,
    Removable,
    Network,
    Disc,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub letter: char,
    pub label: String,
    pub kind: Kind,
    pub free: u64,
    pub total: u64,
}
impl Drive {
    pub fn path(&self) -> String {
        format!("{}:\\", self.letter)
    }
    pub fn name(&self) -> String {
        let label = match self.kind {
            _ if !self.label.is_empty() => &self.label,
            Kind::Fixed => "Local Disk",
            Kind::Removable => "USB Drive",
            Kind::Network => "Network Drive",
            Kind::Disc => "Disc",
        };
        format!("{label} ({}:)", self.letter)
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
    (0..26u8).filter(|i| mask >> i & 1 == 1).filter_map(|i| one((b'A' + i) as char)).collect()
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
        Some(Drive { letter, label: text(&label), kind, free, total })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_no_disk_is_not_quick() {
        assert!(!quick(r"\\server\share\x") && !quick("") && !quick("é") && !quick(r"1:\"));
        // Whatever this computer has: an answer, and the same one twice.
        assert_eq!(quick(r"C:\Windows"), quick(r"c:\"));
    }
}
