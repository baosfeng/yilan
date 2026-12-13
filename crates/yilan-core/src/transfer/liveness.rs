//! 存活判定：15s 无公告 → offline，60s → removed（契约 §2.2 纯函数）。

/// 15s 未收到公告即离线。
pub const OFFLINE_AFTER_MS: i64 = 15_000;
/// 60s 未收到公告从设备表移除。
pub const REMOVED_AFTER_MS: i64 = 60_000;

/// 设备存活档位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Liveness {
    Online,
    Offline,
    Removed,
}

impl Liveness {
    pub fn is_online(self) -> bool {
        self == Self::Online
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Offline => "offline",
            Self::Removed => "removed",
        }
    }
}

/// 距上次公告的毫秒差 → 档位。时钟回拨（`now < last_seen`）按在线处理。
pub fn evaluate(last_seen_ms: i64, now_ms: i64) -> Liveness {
    let elapsed = now_ms.saturating_sub(last_seen_ms);
    if elapsed < OFFLINE_AFTER_MS {
        Liveness::Online
    } else if elapsed < REMOVED_AFTER_MS {
        Liveness::Offline
    } else {
        Liveness::Removed
    }
}

#[cfg(test)]
#[path = "tests/liveness.rs"]
mod tests;
