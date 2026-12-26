//! Finding names by what was typed: every word somewhere in the name, or a pattern like `*.rs`.

/// Small letters without their accents. Most characters give one, some two.
pub fn fold(c: char, mut out: impl FnMut(char)) {
    if c.is_ascii() {
        return out(c.to_ascii_lowercase());
    }
    for c in c.to_lowercase() {
        out(match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
            'ď' | 'đ' => 'd',
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
            'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
            'ł' | 'ĺ' | 'ļ' | 'ľ' => 'l',
            'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
            'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
            'ŕ' | 'ŗ' | 'ř' => 'r',
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
            'ţ' | 'ť' | 'ț' => 't',
            'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
            'ý' | 'ÿ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            // What `İ` leaves behind.
            '\u{307}' => continue,
            c => c,
        });
    }
}
fn folded(s: &str, out: &mut String) {
    out.clear();
    if s.is_ascii() {
        out.push_str(s);
        out.make_ascii_lowercase();
    } else {
        s.chars().for_each(|c| fold(c, |c| out.push(c)));
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Filter {
    All,
    Words(Vec<String>),
    /// `*` is anything, `?` one character.
    Glob(Vec<char>),
}

impl Filter {
    pub fn new(typed: &str) -> Filter {
        let mut s = String::new();
        folded(typed.trim(), &mut s);
        if s.is_empty() {
            Filter::All
        } else if s.contains(['*', '?']) {
            Filter::Glob(s.chars().collect())
        } else {
            Filter::Words(s.split_whitespace().map(Into::into).collect())
        }
    }
    /// `buf` is only there to be used again, name after name.
    pub fn matches(&self, name: &str, buf: &mut String) -> bool {
        match self {
            Filter::All => true,
            Filter::Words(w) => {
                folded(name, buf);
                w.iter().all(|w| buf.contains(w.as_str()))
            }
            Filter::Glob(g) => {
                folded(name, buf);
                glob(g, buf)
            }
        }
    }
}

/// Never tries more than length × length combinations, whatever the pattern.
fn glob(pat: &[char], name: &str) -> bool {
    let name: Vec<char> = name.chars().collect();
    let (mut p, mut n, mut star) = (0, 0, None);
    while n < name.len() {
        if p < pat.len() && pat[p] == '*' {
            star = Some((p, n));
            p += 1;
        } else if p < pat.len() && (pat[p] == '?' || pat[p] == name[n]) {
            p += 1;
            n += 1;
        } else if let Some((sp, sn)) = star {
            star = Some((sp, sn + 1));
            p = sp + 1;
            n = sn + 1;
        } else {
            return false;
        }
    }
    pat[p..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(f: &str, name: &str) -> bool {
        Filter::new(f).matches(name, &mut String::new())
    }
    #[test]
    fn every_word_somewhere() {
        assert!(m("rep 2026", "Annual Report 2026.pdf"));
        assert!(m("2026 rep", "Annual Report 2026.pdf"));
        assert!(!m("rep 2025", "Annual Report 2026.pdf"));
        assert!(m("", "anything") && m("   ", "anything"));
        assert!(m("cafe", "Café menu.txt") && m("CAFÉ", "cafe"));
        assert!(m("istanbul", "İstanbul.jpg"));
    }
    #[test]
    fn patterns() {
        assert!(m("*.rs", "main.rs") && !m("*.rs", "main.rs.bak"));
        assert!(m("img_????.jp*g", "IMG_0042.JPEG") && !m("img_????.jpg", "img_42.jpg"));
        assert!(m("*a*b*", "xxaxxbxx") && !m("*a*b*", "xxbxxaxx"));
        assert!(!m("*a*a*a*a*a*a*a*a*b", &"a".repeat(2000)));
    }
}
