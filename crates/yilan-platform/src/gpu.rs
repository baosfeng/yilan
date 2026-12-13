//! GPU 利用率与显存：macOS 走 IOKit `IOAccelerator` 的 `PerformanceStatistics`。
//!
//! 冷读恒为 0，首帧由 `yilan-core` 的 `GpuGate` 丢弃；本层只做「系统 API → 值」翻译。

/// GPU 原始读数（未做首帧闸门）。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GpuRaw {
    /// 0..=1
    pub usage: f32,
    pub mem_used: Option<u64>,
    pub mem_total: Option<u64>,
}

#[cfg(target_os = "macos")]
pub fn read() -> Option<GpuRaw> {
    macos::read()
}

#[cfg(not(target_os = "macos"))]
pub fn read() -> Option<GpuRaw> {
    None
}

#[cfg(target_os = "macos")]
mod macos {
    use super::GpuRaw;
    use crate::cf::{self, CFTypeRef};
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
}
