//! 平台能力层：把「操作系统才能做的事」收敛成 trait / 纯函数。
//!
//! 每个能力一个模块，macOS / Windows / Linux 各一份实现，
//! 上层只依赖这里，不写 `#[cfg(target_os)]` 业务分支。

pub mod autostart;
pub mod battery;
pub mod clipboard;
pub mod clock;
pub mod dialog;
pub mod disk;
pub mod feedback;
pub mod gpu;
pub mod machine;
pub mod memory;
pub mod net;
pub mod ocr;
pub mod paths;
pub mod permission;
pub mod power;
pub mod proc;
pub mod process_net;
pub mod screen;
pub mod sensors;
pub mod snip;
pub mod thermal;
pub mod wifi;

#[cfg(target_os = "macos")]
mod cf;
#[cfg(target_os = "macos")]
mod iokit;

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
