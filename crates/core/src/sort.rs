//! Putting a list in order. Names get a key once, so that comparing two of them is comparing bytes:
//! a folder with 100 000 files has to be sorted before anybody notices.
use crate::filter::fold;
use crate::Entry;
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum By {
    #[default]
    Name,
    Modified,
    Kind,
    Size,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Order {
    pub by: By,
    pub desc: bool,
}

/// Bytes that compare the way people read: case and accents do not count, and `2` comes before `10`.
pub fn key(name: &str, out: &mut Vec<u8>) {
    let mut it = name.chars().peekable();
    while let Some(c) = it.next() {
        if c.is_ascii_digit() {
            let mut c = c;
            // Zeros in front say nothing about the size of a number.
            while c == '0' && it.peek().is_some_and(|n| n.is_ascii_digit()) {
                c = it.next().unwrap();
            }
            out.push(b'0');
            let at = out.len();
            out.push(1);
            out.push(c as u8);
            while let Some(n) = it.next_if(|n| n.is_ascii_digit()) {
                out[at] = out[at].saturating_add(1);
                out.push(n as u8);
            }
        } else if c.is_ascii() {
            out.push(c.to_ascii_lowercase() as u8);
        } else {
            fold(c, |c| out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()));
        }
    }
}

struct Row {
    file: bool,
    /// The first eight bytes of the key settle most comparisons without looking anywhere else.
    head: u64,
    from: u32,
    to: u32,
    i: u32,
}

/// The places of `entries` in order: folders first, whichever way the rest goes.
pub fn sorted(entries: &[Entry], which: impl Iterator<Item = u32>, order: Order) -> Vec<u32> {
    let mut keys = Vec::with_capacity(entries.len() * 20);
    let mut rows: Vec<Row> = which
        .map(|i| {
            let e = &entries[i as usize];
            let from = keys.len();
            key(&e.name, &mut keys);
            let mut head = [0u8; 8];
            let n = (keys.len() - from).min(8);
            head[..n].copy_from_slice(&keys[from..from + n]);
            Row { file: !e.is_dir(), head: u64::from_be_bytes(head), from: from as u32, to: keys.len() as u32, i }
        })
        .collect();
    let name = |a: &Row, b: &Row| {
        a.head
            .cmp(&b.head)
            .then_with(|| keys[a.from as usize..a.to as usize].cmp(&keys[b.from as usize..b.to as usize]))
            .then_with(|| entries[a.i as usize].name.cmp(&entries[b.i as usize].name))
            .then(a.i.cmp(&b.i))
    };
    let e = |r: &Row| &entries[r.i as usize];
    let way = |o: Ordering| if order.desc { o.reverse() } else { o };
    match order.by {
        By::Name => rows.sort_unstable_by(|a, b| a.file.cmp(&b.file).then_with(|| way(name(a, b)))),
        By::Modified => rows.sort_unstable_by(|a, b| a.file.cmp(&b.file).then_with(|| way(e(a).modified.cmp(&e(b).modified))).then_with(|| name(a, b))),
        By::Size => rows.sort_unstable_by(|a, b| a.file.cmp(&b.file).then_with(|| way(e(a).size.cmp(&e(b).size))).then_with(|| name(a, b))),
        By::Kind => {
            let kinds: Vec<String> = entries.iter().map(|e| e.ext().to_lowercase()).collect();
            rows.sort_unstable_by(|a, b| a.file.cmp(&b.file).then_with(|| way(kinds[a.i as usize].cmp(&kinds[b.i as usize]))).then_with(|| name(a, b)))
        }
    }
    rows.into_iter().map(|r| r.i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::DIRECTORY;
    fn list(v: &[(&str, u64, i64, bool)]) -> Vec<Entry> {
        v.iter()
            .map(|(n, size, modified, d)| Entry { name: (*n).into(), rel: None, size: *size, modified: *modified, attrs: if *d { DIRECTORY } else { 0 } })
            .collect()
    }
    fn names(e: &[Entry], by: By, desc: bool) -> Vec<&str> {
        sorted(e, 0..e.len() as u32, Order { by, desc }).into_iter().map(|i| &*e[i as usize].name).collect()
    }
    #[test]
    fn numbers_count_as_numbers() {
        let e = list(&[("file10", 0, 0, false), ("file2", 0, 0, false), ("File1", 0, 0, false), ("file02", 0, 0, false), ("file", 0, 0, false)]);
        assert_eq!(names(&e, By::Name, false), ["file", "File1", "file02", "file2", "file10"]);
        // More digits than fit in any integer.
        let e = list(&[("99999999999999999999999999", 0, 0, false), ("100000000000000000000000000", 0, 0, false)]);
        assert_eq!(names(&e, By::Name, false)[0], "99999999999999999999999999");
    }
    #[test]
    fn accents_stay_with_their_letter() {
        let e = list(&[("zebra", 0, 0, false), ("école", 0, 0, false), ("Eel", 0, 0, false), ("żaba", 0, 0, false), ("apple", 0, 0, false)]);
        assert_eq!(names(&e, By::Name, false), ["apple", "école", "Eel", "żaba", "zebra"]);
    }
    #[test]
    fn folders_come_first_both_ways() {
        let e = list(&[("a.txt", 5, 1, false), ("z", 0, 9, true), ("b.md", 7, 3, false), ("y", 0, 2, true)]);
        assert_eq!(names(&e, By::Name, true), ["z", "y", "b.md", "a.txt"]);
        assert_eq!(names(&e, By::Size, true), ["y", "z", "b.md", "a.txt"]);
        assert_eq!(names(&e, By::Modified, false), ["y", "z", "a.txt", "b.md"]);
        assert_eq!(names(&e, By::Kind, false), ["y", "z", "b.md", "a.txt"]);
    }
    #[test]
    fn only_what_was_asked_for() {
        let e = list(&[("c", 0, 0, false), ("b", 0, 0, false), ("a", 0, 0, false)]);
        assert_eq!(sorted(&e, [0, 2].into_iter(), Order::default()), [2, 0]);
        assert!(sorted(&[], 0..0, Order::default()).is_empty());
    }
}
