//! 传感器历史（M16.4 · S7）：白名单选择、10s 节流、范围与降采样常量。
//!
//! 平台层只负责读出 `SensorSnapshot`；本模块决定哪些路值得记（CPU/GPU/SSD 温度 + 风扇 RPM）、
//! 序列键怎么稳定、什么值该跳过（缺失不写 0）。全部可单测。
//! 契约见 docs/m16/m164-sensors-history.md §2 / §3。

use serde::{Deserialize, Serialize};

use crate::system_sensors::{
    FanReading, SensorCategory, SensorKind, SensorReading, SensorSnapshot,
};

/// 每条历史序列的采样间隔（10s 节流；传感器枚举是耗电大户，见调研 §S7）。
pub const SENSOR_HISTORY_INTERVAL_MS: u64 = 10_000;
/// 传感器历史保留 24h（固定）。
pub const SENSOR_HISTORY_RETENTION_MS: u64 = 24 * 60 * 60 * 1000;
/// 白名单总上限（CPU×2 + GPU×1 + SSD×1 + 风扇×4）。
pub const SENSOR_HISTORY_MAX_SERIES: usize = 8;
pub const CPU_TEMP_SERIES: usize = 2;
pub const GPU_TEMP_SERIES: usize = 1;
pub const STORAGE_TEMP_SERIES: usize = 1;
pub const FAN_RPM_SERIES: usize = 4;

/// 序列单位类别：温度 °C / 风扇 RPM。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SensorHistoryKind {
    Temperature,
    Rpm,
}

impl SensorHistoryKind {
    pub fn unit(self) -> &'static str {
        match self {
            SensorHistoryKind::Temperature => "°C",
            SensorHistoryKind::Rpm => "RPM",
        }
    }
}

/// 查询返回的一个降采样点（桶内 AVG）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensorHistoryPoint {
    pub ts_ms: u64,
    pub value: f64,
}

/// 一条序列的元数据 + 降采样点；白名单选择函数的返回值是 `points = []` 的目标列表。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensorHistorySeries {
    /// 稳定序列键：温度 = `SensorReading.key`；风扇 = `fan.<index>.rpm`。
    pub key: String,
    pub label: String,
    pub kind: SensorHistoryKind,
    /// 温度序列对应的实时 `SensorReading.key`（UI 用它取当前值）；风扇为 None。
    #[serde(default)]
    pub sensor_key: Option<String>,
    /// 风扇序号（UI 用它取 `snap.fans` 当前值）；温度为 None。
    #[serde(default)]
    pub fan_index: Option<u8>,
    #[serde(default)]
    pub points: Vec<SensorHistoryPoint>,
}

/// `system_sensor_history(range)` 的返回体（见契约 §3）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensorHistory {
    pub range: String,
    pub from_ms: u64,
    pub to_ms: u64,
    pub bucket_ms: u64,
    /// 顺序 = 当前白名单顺序；每条都有 points（可空）。
    pub series: Vec<SensorHistorySeries>,
}

/// 一次写入的序列值。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensorHistoryReading {
    pub key: String,
    pub value: f64,
}

/// 传感器历史查询范围：只接受 1h / 6h / 24h（固定保留 24h，无 7d）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SensorHistoryRange {
    Hour,
    SixHours,
    Day,
}

impl SensorHistoryRange {
    pub const ALL: [SensorHistoryRange; 3] = [Self::Hour, Self::SixHours, Self::Day];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "1h" => Some(Self::Hour),
            "6h" => Some(Self::SixHours),
            "24h" => Some(Self::Day),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hour => "1h",
            Self::SixHours => "6h",
            Self::Day => "24h",
        }
    }

    pub fn span_ms(self) -> u64 {
        match self {
            Self::Hour => 3_600_000,
            Self::SixHours => 6 * 3_600_000,
            Self::Day => 24 * 3_600_000,
        }
    }

    /// 与 `HistoryRange::bucket_ms` 同口径：15s / 90s / 5min → 每序列 240 / 240 / 288 点。
    pub fn bucket_ms(self) -> u64 {
        match self {
            Self::Hour => 15_000,
            Self::SixHours => 90_000,
            Self::Day => 300_000,
        }
    }
}

