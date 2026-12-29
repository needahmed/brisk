//! Paths as text: their parts, and what somebody means who types one.

pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() || dir.ends_with('\\') {
        format!("{dir}{name}")
    } else {
        format!("{dir}\\{name}")
    }
}

/// How much of a path cannot be left by going up: `C:\` or `\\server`.
fn root(p: &str) -> usize {
    if remote(p) {
        return p[2..].find('\\').map_or(p.len(), |i| i + 2);
    }
    disk(p).len()
}

/// The disk something is on: `C:\` or `\\server\share`. Between two of them files have to be copied.
pub fn disk(p: &str) -> &str {
    if let Some(rest) = p.strip_prefix(r"\\") {
        let mut n = rest.match_indices('\\').map(|m| m.0 + 2);
        n.next();
        return &p[..n.next().unwrap_or(p.len())];
    }
    if p.as_bytes().get(1) == Some(&b':') {
        return p.get(..3).unwrap_or(p);
    }
    ""
}

/// Whether this is in the network by its name, as `\\server\share\…` is. `\\?\C:` is only another way to write a path.
pub fn remote(p: &str) -> bool {
    p.strip_prefix(r"\\").is_some_and(|r| !r.starts_with(['?', '.', '\\']) && !r.is_empty())
}

/// The name of a server, if this is all there is. It has no files, only folders that it shares.
pub fn server(p: &str) -> Option<&str> {
    let s = p.trim_end_matches('\\').strip_prefix(r"\\")?;
    (remote(p) && !s.contains('\\')).then_some(s)
}

pub fn parent(p: &str) -> Option<String> {
    let r = root(p);
    let body = p.trim_end_matches('\\');
    if body.len() <= r {
        return None;
    }
    let cut = body.rfind('\\')?;
    Some(p[..cut.max(r)].to_string())
}

pub fn name(p: &str) -> &str {
    let r = root(p);
    let body = p.trim_end_matches('\\');
    if body.len() <= r {
        return server(p).unwrap_or(body);
    }
    &body[body.rfind('\\').map_or(0, |i| i + 1)..]
}

/// The steps from the root to `p`: what each is called and where it leads.
pub fn crumbs(p: &str) -> Vec<(String, String)> {
    let mut out = vec![(name(p).to_string(), p.to_string())];
    let mut at = p.to_string();
    while let Some(up) = parent(&at) {
        out.push((name(&up).to_string(), up.clone()));
        at = up;
    }
    out.reverse();
    out
}

/// What was typed, as a full path. `var` looks up an environment variable.
pub fn typed(s: &str, here: &str, var: impl Fn(&str) -> Option<String>) -> String {
    let s = s.trim().trim_matches('"').trim().replace('/', "\\");
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        rest = &rest[a + 1..];
        match rest.find('%').and_then(|b| Some((b, var(&rest[..b])?))) {
            Some((b, v)) => {
                out.push_str(&v);
                rest = &rest[b + 1..];
            }
            None => out.push('%'),
        }
    }
    out.push_str(rest);
    if out == "~" || out.starts_with("~\\") {
        out = format!("{}{}", var("USERPROFILE").unwrap_or_default(), &out[1..]);
    }
    let b = out.as_bytes();
    if b.len() == 2 && b[1] == b':' {
        out.push('\\');
    } else if out.starts_with('\\') && !out.starts_with(r"\\") {
        out = format!("{}{}", here.get(..2).unwrap_or(""), out);
    } else if b.get(1) != Some(&b':') && !out.starts_with(r"\\") {
        out = join(here, &out);
    }
    tidy(&out)
}

/// Without `.`, `..`, doubled separators and one at the end.
fn tidy(p: &str) -> String {
    let r = root(p);
    let mut parts: Vec<&str> = vec![];
    for x in p[r..].split('\\') {
        match x {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            x => parts.push(x),
        }
    }
    let head = &p[..r];
    if parts.is_empty() {
        head.to_string()
    } else {
        join(head, &parts.join("\\"))
    }
}

/// Why Windows would not take this for a name.
pub fn refused(name: &str) -> Option<&'static str> {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && matches!(stem.as_bytes()[3], b'1'..=b'9'));
    if name.trim().is_empty() {
        Some("A name is needed")
    } else if name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) || name.chars().any(|c| c < ' ') {
        Some("A name cannot contain \\ / : * ? \" < > |")
    } else if name.ends_with(['.', ' ']) {
        Some("A name cannot end with a dot or a space")
    } else if device {
        Some("Windows keeps this name for itself")
    } else if name.encode_utf16().count() > 255 {
        Some("This name is too long")
    } else {
        None
    }
}

/// `New folder`, `New folder (2)`, …: the first one nobody has.
pub fn free(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.into();
    }
    (2..).map(|n| format!("{base} ({n})")).find(|n| !taken(n)).unwrap()
}

