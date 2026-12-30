//! Number formatting in Task Manager's style.

/// Bytes as kilobytes with thousands separators: "123,456 K".
pub fn kb(bytes: u64) -> String {
    format!("{} K", thousands(bytes / 1024))
}

pub fn thousands(n: u64) -> String {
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

/// A rate: "0 B/s", "12.3 KB/s", "4.5 MB/s".
pub fn rate(bytes_per_sec: u64) -> String {
    format!("{}/s", size(bytes_per_sec))
}

/// A size in the largest fitting unit: "512 B", "1.5 GB".
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u + 1 < UNITS.len() {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

/// Up time as days:hours:minutes:seconds, like Windows 7: "3:04:25:07".
pub fn uptime(secs: u64) -> String {
    let (d, h, m, s) = (secs / 86_400, secs / 3600 % 24, secs / 60 % 60, secs % 60);
    format!("{d}:{h:02}:{m:02}:{s:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(1234567), "1,234,567");
        assert_eq!(kb(2048 * 1000), "2,000 K");
        assert_eq!(rate(0), "0 B/s");
        assert_eq!(rate(1536), "1.5 KB/s");
        assert_eq!(size(3 * 1024 * 1024 * 1024), "3.0 GB");
        assert_eq!(uptime(3 * 86_400 + 4 * 3600 + 25 * 60 + 7), "3:04:25:07");
    }
}
