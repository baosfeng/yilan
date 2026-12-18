//! 内存四段、压力等级与系统负载。
//!
//! macOS：`host_statistics64` 取页数、`hw.pagesize` 运行时取页大小（本机 16384，禁止写死 4096）、
//! `kern.memorystatus_vm_pressure_level` 取压力、`getloadavg` 取负载。

use yilan_core::{MemoryPages, PressureLevel, SwapUsage};

/// 一次内存读数：页大小 + 四段页数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryRead {
    pub page_size: u64,
    pub pages: MemoryPages,
}

#[cfg(target_os = "macos")]
pub fn read() -> Option<MemoryRead> {
    macos::read()
}

#[cfg(not(target_os = "macos"))]
pub fn read() -> Option<MemoryRead> {
    None
}

/// 内存压力等级；取不到按 Normal（不 panic、不塞 warning）。
#[cfg(target_os = "macos")]
pub fn pressure() -> PressureLevel {
    macos::pressure()
}

#[cfg(not(target_os = "macos"))]
pub fn pressure() -> PressureLevel {
    PressureLevel::Normal
}

/// `vm.swapusage` 的 total / used（字节，已归一）；非 macOS、syscall 失败或无 swap 返回 None。
#[cfg(target_os = "macos")]
pub fn swap_usage() -> Option<SwapUsage> {
    macos::swap_usage()
}

#[cfg(not(target_os = "macos"))]
pub fn swap_usage() -> Option<SwapUsage> {
    None
}

/// 内存压力百分比 0..=100（100 - `kern.memorystatus_level`，Activity Monitor 同源）；取不到 None。
#[cfg(target_os = "macos")]
pub fn pressure_percent() -> Option<f32> {
    macos::pressure_percent()
}

#[cfg(not(target_os = "macos"))]
pub fn pressure_percent() -> Option<f32> {
    None
}

/// 1 / 5 / 15 分钟负载；不支持 `getloadavg` 的平台返回 None。
#[cfg(unix)]
pub fn load_average() -> Option<[f64; 3]> {
    let mut loads = [0f64; 3];
    let rc = unsafe { libc::getloadavg(loads.as_mut_ptr(), 3) };
    (rc == 3).then_some(loads)
}

#[cfg(not(unix))]
pub fn load_average() -> Option<[f64; 3]> {
    None
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{MemoryRead, PressureLevel, SwapUsage};
    use yilan_core::MemoryPages;

    /// `mach/vm_statistics.h` 的 `vm_statistics64`（字段顺序与宽度照抄，勿调整）。
    #[repr(C)]
    #[derive(Default)]
    struct VmStatistics64 {
        free_count: u32,
        active_count: u32,
        inactive_count: u32,
        wire_count: u32,
        zero_fill_count: u64,
        reactivations: u64,
        pageins: u64,
        pageouts: u64,
        faults: u64,
        cow_faults: u64,
        lookups: u64,
        hits: u64,
        purges: u64,
        purgeable_count: u32,
        speculative_count: u32,
        decompressions: u64,
        compressions: u64,
        swapins: u64,
        swapouts: u64,
        compressor_page_count: u32,
        throttled_count: u32,
        external_page_count: u32,
        internal_page_count: u32,
        total_uncompressed_pages_in_compressor: u64,
    }

    const HOST_VM_INFO64: i32 = 4;

    extern "C" {
        fn mach_host_self() -> u32;
        fn host_statistics64(host: u32, flavor: i32, info: *mut i32, count: *mut u32) -> i32;
    }

    pub fn read() -> Option<MemoryRead> {
        let page_size = sysctl_u64("hw.pagesize")?;
        if page_size == 0 {
            return None;
        }
        let mut stats = VmStatistics64::default();
        let mut count = (std::mem::size_of::<VmStatistics64>() / std::mem::size_of::<i32>()) as u32;
        let kr = unsafe {
            host_statistics64(
                mach_host_self(),
                HOST_VM_INFO64,
                (&mut stats as *mut VmStatistics64).cast(),
                &mut count,
            )
        };
        if kr != 0 {
            return None;
        }
        // 段口径：wired=wire；compressed=压缩器页；
        // app=internal-purgeable（近似「应用内存」）；cached=external（文件缓存）。
        let pages = MemoryPages {
            wired: stats.wire_count as u64,
            compressed: stats.compressor_page_count as u64,
            app: (stats
                .internal_page_count
                .saturating_sub(stats.purgeable_count)) as u64,
            cached: stats.external_page_count as u64,
        };
        Some(MemoryRead { page_size, pages })
    }

    pub fn pressure() -> PressureLevel {
        let Some(level) = sysctl_i32("kern.memorystatus_vm_pressure_level") else {
            return PressureLevel::Normal;
        };
        yilan_core::pressure_from_level(level)
    }

    /// 读 `vm.swapusage`（内核返回 `struct xsw_usage` 二进制，不 spawn `sysctl`）。
    pub fn swap_usage() -> Option<SwapUsage> {
        let c_name = std::ffi::CString::new("vm.swapusage").ok()?;
        let mut usage: libc::xsw_usage = unsafe { std::mem::zeroed() };
        let mut size = std::mem::size_of::<libc::xsw_usage>();
        let rc = unsafe {
            libc::sysctlbyname(
                c_name.as_ptr(),
                (&mut usage as *mut libc::xsw_usage).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 || size != std::mem::size_of::<libc::xsw_usage>() {
            return None;
        }
        yilan_core::swap_usage(usage.xsu_total, usage.xsu_used)
    }

    /// `kern.memorystatus_level`（0..=100）→ 压力百分比；`memory_pressure -Q` 同源。
    pub fn pressure_percent() -> Option<f32> {
        sysctl_i32("kern.memorystatus_level").and_then(yilan_core::pressure_percent_from_level)
    }

    fn sysctl_u64(name: &str) -> Option<u64> {
        let c_name = std::ffi::CString::new(name).ok()?;
        let mut value: u64 = 0;
        let mut size = std::mem::size_of::<u64>();
        let rc = unsafe {
            libc::sysctlbyname(
                c_name.as_ptr(),
                (&mut value as *mut u64).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        (rc == 0).then_some(value)
    }

    fn sysctl_i32(name: &str) -> Option<i32> {
        let c_name = std::ffi::CString::new(name).ok()?;
        let mut value: i32 = 0;
        let mut size = std::mem::size_of::<i32>();
        let rc = unsafe {
            libc::sysctlbyname(
                c_name.as_ptr(),
                (&mut value as *mut i32).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        (rc == 0).then_some(value)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    /// 真机冒烟 + 打印实测字节，供 `sysctl vm.swapusage` 对照；取不到时只证明不 panic。
    #[test]
    fn reads_live_swap_and_pressure_within_range() {
        if let Some(swap) = super::swap_usage() {
            assert!(swap.total_bytes > 0);
            assert!(swap.used_bytes <= swap.total_bytes);
            println!(
                "live swap: total_bytes={} used_bytes={}",
                swap.total_bytes, swap.used_bytes
            );
        }
        if let Some(percent) = super::pressure_percent() {
            assert!((0.0..=100.0).contains(&percent));
            println!("live pressure_percent: {percent}");
        }
    }
}
