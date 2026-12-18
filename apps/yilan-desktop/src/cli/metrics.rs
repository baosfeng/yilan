//! `--cli metrics`：系统指标历史导出（M16.1，契约 docs/m16/sys-metrics.md）。
//!
//! 复用 `Store::history_query` 与 `HistoryRange`；不改 store schema。库不存在 / 查询失败
//! 与 `system_history` 同口径降级为空 points（不创建空库、不 panic）。

use std::path::Path;

use yilan_core::metrics::{HistoryRange, MetricHistory, MetricHistoryPoint};
use yilan_store::Store;

/// CSV 表头（字段顺序冻结；新增列只能追加在末尾）。
pub const METRICS_CSV_HEADER: &str =
    "ts_ms,cpu,mem_ratio,mem_used,mem_total,rx_bps,tx_bps,disk_read_bps,disk_write_bps,samples";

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
    match store.history_query(range, now_ms) {
        Ok(history) => history,
        Err(err) => {
            eprintln!("yilan: 系统历史查询失败（返回空曲线）：{err}");
            empty_history(range, now_ms)
        }
    }
}

/// CSV：表头 + 每点一行（`\n` 分隔，末尾不带换行，由调用方 `println!` 补一个）；
/// Option 为 None 的格留空（不填 0）。
pub fn metrics_csv(history: &MetricHistory) -> String {
    let mut out = String::with_capacity(METRICS_CSV_HEADER.len() + history.points.len() * 96);
    out.push_str(METRICS_CSV_HEADER);
    for point in &history.points {
        out.push('\n');
        out.push_str(&metrics_csv_row(point));
    }
    out
}

fn metrics_csv_row(point: &MetricHistoryPoint) -> String {
    let opt = |value: Option<f64>| value.map(|v| v.to_string()).unwrap_or_default();
    let cells = [
        point.ts_ms.to_string(),
        point.cpu.to_string(),
        point.mem_ratio.to_string(),
        point.mem_used.to_string(),
        point.mem_total.to_string(),
        opt(point.rx_bps),
        opt(point.tx_bps),
        opt(point.disk_read_bps),
        opt(point.disk_write_bps),
        point.samples.to_string(),
    ];
    cells.join(",")
}
