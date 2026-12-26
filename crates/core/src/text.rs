//! The beginning of a file as text, if it is text.

/// `None` for anything that is not meant to be read by people.
pub fn decode(b: &[u8]) -> Option<String> {
    let wide = |b: &[u8], f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| f(*c)).collect::<Vec<_>>());
    let s = match b {
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        b if b.contains(&0) => return None,
        b => match std::str::from_utf8(b) {
            Ok(s) => s.into(),
            // Only cut off in the middle of a letter.
            Err(e) if e.error_len().is_none() => std::str::from_utf8(&b[..e.valid_up_to()]).ok()?.into(),
            // An old encoding. The letters of western Europe are right this way, and all the others are not lost.
            Err(_) => b.iter().map(|c| *c as char).collect(),
        },
    };
    let odd = s.chars().take(4000).filter(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{c}' | '\u{1b}')).count();
    (odd * 50 <= s.chars().take(4000).count()).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_and_not() {
        assert_eq!(decode(b"hello\n").as_deref(), Some("hello\n"));
        assert_eq!(decode("zażółć".as_bytes()).as_deref(), Some("zażółć"));
        assert_eq!(decode(&"zażółć".as_bytes()[..9]).as_deref(), Some("zażół"));
        assert_eq!(decode(b"\xff\xfeh\0i\0").as_deref(), Some("hi"));
        assert_eq!(decode(b"caf\xe9 au lait").as_deref(), Some("café au lait"));
        assert_eq!(decode(b"\x7fELF\x02\x01\x01\0\0"), None);
        assert_eq!(decode(&[1, 2, 3, 4, 5, 6]), None);
        assert_eq!(decode(b"").as_deref(), Some(""));
    }
}
