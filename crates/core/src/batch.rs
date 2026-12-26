//! New names for many files at once, all made by one rule.
use crate::entry::ext;
use crate::path;
use std::collections::HashMap;

/// A file or folder as it is called now.
#[derive(Clone, Debug, PartialEq)]
pub struct Old {
    pub dir: String,
    pub name: String,
    pub folder: bool,
}
impl Old {
    pub fn path(&self) -> String {
        path::join(&self.dir, &self.name)
    }
    /// The name and its ending, which stays as it is unless it is asked for.
    fn split(&self) -> (&str, &str) {
        let n = if self.folder { "" } else { ext(&self.name) }.len();
        self.name.split_at(self.name.len() - if n == 0 { 0 } else { n + 1 })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct New {
    pub name: String,
    /// Why this cannot be.
    pub wrong: Option<&'static str>,
}

/// Every `find` in the name becomes `with`. With a dot in it, the ending counts as part of the name.
///
/// Without anything to find, `with` is the whole new name: `*` in it is the old one and `#` a number, with as many figures
/// as there are signs. Without either, the numbers come at the end, as nobody can share a name.
///
/// `taken` says whether somebody else in the folder, who keeps his name, has this one in small letters.
pub fn names(old: &[Old], find: &str, with: &str, taken: impl Fn(&Old, &str) -> bool) -> Vec<New> {
    let plain = !with.contains(['#', '*']) && old.len() > 1;
    let rule = if plain { format!("{} (#)", with.trim_end()) } else { with.to_string() };
    let new: Vec<String> = old
        .iter()
        .enumerate()
        .map(|(n, o)| {
            let (stem, end) = o.split();
            let s = if find.is_empty() && with.trim().is_empty() {
                return o.name.clone();
            } else if find.is_empty() {
                fill(&rule, stem, n + 1) + end
            } else if find.contains('.') {
                swap(&o.name, find, with)
            } else {
                swap(stem, find, with) + end
            };
            if s == o.name {
                s
            } else {
                s.trim().to_string()
            }
        })
        .collect();
    let key = |o: &Old, name: &str| (o.dir.to_lowercase(), name.to_lowercase());
    let mut had: HashMap<(String, String), usize> = HashMap::new();
    old.iter().zip(&new).for_each(|(o, n)| *had.entry(key(o, n)).or_default() += 1);
    old.iter()
        .zip(new)
        .map(|(o, name)| {
            let k = key(o, &name);
            let wrong = if name == o.name {
                None
            } else if let Some(why) = path::refused(&name) {
                Some(why)
            } else if had[&k] > 1 {
                Some("Two would have this name")
            } else if taken(o, &k.1) {
                Some("This name is taken")
            } else {
                None
            };
            New { name, wrong }
        })
        .collect()
}

fn fill(rule: &str, stem: &str, n: usize) -> String {
    let mut out = String::new();
    let mut it = rule.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '*' => out += stem,
            '#' => {
                let mut wide = 1;
                while it.next_if_eq(&'#').is_some() {
                    wide += 1;
                }
                out += &format!("{n:0wide$}");
            }
            c => out.push(c),
        }
    }
    out
}

/// Large and small letters are the same here, as they are to Windows.
fn swap(s: &str, find: &str, with: &str) -> String {
    let small = |c: char| c.to_lowercase().next().unwrap_or(c);
    let (s, f): (Vec<char>, Vec<char>) = (s.chars().collect(), find.chars().map(small).collect());
    let (mut out, mut i) = (String::new(), 0);
    while i < s.len() {
        if s.len() - i >= f.len() && f.iter().zip(&s[i..]).all(|(a, b)| *a == small(*b)) {
            out += with;
            i += f.len();
        } else {
            out.push(s[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn old(names: &[&str]) -> Vec<Old> {
        names.iter().map(|n| Old { dir: r"C:\x".into(), name: n.trim_end_matches('/').into(), folder: n.ends_with('/') }).collect()
    }
    fn new(names_: &[&str], find: &str, with: &str) -> Vec<String> {
        names(&old(names_), find, with, |_, _| false).into_iter().map(|n| n.wrong.map_or(n.name, |w| format!("! {w}"))).collect()
    }
    #[test]
    fn finding_and_replacing() {
        assert_eq!(new(&["IMG_1.jpg", "img_2.JPG", "other.img"], "img_", "Rome "), ["Rome 1.jpg", "Rome 2.JPG", "other.img"]);
        assert_eq!(new(&["a_b_c.txt", "v1.2/"], "_", " "), ["a b c.txt", "v1.2"]);
        // The ending only if it is meant.
        assert_eq!(new(&["jpeg.jpeg", "a.jpeg"], "jpeg", "x"), ["x.jpeg", "a.jpeg"]);
        assert_eq!(new(&["b.jpeg", "a.jpeg"], ".jpeg", ".jpg"), ["b.jpg", "a.jpg"]);
        assert_eq!(new(&["ŻÓŁW 1", "żółw 2"], "Żółw", "kot"), ["kot 1", "kot 2"]);
        // What is taken away may leave a space at the end.
        assert_eq!(new(&["old plan", "plan"], "plan", ""), ["old", "! A name is needed"]);
        assert_eq!(new(&["a.txt"], "a", "b*"), ["! A name cannot contain \\ / : * ? \" < > |"]);
    }
    #[test]
    fn whole_names() {
        assert_eq!(new(&["x.jpg", "y.png", "z/"], "", "Rome ##"), ["Rome 01.jpg", "Rome 02.png", "Rome 03"]);
        assert_eq!(new(&["x.jpg", "y.jpg"], "", "Rome"), ["Rome (1).jpg", "Rome (2).jpg"]);
        assert_eq!(new(&["x.tar.gz", "y"], "", "2026 *"), ["2026 x.tar.gz", "2026 y"]);
        assert_eq!(new(&["x.jpg"], "", "Rome"), ["Rome.jpg"]);
        assert_eq!(new(&["x", " y"], "", "  "), ["x", " y"]);
    }
    #[test]
    fn nobody_shares_a_name() {
        assert_eq!(new(&["a1", "a2"], "", "*#"), ["a11", "a22"]);
        assert_eq!(new(&["ab.txt", "a.txt"], "b", ""), ["! Two would have this name", "a.txt"]);
        // Taking over a name that becomes free is no trouble.
        assert_eq!(new(&["1.txt", "2.txt"], "", "#"), ["1.txt", "2.txt"]);
        assert_eq!(new(&["2.txt", "1.txt"], "", "#"), ["1.txt", "2.txt"]);
        let o = old(&["a.txt", "c.txt"]);
        let n = names(&o, "a", "B", |_, n| n == "b.txt");
        assert_eq!((n[0].wrong, n[1].wrong), (Some("This name is taken"), None));
        // The same name in two folders is fine.
        let mut o = old(&["a.txt", "a.txt"]);
        o[1].dir = r"C:\y".into();
        assert!(names(&o, "a", "b", |_, _| false).iter().all(|n| n.name == "b.txt" && n.wrong.is_none()));
    }
}
