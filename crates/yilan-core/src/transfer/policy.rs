//! 放行策略：三条 OR（已配对 / 免配对窗口 / 体积阈值），都不命中才要 PIN。
//!
//! 契约 §2.7 冻结：放行**不签发** `pairingKey`（免确认 ≠ 长期配对）；默认全关
//!（`autoAccept.enabled=false`、`sizeThresholdMB=0`），即默认必须确认。

use serde::{Deserialize, Serialize};

/// 免配对窗口可选的分钟数（5 / 10 / 30），默认 10。
pub const AUTO_WINDOW_MINUTES: [u32; 3] = [5, 10, 30];
pub const DEFAULT_AUTO_WINDOW_MINUTES: u32 = 10;
/// 体积阈值默认 0（= 关闭）。
pub const DEFAULT_SIZE_THRESHOLD_MB: u32 = 0;
/// 1 MB 按 1024² 计（仅用于阈值比较，不对展示口径负责）。
pub const MB: u64 = 1024 * 1024;

/// 命中了哪条放行理由；全不命中即 `RequiresPin`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AcceptReason {
    Paired,
    AutoWindow,
    SizeThreshold,
    RequiresPin,
}

impl AcceptReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Paired => "paired",
            Self::AutoWindow => "autoWindow",
            Self::SizeThreshold => "sizeThreshold",
            Self::RequiresPin => "requiresPin",
        }
    }
}

/// 一次 offer 的放行结论。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Acceptance {
    pub accepted: bool,
    pub reason: AcceptReason,
}

impl Acceptance {
    pub fn requires_pin(self) -> bool {
        !self.accepted
    }
}

/// 三条 OR：优先级按 已配对 → 窗口 → 阈值；都不命中 → 需要 PIN。
pub fn decide(paired: bool, window_open: bool, within_threshold: bool) -> Acceptance {
    if paired {
        return Acceptance {
            accepted: true,
            reason: AcceptReason::Paired,
        };
    }
    if window_open {
        return Acceptance {
            accepted: true,
            reason: AcceptReason::AutoWindow,
        };
    }
    if within_threshold {
        return Acceptance {
            accepted: true,
            reason: AcceptReason::SizeThreshold,
        };
    }
    Acceptance {
        accepted: false,
        reason: AcceptReason::RequiresPin,
    }
}

/// 免配对窗口是否有效：开关关闭 → 恒 false；窗口从 `window_start_ms` 起算。
pub fn window_open(now_ms: i64, window_start_ms: i64, minutes: u32, enabled: bool) -> bool {
    if !enabled || minutes == 0 {
        return false;
    }
    let span = i64::from(minutes) * 60_000;
    now_ms.saturating_sub(window_start_ms) < span
}

/// 窗口剩余秒数（向上取整，用于倒计时）；已关闭返回 0。
pub fn window_remaining_secs(
    now_ms: i64,
    window_start_ms: i64,
    minutes: u32,
    enabled: bool,
) -> i64 {
    if !enabled || minutes == 0 {
        return 0;
    }
    let span = i64::from(minutes) * 60_000;
    let elapsed = now_ms.saturating_sub(window_start_ms);
    if elapsed >= span {
        return 0;
    }
    (span - elapsed + 999) / 1000
}

/// 体积阈值是否命中：开关关闭或阈值为 0 → 恒 false（契约：0 = 关）。
pub fn within_threshold(size_bytes: u64, threshold_mb: u32, enabled: bool) -> bool {
    if !enabled || threshold_mb == 0 {
        return false;
    }
    size_bytes <= u64::from(threshold_mb) * MB
}

/// 把任意分钟数归一到 5/10/30 之一（非法值退回默认 10）。
pub fn normalize_window_minutes(minutes: u32) -> u32 {
    if AUTO_WINDOW_MINUTES.contains(&minutes) {
        minutes
    } else {
        DEFAULT_AUTO_WINDOW_MINUTES
    }
}

#[cfg(test)]
#[path = "tests/policy.rs"]
mod tests;
