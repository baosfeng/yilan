//! 磁盘读写、容量与健康。
//!
//! macOS：IOKit `IOBlockStorageDriver` 的 `Statistics` 累计计数器，按 RegistryEntryID 配对做差分；
//! 容量走 `statfs` / `getmntinfo`（文件系统口径，跨平台）；SMART 走 `diskutil info -plist` 解析。
//! 其他平台无计数器，速率给 None、卷列表为空、SMART 为 Unknown。

use yilan_core::{DiskCounters, DiskSmart, VolumeStats};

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

/// 分区级容量：每个用户可见卷一行（过滤伪文件系统与系统内部卷）。
#[cfg(target_os = "macos")]
pub fn volumes() -> Vec<VolumeStats> {
    macos::volumes()
}

#[cfg(not(target_os = "macos"))]
pub fn volumes() -> Vec<VolumeStats> {
    Vec::new()
}

/// 整盘 SMART 状态；`diskutil` 不可用 / 超时 / 解析不到时状态为 Unknown。
#[cfg(target_os = "macos")]
pub fn smart_status() -> DiskSmart {
    macos::smart_status()
}

#[cfg(not(target_os = "macos"))]
pub fn smart_status() -> DiskSmart {
    DiskSmart::default()
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::CStr;
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use yilan_core::{is_user_volume, parse_smart_status, plist_value, DiskSmart, VolumeStats};

    use super::DiskCounters;
    use crate::cf::{self, CFTypeRef};
    use crate::iokit;

    /// `diskutil` 单次调用上限；超时按「不可得」处理，不阻塞采样线程。
    const DISKUTIL_TIMEOUT: Duration = Duration::from_secs(2);
    /// `ATTR_BIT_MAP_COUNT`（sys/attr.h）。
    const ATTR_BIT_MAP_COUNT: u16 = 5;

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
                    busy_ns: busy_ns(stats),
                });
                cf::release(stats);
            }
            iokit::release_object(service);
        }
        (!out.is_empty()).then_some(out)
    }

    /// `getmntinfo` 一次拿全部挂载点，名称走 `getattrlist(ATTR_VOL_NAME)`。
    pub fn volumes() -> Vec<VolumeStats> {
        let mut buffer: *mut libc::statfs = std::ptr::null_mut();
        let count = unsafe { libc::getmntinfo(&mut buffer, libc::MNT_NOWAIT) };
        if count <= 0 || buffer.is_null() {
            return Vec::new();
        }
        let mut out: Vec<VolumeStats> = Vec::new();
        for index in 0..count as isize {
            let stat = unsafe { &*buffer.offset(index) };
            let mount_point = c_string(&stat.f_mntonname);
            let fs_type = c_string(&stat.f_fstypename);
            let block = stat.f_bsize as u64;
            let total = stat.f_blocks as u64 * block;
            // APFS 容器里 statfs 的已用是全容器口径（每个卷看起来都占了整盘），
            // 单卷真实占用要问 getattrlist(ATTR_VOL_SPACEUSED)；拿不到才退回 statfs。
            let used = used_space(&mount_point)
                .unwrap_or_else(|| total.saturating_sub(stat.f_bavail as u64 * block));
            if !is_user_volume(&fs_type, &mount_point, total) {
                continue;
            }
            let name = volume_name(&mount_point).unwrap_or_else(|| mount_point.clone());
            out.push(VolumeStats {
                name,
                mount_point,
                fs_type,
                used,
                total,
            });
        }
        // 根卷在最前，其余按挂载点字典序（顺序稳定，不随枚举顺序抖动）。
        out.sort_by(|a, b| {
            let rank = |mount: &str| if mount == "/" { 0 } else { 1 };
            rank(&a.mount_point)
                .cmp(&rank(&b.mount_point))
                .then_with(|| a.mount_point.cmp(&b.mount_point))
        });
        out.dedup_by(|a, b| a.mount_point == b.mount_point);
        out
    }

    pub fn smart_status() -> DiskSmart {
        let Some(root) = run_diskutil(&["info", "-plist", "/"]) else {
            return DiskSmart::default();
        };
        // 根卷是 APFS 卷，SMART 要问整盘。
        let Some(whole) = plist_value(&root, "ParentWholeDisk") else {
            return DiskSmart::default();
        };
        let Some(info) = run_diskutil(&["info", "-plist", &whole]) else {
            return DiskSmart {
                status: yilan_core::SmartStatus::Unknown,
                device: whole,
            };
        };
        DiskSmart {
            status: parse_smart_status(&info),
            device: whole,
        }
    }

    /// 跑 `diskutil`，2s 不返回就杀掉按不可得处理。
    fn run_diskutil(args: &[&str]) -> Option<String> {
        let mut child = Command::new("/usr/sbin/diskutil")
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let deadline = Instant::now() + DISKUTIL_TIMEOUT;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => return None,
            }
        }
        let mut text = String::new();
        child.stdout.take()?.read_to_string(&mut text).ok()?;
        (!text.trim().is_empty()).then_some(text)
    }

    /// 单卷真实已用字节（ATTR_VOL_SPACEUSED）；拿不到返回 None。
    fn used_space(mount_point: &str) -> Option<u64> {
        let path = std::ffi::CString::new(mount_point).ok()?;
        let mut attributes: libc::attrlist = unsafe { std::mem::zeroed() };
        attributes.bitmapcount = ATTR_BIT_MAP_COUNT;
        attributes.volattr = libc::ATTR_VOL_INFO | libc::ATTR_VOL_SPACEUSED;
        let mut buffer = [0u8; 32];
        let rc = unsafe {
            libc::getattrlist(
                path.as_ptr(),
                (&mut attributes as *mut libc::attrlist).cast(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                0,
            )
        };
        if rc != 0 {
            return None;
        }
        // [u32 总长][u64 spaceused]（只请求了一个属性，数据紧跟在长度之后）。
        Some(u64::from_ne_bytes([
            buffer[4], buffer[5], buffer[6], buffer[7], buffer[8], buffer[9], buffer[10],
            buffer[11],
        ]))
    }

    fn c_string(raw: &[libc::c_char]) -> String {
        unsafe { CStr::from_ptr(raw.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    }

    /// 卷名（`getattrlist` + `ATTR_VOL_NAME`）；拿不到返回 None。
    fn volume_name(mount_point: &str) -> Option<String> {
        let path = std::ffi::CString::new(mount_point).ok()?;
        let mut attributes: libc::attrlist = unsafe { std::mem::zeroed() };
        attributes.bitmapcount = ATTR_BIT_MAP_COUNT;
        attributes.volattr = libc::ATTR_VOL_NAME;
        let mut buffer = [0u8; 1024];
        let rc = unsafe {
            libc::getattrlist(
                path.as_ptr(),
                (&mut attributes as *mut libc::attrlist).cast(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                0,
            )
        };
        if rc != 0 {
            return None;
        }
        // 返回体：[u32 总长][attrreference_t] → 字符串偏移相对 attrreference 起址。
        if buffer.len() < 12 {
            return None;
        }
        let offset = i32::from_ne_bytes([buffer[4], buffer[5], buffer[6], buffer[7]]);
        let start = 4i64 + offset as i64;
        if start < 0 || start as usize >= buffer.len() {
            return None;
        }
        let tail = &buffer[start as usize..];
        let end = tail.iter().position(|byte| *byte == 0)?;
        let name = String::from_utf8_lossy(&tail[..end]).trim().to_string();
        (!name.is_empty()).then_some(name)
    }

    fn number(stats: CFTypeRef, key: &str) -> u64 {
        number_opt(stats, key).unwrap_or(0)
    }

    fn number_opt(stats: CFTypeRef, key: &str) -> Option<u64> {
        cf::dict_get(stats, key)
            .and_then(cf::number_i64)
            .filter(|value| *value >= 0)
            .map(|value| value as u64)
    }

    /// 忙时累计纳秒：`Total Time (Read)` + `Total Time (Write)`；缺任一键返回 None。
    fn busy_ns(stats: CFTypeRef) -> Option<u64> {
        let read = number_opt(stats, "Total Time (Read)")?;
        let write = number_opt(stats, "Total Time (Write)")?;
        Some(read.saturating_add(write))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 真机自检：卷列表非空、容量自洽、根卷在最前；SMART 只断言枚举合法。
    #[cfg(target_os = "macos")]
    #[test]
    fn volumes_and_smart_are_coherent() {
        let volumes = volumes();
        assert!(!volumes.is_empty(), "macOS 至少有根卷");
        assert_eq!(volumes[0].mount_point, "/");
        for volume in &volumes {
            assert!(volume.total > 0);
            assert!(
                volume.used <= volume.total,
                "{} 已用超过总量",
                volume.mount_point
            );
            assert!(!volume.fs_type.is_empty());
            assert!(!volume.name.is_empty());
        }
        let smart = smart_status();
        assert!(matches!(
            smart.status,
            yilan_core::SmartStatus::Verified
                | yilan_core::SmartStatus::Failing
                | yilan_core::SmartStatus::Unsupported
                | yilan_core::SmartStatus::Unknown
        ));
    }
}
