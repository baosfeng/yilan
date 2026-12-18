//! 系统指标历史（M13.9）：schema v7 表、写入与保留期裁剪、SQL 聚合降采样查询。
//!
//! 与剪贴板共用同一个 SQLite 文件；只增表，不改旧表。字段与口径见 docs/24。

use rusqlite::{params, Connection, Row};
use std::collections::HashMap;
use yilan_core::metrics::{
    history_retention_ms, HistoryRange, MetricHistory, MetricHistoryPoint, MetricHistorySample,
    HISTORY_RETENTION_DAYS,
};
use yilan_core::network_history::{
    aggregate_network_history, clamp_network_history_minutes, NetworkHistorySample,
    NetworkProcessHistory, NETWORK_HISTORY_RETENTION_MS,
};
use yilan_core::sensor_history::{
    SensorHistory, SensorHistoryPoint, SensorHistoryRange, SensorHistoryReading,
    SensorHistorySeries, SENSOR_HISTORY_RETENTION_MS,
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

/// schema v10（M16.3）：历史表追加可空列，旧行保持 NULL（曲线断线，不伪造 0）。
/// 列名冻结；`gpu_freq_mhz` 因 snapshot 现状不可取未加（见 docs/m16/sys-history.md §1）。
pub(crate) const V10_COLUMNS: &[(&str, &str)] = &[
    (
        "swap_used",
        "ALTER TABLE system_metric_samples ADD COLUMN swap_used INTEGER;",
    ),
    (
        "swap_total",
        "ALTER TABLE system_metric_samples ADD COLUMN swap_total INTEGER;",
    ),
    (
        "pressure_pct",
        "ALTER TABLE system_metric_samples ADD COLUMN pressure_pct REAL;",
    ),
    (
        "gpu_usage",
        "ALTER TABLE system_metric_samples ADD COLUMN gpu_usage REAL;",
    ),
    (
        "gpu_power_w",
        "ALTER TABLE system_metric_samples ADD COLUMN gpu_power_w REAL;",
    ),
    (
        "battery_percent",
        "ALTER TABLE system_metric_samples ADD COLUMN battery_percent REAL;",
    ),
    (
        "fan_rpm_avg",
        "ALTER TABLE system_metric_samples ADD COLUMN fan_rpm_avg REAL;",
    ),
    (
        "mem_compressed",
        "ALTER TABLE system_metric_samples ADD COLUMN mem_compressed INTEGER;",
    ),
];

/// v9→v10 迁移：逐列 `has_column` 后 ADD COLUMN，可重复执行（幂等）。
pub(crate) fn migrate_v10(conn: &Connection) -> rusqlite::Result<()> {
    for (column, ddl) in V10_COLUMNS {
        if !crate::has_column(conn, "system_metric_samples", column)? {
            conn.execute_batch(ddl)?;
        }
    }
    Ok(())
}

/// schema v11（M16.4 · S7）：逐路传感器历史表 + `(key, ts_ms)` 索引（表名 / 列名冻结，
/// 见 docs/m16/m164-sensors-history.md §1）。固定保留 24h，只写真实读到的有限值。
pub const V11: &str = r#"
CREATE TABLE IF NOT EXISTS system_sensor_history (
  ts_ms INTEGER NOT NULL,
  key   TEXT NOT NULL,
  value REAL NOT NULL,
  PRIMARY KEY (ts_ms, key)
);
CREATE INDEX IF NOT EXISTS idx_system_sensor_history_key_ts
  ON system_sensor_history(key, ts_ms);
"#;

/// v10→v11 迁移：新表 + 索引全部 `IF NOT EXISTS`，可重复执行（幂等）；不动旧表 / 旧行。
pub(crate) fn migrate_v11(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(V11)
}

/// schema v13（M16.4）：进程级网络历史表（每拍每 PID 一行增量，固定保留 1h）。
/// 主键 (ts_ms, pid) 保证同拍同 pid 覆盖不重复；两个索引覆盖时间窗查询与按名查询。
pub const V13: &str = r#"
CREATE TABLE IF NOT EXISTS network_history (
  ts_ms    INTEGER NOT NULL,
  pid      INTEGER NOT NULL,
  name     TEXT NOT NULL,
  bundle   TEXT,
  rx_bytes INTEGER NOT NULL,
  tx_bytes INTEGER NOT NULL,
  PRIMARY KEY (ts_ms, pid)
);
CREATE INDEX IF NOT EXISTS idx_network_history_ts ON network_history(ts_ms);
CREATE INDEX IF NOT EXISTS idx_network_history_name_ts ON network_history(name, ts_ms);
"#;

/// v11→v13 迁移（net-history 部分）：只新增 network_history 表与索引，可重复执行（幂等）。
pub(crate) fn migrate_v12(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(V13)
}

impl Store {
    /// 写入一拍并顺带裁掉保留期外的旧行（默认 7 天，兼容旧调用）：一条 upsert + 一条 DELETE，自动提交。
    pub fn history_insert(&self, sample: &MetricHistorySample) -> rusqlite::Result<()> {
        self.history_insert_with_retention(sample, HISTORY_RETENTION_DAYS)
    }

    /// 写入一拍并按 `retention_days`（clamp 7..=30）裁掉保留期外的旧行。
    pub fn history_insert_with_retention(
        &self,
        sample: &MetricHistorySample,
        retention_days: u32,
    ) -> rusqlite::Result<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT OR REPLACE INTO system_metric_samples
               (ts_ms, cpu, mem_ratio, mem_used, mem_total, rx_bps, tx_bps, disk_read_bps, disk_write_bps,
                swap_used, swap_total, pressure_pct, gpu_usage, gpu_power_w, battery_percent, fan_rpm_avg,
                mem_compressed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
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
                sample.swap_used.map(|value| value as i64),
                sample.swap_total.map(|value| value as i64),
                sample.pressure_pct,
                sample.gpu_usage,
                sample.gpu_power_w,
                sample.battery_percent,
                sample.fan_rpm_avg,
                sample.mem_compressed.map(|value| value as i64),
            ],
        )?;
        let cutoff = sample
            .ts_ms
            .saturating_sub(history_retention_ms(retention_days)) as i64;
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
                    AVG(cpu) AS cpu, AVG(mem_ratio) AS mem_ratio, AVG(mem_used) AS mem_used,
                    AVG(mem_total) AS mem_total,
                    AVG(rx_bps) AS rx_bps, AVG(tx_bps) AS tx_bps,
                    AVG(disk_read_bps) AS disk_read_bps, AVG(disk_write_bps) AS disk_write_bps,
                    COUNT(*) AS samples,
                    AVG(swap_used) AS swap_used, AVG(swap_total) AS swap_total,
                    AVG(pressure_pct) AS pressure_pct, AVG(gpu_usage) AS gpu_usage,
                    AVG(gpu_power_w) AS gpu_power_w, AVG(battery_percent) AS battery_percent,
                    AVG(fan_rpm_avg) AS fan_rpm_avg, AVG(mem_compressed) AS mem_compressed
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

impl Store {
    /// 写入一拍传感器读数（多序列）并在同一事务里裁掉 24h 前的旧行；
    /// 非有限值直接跳过（不写 NaN / 假 0），空读数也会执行一次清理。
    pub fn sensor_history_insert(
        &self,
        ts_ms: u64,
        readings: &[SensorHistoryReading],
    ) -> rusqlite::Result<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR REPLACE INTO system_sensor_history (ts_ms, key, value) VALUES (?1, ?2, ?3)",
            )?;
            for reading in readings {
                if !reading.value.is_finite() {
                    continue;
                }
                stmt.execute(params![ts_ms as i64, reading.key, reading.value])?;
            }
        }
        let cutoff = ts_ms.saturating_sub(SENSOR_HISTORY_RETENTION_MS) as i64;
        tx.execute(
            "DELETE FROM system_sensor_history WHERE ts_ms < ?1",
            params![cutoff],
        )?;
        tx.commit()
    }

    /// 当前传感器历史表行数（测试 / 诊断用）。
    pub fn sensor_history_count(&self) -> rusqlite::Result<i64> {
        self.lock()?
            .query_row("SELECT COUNT(*) FROM system_sensor_history", [], |row| {
                row.get(0)
            })
    }

    /// 按 range 查询窗口 [now - span, now] 内每个白名单序列的降采样点（桶内 AVG）。
    /// 返回顺序 = targets 顺序，每条序列都有 points（可空）；库里有但不在 targets 的 key 不返回。
    pub fn sensor_history_query(
        &self,
        range: SensorHistoryRange,
        now_ms: u64,
        targets: &[SensorHistorySeries],
    ) -> rusqlite::Result<SensorHistory> {
        let from_ms = now_ms.saturating_sub(range.span_ms());
        let bucket_ms = range.bucket_ms();
        let slots = (range.span_ms() / bucket_ms).max(1) as i64;
        let conn = self.lock()?;
        let mut stmt = conn.prepare_cached(
            "SELECT key, ?1 + MIN((ts_ms - ?1) / ?2, ?4 - 1) * ?2 AS bucket_ts, AVG(value) AS value
             FROM system_sensor_history
             WHERE ts_ms >= ?1 AND ts_ms <= ?3
             GROUP BY key, bucket_ts
             ORDER BY key ASC, bucket_ts ASC",
        )?;
        let mut by_key: HashMap<String, Vec<SensorHistoryPoint>> = HashMap::new();
        let mut rows = stmt.query(params![
            from_ms as i64,
            bucket_ms as i64,
            now_ms as i64,
            slots
        ])?;
        while let Some(row) = rows.next()? {
            let key: String = row.get(0)?;
            let bucket_ts: i64 = row.get(1)?;
            let value: f64 = row.get(2)?;
            by_key.entry(key).or_default().push(SensorHistoryPoint {
                ts_ms: bucket_ts as u64,
                value,
            });
        }
        let series = targets
            .iter()
            .cloned()
            .map(|mut target| {
                target.points = by_key.remove(&target.key).unwrap_or_default();
                target
            })
            .collect();
        Ok(SensorHistory {
            range: range.as_str().to_string(),
            from_ms,
            to_ms: now_ms,
            bucket_ms,
            series,
        })
    }

    /// 写入一批进程级网络历史（同拍同 pid 覆盖），并按批内最大 ts 裁掉 1h 前的旧行。
    pub fn network_history_insert(&self, samples: &[NetworkHistorySample]) -> rusqlite::Result<()> {
        if samples.is_empty() {
            return Ok(());
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        for sample in samples {
            tx.execute(
                "INSERT OR REPLACE INTO network_history
                   (ts_ms, pid, name, bundle, rx_bytes, tx_bytes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    sample.ts_ms as i64,
                    sample.pid as i64,
                    sample.name,
                    sample.bundle,
                    sample.rx_bytes as i64,
                    sample.tx_bytes as i64,
                ],
            )?;
        }
        let max_ts = samples.iter().map(|sample| sample.ts_ms).max().unwrap_or(0);
        let cutoff = max_ts.saturating_sub(NETWORK_HISTORY_RETENTION_MS) as i64;
        tx.execute(
            "DELETE FROM network_history WHERE ts_ms < ?1",
            params![cutoff],
        )?;
        tx.commit()
    }

    /// 当前进程网络历史行数（测试 / 诊断用）。
    pub fn network_history_count(&self) -> rusqlite::Result<i64> {
        self.lock()?
            .query_row("SELECT COUNT(*) FROM network_history", [], |row| row.get(0))
    }

    /// 窗口 `[now - minutes, now]` 的 per-PID / 应用聚合；`pid` 优先，其次 `name`，导出 series。
    pub fn network_history_query(
        &self,
        minutes: u32,
        now_ms: u64,
        pid: Option<u32>,
        name: Option<&str>,
    ) -> rusqlite::Result<NetworkProcessHistory> {
        let minutes = clamp_network_history_minutes(i64::from(minutes));
        let from_ms = now_ms.saturating_sub(u64::from(minutes) * 60_000);
        let conn = self.lock()?;
        let mut stmt = conn.prepare_cached(
            "SELECT ts_ms, pid, name, bundle, rx_bytes, tx_bytes
             FROM network_history
             WHERE ts_ms >= ?1 AND ts_ms <= ?2
             ORDER BY ts_ms ASC, pid ASC",
        )?;
        let rows = stmt
            .query_map(params![from_ms as i64, now_ms as i64], network_sample_from)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(aggregate_network_history(&rows, minutes, now_ms, pid, name))
    }
}

