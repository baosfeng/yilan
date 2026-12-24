//! 逐路传感器与风扇（只读）。
//!
//! macOS：温度与电源轨走 IOHID 私有 API（与 `thermal.rs` 同族符号），风扇走 SMC。
//! 任一数据源不可用只影响对应项：温度没了不影响风扇，反之亦然；全程不 panic、不塞假值。
//! 非 macOS：`open()` 返回 None，整块按「—」呈现。

#[cfg(any(target_os = "macos", test))]
use std::collections::HashMap;

#[cfg(target_os = "macos")]
use yilan_core::sort_sensors;
#[cfg(any(target_os = "macos", test))]
use yilan_core::unique_key;
#[cfg(any(target_os = "macos", test))]
use yilan_core::SensorReading;
use yilan_core::SensorSnapshot;

#[cfg(target_os = "macos")]
mod hid;
#[cfg(target_os = "macos")]
pub(crate) mod smc;

/// 传感器探针：打开一次（枚举 + 缓存名称），之后每次 `read` 只重取数值。
pub struct SensorProbe {
    #[cfg(target_os = "macos")]
    hid: Option<hid::HidProbe>,
    #[cfg(target_os = "macos")]
    smc: Option<smc::SmcProbe>,
}

impl SensorProbe {
    /// 打开探针；两个数据源都不可用时返回 None（整块降级）。
    #[cfg(target_os = "macos")]
    pub fn open() -> Option<Self> {
        let hid = hid::HidProbe::open();
        let smc = smc::SmcProbe::open();
        if hid.is_none() && smc.is_none() {
            return None;
        }
        Some(Self { hid, smc })
    }

    #[cfg(not(target_os = "macos"))]
    pub fn open() -> Option<Self> {
        None
    }

    /// 读一轮：逐路传感器 + 风扇。任一侧失败只是少了那一侧的数据。
    pub fn read(&self, now_ms: u64) -> SensorSnapshot {
        #[cfg(target_os = "macos")]
        {
            let mut sensors: Vec<SensorReading> = match &self.hid {
                Some(probe) => probe.read(),
                None => Vec::new(),
            };
            let fans = match &self.smc {
                Some(probe) => probe.fans(),
                None => Vec::new(),
            };
            dedupe(&mut sensors);
            sort_sensors(&mut sensors);
            SensorSnapshot {
                sampled_at_ms: now_ms,
                sensors,
                fans,
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            SensorSnapshot {
                sampled_at_ms: now_ms,
                sensors: Vec::new(),
                fans: Vec::new(),
            }
        }
    }
}

/// 同名传感器加 `#n` 后缀，保证前端 `key` 稳定唯一。
#[cfg(any(target_os = "macos", test))]
fn dedupe(sensors: &mut [SensorReading]) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for sensor in sensors.iter_mut() {
        sensor.key = unique_key(&sensor.name.clone(), &mut seen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::{SensorCategory, SensorKind};

    #[test]
    fn dedupe_keeps_first_occurrence_plain() {
        let mut sensors = vec![
            SensorReading {
                key: String::new(),
                name: "PMU tdie1".into(),
                category: SensorCategory::Cpu,
                kind: SensorKind::Temperature,
                value: Some(50.0),
            },
            SensorReading {
                key: String::new(),
                name: "PMU tdie1".into(),
                category: SensorCategory::Cpu,
                kind: SensorKind::Temperature,
                value: Some(51.0),
            },
        ];
        dedupe(&mut sensors);
        assert_eq!(sensors[0].key, "PMU tdie1");
        assert_eq!(sensors[1].key, "PMU tdie1#2");
    }
}