/// Whether `inner` is `outer` or somewhere below it.
pub fn within(inner: &str, outer: &str) -> bool {
    let (i, o) = (inner.trim_end_matches('\\').to_lowercase(), outer.trim_end_matches('\\').to_lowercase());
    i == o || i.strip_prefix(&o).is_some_and(|r| r.starts_with('\\'))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn up() {
        assert_eq!(parent(r"C:\a\b").as_deref(), Some(r"C:\a"));
        assert_eq!(parent(r"C:\a").as_deref(), Some(r"C:\"));
        assert_eq!(parent(r"C:\"), None);
        assert_eq!(parent(r"\\srv\share\x").as_deref(), Some(r"\\srv\share"));
        assert_eq!(parent(r"\\srv\share").as_deref(), Some(r"\\srv"));
        assert_eq!(parent(r"\\srv\share\").as_deref(), Some(r"\\srv"));
        assert_eq!(parent(r"\\srv"), None);
        assert_eq!(parent(r"\\srv\"), None);
        assert_eq!(parent(r"\\?\C:\a").as_deref(), Some(r"\\?\C:"));
        assert_eq!(parent(r"\\?\C:"), None);
        assert_eq!(parent(""), None);
    }
    #[test]
    fn steps() {
        let c = |p| crumbs(p).into_iter().map(|c| format!("{}={}", c.0, c.1)).collect::<Vec<_>>();
        assert_eq!(c(r"C:\a\b"), [r"C:=C:\", r"a=C:\a", r"b=C:\a\b"]);
        assert_eq!(c(r"C:\"), [r"C:=C:\"]);
        assert_eq!(c(r"\\srv\share\x"), [r"srv=\\srv", r"share=\\srv\share", r"x=\\srv\share\x"]);
        assert_eq!(c(r"\\srv"), [r"srv=\\srv"]);
    }
    #[test]
    fn typing() {
        let var = |v: &str| match v.to_uppercase().as_str() {
            "USERPROFILE" => Some(r"C:\Users\Ada".to_string()),
            _ => None,
        };
        let t = |s| typed(s, r"D:\work\x", var);
        assert_eq!(t("~"), r"C:\Users\Ada");
        assert_eq!(t("~/Desktop/"), r"C:\Users\Ada\Desktop");
        assert_eq!(t("%userprofile%\\Music"), r"C:\Users\Ada\Music");
        assert_eq!(t("c:"), r"c:\");
        assert_eq!(t("\"C:\\Program Files\""), r"C:\Program Files");
        assert_eq!(t(r"\top"), r"D:\top");
        assert_eq!(t("sub"), r"D:\work\x\sub");
        assert_eq!(t(r"..\y"), r"D:\work\y");
        assert_eq!(t(r"C:\..\..\a"), r"C:\a");
        assert_eq!(t(r"\\srv\share\a\.."), r"\\srv\share");
        assert_eq!(t(r"\\srv\"), r"\\srv");
        assert_eq!(t("//srv/share/"), r"\\srv\share");
        assert_eq!(t(r"\\srv\share\..\.."), r"\\srv");
        assert_eq!(t("100% sure"), r"D:\work\x\100% sure");
    }
    #[test]
    fn in_the_network() {
        assert_eq!([r"\\srv", r"\\srv\", r"\\10.0.0.2"].map(server), [Some("srv"), Some("srv"), Some("10.0.0.2")]);
        for no in [r"\\srv\share", r"\\", r"\\\", r"\\?\C:\", r"\\?", r"\\.\pipe", r"C:\", "srv", ""] {
            assert_eq!(server(no), None, "{no}");
        }
        assert!(remote(r"\\srv") && remote(r"\\srv\share\x") && !remote(r"\\?\C:\x") && !remote(r"C:\x"));
        assert_eq!([r"C:\a\b", "c:", r"\\srv\one\x", r"\\srv\one", r"\\srv", ""].map(disk), [r"C:\", "c:", r"\\srv\one", r"\\srv\one", r"\\srv", ""]);
        assert_eq!(disk("é:"), "");
    }
    #[test]
    fn names() {
        for bad in ["", " ", "a/b", "a:b", "nul", "COM1.txt", "end.", "end ", "tab\t"] {
            assert!(refused(bad).is_some(), "{bad:?}");
        }
        for good in ["a", ".gitignore", "COM10", "console", "naïve file (2).txt"] {
            assert!(refused(good).is_none(), "{good:?}");
        }
        let has = ["New folder", "New folder (2)"];
        assert_eq!(free("New folder", |n| has.contains(&n)), "New folder (3)");
        assert_eq!(free("Other", |n| has.contains(&n)), "Other");
    }
    #[test]
    fn inside() {
        assert!(within(r"C:\a\b", r"c:\A") && within(r"C:\a", r"C:\a\") && within(r"C:\a", r"C:\"));
        assert!(!within(r"C:\ab", r"C:\a") && !within(r"C:\a", r"C:\a\b"));
    }
}
