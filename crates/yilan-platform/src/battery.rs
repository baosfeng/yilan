//! 电量：macOS 走 IOKit `IOPowerSources`，其余平台返回 None（台式机同样 None）。

use yilan_core::BatteryStats;

#[cfg(target_os = "macos")]
pub fn read() -> Option<BatteryStats> {
    macos::read()
}

#[cfg(not(target_os = "macos"))]
pub fn read() -> Option<BatteryStats> {
    None
}

#[cfg(target_os = "macos")]
mod macos {
    use yilan_core::{battery_from_capacity, BatteryStats};

    use crate::cf::{self, CFTypeRef};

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
                result = battery_from_capacity(current, max, charging, state == "AC Power");
                if result.is_some() {
                    break;
                }
            }
            cf::release(list);
            cf::release(blob);
            result
        }
    }
}
