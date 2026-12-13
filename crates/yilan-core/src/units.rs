//! 数值排版口径：字节 → 人类可读，比例 → 百分比。

/// 十进制单位（K/M/G/T），与面板网络页的短写法一致。
pub fn format_bytes_short(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value} {}", UNITS[unit])
    } else if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else if value >= 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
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
    fn percent_rounds() {
        assert_eq!(format_percent(0.456), "46%");
        assert_eq!(format_percent(1.0), "100%");
    }
}
