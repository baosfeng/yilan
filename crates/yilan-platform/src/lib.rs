//! 平台能力层：把「操作系统才能做的事」收敛成 trait。
//!
//! 每个能力一个模块，macOS / Windows / Linux 各一份实现，
//! 上层只依赖 trait，不写 `#[cfg(target_os)]` 业务分支。

pub mod net;
pub mod power;

/// 平台标识，用于诊断与降级展示。
pub fn platform_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "windows") {
        "Windows"
    } else {
        "Linux"
    }
}
