//! 磁盘读写与容量。
//!
//! macOS：IOKit `IOBlockStorageDriver` 的 `Statistics` 累计计数器，按 RegistryEntryID 配对做差分；
//! 容量走 `statfs`（文件系统口径，跨平台）。其他平台无计数器，速率给 None。

use yilan_core::DiskCounters;

#[cfg(target_os = "macos")]
fn platform_counters() -> Option<Vec<DiskCounters>> {
    macos::counters()
}

#[cfg(not(target_os = "macos"))]
fn platform_counters() -> Option<Vec<DiskCounters>> {
    None
}

/// 当前所有块设备的累计计数器；一块都读不到返回 None。
pub fn counters() -> Option<Vec<DiskCounters>> {
    platform_counters()
}

/// 根文件系统 (已用, 总容量) 字节；拿不到返回 None。
#[cfg(unix)]
pub fn volume_usage() -> Option<(u64, u64)> {
    let path = std::ffi::CString::new("/").ok()?;
    let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statfs(path.as_ptr(), &mut stat) };
    if rc != 0 {
        return None;
    }
    let block = stat.f_bsize as u64;
    let total = stat.f_blocks as u64 * block;
    let free = stat.f_bavail as u64 * block;
    (total > 0).then_some((total.saturating_sub(free), total))
}

#[cfg(not(unix))]
pub fn volume_usage() -> Option<(u64, u64)> {
    None
}

#[cfg(target_os = "macos")]
mod macos {
    use super::DiskCounters;
    use crate::cf::{self, CFTypeRef};
    use crate::iokit;

    pub fn counters() -> Option<Vec<DiskCounters>> {
        let mut services = iokit::ServiceIterator::new("IOBlockStorageDriver")?;
        let mut out = Vec::new();
        while let Some(service) = services.next() {
            let entry_id = iokit::registry_entry_id(service);
            let stats = iokit::copy_property(service, "Statistics");
            if let (Some(entry_id), Some(stats)) = (entry_id, stats) {
                out.push(DiskCounters {
                    entry_id,
                    read_bytes: number(stats, "Bytes (Read)"),
                    // 新版 macOS 是 "Bytes (Write)"，旧头文件写作 "Bytes (Written)"。
                    write_bytes: number(stats, "Bytes (Write)")
                        .max(number(stats, "Bytes (Written)")),
                    read_ops: number(stats, "Operations (Read)"),
                    write_ops: number(stats, "Operations (Write)")
                        .max(number(stats, "Operations (Written)")),
                });
                cf::release(stats);
            }
            iokit::release_object(service);
        }
        (!out.is_empty()).then_some(out)
    }

    fn number(stats: CFTypeRef, key: &str) -> u64 {
        cf::dict_get(stats, key)
            .and_then(cf::number_i64)
            .filter(|value| *value >= 0)
            .map_or(0, |value| value as u64)
    }
}
