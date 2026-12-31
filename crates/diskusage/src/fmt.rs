//! Number and date formatting.

pub fn thousands(n: u64) -> String {
    shell_core::fsinfo::thousands(n)
}

/// A size in the largest fitting unit: "512 B", "1.5 GB".
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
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

/// "12.3%"; "<0.1%" for tiny shares that aren't zero.
pub fn percent(part: u64, whole: u64) -> String {
    if whole == 0 {
        return "—".into();
    }
    let p = part as f64 / whole as f64 * 100.0;
    if part > 0 && p < 0.1 {
        "<0.1%".into()
    } else {
        format!("{p:.1}%")
    }
}

/// "12/29/2026 8:05 PM" in local time, like Explorer; empty when unknown.
pub fn date(unix_secs: i64) -> String {
    if unix_secs <= 0 {
        return String::new();
    }
    chrono::DateTime::from_timestamp(unix_secs, 0)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%-m/%-d/%Y %-I:%M %p")
                .to_string()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(size(512), "512 B");
        assert_eq!(size(3 * 1024 * 1024 * 1024), "3.0 GB");
        assert_eq!(percent(1, 4), "25.0%");
        assert_eq!(percent(1, 100_000), "<0.1%");
        assert_eq!(percent(0, 0), "—");
        assert_eq!(date(0), "");
        assert!(date(1_798_675_200).contains("2026") || date(1_798_675_200).contains("2027"));
    }
}
