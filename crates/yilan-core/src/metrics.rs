use serde::{Deserialize, Serialize};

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
