//! 网络吞吐采样：接口累计字节 → 每秒速率与当日累计。

/// 一次接口累计读数（单调递增的字节数）。
#[derive(Debug, Clone, Copy, Default)]
pub struct InterfaceCounters {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

/// 两次累计读数之间的速率（字节/秒），dt 为毫秒。
pub fn rate_between(prev: InterfaceCounters, now: InterfaceCounters, dt_ms: u64) -> (f64, f64) {
    if dt_ms == 0 {
        return (0.0, 0.0);
    }
    let dt = dt_ms as f64 / 1000.0;
    let rx = now.rx_bytes.saturating_sub(prev.rx_bytes) as f64 / dt;
    let tx = now.tx_bytes.saturating_sub(prev.tx_bytes) as f64 / dt;
    (rx, tx)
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
        let (rx, tx) = rate_between(prev, now, 1_000);
        assert_eq!((rx, tx), (0.0, 0.0));
    }
}
