//! Being the program that opens folders. Only settings of this user are changed, what was there before is kept, and turning it
//! off leaves nothing behind.
//!
//! Windows is told of a copy of the program in our own folder, not of the one that happens to run: if that were moved or
//! thrown away, no folder could be opened any more.
use crate::util::{data, text};
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;

/// What Windows lets people do with a folder, a drive, and with Windows+E: where it is kept, which one is ours, and what is
/// handed over.
const PLACES: [(&str, &str, &str); 3] = [
    (r"Directory\shell", "open", " \"%1\""),
    (r"Drive\shell", "open", " \"%1\""),
    (r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell", "opennewwindow", ""),
];
/// As long as this one is there and not empty, Windows asks File Explorer whatever the command says.
const DELEGATE: &str = "DelegateExecute";

struct Keys {
    classes: String,
    own: String,
}
fn keys() -> Keys {
    Keys { classes: r"Software\Classes".into(), own: r"Software\Brisk".into() }
}

pub fn on() -> bool {
    keys().on()
}
/// Slow enough to be felt, so not for the thread of the window.
pub fn set(on: bool) -> std::result::Result<(), String> {
    let r = if on { install().and_then(|exe| keys().set(&exe)) } else { keys().clear() };
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    r
}
/// If a newer program than the one Windows knows was started, that one gets to open folders from now on.
pub fn renew() {
    let when = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if let (true, Ok(me)) = (on(), std::env::current_exe()) {
        if when(&copy()) < when(&me) {
            let _ = install();
        }
    }
}

fn copy() -> PathBuf {
    data().join("Brisk.exe")
}
fn install() -> std::result::Result<String, String> {
    let (to, new, old) = (copy(), copy().with_extension("new"), copy().with_extension("old"));
    let go = || {
        let me = std::env::current_exe()?;
        if me == to {
            return Ok(());
        }
        std::fs::create_dir_all(data())?;
        std::fs::copy(me, &new)?;
        // A program that is running cannot be replaced, but it can be called something else.
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(&to, &old);
        std::fs::rename(&new, &to)?;
        let _ = std::fs::remove_file(&old);
        std::io::Result::Ok(())
    };
    go().map_err(|e| format!("Brisk could not be copied to its folder: {e}"))?;
    Ok(to.to_string_lossy().into_owned())
}

/// A value as Windows keeps it, whatever its kind.
#[derive(Clone, Debug, PartialEq)]
struct Value {
    kind: REG_VALUE_TYPE,
    data: Vec<u16>,
}
impl Value {
    fn new(s: &str) -> Value {
        Value { kind: REG_SZ, data: s.encode_utf16().chain([0]).collect() }
    }
    fn ours(&self) -> bool {
        text(&self.data).to_lowercase().contains(r"\brisk.exe")
    }
}
fn get(key: &str, name: &str) -> Option<Value> {
    unsafe {
        let (key, name) = (HSTRING::from(key), HSTRING::from(name));
        let (mut kind, mut n) = (REG_NONE, 0);
        let mut ask = |to: Option<*mut core::ffi::c_void>, n: &mut u32| {
            RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_ANY | RRF_NOEXPAND, Some(&mut kind), to, Some(n)).is_ok()
        };
        if !ask(None, &mut n) {
            return None;
        }
        let mut data = vec![0u16; (n as usize).div_ceil(2) + 1];
        n = data.len() as u32 * 2;
        if !ask(Some(data.as_mut_ptr() as _), &mut n) {
            return None;
        }
        data.truncate((n as usize).div_ceil(2));
        Some(Value { kind, data })
    }
}
fn put(key: &str, name: &str, v: &Value) -> std::result::Result<(), String> {
    let r =
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), v.kind.0, Some(v.data.as_ptr() as _), v.data.len() as u32 * 2) };
    r.ok().map_err(|e| format!("Windows did not take the setting: {}", e.message().trim()))
}
fn drop_value(key: &str, name: &str) {
    let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name)) };
}
/// Remove a key and those it is in, as long as there is nothing in them, up to `top`.
fn prune(key: &str, top: &str) {
    let mut at = key;
    while at.len() > top.len() {
        unsafe {
            let (mut h, mut keys, mut values) = (HKEY::default(), 0, 0);
            if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(at), None, KEY_READ, &mut h).is_ok() {
                let r = RegQueryInfoKeyW(h, None, None, None, Some(&mut keys), None, None, Some(&mut values), None, None, None, None);
                let _ = RegCloseKey(h);
                if r.is_err() || keys + values > 0 {
                    return;
                }
                let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(at));
            }
        }
        at = at.rfind('\\').map_or("", |i| &at[..i]);
    }
}

