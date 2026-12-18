//! 电量：macOS 走 IOKit `IOPowerSources`，其余平台返回 None（台式机同样 None）。
//! 电池健康（设计容量 / 循环 / 电压 / 电流）走 `AppleSmartBattery` 注册表项。

use yilan_core::{BatteryHealth, BatteryStats};

#[cfg(target_os = "macos")]
pub fn read() -> Option<BatteryStats> {
    macos::read()
}

#[cfg(not(target_os = "macos"))]
pub fn read() -> Option<BatteryStats> {
    None
}

/// 电池健康与电气读数；没有电池 / 读不到返回 None。
#[cfg(target_os = "macos")]
pub fn read_health() -> Option<BatteryHealth> {
    macos::read_health()
}

#[cfg(not(target_os = "macos"))]
pub fn read_health() -> Option<BatteryHealth> {
    None
}

#[cfg(target_os = "macos")]
mod macos {
    use yilan_core::{
        battery_from_iops, battery_health_percent, battery_power_w, time_remaining_min,
        BatteryHealth, BatteryStats,
    };

    use crate::cf::{self, CFTypeRef};
    use crate::iokit;

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPSCopyPowerSourcesInfo() -> CFTypeRef;
        fn IOPSCopyPowerSourcesList(blob: CFTypeRef) -> CFTypeRef;
        fn IOPSGetPowerSourceDescription(blob: CFTypeRef, source: CFTypeRef) -> CFTypeRef;
    }

    pub fn read() -> Option<BatteryStats> {
        unsafe {
            let blob = IOPSCopyPowerSourcesInfo();
            if blob.is_null() {
                return None;
            }
            let list = IOPSCopyPowerSourcesList(blob);
            let mut result = None;
            for source in cf::array_values(list) {
                let desc = IOPSGetPowerSourceDescription(blob, source);
                if desc.is_null() {
                    continue;
                }
                // 只认内置电池；外接 UPS / 键鼠电池跳过。
                let is_battery = cf::dict_get(desc, "Type")
                    .and_then(cf::string_value)
                    .is_some_and(|kind| kind == "InternalBattery");
                if !is_battery {
                    continue;
                }
                let current = cf::dict_get(desc, "Current Capacity").and_then(cf::number_i64);
                let max = cf::dict_get(desc, "Max Capacity").and_then(cf::number_i64);
                let charging = cf::dict_get(desc, "Is Charging")
                    .and_then(cf::boolean)
                    .unwrap_or(false);
                let state = cf::dict_get(desc, "Power Source State")
                    .and_then(cf::string_value)
                    .unwrap_or_default();
                let charged = cf::dict_get(desc, "Is Charged")
                    .and_then(cf::boolean)
                    .unwrap_or(false);
                let time_to_full =
                    cf::dict_get(desc, "Time to Full Charge").and_then(cf::number_i64);
                result = battery_from_iops(
                    current,
                    max,
                    charging,
                    state == "AC Power",
                    charged,
                    time_to_full,
                );
                if result.is_some() {
                    break;
                }
            }
            cf::release(list);
            cf::release(blob);
            result
        }
    }

    pub fn read_health() -> Option<BatteryHealth> {
        {
            let mut services = iokit::ServiceIterator::new("AppleSmartBattery")?;
            let service = services.next()?;
            // 容量相关键在 `BatteryData` 子字典里（顶层没有），其余在顶层。
            let data = dictionary(service, "BatteryData");
            let design = data.and_then(|dict| positive(dict, "DesignCapacity"));
            // `NominalChargeCapacity` 与「关于本机 / 系统信息」的最大容量一致；
            // `AppleRawMaxCapacity` 是含损耗的原始满充值，作为退路。
            let max = data
                .and_then(|dict| positive(dict, "NominalChargeCapacity"))
                .or_else(|| data.and_then(|dict| positive(dict, "AppleRawMaxCapacity")));
            let cycle = top_positive(service, "CycleCount");
            let voltage = top_positive(service, "Voltage");
            // 电流可以为 0（满电 / 充满停在电源上）或负值（放电），不能按「> 0」过滤。
            let amperage =
                top_signed(service, "Amperage").or_else(|| top_signed(service, "InstantAmperage"));
            let remaining = top_positive(service, "AvgTimeToEmpty")
                .or_else(|| top_positive(service, "TimeRemaining"));
            if let Some(dict) = data {
                cf::release(dict);
            }
            iokit::release_object(service);

            let power_w = battery_power_w(voltage, amperage.map(|value| value as i32));
            let health = BatteryHealth {
                design_capacity_mah: design,
                max_capacity_mah: max,
                cycle_count: cycle,
                health_percent: battery_health_percent(design, max),
                voltage_mv: voltage,
                amperage_ma: amperage.map(|value| value as i32),
                power_w,
                time_remaining_min: time_remaining_min(remaining),
            };
            // 全空说明这台机器没有内置电池。
            (health.design_capacity_mah.is_some() || health.voltage_mv.is_some()).then_some(health)
        }
    }

    /// 读一个子字典属性（+1 引用，调用方释放）。
    fn dictionary(service: iokit::IoObject, key: &str) -> Option<CFTypeRef> {
        let value = iokit::copy_property(service, key)?;
        if !cf::is_dictionary(value) {
            cf::release(value);
            return None;
        }
        Some(value)
    }

    /// 正数键（容量 / 循环 / 电压 / 时间）；0 视为缺失。
    fn positive(node: CFTypeRef, key: &str) -> Option<u32> {
        let value = cf::dict_get(node, key)?;
        let number = cf::number_i64(value);
        number.filter(|value| *value > 0).map(|value| value as u32)
    }

    /// 顶层正数键（拷贝属性后再取数，不能直接对 IoObject 调字典接口）。
    fn top_positive(service: iokit::IoObject, key: &str) -> Option<u32> {
        top_signed(service, key)
            .filter(|value| *value > 0)
            .map(|value| value as u32)
    }

    /// 顶层有符号键（电流，可为 0 或负）。
    fn top_signed(service: iokit::IoObject, key: &str) -> Option<i64> {
        let value = iokit::copy_property(service, key)?;
        let number = cf::number_i64(value);
        cf::release(value);
        number
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::BatteryState;

    /// 真机字段自洽（无电池 / 非 macOS 时整段跳过）：状态、ETA、功率口径与契约一致。
    #[test]
    fn live_battery_fields_are_coherent() {
        if let Some(battery) = read() {
            println!("live battery: {battery:?}");
            assert!(battery.percent <= 100);
            if !battery.charging {
                assert_eq!(battery.time_to_full_min, None, "未充电不给出充电 ETA");
            }
            if let Some(minutes) = battery.time_to_full_min {
                assert!(battery.charging);
                assert!((1..=1_440).contains(&minutes));
            }
            if battery.state == BatteryState::Full {
                assert!(battery.on_ac && !battery.charging);
            }
            if battery.charging {
                assert_eq!(battery.state, BatteryState::Charging);
            }
        }
        if let Some(health) = read_health() {
            println!("live battery_health: {health:?}");
            if let Some(watts) = health.power_w {
                assert!(watts.is_finite());
            }
            if let Some(minutes) = health.time_remaining_min {
                assert!((1..=1_440).contains(&minutes));
            }
        }
    }
}
