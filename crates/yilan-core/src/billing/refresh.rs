//! 刷新节流、429 全局退避与屏幕活动暂停（纯逻辑）。

/// 有效刷新间隔的下限（秒）。
pub const MIN_INTERVAL_SECS: i64 = 60;
/// 429 缺 `Retry-After` 时的默认退避（秒）。
pub const DEFAULT_RETRY_AFTER_SECS: i64 = 60;
/// 暂停态自检间隔（秒）：系统通知会丢，只靠事件会永久卡在暂停态。
pub const SELF_CHECK_SECS: i64 = 30;

/// 每家的建议刷新间隔（契约表最后一列）：Ollama / Open Design 60s，其余 300s。
pub fn suggested_interval_secs(kind: &str) -> i64 {
    match kind {
        "ollama" | "open-design" => 60,
        _ => 300,
    }
}

/// 有效间隔 = `max(60, interval)`。
pub fn effective_interval_secs(interval_secs: i64) -> i64 {
    interval_secs.max(MIN_INTERVAL_SECS)
}

/// 是否到点刷新：从未刷新过 → true；`force` 由调用方绕过本函数。
pub fn is_due(now_ms: i64, last_ms: Option<i64>, interval_secs: i64) -> bool {
    let Some(last) = last_ms else {
        return true;
    };
    now_ms - last >= effective_interval_secs(interval_secs) * 1_000
}

/// 解析 `Retry-After` 头（只支持秒数；缺失 / 非法 / 非正 → 60s）。
pub fn retry_after_secs(raw: Option<&str>) -> i64 {
    raw.and_then(|value| value.trim().parse::<i64>().ok())
        .filter(|secs| *secs > 0)
        .unwrap_or(DEFAULT_RETRY_AFTER_SECS)
}

/// 429 全局退避：取所有失败里最大的 `Retry-After`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlobalBackoff {
    until_ms: Option<i64>,
}

impl GlobalBackoff {
    /// 记录一次 429，退避截止 = `max(现有截止, now + retry_after)`；返回截止时刻。
    pub fn absorb(&mut self, now_ms: i64, retry_after_secs: i64) -> i64 {
        let until = now_ms + retry_after_secs.max(1) * 1_000;
        let next = self.until_ms.map_or(until, |current| current.max(until));
        self.until_ms = Some(next);
        next
    }

    /// 当前退避截止（已过期返回 `None`）。
    pub fn blocked_until(&self, now_ms: i64) -> Option<i64> {
        self.until_ms.filter(|until| *until > now_ms)
    }

    /// 是否仍在退避期内。
    pub fn is_blocked(&self, now_ms: i64) -> bool {
        self.blocked_until(now_ms).is_some()
    }

    /// 清空退避（供测试 / 显式重置）。
    pub fn clear(&mut self) {
        self.until_ms = None;
    }
}

/// 锁屏 / 休眠暂停状态：变化去重 + 30 秒自检。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenActivity {
    paused: bool,
    last_check_ms: i64,
}

impl ScreenActivity {
    pub fn new() -> Self {
        Self::default()
    }

    /// 当前是否暂停。
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// 应用一次观测（未锁屏 且 主显示器未休眠 = 运行中）；状态变化返回 `true`。
    pub fn apply(&mut self, now_ms: i64, locked: bool, display_asleep: bool) -> bool {
        let paused = locked || display_asleep;
        self.last_check_ms = now_ms;
        if self.paused == paused {
            return false;
        }
        self.paused = paused;
        true
    }

    /// 是否该做 30 秒自检（通知会丢，靠它兜底）。
    pub fn self_check_due(&self, now_ms: i64) -> bool {
        now_ms - self.last_check_ms >= SELF_CHECK_SECS * 1_000
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_763_236_800_000;

    #[test]
    fn intervals_follow_contract_table() {
        assert_eq!(suggested_interval_secs("claude"), 300);
        assert_eq!(suggested_interval_secs("ollama"), 60);
        assert_eq!(suggested_interval_secs("open-design"), 60);
        assert_eq!(effective_interval_secs(10), MIN_INTERVAL_SECS);
        assert_eq!(effective_interval_secs(600), 600);
    }

    #[test]
    fn due_respects_interval_floor() {
        assert!(is_due(NOW, None, 300));
        assert!(!is_due(NOW, Some(NOW - 59_000), 300), "间隔不足 60s 不刷新");
        assert!(!is_due(NOW, Some(NOW - 20_000), 10), "10s 被抬到 60s");
        assert!(is_due(NOW, Some(NOW - 60_000), 10));
        assert!(is_due(NOW, Some(NOW - 300_000), 300));
    }

    #[test]
    fn retry_after_parsing() {
        assert_eq!(retry_after_secs(Some("120")), 120);
        assert_eq!(retry_after_secs(Some(" 45 ")), 45);
        assert_eq!(retry_after_secs(None), DEFAULT_RETRY_AFTER_SECS);
        assert_eq!(retry_after_secs(Some("nope")), DEFAULT_RETRY_AFTER_SECS);
        assert_eq!(retry_after_secs(Some("0")), DEFAULT_RETRY_AFTER_SECS);
    }

    #[test]
    fn backoff_keeps_largest_deadline() {
        let mut backoff = GlobalBackoff::default();
        assert!(!backoff.is_blocked(NOW));
        let first = backoff.absorb(NOW, 30);
        assert_eq!(first, NOW + 30_000);
        // 更长的 Retry-After 胜出
        let second = backoff.absorb(NOW + 1_000, 120);
        assert_eq!(second, NOW + 121_000);
        // 更短的不会缩短已有退避
        assert_eq!(backoff.absorb(NOW + 2_000, 5), NOW + 121_000);
        assert!(backoff.is_blocked(NOW + 60_000));
        assert_eq!(backoff.blocked_until(NOW + 60_000), Some(NOW + 121_000));
        assert!(!backoff.is_blocked(NOW + 200_000));
        assert_eq!(backoff.blocked_until(NOW + 200_000), None);
    }

    #[test]
    fn screen_activity_dedupes_changes() {
        let mut activity = ScreenActivity::new();
        assert!(!activity.apply(NOW, false, false), "运行中不算变化");
        assert!(activity.apply(NOW + 1_000, true, false), "锁屏进入暂停");
        assert!(activity.is_paused());
        assert!(!activity.apply(NOW + 2_000, true, true), "仍在暂停，不重复");
        assert!(activity.apply(NOW + 3_000, false, false), "解锁恢复");
        assert!(!activity.is_paused());
    }

    #[test]
    fn self_check_every_30s() {
        let mut activity = ScreenActivity::new();
        activity.apply(NOW, false, false);
        assert!(!activity.self_check_due(NOW + 29_000));
        assert!(activity.self_check_due(NOW + 30_000));
    }
}
