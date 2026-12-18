//! `--cli metrics`：系统指标历史导出（M16.1，契约 docs/m16/sys-metrics.md）。
//!
//! 复用 `Store::history_query` 与 `HistoryRange`；不改 store schema。库不存在 / 查询失败
//! 与 `system_history` 同口径降级为空 points（不创建空库、不 panic）。

use std::path::Path;

use yilan_core::metrics::{HistoryRange, MetricHistory};
use yilan_store::Store;

/// CSV 生成与表头由 `yilan-core::metrics` 提供（M16.3）：CLI 与 UI 导出共用同一份实现。
pub use yilan_core::metrics::{metrics_csv, METRICS_CSV_HEADER};

/// 空结果信封：range 原样回显，窗口 [now - span, now]。
pub fn empty_history(range: HistoryRange, now_ms: u64) -> MetricHistory {
    MetricHistory {
        range: range.as_str().to_string(),
        from_ms: now_ms.saturating_sub(range.span_ms()),
        to_ms: now_ms,
        bucket_ms: range.bucket_ms(),
        points: Vec::new(),
    }
}

/// 按 range 查历史；DB 不存在 → 空 points（不建库）；打开 / 查询失败 → stderr 告警 + 空 points。
pub fn metrics_report(now_ms: u64, db: Option<&Path>, range: HistoryRange) -> MetricHistory {
    let Some(path) = db.filter(|path| path.is_file()) else {
        return empty_history(range, now_ms);
    };
    let store = match Store::open(path) {
        Ok(store) => store,
        Err(err) => {
            eprintln!("yilan: 系统历史查询失败（返回空曲线）：{err}");
            return empty_history(range, now_ms);
        }
    };
    metrics_report_with_store(now_ms, Some(&store), range)
}

/// 已打开的库（明文 / 已解锁加密库）→ 历史曲线；None = 空曲线。
pub fn metrics_report_with_store(
    now_ms: u64,
    store: Option<&Store>,
    range: HistoryRange,
) -> MetricHistory {
    let Some(store) = store else {
        return empty_history(range, now_ms);
    };
    match store.history_query(range, now_ms) {
        Ok(history) => history,
        Err(err) => {
            eprintln!("yilan: 系统历史查询失败（返回空曲线）：{err}");
            empty_history(range, now_ms)
        }
    }
}
