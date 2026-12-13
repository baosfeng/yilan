//! 进程级网络流量。
//!
//! M1 明确不采集：三平台都没有免特权的稳定接口——macOS 要 `com.apple.network.statistics`
//! 控制 socket（NStatManager），Linux 要 netlink `sock_diag` 或 eBPF，Windows 要 ETW
//! 或管理员权限下的 IP Helper。因此本模块返回空表，上层按「拿不到就显示 —」处理，
//! 不伪造数据、也不让整块界面消失。

use yilan_core::network::ProcessCounters;

/// 逐进程累计流量读数；拿不到时为空表（`top_processes` 随之为空）。
pub fn sample() -> Vec<ProcessCounters> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_platform_returns_empty_without_panic() {
        assert!(sample().is_empty());
    }
}
