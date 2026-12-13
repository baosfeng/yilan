//! SoC 温度：macOS 走 IOHID 私有 API（`dlopen` + `dlsym`），只读 PMU `tdie` 传感器。
//!
//! 私有 API 随时可能变：任一步失败整块返回 None，不 panic、不塞假值。
//! 建客户端（~70ms）只在 `open` 发生一次，之后每次读取只重取事件，远低于 5ms。

/// 温度探针：持有 IOHID 客户端与服务列表，`Drop` 时成对释放。
pub struct ThermalProbe {
    #[cfg(target_os = "macos")]
    inner: macos::Probe,
}

impl ThermalProbe {
    /// 打开探针；非 macOS 或私有 API 不可用时返回 None（整块降级）。
    #[cfg(target_os = "macos")]
    pub fn open() -> Option<Self> {
        macos::Probe::open().map(|inner| Self { inner })
    }

    #[cfg(not(target_os = "macos"))]
    pub fn open() -> Option<Self> {
        None
    }

    /// 当前 SoC 温度（摄氏度）；读不到返回 None。
    #[cfg(target_os = "macos")]
    pub fn cpu_temp_c(&self) -> Option<f32> {
        self.inner.cpu_temp_c()
    }

    #[cfg(not(target_os = "macos"))]
    pub fn cpu_temp_c(&self) -> Option<f32> {
        None
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{c_void, CString};

    use crate::cf::{self, CFArrayRef, CFTypeRef};

    /// kIOHIDEventTypeTemperature
    const EVENT_TYPE_TEMPERATURE: i64 = 15;
    /// IOHIDEventFieldBase(kIOHIDEventTypeTemperature) = type << 16
    const FIELD_TEMPERATURE: i32 = (EVENT_TYPE_TEMPERATURE as i32) << 16;
    /// 温度传感器的 HID 匹配口径（AppleVendor 页的温度传感器）。
    const VENDOR_USAGE_PAGE: i32 = 0xff00;
    const TEMPERATURE_USAGE: i32 = 0x0005;

    type FnCreate = unsafe extern "C" fn(*const c_void) -> *mut c_void;
    type FnSetMatching = unsafe extern "C" fn(*mut c_void, CFTypeRef);
    type FnCopyServices = unsafe extern "C" fn(*mut c_void) -> CFArrayRef;
    type FnCopyProperty = unsafe extern "C" fn(*const c_void, CFTypeRef) -> CFTypeRef;
    type FnCopyEvent = unsafe extern "C" fn(*const c_void, i64, i32, i64) -> CFTypeRef;
    type FnGetFloat = unsafe extern "C" fn(CFTypeRef, i32) -> f64;

    struct HidApi {
        create: FnCreate,
        set_matching: FnSetMatching,
        copy_services: FnCopyServices,
        copy_property: FnCopyProperty,
        copy_event: FnCopyEvent,
        get_float: FnGetFloat,
    }

    /// 一次打开、反复读取的探针；句柄在 Drop 里成对释放。
    pub struct Probe {
        api: HidApi,
        client: *mut c_void,
        services: CFArrayRef,
        /// 只保留 PMU `tdie` 传感器的下标（2–4 个），每次读取只重取这几路事件。
        sensors: Vec<usize>,
    }

    impl Probe {
        pub fn open() -> Option<Self> {
            let api = load()?;
            unsafe {
                let page = cf::number_i32(VENDOR_USAGE_PAGE)?;
                let usage = cf::number_i32(TEMPERATURE_USAGE)?;
                let matching =
                    cf::make_dict(&[("PrimaryUsagePage", page), ("PrimaryUsage", usage)]);
                cf::release(page);
                cf::release(usage);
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
                let sensors = select_sensors(&api, services);
                if sensors.is_empty() {
                    cf::release(services);
                    cf::release(client);
                    return None;
                }
                Some(Self {
                    api,
                    client,
                    services,
                    sensors,
                })
            }
        }

        /// 取 PMU `tdie` 传感器的最高温度；没有 tdie 时用全部温度传感器的最高值。
        pub fn cpu_temp_c(&self) -> Option<f32> {
            unsafe {
                let mut die: Vec<f32> = Vec::new();
                let mut all: Vec<f32> = Vec::new();
                for index in self.sensors.iter().copied() {
                    let Some(service) = cf::array_at(self.services, index) else {
                        continue;
                    };
                    let event = (self.api.copy_event)(service, EVENT_TYPE_TEMPERATURE, 0, 0);
                    if event.is_null() {
                        continue;
                    }
                    let value = (self.api.get_float)(event, FIELD_TEMPERATURE);
                    cf::release(event);
                    if !(1.0..150.0).contains(&value) {
                        continue;
                    }
                    let value = value as f32;
                    all.push(value);
                    if is_die_sensor(&self.api, service) {
                        die.push(value);
                    }
                }
                let pool = if die.is_empty() { &all } else { &die };
                pool.iter().copied().reduce(f32::max)
            }
        }
    }

    impl Drop for Probe {
        fn drop(&mut self) {
            cf::release(self.services);
            cf::release(self.client);
        }
    }

    unsafe fn is_die_sensor(api: &HidApi, service: CFTypeRef) -> bool {
        let Some(key) = cf::cf_string("Product") else {
            return false;
        };
        let product = (api.copy_property)(service, key);
        cf::release(key);
        if product.is_null() {
            return false;
        }
        let is_die = cf::string_value(product).is_some_and(|name| name.contains("tdie"));
        cf::release(product);
        is_die
    }

    /// 打开时筛一次传感器：优先 PMU `tdie`；没有就退回前 16 路温度传感器。
    unsafe fn select_sensors(api: &HidApi, services: CFArrayRef) -> Vec<usize> {
        let count = cf::array_len(services);
        let mut die = Vec::new();
        for index in 0..count {
            if let Some(service) = cf::array_at(services, index) {
                if is_die_sensor(api, service) {
                    die.push(index);
                }
            }
        }
        if die.is_empty() {
            (0..count.min(16)).collect()
        } else {
            die
        }
    }

    /// 一次性解析 IOKit 里的 IOHID 符号；任何一个缺失即整块不可用。
    fn load() -> Option<HidApi> {
        let path =
            CString::new("/System/Library/Frameworks/IOKit.framework/Versions/A/IOKit").ok()?;
        let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY) };
        if handle.is_null() {
            return None;
        }
        unsafe {
            Some(HidApi {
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
}