fn category_label(category: SensorCategory) -> &'static str {
    match category {
        SensorCategory::Cpu => "CPU",
        SensorCategory::Gpu => "GPU",
        SensorCategory::Storage => "SSD",
        SensorCategory::Battery => "电池",
        SensorCategory::Other => "其他",
    }
}

/// 白名单目标：CPU 温度 ≤2、GPU 温度 ≤1、SSD 温度 ≤1、风扇 ≤4（总 ≤8）。
/// 温度候选按 `(name, key)` 升序取、同名只取第一路（IOHID 同名重复枚举不重复记两份）；
/// 不要求当前有值（缺值仍占位，UI 显示「—」）。排序稳定，不随枚举顺序抖动。
pub fn sensor_history_targets(snapshot: &SensorSnapshot) -> Vec<SensorHistorySeries> {
    let mut out = Vec::with_capacity(SENSOR_HISTORY_MAX_SERIES);
    for (category, limit) in [
        (SensorCategory::Cpu, CPU_TEMP_SERIES),
        (SensorCategory::Gpu, GPU_TEMP_SERIES),
        (SensorCategory::Storage, STORAGE_TEMP_SERIES),
    ] {
        let mut candidates: Vec<&SensorReading> = snapshot
            .sensors
            .iter()
            .filter(|sensor| sensor.kind == SensorKind::Temperature && sensor.category == category)
            .collect();
        candidates.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.key.cmp(&b.key)));
        let mut names: Vec<&str> = Vec::new();
        for sensor in candidates {
            if names.contains(&sensor.name.as_str()) {
                continue;
            }
            names.push(sensor.name.as_str());
            out.push(SensorHistorySeries {
                key: sensor.key.clone(),
                label: format!("{} · {}", category_label(category), sensor.name),
                kind: SensorHistoryKind::Temperature,
                sensor_key: Some(sensor.key.clone()),
                fan_index: None,
                points: Vec::new(),
            });
            if names.len() >= limit {
                break;
            }
        }
    }
    let mut fans: Vec<&FanReading> = snapshot.fans.iter().collect();
    fans.sort_by_key(|fan| fan.index);
    for fan in fans.into_iter().take(FAN_RPM_SERIES) {
        out.push(SensorHistorySeries {
            key: format!("fan.{}.rpm", fan.index),
            label: format!("风扇 {}", fan.index + 1),
            kind: SensorHistoryKind::Rpm,
            sensor_key: None,
            fan_index: Some(fan.index),
            points: Vec::new(),
        });
    }
    out.truncate(SENSOR_HISTORY_MAX_SERIES);
    out
}

/// 一拍要落库的读数：值缺失 / 非有限直接跳过（不写假 0）；`Some(0)` 是真实读数照写。
pub fn sensor_history_readings(snapshot: &SensorSnapshot) -> Vec<SensorHistoryReading> {
    let mut out = Vec::new();
    for target in sensor_history_targets(snapshot) {
        let value = match (target.fan_index, target.sensor_key.as_deref()) {
            (Some(index), _) => snapshot
                .fans
                .iter()
                .find(|fan| fan.index == index)
                .and_then(|fan| fan.rpm)
                .map(f64::from),
            (None, Some(key)) => snapshot
                .sensors
                .iter()
                .find(|sensor| sensor.key == key)
                .and_then(|sensor| sensor.value)
                .map(f64::from),
            _ => None,
        };
        if let Some(value) = value.filter(|value| value.is_finite()) {
            out.push(SensorHistoryReading {
                key: target.key,
                value,
            });
        }
    }
    out
}

/// 10s 采样闸：只在距上次成功写入 ≥ 10s（或首拍）时放行。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SensorHistoryGate {
    last_ms: Option<u64>,
}

impl SensorHistoryGate {
    pub fn due(&self, now_ms: u64) -> bool {
        match self.last_ms {
            None => true,
            Some(last) => now_ms.saturating_sub(last) >= SENSOR_HISTORY_INTERVAL_MS,
        }
    }

