//! IOHID 逐路传感器：温度（0xff00/5）与电源轨电压/电流（0xff08/3、0xff08/2）。
//!
//! 私有 API 细节：
//! - 温度事件 `kIOHIDEventTypeTemperature = 15`，取值字段 `type << 16`；
//! - 电源轨事件类型实测为 25（`0xff08` 页的 Apple 厂商事件），字段同样 `type << 16`；
//! - `Product` 属性给出传感器名（`PMU tdie3` / `gas gauge battery` / `NAND CH0 temp`）。
//!
//! 名称在 `open` 时读一遍缓存，之后每轮只做 CopyEvent + GetFloatValue。

use std::ffi::{c_void, CString};

use yilan_core::{sensor_category, SensorKind, SensorReading};

use crate::cf::{self, CFArrayRef, CFTypeRef};

/// kIOHIDEventTypeTemperature
const EVENT_TYPE_TEMPERATURE: i64 = 15;
/// AppleVendor 电源传感器事件类型（电压 / 电流同型）。
const EVENT_TYPE_POWER: i64 = 25;
/// AppleVendor 温度传感器 usage page / usage。
const TEMPERATURE_PAGE: i32 = 0xff00;
const TEMPERATURE_USAGE: i32 = 0x0005;
/// AppleVendor 电源传感器 usage page（电压 3、电流 2）。
const POWER_PAGE: i32 = 0xff08;
const VOLTAGE_USAGE: i32 = 3;
const CURRENT_USAGE: i32 = 2;

type FnCreate = unsafe extern "C" fn(*const c_void) -> *mut c_void;
type FnSetMatching = unsafe extern "C" fn(*mut c_void, CFTypeRef);
type FnCopyServices = unsafe extern "C" fn(*mut c_void) -> CFArrayRef;
type FnCopyProperty = unsafe extern "C" fn(*const c_void, CFTypeRef) -> CFTypeRef;
type FnCopyEvent = unsafe extern "C" fn(*const c_void, i64, u32, u64) -> CFTypeRef;
type FnGetFloat = unsafe extern "C" fn(CFTypeRef, i32) -> f64;

struct Api {
    create: FnCreate,
    set_matching: FnSetMatching,
    copy_services: FnCopyServices,
    copy_property: FnCopyProperty,
    copy_event: FnCopyEvent,
    get_float: FnGetFloat,
}

/// 一组同 kind 的传感器（温度 / 电压 / 电流）。
struct Group {
    kind: SensorKind,
    event_type: i64,
    client: *mut c_void,
    services: CFArrayRef,
    /// (下标, 名称)，`open` 时缓存。
    entries: Vec<(usize, String)>,
}

impl Group {
    unsafe fn open(
        api: &Api,
        kind: SensorKind,
        page: i32,
        usage: i32,
        event_type: i64,
    ) -> Option<Self> {
        let page_number = cf::number_i32(page)?;
        let usage_number = cf::number_i32(usage)?;
        let matching = cf::make_dict(&[
            ("PrimaryUsagePage", page_number),
            ("PrimaryUsage", usage_number),
        ]);
        cf::release(page_number);
        cf::release(usage_number);
        let matching = matching?;
        let client = (api.create)(std::ptr::null());
        if client.is_null() {
            cf::release(matching);
            return None;
        }
        (api.set_matching)(client, matching);
        cf::release(matching);
        let services = (api.copy_services)(client);
        if services.is_null() {
            cf::release(client);
            return None;
        }
        let mut entries = Vec::new();
        for index in 0..cf::array_len(services) {
            let Some(service) = cf::array_at(services, index) else {
                continue;
            };
            let Some(name) = product_name(api, service) else {
                continue;
            };
            entries.push((index, name));
        }
        if entries.is_empty() {
            cf::release(services);
            cf::release(client);
            return None;
        }
        Some(Self {
            kind,
            event_type,
            client,
            services,
            entries,
        })
    }

    /// 读本轮全部值；读不到的传感器直接跳过（不塞 0）。
    unsafe fn read(&self, api: &Api, out: &mut Vec<SensorReading>) {
        let field = (self.event_type as i32) << 16;
        for (index, name) in &self.entries {
            let Some(service) = cf::array_at(self.services, *index) else {
                continue;
            };
            let event = (api.copy_event)(service, self.event_type, 0, 0);
            if event.is_null() {
                continue;
            }
            let value = (api.get_float)(event, field) as f32;
            cf::release(event);
            out.push(SensorReading {
                key: String::new(),
                name: name.clone(),
                category: sensor_category(name),
                kind: self.kind,
                // 越界（含 Apple Silicon 未标定的电源轨原始 ADC）→ None
                value: yilan_core::checked_value(self.kind, Some(value)),
            });
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        cf::release(self.services);
        cf::release(self.client);
    }
}

/// 持有温度 / 电压 / 电流三组传感器的探针。
pub struct HidProbe {
    api: Api,
    groups: Vec<Group>,
}

impl HidProbe {
    pub fn open() -> Option<Self> {
        let api = load()?;
        let mut groups = Vec::new();
        unsafe {
            if let Some(group) = Group::open(
                &api,
                SensorKind::Temperature,
                TEMPERATURE_PAGE,
                TEMPERATURE_USAGE,
                EVENT_TYPE_TEMPERATURE,
            ) {
                groups.push(group);
            }
            if let Some(group) = Group::open(
                &api,
                SensorKind::Voltage,
                POWER_PAGE,
                VOLTAGE_USAGE,
                EVENT_TYPE_POWER,
            ) {
                groups.push(group);
            }
            if let Some(group) = Group::open(
                &api,
                SensorKind::Current,
                POWER_PAGE,
                CURRENT_USAGE,
                EVENT_TYPE_POWER,
            ) {
                groups.push(group);
            }
        }
        if groups.is_empty() {
            return None;
        }
        Some(Self { api, groups })
    }

    pub fn read(&self) -> Vec<SensorReading> {
        let mut out = Vec::new();
        for group in &self.groups {
            unsafe { group.read(&self.api, &mut out) };
        }
        out
    }
}

unsafe fn product_name(api: &Api, service: CFTypeRef) -> Option<String> {
    let key = cf::cf_string("Product")?;
    let value = (api.copy_property)(service, key);
    cf::release(key);
    if value.is_null() {
        return None;
    }
    let name = cf::string_value(value);
    cf::release(value);
    name.filter(|text| !text.trim().is_empty())
}

fn load() -> Option<Api> {
    let path = CString::new("/System/Library/Frameworks/IOKit.framework/Versions/A/IOKit").ok()?;
    let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY) };
    if handle.is_null() {
        return None;
    }
    unsafe {
        Some(Api {
            create: symbol(handle, "IOHIDEventSystemClientCreate")?,
            set_matching: symbol(handle, "IOHIDEventSystemClientSetMatching")?,
            copy_services: symbol(handle, "IOHIDEventSystemClientCopyServices")?,
            copy_property: symbol(handle, "IOHIDServiceClientCopyProperty")?,
            copy_event: symbol(handle, "IOHIDServiceClientCopyEvent")?,
            get_float: symbol(handle, "IOHIDEventGetFloatValue")?,
        })
    }
}

unsafe fn symbol<T: Copy>(handle: *mut c_void, name: &str) -> Option<T> {
    let name = CString::new(name).ok()?;
    let pointer = libc::dlsym(handle, name.as_ptr());
    if pointer.is_null() {
        return None;
    }
    Some(std::mem::transmute_copy(&pointer))
}
