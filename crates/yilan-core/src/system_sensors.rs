//! 传感器逐路 / 风扇 / SMAHT 的纯逻辑：分类、唯一键、量程校验、SMART 解析。
//!
//! 平台层只负责「枚举并读出原始值」，本模块决定：叫什么分类、键怎么去重、
//! 什么值算物理量、什么值该显示「—」。全部可单测。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::system::BatteryState;

/// 传感器量的种类；单位由 kind 唯一决定，读数不重复带单位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SensorKind {
    #[default]
    Temperature,
    Voltage,
    Current,
    Power,
}

impl SensorKind {
    /// 展示单位（UI 直接拼在读数后面）。
    pub fn unit(self) -> &'static str {
        match self {
            SensorKind::Temperature => "°C",
            SensorKind::Voltage => "V",
            SensorKind::Current => "A",
            SensorKind::Power => "W",
        }
    }

    /// 物理量程（闭区间）；越界视为无效读数。
    pub fn range(self) -> (f32, f32) {
        match self {
            SensorKind::Temperature => (1.0, 150.0),
            SensorKind::Voltage => (0.05, 30.0),
            SensorKind::Current => (-100.0, 100.0),
            SensorKind::Power => (0.0, 300.0),
        }
    }
}

/// 传感器分组：只由名称决定，与平台无关。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SensorCategory {
    #[default]
    Cpu,
    Gpu,
    Battery,
    Storage,
    Other,
}

impl SensorCategory {
    /// 固定展示顺序（UI 分组排序用）。
    pub fn order(self) -> u8 {
        match self {
            SensorCategory::Cpu => 0,
            SensorCategory::Gpu => 1,
            SensorCategory::Battery => 2,
            SensorCategory::Storage => 3,
            SensorCategory::Other => 4,
        }
    }
}

/// 一路传感器读数。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensorReading {
    /// 唯一键：同名传感器按出现顺序加 `#2`、`#3`。
    pub key: String,
    /// 平台原始名称（`PMU tdie3` / `gas gauge battery` / `NAND CH0 temp`）。
    pub name: String,
    pub category: SensorCategory,
    pub kind: SensorKind,
    /// 已校验读数；越界或未标定为 None（UI 显示「—」）。
    pub value: Option<f32>,
}

/// 一路风扇（只读，不提供调速）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct FanReading {
    /// 风扇序号，0 起。
    pub index: u8,
    /// 当前转速；不可得为 None。
    pub rpm: Option<u32>,
    pub min_rpm: Option<u32>,
    pub max_rpm: Option<u32>,
}

/// 一次传感器采样。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SensorSnapshot {
    /// 采样时刻（Unix 毫秒）。
    pub sampled_at_ms: u64,
    pub sensors: Vec<SensorReading>,
    pub fans: Vec<FanReading>,
}

/// SMART 状态；拿不到一律 Unknown（不猜测「正常」）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SmartStatus {
    Verified,
    Failing,
    Unsupported,
    #[default]
    Unknown,
}

/// 磁盘 SMART：状态 + 被查询的整盘设备名。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DiskSmart {
    pub status: SmartStatus,
    /// 如 `disk3`；拿不到为空串。
    pub device: String,
}

/// 名称 → 分类。规则见 docs/m13-sys/01-契约.md 1.2。
pub fn sensor_category(name: &str) -> SensorCategory {
    let lower = name.to_ascii_lowercase();
    if lower.contains("battery") {
        return SensorCategory::Battery;
    }
    if lower.contains("gpu") {
        return SensorCategory::Gpu;
    }
    if lower.contains("nand") || lower.contains("ssd") || lower.contains("storage") {
        return SensorCategory::Storage;
    }
    if lower.contains("tdie")
        || lower.contains("tdev")
        || lower.contains("tcal")
        || lower.contains("cpu")
        || lower.starts_with("tc")
        || lower.contains("tp0")
        || lower.contains("tp1")
        || lower.contains("tp2")
        || lower.contains("tp3")
    {
        return SensorCategory::Cpu;
    }
    SensorCategory::Other
}

