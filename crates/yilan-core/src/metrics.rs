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

/// 系统指标历史的默认保留期（天）与毫秒数（M13.9，见 docs/24；M16.3 起可由设置键覆盖）。
pub const HISTORY_RETENTION_DAYS: u32 = 7;
/// 历史保留期设置键 `systemMonitor.historyRetentionDays` 的允许范围（天，M16.3）。
pub const HISTORY_RETENTION_MIN_DAYS: u32 = 7;
pub const HISTORY_RETENTION_MAX_DAYS: u32 = 30;
pub const HISTORY_RETENTION_MS: u64 = history_retention_ms(HISTORY_RETENTION_DAYS);

/// 把原始天数 clamp 到 7..=30（读时 clamp；越界/负数取边界，不报错）。
pub const fn clamp_history_retention_days(raw: i64) -> u32 {
    if raw < HISTORY_RETENTION_MIN_DAYS as i64 {
        HISTORY_RETENTION_MIN_DAYS
    } else if raw > HISTORY_RETENTION_MAX_DAYS as i64 {
        HISTORY_RETENTION_MAX_DAYS
    } else {
        raw as u32
    }
}

/// 保留期天数 → 毫秒；先 clamp 7..=30，非法值不放大清理窗口。
pub const fn history_retention_ms(days: u32) -> u64 {
    let days = if days < HISTORY_RETENTION_MIN_DAYS {
        HISTORY_RETENTION_MIN_DAYS
    } else if days > HISTORY_RETENTION_MAX_DAYS {
        HISTORY_RETENTION_MAX_DAYS
    } else {
        days
    };
    days as u64 * 24 * 60 * 60 * 1000
}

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
    /// swap 已用 / 总量（字节）；读不到或未启用 swap 时为 None（NULL）
    #[serde(default)]
    pub swap_used: Option<u64>,
    #[serde(default)]
    pub swap_total: Option<u64>,
    /// 内存压力百分比 0..=100；读不到为 None
    #[serde(default)]
    pub pressure_pct: Option<f64>,
    /// GPU 利用率 0..=1；gpu 缺失为 None
    #[serde(default)]
    pub gpu_usage: Option<f64>,
    /// GPU 功耗（瓦）；thermal 缺失为 None
    #[serde(default)]
    pub gpu_power_w: Option<f64>,
    /// 电池电量 0..=100；无电池为 None
    #[serde(default)]
    pub battery_percent: Option<f64>,
    /// 各风扇 rpm 的平均值；无风扇 / 全部 rpm 缺失为 None
    #[serde(default)]
    pub fan_rpm_avg: Option<f64>,
    /// 压缩器内存（字节）；采样有效时总有值，0 是合法值
    #[serde(default)]
    pub mem_compressed: Option<u64>,
}

/// 四段是否来自平台页统计（而非 sysinfo 近似）：任一非 app 段非 0 即认为可用。
pub fn memory_breakdown_available(memory: &MemoryBreakdown) -> bool {
    memory.wired > 0 || memory.compressed > 0 || memory.cached > 0
}

