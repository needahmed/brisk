use brisk_core::fmt::When;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Time::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// A path that may be longer than 260 characters. Only for functions of the file system: the shell does not take these.
pub fn long(p: &str) -> HSTRING {
    if p.starts_with(r"\\?\") {
        p.into()
    } else if let Some(rest) = p.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{rest}").into()
    } else {
        format!(r"\\?\{p}").into()
    }
}

/// Text Windows allocated for us, which has to be given back.
pub fn owned(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}
pub fn text(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

/// A thread for talking to the shell, which wants an apartment of its own.
pub fn shell_thread(name: &str, f: impl FnOnce() + Send + 'static) {
    let r = std::thread::Builder::new().name(name.into()).spawn(move || unsafe {
        let ok = windows::Win32::System::Ole::OleInitialize(None).is_ok();
        f();
        if ok {
            windows::Win32::System::Ole::OleUninitialize();
        }
    });
    if let Err(e) = r {
        eprintln!("cannot start a thread: {e}");
    }
}

pub struct Place {
    pub name: &'static str,
    pub path: String,
}
/// The folders everybody has, wherever they were moved to.
pub fn places() -> Vec<Place> {
    let all = [
        ("Home", FOLDERID_Profile),
        ("Desktop", FOLDERID_Desktop),
        ("Downloads", FOLDERID_Downloads),
        ("Documents", FOLDERID_Documents),
        ("Pictures", FOLDERID_Pictures),
        ("Music", FOLDERID_Music),
        ("Videos", FOLDERID_Videos),
    ];
    all.into_iter().filter_map(|(name, id)| Some(Place { name, path: owned(unsafe { SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None) }.ok()?) })).collect()
}
/// Where our own files go.
pub fn data() -> std::path::PathBuf {
    if let Some(d) = std::env::var_os("BRISK_HOME") {
        return d.into();
    }
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Brisk")
}

/// A time of a file on the clock on the wall.
pub fn local(t: i64) -> When {
    unsafe {
        let f = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        let (mut utc, mut s) = Default::default();
        if t <= 0 || FileTimeToSystemTime(&f, &mut utc).is_err() || SystemTimeToTzSpecificLocalTime(None, &utc, &mut s).is_err() {
            return When::default();
        }
        when(s)
    }
}
pub fn now() -> When {
    when(unsafe { windows::Win32::System::SystemInformation::GetLocalTime() })
}
fn when(s: SYSTEMTIME) -> When {
    When { year: s.wYear, month: s.wMonth, day: s.wDay, hour: s.wHour, minute: s.wMinute }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub transparency: bool,
    pub animations: bool,
    /// 0xRRGGBB
    pub accent: Option<u32>,
}
pub(crate) fn dword(key: &HSTRING, name: PCWSTR) -> Option<u32> {
    unsafe {
        let (mut v, mut n) = (0u32, 4u32);
        RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)).is_ok().then_some(v)
    }
}
/// A text the user has in the registry, with the names of folders in it (`%USERPROFILE%`) replaced.
pub(crate) fn setting(key: &str, name: &str) -> Option<String> {
    unsafe {
        let (key, name) = (HSTRING::from(key), HSTRING::from(name));
        let mut b = vec![0u16; 1024];
        let mut n = b.len() as u32 * 2;
        let r = RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n));
        r.is_ok().then(|| text(&b)).filter(|s| !s.is_empty())
    }
}
pub fn look() -> Look {
    let personal = h!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let mut anim = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut anim as *mut _ as _), Default::default());
    }
    Look {
        dark: dword(personal, w!("AppsUseLightTheme")) == Some(0),
        transparency: dword(personal, w!("EnableTransparency")) != Some(0),
        animations: anim.as_bool(),
        accent: dword(h!(r"Software\Microsoft\Windows\DWM"), w!("AccentColor")).map(|c| (c & 255) << 16 | c & 0xff00 | c >> 16 & 255),
    }
}

/// Open something the way a double click does. The program may take its time to start, so nobody waits for it.
pub fn open(target: String, dir: String) {
    run("open", target, String::new(), dir);
}
pub fn open_with(target: String) {
    run("openas", target, String::new(), String::new());
}
pub fn run(verb: &'static str, target: String, args: String, dir: String) {
    shell_thread("open", move || unsafe {
        let (verb, target, args, dir) = (HSTRING::from(verb), HSTRING::from(target), HSTRING::from(args), HSTRING::from(dir));
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC,
            lpVerb: PCWSTR(verb.as_ptr()),
            lpFile: PCWSTR(target.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            lpDirectory: PCWSTR(dir.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // If it fails, Windows has said why already.
        let _ = ShellExecuteExW(&mut i);
    });
}
/// A terminal in this folder: the new one, or PowerShell where there is none.
pub fn terminal(dir: String) {
    let quoted = format!("\"{}\"", dir.trim_end_matches('\\'));
    // `C:` alone would be the folder last used on that disk.
    let quoted = if dir.len() <= 3 { format!("\"{dir}\\\"") } else { quoted };
    let wt = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"Microsoft\WindowsApps\wt.exe");
    if std::fs::symlink_metadata(&wt).is_ok() {
        run("open", wt.to_string_lossy().into_owned(), format!("-d {quoted}"), dir);
    } else {
        run("open", "powershell.exe".into(), "-NoLogo".into(), dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_paths() {
        assert_eq!(long(r"C:\a"), r"\\?\C:\a");
        assert_eq!(long(r"\\srv\x"), r"\\?\UNC\srv\x");
        assert_eq!(long(r"\\?\C:\a"), r"\\?\C:\a");
    }
    #[test]
    fn everybody_has_a_home() {
        let p = places();
        assert!(p.iter().any(|p| p.name == "Home" && std::path::Path::new(&p.path).is_dir()));
    }
}
