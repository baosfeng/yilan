//! 本地时区偏移：当日流量按本地零点重置。

/// 当前本地时区相对 UTC 的偏移秒数（东八区 = +28800）。
///
/// 仅用于「今天是哪一天」的判定，进程启动后按需调用，不缓存。
#[cfg(unix)]
pub fn utc_offset_secs() -> i64 {
    // SAFETY: localtime_r 是可重入版本，写入调用方提供的 tm，不持有全局状态。
    unsafe {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as libc::time_t)
            .unwrap_or(0);
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&secs, &mut tm).is_null() {
            return 0;
        }
        tm.tm_gmtoff as i64
    }
}

/// 非 unix 平台暂按 UTC 处理（跨零点在 UTC 00:00 重置，属于已知降级）。
#[cfg(not(unix))]
pub fn utc_offset_secs() -> i64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_is_within_a_day() {
        let offset = utc_offset_secs();
        assert!(
            (-18 * 3600..=18 * 3600).contains(&offset),
            "offset={offset}"
        );
    }
}
