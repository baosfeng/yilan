use serde::{Deserialize, Serialize};

use crate::network::NetworkSnapshot;
use crate::process::ProcessLoad;
use crate::system::{
    BatteryStats, DiskStats, GpuStats, LoadAverage, MemoryBreakdown, ThermalStats,
};

/// 面板与菜单栏共用的一次系统采样。
///
/// 字段全部是「已归一化」的值：比例用 0..=1，容量用字节。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MetricsSnapshot {
    /// CPU 总利用率 0..=1
    pub cpu: f32,
    /// 每核利用率 0..=1
    pub cpu_per_core: Vec<f32>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub process_count: usize,
    /// 采样时刻（Unix 毫秒）
    pub sampled_at_ms: u64,
    /// 网络与 Wi-Fi；平台拿不到时为 None（前端显示占位，不隐藏整块）
    pub network: Option<NetworkSnapshot>,
    /// GPU 利用率与显存；冷读首帧与不支持的平台为 None
    pub gpu: Option<GpuStats>,
    /// 磁盘读写与容量；不支持的平台为 None
    pub disk: Option<DiskStats>,
    /// 温度与功耗；拿不到整块 None
    pub thermal: Option<ThermalStats>,
    /// 电量；没有电池（台式机）为 None
    pub battery: Option<BatteryStats>,
    /// 内存四段与压力等级
    pub memory: MemoryBreakdown,
    /// 系统负载三值
    pub load: LoadAverage,
    /// CPU 榜（按瞬时占用降序，最多 10 条；同名进程各占一行）
    pub top_cpu: Vec<ProcessLoad>,
    /// 内存榜（按常驻字节降序，最多 10 条）
    pub top_mem: Vec<ProcessLoad>,
}

impl MetricsSnapshot {
    pub fn mem_ratio(&self) -> f32 {
        if self.mem_total == 0 {
            0.0
        } else {
            self.mem_used as f32 / self.mem_total as f32
        }
    }
}