/// 同名传感器去重键：第 1 次原样返回，第 2 次起加 `#n`。
pub fn unique_key(name: &str, seen: &mut HashMap<String, usize>) -> String {
    let count = seen.entry(name.to_string()).or_insert(0);
    *count += 1;
    if *count == 1 {
        name.to_string()
    } else {
        format!("{name}#{count}")
    }
}

/// 读数校验：非有限值或超出物理量程一律 None。
pub fn checked_value(kind: SensorKind, value: Option<f32>) -> Option<f32> {
    let value = value?;
    if !value.is_finite() {
        return None;
    }
    let (low, high) = kind.range();
    (value >= low && value <= high).then_some(value)
}

/// 传感器排序：分类固定顺序 → 名称 → 键（保证 UI 行序稳定，不随枚举顺序抖动）。
pub fn sort_sensors(sensors: &mut [SensorReading]) {
    sensors.sort_by(|a, b| {
        a.category
            .order()
            .cmp(&b.category.order())
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.key.cmp(&b.key))
    });
}

/// 电池健康度 = 当前最大容量 / 设计容量 × 100（一位小数，截到 0..=150）。
pub fn battery_health_percent(design_mah: Option<u32>, max_mah: Option<u32>) -> Option<f32> {
    let design = design_mah.filter(|value| *value > 0)?;
    let max = max_mah.filter(|value| *value > 0)?;
    let percent = (max as f32 * 100.0 / design as f32).clamp(0.0, 150.0);
    Some((percent * 10.0).round() / 10.0)
}

/// 剩余时间：0xFFFF（不可得）、0、超过 24 小时一律 None。
pub fn time_remaining_min(raw: Option<u32>) -> Option<u32> {
    raw.filter(|value| *value > 0 && *value <= 1_440)
}

/// 充电剩余时间：仅充电时有效；-1（不可得）、0、缺失、超过 24 小时一律 None。
pub fn time_to_full_min(raw: Option<i64>, charging: bool) -> Option<u32> {
    if !charging {
        return None;
    }
    raw.filter(|value| *value > 0 && *value <= 1_440)
        .map(|value| value as u32)
}

/// 电池功耗（瓦）：毫伏 × 毫安 / 1e6，一位小数。
pub fn battery_power_w(voltage_mv: Option<u32>, amperage_ma: Option<i32>) -> Option<f32> {
    let voltage = voltage_mv? as f32;
    let amperage = amperage_ma? as f32;
    let watts = voltage * amperage / 1_000_000.0;
    watts.is_finite().then(|| (watts * 10.0).round() / 10.0)
}

/// 放电功率（瓦，非负）：仅有符号 `power_w` 为负时取绝对值；充电 / 静置 / 缺失 → None。
pub fn battery_drain_w(power_w: Option<f32>) -> Option<f32> {
    let power_w = power_w.filter(|value| value.is_finite())?;
    (power_w < 0.0).then(|| ((-power_w) * 10.0).round() / 10.0)
}

/// 分钟数 → 展示时长：`<60` → 「N 分钟」；整小时 → 「N 小时」；否则「N 小时 M 分」；None/0 → 「—」。
pub fn format_battery_minutes(minutes: Option<u32>) -> String {
    let Some(minutes) = minutes.filter(|value| *value > 0) else {
        return "—".to_string();
    };
    let hours = minutes / 60;
    let rest = minutes % 60;
    if hours == 0 {
        format!("{rest} 分钟")
    } else if rest == 0 {
        format!("{hours} 小时")
    } else {
        format!("{hours} 小时 {rest} 分")
    }
}

