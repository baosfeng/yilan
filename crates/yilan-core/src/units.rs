//! 数值排版口径：字节 → 人类可读，比例 → 百分比。

const SHORT_UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
const FULL_UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

/// 字节 → 人类可读；`compact` 选紧凑单位（K/M/G）还是全称（KB/MB/GB）。
pub fn format_bytes(bytes: u64, compact: bool) -> String {
    let units = if compact { SHORT_UNITS } else { FULL_UNITS };
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < units.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value} {}", units[unit])
    } else if value >= 100.0 {
        format!("{value:.0} {}", units[unit])
    } else if value >= 10.0 {
        format!("{value:.1} {}", units[unit])
    } else {
        format!("{value:.2} {}", units[unit])
    }
}

/// 面板网络页用的短写法（十进制 K/M/G/T）。
pub fn format_bytes_short(bytes: u64) -> String {
    format_bytes(bytes, true)
}

pub fn format_percent(ratio: f32) -> String {
    format!("{:.0}%", (ratio * 100.0).round())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_short_units() {
        assert_eq!(format_bytes_short(0), "0 B");
        assert_eq!(format_bytes_short(999), "999 B");
        assert_eq!(format_bytes_short(1_200), "1.20 K");
        assert_eq!(format_bytes_short(12_500_000), "12.5 M");
        assert_eq!(format_bytes_short(120_000_000), "120 M");
    }

    #[test]
    fn bytes_full_units() {
        assert_eq!(format_bytes(1_200, false), "1.20 KB");
        assert_eq!(format_bytes(12_500_000, false), "12.5 MB");
        assert_eq!(format_bytes(1_200, true), "1.20 K");
    }

    #[test]
    fn percent_rounds() {
        assert_eq!(format_percent(0.456), "46%");
        assert_eq!(format_percent(1.0), "100%");
    }
}