    /// 成功写入后调用；时钟回拨由 `due` 的 saturating_sub 处理（不提前放行）。
    pub fn mark(&mut self, now_ms: u64) {
        self.last_ms = Some(now_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(
        name: &str,
        key: &str,
        category: SensorCategory,
        kind: SensorKind,
        value: Option<f32>,
    ) -> SensorReading {
        SensorReading {
            key: key.to_string(),
            name: name.to_string(),
            category,
            kind,
            value,
        }
    }

    fn snapshot(sensors: Vec<SensorReading>, fans: Vec<FanReading>) -> SensorSnapshot {
        SensorSnapshot {
            sampled_at_ms: 1_800_000_000_000,
            sensors,
            fans,
        }
    }

    #[test]
    fn whitelist_picks_two_cpu_gpu_storage_and_four_fans_in_stable_order() {
        let snap = snapshot(
            vec![
                reading(
                    "PMU tdie1",
                    "PMU tdie1",
                    SensorCategory::Cpu,
                    SensorKind::Temperature,
                    Some(49.0),
                ),
                reading(
                    "PMU tdie0",
                    "PMU tdie0",
                    SensorCategory::Cpu,
                    SensorKind::Temperature,
                    Some(48.0),
                ),
                reading(
                    "PMU tdie0",
                    "PMU tdie0#2",
                    SensorCategory::Cpu,
                    SensorKind::Temperature,
                    Some(48.1),
                ),
                reading(
                    "PMU tdie2",
                    "PMU tdie2",
                    SensorCategory::Cpu,
                    SensorKind::Temperature,
                    Some(50.0),
                ),
                reading(
                    "GPU temp",
                    "GPU temp",
                    SensorCategory::Gpu,
                    SensorKind::Temperature,
                    Some(52.0),
                ),
                reading(
                    "GPU power",
                    "GPU power",
                    SensorCategory::Gpu,
                    SensorKind::Power,
                    Some(12.0),
                ),
                reading(
                    "NAND CH0 temp",
                    "NAND CH0 temp",
                    SensorCategory::Storage,
                    SensorKind::Temperature,
                    Some(41.0),
                ),
                reading(
                    "gas gauge battery",
                    "gas gauge battery",
                    SensorCategory::Battery,
                    SensorKind::Temperature,
                    Some(30.0),
                ),
                reading(
                    "PMU vbuck0",
                    "PMU vbuck0",
                    SensorCategory::Other,
                    SensorKind::Voltage,
                    Some(1.2),
                ),
            ],
            vec![
                FanReading {
                    index: 2,
                    rpm: Some(2_200),
                    min_rpm: None,
                    max_rpm: None,
                },
                FanReading {
                    index: 0,
                    rpm: None,
                    min_rpm: None,
                    max_rpm: None,
                },
                FanReading {
                    index: 1,
                    rpm: Some(2_100),
                    min_rpm: None,
                    max_rpm: None,
                },
                FanReading {
                    index: 3,
                    rpm: Some(2_300),
                    min_rpm: None,
                    max_rpm: None,
                },
                FanReading {
                    index: 4,
                    rpm: Some(2_400),
                    min_rpm: None,
                    max_rpm: None,
                },
            ],
        );
        let targets = sensor_history_targets(&snap);
        let keys: Vec<&str> = targets.iter().map(|item| item.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "PMU tdie0",
                "PMU tdie1",
                "GPU temp",
                "NAND CH0 temp",
                "fan.0.rpm",
                "fan.1.rpm",
                "fan.2.rpm",
                "fan.3.rpm",
            ]
        );
        assert_eq!(targets.len(), SENSOR_HISTORY_MAX_SERIES);
        assert_eq!(targets[0].label, "CPU · PMU tdie0");
        assert_eq!(targets[0].kind, SensorHistoryKind::Temperature);
        assert_eq!(targets[0].sensor_key.as_deref(), Some("PMU tdie0"));
        assert_eq!(targets[0].fan_index, None);
        assert_eq!(targets[3].label, "SSD · NAND CH0 temp");
        assert_eq!(targets[4].kind, SensorHistoryKind::Rpm);
        assert_eq!(targets[4].label, "风扇 1");
        assert_eq!(targets[4].sensor_key, None);
        assert_eq!(targets[4].fan_index, Some(0));
        assert!(targets.iter().all(|item| item.points.is_empty()));
    }

    #[test]
    fn missing_categories_take_no_slot_and_no_fans_is_allowed() {
        // 没有 GPU / SSD / 风扇的机器：只选到 CPU 温度，不补假序列。
        let snap = snapshot(
            vec![reading(
                "PMU tdie0",
                "PMU tdie0",
                SensorCategory::Cpu,
                SensorKind::Temperature,
                Some(48.0),
            )],
            vec![],
        );
        let targets = sensor_history_targets(&snap);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].key, "PMU tdie0");
        // 空快照 → 无白名单。
        assert!(sensor_history_targets(&SensorSnapshot::default()).is_empty());
    }

    #[test]
    fn readings_skip_missing_values_but_keep_real_zero() {
        let snap = snapshot(
            vec![
                reading(
                    "PMU tdie0",
                    "PMU tdie0",
                    SensorCategory::Cpu,
                    SensorKind::Temperature,
                    Some(48.5),
                ),
                reading(
                    "PMU tdie1",
                    "PMU tdie1",
                    SensorCategory::Cpu,
                    SensorKind::Temperature,
                    None,
                ),
                reading(
                    "NAND CH0 temp",
                    "NAND CH0 temp",
                    SensorCategory::Storage,
                    SensorKind::Temperature,
                    Some(0.0),
                ),
            ],
            vec![
                FanReading {
                    index: 0,
                    rpm: Some(0),
                    min_rpm: None,
                    max_rpm: None,
                },
                FanReading {
                    index: 1,
                    rpm: None,
                    min_rpm: None,
                    max_rpm: None,
                },
            ],
        );
        let readings = sensor_history_readings(&snap);
        let got: Vec<(&str, f64)> = readings
            .iter()
            .map(|item| (item.key.as_str(), item.value))
            .collect();
        // tdie1 / 风扇 2 缺失 → 不写行；NAND 的 0.0 与风扇 0 RPM 是真实读数 → 保留。
        assert_eq!(
            got,
            vec![
                ("PMU tdie0", 48.5),
                ("NAND CH0 temp", 0.0),
                ("fan.0.rpm", 0.0)
            ]
        );
        assert!(sensor_history_readings(&SensorSnapshot::default()).is_empty());
    }

    #[test]
    fn gate_allows_first_tick_then_every_ten_seconds() {
        let mut gate = SensorHistoryGate::default();
        assert!(gate.due(1_000));
        gate.mark(1_000);
        assert!(!gate.due(1_001));
        assert!(!gate.due(10_999));
        assert!(gate.due(11_000));
        gate.mark(11_000);
        assert!(!gate.due(20_999));
        assert!(gate.due(21_000));
        // 时钟回拨：不提前放行。
        gate.mark(30_000);
        assert!(!gate.due(29_000));
        assert!(!gate.due(39_999));
        assert!(gate.due(40_000));
    }

    #[test]
    fn ranges_cover_only_up_to_24h_with_metric_bucket_widths() {
        assert_eq!(
            SensorHistoryRange::parse("1h"),
            Some(SensorHistoryRange::Hour)
        );
        assert_eq!(
            SensorHistoryRange::parse("6h"),
            Some(SensorHistoryRange::SixHours)
        );
        assert_eq!(
            SensorHistoryRange::parse("24h"),
            Some(SensorHistoryRange::Day)
        );
        assert_eq!(SensorHistoryRange::parse("7d"), None);
        assert_eq!(SensorHistoryRange::parse("24H"), None);
        assert_eq!(SensorHistoryRange::Hour.bucket_ms(), 15_000);
        assert_eq!(SensorHistoryRange::SixHours.bucket_ms(), 90_000);
        assert_eq!(SensorHistoryRange::Day.bucket_ms(), 300_000);
        for range in SensorHistoryRange::ALL {
            assert!(range.span_ms() / range.bucket_ms() <= 300);
        }
        assert_eq!(SENSOR_HISTORY_RETENTION_MS, 86_400_000);
        assert_eq!(SensorHistoryKind::Temperature.unit(), "°C");
        assert_eq!(SensorHistoryKind::Rpm.unit(), "RPM");
    }
}