fn network_sample_from(row: &Row<'_>) -> rusqlite::Result<NetworkHistorySample> {
    let ts_ms: i64 = row.get("ts_ms")?;
    let pid: i64 = row.get("pid")?;
    let rx_bytes: i64 = row.get("rx_bytes")?;
    let tx_bytes: i64 = row.get("tx_bytes")?;
    Ok(NetworkHistorySample {
        ts_ms: ts_ms.max(0) as u64,
        pid: pid.max(0) as u32,
        name: row.get("name")?,
        bundle: row.get("bundle")?,
        rx_bytes: rx_bytes.max(0) as u64,
        tx_bytes: tx_bytes.max(0) as u64,
    })
}

fn point_from(row: &Row<'_>) -> rusqlite::Result<MetricHistoryPoint> {
    let samples: i64 = row.get("samples")?;
    Ok(MetricHistoryPoint {
        ts_ms: row.get::<_, i64>("bucket_ts")? as u64,
        cpu: row.get("cpu")?,
        mem_ratio: row.get("mem_ratio")?,
        mem_used: row.get("mem_used")?,
        mem_total: row.get("mem_total")?,
        rx_bps: row.get("rx_bps")?,
        tx_bps: row.get("tx_bps")?,
        disk_read_bps: row.get("disk_read_bps")?,
        disk_write_bps: row.get("disk_write_bps")?,
        samples: samples.max(0) as u32,
        swap_used: row.get("swap_used")?,
        swap_total: row.get("swap_total")?,
        pressure_pct: row.get("pressure_pct")?,
        gpu_usage: row.get("gpu_usage")?,
        gpu_power_w: row.get("gpu_power_w")?,
        battery_percent: row.get("battery_percent")?,
        fan_rpm_avg: row.get("fan_rpm_avg")?,
        mem_compressed: row.get("mem_compressed")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use yilan_core::metrics::HISTORY_RETENTION_MS;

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
            swap_used: None,
            swap_total: None,
            pressure_pct: None,
            gpu_usage: None,
            gpu_power_w: None,
            battery_percent: None,
            fan_rpm_avg: None,
            mem_compressed: None,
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

    #[test]
    fn new_series_downsample_ignores_nulls_and_keeps_bucket_sample_count() {
        let store = Store::open_in_memory().unwrap();
        let from = NOW - 3_600_000;
        let mut first = sample(from + 1_000, 0.2);
        first.swap_used = Some(100);
        first.swap_total = Some(400);
        first.pressure_pct = Some(30.0);
        first.gpu_usage = Some(0.4);
        first.gpu_power_w = Some(2.0);
        first.battery_percent = Some(80.0);
        first.fan_rpm_avg = Some(1_200.0);
        first.mem_compressed = Some(4_000);
        let mut second = sample(from + 2_000, 0.4);
        second.swap_used = None;
        second.swap_total = None;
        second.pressure_pct = Some(50.0);
        second.gpu_usage = None;
        second.gpu_power_w = None;
        second.battery_percent = None;
        second.fan_rpm_avg = Some(1_400.0);
        second.mem_compressed = Some(6_000);
        store.history_insert(&first).unwrap();
        store.history_insert(&second).unwrap();

        let hour = store.history_query(HistoryRange::Hour, NOW).unwrap();
        let p = &hour.points[0];
        assert_eq!(p.samples, 2, "samples 仍为桶内原始行数");
        assert_eq!(p.swap_used, Some(100.0), "NULL 不参与 AVG");
        assert_eq!(p.swap_total, Some(400.0));
        assert_eq!(p.pressure_pct, Some(40.0));
        assert_eq!(p.gpu_usage, Some(0.4));
        assert_eq!(p.gpu_power_w, Some(2.0));
        assert_eq!(p.battery_percent, Some(80.0));
        assert_eq!(p.fan_rpm_avg, Some(1_300.0));
        assert_eq!(p.mem_compressed, Some(5_000.0));

        // 整桶全 NULL 的序列 → None（不填 0）。
        let mut third = sample(from + 16_000, 0.8);
        store.history_insert(&third).unwrap();
        let hour = store.history_query(HistoryRange::Hour, NOW).unwrap();
        let p2 = &hour.points[1];
        assert_eq!(p2.samples, 1);
        assert_eq!(p2.swap_used, None);
        assert_eq!(p2.pressure_pct, None);
        assert_eq!(p2.gpu_usage, None);
        assert_eq!(p2.battery_percent, None);
        assert_eq!(p2.fan_rpm_avg, None);
        assert_eq!(p2.mem_compressed, None);
        // 旧行（v10 前）的新列 NULL → 曲线断线而不是 0。
        third.swap_used = Some(0);
        store.history_insert(&third).unwrap();
        let hour = store.history_query(HistoryRange::Hour, NOW).unwrap();
        assert_eq!(
            hour.points[1].swap_used,
            Some(0.0),
            "0 是合法值，不当作缺失"
        );
    }

    #[test]
    fn retention_days_controls_prune_window_and_is_clamped() {
        let store = Store::open_in_memory().unwrap();
        let day = 24 * 3_600_000u64;
        let old = NOW - 20 * day;
        // 30 天保留：20 天前的行写入后保留。
        store
            .history_insert_with_retention(&sample(old, 0.5), 30)
            .unwrap();
        assert_eq!(store.history_count().unwrap(), 1);
        // 改成 7 天保留：下一次写入时裁掉 20 天前的旧行，只留下新行。
        store
            .history_insert_with_retention(&sample(NOW, 0.2), 7)
            .unwrap();
        assert_eq!(
            store.history_count().unwrap(),
            1,
            "7 天保留应裁掉 20 天前的行"
        );
        // 30 天保留：20 天前的行与现在的行都在。
        store
            .history_insert_with_retention(&sample(old, 0.5), 30)
            .unwrap();
        store
            .history_insert_with_retention(&sample(NOW, 0.2), 30)
            .unwrap();
        assert_eq!(store.history_count().unwrap(), 2);
        // 非法小值按 7 天 clamp：6 天前的行在写入 NOW+1s（retention=1 → 7 天）后仍保留，
        // 而 20 天前的行被裁掉（总数为 old? 否：six_days_ago、NOW、NOW+1s 三条）。
        let six_days_ago = NOW + 1_000 - 6 * day;
        store
            .history_insert_with_retention(&sample(six_days_ago, 0.1), 30)
            .unwrap();
        assert_eq!(store.history_count().unwrap(), 3);
        store
            .history_insert_with_retention(&sample(NOW + 1_000, 0.3), 1)
            .unwrap();
        assert_eq!(store.history_count().unwrap(), 3);
    }

    fn sensor_target(key: &str, label: &str) -> SensorHistorySeries {
        SensorHistorySeries {
            key: key.to_string(),
            label: label.to_string(),
            kind: yilan_core::sensor_history::SensorHistoryKind::Temperature,
            sensor_key: Some(key.to_string()),
            fan_index: None,
            points: Vec::new(),
        }
    }

    #[test]
    fn sensor_history_persists_reopen_and_prunes_beyond_24h() {
        let path = temp_db("sensor-reopen");
        let boundary = NOW - SENSOR_HISTORY_RETENTION_MS;
        {
            let store = Store::open(&path).unwrap();
            let old = [
                SensorHistoryReading {
                    key: "PMU tdie0".into(),
                    value: 40.0,
                },
                SensorHistoryReading {
                    key: "fan.0.rpm".into(),
                    value: 1_000.0,
                },
            ];
            // 先写 24h 外的旧行（以它自身为 now，不被裁剪），再写边界与当前。
            store.sensor_history_insert(boundary - 1_000, &old).unwrap();
            store.sensor_history_insert(boundary, &old).unwrap();
            store
                .sensor_history_insert(
                    NOW,
                    &[
                        SensorHistoryReading {
                            key: "PMU tdie0".into(),
                            value: 48.5,
                        },
                        SensorHistoryReading {
                            key: "fan.0.rpm".into(),
                            value: 0.0,
                        },
                    ],
                )
                .unwrap();
            // 边界保留 + 当前 = 4 行；24h 外的 2 行被裁。
            assert_eq!(store.sensor_history_count().unwrap(), 4);
        }
        let reopened = Store::open(&path).unwrap();
        assert_eq!(reopened.sensor_history_count().unwrap(), 4, "重开持久化");
        let targets = [sensor_target("PMU tdie0", "CPU · PMU tdie0")];
        let day = reopened
            .sensor_history_query(SensorHistoryRange::Day, NOW, &targets)
            .unwrap();
        assert_eq!(day.range, "24h");
        assert_eq!(day.bucket_ms, 300_000);
        assert_eq!(day.series.len(), 1);
        assert_eq!(day.series[0].points.len(), 2, "边界与当前各一桶");
        assert_eq!(day.series[0].points[0].ts_ms, boundary);
        assert_eq!(day.series[0].points[0].value, 40.0);
        assert_eq!(day.series[0].points[1].ts_ms, NOW - 300_000);
        assert_eq!(day.series[0].points[1].value, 48.5);
        drop(reopened);
        remove_db(&path);
    }

    #[test]
    fn sensor_history_query_averages_buckets_per_series_and_keeps_target_order() {
        let store = Store::open_in_memory().unwrap();
        let from = NOW - 3_600_000;
        let write = |ts: u64, key: &str, value: f64| {
            store
                .sensor_history_insert(
                    ts,
                    &[SensorHistoryReading {
                        key: key.into(),
                        value,
                    }],
                )
                .unwrap();
        };
        // 1h 窗口内同一 15s 桶两点 + 下一桶一点；另写不在白名单的 key。
        write(from + 1_000, "PMU tdie0", 50.0);
        write(from + 2_000, "PMU tdie0", 60.0);
        write(from + 1_000, "fan.0.rpm", 0.0);
        write(from + 2_000, "fan.0.rpm", 2_000.0);
        write(from + 16_000, "PMU tdie0", 55.0);
        write(from - 1, "PMU tdie0", 99.0);
        write(from + 1_000, "not.whitelisted", 1.0);
        // 空读数也会清理 24h 外的旧行，但不会产生新行。
        store.sensor_history_insert(NOW, &[]).unwrap();
        let targets = [
            sensor_target("fan.0.rpm", "风扇 1"),
            sensor_target("PMU tdie0", "CPU · PMU tdie0"),
        ];
        let hour = store
            .sensor_history_query(SensorHistoryRange::Hour, NOW, &targets)
            .unwrap();
        assert_eq!(hour.range, "1h");
        assert_eq!(hour.bucket_ms, 15_000);
        assert_eq!(
            hour.series
                .iter()
                .map(|s| s.key.as_str())
                .collect::<Vec<_>>(),
            vec!["fan.0.rpm", "PMU tdie0"],
            "顺序跟 targets，不跟 SQL key 排序"
        );
        let fan = &hour.series[0];
        assert_eq!(fan.points.len(), 1, "第二个桶只有 PMU tdie0");
        assert_eq!(fan.points[0].value, 1_000.0, "AVG(0, 2000)，0 是真实值");
        let temp = &hour.series[1];
        assert_eq!(temp.points.len(), 2);
        assert_eq!(temp.points[0].ts_ms, from);
        assert_eq!(temp.points[0].value, 55.0);
        assert_eq!(temp.points[1].ts_ms, from + 15_000);
        assert_eq!(temp.points[1].value, 55.0);
        // 24h 查询桶宽 5min：from - 1ms 单独落进前一桶（ts 回退到 from - 5min），
        // from 起的 3 个点在同一个桶取 AVG(50, 60, 55) = 55。
        let day = store
            .sensor_history_query(SensorHistoryRange::Day, NOW, &targets)
            .unwrap();
        assert_eq!(day.series[1].points.len(), 2);
        assert_eq!(day.series[1].points[0].ts_ms, from - 300_000);
        assert_eq!(day.series[1].points[0].value, 99.0);
        assert_eq!(day.series[1].points[1].ts_ms, from);
        assert_eq!(day.series[1].points[1].value, 55.0);
        for range in SensorHistoryRange::ALL {
            let history = store.sensor_history_query(range, NOW, &targets).unwrap();
            assert_eq!(history.bucket_ms, range.bucket_ms());
            assert!(history.series.iter().all(|s| s.points.len() <= 300));
            assert!(history
                .series
                .iter()
                .all(|s| s.points.windows(2).all(|w| w[0].ts_ms < w[1].ts_ms)));
        }
        // 不在 targets 的 key 不返回；没有数据的 target 返回空 points。
        let only = [sensor_target("absent", "—")];
        let none = store
            .sensor_history_query(SensorHistoryRange::Day, NOW, &only)
            .unwrap();
        assert_eq!(none.series.len(), 1);
        assert!(none.series[0].points.is_empty());
    }
    fn net(ts_ms: u64, pid: u32, name: &str, rx_bytes: u64, tx_bytes: u64) -> NetworkHistorySample {
        NetworkHistorySample {
            ts_ms,
            pid,
            name: name.to_string(),
            bundle: None,
            rx_bytes,
            tx_bytes,
        }
    }

    #[test]
    fn network_history_inserts_prunes_and_aggregates_by_pid_and_name() {
        let store = Store::open_in_memory().unwrap();
        let now = 1_800_000_000_000u64;
        let hour = 3_600_000u64;
        // 先写 2h 前的旧行（此刻它是批内最大时间，不会裁掉自己）。
        store
            .network_history_insert(&[net(now - 2 * hour, 1, "old", 10, 10)])
            .unwrap();
        assert_eq!(store.network_history_count().unwrap(), 1);
        let batch = vec![
            net(now - hour, 3, "Boundary", 100, 100),
            net(now - 10_000, 20, "Safari", 600, 1_200),
            net(now - 5_000, 10, "Electron", 1_000, 100),
            net(now - 5_000, 11, "Electron", 0, 0),
            net(now, 10, "Electron", 2_000, 200),
            net(now, 11, "Electron", 500, 0),
            net(now, 30, "Zero", 0, 0),
        ];
        store.network_history_insert(&batch).unwrap();
        assert_eq!(
            store.network_history_count().unwrap(),
            7,
            "2h 前裁掉，1h 边界保留"
        );
        let history = store.network_history_query(60, now, None, None).unwrap();
        assert_eq!((history.minutes, history.bucket_ms), (60, 12_000));
        assert!(history.series.is_empty());
        let electron_procs: Vec<_> = history
            .processes
            .iter()
            .filter(|row| row.name == "Electron")
            .collect();
        assert_eq!(electron_procs.len(), 2, "同名多 PID 可按进程区分");
        let pid10 = electron_procs.iter().find(|row| row.pid == 10).unwrap();
        assert_eq!((pid10.rx_bytes, pid10.tx_bytes), (3_000, 300));
        assert!((pid10.rx_bps - 250.0).abs() < 1e-9);
        assert!((pid10.tx_bps - 25.0).abs() < 1e-9);
        let electron = history
            .apps
            .iter()
            .find(|row| row.name == "Electron")
            .unwrap();
        assert_eq!(electron.process_count, 2);
        assert_eq!((electron.rx_bytes, electron.tx_bytes), (3_500, 300));
        assert!((electron.rx_bps - 3_500.0 * 1000.0 / 12_000.0).abs() < 1e-9);
        assert!(history.processes.iter().any(|row| row.name == "Boundary"));
        assert!(history
            .processes
            .iter()
            .any(|row| row.name == "Zero" && row.rx_bps == 0.0));
        let by_pid = store
            .network_history_query(60, now, Some(10), None)
            .unwrap();
        let total_rx: u64 = by_pid.series.iter().map(|point| point.rx_bytes).sum();
        assert_eq!(total_rx, 3_000);
        let by_name = store
            .network_history_query(60, now, None, Some("Electron"))
            .unwrap();
        let total_rx: u64 = by_name.series.iter().map(|point| point.rx_bytes).sum();
        assert_eq!(total_rx, 3_500, "按应用合并同名 PID");
        assert!(by_name.series.len() <= 300);
        // 同拍同 pid 覆盖不重复。
        store
            .network_history_insert(&[net(now, 10, "Electron", 9_999, 0)])
            .unwrap();
        assert_eq!(store.network_history_count().unwrap(), 7);
        let replaced = store
            .network_history_query(60, now, Some(10), None)
            .unwrap();
        let total_rx: u64 = replaced.series.iter().map(|point| point.rx_bytes).sum();
        assert_eq!(total_rx, 3_000 - 2_000 + 9_999);
        // 1h 后写入：窗口外旧行全部清掉（只剩新行）。
        store
            .network_history_insert(&[net(now + hour + 100_000, 40, "Fresh", 1, 1)])
            .unwrap();
        assert_eq!(store.network_history_count().unwrap(), 1);
        let empty = store
            .network_history_query(0, now + hour + 100_000 + 10 * hour, None, None)
            .unwrap();
        assert_eq!(empty.minutes, 1, "非法分钟 clamp 到 1");
        assert!(empty.processes.is_empty() && empty.apps.is_empty());
    }
}
