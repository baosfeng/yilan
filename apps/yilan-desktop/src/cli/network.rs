//! `--cli network`：只读导出进程级网络历史（M16.4，契约 docs/m16/m164-net-history.md §2.5）。
//!
//! 只读打开 SQLite（`Store::open_readonly`：不 migrate / 不建表 / 不建文件）；
//! 库不存在或旧库缺表降级为空表（不 panic、退出码 0）。

use std::path::Path;

use yilan_core::network_history::{
    clamp_network_history_minutes, network_series_bucket_ms, NetworkProcessHistory,
};
use yilan_store::Store;

pub use yilan_core::network_history::{network_csv, NETWORK_CSV_HEADER};

/// 空结果信封：minutes 原样 clamp，窗口 [now - span, now]。
pub fn empty_network_history(minutes: u32, now_ms: u64) -> NetworkProcessHistory {
    let minutes = clamp_network_history_minutes(i64::from(minutes));
    NetworkProcessHistory {
        minutes,
        from_ms: now_ms.saturating_sub(u64::from(minutes) * 60_000),
        to_ms: now_ms,
        bucket_ms: network_series_bucket_ms(minutes),
        processes: Vec::new(),
        apps: Vec::new(),
        series: Vec::new(),
    }
}

/// 按分钟窗口查询；DB 不存在 → 空结果（不建库）；只读打开 / 查询失败 → stderr 一行 + 空结果。
pub fn network_report(now_ms: u64, db: Option<&Path>, minutes: u32) -> NetworkProcessHistory {
    let Some(path) = db.filter(|path| path.is_file()) else {
        return empty_network_history(minutes, now_ms);
    };
    let store = match Store::open_readonly(path) {
        Ok(store) => store,
        Err(err) => {
            eprintln!("yilan: 进程网络历史查询失败（返回空表）：{err}");
            return empty_network_history(minutes, now_ms);
        }
    };
    query_or_empty(&store, now_ms, minutes)
}

/// 已由调用方打开 Store（加密库解锁后）：同一查询 / 降级口径。
pub fn network_report_with_store(
    store: &Store,
    now_ms: u64,
    minutes: u32,
) -> NetworkProcessHistory {
    query_or_empty(store, now_ms, minutes)
}

fn query_or_empty(store: &Store, now_ms: u64, minutes: u32) -> NetworkProcessHistory {
    match store.network_history_query(minutes, now_ms, None, None) {
        Ok(history) => history,
        Err(err) => {
            eprintln!("yilan: 进程网络历史查询失败（返回空表）：{err}");
            empty_network_history(minutes, now_ms)
        }
    }
}
