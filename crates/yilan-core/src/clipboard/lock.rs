//! 口令锁屏（M16.4 · G9 阶段 A）纯状态机：超时夹紧 / 口令校验规则 / 错误退避。
//!
//! 不读写文件、不知道设置从哪来；桌面层把设置、时钟、PasscodeStore 注入进来。

/// 默认空闲超时（秒）。
pub const LOCK_TIMEOUT_DEFAULT_SECS: i64 = 300;
pub const LOCK_TIMEOUT_MIN_SECS: i64 = 30;
pub const LOCK_TIMEOUT_MAX_SECS: i64 = 3600;
/// 口令长度（Unicode 标量计数，不 trim）。
pub const PASSCODE_MIN_CHARS: usize = 4;
pub const PASSCODE_MAX_CHARS: usize = 128;
/// 前 3 次失败不等待；第 4 次起指数退避，上限 60 秒。
pub const FREE_ATTEMPTS: u32 = 3;
pub const BACKOFF_CAP_SECS: u64 = 60;

/// 超时设置夹紧到 30..=3600 秒。
pub fn clamp_timeout(secs: i64) -> i64 {
    secs.clamp(LOCK_TIMEOUT_MIN_SECS, LOCK_TIMEOUT_MAX_SECS)
}

/// 口令合法性：合法返回 None，否则给中文原因。
pub fn passcode_problem(passcode: &str) -> Option<&'static str> {
    let count = passcode.chars().count();
    if count < PASSCODE_MIN_CHARS {
        Some("口令至少 4 个字符")
    } else if count > PASSCODE_MAX_CHARS {
        Some("口令最长 128 个字符")
    } else {
        None
    }
}

/// 第 `failures` 次失败后的退避秒数：前 3 次 0；4→1、5→2、6→4 … 10→60（封顶）。
pub fn backoff_secs(failures: u32) -> u64 {
    if failures <= FREE_ATTEMPTS {
        return 0;
    }
    let exponent = (failures - FREE_ATTEMPTS - 1).min(6);
    (1u64 << exponent).min(BACKOFF_CAP_SECS)
}

/// 未锁且开启且已设口令时，空闲达到超时就应该自动锁。
pub fn should_auto_lock(
    locked: bool,
    enabled: bool,
    has_passcode: bool,
    last_activity: f64,
    now: f64,
    timeout_secs: i64,
) -> bool {
    if locked || !enabled || !has_passcode {
        return false;
    }
    now - last_activity >= clamp_timeout(timeout_secs) as f64
}

/// 错误口令退避闸门：运行时状态（不持久化，重启清零）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LockGate {
    failures: u32,
    blocked_until: f64,
}

impl LockGate {
    pub fn failures(&self) -> u32 {
        self.failures
    }

    /// 剩余等待秒数（向上取整，最小 0）。
    pub fn retry_after(&self, now: f64) -> u64 {
        let remaining = self.blocked_until - now;
        if remaining <= 0.0 {
            0
        } else {
            remaining.ceil() as u64
        }
    }

    pub fn is_blocked(&self, now: f64) -> bool {
        self.retry_after(now) > 0
    }

    /// 记一次失败，返回本次需要等待的秒数（0 = 可立即再试）。
    pub fn on_failure(&mut self, now: f64) -> u64 {
        self.failures = self.failures.saturating_add(1);
        let delay = backoff_secs(self.failures);
        self.blocked_until = if delay > 0 { now + delay as f64 } else { 0.0 };
        delay
    }

    /// 验证成功后清零。
    pub fn on_success(&mut self) {
        self.failures = 0;
        self.blocked_until = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_is_clamped() {
        assert_eq!(clamp_timeout(299), 299);
        assert_eq!(clamp_timeout(10), 30);
        assert_eq!(clamp_timeout(99_999), 3600);
        assert_eq!(LOCK_TIMEOUT_DEFAULT_SECS, 300);
    }

    #[test]
    fn passcode_length_rules() {
        assert!(passcode_problem("abc").is_some());
        assert!(passcode_problem("abcd").is_none());
        assert!(passcode_problem("   ").is_some());
        assert!(passcode_problem(&"a".repeat(128)).is_none());
        assert!(passcode_problem(&"a".repeat(129)).is_some());
        assert!(passcode_problem("口令口令").is_none());
    }

    #[test]
    fn backoff_grows_and_caps() {
        assert_eq!(backoff_secs(1), 0);
        assert_eq!(backoff_secs(3), 0);
        assert_eq!(backoff_secs(4), 1);
        assert_eq!(backoff_secs(5), 2);
        assert_eq!(backoff_secs(6), 4);
        assert_eq!(backoff_secs(9), 32);
        assert_eq!(backoff_secs(10), 60);
        assert_eq!(backoff_secs(50), 60);
    }

    #[test]
    fn gate_blocks_then_resets_on_success() {
        let mut gate = LockGate::default();
        for _ in 0..3 {
            assert_eq!(gate.on_failure(100.0), 0);
        }
        assert!(!gate.is_blocked(100.0));
        assert_eq!(gate.on_failure(100.0), 1);
        assert!(gate.is_blocked(100.0));
        assert_eq!(gate.retry_after(100.2), 1);
        assert_eq!(gate.retry_after(101.0), 0);
        assert!(!gate.is_blocked(101.0));
        gate.on_success();
        assert_eq!(gate.failures(), 0);
        assert_eq!(gate.on_failure(200.0), 0);
    }

    #[test]
    fn auto_lock_boundary() {
        assert!(!should_auto_lock(false, true, true, 1_000.0, 1_299.9, 300));
        assert!(should_auto_lock(false, true, true, 1_000.0, 1_300.0, 300));
        assert!(!should_auto_lock(true, true, true, 1_000.0, 9_999.0, 300));
        assert!(!should_auto_lock(false, false, true, 1_000.0, 9_999.0, 300));
        assert!(!should_auto_lock(false, true, false, 1_000.0, 9_999.0, 300));
        // 超时设置越界夹紧后再比较。
        assert!(!should_auto_lock(false, true, true, 1_000.0, 1_029.0, 1));
        assert!(should_auto_lock(false, true, true, 1_000.0, 1_030.0, 1));
    }
}
