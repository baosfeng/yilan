//! 平台无关的领域模型与纯逻辑。
//!
//! 规则：本 crate 不依赖任何 UI / 平台 API（AppKit、Win32、X11 都不许）。
//! 所有能被单元测试直接断言的口径都放这里。

pub mod billing;
pub mod clipboard;
pub mod menubar;
pub mod metrics;
pub mod network;
pub mod network_history;
pub mod ocr;
pub mod process;
pub mod sensor_history;
pub mod settings;
pub mod settings2;
pub mod snip;
pub mod sound;
pub mod system;
pub mod system_alert;
pub mod system_proctree;
pub mod system_sensors;
pub mod token;
pub mod transfer;
pub mod units;
pub mod update;

pub use menubar::{MenubarConfig, MetricId};
pub use metrics::MetricsSnapshot;
pub use network::{NetworkSnapshot, ProcessTraffic, WifiLink};
pub use process::{top_by_cpu, top_by_mem, ProcessLoad};
pub use sensor_history::{
    sensor_history_readings, sensor_history_targets, SensorHistory, SensorHistoryGate,
    SensorHistoryKind, SensorHistoryPoint, SensorHistoryRange, SensorHistoryReading,
    SensorHistorySeries,
};
pub use settings::Settings;
pub use system::{
    battery_from_capacity, battery_from_iops, battery_state, disk_rates, disk_stats,
    energy_to_joules, gpu_freq_mhz, gpu_temp_average, load_from_raw, pages_to_bytes,
    power_w_from_energy, pressure_from_level, pressure_percent_from_level, process_gpu_ratio,
    swap_usage, thermal_stats, BatteryHealth, BatteryState, BatteryStats, DiskCounters, DiskRates,
    DiskStats, GpuGate, GpuStats, LoadAverage, MemoryBreakdown, MemoryPages, PressureLevel,
    SwapUsage, ThermalStats, VolumeStats,
};
pub use system_proctree::{build_tree, matches_query, ProcessDetail, ProcessNode, ProcessTreeNode};
pub use system_sensors::{
    battery_drain_w, battery_eta_text, battery_health_percent, battery_power_text, battery_power_w,
    checked_value, format_battery_minutes, is_user_volume, parse_smart_status, plist_value,
    sensor_category, sort_sensors, time_remaining_min, time_to_full_min, unique_key, DiskSmart,
    FanReading, SensorCategory, SensorKind, SensorReading, SensorSnapshot, SmartStatus,
};
