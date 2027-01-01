use std::path::Path;

use jiff::Timestamp;
use jiff::tz::TimeZone;

/// 1536 → "1.5 KB".
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit_index = 0;
    while value >= 1024.0 && unit_index < UNITS.len() - 1 {
        value /= 1024.0;
        unit_index += 1;
    }
    if unit_index == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit_index])
    }
}

/// 12843 → "12,843".
pub fn count(number: u64) -> String {
    let digits = number.to_string();
    let mut formatted = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        let remaining_digits = digits.len() - index;
        if index > 0 && remaining_digits.is_multiple_of(3) {
            formatted.push(',');
        }
        formatted.push(digit);
    }
    formatted
}

/// "1 file skipped", "12 files skipped".
pub fn plural(number: usize, singular: &str, plural: &str) -> String {
    match number {
        1 => format!("1 {singular}"),
        _ => format!("{} {plural}", count(number as u64)),
    }
}

/// "2026-11-21 · 18:30", in the time zone of the system.
pub fn date(time: Timestamp) -> String {
    date_in(time, TimeZone::system())
}

fn date_in(time: Timestamp, time_zone: TimeZone) -> String {
    time.to_zoned_datetime(time_zone)
        .strftime("%Y-%m-%d · %H:%M")
        .to_string()
}

/// Returns the folder name and its parent path: `D:\Proyectos` → ("Proyectos", "D:\"). Accepts
/// both `\` and `/` on any system.
pub fn split_path(path: &Path) -> (String, String) {
    const SEPARATORS: [char; 2] = ['\\', '/'];

    let full = path.display().to_string();
    let trimmed = full.trim_end_matches(SEPARATORS);
    match trimmed.rfind(SEPARATORS) {
        Some(last_separator) => {
            let (parent, name) = trimmed.split_at(last_separator + 1);
            let parent_without_separator = parent.trim_end_matches(SEPARATORS);
            let is_root =
                parent_without_separator.is_empty() || parent_without_separator.ends_with(':');
            let parent = if is_root {
                parent
            } else {
                parent_without_separator
            };
            (name.to_owned(), parent.to_owned())
        }
        None => (full, String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(1023), "1023 B");
        assert_eq!(size(1536), "1.5 KB");
        assert_eq!(size(3_512_000_000), "3.3 GB");
    }

    #[test]
    fn counts() {
        assert_eq!(count(0), "0");
        assert_eq!(count(999), "999");
        assert_eq!(count(12_843), "12,843");
        assert_eq!(count(1_000_000), "1,000,000");
    }

    #[test]
    fn plurals() {
        assert_eq!(plural(1, "file", "files"), "1 file");
        assert_eq!(plural(1200, "file", "files"), "1,200 files");
    }

    #[test]
    fn dates() {
        let time: Timestamp = "2026-11-21T18:30:59Z".parse().unwrap();
        assert_eq!(date_in(time, TimeZone::UTC), "2026-11-21 · 18:30");
    }

    #[test]
    fn paths() {
        let split = |path: &str| split_path(Path::new(path));
        assert_eq!(split(r"D:\Proyectos"), ("Proyectos".into(), r"D:\".into()));
        assert_eq!(
            split(r"C:\Users\Ana\Documentos\"),
            ("Documentos".into(), r"C:\Users\Ana".into())
        );
        assert_eq!(split("/home/ana"), ("ana".into(), "/home".into()));
        assert_eq!(split("/home"), ("home".into(), "/".into()));
        assert_eq!(split("D:"), ("D:".into(), String::new()));
    }
}
