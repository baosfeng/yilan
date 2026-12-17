//! 系统页按需命令：进程树、单进程详情、磁盘 SMART。
//!
//! 这三个都不进 1s 快照：进程树几百个节点、SMART 要 spawn `diskutil`，
//! 只有用户打开对应页面 / 点开进程时才拉一次。

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use yilan_core::metrics::{HistoryRange, MetricHistory};
use yilan_core::{DiskSmart, ProcessDetail, ProcessTreeNode};

use crate::clipboard::ClipboardState;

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

/// 系统指标历史（M13.9，契约 see docs/24）：按 range 降采样查询当前库的 system_metric_samples。
/// range 只接受 1h / 6h / 24h / 7d，未知值按 24h；store 不可用或查询失败降级为空 points（不 panic）。
#[tauri::command]
pub fn system_history(
    range: String,
    state: tauri::State<'_, Arc<ClipboardState>>,
) -> MetricHistory {
    let range = HistoryRange::parse(&range).unwrap_or(HistoryRange::Day);
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let empty = || MetricHistory {
        range: range.as_str().to_string(),
        from_ms: now_ms.saturating_sub(range.span_ms()),
        to_ms: now_ms,
        bucket_ms: range.bucket_ms(),
        points: Vec::new(),
    };
    let Some(store) = state.store.as_ref() else {
        return empty();
    };
    match store.history_query(range, now_ms) {
        Ok(history) => history,
        Err(err) => {
            eprintln!("yilan: 系统历史查询失败（返回空曲线）：{err}");
            empty()
        }
    }
}

/// 整盘 SMART；`diskutil` 不可用 / 超时 / 解析不到时 status 为 unknown。
#[tauri::command]
pub fn system_disk_smart() -> DiskSmart {
    yilan_platform::disk::smart_status()
}