/// 电池 ETA 文案：充电「充满还需 X」/ 放电「剩余 X」/ 满电「已充满」；取不到时间为「—」。
pub fn battery_eta_text(
    state: BatteryState,
    time_to_full_min: Option<u32>,
    time_remaining_min: Option<u32>,
) -> String {
    match state {
        BatteryState::Charging => format!("充满还需 {}", format_battery_minutes(time_to_full_min)),
        BatteryState::Discharging => format!("剩余 {}", format_battery_minutes(time_remaining_min)),
        BatteryState::Full => "已充满".to_string(),
    }
}

/// 功率文案：绝对值一位小数 + W；缺失 / 非有限 → 「—」。
pub fn battery_power_text(power_w: Option<f32>) -> String {
    match power_w {
        Some(value) if value.is_finite() => format!("{:.1} W", value.abs()),
        _ => "—".to_string(),
    }
}

/// 从 `diskutil info -plist` 的输出里取 SMART 状态；解析不到给 Unknown。
pub fn parse_smart_status(plist: &str) -> SmartStatus {
    let Some(raw) = plist_value(plist, "SMARTStatus") else {
        return SmartStatus::Unknown;
    };
    let lower = raw.to_ascii_lowercase();
    if lower.contains("not supported") {
        return SmartStatus::Unsupported;
    }
    if lower.starts_with("verified") || lower.starts_with("ok") {
        return SmartStatus::Verified;
    }
    if lower.contains("fail") {
        return SmartStatus::Failing;
    }
    SmartStatus::Unknown
}

