//! 轮询档位：空闲时间 + 是否本 App 前台 → 毫秒间隔。
//!
//! 口径：空闲 <30s 且本 App 前台 0.5s；<300s 2s；其余 5s。
//! 活跃度取不到（None / NaN / 负数）归一为 0，不落 5s 免漏采。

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
}
