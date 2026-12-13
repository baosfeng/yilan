//! 平台无关的领域模型与纯逻辑。
//!
//! 规则：本 crate 不依赖任何 UI / 平台 API（AppKit、Win32、X11 都不许）。
//! 所有能被单元测试直接断言的口径都放这里。

pub mod billing;
pub mod clipboard;
pub mod menubar;
pub mod metrics;
pub mod network;
pub mod process;
pub mod settings;
pub mod settings2;
pub mod snip;
pub mod system;
pub mod token;
pub mod transfer;
pub mod units;

pub use menubar::{MenubarConfig, MetricId};
pub use metrics::MetricsSnapshot;
pub use network::{NetworkSnapshot, ProcessTraffic, WifiLink};
pub use process::{top_by_cpu, top_by_mem, ProcessLoad};
pub use settings::Settings;
pub use system::{
    battery_from_capacity, disk_rates, disk_stats, load_from_raw, pages_to_bytes,
    pressure_from_level, thermal_stats, BatteryStats, DiskCounters, DiskRates, DiskStats, GpuGate,
    GpuStats, LoadAverage, MemoryBreakdown, MemoryPages, PressureLevel, ThermalStats,
};
