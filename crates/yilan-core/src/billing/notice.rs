//! 通知与卡片文案格式化（纯函数，无 I/O）。
//!
//! 文案按契约冻结：
//! - 标题 `Claude · 5 小时额度已用尽` / `…额度偏低` / `…额度已恢复` / `…额度回升`；
//! - 正文 `剩余 0.4%，11/15 20:00 重置` / `已恢复至 100%，下次重置 11/20 08:00` /
//!   `剩余 3.2% → 18.6%（+15.4 个百分点）`。

use time::{OffsetDateTime, UtcOffset};

/// 用尽标题后缀。
pub const SUFFIX_EXHAUSTED: &str = "已用尽";
/// 偏低标题后缀。
pub const SUFFIX_LOW: &str = "偏低";
/// 恢复标题后缀。
pub const SUFFIX_RECOVERED: &str = "已恢复";
/// 回升标题后缀。
pub const SUFFIX_RECOVERY: &str = "回升";

/// 百分比文案：最多 2 位小数并去尾零（`49.058667 → "49.06"`、`0.40 → "0.4"`）。
///
/// 非有限值不当数字展示，统一给「—」（不可得）。
pub fn percent_text(percent: f64) -> String {
    if !percent.is_finite() {
        return "—".to_string();
    }
    let rounded = (percent * 100.0).round() / 100.0;
    let mut text = format!("{rounded:.2}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    if text == "-0" {
        return "0".to_string();
    }
    text
}

/// 时刻文案 `11/15 20:00`（按 `utc_offset_secs` 换算到本地显示时区）。
pub fn clock_text(ms: i64, utc_offset_secs: i32) -> Option<String> {
    let offset = UtcOffset::from_whole_seconds(utc_offset_secs).ok()?;
    let instant = OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()?;
    let local = instant.to_offset(offset);
    Some(format!(
        "{:02}/{:02} {:02}:{:02}",
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute()
    ))
}

/// 通知标题：`{provider} · {window}额度{suffix}`。
pub fn event_title(provider: &str, window_title: &str, suffix: &str) -> String {
    format!("{provider} · {window_title}额度{suffix}")
}

/// 用尽 / 偏低的正文：`剩余 0.4%，11/15 20:00 重置`（无重置时刻时只写剩余）。
pub fn body_remaining(
    remaining_percent: f64,
    resets_at_ms: Option<i64>,
    utc_offset_secs: i32,
) -> String {
    let pct = percent_text(remaining_percent);
    match resets_at_ms.and_then(|ms| clock_text(ms, utc_offset_secs)) {
        Some(clock) => format!("剩余 {pct}%，{clock} 重置"),
        None => format!("剩余 {pct}%"),
    }
}

/// 恢复正文：`已恢复至 100%，下次重置 11/20 08:00`。
pub fn body_recovered(
    remaining_percent: f64,
    resets_at_ms: Option<i64>,
    utc_offset_secs: i32,
) -> String {
    let pct = percent_text(remaining_percent);
    match resets_at_ms.and_then(|ms| clock_text(ms, utc_offset_secs)) {
        Some(clock) => format!("已恢复至 {pct}%，下次重置 {clock}"),
        None => format!("已恢复至 {pct}%"),
    }
}

/// 回升正文：`剩余 3.2% → 18.6%（+15.4 个百分点）`。
pub fn body_recovery(from_percent: f64, to_percent: f64) -> String {
    let delta = (to_percent - from_percent).max(0.0);
    format!(
        "剩余 {}% → {}%（+{} 个百分点）",
        percent_text(from_percent),
        percent_text(to_percent),
        percent_text(delta)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_text_trims_trailing_zeros() {
        assert_eq!(percent_text(0.4), "0.4");
        assert_eq!(percent_text(3.74), "3.74");
        assert_eq!(percent_text(49.058_667), "49.06");
        assert_eq!(percent_text(100.0), "100");
        assert_eq!(percent_text(0.0), "0");
        assert_eq!(percent_text(-0.0), "0");
        assert_eq!(percent_text(f64::NAN), "—");
    }

    #[test]
    fn clock_text_uses_given_offset() {
        // 2025-11-15T20:00:00Z
        let ms = 1_763_236_800_000;
        assert_eq!(clock_text(ms, 0).as_deref(), Some("11/15 20:00"));
        assert_eq!(clock_text(ms, 8 * 3_600).as_deref(), Some("11/16 04:00"));
    }

    #[test]
    fn event_title_follows_frozen_copy() {
        assert_eq!(
            event_title("Claude", "5 小时", SUFFIX_EXHAUSTED),
            "Claude · 5 小时额度已用尽"
        );
        assert_eq!(
            event_title("Ollama", "每周", SUFFIX_LOW),
            "Ollama · 每周额度偏低"
        );
    }

    #[test]
    fn body_variants() {
        let ms = 1_763_236_800_000;
        assert_eq!(
            body_remaining(0.4, Some(ms), 0),
            "剩余 0.4%，11/15 20:00 重置"
        );
        assert_eq!(body_remaining(0.4, None, 0), "剩余 0.4%");
        assert_eq!(
            body_recovered(100.0, Some(ms), 0),
            "已恢复至 100%，下次重置 11/15 20:00"
        );
        assert_eq!(body_recovered(60.0, None, 0), "已恢复至 60%");
        assert_eq!(
            body_recovery(3.2, 18.6),
            "剩余 3.2% → 18.6%（+15.4 个百分点）"
        );
    }
}
