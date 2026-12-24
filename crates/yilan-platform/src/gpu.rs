//! GPU 利用率、显存与扩展读数：macOS 走 IOKit `IOAccelerator` 的 `PerformanceStatistics`，
//! 频率 / 功耗走 IOReport（`dlopen` 私有库），温度走 SMC `Tg*` 键。
//!
//! 冷读恒为 0，首帧由 `yilan-core` 的 `GpuGate` 丢弃；本层只做「系统 API → 值」翻译。
//! 任一路私有 API 不可用只让对应字段为 None，不影响 usage / mem。

/// GPU 原始读数（未做首帧闸门）。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GpuRaw {
    /// 0..=1
    pub usage: f32,
    pub mem_used: Option<u64>,
    pub mem_total: Option<u64>,
}

/// GPU 扩展读数：频率 / 温度 / 功耗。拿不到的一律 None（不写假 0）。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GpuExtended {
    /// 平均频率 MHz（IOReport GPU Performance States × DVFS 表）
    pub freq_mhz: Option<u32>,
    /// 温度 ℃（SMC `Tg*`）
    pub temp_c: Option<f32>,
    /// 功耗 W（IOReport Energy Model GPU Energy 差分）
    pub power_w: Option<f32>,
}

#[cfg(target_os = "macos")]
pub fn read() -> Option<GpuRaw> {
    macos::read()
}

#[cfg(not(target_os = "macos"))]
pub fn read() -> Option<GpuRaw> {
    None
}

/// 每进程累计 GPU 执行时间（纳秒），键为 pid。
///
/// macOS：IOAccelerator 的子节点 `AGXDeviceUserClient` 上 `AppUsage[].accumulatedGPUTime`，
/// 按 `IOUserClientCreator` 的 pid 求和（同一进程的多个命令队列 / user client 合并）。
/// 拿不到 IOAccelerator 返回 None；能枚举但没有 GPU 客户端返回空表（Some）。
#[cfg(target_os = "macos")]
pub fn process_gpu_time() -> Option<std::collections::HashMap<u32, u64>> {
    macos::process_gpu_time()
}

#[cfg(not(target_os = "macos"))]
pub fn process_gpu_time() -> Option<std::collections::HashMap<u32, u64>> {
    None
}

/// 带状态的扩展探针：IOReport 需要订阅与上一帧采样，打开一次后每次读取做差分。
pub struct GpuProbe {
    #[cfg(target_os = "macos")]
    ioreport: Option<macos::IoReportProbe>,
    #[cfg(target_os = "macos")]
    smc: Option<crate::sensors::smc::SmcProbe>,
}

