//! Servers: what they share, and signing in.
use crate::dir::Fault;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::NetManagement::NetApiBufferFree;
use windows::Win32::NetworkManagement::WNet::*;
use windows::Win32::Storage::FileSystem::*;

fn check(code: u32) -> Result<()> {
    WIN32_ERROR(code).ok()
}

/// The folders a server shares. May take seconds if nobody answers.
pub(crate) fn shares(server: &str) -> std::result::Result<Vec<String>, Fault> {
    match asked(server).map_err(Fault::of) {
        // Not every server speaks this language. Linux in Windows does not, for one.
        Err(e) if e != Fault::Denied => listed(server).ok().filter(|s| !s.is_empty()).ok_or(e),
        r => r,
    }
}
fn asked(server: &str) -> Result<Vec<String>> {
    unsafe {
        let (mut at, mut n, mut all) = (std::ptr::null_mut(), 0, 0);
        let r = NetShareEnum(&HSTRING::from(format!(r"\\{server}")), 1, &mut at, u32::MAX, &mut n, &mut all, None);
        let mut out = vec![];
        if r == 0 && !at.is_null() {
            let all = std::slice::from_raw_parts(at as *const SHARE_INFO_1, n as usize);
            // Printers are shared, too.
            out.extend(all.iter().filter(|s| s.shi1_type.0 & STYPE_MASK.0 == STYPE_DISKTREE.0).filter_map(|s| s.shi1_netname.to_string().ok()));
        }
        if !at.is_null() {
            NetApiBufferFree(Some(at as _));
        }
        check(r).map(|_| out)
    }
}
fn listed(server: &str) -> Result<Vec<String>> {
    unsafe {
        let mut name = wide(&format!(r"\\{server}"));
        let of = NETRESOURCEW {
            dwScope: RESOURCE_GLOBALNET,
            dwType: RESOURCETYPE_DISK,
            dwUsage: RESOURCEUSAGE_CONTAINER.0,
            lpRemoteName: PWSTR(name.as_mut_ptr()),
            ..Default::default()
        };
        let mut h = HANDLE::default();
        WNetOpenEnumW(RESOURCE_GLOBALNET, RESOURCETYPE_DISK, Default::default(), Some(&of), &mut h).ok()?;
        let (mut out, mut room) = (vec![], vec![0u64; 2048]);
        loop {
            let (mut n, mut size) = (u32::MAX, room.len() as u32 * 8);
            match WNetEnumResourceW(h, &mut n, room.as_mut_ptr() as _, &mut size) {
                NO_ERROR => {
                    let all = std::slice::from_raw_parts(room.as_ptr() as *const NETRESOURCEW, n as usize);
                    out.extend(all.iter().filter(|r| !r.lpRemoteName.is_null()).filter_map(|r| r.lpRemoteName.to_string().ok()));
                }
                ERROR_MORE_DATA if room.len() < 1 << 20 => room = vec![0; (size as usize).div_ceil(8).max(room.len() * 2)],
                _ => break,
            }
        }
        let _ = WNetCloseEnum(h);
        Ok(out.iter().map(|p| brisk_core::path::name(p).to_string()).collect())
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Let Windows ask who one is on the server this path is on. `Ok(false)`: somebody thought better of it.
pub fn sign_in(window: isize, path: &str) -> std::result::Result<bool, String> {
    let server = path.trim_start_matches('\\').split('\\').next().unwrap_or_default();
    // Every server has this one. It stands for the server itself.
    let mut name = wide(&format!(r"\\{server}\IPC$"));
    let to = NETRESOURCEW { dwType: RESOURCETYPE_ANY, lpRemoteName: PWSTR(name.as_mut_ptr()), ..Default::default() };
    let window = (window != 0).then_some(HWND(window as _));
    match unsafe { WNetAddConnection3W(window, &to, None, None, CONNECT_INTERACTIVE | CONNECT_PROMPT | CONNECT_TEMPORARY) } {
        NO_ERROR => Ok(true),
        ERROR_CANCELLED => Ok(false),
        e => Err(Error::from(e).message().trim().into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_this_computer_shares() {
        // Every Windows that shares anything shares its disks with those who look after it.
        let Ok(s) = shares("localhost") else { return };
        assert!(!s.iter().any(|n| n == "IPC$" || n.contains('\\')), "{s:?}");
    }
    #[test]
    fn nobody_there() {
        assert_eq!(shares("brisk-no-such-server"), Err(Fault::Missing));
    }
}
