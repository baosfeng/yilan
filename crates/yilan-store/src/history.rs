//! 系统指标历史（M13.9）：schema v7 表、写入与保留期裁剪、SQL 聚合降采样查询。
//!
//! 与剪贴板共用同一个 SQLite 文件；只增表，不改旧表。字段与口径见 docs/24。

use rusqlite::{params, Connection, Row};
use yilan_core::metrics::{
    HistoryRange, MetricHistory, MetricHistoryPoint, MetricHistorySample, HISTORY_RETENTION_MS,
};

use crate::Store;

/// schema v7：系统指标历史采样表（字段名冻结，见 docs/24 第 1 节）。
pub const V7: &str = r#"
CREATE TABLE IF NOT EXISTS system_metric_samples (
  ts_ms          INTEGER PRIMARY KEY,
  cpu            REAL NOT NULL,
  mem_ratio      REAL NOT NULL,
  mem_used       INTEGER NOT NULL,
  mem_total      INTEGER NOT NULL,
  rx_bps         REAL,
  tx_bps         REAL,
  disk_read_bps  REAL,
  disk_write_bps REAL
);
"#;

pub(crate) fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(V7)
}

impl Store {
    /// 写入一拍并顺带裁掉保留期外的旧行：一条 upsert + 一条按主键范围的 DELETE，自动提交。
    pub fn history_insert(&self, sample: &MetricHistorySample) -> rusqlite::Result<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT OR REPLACE INTO system_metric_samples
               (ts_ms, cpu, mem_ratio, mem_used, mem_total, rx_bps, tx_bps, disk_read_bps, disk_write_bps)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                sample.ts_ms as i64,
                sample.cpu,
                sample.mem_ratio,
                sample.mem_used as i64,
                sample.mem_total as i64,
                sample.rx_bps,
                sample.tx_bps,
                sample.disk_read_bps,
                sample.disk_write_bps,
            ],
        )?;
        let cutoff = sample.ts_ms.saturating_sub(HISTORY_RETENTION_MS) as i64;
        conn.execute(
            "DELETE FROM system_metric_samples WHERE ts_ms < ?1",
            params![cutoff],
        )?;
        Ok(())
    }

    /// 当前历史表行数（测试 / 诊断用）。
    pub fn history_count(&self) -> rusqlite::Result<i64> {
        self.lock()?
            .query_row("SELECT COUNT(*) FROM system_metric_samples", [], |row| {
                row.get(0)
            })
    }

    /// 按 range 查询窗口 [now - span, now]，等宽分桶取 AVG。空库 / 无数据返回空 points。
    /// 窗口右端点 now 的采样并入最后一桶，因此点数不超过槽数（≤ 288）。
    pub fn history_query(
        &self,
        range: HistoryRange,
        now_ms: u64,
    ) -> rusqlite::Result<MetricHistory> {
        let from_ms = now_ms.saturating_sub(range.span_ms());
        let bucket_ms = range.bucket_ms();
        let slots = (range.span_ms() / bucket_ms).max(1) as i64;
        let conn = self.lock()?;
        let mut stmt = conn.prepare_cached(
            "SELECT ?1 + MIN((ts_ms - ?1) / ?2, ?4 - 1) * ?2 AS bucket_ts,
                    AVG(cpu), AVG(mem_ratio), AVG(mem_used), AVG(mem_total),
                    AVG(rx_bps), AVG(tx_bps), AVG(disk_read_bps), AVG(disk_write_bps),
                    COUNT(*)
             FROM system_metric_samples
             WHERE ts_ms >= ?1 AND ts_ms <= ?3
             GROUP BY bucket_ts
             ORDER BY bucket_ts ASC",
        )?;
        let points = stmt
            .query_map(
                params![from_ms as i64, bucket_ms as i64, now_ms as i64, slots],
                point_from,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(MetricHistory {
            range: range.as_str().to_string(),
            from_ms,
            to_ms: now_ms,
            bucket_ms,
            points,
        })
    }
}

