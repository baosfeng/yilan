//! 网络吞吐：接口累计字节 → 每秒速率。
//!
//! 纯换算下沉到 `yilan_core::network`，本模块只保留平台侧的类型别名，
//! 保证读接口（sysinfo）与算速率（core）分开、各自可测。

use yilan_core::network::ByteCounters;

/// 一次接口累计读数（单调递增的字节数）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InterfaceCounters {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

impl From<InterfaceCounters> for ByteCounters {
    fn from(value: InterfaceCounters) -> Self {
        Self {
            rx: value.rx_bytes,
            tx: value.tx_bytes,
        }
    }
}

/// 两次累计读数之间的速率（字节/秒），dt 为毫秒。
pub fn rate_between(prev: InterfaceCounters, now: InterfaceCounters, dt_ms: u64) -> (f64, f64) {
    yilan_core::network::rate_between(prev.into(), now.into(), dt_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_uses_delta_over_time() {
        let prev = InterfaceCounters {
            rx_bytes: 1_000,
            tx_bytes: 500,
        };
        let now = InterfaceCounters {
            rx_bytes: 3_000,
            tx_bytes: 1_500,
        };
        let (rx, tx) = rate_between(prev, now, 1_000);
        assert!((rx - 2_000.0).abs() < 0.01);
        assert!((tx - 1_000.0).abs() < 0.01);
    }

    #[test]
    fn counter_reset_does_not_underflow() {
        let prev = InterfaceCounters {
            rx_bytes: 9_000,
            tx_bytes: 9_000,
        };
        let now = InterfaceCounters {
            rx_bytes: 10,
            tx_bytes: 10,
        };
        assert_eq!(rate_between(prev, now, 1_000), (0.0, 0.0));
    }
}