/// 多风扇平均转速（仅统计 rpm=Some 的风扇）；没有可用读数返回 None，不伪造 0。
pub fn fan_rpm_average(sensors: &SensorSnapshot) -> Option<f64> {
    let mut sum = 0.0f64;
    let mut count = 0u32;
    for fan in &sensors.fans {
        if let Some(rpm) = fan.rpm {
            sum += f64::from(rpm);
            count += 1;
        }
    }
    (count > 0).then(|| sum / f64::from(count))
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
        let gpu = snap.gpu.as_ref();
        let thermal = snap.thermal.as_ref();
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
            swap_used: snap.memory.swap_used_bytes,
            swap_total: snap.memory.swap_total_bytes,
            pressure_pct: snap
                .memory
                .pressure_percent
                .and_then(|value| finite(f64::from(value))),
            gpu_usage: gpu.and_then(|gpu| finite(f64::from(gpu.usage))),
            gpu_power_w: thermal
                .and_then(|thermal| thermal.gpu_power_w)
                .and_then(|value| finite(f64::from(value))),
            battery_percent: snap
                .battery
                .as_ref()
                .map(|battery| f64::from(battery.percent)),
            fan_rpm_avg: snap.sensors.as_ref().and_then(fan_rpm_average),
            // 四段探测失败时 sampler 回退到 sysinfo 近似（wired/compressed/cached 全 0），
            // 此时压缩内存不可知 → NULL，不写假 0。
            mem_compressed: memory_breakdown_available(&snap.memory)
                .then_some(snap.memory.compressed),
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
    /// 桶内原始采样数（COUNT(*)，包含新序列为 NULL 的行）
    pub samples: u32,
    /// 以下为 M16.3 新序列：桶内 AVG，整桶 NULL 时为 None（不填 0）
    #[serde(default)]
    pub swap_used: Option<f64>,
    #[serde(default)]
    pub swap_total: Option<f64>,
    #[serde(default)]
    pub pressure_pct: Option<f64>,
    #[serde(default)]
    pub gpu_usage: Option<f64>,
    #[serde(default)]
    pub gpu_power_w: Option<f64>,
    #[serde(default)]
    pub battery_percent: Option<f64>,
    #[serde(default)]
    pub fan_rpm_avg: Option<f64>,
    #[serde(default)]
    pub mem_compressed: Option<f64>,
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

/// 系统历史 CSV 表头（字段顺序冻结，新列只能追加末尾；M16.3 在 samples 后追加新序列）。
pub const METRICS_CSV_HEADER: &str = "ts_ms,cpu,mem_ratio,mem_used,mem_total,rx_bps,tx_bps,disk_read_bps,disk_write_bps,samples,swap_used,swap_total,pressure_pct,gpu_usage,gpu_power_w,battery_percent,fan_rpm_avg,mem_compressed";

/// CSV：表头 + 每点一行（`\n` 分隔，末尾不带换行，由调用方补一个）；
/// Option 为 None 的格留空（不填 0）。CLI 与 UI 导出共用。
pub fn metrics_csv(history: &MetricHistory) -> String {
    let mut out = String::with_capacity(METRICS_CSV_HEADER.len() + history.points.len() * 160);
    out.push_str(METRICS_CSV_HEADER);
    for point in &history.points {
        out.push('\n');
        out.push_str(&metrics_csv_row(point));
    }
    out
}

fn metrics_csv_row(point: &MetricHistoryPoint) -> String {
    let opt = |value: Option<f64>| value.map(|v| v.to_string()).unwrap_or_default();
    let cells = [
        point.ts_ms.to_string(),
        point.cpu.to_string(),
        point.mem_ratio.to_string(),
        point.mem_used.to_string(),
        point.mem_total.to_string(),
        opt(point.rx_bps),
        opt(point.tx_bps),
        opt(point.disk_read_bps),
        opt(point.disk_write_bps),
        point.samples.to_string(),
        opt(point.swap_used),
        opt(point.swap_total),
        opt(point.pressure_pct),
        opt(point.gpu_usage),
        opt(point.gpu_power_w),
        opt(point.battery_percent),
        opt(point.fan_rpm_avg),
        opt(point.mem_compressed),
    ];
    cells.join(",")
}

#[cfg(test)]
mod history_tests {
    use super::*;
    use crate::system_sensors::FanReading;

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
        // M16.3 保留期读时 clamp：7..=30 天。
        assert_eq!(clamp_history_retention_days(i64::MIN), 7);
        assert_eq!(clamp_history_retention_days(0), 7);
        assert_eq!(clamp_history_retention_days(14), 14);
        assert_eq!(clamp_history_retention_days(30), 30);
        assert_eq!(clamp_history_retention_days(i64::MAX), 30);
        assert_eq!(history_retention_ms(1), 604_800_000);
        assert_eq!(history_retention_ms(14), 14 * 86_400_000);
        assert_eq!(history_retention_ms(99), 30 * 86_400_000);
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
        assert_eq!(sample.swap_used, None);
        assert_eq!(sample.swap_total, None);
        assert_eq!(sample.pressure_pct, None);
        assert_eq!(sample.gpu_usage, None);
        assert_eq!(sample.gpu_power_w, None);
        assert_eq!(sample.battery_percent, None);
        assert_eq!(sample.fan_rpm_avg, None);
        assert_eq!(sample.mem_compressed, None, "四段未取到时不写假 0");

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

    #[test]
    fn sample_from_snapshot_fills_new_series_and_averages_fan_rpm() {
        let snap = MetricsSnapshot {
            cpu: 0.25,
            mem_used: 4_000,
            mem_total: 16_000,
            sampled_at_ms: 1_700_000_000_000,
            memory: MemoryBreakdown {
                compressed: 2_048,
                swap_used_bytes: Some(4_096),
                swap_total_bytes: Some(8_192),
                pressure_percent: Some(42.0),
                ..Default::default()
            },
            gpu: Some(GpuStats {
                usage: 0.5,
                mem_used: None,
                mem_total: None,
            }),
            thermal: Some(ThermalStats {
                cpu_temp_c: None,
                gpu_power_w: Some(3.5),
            }),
            battery: Some(BatteryStats {
                percent: 88,
                charging: false,
                on_ac: false,
                ..Default::default()
            }),
            sensors: Some(SensorSnapshot {
                sampled_at_ms: 1_700_000_000_000,
                sensors: vec![],
                fans: vec![
                    FanReading {
                        index: 0,
                        rpm: Some(1_000),
                        ..Default::default()
                    },
                    FanReading {
                        index: 1,
                        rpm: Some(1_400),
                        ..Default::default()
                    },
                    FanReading {
                        index: 2,
                        rpm: None,
                        ..Default::default()
                    },
                ],
            }),
            ..Default::default()
        };
        let sample = MetricHistorySample::from_snapshot(&snap).expect("应落库");
        assert_eq!(sample.swap_used, Some(4_096));
        assert_eq!(sample.swap_total, Some(8_192));
        assert_eq!(sample.pressure_pct, Some(42.0));
        assert_eq!(sample.gpu_usage, Some(0.5));
        assert_eq!(sample.gpu_power_w, Some(3.5));
        assert_eq!(sample.battery_percent, Some(88.0));
        assert_eq!(sample.fan_rpm_avg, Some(1_200.0), "仅统计 rpm=Some 的风扇");
        assert_eq!(sample.mem_compressed, Some(2_048));

        // 无风扇 / 全部 rpm 缺失 → None（不写 0）。
        let mut no_fans = snap.clone();
        no_fans.sensors = Some(SensorSnapshot {
            fans: vec![FanReading {
                index: 0,
                rpm: None,
                ..Default::default()
            }],
            ..Default::default()
        });
        let no_fans = MetricHistorySample::from_snapshot(&no_fans).unwrap();
        assert_eq!(no_fans.fan_rpm_avg, None);
        assert_eq!(fan_rpm_average(&SensorSnapshot::default()), None);
        // 无电池 / 无 GPU / 无 thermal → None。
        let mut bare = snap;
        bare.battery = None;
        bare.gpu = None;
        bare.thermal = None;
        let bare = MetricHistorySample::from_snapshot(&bare).unwrap();
        assert_eq!(bare.battery_percent, None);
        assert_eq!(bare.gpu_usage, None);
        assert_eq!(bare.gpu_power_w, None);
    }

    #[test]
    fn new_history_fields_keep_old_json_compatible() {
        // 旧 JSON（无新字段）→ None；新字段序列化缺值写 null。
        let old = r#"{
            "ts_ms": 1, "cpu": 0.1, "mem_ratio": 0.2, "mem_used": 1, "mem_total": 2,
            "rx_bps": null, "tx_bps": null, "disk_read_bps": null, "disk_write_bps": null
        }"#;
        let sample: MetricHistorySample = serde_json::from_str(old).unwrap();
        assert_eq!(sample.swap_used, None);
        assert_eq!(sample.fan_rpm_avg, None);
        assert_eq!(sample.mem_compressed, None);
        let old_point = r#"{
            "ts_ms": 1, "cpu": 0.1, "mem_ratio": 0.2, "mem_used": 1.0, "mem_total": 2.0,
            "rx_bps": null, "tx_bps": null, "disk_read_bps": null, "disk_write_bps": null, "samples": 1
        }"#;
        let point: MetricHistoryPoint = serde_json::from_str(old_point).unwrap();
        assert_eq!(point.gpu_usage, None);
        assert_eq!(point.battery_percent, None);
    }
}
