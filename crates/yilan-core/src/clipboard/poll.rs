//! 轮询档位：空闲时间 + 是否本 App 前台 → 毫秒间隔。
//!
//! 口径：空闲 <30s 且本 App 前台 0.5s；<300s 2s；其余 5s。
//! 活跃度取不到（None / NaN / 负数）归一为 0，不落 5s 免漏采。

use super::model::CaptureMode;

/// 按需模式巡检间隔：只检查暂停 / 设置，不读剪贴板。
pub const ON_DEMAND_TICK_MS: u64 = 1_000;

pub fn poll_interval_ms(idle_seconds: Option<f64>, app_frontmost: bool) -> u64 {
    let idle = idle_seconds
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(0.0);
    if idle < 30.0 && app_frontmost {
        500
    } else if idle < 300.0 {
        2_000
    } else {
        5_000
    }
}

/// 该采集模式是否由后台线程按 change_count 轮询采集。
/// 非法 / 未知值按 `CaptureMode::parse` 归一为 polling（保持既有默认行为）。
pub fn should_poll_capture(capture_mode: &str) -> bool {
    matches!(CaptureMode::parse(capture_mode), CaptureMode::Polling)
}

/// 后台采集线程本轮结束后的等待间隔：polling 沿用空闲档位（下限 250ms），on_demand 低频巡检。
pub fn capture_tick_ms(capture_mode: &str, idle_seconds: Option<f64>, app_frontmost: bool) -> u64 {
    if should_poll_capture(capture_mode) {
        poll_interval_ms(idle_seconds, app_frontmost).max(250)
    } else {
        ON_DEMAND_TICK_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polling_tiers_match_spec() {
        assert_eq!(poll_interval_ms(Some(2.0), true), 500);
        assert_eq!(poll_interval_ms(Some(29.9), true), 500);
        assert_eq!(poll_interval_ms(Some(2.0), false), 2_000);
        assert_eq!(poll_interval_ms(Some(29.9), false), 2_000);
        assert_eq!(poll_interval_ms(Some(30.0), true), 2_000);
        assert_eq!(poll_interval_ms(Some(299.0), false), 2_000);
        assert_eq!(poll_interval_ms(Some(300.0), true), 5_000);
    }

    #[test]
    fn missing_activity_never_falls_to_five_seconds() {
        assert_eq!(poll_interval_ms(None, true), 500);
        assert_eq!(poll_interval_ms(None, false), 2_000);
        assert_eq!(poll_interval_ms(Some(f64::NAN), false), 2_000);
        assert_eq!(poll_interval_ms(Some(-9.0), true), 500);
    }

    #[test]
    fn capture_mode_decides_polling_or_on_demand_tick() {
        assert!(should_poll_capture("polling"));
        assert!(!should_poll_capture("on_demand"));
        assert!(!should_poll_capture(" on_demand "));
        assert!(should_poll_capture("unknown"), "未知值按默认 polling");
        assert!(should_poll_capture(""), "空值按默认 polling");
    }

    #[test]
    fn on_demand_tick_is_low_frequency_and_polling_keeps_existing_tiers() {
        assert_eq!(ON_DEMAND_TICK_MS, 1_000);
        assert_eq!(capture_tick_ms("polling", Some(2.0), true), 500);
        assert_eq!(capture_tick_ms("polling", None, false), 2_000);
        assert_eq!(capture_tick_ms("on_demand", Some(2.0), true), 1_000);
        assert_eq!(capture_tick_ms("on_demand", None, false), 1_000);
        assert_eq!(capture_tick_ms("unknown", Some(2.0), true), 500);
    }
}