/// 从 plist 文本里取某个 `<key>K</key>` 后面的 `<string>V</string>`。
pub fn plist_value(plist: &str, key: &str) -> Option<String> {
    let needle = format!("<key>{key}</key>");
    let start = plist.find(&needle)? + needle.len();
    let rest = &plist[start..];
    let open = rest
        .find("<string>")
        .map(|index| index + "<string>".len())?;
    let rest = &rest[open..];
    let end = rest.find("</string>")?;
    let value = rest[..end].trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// 分区过滤：丢弃伪文件系统、零容量挂载与系统内部卷。
pub fn is_user_volume(fs_type: &str, mount_point: &str, total: u64) -> bool {
    const PSEUDO: [&str; 7] = [
        "devfs", "autofs", "map", "nullfs", "kernfs", "procfs", "sysfs",
    ];
    if total == 0 {
        return false;
    }
    if PSEUDO.iter().any(|kind| fs_type.eq_ignore_ascii_case(kind)) {
        return false;
    }
    if let Some(inner) = mount_point.strip_prefix("/System/Volumes/") {
        // APFS 的数据卷是用户真正关心的那一个，其余是系统内部卷。
        return inner == "Data";
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(name: &str, kind: SensorKind, value: Option<f32>) -> SensorReading {
        SensorReading {
            key: name.to_string(),
            name: name.to_string(),
            category: sensor_category(name),
            kind,
            value,
        }
    }

    #[test]
    fn categories_follow_names() {
        assert_eq!(sensor_category("PMU tdie3"), SensorCategory::Cpu);
        assert_eq!(sensor_category("PMU tdev8"), SensorCategory::Cpu);
        assert_eq!(sensor_category("PMU TP0s"), SensorCategory::Cpu);
        assert_eq!(sensor_category("PMU tcal"), SensorCategory::Cpu);
        assert_eq!(
            sensor_category("gas gauge battery"),
            SensorCategory::Battery
        );
        assert_eq!(sensor_category("NAND CH0 temp"), SensorCategory::Storage);
        assert_eq!(sensor_category("GPU Power Sensor"), SensorCategory::Gpu);
        assert_eq!(sensor_category("PMU vbuck7"), SensorCategory::Other);
        assert_eq!(sensor_category("als-temp"), SensorCategory::Other);
    }

    #[test]
    fn duplicate_names_get_suffixes() {
        let mut seen = HashMap::new();
        assert_eq!(unique_key("PMU tdie1", &mut seen), "PMU tdie1");
        assert_eq!(unique_key("PMU tdie1", &mut seen), "PMU tdie1#2");
        assert_eq!(unique_key("PMU tdie1", &mut seen), "PMU tdie1#3");
        assert_eq!(unique_key("PMU tdie2", &mut seen), "PMU tdie2");
    }

    #[test]
    fn values_outside_range_become_none() {
        assert_eq!(
            checked_value(SensorKind::Temperature, Some(48.5)),
            Some(48.5)
        );
        assert_eq!(checked_value(SensorKind::Temperature, Some(0.0)), None);
        assert_eq!(checked_value(SensorKind::Temperature, Some(200.0)), None);
        assert_eq!(checked_value(SensorKind::Temperature, Some(f32::NAN)), None);
        assert_eq!(checked_value(SensorKind::Voltage, Some(3.79)), Some(3.79));
        // 未标定的原始 ADC（Apple Silicon PMU 轨）落在量程外 → 「—」
        assert_eq!(checked_value(SensorKind::Voltage, Some(16_210.0)), None);
        assert_eq!(checked_value(SensorKind::Current, Some(-12.5)), Some(-12.5));
        assert_eq!(checked_value(SensorKind::Current, Some(15_826.0)), None);
        assert_eq!(checked_value(SensorKind::Voltage, None), None);
    }

    #[test]
    fn sensors_sort_by_category_then_name() {
        let mut sensors = vec![
            reading("PMU vbuck0", SensorKind::Voltage, Some(1.0)),
            reading("PMU tdie3", SensorKind::Temperature, Some(50.0)),
            reading("NAND CH0 temp", SensorKind::Temperature, Some(42.0)),
            reading("gas gauge battery", SensorKind::Temperature, Some(30.0)),
            reading("PMU tdie1", SensorKind::Temperature, Some(51.0)),
        ];
        sort_sensors(&mut sensors);
        let names: Vec<&str> = sensors.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "PMU tdie1",
                "PMU tdie3",
                "gas gauge battery",
                "NAND CH0 temp",
                "PMU vbuck0"
            ]
        );
    }

    #[test]
    fn battery_health_percent_is_rounded_and_clamped() {
        assert_eq!(battery_health_percent(Some(5_000), Some(4_600)), Some(92.0));
        assert_eq!(battery_health_percent(Some(5_000), Some(4_605)), Some(92.1));
        assert_eq!(battery_health_percent(Some(0), Some(4_605)), None);
        assert_eq!(battery_health_percent(Some(5_000), None), None);
        // 换过第三方电池（容量大于设计值）不显示 200%
        assert_eq!(
            battery_health_percent(Some(1_000), Some(9_000)),
            Some(150.0)
        );
    }

    #[test]
    fn time_remaining_sanitizes_sentinel_values() {
        assert_eq!(time_remaining_min(Some(125)), Some(125));
        assert_eq!(time_remaining_min(Some(0xFFFF)), None);
        assert_eq!(time_remaining_min(Some(0)), None);
        assert_eq!(time_remaining_min(Some(5_000)), None);
        assert_eq!(time_remaining_min(None), None);
    }

    #[test]
    fn time_to_full_only_accepts_charging_minutes_in_range() {
        assert_eq!(time_to_full_min(Some(125), true), Some(125));
        assert_eq!(time_to_full_min(Some(1_440), true), Some(1_440));
        // -1（IOPS 不可得）/ 0 / 缺失 / 超过 24h（含 65535）都不显示
        assert_eq!(time_to_full_min(Some(-1), true), None);
        assert_eq!(time_to_full_min(Some(0), true), None);
        assert_eq!(time_to_full_min(None, true), None);
        assert_eq!(time_to_full_min(Some(65_535), true), None);
        assert_eq!(time_to_full_min(Some(1_441), true), None);
        // 未充电时即使字典给了数值也不采用
        assert_eq!(time_to_full_min(Some(30), false), None);
    }

    #[test]
    fn battery_power_w_from_millivolt_and_milliamp() {
        assert_eq!(battery_power_w(Some(12_717), Some(-1_500)), Some(-19.1));
        assert_eq!(battery_power_w(Some(12_000), None), None);
    }

    #[test]
    fn battery_drain_w_is_negative_power_magnitude_only() {
        assert_eq!(battery_drain_w(Some(-10.3)), Some(10.3));
        assert_eq!(battery_drain_w(Some(20.4)), None, "充电功率不是耗电速率");
        assert_eq!(battery_drain_w(Some(0.0)), None);
        assert_eq!(battery_drain_w(None), None);
        assert_eq!(battery_drain_w(Some(f32::NAN)), None);
    }

    #[test]
    fn battery_texts_format_minutes_state_and_power() {
        assert_eq!(format_battery_minutes(Some(45)), "45 分钟");
        assert_eq!(format_battery_minutes(Some(60)), "1 小时");
        assert_eq!(format_battery_minutes(Some(125)), "2 小时 5 分");
        assert_eq!(format_battery_minutes(Some(312)), "5 小时 12 分");
        assert_eq!(format_battery_minutes(Some(0)), "—");
        assert_eq!(format_battery_minutes(None), "—");
        assert_eq!(
            battery_eta_text(BatteryState::Charging, Some(125), None),
            "充满还需 2 小时 5 分"
        );
        assert_eq!(
            battery_eta_text(BatteryState::Charging, None, Some(125)),
            "充满还需 —"
        );
        assert_eq!(
            battery_eta_text(BatteryState::Discharging, Some(30), Some(312)),
            "剩余 5 小时 12 分"
        );
        assert_eq!(
            battery_eta_text(BatteryState::Discharging, None, None),
            "剩余 —"
        );
        assert_eq!(
            battery_eta_text(BatteryState::Full, None, Some(99)),
            "已充满"
        );
        assert_eq!(battery_power_text(Some(-10.3)), "10.3 W");
        assert_eq!(battery_power_text(Some(0.0)), "0.0 W");
        assert_eq!(battery_power_text(None), "—");
    }

    #[test]
    fn smart_status_parses_diskutil_plist() {
        let plist = "<key>SMARTStatus</key>\n\t<string>Verified</string>\n";
        assert_eq!(parse_smart_status(plist), SmartStatus::Verified);
        let failing = "<key>SMARTStatus</key><string>Failing</string>";
        assert_eq!(parse_smart_status(failing), SmartStatus::Failing);
        let unsupported = "<key>SMARTStatus</key><string>Not Supported</string>";
        assert_eq!(parse_smart_status(unsupported), SmartStatus::Unsupported);
        assert_eq!(parse_smart_status("<plist></plist>"), SmartStatus::Unknown);
        assert_eq!(parse_smart_status(""), SmartStatus::Unknown);
    }

    #[test]
    fn plist_value_reads_first_key() {
        let plist = "<key>ParentWholeDisk</key>\n<string>disk3</string>\n<key>SMARTStatus</key><string>Verified</string>";
        assert_eq!(
            plist_value(plist, "ParentWholeDisk").as_deref(),
            Some("disk3")
        );
        assert_eq!(
            plist_value(plist, "SMARTStatus").as_deref(),
            Some("Verified")
        );
        assert_eq!(plist_value(plist, "Missing"), None);
    }

    #[test]
    fn volume_filter_drops_pseudo_and_internal_mounts() {
        assert!(is_user_volume("apfs", "/", 1_000));
        assert!(is_user_volume("apfs", "/System/Volumes/Data", 1_000));
        assert!(!is_user_volume("apfs", "/System/Volumes/VM", 1_000));
        assert!(!is_user_volume("apfs", "/System/Volumes/Preboot", 1_000));
        assert!(!is_user_volume("devfs", "/dev", 1_000));
        assert!(!is_user_volume(
            "autofs",
            "/System/Volumes/Data/home",
            1_000
        ));
        assert!(!is_user_volume("apfs", "/Volumes/Empty", 0));
    }
}
