//! Sizes, dates and counts in words.

/// Three figures are enough to compare two files.
pub fn size(b: u64) -> String {
    const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
    if b < 1000 {
        return format!("{b} B");
    }
    let (mut v, mut u) = (b as f64 / 1024.0, 0);
    while v >= 999.5 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    let digits = if v < 9.995 {
        2
    } else if v < 99.95 {
        1
    } else {
        0
    };
    format!("{v:.digits$} {}", UNITS[u])
}

/// 12345 → 12,345
pub fn count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A moment on the clock on the wall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct When {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Days since some day long ago; only differences mean something.
fn days(w: &When) -> i64 {
    let (y, m) = (w.year as i64 - (w.month <= 2) as i64, w.month as i64);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + w.day as i64 - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy
}

pub fn date(w: &When, now: &When) -> String {
    if w.month == 0 {
        return String::new();
    }
    let clock = format!("{:02}:{:02}", w.hour, w.minute);
    match days(now) - days(w) {
        0 => format!("Today {clock}"),
        1 => format!("Yesterday {clock}"),
        _ => format!("{} {} {} {clock}", w.day, MONTHS[(w.month as usize - 1) % 12], w.year),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(999), "999 B");
        assert_eq!(size(1000), "0.98 KB");
        assert_eq!(size(1536), "1.50 KB");
        assert_eq!(size(1023 * 1024), "1.00 MB");
        assert_eq!(size(15 * 1024 * 1024 + 300_000), "15.3 MB");
        assert_eq!(size(296 << 30), "296 GB");
        assert_eq!(size(u64::MAX), "16384 PB");
    }
    #[test]
    fn counts() {
        assert_eq!([0, 999, 1000, 1234567].map(count), ["0", "999", "1,000", "1,234,567"]);
    }
    #[test]
    fn dates() {
        let w = |year, month, day| When { year, month, day, hour: 9, minute: 5 };
        let now = w(2026, 3, 1);
        assert_eq!(date(&w(2026, 3, 1), &now), "Today 09:05");
        assert_eq!(date(&w(2026, 2, 28), &now), "Yesterday 09:05");
        assert_eq!(date(&w(2024, 2, 29), &w(2024, 3, 1)), "Yesterday 09:05");
        assert_eq!(date(&w(2025, 12, 31), &w(2026, 1, 1)), "Yesterday 09:05");
        assert_eq!(date(&w(2026, 2, 27), &now), "27 Feb 2026 09:05");
        assert_eq!(date(&w(2026, 3, 2), &now), "2 Mar 2026 09:05");
        assert_eq!(date(&When::default(), &now), "");
    }
}
