use serde::{Deserialize, Serialize};

use crate::network::NetworkSnapshot;
use crate::process::ProcessLoad;
use crate::system::{
    BatteryHealth, BatteryStats, DiskStats, GpuStats, LoadAverage, MemoryBreakdown, ThermalStats,
    VolumeStats,
};
use crate::system_sensors::SensorSnapshot;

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
    /// 电池健康（设计容量 / 循环 / 健康度 / 电压电流）；无电池为 None
    pub battery_health: Option<BatteryHealth>,
    /// 逐路传感器与风扇；探针打不开（非 macOS / 私有 API 缺失）为 None
    pub sensors: Option<SensorSnapshot>,
    /// 分区级容量；不支持的平台为空
    pub volumes: Vec<VolumeStats>,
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

/// 系统指标历史的保留期（天）与毫秒数（M13.9，见 docs/24）。常量，不设设置键。
pub const HISTORY_RETENTION_DAYS: u32 = 7;
pub const HISTORY_RETENTION_MS: u64 = HISTORY_RETENTION_DAYS as u64 * 24 * 60 * 60 * 1000;

/// 历史查询范围：只接受 1h / 6h / 24h / 7d。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryRange {
    Hour,
    SixHours,
    Day,
    Week,
}

impl HistoryRange {
    pub const ALL: [HistoryRange; 4] = [Self::Hour, Self::SixHours, Self::Day, Self::Week];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "1h" => Some(Self::Hour),
            "6h" => Some(Self::SixHours),
            "24h" => Some(Self::Day),
            "7d" => Some(Self::Week),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hour => "1h",
            Self::SixHours => "6h",
            Self::Day => "24h",
            Self::Week => "7d",
        }
    }

    pub fn span_ms(self) -> u64 {
        match self {
            Self::Hour => 3_600_000,
            Self::SixHours => 6 * 3_600_000,
            Self::Day => 24 * 3_600_000,
            Self::Week => 7 * 24 * 3_600_000,
        }
    }

    /// 降采样桶宽：保证每序列点数 ≤ 300（1h 240 / 6h 240 / 24h 288 / 7d 168）。
    pub fn bucket_ms(self) -> u64 {
        match self {
            Self::Hour => 15_000,
            Self::SixHours => 90_000,
            Self::Day => 300_000,
            Self::Week => 3_600_000,
        }
    }
}

/// 一次落库的系统指标历史采样（只含可画曲线的标量，见 docs/24 第 1 节）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricHistorySample {
    pub ts_ms: u64,
    /// CPU 总利用率 0..=1
    pub cpu: f64,
    /// 内存占比 0..=1
    pub mem_ratio: f64,
    pub mem_used: u64,
    pub mem_total: u64,
    /// 网络下行 / 上行字节每秒；network 缺失时为 None（落库 NULL，不写 0）
    pub rx_bps: Option<f64>,
    pub tx_bps: Option<f64>,
    /// 磁盘读 / 写字节每秒；disk 缺失时为 None
    pub disk_read_bps: Option<f64>,
    pub disk_write_bps: Option<f64>,
}

impl MetricHistorySample {
    /// 从一次系统采样抽取历史字段。时间戳为 0、内存总量为 0 或核心比例非有限时返回 None
    /// （该拍不落库，避免把「拿不到」写成假 0 / NaN）；非有限的速率字段同样置 None。
    pub fn from_snapshot(snap: &MetricsSnapshot) -> Option<Self> {
        if snap.sampled_at_ms == 0 || snap.mem_total == 0 {
            return None;
        }
        let cpu = f64::from(snap.cpu);
        let mem_ratio = f64::from(snap.mem_ratio());
        if !cpu.is_finite() || !mem_ratio.is_finite() {
            return None;
        }
        let finite = |value: f64| value.is_finite().then_some(value);
        let network = snap.network.as_ref();
        let disk = snap.disk.as_ref();
        Some(Self {
            ts_ms: snap.sampled_at_ms,
            cpu,
            mem_ratio,
            mem_used: snap.mem_used,
            mem_total: snap.mem_total,
            rx_bps: network.and_then(|net| finite(net.rx_rate)),
            tx_bps: network.and_then(|net| finite(net.tx_rate)),
            disk_read_bps: disk.and_then(|disk| finite(disk.read_bps)),
            disk_write_bps: disk.and_then(|disk| finite(disk.write_bps)),
        })
    }
}

/// 查询返回的降采样点（docs/24 第 3 节，字段冻结）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricHistoryPoint {
    pub ts_ms: u64,
    pub cpu: f64,
    pub mem_ratio: f64,
    pub mem_used: f64,
    pub mem_total: f64,
    /// 桶内 AVG；桶内该序列全部为 NULL 时为 None（不填 0）
    pub rx_bps: Option<f64>,
    pub tx_bps: Option<f64>,
    pub disk_read_bps: Option<f64>,
    pub disk_write_bps: Option<f64>,
    /// 桶内原始采样数
    pub samples: u32,
}

/// system_history 命令的返回体（docs/24 第 3 节，字段冻结）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricHistory {
    pub range: String,
    pub from_ms: u64,
    pub to_ms: u64,
    pub bucket_ms: u64,
    pub points: Vec<MetricHistoryPoint>,
}

#[cfg(test)]
mod history_tests {
    use super::*;

    #[test]
    fn history_ranges_have_bounded_buckets_and_parse_round_trip() {
        for range in HistoryRange::ALL {
            let parsed = HistoryRange::parse(range.as_str()).expect("可解析");
            assert_eq!(parsed, range);
            let slots = range.span_ms().div_ceil(range.bucket_ms());
            assert!(slots <= 300, "{} 槽数 {slots}", range.as_str());
            assert_eq!(range.span_ms() % range.bucket_ms(), 0);
        }
        assert_eq!(HistoryRange::parse("2h"), None);
        assert_eq!(HistoryRange::parse(""), None);
        assert_eq!(HISTORY_RETENTION_MS, 604_800_000);
    }

    #[test]
    fn sample_from_snapshot_keeps_missing_network_and_disk_null() {
        let snap = MetricsSnapshot {
            cpu: 0.25,
            mem_used: 4_000,
            mem_total: 16_000,
            sampled_at_ms: 1_700_000_000_000,
            ..Default::default()
        };
        let sample = MetricHistorySample::from_snapshot(&snap).expect("应落库");
        assert_eq!(sample.cpu, 0.25);
        assert_eq!(sample.mem_ratio, 0.25);
        assert_eq!(sample.rx_bps, None);
        assert_eq!(sample.tx_bps, None);
        assert_eq!(sample.disk_read_bps, None);
        assert_eq!(sample.disk_write_bps, None);

        let mut empty = snap.clone();
        empty.mem_total = 0;
        assert!(MetricHistorySample::from_snapshot(&empty).is_none());
        let mut zero_ts = snap.clone();
        zero_ts.sampled_at_ms = 0;
        assert!(MetricHistorySample::from_snapshot(&zero_ts).is_none());
        let mut nan = snap;
        nan.cpu = f32::NAN;
        assert!(MetricHistorySample::from_snapshot(&nan).is_none());
    }
}
