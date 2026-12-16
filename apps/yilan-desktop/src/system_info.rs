//! 系统页按需命令：进程树、单进程详情、磁盘 SMART。
//!
//! 这三个都不进 1s 快照：进程树几百个节点、SMART 要 spawn `diskutil`，
//! 只有用户打开对应页面 / 点开进程时才拉一次。

use yilan_core::{DiskSmart, ProcessDetail, ProcessTreeNode};

/// 全机进程树（已排序、已按上限截断）。
#[tauri::command]
pub fn system_process_tree() -> Vec<ProcessTreeNode> {
    yilan_metrics::process_tree()
}

/// 单进程详情；进程不存在时返回 null。
#[tauri::command]
pub fn system_process_detail(pid: u32) -> Option<ProcessDetail> {
    yilan_metrics::process_detail(pid)
}

/// 整盘 SMART；`diskutil` 不可用 / 超时 / 解析不到时 status 为 unknown。
#[tauri::command]
pub fn system_disk_smart() -> DiskSmart {
    yilan_platform::disk::smart_status()
}
