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

/// 是否存在默认路由（系统告警 networkDown 的判定口径，见 docs/m16/m164-extra-alerts.md §2.1）。
///
/// 只查路由表：建 UDP socket 后 `connect` 到外部地址，内核做一次路由选择、不发任何包。
/// - `Some(true)`：有默认路由；
/// - `Some(false)`：无默认路由（`ENETUNREACH` / `EHOSTUNREACH` / `EADDRNOTAVAIL` / `ENETDOWN`）；
/// - `None`：socket 创建失败或未知 errno（告警跳过，不猜测）。非 Unix 平台恒为 None。
#[cfg(unix)]
pub fn has_default_route() -> Option<bool> {
    let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0) };
    if fd < 0 {
        return None;
    }
    let mut addr: libc::sockaddr_in = unsafe { std::mem::zeroed() };
    addr.sin_family = libc::AF_INET as libc::sa_family_t;
    addr.sin_port = 53u16.to_be();
    // 1.1.1.1，仅用于查路由（UDP connect 不发包）；四个字节在两种字节序下一致。
    addr.sin_addr = libc::in_addr {
        s_addr: u32::from_ne_bytes([1, 1, 1, 1]),
    };
    let rc = unsafe {
        libc::connect(
            fd,
            &addr as *const libc::sockaddr_in as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
        )
    };
    let errno = std::io::Error::last_os_error().raw_os_error();
    unsafe { libc::close(fd) };
    if rc == 0 {
        return Some(true);
    }
    match errno {
        Some(libc::ENETUNREACH | libc::EHOSTUNREACH | libc::EADDRNOTAVAIL | libc::ENETDOWN) => {
            Some(false)
        }
        _ => None,
    }
}

#[cfg(not(unix))]
pub fn has_default_route() -> Option<bool> {
    None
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

    #[test]
    fn default_route_probe_returns_a_decision_on_this_host() {
        // unix 真机能给出 Some；有/无默认路由都算有效判定（无网时 Some(false)）。
        #[cfg(unix)]
        assert!(
            has_default_route().is_some(),
            "UDP 路由探测在正常主机上不应返回 None"
        );
        // Windows 的实现尚未接入该探测：拿不到返回 None（不塞假值）。
        #[cfg(not(unix))]
        assert_eq!(has_default_route(), None);
    }
}