fn point_from(row: &Row<'_>) -> rusqlite::Result<MetricHistoryPoint> {
    let samples: i64 = row.get(9)?;
    Ok(MetricHistoryPoint {
        ts_ms: row.get::<_, i64>(0)? as u64,
        cpu: row.get(1)?,
        mem_ratio: row.get(2)?,
        mem_used: row.get(3)?,
        mem_total: row.get(4)?,
        rx_bps: row.get(5)?,
        tx_bps: row.get(6)?,
        disk_read_bps: row.get(7)?,
        disk_write_bps: row.get(8)?,
        samples: samples.max(0) as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    const NOW: u64 = 1_800_000_000_000;

    fn sample(ts_ms: u64, cpu: f64) -> MetricHistorySample {
        MetricHistorySample {
            ts_ms,
            cpu,
            mem_ratio: 0.5,
            mem_used: 8_000,
            mem_total: 16_000,
            rx_bps: Some(1_000.0),
            tx_bps: Some(500.0),
            disk_read_bps: Some(2_000.0),
            disk_write_bps: Some(1_000.0),
        }
    }

    fn temp_db(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("yilan-history-{tag}-{}.db", uuid::Uuid::new_v4()))
    }

    fn remove_db(path: &Path) {
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(format!("{}-wal", path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", path.display()));
    }

    #[test]
    fn v7_table_is_created_on_open_in_memory() {
        let store = Store::open_in_memory().expect("打开内存库");
        assert_eq!(store.history_count().unwrap(), 0);
        let empty = store.history_query(HistoryRange::Day, NOW).unwrap();
        assert_eq!(empty.range, "24h");
        assert_eq!(empty.from_ms, NOW - 86_400_000);
        assert_eq!(empty.to_ms, NOW);
        assert_eq!(empty.bucket_ms, 300_000);
        assert!(empty.points.is_empty());
    }

    #[test]
    fn history_survives_reopen_and_prunes_beyond_retention() {
        let path = temp_db("reopen");
        let boundary = NOW - HISTORY_RETENTION_MS;
        let day_start = NOW - 86_400_000;
        {
            let store = Store::open(&path).expect("打开临时库");
            // 先写入 7 天外的旧行（此刻自身为 now，不被裁剪），再写保留期边界与 24h 内的点。
            store
                .history_insert(&sample(boundary - 1_000, 0.9))
                .unwrap();
            store.history_insert(&sample(boundary, 0.1)).unwrap();
            store.history_insert(&sample(day_start, 0.3)).unwrap();
            store.history_insert(&sample(NOW, 0.2)).unwrap();
            assert_eq!(store.history_count().unwrap(), 3, "7 天外的旧行应被裁掉");
        }
        // 关连接后重开同一文件：历史仍在（重启不归零）。
        let reopened = Store::open(&path).expect("重开临时库");
        assert_eq!(reopened.history_count().unwrap(), 3);
        let day = reopened.history_query(HistoryRange::Day, NOW).unwrap();
        assert_eq!(day.points.len(), 2);
        assert_eq!(day.points[0].ts_ms, day_start);
        assert_eq!(day.points[0].cpu, 0.3);
        assert_eq!(day.points[1].cpu, 0.2);
        assert_eq!(day.points[1].ts_ms, NOW - 300_000, "右端点并入最后一桶");
        // 保留期边界（恰好 7 天前）仍保留，落在 7d 查询的第一个桶。
        let week = reopened.history_query(HistoryRange::Week, NOW).unwrap();
        assert_eq!(week.points.len(), 3);
        assert_eq!(week.points[0].ts_ms, boundary);
        assert_eq!(week.points[0].samples, 1);
        assert_eq!(week.points[0].cpu, 0.1);
        assert_eq!(week.points[1].cpu, 0.3);
        assert_eq!(week.points[2].cpu, 0.2);
        drop(reopened);
        remove_db(&path);
    }

    #[test]
    fn history_downsample_averages_buckets_and_keeps_null_series_null() {
        let store = Store::open_in_memory().unwrap();
        let from = NOW - 3_600_000;
        // 同一 15s 桶内两点：rx 一点缺失，tx 全缺失。
        let mut first = sample(from + 1_000, 0.2);
        first.mem_ratio = 0.5;
        first.rx_bps = Some(100.0);
        first.tx_bps = None;
        first.disk_read_bps = None;
        first.disk_write_bps = None;
        let mut second = sample(from + 2_000, 0.4);
        second.mem_ratio = 0.7;
        second.rx_bps = None;
        second.tx_bps = None;
        second.disk_read_bps = Some(400.0);
        second.disk_write_bps = None;
        store.history_insert(&first).unwrap();
        store.history_insert(&second).unwrap();
        // 第二个桶（15s 起）一个点；窗口外的一个点不应被返回。
        let third = sample(from + 16_000, 0.8);
        store.history_insert(&third).unwrap();
        let outside = sample(from - 1, 1.0);
        store.history_insert(&outside).unwrap();

        let hour = store.history_query(HistoryRange::Hour, NOW).unwrap();
        assert_eq!(hour.points.len(), 2);
        let p = &hour.points[0];
        assert_eq!(p.ts_ms, from);
        assert_eq!(p.samples, 2);
        assert!((p.cpu - 0.3).abs() < 1e-9);
        assert!((p.mem_ratio - 0.6).abs() < 1e-9);
        assert_eq!(p.mem_used, 8_000.0);
        assert_eq!(p.rx_bps, Some(100.0), "AVG 忽略 NULL，不把缺失当 0");
        assert_eq!(p.tx_bps, None, "整桶缺失保持 null");
        assert_eq!(p.disk_read_bps, Some(400.0));
        assert_eq!(p.disk_write_bps, None);
        let p2 = &hour.points[1];
        assert_eq!(p2.ts_ms, from + 15_000);
        assert_eq!(p2.samples, 1);
        assert_eq!(p2.cpu, 0.8);
        assert_eq!(p2.rx_bps, Some(1_000.0));

        // 范围互不串：那个点落在 1h 窗口外，但仍在 24h / 7d 窗口内；所有范围点数 ≤ 300。
        let day = store.history_query(HistoryRange::Day, NOW).unwrap();
        assert_eq!(day.points.len(), 2);
        assert_eq!(
            day.points[0].cpu, 1.0,
            "1ms 前的点仍在 24h 窗口，且早于同桶三点"
        );
        assert_eq!(day.points[0].samples, 1);
        assert_eq!(day.points[1].samples, 3, "同一 5min 桶内的三点取 AVG");
        assert!((day.points[1].cpu - 1.4 / 3.0).abs() < 1e-9);
        let week = store.history_query(HistoryRange::Week, NOW).unwrap();
        assert_eq!(week.points.len(), 2, "7d 桶宽 1h：旧点一桶、其余一桶");
        for range in HistoryRange::ALL {
            let history = store.history_query(range, NOW).unwrap();
            assert!(history.points.len() <= 300, "{} 超 300 点", range.as_str());
            assert_eq!(history.bucket_ms, range.bucket_ms());
            assert_eq!(history.range, range.as_str());
            assert!(history.points.windows(2).all(|w| w[0].ts_ms < w[1].ts_ms));
        }
    }

    #[test]
    fn same_timestamp_overwrites_instead_of_duplicating() {
        let store = Store::open_in_memory().unwrap();
        store.history_insert(&sample(NOW, 0.2)).unwrap();
        store.history_insert(&sample(NOW, 0.9)).unwrap();
        assert_eq!(store.history_count().unwrap(), 1);
        let hour = store.history_query(HistoryRange::Hour, NOW).unwrap();
        assert_eq!(hour.points.len(), 1);
        assert_eq!(hour.points[0].cpu, 0.9);
    }
}
