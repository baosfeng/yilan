//! 平台无关的领域模型与纯逻辑。
//!
//! 规则：本 crate 不依赖任何 UI / 平台 API（AppKit、Win32、X11 都不许）。
//! 所有能被单元测试直接断言的口径都放这里。

pub mod metrics;
pub mod units;

pub use metrics::MetricsSnapshot;