impl Keys {
    fn before(&self) -> String {
        format!(r"{}\Before", self.own)
    }
    fn command(&self, n: usize) -> String {
        format!(r"{}\{}\{}\command", self.classes, PLACES[n].0, PLACES[n].1)
    }
    /// All that is to be written for one place: key, name and value.
    fn values(&self, n: usize, exe: &str) -> Vec<(String, &'static str, Value)> {
        let (place, verb, with) = PLACES[n];
        let mut v = vec![(self.command(n), "", Value::new(&format!("\"{exe}\"{with}"))), (self.command(n), DELEGATE, Value::new(""))];
        if !with.is_empty() {
            // What a double click does. Windows says `none` here, and then it is File Explorer.
            v.push((format!(r"{}\{place}", self.classes), "", Value::new(verb)));
        }
        v
    }
    fn ours(&self, n: usize) -> bool {
        get(&self.command(n), "").is_some_and(|v| v.ours())
    }
    fn on(&self) -> bool {
        self.ours(0)
    }
    fn set(&self, exe: &str) -> std::result::Result<(), String> {
        let go = || {
            for n in 0..PLACES.len() {
                let already = self.ours(n);
                let new = self.values(n, exe);
                // Perhaps another program opens folders for this user. It is to have them back one day.
                for (k, (key, name, _)) in new.iter().enumerate().filter(|_| !already) {
                    match get(key, name) {
                        Some(old) => put(&self.before(), &format!("{n}.{k}"), &old)?,
                        None => drop_value(&self.before(), &format!("{n}.{k}")),
                    }
                }
                new.iter().try_for_each(|(key, name, v)| put(key, name, v))?;
            }
            Ok(())
        };
        go().inspect_err(|_| drop(self.clear()))
    }
    fn clear(&self) -> std::result::Result<(), String> {
        let mut r = Ok(());
        // If somebody else has taken over since, there is nothing to give back.
        for n in (0..PLACES.len()).filter(|n| self.ours(*n)) {
            for (k, (key, name, v)) in self.values(n, "").iter().enumerate() {
                if k == 2 && get(key, name).as_ref() != Some(v) {
                    continue;
                }
                drop_value(key, name);
                if let Some(old) = get(&self.before(), &format!("{n}.{k}")) {
                    r = r.and(put(key, name, &old));
                }
            }
            prune(&self.command(n), &self.classes);
        }
        if r.is_ok() {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(self.before())) };
            prune(&self.before(), self.own.rsplit_once('\\').map_or("", |s| s.0));
        }
        if self.on() {
            r = Err("Windows did not let go of the setting".into());
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Own(Keys, String);
    impl Own {
        /// Beside the real ones, which nobody touches here.
        fn new(name: &str) -> Own {
            let top = format!(r"Software\BriskTest-{}-{name}", std::process::id());
            Own(Keys { classes: format!(r"{top}\Classes"), own: format!(r"{top}\Own") }, top)
        }
        fn shell(&self, n: usize) -> String {
            format!(r"{}\{}", self.0.classes, PLACES[n].0)
        }
        fn anything(&self, below: &str) -> bool {
            let mut h = HKEY::default();
            let there = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"{}\{below}", self.1)), None, KEY_READ, &mut h) }.is_ok();
            if there {
                let _ = unsafe { RegCloseKey(h) };
            }
            there
        }
    }
    impl Drop for Own {
        fn drop(&mut self) {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(self.1.as_str())) };
        }
    }
    const EXE: &str = r"C:\Users\Zoë\Brisk\Brisk.exe";

    #[test]
    fn on_and_off_leaves_nothing() {
        let t = Own::new("plain");
        assert!(!t.0.on());
        t.0.set(EXE).unwrap();
        assert!(t.0.on());
        assert_eq!(get(&t.0.command(0), ""), Some(Value::new(&format!("\"{EXE}\" \"%1\""))));
        assert_eq!(get(&t.0.command(2), ""), Some(Value::new(&format!("\"{EXE}\""))));
        assert!((0..3).all(|n| get(&t.0.command(n), DELEGATE) == Some(Value::new(""))));
        assert_eq!([0, 1, 2].map(|n| get(&t.shell(n), "")), [Some(Value::new("open")), Some(Value::new("open")), None]);
        // Twice is as good as once.
        t.0.set(EXE).unwrap();
        assert!(!t.anything(r"Own\Before"));
        t.0.clear().unwrap();
        assert!(!t.0.on() && !t.anything(r"Classes\Directory") && !t.anything(r"Classes\Drive") && !t.anything(r"Classes\CLSID") && !t.anything("Own"));
        t.0.clear().unwrap();
    }
    #[test]
    fn who_was_there_before_gets_it_back() {
        let t = Own::new("other");
        let theirs = Value { kind: REG_EXPAND_SZ, data: Value::new(r#""%LOCALAPPDATA%\Other.exe" "%1""#).data };
        put(&t.0.command(0), "", &theirs).unwrap();
        put(&t.0.command(0), DELEGATE, &Value::new("")).unwrap();
        put(&t.shell(0), "", &Value::new("other")).unwrap();
        // Something of somebody else in the same place, which is none of our business.
        let near = format!(r"{}\other\command", t.shell(0));
        put(&near, "", &Value::new("x")).unwrap();
        for _ in 0..2 {
            t.0.set(EXE).unwrap();
        }
        assert_eq!((t.0.on(), get(&t.shell(0), "")), (true, Some(Value::new("open"))));
        t.0.clear().unwrap();
        assert_eq!((get(&t.0.command(0), ""), get(&t.0.command(0), DELEGATE)), (Some(theirs.clone()), Some(Value::new(""))));
        assert_eq!((get(&t.shell(0), ""), get(&near, "")), (Some(Value::new("other")), Some(Value::new("x"))));
        assert!(!t.anything(r"Classes\Drive") && !t.anything("Own"));
        // Somebody takes over while we are on: first only what a double click does, then all of it.
        t.0.set(EXE).unwrap();
        put(&t.shell(0), "", &Value::new("third")).unwrap();
        t.0.clear().unwrap();
        assert_eq!((get(&t.shell(0), ""), get(&t.0.command(0), "")), (Some(Value::new("third")), Some(theirs.clone())));
        t.0.set(EXE).unwrap();
        put(&t.0.command(0), "", &theirs).unwrap();
        t.0.clear().unwrap();
        assert_eq!(get(&t.0.command(0), ""), Some(theirs));
    }
}