impl GpuProbe {
    #[cfg(target_os = "macos")]
    pub fn open() -> Self {
        Self {
            ioreport: macos::IoReportProbe::open(),
            smc: crate::sensors::smc::SmcProbe::open(),
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn open() -> Self {
        Self {}
    }

    /// 读一次扩展值；第一帧只有基线（freq / power 为 None），温度每次可读。
    #[cfg(target_os = "macos")]
    pub fn read_extended(&mut self) -> GpuExtended {
        let (freq_mhz, power_w) = match &mut self.ioreport {
            Some(probe) => probe.read(),
            None => (None, None),
        };
        let temp_c = self.smc.as_ref().and_then(|smc| smc.gpu_temp_c());
        GpuExtended {
            freq_mhz,
            temp_c,
            power_w,
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn read_extended(&mut self) -> GpuExtended {
        GpuExtended::default()
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::collections::HashMap;
    use std::ffi::{c_void, CString};
    use std::time::Instant;

    use yilan_core::{energy_to_joules, gpu_freq_mhz, power_w_from_energy};

    use super::GpuRaw;
    use crate::cf::{self, CFArrayRef, CFDictionaryRef, CFStringRef, CFTypeRef};
    use crate::iokit;

    pub fn read() -> Option<GpuRaw> {
        let mut services = iokit::ServiceIterator::new("IOAccelerator")?;
        let mut found = None;
        while let Some(service) = services.next() {
            if found.is_none() {
                if let Some(stats) = iokit::copy_property(service, "PerformanceStatistics") {
                    if let Some(usage) = percent(stats, "Device Utilization %")
                        .or_else(|| percent(stats, "Renderer Utilization %"))
                    {
                        found = Some(GpuRaw {
                            usage,
                            mem_used: bytes(stats, "In use system memory"),
                            mem_total: bytes(stats, "Alloc system memory"),
                        });
                    }
                    cf::release(stats);
                }
            }
            iokit::release_object(service);
        }
        found
    }

    /// `"Device Utilization %"` 是 0..=100 的数字，归一化到 0..=1。
    fn percent(stats: CFTypeRef, key: &str) -> Option<f32> {
        let value = cf::dict_get(stats, key).and_then(cf::number_f64)?;
        if !value.is_finite() || value < 0.0 {
            return None;
        }
        Some((value / 100.0).clamp(0.0, 1.0) as f32)
    }

    fn bytes(stats: CFTypeRef, key: &str) -> Option<u64> {
        let value = cf::dict_get(stats, key).and_then(cf::number_i64)?;
        (value >= 0).then_some(value as u64)
    }

    // ---------- IOReport：GPU 频率（GPUPH 驻留）与功耗（GPU Energy 差分） ----------

    type FnCopyChannels =
        unsafe extern "C" fn(CFStringRef, CFStringRef, u64, u64, u64) -> CFDictionaryRef;
    type FnCreateSubscription = unsafe extern "C" fn(
        CFTypeRef,
        CFDictionaryRef,
        *mut CFDictionaryRef,
        u64,
        CFTypeRef,
    ) -> *const c_void;
    type FnCreateSamples =
        unsafe extern "C" fn(*const c_void, CFDictionaryRef, CFTypeRef) -> CFDictionaryRef;
    type FnCreateDelta =
        unsafe extern "C" fn(CFDictionaryRef, CFDictionaryRef, CFTypeRef) -> CFDictionaryRef;
    type FnChannelString = unsafe extern "C" fn(CFDictionaryRef) -> CFStringRef;
    type FnSimpleValue = unsafe extern "C" fn(CFDictionaryRef, i32) -> i64;
    type FnStateCount = unsafe extern "C" fn(CFDictionaryRef) -> i32;
    type FnStateName = unsafe extern "C" fn(CFDictionaryRef, i32) -> CFStringRef;
    type FnStateResidency = unsafe extern "C" fn(CFDictionaryRef, i32) -> i64;

    struct Api {
        copy_channels_in_group: FnCopyChannels,
        create_subscription: FnCreateSubscription,
        create_samples: FnCreateSamples,
        create_samples_delta: FnCreateDelta,
        channel_get_group: FnChannelString,
        channel_get_sub_group: FnChannelString,
        channel_get_channel_name: FnChannelString,
        channel_get_unit_label: FnChannelString,
        simple_get_integer_value: FnSimpleValue,
        state_get_count: FnStateCount,
        state_get_name_for_index: FnStateName,
        state_get_residency: FnStateResidency,
    }

    /// IOReport 是私有库：`dlopen` 失败或符号缺失整块降级（返回 None）。
    fn load_api() -> Option<Api> {
        let path = CString::new("libIOReport.dylib").ok()?;
        let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY) };
        if handle.is_null() {
            return None;
        }
        unsafe {
            Some(Api {
                copy_channels_in_group: symbol(handle, "IOReportCopyChannelsInGroup")?,
                create_subscription: symbol(handle, "IOReportCreateSubscription")?,
                create_samples: symbol(handle, "IOReportCreateSamples")?,
                create_samples_delta: symbol(handle, "IOReportCreateSamplesDelta")?,
                channel_get_group: symbol(handle, "IOReportChannelGetGroup")?,
                channel_get_sub_group: symbol(handle, "IOReportChannelGetSubGroup")?,
                channel_get_channel_name: symbol(handle, "IOReportChannelGetChannelName")?,
                channel_get_unit_label: symbol(handle, "IOReportChannelGetUnitLabel")?,
                simple_get_integer_value: symbol(handle, "IOReportSimpleGetIntegerValue")?,
                state_get_count: symbol(handle, "IOReportStateGetCount")?,
                state_get_name_for_index: symbol(handle, "IOReportStateGetNameForIndex")?,
                state_get_residency: symbol(handle, "IOReportStateGetResidency")?,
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

    /// 一组 IOReport 频道（订阅后的 channels + 上一帧 sample）。
    struct Subscription {
        subscription: *const c_void,
        channels: CFDictionaryRef,
        previous: Option<CFDictionaryRef>,
    }

    impl Subscription {
        fn open(api: &Api, group: &str) -> Option<Self> {
            let group = cf::cf_string(group)?;
            let channels =
                unsafe { (api.copy_channels_in_group)(group, std::ptr::null(), 0, 0, 0) };
            cf::release(group);
            if channels.is_null() {
                return None;
            }
            let mut subscribed: CFDictionaryRef = std::ptr::null();
            let subscription = unsafe {
                (api.create_subscription)(
                    std::ptr::null(),
                    channels,
                    &mut subscribed,
                    0,
                    std::ptr::null(),
                )
            };
            cf::release(channels);
            if subscription.is_null() || subscribed.is_null() {
                if !subscription.is_null() {
                    cf::release(subscription);
                }
                if !subscribed.is_null() {
                    cf::release(subscribed);
                }
                return None;
            }
            Some(Self {
                subscription,
                channels: subscribed,
                previous: None,
            })
        }

        /// 采一帧；有上一帧时返回增量字典（调用方释放），第一帧返回 None。
        fn delta(&mut self, api: &Api) -> Option<CFDictionaryRef> {
            let current =
                unsafe { (api.create_samples)(self.subscription, self.channels, std::ptr::null()) };
            if current.is_null() {
                return None;
            }
            let delta = match self.previous {
                Some(previous) => {
                    let delta =
                        unsafe { (api.create_samples_delta)(previous, current, std::ptr::null()) };
                    (!delta.is_null()).then_some(delta)
                }
                None => None,
            };
            if let Some(previous) = self.previous.take() {
                cf::release(previous);
            }
            self.previous = Some(current);
            delta
        }
    }

    impl Drop for Subscription {
        fn drop(&mut self) {
            if let Some(previous) = self.previous.take() {
                cf::release(previous);
            }
            cf::release(self.channels);
            cf::release(self.subscription);
        }
    }

    /// 一帧增量字典里的频道数组。
    fn channels(delta: CFDictionaryRef) -> Vec<CFTypeRef> {
        let Some(array) = cf::dict_get(delta, "IOReportChannels") else {
            return Vec::new();
        };
        cf::array_values(array as CFArrayRef)
    }

    fn channel_name(api: &Api, item: CFTypeRef) -> Option<String> {
        let name = unsafe { (api.channel_get_channel_name)(item) };
        cf::string_value(name)
    }

    /// `GPU Stats / GPU Performance States / GPUPH` 的驻留分布 → 加权平均频率。
    fn gpu_frequency(api: &Api, delta: CFDictionaryRef, freqs_mhz: &[u32]) -> Option<u32> {
        for item in channels(delta) {
            if channel_name(api, item).as_deref() != Some("GPUPH") {
                continue;
            }
            let subgroup = unsafe { (api.channel_get_sub_group)(item) };
            if cf::string_value(subgroup).as_deref() != Some("GPU Performance States") {
                continue;
            }
            let count = unsafe { (api.state_get_count)(item) }.max(0);
            let mut states = Vec::with_capacity(count as usize);
            for index in 0..count {
                let name = unsafe { (api.state_get_name_for_index)(item, index) };
                let name = cf::string_value(name).unwrap_or_else(|| format!("S{index}"));
                let residency = unsafe { (api.state_get_residency)(item, index) };
                states.push((name, residency));
            }
            return gpu_freq_mhz(&states, freqs_mhz);
        }
        None
    }

    /// `Energy Model / GPU Energy` 的增量（单位见 channel unit label）→ 功率 W。
    fn gpu_power(api: &Api, delta: CFDictionaryRef, dt_ms: u64) -> Option<f32> {
        let mut joules = 0f64;
        let mut found = false;
        for item in channels(delta) {
            if channel_name(api, item).as_deref() != Some("GPU Energy") {
                continue;
            }
            let group = unsafe { (api.channel_get_group)(item) };
            if cf::string_value(group).as_deref() != Some("Energy Model") {
                continue;
            }
            let value = unsafe { (api.simple_get_integer_value)(item, 0) };
            if value < 0 {
                continue;
            }
            let unit = unsafe { (api.channel_get_unit_label)(item) };
            let Some(unit) = cf::string_value(unit) else {
                continue;
            };
            let Some(energy) = energy_to_joules(value as f64, unit.trim()) else {
                continue;
            };
            joules += energy;
            found = true;
        }
        if !found {
            return None;
        }
        power_w_from_energy(joules, dt_ms)
    }

    /// IOReport 探针：两个订阅（GPU Stats / Energy Model）共享一个采样时刻。
    pub struct IoReportProbe {
        api: Api,
        gpu_stats: Subscription,
        energy_model: Subscription,
        freqs_mhz: Vec<u32>,
        last: Option<Instant>,
    }

    impl IoReportProbe {
        pub fn open() -> Option<Self> {
            let api = load_api()?;
            let gpu_stats = Subscription::open(&api, "GPU Stats")?;
            let energy_model = Subscription::open(&api, "Energy Model")?;
            Some(Self {
                api,
                gpu_stats,
                energy_model,
                freqs_mhz: load_gpu_freqs(),
                last: None,
            })
        }

        /// 返回 (平均频率 MHz, GPU 功耗 W)；第一帧或该路不可得为 None。
        pub fn read(&mut self) -> (Option<u32>, Option<f32>) {
            let now = Instant::now();
            let stats = self.gpu_stats.delta(&self.api);
            let energy = self.energy_model.delta(&self.api);
            let dt_ms = self
                .last
                .map(|previous| now.duration_since(previous).as_millis() as u64)
                .unwrap_or(0);
            self.last = Some(now);

            let freq = stats.and_then(|delta| {
                let value = gpu_frequency(&self.api, delta, &self.freqs_mhz);
                cf::release(delta);
                value
            });
            let power = energy.and_then(|delta| {
                let value = gpu_power(&self.api, delta, dt_ms);
                cf::release(delta);
                value
            });
            (freq, power)
        }
    }

    /// 每进程累计 GPU 执行时间（ns）：遍历所有 IOAccelerator 的子节点 `AGXDeviceUserClient`。
    pub fn process_gpu_time() -> Option<HashMap<u32, u64>> {
        let mut services = iokit::ServiceIterator::new("IOAccelerator")?;
        let mut out: HashMap<u32, u64> = HashMap::new();
        while let Some(service) = services.next() {
            if let Some(mut children) = iokit::ChildIterator::new(service) {
                while let Some(child) = children.next() {
                    if let (Some(pid), Some(ns)) = (creator_pid(child), app_usage_ns(child)) {
                        let slot = out.entry(pid).or_insert(0);
                        *slot = slot.saturating_add(ns);
                    }
                    iokit::release_object(child);
                }
            }
            iokit::release_object(service);
        }
        Some(out)
    }

    /// `IOUserClientCreator` 形如 `"pid 490, WindowServer"` → 490。
    fn creator_pid(service: iokit::IoObject) -> Option<u32> {
        let value = iokit::copy_property(service, "IOUserClientCreator")?;
        let text = cf::string_value(value);
        cf::release(value);
        parse_creator_pid(&text?)
    }

    pub(super) fn parse_creator_pid(text: &str) -> Option<u32> {
        text.strip_prefix("pid ")?
            .split(',')
            .next()?
            .trim()
            .parse()
            .ok()
    }

    /// `AppUsage` 是 CFArray<CFDictionary>，每项 `accumulatedGPUTime`（ns）；空表 / 字段缺失 → None。
    fn app_usage_ns(service: iokit::IoObject) -> Option<u64> {
        let value = iokit::copy_property(service, "AppUsage")?;
        let mut total = 0u64;
        let mut found = false;
        for item in cf::array_values(value as CFArrayRef) {
            if let Some(ns) = cf::dict_get(item, "accumulatedGPUTime").and_then(cf::number_i64) {
                if ns >= 0 {
                    total = total.saturating_add(ns as u64);
                    found = true;
                }
            }
        }
        cf::release(value);
        found.then_some(total)
    }

    /// `voltage-states9` 的 CFData：每 8 字节 `(freq_hz u32 小端, voltage_mv u32 小端)`。
    pub(super) fn parse_dvfs_mhz(bytes: &[u8]) -> Vec<u32> {
        bytes
            .as_chunks::<8>()
            .0
            .iter()
            .filter_map(|pair| {
                let hz = u32::from_le_bytes([pair[0], pair[1], pair[2], pair[3]]);
                (hz > 0).then_some(hz / 1_000_000)
            })
            .collect()
    }

    /// 从 `AppleARMIODevice` 的 pmgr 节点读 GPU DVFS 频率表（MHz）；没有表返回空。
    fn load_gpu_freqs() -> Vec<u32> {
        let Some(mut services) = iokit::ServiceIterator::new("AppleARMIODevice") else {
            return Vec::new();
        };
        while let Some(service) = services.next() {
            let freqs = iokit::copy_property(service, "voltage-states9")
                .map(|value| {
                    let bytes = cf::data_bytes(value);
                    cf::release(value);
                    bytes
                        .map(|bytes| parse_dvfs_mhz(&bytes))
                        .unwrap_or_default()
                })
                .unwrap_or_default();
            iokit::release_object(service);
            if !freqs.is_empty() {
                return freqs;
            }
        }
        Vec::new()
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// 真机自检：扩展探针两帧后频率/功耗/温度至少字段合法；拿不到允许 None。
    #[test]
    fn extended_probe_is_sane_or_absent() {
        let mut probe = GpuProbe::open();
        let first = probe.read_extended();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let second = probe.read_extended();
        // 第一帧只有基线：频率/功耗必须 None（温度可读）。
        assert_eq!(first.freq_mhz, None);
        assert_eq!(first.power_w, None);
        if let Some(freq) = second.freq_mhz {
            assert!((100..=5_000).contains(&freq), "频率越界: {freq}");
        }
        if let Some(power) = second.power_w {
            assert!((0.0..=1000.0).contains(&power), "功耗越界: {power}");
        }
        if let Some(temp) = second.temp_c {
            assert!((1.0..=150.0).contains(&temp), "温度越界: {temp}");
        }
    }

    #[test]
    fn creator_pid_parses_ioreg_strings() {
        assert_eq!(macos::parse_creator_pid("pid 490, WindowServer"), Some(490));
        assert_eq!(macos::parse_creator_pid("pid 1, launchd"), Some(1));
        assert_eq!(macos::parse_creator_pid("WindowServer"), None);
        assert_eq!(macos::parse_creator_pid("pid abc, x"), None);
        assert_eq!(macos::parse_creator_pid("pid "), None);
    }

    /// 真机冒烟：能枚举时 pid 均 > 0；空表 / None 都允许（VM / 无 GPU 客户端）。
    #[test]
    fn process_gpu_time_smoke() {
        if let Some(map) = process_gpu_time() {
            assert!(map.keys().all(|pid| *pid > 0));
            if std::env::var("YILAN_DUMP_PROC_GPU").is_ok() {
                let mut entries: Vec<(u32, u64)> = map.into_iter().collect();
                entries.sort_by_key(|entry| std::cmp::Reverse(entry.1));
                for (pid, ns) in entries.iter().take(8) {
                    println!("PROC_GPU {pid} {ns}");
                }
            }
        }
    }

    #[test]
    fn dvfs_table_parses_pairs_and_skips_zero() {
        let mut bytes = Vec::new();
        for (freq, volt) in [(0u32, 400u32), (388_800_000, 621), (1_296_000_000, 868)] {
            bytes.extend_from_slice(&freq.to_le_bytes());
            bytes.extend_from_slice(&volt.to_le_bytes());
        }
        assert_eq!(macos::parse_dvfs_mhz(&bytes), vec![388, 1296]);
        assert!(macos::parse_dvfs_mhz(&[0u8; 5]).is_empty());
    }
}
